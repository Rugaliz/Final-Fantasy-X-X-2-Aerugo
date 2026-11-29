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
        "pppAngMoveLoop" => Program {
            name,
            update: Some(ang_move_loop),
            init: Some(ang_move_loop_init),
            restart: Some(ang_move_loop_init),
            ..Program::default()
        },
        "pppKeDMat" => second(ke_d_mat),
        "pppEiZCrctDisPos" => second(ei_z_crct_dis_pos),
        "pppDrawMatrixWood" => second(draw_matrix_wood),
        "pppDrawMdl" => second(draw_mdl),
        "pppDrawMdlTs" => scrolling(draw_mdl_ts),
        "pppDrawMdlTs2" => scrolling(draw_mdl_ts2),
        "pppDrawMdlTs3" => scrolling(draw_mdl_ts3),
        _ => return None,
    })
}
