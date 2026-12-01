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
/// PppDrawShapeCamera (747540): a field of sprites about the camera — pppDrawShapeField's relative. Its first
/// work keeps the sprite pool (+0x40, key +8 sprites of 0xa0 bytes), the spawn's countdown (+0x44) and next
/// index (+0x48), the colour history (+0x4c, one entry a frame of the life +0x50) and the end's mark (+0x54).
/// Each frame: the second work's colour into the history while the object is young; at the definition's end
/// the object's age held while sprites live; unless paused, the spawn (unless the part drains), the draw and
/// the step.
fn draw_shape_camera(r: &mut Run, o: u32, key: u32, rf: u32) {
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
    camera_draw(r, o, key, rf, a, shape);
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
fn camera_draw(r: &mut Run, o: u32, key: u32, rf: u32, a: u32, shape: u32) {
    use crate::chr::elements::IDENTITY;
    use crate::ppp::driver::rigid_inverse;
    let (_, _, wc) = super::works3(r, rf);
    let mut flags = 0u16;
    if r.m.u8(key + 0xb2) != 0 {
        flags = 0x800;
    }
    if r.m.u8(key + 0xb3) != 0 {
        flags |= 0x400;
    }
    let with_work = r.m.u8(key + 0xb4) != 0;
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
    let unturn = mul(&rigid_inverse(&frame_turn), &rigid_inverse(&world_turn));
    let mut offset = IDENTITY;
    let key_scale = [r.m.f32(key + 0xd0), r.m.f32(key + 0xd4), r.m.f32(key + 0xd8)];
    if key_scale != [0.0; 3] {
        offset[0] = key_scale[0];
        offset[5] = key_scale[1];
        offset[10] = key_scale[2];
    }
    offset[12] = r.m.f32(key + 0xc0);
    offset[13] = r.m.f32(key + 0xc4);
    offset[14] = r.m.f32(key + 0xc8);
    let world_frame = mul(&r.world, &r.frame);
    let (sprite_list, history, third) = (r.m.u32(a + 0x40), r.m.u32(a + 0x4c), super::at(o, wc));
    let mut sprites = Vec::new();
    for i in 0..r.m.u32(key + 8) {
        let p = sprite_list + i * 0xa0;
        if r.m.u32(p) & 1 == 0 {
            continue;
        }
        let frame = r.m.u16(p + 6);
        let colour = super::packed_colour(r, history.wrapping_add(r.m.u32(p + 8).wrapping_mul(8)));
        let mut scaled = IDENTITY;
        scaled[0] = r.m.f32(p + 0x30);
        scaled[5] = r.m.f32(p + 0x34);
        scaled[10] = r.m.f32(p + 0x38);
        let own = mul(&super::get_mat(r, p + 0x60), &scaled);
        let facing = mul(&unturn, &own);
        let mut place = IDENTITY;
        for k in 0..3 {
            place[12 + k] = r.m.f32(p + 0x10 + 4 * k as u32) + r.m.f32(third + 4 * k as u32);
        }
        let placed = mul(&place, &facing);
        let matrix = mul(&world_frame, &placed);
        let work_matrix = with_work.then(|| match r.m.u8(key + 0xe0) {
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
            log::error!(
                "GAP: map {:#x}: a camera-bound effect model steps the map's texture animation {} (the map's \
                 texture animation objects are not ported)",
                r.map_id,
                r.m.u8(key + 0x22)
            );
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
        "pppEiZCrctDisPos" => second(ei_z_crct_dis_pos),
        "pppDrawMatrixWood" => second(draw_matrix_wood),
        "pppDrawMdl" => second(draw_mdl),
        "pppDrawMdlTs" => scrolling(draw_mdl_ts),
        "pppDrawMdlTs2" => scrolling(draw_mdl_ts2),
        "pppDrawMdlTs3" => scrolling(draw_mdl_ts3),
        _ => return None,
    })
}
