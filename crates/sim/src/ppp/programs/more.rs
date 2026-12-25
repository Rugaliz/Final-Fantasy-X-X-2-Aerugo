//! Further engine particle programs (the ones the maps from Zanarkand to Luca use beyond the first set):
//! the plain and texture-scrolling model draws, the wood draw matrix, the three-component angle rate, the
//! depth-correction matrix from the part's place.

use super::{
    ModelArgs, at, blend_state, emit_model, get_mat, image_record, model_flags, packed_colour, put_mat, set,
    vec4, works, works3,
};
use crate::chr::elements::{Mat, apply4, mul, normalize};
use crate::ppp::{Program, Run};

/// PppAngMoveLoop: pppAngMove on three components: B += the key's integers (+0x10) on its time, then A += B.
fn ang_move_loop(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (a, b) = works(r, rf);
    if r.paused {
        return;
    }
    let (a, b) = (at(o, a), at(o, b));
    if r.m.u32(key) == r.m.u32(o + 0xc) {
        for i in 0..3 {
            let v = r.m.u32(b + 4 * i).wrapping_add(r.m.u32(key + 0x10 + 4 * i));
            r.m.set_u32(b + 4 * i, v);
        }
    }
    for i in 0..3 {
        let v = r.m.u32(a + 4 * i).wrapping_add(r.m.u32(b + 4 * i));
        r.m.set_u32(a + 4 * i, v);
    }
}

fn ang_move_loop_init(r: &mut Run, o: u32, rf: u32) {
    let (_, b) = works(r, rf);
    set(r, at(o, b), &[0; 3]);
}

/// PppKeDMat: the draw matrix the camera matrix times the object's, also copied into work B (the kind byte
/// left as it is).
fn ke_d_mat(r: &mut Run, o: u32, _key: u32, rf: u32) {
    let m = mul(&r.camera, &get_mat(r, o + 0x10));
    put_mat(r, o + 0x50, &m);
    let (_, wb) = works(r, rf);
    put_mat(r, at(o, wb), &m);
}

/// PppKeDMatPhtFr (735020): the first work's matrix into the second, and the object's into its draw matrix, each with
/// its rows scaled by the part's scale (no camera turn) and its place through the camera.
fn ke_d_mat_pht_fr(r: &mut Run, o: u32, _key: u32, rf: u32) {
    let (wa, wb) = works(r, rf);
    for (from, to) in [(at(o, wa), at(o, wb)), (o + 0x10, o + 0x50)] {
        let mut m = get_mat(r, from);
        for row in 0..3 {
            for v in &mut m[4 * row..4 * row + 4] {
                *v *= r.part_scale[row];
            }
        }
        let place = apply4(&r.camera, [m[12], m[13], m[14], m[15]]);
        m[12..16].copy_from_slice(&place);
        put_mat(r, to, &m);
    }
}

/// The wood matrix (pppDrawMatrixWoodSta, run before a part's objects; the map effects' third draw-matrix
/// kind builds the same from the view): the camera matrix's up row, the turn of it about the vertical, their
/// cross, each normalised, and its position row.
pub(crate) fn wood_matrix(camera: &Mat) -> Mat {
    let up = normalize([camera[4], camera[5], camera[6], 0.0]);
    let side = normalize([up[1], -up[0], 0.0, 0.0]);
    let cross = |a: [f32; 4], b: [f32; 4]| {
        [a[1] * b[2] - b[1] * a[2], b[0] * a[2] - b[2] * a[0], b[1] * a[0] - a[1] * b[0], 0.0]
    };
    let third = normalize(cross(side, up));
    let mut m = [0.0; 16];
    m[0..4].copy_from_slice(&side);
    m[4..8].copy_from_slice(&up);
    m[8..12].copy_from_slice(&third);
    m[12..16].copy_from_slice(&camera[12..16]);
    m
}

/// PppDrawMatrixWood (kind 2): the object's rows scaled by the part's scale with its own position, under the
/// wood matrix; then the position through the view.
fn draw_matrix_wood(r: &mut Run, o: u32, _key: u32, _rf: u32) {
    r.m.set_u8(o + 0x9c, 2);
    let src = get_mat(r, o + 0x10);
    let mut m = [0.0; 16];
    for k in 0..3 {
        let s = r.part_scale[k];
        for c in 0..4 {
            m[k * 4 + c] = s * src[k * 4 + c];
        }
    }
    m[12..16].copy_from_slice(&src[12..16]);
    let mut m = mul(&wood_matrix(&r.camera), &m);
    let p = apply4(&r.view, vec4(r, o + 0x40));
    m[12..16].copy_from_slice(&p);
    put_mat(r, o + 0x50, &m);
}

/// The plain model draws' flags: 0x80 for a textured model, else semi-transparent and untextured; 0x10 unless
/// the model's flag byte has bit 1.
fn plain_flags(model_byte: u8) -> u32 {
    let f = if model_byte & 1 != 0 { 0x80 } else { 0xc };
    if model_byte & 2 == 0 { f | 0x10 } else { f }
}

/// PppDrawMdl (the program): model key +4 with the model's blend, the colour from the first work; nothing on
/// map 0xec1.
fn draw_mdl(r: &mut Run, o: u32, key: u32, rf: u32) {
    let n = r.m.u32(key + 4);
    if n == 0xffff || r.map_id == 0xec1 {
        return;
    }
    let (wa, _) = works(r, rf);
    let colour = packed_colour(r, at(o, wa));
    if colour[3] == 0 {
        return;
    }
    let model = r.m.u32(image_record(r, n) + 0x1c);
    let f = plain_flags(r.m.u8(model));
    let blend = r.m.u8(model + 0x16);
    let mut create = blend_state(blend);
    if f & 8 != 0 {
        create |= 0x40;
    }
    let args = ModelArgs {
        model_no: n,
        flags: f,
        blend,
        texture_word: 0,
        offsets: (0, 0),
        colour,
        work: 0,
        create,
        finish: false,
        fade: None,
    };
    emit_model(r, o, args);
}

/// PppDrawMdlSemi (737b20): model key +4 with the blend at +8, the colour from the first work, the object's own matrix
/// for its depth.
fn draw_mdl_semi(r: &mut Run, o: u32, key: u32, rf: u32) {
    let n = r.m.u32(key + 4);
    if n == 0xffff {
        return;
    }
    let (wa, _) = works(r, rf);
    let colour = packed_colour(r, at(o, wa));
    if colour[3] == 0 {
        return;
    }
    let model = r.m.u32(image_record(r, n) + 0x1c);
    let flags = if r.m.u8(model) & 2 == 0 { 0x90 } else { 0x80 };
    let blend = r.m.u8(key + 8);
    let args = ModelArgs {
        model_no: n,
        flags,
        blend,
        texture_word: 0,
        offsets: (0, 0),
        colour,
        work: o + 0x50,
        create: blend_state(blend) | 1,
        finish: false,
        fade: None,
    };
    emit_model(r, o, args);
}

/// PppDrawHook (757370): the key's word into the first work; then the file's own draw for this program ([`DrawHook`]):
/// its model unlit by the part's colour, with the model's blend and no other switch.
fn draw_hook(r: &mut Run, o: u32, key: u32, rf: u32) {
    let work = at(o, r.m.u32(r.m.u32(rf + 0xc)));
    r.m.set_u32(work, r.m.u32(key + 4));
    let index = r.m.u8(r.m.u32(o + 8) + 0xe);
    let Some(hook) = r.draw_hook.filter(|h| h.index == index) else { return };
    let model = r.m.u32(image_record(r, hook.model) + 0x1c);
    let blend = r.m.u8(model + 0x16);
    let alpha = (r.m.u16(o + hook.alpha) as i16 >> 7) as u8;
    let args = ModelArgs {
        model_no: hook.model,
        flags: 0,
        blend,
        texture_word: 0,
        offsets: (0, 0),
        colour: [0xff, 0xff, 0xff, alpha],
        work: 0,
        create: blend_state(blend),
        finish: false,
        fade: None,
    };
    emit_model(r, o, args);
}

/// The texture scroll the Ts draws keep in the third work: u, its speed and acceleration, then v's: each frame
/// the speeds take the accelerations and the places the speeds; on the key's time all six take the key's
/// floats (+8..+0x1c). Returns the two offsets the draw takes (each · 65536, truncated).
fn scroll(r: &mut Run, o: u32, key: u32, c: u32) -> (u32, u32) {
    if !r.paused {
        let du = r.m.f32(c + 8) + r.m.f32(c + 4);
        r.m.set_f32(c + 4, du);
        let u = r.m.f32(c) + du;
        r.m.set_f32(c, u);
        let dv = r.m.f32(c + 0x14) + r.m.f32(c + 0x10);
        r.m.set_f32(c + 0x10, dv);
        let v = r.m.f32(c + 0xc) + dv;
        r.m.set_f32(c + 0xc, v);
        if r.m.u32(key) == r.m.u32(o + 0xc) {
            r.m.set_f32(c, r.m.f32(key + 8) + u);
            r.m.set_f32(c + 4, r.m.f32(key + 0xc) + du);
            r.m.set_f32(c + 8, r.m.f32(key + 0x10) + r.m.f32(c + 8));
            r.m.set_f32(c + 0xc, v + r.m.f32(key + 0x14));
            r.m.set_f32(c + 0x10, dv + r.m.f32(key + 0x18));
            r.m.set_f32(c + 0x14, r.m.f32(key + 0x1c) + r.m.f32(c + 0x14));
        }
    }
    let u = (f64::from(r.m.f32(c)) * 65536.0).trunc() as i64 as u32;
    let v = (65536.0 * f64::from(r.m.f32(c + 0xc))).trunc() as i64 as u32;
    (u, v)
}

fn scroll_init(r: &mut Run, o: u32, rf: u32) {
    let (_, _, wc) = works3(r, rf);
    set(r, at(o, wc), &[0; 6]);
}

/// PppDrawMdlTs: pppDrawMdl with the texture scroll; on map 0x169c it is drawn with no alpha too.
fn draw_mdl_ts(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (wa, _, wc) = works3(r, rf);
    let offsets = scroll(r, o, key, at(o, wc));
    let n = r.m.u32(key + 4);
    if n == 0xffff {
        return;
    }
    let colour = packed_colour(r, at(o, wa));
    if colour[3] == 0 && r.map_id != 0x169c {
        return;
    }
    let model = r.m.u32(image_record(r, n) + 0x1c);
    let f = plain_flags(r.m.u8(model));
    let blend = r.m.u8(model + 0x16);
    let mut create = blend_state(blend);
    if f & 8 != 0 {
        create |= 0x40;
    }
    let args = ModelArgs {
        model_no: n,
        flags: f,
        blend,
        texture_word: 0,
        offsets,
        colour,
        work: 0,
        create,
        finish: false,
        fade: None,
    };
    emit_model(r, o, args);
}

/// PppNeiDrawMdlPointLight: pppDrawMdl lit by up to four of pppNeiPointLight's lights (keys +8..: each the slot of its
/// object and its work), as much as a pppNeiLightEikyo's sixth number says (+0x28 its slot, +0x2c its work).
fn nei_draw_mdl_point_light(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (wa, _) = works(r, rf);
    lit_model(r, o, key, wa, 8, (0, 0));
}

/// PppNeiDrawMdlTsPointLight: the same with the texture scroll (the lights' keys from +0x20).
fn nei_draw_mdl_ts_point_light(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (wa, _, wc) = works3(r, rf);
    let offsets = scroll(r, o, key, at(o, wc));
    lit_model(r, o, key, wa, 0x20, offsets);
}

fn lit_model(r: &mut Run, o: u32, key: u32, wa: u32, lights: u32, offsets: (u32, u32)) {
    let n = r.m.u32(key + 4);
    if n == 0xffff {
        return;
    }
    let colour = packed_colour(r, at(o, wa));
    if colour[3] == 0 {
        return;
    }
    let taken = r.m.u32(key + lights + 0x20);
    if taken == u32::MAX {
        // (The original reads what the stack holds there.)
        log::error!("GAP: a lit effect model with no word on how much light it takes");
        return;
    }
    let influence = super::key_target(r, taken, r.m.u32(key + lights + 0x24));
    let taken = (r.m.f32(influence + 0x14) * 128.0).round_ties_even() as i32 as u8;
    for k in 0..4 {
        let (slot, work) = (r.m.u32(key + lights + 8 * k), r.m.u32(key + lights + 8 * k + 4));
        let (place, light) = (&mut r.env.lights.0[k as usize], &mut r.env.lights.1[k as usize]);
        if slot == u32::MAX {
            (place[0], place[1], place[3]) = (0.0, 0.0, 1.0);
            (light[0], light[1]) = (0.0, 0.0);
            continue;
        }
        let a = super::key_target(r, slot, work);
        let (at_, rgb) = (r.m.u32(a + 0xc), r.m.u32(a + 0x10));
        let place = [r.m.f32(at_), r.m.f32(at_ + 4), r.m.f32(at_ + 8), r.m.f32(a + 8)];
        let light = std::array::from_fn(|c| {
            f32::from(r.m.u16(rgb + 2 * c as u32) as i16) * f32::from_bits(0x3880_0000)
        });
        r.env.lights.0[k as usize] = place;
        r.env.lights.1[k as usize] = light;
    }
    let model = r.m.u32(image_record(r, n) + 0x1c);
    let f = plain_flags(r.m.u8(model)) | 0x40;
    let blend = r.m.u8(model + 0x16);
    let mut create = blend_state(blend);
    if f & 8 != 0 {
        create |= 0x40;
    }
    let args = ModelArgs {
        model_no: n,
        flags: f,
        blend,
        texture_word: 0,
        offsets,
        colour,
        work: 0,
        create,
        finish: false,
        fade: None,
    };
    emit_model(r, o, args);
    let (places, colours) = r.env.lights;
    let matrix = super::get_mat(r, o + 0x10);
    if let Some(super::super::RenderCall::Model(d)) = r.render.last_mut() {
        d.lights = Some(Box::new(super::super::ModelLights { places, colours, taken, matrix }));
    }
}

/// PppNeiChrPointLight: the four lights of [`lit_model`] put in the first work for a character instead (places from the
/// part's, then colours, then how much of two of a pppNeiLightEikyo's numbers it takes), once something has given the work
/// its character (+0x80).
fn nei_chr_point_light(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (wa, _) = works(r, rf);
    let a = at(o, wa);
    let influence = r.m.u32(key + 0x28);
    if influence == u32::MAX || r.m.f32(a + 0x80) == 0.0 {
        return;
    }
    let influence = super::key_target(r, influence, r.m.u32(key + 0x2c));
    for (k, off) in [8, 0x14].into_iter().enumerate() {
        let taken = (r.m.f32(influence + off) * 128.0).round_ties_even() as i32 as u8;
        r.m.set_u8(a + 0x88 + k as u32, taken);
    }
    for k in 0..4 {
        let (place, light) = (a + 0x40 + 0x10 * k, a + 0x10 * k);
        let (slot, work) = (r.m.u32(key + 8 + 8 * k), r.m.u32(key + 0xc + 8 * k));
        if slot == u32::MAX {
            for (at, v) in
                [(place, 0.0), (place + 0xc, 1.0), (place + 4, 0.0), (light, 0.0), (light + 4, 0.0)]
            {
                r.m.set_f32(at, v);
            }
            continue;
        }
        let from = super::key_target(r, slot, work);
        let (at_, rgb) = (r.m.u32(from + 0xc), r.m.u32(from + 0x10));
        let p: [f32; 3] = std::array::from_fn(|c| r.m.f32(at_ + 4 * c as u32));
        for c in 0..3 {
            let f = &r.frame;
            let v = p[0] * f[c] + p[1] * f[4 + c] + p[2] * f[8 + c] + f[12 + c];
            r.m.set_f32(place + 4 * c as u32, v);
        }
        r.m.set_f32(place + 0xc, r.part_scale[0] * r.m.f32(from + 8));
        for c in 0..4 {
            let v = f32::from(r.m.u16(rgb + 2 * c) as i16) * f32::from_bits(0x3880_0000);
            r.m.set_f32(light + 4 * c, v);
        }
    }
}

/// PppDrawMdlTs2: the scrolling model with the key's switches (+0x20: 2 semi-transparent, 1 flag 0x80) and
/// the object's own draw matrix as the entry's matrix.
fn draw_mdl_ts2(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (wa, _, wc) = works3(r, rf);
    let offsets = scroll(r, o, key, at(o, wc));
    let n = r.m.u32(key + 4);
    if n == 0xffff {
        return;
    }
    let colour = packed_colour(r, at(o, wa));
    if colour[3] == 0 {
        return;
    }
    let model = r.m.u32(image_record(r, n) + 0x1c);
    let sw = r.m.u8(key + 0x20);
    let f = model_flags(sw & 2 != 0, sw & 1 != 0, r.m.u8(model));
    let blend = r.m.u8(model + 0x16);
    let mut create = blend_state(blend) | 1;
    if f & 8 != 0 {
        create |= 0x40;
    }
    let args = ModelArgs {
        model_no: n,
        flags: f,
        blend,
        texture_word: 0,
        offsets,
        colour,
        work: o + 0x50,
        create,
        finish: false,
        fade: None,
    };
    emit_model(r, o, args);
}

/// The map effects (by the id of the part run) of six events whose model draws lose flag 0x10.
pub(super) fn loses_flag_10(r: &Run) -> bool {
    let id = r.scene.map_part_id;
    match r.scene.event {
        0xc6 => matches!(id, 0x3f | 0x40),
        0x102 => id == 0xe,
        0x103 | 0xf4 => id == 3,
        0x110 => matches!(id, 4 | 5),
        0x139 => id == 0x12,
        0x7a => id == 0x41,
        _ => false,
    }
}

/// PppDrawMdlTs3: the scrolling model with the key's switches (+0x20: 2 semi-transparent, 1 flag 0x80; +0x21 /
/// +0x23 flags 0x200 / 0x100; +0x22 facing the camera; +0x24 the fourth work as the entry's matrix). The
/// blend is the model's (additive while magic 0x1f9 is the engine's). Some map effects of six events lose flag
/// 0x10 and get the render state 0x800; magic 0x231's own effect gets 0x800 too.
fn draw_mdl_ts3(r: &mut Run, o: u32, key: u32, rf: u32) {
    let pair = r.m.u32(rf + 0xc);
    let (wa, wc, wd) = (r.m.u32(pair), r.m.u32(pair + 8), r.m.u32(pair + 0xc));
    let offsets = scroll(r, o, key, at(o, wc));
    let n = r.m.u32(key + 4);
    if n == 0xffff {
        return;
    }
    let colour = packed_colour(r, at(o, wa));
    if colour[3] == 0 {
        return;
    }
    let model = r.m.u32(image_record(r, n) + 0x1c);
    let sw = r.m.u8(key + 0x20);
    let mut f = model_flags(sw & 2 != 0, sw & 1 != 0, r.m.u8(model));
    if r.m.u8(key + 0x21) != 0 {
        f |= 0x200;
    }
    if r.m.u8(key + 0x23) != 0 {
        f |= 0x100;
    }
    if r.m.u8(key + 0x22) != 0 {
        f |= 0x2000;
    }
    let work = if r.m.u8(key + 0x24) != 0 { at(o, wd) } else { 0 };
    let blend = if r.magic == 0x1f9 { 0x48 } else { r.m.u8(model + 0x16) };
    let mut create = 0;
    if loses_flag_10(r) {
        f &= !0x10;
        create = 0x800;
    }
    create |= blend_state(blend);
    if f & 0x2000 == 0 {
        create |= u32::from(work != 0);
    }
    if f & 8 != 0 {
        create |= 0x40;
    }
    if r.magic == 0x231 && r.scene.own_magic {
        create |= 0x800;
    }
    let args = ModelArgs {
        model_no: n,
        flags: f,
        blend,
        texture_word: 0,
        offsets,
        colour,
        work,
        create,
        finish: false,
        fade: None,
    };
    emit_model(r, o, args);
}

/// PppEiZCrctDisPos: into the first work, the object's matrix with its rows scaled by the key's (+0x20) and
/// its position taken from the part's frame position, by the key's mode (+0x30): 0 the position offset by the
/// key's (+0x10), then through the camera; 1 through the camera, then offset; 2 through the frame matrix, the
/// offset times the part's scale added, then through the world matrix; others unchanged.
fn ei_z_crct_dis_pos(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (wa, _) = works(r, rf);
    let src = get_mat(r, o + 0x10);
    let mut m = [0.0; 16];
    for row in 0..3 {
        let s = r.m.f32(key + 0x20 + 4 * row as u32);
        for c in 0..4 {
            m[row * 4 + c] = src[row * 4 + c] * s;
        }
    }
    for c in 0..3 {
        m[12 + c] = src[12 + c] - r.frame[12 + c];
    }
    m[15] = 1.0;
    let off: [f32; 3] = std::array::from_fn(|i| r.m.f32(key + 0x10 + 4 * i as u32));
    match r.m.u8(key + 0x30) {
        0 => {
            for c in 0..3 {
                m[12 + c] += off[c];
            }
            m = mul(&r.camera, &m);
        }
        1 => {
            m = mul(&r.camera, &m);
            for c in 0..3 {
                m[12 + c] += off[c];
            }
        }
        2 => {
            m = mul(&r.frame, &m);
            for c in 0..3 {
                m[12 + c] += r.part_scale[c] * off[c];
            }
            m = mul(&r.world, &m);
        }
        _ => {}
    }
    put_mat(r, at(o, wa), &m);
}

/// The programs of this file by name.
/// PppDrawShapeCamera (747540): a field of sprites about the camera — pppDrawShapeField's relative. Its first
/// work keeps the sprite pool (+0x40, key +8 sprites of 0xa0 bytes), the spawn's countdown (+0x44) and next
/// index (+0x48), the colour history (+0x4c, one entry a frame of the life +0x50) and the end's mark (+0x54).
/// Each frame: the second work's colour into the history while the object is young; at the definition's end
/// the object's age held while sprites live; unless paused, the spawn (unless the part drains), the draw and
/// the step.
fn draw_shape_camera(r: &mut Run, o: u32, key: u32, rf: u32) {
    camera_field(r, o, key, rf, false)
}

/// PppDrawShapeCameraDisPos: the same field with the part's own place taken off the third work vector.
fn draw_shape_camera_dis_pos(r: &mut Run, o: u32, key: u32, rf: u32) {
    camera_field(r, o, key, rf, true)
}

fn camera_field(r: &mut Run, o: u32, key: u32, rf: u32, off_part: bool) {
    let (wa, wb) = super::works(r, rf);
    let a = super::at(o, wa);
    let n = r.m.u32(key + 4);
    if n == 0xffff {
        return;
    }
    let entry = r.env.lists[1].wrapping_add(4 * n);
    let shape = r.m.u32(entry);
    if shape == 0 {
        return;
    }
    let count = r.m.u32(key + 8);
    if r.m.u32(a + 0x40) == 0 {
        let p = r.env.alloc(r.m, count.wrapping_mul(0xa0));
        r.m.set_u32(a + 0x40, p);
        if p == 0 {
            return;
        }
        for i in 0..count * 0xa0 {
            r.m.set_u8(p + i, 0);
        }
        let life = r.m.u32(a + 0x50);
        let h = r.env.alloc(r.m, life << 3);
        r.m.set_u32(a + 0x4c, h);
        if h == 0 {
            return;
        }
        for i in 0..life << 3 {
            r.m.set_u8(h + i, 0);
        }
    }
    let age = r.m.u32(o + 0xc) as i32;
    let t = ((age + (age >> 31 & 0xfff)) >> 12) as u32;
    if r.m.u32(a + 0x54) == 0 && t < r.m.u32(a + 0x50) {
        let h = r.m.u32(a + 0x4c) + t * 8;
        let b = super::at(o, wb);
        for i in 0..4 {
            r.m.set_u16(h + 2 * i, r.m.u16(b + 2 * i));
        }
    }
    let def = r.m.u32(r.m.u32(o + 8));
    if (r.m.u32(def + 0x14).wrapping_sub(0x1000) as i32) <= age {
        let ps = r.m.u32(a + 0x40);
        if (0..count).any(|i| r.m.u32(ps + i * 0xa0) & 1 != 0) {
            r.m.set_u32(o + 0xc, (age - 0x1000) as u32);
        }
        r.m.set_u32(a + 0x54, 1);
    }
    if r.paused {
        return;
    }
    if !r.part_draining {
        camera_spawn(r, a, key);
    }
    camera_draw(r, o, key, rf, a, shape, off_part);
    camera_step(r, a, key, shape);
}

/// The spawn (747090): every key byte +0xb1 frames, key byte +0xb0 sprites at the next index: live; timer,
/// frame and age 0; its velocity (+0x20) key +0x30 ± key +0x40; +0x30 key +0x60 spread by key +0x70; its rate
/// (+0x40) key +0x80; +0x50 random by key +0xa0, whose z (degrees) turns the sprite's matrix (+0x60); and its
/// place (+0x10) the camera's (the view matrix undone: its place) plus the random key +0x10 (scaled by the
/// key's flag +0x20).
fn camera_spawn(r: &mut Run, a: u32, key: u32) {
    let wait = r.m.u32(a + 0x44);
    let wait = if wait == 0 {
        let eye = crate::ppp::driver::rigid_inverse(&r.world);
        for _ in 0..r.m.u8(key + 0xb0) {
            let p = r.m.u32(a + 0x40) + r.m.u32(a + 0x48) * 0xa0;
            r.m.set_u32(p, r.m.u32(p) | 1);
            r.m.set_u32(p + 4, 0);
            r.m.set_u32(p + 8, 0);
            super::put_vec4(r, p + 0x10, [0.0, 0.0, 0.0, 1.0]);
            for (dst, src) in [(0x20, 0x30), (0x30, 0x60), (0x40, 0x80)] {
                for i in 0..3 {
                    r.m.set_u32(p + dst + 4 * i, r.m.u32(key + src + 4 * i));
                }
                r.m.set_u32(p + dst + 0xc, 0);
            }
            super::rand_add(r, p + 0x20, key + 0x40, false);
            super::rand_spread(r, p + 0x30, key + 0x70);
            super::put_vec4(r, p + 0x50, [0.0, 0.0, 0.0, 1.0]);
            super::rand_add(r, p + 0x50, key + 0xa0, false);
            let angle = ((f64::from(r.m.f32(p + 0x58)) * 4096.0) / 360.0) as f32;
            let turned = crate::et::ops::turn(&crate::chr::elements::IDENTITY, b'z', angle);
            super::put_mat(r, p + 0x60, &turned);
            super::put_vec4(r, p + 0x10, [eye[12], eye[13], eye[14], eye[15]]);
            let scaled = r.m.u8(key + 0x20) != 0;
            super::rand_add(r, p + 0x10, key + 0x10, scaled);
            let next = r.m.u32(a + 0x48) + 1;
            r.m.set_u32(a + 0x48, if r.m.u32(key + 8) <= next { 0 } else { next });
        }
        u32::from(r.m.u8(key + 0xb1))
    } else {
        wait
    };
    r.m.set_u32(a + 0x44, wait.wrapping_sub(1));
}

/// The step (7472b0): each live sprite ages (dying at the life +0x50), its velocity takes key +0x50 and its
/// place the velocity, +0x40 takes key +0x90 and +0x30 that; its frame steps (key i16 +0xc) through the shape.
fn camera_step(r: &mut Run, a: u32, key: u32, shape: u32) {
    let ps = r.m.u32(a + 0x40);
    for i in 0..r.m.u32(key + 8) {
        let p = ps + i * 0xa0;
        if r.m.u32(p) & 1 == 0 {
            continue;
        }
        let frame = r.m.u16(p + 6);
        let age = r.m.u32(p + 8).wrapping_add(1);
        r.m.set_u32(p + 8, age);
        if r.m.u32(a + 0x50) <= age {
            r.m.set_u32(p, r.m.u32(p) & !1);
        }
        for i in 0..3 {
            let v = r.m.f32(key + 0x50 + 4 * i) + r.m.f32(p + 0x20 + 4 * i);
            r.m.set_f32(p + 0x20 + 4 * i, v);
        }
        for i in 0..4 {
            let v = r.m.f32(p + 0x10 + 4 * i) + r.m.f32(p + 0x20 + 4 * i);
            r.m.set_f32(p + 0x10 + 4 * i, v);
        }
        for i in 0..3 {
            let v = r.m.f32(key + 0x90 + 4 * i) + r.m.f32(p + 0x40 + 4 * i);
            r.m.set_f32(p + 0x40 + 4 * i, v);
        }
        for i in 0..3 {
            let v = r.m.f32(p + 0x30 + 4 * i) + r.m.f32(p + 0x40 + 4 * i);
            r.m.set_f32(p + 0x30 + 4 * i, v);
        }
        let t = r.m.u16(key + 0xc).wrapping_add(r.m.u16(p + 4));
        r.m.set_u16(p + 4, t);
        let rec = shape + 0x10 + 8 * u32::from(frame);
        let dur = r.m.u16(rec + 2) as i16 as i32;
        if dur <= i32::from(t) {
            let f = frame.wrapping_add(1);
            r.m.set_u16(p + 4, t.wrapping_sub(dur as u16));
            r.m.set_u16(p + 6, f);
            if (r.m.u16(shape + 6) as i16 as i32) <= i32::from(f) {
                if r.m.u8(rec + 4) & 0x80 == 0 {
                    r.m.set_u16(p + 4, 0);
                    r.m.set_u16(p + 6, frame);
                } else {
                    r.m.set_u32(p + 4, 0);
                }
            }
        }
    }
}

/// The draw (7467b0): as the shape field's — each live sprite turned to face the camera (the world's and the
/// frame's own turns undone), then turned and scaled by its own matrix and scale, at its place plus the
/// object's third work vector, in the world and frame; its colour the history's for its age. All sprites go to
/// the field's one entry. The key's flags (+0xb2, +0xb3), work switch (+0xb4), work place (+0xc0), scale
/// (+0xd0) and mode (+0xe0).
fn camera_draw(r: &mut Run, o: u32, key: u32, rf: u32, a: u32, shape: u32, off_part: bool) {
    let (pool, history) = (r.m.u32(a + 0x40), r.m.u32(a + 0x4c));
    sprites_draw(
        r,
        o,
        key,
        rf,
        shape,
        &SpritesDraw { pool, history, stride: 0xa0, keys: 0xb2, global: false, off_part },
    );
}

/// What a field's sprites are drawn from: their pool and colour history, their size (a sprite of 0xb0 bytes has
/// its scale and turn 0x10 farther), where the key's draw values start, and whether they lie in the world alone
/// (not in the part's frame) or have the part's place taken off theirs.
struct SpritesDraw {
    pool: u32,
    history: u32,
    stride: u32,
    keys: u32,
    global: bool,
    off_part: bool,
}

fn sprites_draw(r: &mut Run, o: u32, key: u32, rf: u32, shape: u32, d: &SpritesDraw) {
    use crate::chr::elements::IDENTITY;
    use crate::ppp::driver::rigid_inverse;
    let (_, _, wc) = super::works3(r, rf);
    let mut flags = 0u16;
    if r.m.u8(key + d.keys) != 0 {
        flags = 0x800;
    }
    if r.m.u8(key + d.keys + 1) != 0 {
        flags |= 0x400;
    }
    let with_work = r.m.u8(key + d.keys + 2) != 0;
    let mut world_turn = r.world;
    world_turn[12..15].fill(0.0);
    let mut frame_turn = r.frame;
    for c in 0..3 {
        let axis = normalize([
            frame_turn[c * 4],
            frame_turn[c * 4 + 1],
            frame_turn[c * 4 + 2],
            frame_turn[c * 4 + 3],
        ]);
        frame_turn[c * 4..c * 4 + 4].copy_from_slice(&axis);
    }
    frame_turn[12..15].fill(0.0);
    let unturn = if d.global {
        rigid_inverse(&world_turn)
    } else {
        mul(&rigid_inverse(&frame_turn), &rigid_inverse(&world_turn))
    };
    let mut offset = IDENTITY;
    let key_scale =
        [r.m.f32(key + d.keys + 0x1e), r.m.f32(key + d.keys + 0x22), r.m.f32(key + d.keys + 0x26)];
    if key_scale != [0.0; 3] {
        offset[0] = key_scale[0];
        offset[5] = key_scale[1];
        offset[10] = key_scale[2];
    }
    offset[12] = r.m.f32(key + d.keys + 0xe);
    offset[13] = r.m.f32(key + d.keys + 0x12);
    offset[14] = r.m.f32(key + d.keys + 0x16);
    let world_frame = if d.global { r.world } else { mul(&r.world, &r.frame) };
    let (sprite_list, history, third) = (d.pool, d.history, super::at(o, wc));
    let part_place = if d.off_part { [r.frame[12], r.frame[13], r.frame[14]] } else { [0.0; 3] };
    let far = d.stride - 0xa0;
    let mut sprites = Vec::new();
    for i in 0..r.m.u32(key + 8) {
        let p = sprite_list + i * d.stride;
        if r.m.u32(p) & 1 == 0 {
            continue;
        }
        let frame = r.m.u16(p + 6);
        let colour = super::packed_colour(r, history.wrapping_add(r.m.u32(p + 8).wrapping_mul(8)));
        let mut scaled = IDENTITY;
        scaled[0] = r.m.f32(p + 0x30 + far);
        scaled[5] = r.m.f32(p + 0x34 + far);
        scaled[10] = r.m.f32(p + 0x38 + far);
        let own = mul(&super::get_mat(r, p + 0x60 + far), &scaled);
        let facing = mul(&unturn, &own);
        let mut place = IDENTITY;
        for k in 0..3 {
            place[12 + k] =
                r.m.f32(p + 0x10 + 4 * k as u32) + (r.m.f32(third + 4 * k as u32) - part_place[k]);
        }
        let placed = mul(&place, &facing);
        let matrix = mul(&world_frame, &placed);
        let work_matrix = with_work.then(|| match r.m.u8(key + d.keys + 0x2e) {
            0 => mul(&world_frame, &mul(&place, &mul(&offset, &facing))),
            1 => mul(&offset, &mul(&r.world, &mul(&r.frame, &placed))),
            2 => mul(&r.world, &mul(&offset, &mul(&r.frame, &placed))),
            _ => facing,
        });
        sprites.push(crate::ppp::FieldSprite {
            frame,
            colour,
            matrix,
            work_matrix,
            slot: i,
            age: r.m.u32(p + 8),
        });
    }
    let pieces = shape.wrapping_add(r.m.u16(shape + 0x10) as i16 as i32 as u32);
    let create = super::blend_state(r.m.u8(pieces.wrapping_add(r.m.u32(pieces + 4)) + 4));
    let draw =
        crate::ppp::ShapeFieldDraw { object: o, ref_index: r.ref_index, shape, flags, create, sprites };
    r.render.push(crate::ppp::RenderCall::ShapeField(Box::new(draw)));
}

/// The three other fields' sprite pool, colour history and (for the one whose speed the key gives each frame)
/// speeds, made on the first draw; false when there is no room.
fn field_pool(r: &mut Run, a: u32, count: u32, stride: u32, extra: &[(u32, u32)]) -> bool {
    if r.m.u32(a + 0x40) != 0 {
        return true;
    }
    for (at, size) in std::iter::once((0x40, count.wrapping_mul(stride))).chain(extra.iter().copied()) {
        let p = r.env.alloc(r.m, size);
        r.m.set_u32(a + at, p);
        if p == 0 {
            return false;
        }
        for i in 0..size {
            r.m.set_u8(p + i, 0);
        }
    }
    true
}

/// The second work's colour into the history at the object's frame, while it is young; that frame.
fn field_history(r: &mut Run, o: u32, b: u32, history: u32, life: u32, ended: u32) -> Option<u32> {
    let age = r.m.u32(o + 0xc) as i32;
    let t = ((age + (age >> 31 & 0xfff)) >> 12) as u32;
    if ended != 0 || t >= life {
        return None;
    }
    for i in 0..4 {
        r.m.set_u16(history + t * 8 + 2 * i, r.m.u16(b + 2 * i));
    }
    Some(t)
}

/// At the definition's end the object's age held while sprites live, and the end's mark.
fn field_end(r: &mut Run, o: u32, pool: u32, count: u32, stride: u32, mark: u32) {
    let age = r.m.u32(o + 0xc) as i32;
    let def = r.m.u32(r.m.u32(o + 8));
    if (r.m.u32(def + 0x14).wrapping_sub(0x1000) as i32) <= age {
        if (0..count).any(|i| r.m.u32(pool + i * stride) & 1 != 0) {
            r.m.set_u32(o + 0xc, (age - 0x1000) as u32);
        }
        r.m.set_u32(mark, 1);
    }
}

/// A sprite's values at its spawn: three of them from the key, the random ones, its turn from the random angle.
struct SpawnKeys {
    /// The sprite's values and the key's they start from.
    copies: [(u32, u32); 4],
    speed_spread: u32,
    /// The scale and what spreads it.
    scale: (u32, u32),
    angle: (u32, u32),
    turn: u32,
}

const PLAIN_SPAWN: SpawnKeys = SpawnKeys {
    copies: [(0x20, 0x40), (0x30, 0x70), (0x40, 0x90), (0, 0)],
    speed_spread: 0x50,
    scale: (0x30, 0x80),
    angle: (0x50, 0xb0),
    turn: 0x60,
};
const SPEED_SPAWN: SpawnKeys = SpawnKeys {
    copies: [(0x20, 0x40), (0x30, 0x60), (0x40, 0x80), (0, 0)],
    speed_spread: 0x50,
    scale: (0x30, 0x70),
    angle: (0x50, 0xa0),
    turn: 0x60,
};
const GLOBAL_SPAWN: SpawnKeys = SpawnKeys {
    copies: [(0x20, 0x40), (0x30, 0x60), (0x40, 0x70), (0x50, 0x90)],
    speed_spread: 0x50,
    scale: (0x40, 0x80),
    angle: (0x60, 0xb0),
    turn: 0x70,
};

fn sprite_spawn(r: &mut Run, p: u32, key: u32, k: &SpawnKeys) {
    r.m.set_u32(p, r.m.u32(p) | 1);
    r.m.set_u32(p + 4, 0);
    r.m.set_u32(p + 8, 0);
    super::put_vec4(r, p + 0x10, [0.0, 0.0, 0.0, 1.0]);
    for (n, (dst, src)) in k.copies.into_iter().enumerate() {
        if dst == 0 {
            continue;
        }
        for i in 0..3 {
            r.m.set_u32(p + dst + 4 * i, r.m.u32(key + src + 4 * i));
        }
        r.m.set_u32(p + dst + 0xc, 0);
        if n == 0 {
            super::rand_add(r, p + dst, key + k.speed_spread, false);
        }
        if dst == k.scale.0 {
            super::rand_spread(r, p + dst, key + k.scale.1);
        }
    }
    super::put_vec4(r, p + k.angle.0, [0.0, 0.0, 0.0, 1.0]);
    super::rand_add(r, p + k.angle.0, key + k.angle.1, false);
    let angle = ((f64::from(r.m.f32(p + k.angle.0 + 8)) * 4096.0) / 360.0) as f32;
    let turned = crate::et::ops::turn(&crate::chr::elements::IDENTITY, b'z', angle);
    super::put_mat(r, p + k.turn, &turned);
}

/// The place in the key's spread, about `from`.
fn sprite_place(r: &mut Run, p: u32, key: u32, from: [f32; 4]) {
    super::put_vec4(r, p + 0x10, from);
    let scaled = r.m.u8(key + 0x20) != 0;
    super::rand_add(r, p + 0x10, key + 0x10, scaled);
}

/// The next sprite's number (work `at`), past the last back to 0.
fn next_sprite(r: &mut Run, at: u32, count: u32) {
    let next = r.m.u32(at) + 1;
    r.m.set_u32(at, if count <= next { 0 } else { next });
}

/// The frame of a live sprite through the shape.
fn sprite_frame(r: &mut Run, p: u32, key: u32, shape: u32, frame: u16) {
    let t = r.m.u16(key + 0xc).wrapping_add(r.m.u16(p + 4));
    r.m.set_u16(p + 4, t);
    let rec = shape + 0x10 + 8 * u32::from(frame);
    let dur = i32::from(r.m.u16(rec + 2) as i16);
    if dur <= i32::from(t) {
        let f = frame.wrapping_add(1);
        r.m.set_u16(p + 4, t.wrapping_sub(dur as u16));
        r.m.set_u16(p + 6, f);
        if i32::from(r.m.u16(shape + 6) as i16) <= i32::from(f) {
            if r.m.u8(rec + 4) & 0x80 == 0 {
                r.m.set_u16(p + 4, 0);
                r.m.set_u16(p + 6, frame);
            } else {
                r.m.set_u32(p + 4, 0);
            }
        }
    }
}

/// `n` floats at `p` plus those at `q`.
fn add_floats(r: &mut Run, p: u32, q: u32, n: u32) {
    for i in 0..n {
        let v = r.m.f32(q + 4 * i) + r.m.f32(p + 4 * i);
        r.m.set_f32(p + 4 * i, v);
    }
}

/// PppDrawShapeFieldRev: pppDrawShapeField whose sprites may be flipped when they come (key +0xf1 bit 1 across,
/// bit 0 up and down: their scale and its rate, by a coin each).
fn draw_shape_field_rev(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (wa, wb) = super::works(r, rf);
    let a = at(o, wa);
    let n = r.m.u32(key + 4);
    if n == 0xffff {
        return;
    }
    let shape = r.m.u32(r.env.lists[1].wrapping_add(4 * n));
    if shape == 0 {
        return;
    }
    let count = r.m.u32(key + 8);
    let life = r.m.u32(a + 0x54);
    if !field_pool(r, a, count, 0xa0, &[(0x44, 0xc), (0x50, life << 3)]) {
        return;
    }
    let (history, ended) = (r.m.u32(a + 0x50), r.m.u32(a + 0x58));
    field_history(r, o, at(o, wb), history, life, ended);
    let pool = r.m.u32(a + 0x40);
    field_end(r, o, pool, count, 0xa0, a + 0x58);
    if !r.paused && !r.part_draining {
        let mut wait = r.m.u32(a + 0x48);
        if wait == 0 {
            for _ in 0..r.m.u8(key + 0xc0) {
                let p = pool + r.m.u32(a + 0x4c) * 0xa0;
                sprite_spawn(r, p, key, &PLAIN_SPAWN);
                for (bit, lane) in [(2, 0), (1, 4)] {
                    if r.m.u8(key + 0xf1) & bit != 0 && r.vu_sym(1.0) > 0.0 {
                        for at in [0x30, 0x40] {
                            let v = -r.m.f32(p + at + lane);
                            r.m.set_f32(p + at + lane, v);
                        }
                    }
                }
                sprite_place(r, p, key, [0.0, 0.0, 0.0, 1.0]);
                next_sprite(r, a + 0x4c, count);
            }
            wait = u32::from(r.m.u8(key + 0xc1));
        }
        r.m.set_u32(a + 0x48, wait.wrapping_sub(1));
    }
    let d = SpritesDraw { pool, history, stride: 0xa0, keys: 0xc2, global: false, off_part: false };
    sprites_draw(r, o, key, rf, shape, &d);
    if !r.paused {
        super::field_step(r, a, key, shape);
    }
}

/// PppDrawShapeFieldSpd: a field whose sprites all move by the speed the key gave at their age (kept a frame each,
/// work +0x54; the life +0x58, the end's mark +0x5c).
fn draw_shape_field_spd(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (wa, wb) = super::works(r, rf);
    let a = at(o, wa);
    let n = r.m.u32(key + 4);
    if n == 0xffff {
        return;
    }
    let shape = r.m.u32(r.env.lists[1].wrapping_add(4 * n));
    if shape == 0 {
        return;
    }
    let count = r.m.u32(key + 8);
    let life = r.m.u32(a + 0x58);
    if !field_pool(r, a, count, 0xa0, &[(0x44, 0xc), (0x50, life << 3), (0x54, life << 4)]) {
        return;
    }
    let (history, speeds, ended) = (r.m.u32(a + 0x50), r.m.u32(a + 0x54), r.m.u32(a + 0x5c));
    if let Some(t) = field_history(r, o, at(o, wb), history, life, ended) {
        for i in 0..3 {
            r.m.set_u32(speeds + t * 0x10 + 4 * i, r.m.u32(key + 0x40 + 4 * i));
        }
        r.m.set_u32(speeds + t * 0x10 + 0xc, 0);
    }
    let pool = r.m.u32(a + 0x40);
    field_end(r, o, pool, count, 0xa0, a + 0x5c);
    if !r.paused && !r.part_draining {
        let mut wait = r.m.u32(a + 0x48);
        if wait == 0 {
            for _ in 0..r.m.u8(key + 0xb0) {
                let p = pool + r.m.u32(a + 0x4c) * 0xa0;
                sprite_spawn(r, p, key, &SPEED_SPAWN);
                sprite_place(r, p, key, [0.0, 0.0, 0.0, 1.0]);
                next_sprite(r, a + 0x4c, count);
            }
            wait = u32::from(r.m.u8(key + 0xb1));
        }
        r.m.set_u32(a + 0x48, wait.wrapping_sub(1));
    }
    let d = SpritesDraw { pool, history, stride: 0xa0, keys: 0xb2, global: false, off_part: false };
    sprites_draw(r, o, key, rf, shape, &d);
    if r.paused {
        return;
    }
    for i in 0..count {
        let p = pool + i * 0xa0;
        if r.m.u32(p) & 1 == 0 {
            continue;
        }
        let frame = r.m.u16(p + 6);
        let age = r.m.u32(p + 8);
        add_floats(r, p + 0x10, speeds + age * 0x10, 4);
        add_floats(r, p + 0x40, key + 0x90, 3);
        add_floats(r, p + 0x30, p + 0x40, 3);
        sprite_frame(r, p, key, shape, frame);
        r.m.set_u32(p + 8, age.wrapping_add(1));
        if r.m.u32(a + 0x58) <= age.wrapping_add(1) {
            r.m.set_u32(p, r.m.u32(p) & !1);
        }
    }
}

fn draw_shape_field_spd_init(r: &mut Run, o: u32, rf: u32) {
    draw_shape_camera_init(r, o, rf);
    let (wa, _) = super::works(r, rf);
    let a = at(o, wa);
    let life = r.m.u32(a + 0x50);
    set(r, a + 0x4c, &[0, 0, 0, life, 0]);
}

/// PppDrawShapeFieldGlobal: a field whose sprites stay in the world where they come (about the part's place, their
/// speed and its change turned by it): sprites of 0xb0 bytes, the history at work +0x4c, the life +0x50, the end's
/// mark +0x54.
fn draw_shape_field_global(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (wa, wb) = super::works(r, rf);
    let a = at(o, wa);
    let n = r.m.u32(key + 4);
    if n == 0xffff {
        return;
    }
    let shape = r.m.u32(r.env.lists[1].wrapping_add(4 * n));
    if shape == 0 {
        return;
    }
    let count = r.m.u32(key + 8);
    let life = r.m.u32(a + 0x50);
    if !field_pool(r, a, count, 0xb0, &[(0x4c, life << 3)]) {
        return;
    }
    let (history, ended) = (r.m.u32(a + 0x4c), r.m.u32(a + 0x54));
    field_history(r, o, at(o, wb), history, life, ended);
    let pool = r.m.u32(a + 0x40);
    field_end(r, o, pool, count, 0xb0, a + 0x54);
    if !r.paused && !r.part_draining {
        let mut wait = r.m.u32(a + 0x44);
        if wait == 0 {
            let frame = r.frame;
            let mut turn = frame;
            turn[12..15].fill(0.0);
            for _ in 0..r.m.u8(key + 0xc0) {
                let p = pool + r.m.u32(a + 0x48) * 0xb0;
                sprite_spawn(r, p, key, &GLOBAL_SPAWN);
                sprite_place(r, p, key, [frame[12], frame[13], frame[14], frame[15]]);
                for at in [0x20, 0x30] {
                    let v = crate::chr::elements::apply4(&turn, super::vec4(r, p + at));
                    super::put_vec4(r, p + at, v);
                }
                next_sprite(r, a + 0x48, count);
            }
            wait = u32::from(r.m.u8(key + 0xc1));
        }
        r.m.set_u32(a + 0x44, wait.wrapping_sub(1));
    }
    let d = SpritesDraw { pool, history, stride: 0xb0, keys: 0xc2, global: true, off_part: false };
    sprites_draw(r, o, key, rf, shape, &d);
    if r.paused {
        return;
    }
    for i in 0..count {
        let p = pool + i * 0xb0;
        if r.m.u32(p) & 1 == 0 {
            continue;
        }
        let frame = r.m.u16(p + 6);
        let age = r.m.u32(p + 8).wrapping_add(1);
        r.m.set_u32(p + 8, age);
        if r.m.u32(a + 0x50) <= age {
            r.m.set_u32(p, r.m.u32(p) & !1);
        }
        add_floats(r, p + 0x20, p + 0x30, 4);
        add_floats(r, p + 0x10, p + 0x20, 4);
        add_floats(r, p + 0x50, key + 0xa0, 3);
        add_floats(r, p + 0x40, p + 0x50, 3);
        sprite_frame(r, p, key, shape, frame);
    }
}

fn draw_shape_field_global_init(r: &mut Run, o: u32, rf: u32) {
    draw_shape_camera_init(r, o, rf);
    let (wa, _) = super::works(r, rf);
    let def = r.m.u32(r.m.u32(o + 8));
    let span = r.m.u32(def + 0x1c).wrapping_sub(r.m.u32(def + 0x18)) as i32;
    r.m.set_u32(at(o, wa) + 0x50, (((span + (span >> 31 & 0xfff)) >> 12) + 1) as u32);
}

/// The free: the field's render entry and its blocks.
fn field_free<const BLOCKS: usize>(r: &mut Run, o: u32, rf: u32, blocks: [u32; BLOCKS]) {
    let (wa, _) = super::works(r, rf);
    let a = at(o, wa);
    r.render.push(crate::ppp::RenderCall::Destroy { object: o, ref_index: r.ref_index });
    for off in blocks {
        let p = r.m.u32(a + off);
        if p != 0 {
            r.env.free(r.m, p);
        }
        r.m.set_u32(a + off, 0);
    }
}

fn draw_shape_field_rev_free(r: &mut Run, o: u32, rf: u32) {
    field_free(r, o, rf, [0x40, 0x44, 0x50]);
}

fn draw_shape_field_spd_free(r: &mut Run, o: u32, rf: u32) {
    field_free(r, o, rf, [0x40, 0x44, 0x50, 0x54]);
}

/// The init (747410): the first work's matrix the identity, its pool and history none, the spawn's countdown
/// and index 0, the life the definition's span in frames + 1, the end's mark off.
fn draw_shape_camera_init(r: &mut Run, o: u32, rf: u32) {
    let (wa, _) = super::works(r, rf);
    let a = super::at(o, wa);
    super::set(r, a, &crate::chr::elements::IDENTITY.map(f32::to_bits));
    super::set(r, a + 0x40, &[0; 4]);
    let def = r.m.u32(r.m.u32(o + 8));
    let span = r.m.u32(def + 0x14).wrapping_sub(r.m.u32(def + 0x10)) as i32;
    r.m.set_u32(a + 0x50, (((span + (span >> 31 & 0xfff)) >> 12) + 1) as u32);
    r.m.set_u32(a + 0x54, 0);
}

/// The free (747490): the field's render entry, the pool and the history.
fn draw_shape_camera_free(r: &mut Run, o: u32, rf: u32) {
    let (wa, _) = super::works(r, rf);
    let a = super::at(o, wa);
    r.render.push(crate::ppp::RenderCall::Destroy { object: o, ref_index: r.ref_index });
    for off in [0x40, 0x4c] {
        let p = r.m.u32(a + off);
        if p != 0 {
            r.env.free(r.m, p);
        }
        r.m.set_u32(a + off, 0);
    }
}

/// PppFpPointLight: a light for the characters at the third work's place from the part's, radius key +4, the
/// second work's colour (times its alpha), for the light slot key +8, falling off by key +0xc.
fn fp_point_light(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (_, wb, wc) = works3(r, rf);
    let (colour, place) = (at(o, wb), at(o, wc));
    let value = |off: u32| i32::from(r.m.u16(colour + off) as i16);
    let alpha = value(6) >> 7;
    let request = crate::field::point_lights::Request {
        place: std::array::from_fn(|i| r.m.f32(place + 4 * i as u32) + r.frame[12 + i]),
        radius: r.m.f32(key + 4),
        colour: std::array::from_fn(|i| (value(2 * i as u32) * alpha) >> 14),
        attenuation: r.m.f32(key + 0xc),
        slot: r.m.u8(key + 8),
    };
    r.render.push(crate::ppp::RenderCall::PointLight(request));
}

/// PppDrawMdlCameraLoop: pppDrawMdlLoop's scrolling model, drawn around the camera (key +0x20): the part's turn
/// and scale at the camera's place, instead of the object's own draw matrix. The scrolling only runs when the
/// first key gives it a speed or an acceleration; key +0x21 the map texture animation's use, +0x22 its id, +0x23
/// the frames it shows each of its own. Key +0x24 the blend (0xff: the model's), +0x26 the switches (2
/// semi-transparent, 1 flag 0x80), +0x27 / +0x28 flags 0x200 / 0x100, +0x29 facing the camera (and not flag
/// 0x10).
fn draw_mdl_camera_loop(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (wa, _, wc) = works3(r, rf);
    let n = r.m.u32(key + 4);
    if n == 0xffff {
        return;
    }
    let c = at(o, wc);
    let model = r.m.u32(image_record(r, n) + 0x1c);
    if model == 0 {
        return;
    }
    if r.m.u32(c) == 0 {
        r.m.set_u32(c, key);
        r.m.set_u32(c + 4, r.m.u32(key + 8));
        r.m.set_u32(c + 0x10, r.m.u32(key + 0x14));
        set(r, c + 8, &[0; 2]);
        set(r, c + 0x14, &[0; 2]);
        let scrolls = [0xc, 0x10, 0x18, 0x1c].into_iter().any(|k| r.m.f32(key + k) != 0.0);
        r.m.set_u8(c + 0x1c, u8::from(scrolls));
        r.m.set_u8(c + 0x1d, r.m.u8(key + 0x23));
        r.m.set_u16(c + 0x1e, 0);
        if r.m.u8(key + 0x21) != 0 {
            super::transfer_start(r, r.m.u8(key + 0x22), c + 0x1e);
        }
    }
    if !r.paused && r.m.u8(c + 0x1c) != 0 {
        if r.m.u32(key) == r.m.u32(o + 0xc) {
            for (w, k) in [(8, 0xc), (0xc, 0x10), (0x14, 0x18), (0x18, 0x1c)] {
                let v = r.m.f32(key + k) + r.m.f32(c + w);
                r.m.set_f32(c + w, v);
            }
        }
        for (place, speed, acceleration) in [(4, 8, 0xc), (0x10, 0x14, 0x18)] {
            let s = r.m.f32(c + acceleration) + r.m.f32(c + speed);
            r.m.set_f32(c + speed, s);
            let v = s + r.m.f32(c + place);
            r.m.set_f32(c + place, (f64::from(v) % 32768.0) as f32);
        }
    }
    if !r.paused && r.m.u8(key + 0x21) != 0 {
        let (id, every) = (r.m.u8(key + 0x22), r.m.u8(key + 0x23));
        super::transfer_wait(r, id, every, c + 0x1d, c + 0x1e);
    }
    let colour = packed_colour(r, at(o, wa));
    if colour[3] == 0 {
        return;
    }
    let matrix = if r.m.u8(key + 0x20) != 0 {
        let camera = crate::ppp::driver::rigid_inverse(&r.world);
        let mut frame = r.frame;
        frame[12..15].copy_from_slice(&camera[12..15]);
        mul(&r.world, &mul(&frame, &get_mat(r, o + 0x10)))
    } else {
        get_mat(r, o + 0x50)
    };
    let switches = r.m.u8(key + 0x26);
    let mut f = model_flags(switches & 2 != 0, switches & 1 != 0, r.m.u8(model));
    if r.m.u8(key + 0x27) != 0 {
        f |= 0x200;
    }
    if r.m.u8(key + 0x28) != 0 {
        f |= 0x100;
    }
    if r.m.u8(key + 0x29) != 0 {
        f = f & !0x10 | 0x2000;
    }
    let blend = match r.m.u8(key + 0x24) {
        0xff => r.m.u8(model + 0x16),
        b => b,
    };
    let mut create = blend_state(blend);
    if f & 8 != 0 {
        create |= 0x40;
    }
    let scrolled = |v: f32| (f64::from(v) * 65536.0).trunc() as i32 as u32;
    let args = ModelArgs {
        model_no: n,
        flags: f,
        blend,
        texture_word: 0,
        offsets: (scrolled(r.m.f32(c + 4)), scrolled(r.m.f32(c + 0x10))),
        colour,
        work: 0,
        create,
        finish: false,
        fade: None,
    };
    super::emit_model_placed(r, o, args, f & 4 != 0, matrix);
}

/// PppDrawMdlCamera: a scrolling model about the camera: turned by its third work's angles (+0x50) and placed from
/// the camera's place by its +0x40, then its own matrix, in the world. Its scroll is at +0x70 (u, its speed and
/// change; v's at +0x7c); with +0x8f the speeds are those of +0x60. Key +0x20 the map texture animation, +0x21 its
/// frames (0 none), +0x22 the blend (0xff the model's), +0x24 flag 0x10, +0x25 facing the camera, +0x26 flag 0x200,
/// +0x27 flag 8, +0x28 0 flag 0x20, +0x29 its switches (2 semi-transparent, 1 flag 0x80).
fn draw_mdl_camera(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (wa, _, wc) = works3(r, rf);
    let n = r.m.u32(key + 4);
    if n == 0xffff {
        return;
    }
    let model = r.m.u32(image_record(r, n) + 0x1c);
    if model == 0 {
        return;
    }
    let c = at(o, wc);
    if r.m.u32(c + 0x88) == 0 {
        super::put_mat(r, c, &crate::chr::elements::IDENTITY);
        for v in [0x40, 0x50, 0x60] {
            super::put_vec4(r, c + v, [0.0, 0.0, 0.0, 1.0]);
        }
        set(r, c + 0x70, &[0; 6]);
        r.m.set_u32(c + 0x88, o);
        r.m.set_u32(c + 0x8c, u32::from(r.m.u8(key + 0x21)));
        super::transfer_start(r, r.m.u8(key + 0x20), c + 0x8d);
    }
    if !r.paused {
        if r.m.u8(c + 0x8f) == 0 {
            if r.m.u32(key) == r.m.u32(o + 0xc) {
                add_floats(r, c + 0x70, key + 8, 6);
            }
            for base in [0x70, 0x7c] {
                let speed = r.m.f32(c + base + 8) + r.m.f32(c + base + 4);
                r.m.set_f32(c + base + 4, speed);
                let v = speed + r.m.f32(c + base);
                r.m.set_f32(c + base, v);
            }
        } else {
            for (base, speed) in [(0x70, 0x60), (0x7c, 0x64)] {
                let v = r.m.f32(c + speed) + r.m.f32(c + base);
                r.m.set_f32(c + base, v);
            }
        }
        for base in [0x70, 0x7c] {
            let v = (f64::from(r.m.f32(c + base)) % 32768.0) as f32;
            r.m.set_f32(c + base, v);
        }
        let (id, every) = (r.m.u8(key + 0x20), r.m.u8(key + 0x21));
        if every != 0 {
            super::transfer_wait(r, id, every, c + 0x8c, c + 0x8d);
        }
    }
    let colour = packed_colour(r, at(o, wa));
    if colour[3] == 0 {
        return;
    }
    let eye = crate::ppp::driver::rigid_inverse(&r.world);
    let mut about = crate::chr::elements::IDENTITY;
    for i in 0..3 {
        about[12 + i] = r.m.f32(c + 0x40 + 4 * i as u32) + eye[12 + i];
    }
    for (axis, at) in [(b'y', 0x54), (b'x', 0x50), (b'z', 0x58)] {
        let angle = (f64::from(r.m.f32(c + at)) * 651.898_620_605_468_8) as f32;
        about = crate::et::ops::turn(&about, axis, angle);
    }
    super::put_mat(r, c, &about);
    let matrix = mul(&r.world, &mul(&about, &get_mat(r, o + 0x10)));
    let sw = r.m.u8(key + 0x29);
    let mut f = if sw & 2 != 0 {
        4
    } else if sw & 1 != 0 {
        0x80
    } else {
        0
    };
    if r.m.u8(key + 0x24) != 0 {
        f |= 0x10;
    }
    if r.m.u8(key + 0x25) != 0 {
        f = f & !0x10 | 0x2000;
    }
    for (k, flag) in [(0x26, 0x200), (0x27, 8)] {
        if r.m.u8(key + k) != 0 {
            f |= flag;
        }
    }
    if r.m.u8(key + 0x28) == 0 {
        f |= 0x20;
    }
    let blend = match r.m.u8(key + 0x22) {
        0xff => r.m.u8(model + 0x16),
        b => b,
    };
    let mut create = blend_state(blend);
    if f & 8 != 0 {
        create |= 0x40;
    }
    let scrolled = |v: f32| (f64::from(v) * 65536.0).trunc() as i32 as u32;
    let args = ModelArgs {
        model_no: n,
        flags: f,
        blend,
        texture_word: 0,
        offsets: (scrolled(r.m.f32(c + 0x70)), scrolled(r.m.f32(c + 0x7c))),
        colour,
        work: 0,
        create,
        finish: false,
        fade: None,
    };
    super::emit_model_placed(r, o, args, false, matrix);
}

fn draw_mdl_camera_init(r: &mut Run, o: u32, rf: u32) {
    let (_, _, wc) = works3(r, rf);
    r.m.set_u32(at(o, wc) + 0x88, 0);
}

fn draw_mdl_camera_restart(r: &mut Run, o: u32, rf: u32) {
    let (_, _, wc) = works3(r, rf);
    let c = at(o, wc);
    set(r, c + 0x74, &[0; 2]);
    set(r, c + 0x80, &[0; 2]);
}

/// PppDrawMdl2: a model with switches (key +8: 2 semi-transparent, 1 flag 0x80, 4 alone flag 8), its entry sorted by
/// its own matrix.
fn draw_mdl2(r: &mut Run, o: u32, key: u32, rf: u32) {
    let n = r.m.u32(key + 4);
    if n == 0xffff {
        return;
    }
    let (wa, _) = super::works(r, rf);
    let mut colour = packed_colour(r, at(o, wa));
    if colour[3] == 0 {
        return;
    }
    let tint = r.env.model_tint;
    for c in &mut colour[..3] {
        *c = c.wrapping_add(tint as u8);
    }
    let model = r.m.u32(image_record(r, n) + 0x1c);
    let byte = r.m.u8(model);
    let sw = r.m.u8(key + 8);
    let mut f = model_flags(sw & 2 != 0, sw & 1 != 0, byte | 2);
    if sw == 4 {
        f = 8;
    }
    if byte & 2 == 0 {
        f |= 0x10;
    }
    let blend = r.m.u8(model + 0x16);
    let mut create = blend_state(blend) | 1;
    if f & 8 != 0 {
        create |= 0x40;
    }
    let args = ModelArgs {
        model_no: n,
        flags: f,
        blend,
        texture_word: 0,
        offsets: (0, 0),
        colour,
        work: o + 0x50,
        create,
        finish: false,
        fade: None,
    };
    emit_model(r, o, args);
    if tint != 0
        && let Some(super::super::RenderCall::Model(d)) = r.render.last_mut()
    {
        d.vertices = 0;
    }
}

/// PppFpPointLightVsf: pppFpPointLight at every vertex of the group's vertex set key +0x10 (its falling-off 2 when
/// the key's is 0).
fn fp_point_light_vsf(r: &mut Run, o: u32, key: u32, rf: u32) {
    lights_at_vertices(r, o, key, rf, [1.0; 3])
}

/// PppFpPointLightVsfScl: the same with the vertices scaled by the fourth work vector.
fn fp_point_light_vsf_scl(r: &mut Run, o: u32, key: u32, rf: u32) {
    let scale = at(o, r.m.u32(r.m.u32(rf + 0xc) + 0xc));
    let scale = std::array::from_fn(|i| r.m.f32(scale + 4 * i as u32));
    lights_at_vertices(r, o, key, rf, scale)
}

fn lights_at_vertices(r: &mut Run, o: u32, key: u32, rf: u32, scale: [f32; 3]) {
    let (_, wb, wc) = works3(r, rf);
    let (colour, place) = (at(o, wb), at(o, wc));
    let set = r.env.lists[2].wrapping_add((r.m.u16(key + 0x10) as i16 as i32 as u32).wrapping_mul(8));
    let value = |r: &Run, off: u32| i32::from(r.m.u16(colour + off) as i16);
    let vertices = match r.m.u32(o + 0x90) {
        0 => {
            let rec = (r.m.u16(set) as i16 as i32 as u32).wrapping_mul(0x20);
            r.m.u32(r.env.lists[0].wrapping_add(rec) + 0x14)
        }
        v => v,
    };
    let alpha = value(r, 6) >> 7;
    let rgb: [i32; 3] = std::array::from_fn(|i| (value(r, 2 * i as u32) * alpha) >> 14);
    let from: [f32; 3] = std::array::from_fn(|i| r.m.f32(place + 4 * i as u32) + r.frame[12 + i]);
    let attenuation = match r.m.f32(key + 0xc) {
        0.0 => 2.0,
        a => a,
    };
    let list = r.m.u32(set + 4);
    for i in 0..i32::from(r.m.u16(set + 2) as i16).max(0) as u32 {
        let v = vertices + u32::from(r.m.u16(list + i * 2)) * 6;
        let request = crate::field::point_lights::Request {
            place: std::array::from_fn(|k| f32::from(r.m.u16(v + 2 * k as u32) as i16) * scale[k] + from[k]),
            radius: r.m.f32(key + 4),
            colour: rgb,
            attenuation,
            slot: r.m.u8(key + 8),
        };
        r.render.push(crate::ppp::RenderCall::PointLight(request));
    }
}

/// PppDrawShapeRev: pppDrawShapeX's shape, flipped by a coin each way when it first draws (key +0xf bit 0 up and
/// down, bit 1 across), its draw matrix made of its scale and place works each frame.
fn draw_shape_rev(r: &mut Run, o: u32, key: u32, rf: u32) {
    let n = r.m.u32(key + 4);
    if n == 0xffff {
        return;
    }
    let list = r.m.u32(rf + 0xc);
    let work = |r: &Run, k: u32| at(o, r.m.u32(list + 4 * k));
    let (a, place, scale, colour_work) = (work(r, 0), work(r, 1), work(r, 2), work(r, 3));
    if r.m.u8(a) == 0 {
        r.m.set_u16(a, 1);
        for bit in [1u8, 2] {
            if r.m.u8(key + 0xf) & bit != 0 && r.vu_sym(1.0) > 0.0 {
                let f = r.m.u8(a + 1);
                r.m.set_u8(a + 1, f | bit);
            }
        }
    }
    let flips = r.m.u8(a + 1);
    let mut own = crate::chr::elements::IDENTITY;
    let part = r.part_scale;
    for (i, bit) in [(0usize, 2u8), (1, 1), (2, 0)] {
        let v = r.m.f32(scale + 4 * i as u32);
        own[i * 5] = if flips & bit != 0 { -v } else { v };
        own[12 + i] = r.m.f32(place + 4 * i as u32);
    }
    super::put_mat(r, o + 0x10, &own);
    let at_place = crate::chr::elements::apply4(&r.camera, [own[12], own[13], own[14], own[15]]);
    let mut drawn = own;
    for i in 0..3 {
        for c in 0..4 {
            drawn[i * 4 + c] *= part[i];
        }
    }
    drawn[12..16].copy_from_slice(&at_place);
    super::put_mat(r, o + 0x50, &drawn);
    let mut flags = 0x80u16;
    if r.m.u8(key + 0xc) != 0 {
        flags |= 0x800;
    }
    if r.m.u8(key + 0xd) != 0 {
        flags |= 0x400;
    }
    let work_matrix = (r.m.u8(key + 0xe) != 0).then(|| super::get_mat(r, work(r, 4)));
    let entry = r.env.lists[1].wrapping_add(4 * n);
    let shape = r.m.u32(entry);
    let frame = u32::from(r.m.u16(a + 4));
    let colour = packed_colour(r, colour_work);
    let (rec, blend) = super::shape_frame(r, shape, frame);
    r.render.push(crate::ppp::RenderCall::Shape(Box::new(crate::ppp::ShapeDraw {
        object: o,
        ref_index: r.ref_index,
        entry,
        shape,
        frame,
        flags,
        colour,
        matrix: drawn,
        work_matrix,
        create: Some(blend_state(blend)),
        path3: false,
        age: 0,
    })));
    super::shape_step(r, a + 2, key, shape, rec);
}

fn draw_shape_rev_init(r: &mut Run, o: u32, rf: u32) {
    let (wa, _) = super::works(r, rf);
    let a = at(o, wa);
    r.m.set_u32(a, 0);
    r.m.set_u16(a + 4, 0);
}

pub(super) fn by_name(name: &'static str) -> Option<Program> {
    let second = |f: fn(&mut Run, u32, u32, u32)| Program { name, second: Some(f), ..Program::default() };
    let scrolling = |f: fn(&mut Run, u32, u32, u32)| Program {
        name,
        second: Some(f),
        init: Some(scroll_init),
        restart: Some(scroll_init),
        ..Program::default()
    };
    Some(match name {
        "pppDrawShapeFieldRev" => Program {
            name,
            second: Some(draw_shape_field_rev),
            init: Some(super::draw_shape_field_init),
            free: Some(draw_shape_field_rev_free),
            ..Program::default()
        },
        "pppDrawShapeFieldSpd" => Program {
            name,
            second: Some(draw_shape_field_spd),
            init: Some(draw_shape_field_spd_init),
            free: Some(draw_shape_field_spd_free),
            ..Program::default()
        },
        "pppDrawShapeFieldGlobal" => Program {
            name,
            second: Some(draw_shape_field_global),
            init: Some(draw_shape_field_global_init),
            free: Some(draw_shape_camera_free),
            ..Program::default()
        },
        "pppFpPointLightVsf" => Program { name, update: Some(fp_point_light_vsf), ..Program::default() },
        "pppFpPointLightVsfScl" => {
            Program { name, update: Some(fp_point_light_vsf_scl), ..Program::default() }
        }
        "pppDrawShapeCameraDisPos" => Program {
            name,
            second: Some(draw_shape_camera_dis_pos),
            init: Some(draw_shape_camera_init),
            free: Some(draw_shape_camera_free),
            ..Program::default()
        },
        "pppDrawMdl2" => second(draw_mdl2),
        "pppDrawMdlCamera" => Program {
            name,
            second: Some(draw_mdl_camera),
            init: Some(draw_mdl_camera_init),
            restart: Some(draw_mdl_camera_restart),
            ..Program::default()
        },
        "pppDrawShapeRev" => Program {
            name,
            second: Some(draw_shape_rev),
            init: Some(draw_shape_rev_init),
            restart: Some(draw_shape_rev_init),
            ..Program::default()
        },
        "pppNeiChrPointLight" => Program { name, second: Some(nei_chr_point_light), ..Program::default() },
        "pppFpPointLight" => Program { name, update: Some(fp_point_light), ..Program::default() },
        "pppDrawMdlCameraLoop" => Program {
            name,
            second: Some(draw_mdl_camera_loop),
            init: Some(super::draw_mdl_loop_init),
            restart: Some(super::draw_mdl_loop_restart),
            ..Program::default()
        },
        "pppDrawShapeCamera" => Program {
            name,
            second: Some(draw_shape_camera),
            init: Some(draw_shape_camera_init),
            free: Some(draw_shape_camera_free),
            ..Program::default()
        },
        "pppAngMoveLoop" => Program {
            name,
            update: Some(ang_move_loop),
            init: Some(ang_move_loop_init),
            restart: Some(ang_move_loop_init),
            ..Program::default()
        },
        "pppKeDMat" => second(ke_d_mat),
        "pppKeDMatPhtFr" => second(ke_d_mat_pht_fr),
        "pppEiZCrctDisPos" => second(ei_z_crct_dis_pos),
        "pppDrawMatrixWood" => second(draw_matrix_wood),
        "pppDrawMdl" => second(draw_mdl),
        "pppDrawMdlSemi" => second(draw_mdl_semi),
        "pppDrawHook" => second(draw_hook),
        // (The engine's entries have no function.)
        "pppDummyFunc" | "pppMatrixFront" => Program { name, ..Program::default() },
        "pppDrawMdlTs" => scrolling(draw_mdl_ts),
        "pppNeiDrawMdlPointLight" => second(nei_draw_mdl_point_light),
        "pppNeiDrawMdlTsPointLight" => scrolling(nei_draw_mdl_ts_point_light),
        "pppDrawMdlTs2" => scrolling(draw_mdl_ts2),
        "pppDrawMdlTs3" => scrolling(draw_mdl_ts3),
        _ => return None,
    })
}
