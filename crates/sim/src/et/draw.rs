//! An instance's draw (opp_main): every object of its draw list by its kind: a shape of its own (1), a screen
//! fade (4), a radial blur (7), a run of sprites each with its own script (9).

use super::ops::{self, get_mat, point_through};
use super::{FRAME, FRAMES, Machine, frame, header, object};
use crate::chr::elements::Mat;
use crate::ppp::sdk::EffectApi;
use crate::ppp::{RenderCall, Space, SpriteDraw, VuRand};

/// The remaster's radial blur (RadialBlurEx): the picture drawn over itself, scaled about a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadialBlur {
    /// Drawn this frame.
    pub on: bool,
    pub colour: [f32; 4],
    pub scale: [f32; 2],
    pub centre: [f32; 2],
    /// The blend (2 added).
    pub blend: u32,
    /// A centre given as a point of the scene (BlurEffectEx +0x74 with w 1): the draw projects it (x and y
    /// negated, the remaster's view-projection) in place of `centre`.
    pub point: Option<[f32; 3]>,
    /// The frames it has been on in a row (BlurEffectEx +0x3c): on the first the draw takes the frame itself as
    /// its last picture before laying it over.
    pub run: u32,
}

impl Default for RadialBlur {
    fn default() -> Self {
        RadialBlur {
            on: false,
            colour: [1.0, 1.0, 1.0, 0.5],
            scale: [1.0; 2],
            centre: [0.5; 2],
            blend: 0,
            point: None,
            run: 0,
        }
    }
}

impl RadialBlur {
    /// 0xcd4 (639110 → 6c4a90): on this frame, with `v` (+0x2c).
    pub fn switch(&mut self, v: u32) {
        self.on = true;
        self.blend = v;
    }

    /// BlurEffectEx's update (6c4e00), after the frame's requests and before its draw: off while the radial
    /// lines run (BlurEffect +0xc); the frames on in a row counted, 0 when off.
    pub fn update(&mut self, lines_on: bool) {
        if lines_on {
            self.on = false;
        }
        self.run = if self.on { self.run + 1 } else { 0 };
    }

    /// 0xcd8 (643830 → 6c4620): each colour component above 0 kept.
    pub fn set_colour(&mut self, c: [f32; 4]) {
        for (k, v) in c.iter().enumerate() {
            if 0.0 < *v {
                self.colour[k] = *v;
            }
        }
    }

    /// 0xce0 (643860 → 6c46e0): the centre: a screen place (w 0) or a point of the scene (w not 0).
    pub fn set_centre(&mut self, v: [f32; 4]) {
        if v[3] == 0.0 {
            self.centre = [v[0], v[1]];
            self.point = None;
        } else {
            self.point = Some([v[0], v[1], v[2]]);
        }
    }
}

/// A sprite's fields (0x50 bytes).
mod sprite {
    pub const PC: u32 = 0;
    pub const SHAPE: u32 = 4;
    pub const FLAGS: u32 = 8;
    pub const WAIT: u32 = 9;
    pub const FRAME_WAIT: u32 = 0xa;
    pub const FRAME: u32 = 0xb;
    pub const SIZE: u32 = 0xc;
    pub const GROWTH: u32 = 0xe;
    pub const PLACE: u32 = 0x10;
    pub const COLOUR: u32 = 0x1c;
    pub const SPEED: u32 = 0x20;
    pub const COLOUR_STEP: u32 = 0x2c;
    pub const PULL: u32 = 0x30;
    pub const TURN: u32 = 0x3c;
    pub const TURN_STEP: u32 = 0x3e;
    pub const ORIGIN: u32 = 0x40;
    pub const OBJECT: u32 = 0x4c;
    pub const MODE: u32 = 0x4e;
    pub const LOOPS: u32 = 0x4f;
}

/// The vectors of a sprite the set / add commands name, their scale, and its halfwords.
const VECTORS: [u32; 3] = [sprite::PLACE, sprite::SPEED, sprite::PULL];
const VECTOR_SCALES: [i32; 8] = [4096, 16, 1, 1 << 20, 0, 0, 0, 0];
const HALFWORDS: [u32; 4] = [sprite::SIZE, sprite::GROWTH, sprite::TURN, sprite::TURN_STEP];

fn s16(m: &Space, at: u32) -> i32 {
    i32::from(m.u16(at) as i16)
}

/// op_mdc_pc_get: a symmetric whole draw.
fn random_whole(vu: &mut VuRand, p: i32) -> i32 {
    let l = ops::vu_step(vu);
    vu.seed = (l - 1.887_241_4).to_bits();
    ((p as f32) * (l * 2.0 - 3.0)) as i32
}

/// What a draw works on.
pub(super) struct Drawing<'a, 'b> {
    pub m: &'a mut Space,
    inst: u32,
    pub ctx: u32,
    pub api: Option<&'a mut (dyn EffectApi + 'b)>,
    vu: &'a mut VuRand,
    pub out: &'a mut Vec<RenderCall>,
}

impl Machine {
    /// opp_main (80bd50).
    pub fn draw_main(
        &mut self,
        m: &mut Space,
        slot: u16,
        api: Option<&mut (dyn EffectApi + '_)>,
        vu: &mut VuRand,
        out: &mut Vec<RenderCall>,
    ) {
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
        for k in 0..16 {
            m.set_f32(ctx + frame::VIEW + k * 4, self.view[k as usize]);
            m.set_f32(ctx + frame::VIEW2 + k * 4, self.screen[k as usize]);
        }
        if api.as_deref().is_some_and(|a| a.in_battle()) {
            m.set_u8(ctx + frame::IN_BATTLE, 1);
        }
        let objects = m.u32(inst + header::OBJECTS);
        let list = m.u32(inst + header::LIST_D);
        let mut d = Drawing { m, inst, ctx, api, vu, out };
        let mut at = 0i32;
        while let i @ 0.. = s16(d.m, list.wrapping_add((at * 2) as u32)) {
            let obj = objects + i as u32 * 0x100;
            d.m.set_u16(ctx + frame::OBJECT_INDEX, i as u16);
            d.m.set_u16(ctx + frame::POSITION, at as u16);
            d.m.set_u32(ctx + frame::OBJECT, obj);
            match d.m.u8(obj + 0xbb) {
                1 => {
                    if !self.draw_shape_object(&mut d, obj) {
                        at -= 1;
                    }
                }
                2 => self.draw_model_object(&mut d, obj),
                4 => {
                    let c: [f32; 4] = std::array::from_fn(|k| {
                        let v = d.m.f32(obj + 0x40 + k as u32 * 4);
                        if k == 3 { v / 255.0 } else { v * 0.007_812_5 }
                    });
                    let blend = crate::ppp::programs::blend_state(d.m.u8(obj + 0xa8));
                    self.fades.push((c, blend));
                }
                5 => {
                    let m = &*d.m;
                    let colours = [m.u32(obj + 0xc8), m.u32(obj + 0xa8)];
                    let offset = ops::ftol(m.f32(obj + 0x44));
                    let blend = m.u16(obj + 0xc2) as u8;
                    let trail = super::trail::draw(m, m.u32(obj + 0xbc), offset, colours, blend);
                    d.out.extend(trail.map(|t| RenderCall::Trail(Box::new(t))));
                }
                7 => self.draw_radial_blur(&mut d, obj),
                9 => self.draw_sprites(&mut d, obj),
                // 812b50: an octagon of the frame moved about the object's place, whose size (+0x58, +0x5c of what it hands
                // KeDttSpr_MkGifPk_Pre) and render entry (+0x60) nothing sets: no picture of it is right or wrong.
                0xc => {}
                super::chain::TRAIL => self.draw_trail_chain(&mut d, obj),
                super::chain::DROOL => self.draw_drool(&mut d, obj),
                0x81 if self.own_draw(&d, 1) => self.draw_optic_laser(&mut d, obj),
                kind => {
                    if !self.kinds_seen.contains(&kind) {
                        self.kinds_seen.push(kind);
                        log::error!("GAP: ET instance {slot}: objects of draw kind {kind:#x} are not drawn");
                    }
                }
            }
            at += 1;
        }
        self.depth -= 1;
    }

    /// opp_blur.
    fn draw_radial_blur(&mut self, d: &mut Drawing, obj: u32) {
        if matches!(self.magic, 0x25c | 0x267) {
            d.m.set_u32(obj + 0xc8, 0);
        }
        let b = &mut self.radial_blur;
        b.on = true;
        for k in 0..4 {
            let v = f32::from(d.m.u8(obj + 0xc8 + k)) * 0.007_812_5;
            if v > 0.0 {
                b.colour[k as usize] = v;
            }
        }
        b.scale = [0, 4].map(|k| d.m.f32(obj + 0x30 + k) * 2.0 * 0.001_953_125);
        b.centre = [
            d.m.f32(obj + 0x90) * 0.001_953_125 + 0.5,
            (f64::from(d.m.f32(obj + 0x94)) / 416.0 + 0.5) as f32,
        ];
        b.blend = crate::ppp::programs::blend_state(d.m.u8(obj + 0xc2));
        b.point = None;
    }

    /// opp_anm: the object's own shape, turned and scaled at its place; false when its animation ended (the
    /// object out of the draw list).
    fn draw_shape_object(&mut self, d: &mut Drawing, obj: u32) -> bool {
        let m = &mut *d.m;
        let mut colour: [u8; 4] = std::array::from_fn(|k| m.u8(obj + 0xc8 + k as u32));
        let mut size = s16(m, obj + 0xf2) as f32;
        for (mode, at) in [(0xa8, 0x3c), (0xa9, 0x4c)] {
            match m.u8(obj + mode) {
                1 => size = m.f32(obj + at),
                2 => colour[3] = m.f32(obj + at).clamp(0.0, 255.0).round_ties_even() as u8,
                _ => {}
            }
        }
        let flags = m.u16(obj + 0xc0);
        let scale = (f64::from(size) * 0.000_244_140_625) as f32;
        let mut mat: Mat = [0.0; 16];
        mat[0] = scale;
        mat[5] = scale;
        mat[10] = scale;
        mat[15] = 1.0;
        if m.u8(obj + 0xaa) == 0 {
            let turn = s16(m, obj + 0xf4);
            if turn != 0 {
                mat = ops::turn(&mat, b'z', turn as f32);
            }
        } else {
            mat = ops::rot_m(&mat, std::array::from_fn(|k| m.f32(obj + 0x30 + k as u32 * 4)));
        }
        let parent = get_mat(m, ops::parent_matrix(self, m, d.ctx, obj));
        let place = point_through(&parent, std::array::from_fn(|k| m.f32(obj + 0x90 + k as u32 * 4)));
        mat[12..16].copy_from_slice(&place);
        if flags & 0x100 != 0 {
            for k in 0..3 {
                mat[12 + k] += m.f32(obj + 0x30 + k as u32 * 4) * 0.0625;
            }
        }
        let lift = s16(m, obj + 0xc6);
        let work_matrix = (lift != 0).then(|| {
            let mut w = mat;
            w[14] += lift as f32 * 0.0625;
            w
        });
        let shape = m.u32(obj + 0xe0);
        let wait = m.u16(obj + 0xee).wrapping_sub(m.u16(obj + 0xf0));
        m.set_u16(obj + 0xee, wait);
        if wait == 0 {
            let mut f = m.u16(obj + 0xec).wrapping_add(1);
            if s16(m, shape + 4) <= i32::from(f) {
                let last = m.u8(shape + 0x14 + u32::from(f.wrapping_sub(1)) * 8);
                if last & 0x80 == 0 && flags & 0x8000 == 0 {
                    ops::draw_off(m, d.inst, m.u16(d.ctx + frame::OBJECT_INDEX));
                    let v = m.u16(obj + 0xb0);
                    m.set_u16(obj + 0xb0, v | 0x8000);
                    d.out.push(RenderCall::SpriteRelease { index: obj, shape });
                    return false;
                }
                f = 0;
            }
            m.set_u16(obj + 0xec, f);
            let at = shape + (u32::from(f) + 2) * 8;
            m.set_u32(obj + 0xe4, at);
            let v = shape.wrapping_add(s16(m, at) as u32);
            m.set_u32(obj + 0xe8, v);
            let v = m.u16(at + 2);
            m.set_u16(obj + 0xee, v);
        }
        if m.u8(obj + 0xb3) & self.part_mask(m.u8(obj + object::TARGET)) == 0 {
            let pieces = m.u32(obj + 0xe8);
            let blend = m.u8(pieces.wrapping_add(m.u32(pieces + 4)) + 4);
            d.out.push(RenderCall::Sprite(Box::new(SpriteDraw {
                index: obj,
                shape,
                frame: m.u16(obj + 0xec),
                param_flags: u32::from(flags) << 16,
                colour,
                matrix: mat,
                work_matrix,
                create: crate::ppp::programs::blend_state(blend),
            })));
        }
        true
    }

    /// 8020a0 (pppDrawMdlTs): the object's model (+0xe0) at its place, turned by its angles and sized (its size,
    /// 256 unless given, · 2⁻²¹), under its parent's matrix; the two floats +0x3c / +0x4c are each, by +0xa8 / +0xa9, its size (1), its
    /// alpha (2, held to 0..255) or one of the draw's two offsets (3, 4: whole, in the high half). Always sorted
    /// (6458a0).
    fn draw_model_object(&mut self, d: &mut Drawing, obj: u32) {
        let m = &*d.m;
        if m.u8(obj + 0xb3) & self.part_mask(m.u8(obj + object::TARGET)) != 0 {
            return;
        }
        let mut colour: [u8; 4] = std::array::from_fn(|k| m.u8(obj + 0xc8 + k as u32));
        let (mut size, mut offsets) = (256.0f32, (0, 0));
        for (mode, at) in [(0xa8, 0x3c), (0xa9, 0x4c)] {
            let v = m.f32(obj + at);
            match m.u8(obj + mode) {
                1 => size = v,
                2 => colour[3] = v.clamp(0.0, 255.0) as u8,
                3 => offsets.0 = (ops::ftol(v) as u32) << 16,
                4 => offsets.1 = (ops::ftol(v) as u32) << 16,
                _ => {}
            }
        }
        // (The double at b58398.)
        let scale = (f64::from(size) * 4.768_371_582_031_25e-7) as f32;
        let mut sized: Mat = [0.0; 16];
        sized[0] = scale;
        sized[5] = scale;
        sized[10] = scale;
        sized[15] = 1.0;
        let three = |at: u32| std::array::from_fn(|k| m.f32(at + k as u32 * 4));
        let placed = ops::rt_m(&sized, three(obj + 0x30), three(obj + 0x90));
        let parent = get_mat(m, ops::parent_matrix(self, m, d.ctx, obj));
        let flags = u32::from(m.u16(obj + 0xc0));
        let blend = m.u8(obj + 0xc2);
        let untextured = if flags & 8 != 0 { 0x40 } else { 0 };
        d.out.push(RenderCall::Model(Box::new(crate::ppp::ModelDraw {
            object: obj,
            ref_index: 0,
            record: 0,
            model: m.u32(obj + 0xe0),
            flags,
            blend,
            texture_word: m.u16(obj + 0xd0),
            offsets,
            colour,
            matrix: crate::chr::elements::mul(&parent, &placed),
            work: 0,
            work_matrix: None,
            vertices: 0,
            second: 0,
            part_word: m.u32(obj + 0xc4),
            create: crate::ppp::programs::blend_state(blend) | untextured,
            semi: false,
            finish: false,
            fade: None,
            lights: None,
        })));
    }

    /// opp_main's draw kinds with bit 7: the overlay table's own array (header +0x50 → +0x78) has entry `k`.
    fn own_draw(&self, d: &Drawing, k: u32) -> bool {
        let table = d.m.u32(d.inst + 0x50);
        let own = if table == 0 { 0 } else { d.m.u32(table + 0x78) };
        own != 0 && d.m.u32(own + 4 * k) != 0
    }

    /// opp2_optic_laser (the overlay files' own kind 1, engine call 0xb60): the front of a path drawn as a row of
    /// one shape's first frame. The object's words at +0xa8: the object with the path (+0xbc; 0: its own), the shape
    /// (OEF2 kind 4), and the object put at the beam's end. Points at every 1 / (+0x48) of the path, as many as
    /// +0x40 says, each drawn at the object's size (+0x3c / 4096) under its parent's matrix, up to the first that,
    /// turned and moved by the parent object, lies lower than the object's height +0x94: there both objects' +0xb0
    /// takes 0x1000. Nothing but the points without an end object.
    fn draw_optic_laser(&mut self, d: &mut Drawing, obj: u32) {
        let m = &mut *d.m;
        let head = d.ctx + frame::HEADER;
        let words = m.u32(obj + 0xa8);
        let id = m.u16(words);
        let holder = if id == 0 { obj } else { ops::no_get(self, m, head, obj, id) };
        let path = m.u32(holder + 0xbc);
        let step = (1.0 / f64::from(m.f32(obj + 0x48))) as f32;
        let count = ops::ftol(m.f32(obj + 0x40));
        let mut at = 0.0f32;
        let mut points = Vec::new();
        for _ in 0..count.max(0) {
            points.push(ops::spline_point(m, at, m.u32(path + 8), m.u32(path + 0xc), s16(m, path)));
            at += step;
        }
        let three = |m: &Space, at: u32| std::array::from_fn(|k| m.f32(at + k as u32 * 4));
        let parent = ops::no_get(self, m, head, obj, m.u16(obj + 0xb8));
        let aim =
            ops::rt_m(&crate::chr::elements::IDENTITY, three(m, parent + 0x30), three(m, parent + 0x90));
        let end = ops::no_get(self, m, head, obj, m.u16(words + 4));
        if end == m.u32(head + header::OBJECTS) {
            return;
        }
        let file = m.u32(d.inst + header::FILES + u32::from(m.u8(obj + object::FILE)) * 4);
        let shape = ops::oef2_get(m, file, 4, s16(m, words + 2) as u32);
        let colour: [u8; 4] = std::array::from_fn(|k| m.u8(obj + 0xc8 + k as u32));
        let world = get_mat(m, ops::parent_matrix(self, m, d.ctx, obj));
        m.set_u8(obj + 0x16, 0x10);
        if i32::from(m.u8(obj + 0x17)) < count {
            m.set_u8(obj + 0x17, count as u8);
        }
        let size = (f64::from(m.f32(obj + 0x3c)) * 0.000_244_140_625) as f32;
        let ground = m.f32(obj + 0x94);
        let mut sprites = Vec::new();
        let mut last = None;
        for (k, p) in points.iter().enumerate() {
            let p = [p[0], p[1], p[2], 1.0];
            last = Some(p);
            if ground < crate::chr::elements::apply4(&aim, p)[1] {
                for o in [obj, end] {
                    let v = m.u16(o + 0xb0);
                    m.set_u16(o + 0xb0, v | 0x1000);
                }
                break;
            }
            let mut matrix: Mat = [0.0; 16];
            matrix[0] = size;
            matrix[5] = size;
            matrix[10] = size;
            matrix[12..16].copy_from_slice(&crate::chr::elements::apply4(&world, p));
            // (Its second matrix is the first itself: no correction.)
            sprites.push(crate::ppp::FieldSprite {
                frame: 0,
                colour,
                matrix,
                work_matrix: None,
                slot: k as u32,
                age: 0,
            });
        }
        match last {
            Some(p) => {
                for k in 0..3u32 {
                    m.set_f32(end + 0x90 + k * 4, p[k as usize]);
                    m.set_f32(end + 0x40 + k * 4, p[k as usize] * 16.0);
                }
            }
            None => {
                log::error!("GAP: an ET laser of {count} points: its end is read before the scratch memory")
            }
        }
        let pieces = shape.wrapping_add(s16(m, shape + 0x10) as u32);
        let blend = m.u8(pieces.wrapping_add(m.u32(pieces + 4)) + 4);
        d.out.push(RenderCall::ShapeField(Box::new(crate::ppp::ShapeFieldDraw {
            object: obj,
            ref_index: 0,
            shape,
            flags: 0x80,
            create: crate::ppp::programs::blend_state(blend),
            sprites,
        })));
    }

    pub(super) fn part_mask(&self, target: u8) -> u8 {
        self.part_masks.get(usize::from(target)).copied().unwrap_or(0)
    }

    /// opp_anmm: the run's sprites stepped by their scripts and drawn facing the eye.
    fn draw_sprites(&mut self, d: &mut Drawing, obj: u32) {
        let rec = d.m.u32(obj + 0xa8);
        let parent = get_mat(d.m, ops::parent_matrix(self, d.m, d.ctx, obj));
        for k in 0..u32::from(d.m.u16(rec)) {
            let e = rec + 0x20 + k * 0x50;
            let mut pc = d.m.u32(e + sprite::PC);
            if pc == 0 {
                continue;
            }
            let owner = d.m.u32(d.inst + header::OBJECTS) + u32::from(d.m.u16(e + sprite::OBJECT)) * 0x100;
            let wait = d.m.u8(e + sprite::WAIT).wrapping_sub(1);
            d.m.set_u8(e + sprite::WAIT, wait);
            if wait == 0 {
                let shape = d.m.u32(e + sprite::SHAPE);
                let mut guard = 0;
                loop {
                    guard += 1;
                    let word = d.m.u16(pc);
                    d.m.set_u16(d.ctx + frame::WORD, word);
                    match self.sprite_command(d, obj, pc, word, e, owner) {
                        Some(n) if guard < 0x1000 => pc = n,
                        _ => {
                            pc = 0;
                            d.m.set_u8(d.ctx + frame::YIELD, 0xff);
                        }
                    }
                    if d.m.u8(d.ctx + frame::YIELD) != 0 {
                        break;
                    }
                }
                let y = d.m.u8(d.ctx + frame::YIELD);
                d.m.set_u8(e + sprite::WAIT, y);
                d.m.set_u32(e + sprite::PC, pc);
                d.m.set_u8(d.ctx + frame::YIELD, 0);
                if pc == 0 {
                    d.out.push(RenderCall::SpriteRelease { index: e, shape });
                    continue;
                }
            }
            self.step_and_draw_sprite(d, e, owner, &parent);
        }
    }

    fn step_and_draw_sprite(&mut self, d: &mut Drawing, e: u32, owner: u32, parent: &Mat) {
        let m = &mut *d.m;
        let grown = m.u16(e + sprite::SIZE).wrapping_add(m.u16(e + sprite::GROWTH));
        m.set_u16(e + sprite::SIZE, grown);
        let mut colour = [0u8; 4];
        for k in 0..4 {
            let v = m.u8(e + sprite::COLOUR + k).wrapping_add(m.u8(e + sprite::COLOUR_STEP + k));
            m.set_u8(e + sprite::COLOUR + k, v);
            colour[k as usize] = v;
        }
        for k in (0..12).step_by(4) {
            let v = f64::from(m.f32(e + sprite::SPEED + k));
            let pull = f64::from(m.f32(e + sprite::PULL + k));
            let p = f64::from(m.f32(e + sprite::PLACE + k));
            m.set_f32(e + sprite::SPEED + k, (pull + v) as f32);
            m.set_f32(e + sprite::PLACE + k, (pull + v + p) as f32);
        }
        let turned = m.u16(e + sprite::TURN).wrapping_add(m.u16(e + sprite::TURN_STEP));
        m.set_u16(e + sprite::TURN, turned);
        let sine = crate::traced_tables::sine();
        let place: [f32; 3] = std::array::from_fn(|k| m.f32(e + sprite::PLACE + k as u32 * 4));
        let origin: [f32; 3] = std::array::from_fn(|k| m.f32(e + sprite::ORIGIN + k as u32 * 4));
        let around = || {
            let a = (place[2] as i32) & 0xfff;
            [sine[a as usize] * place[0], place[1], sine[((a + 0x400) & 0xfff) as usize] * place[0]]
        };
        let body = self.chrs.get(usize::from(m.u8(owner + object::TARGET))).copied().unwrap_or(0);
        let at: Option<[f32; 3]> = match m.u8(e + sprite::MODE) {
            0 => Some(place.map(|v| v * 0.0625)),
            2 => {
                let c = around();
                Some(std::array::from_fn(|k| (origin[k] + c[k]) * 0.0625))
            }
            3 => Some(around().map(|v| v * 0.0625)),
            4 => {
                let (a, b) = match d.api.as_deref() {
                    Some(api) => (
                        api.element_place(body, origin[0] as i32 as u32),
                        api.element_place(body, origin[1] as i32 as u32),
                    ),
                    None => {
                        log::error!("GAP: ET sprites on a field body's bones are not ported");
                        (None, None)
                    }
                };
                let (a, b) = (a.unwrap_or_default(), b.unwrap_or_default());
                Some(std::array::from_fn(|k| b[k] * origin[2] + place[k] * 0.0625 + a[k] * (1.0 - origin[2])))
            }
            5 => match d.api.as_deref() {
                Some(api) => {
                    let root = ops::root_matrix(self, m, d.ctx, api, body);
                    for (k, v) in root.iter().enumerate() {
                        m.set_f32(d.ctx + 0x100 + k as u32 * 4, *v);
                    }
                    ops::bone_matrix(m, d.ctx + 0x140, api, body, origin[0] as i32 as u32);
                    let full = crate::chr::elements::mul(&root, &get_mat(m, d.ctx + 0x140));
                    let k = (10.0 / f64::from(api.data_scale(body))) as f32;
                    let r = point_through(&full, place.map(|v| v * k));
                    Some([r[0], r[1], r[2]])
                }
                None => {
                    log::error!("GAP: ET sprites on a field body's bone matrix are not ported");
                    None
                }
            },
            _ => Some(std::array::from_fn(|k| m.f32(d.ctx + 0xb0 + k as u32 * 4))),
        };
        if let Some(p) = at {
            for (k, v) in p.iter().enumerate() {
                m.set_f32(d.ctx + 0xb0 + k as u32 * 4, *v);
            }
        }
        let p: [f32; 3] = std::array::from_fn(|k| m.f32(d.ctx + 0xb0 + k as u32 * 4));
        let a = i32::from(turned as i16);
        let (c, s) = (sine[((a + 0x400) & 0xfff) as usize], sine[(a & 0xfff) as usize]);
        let size = (f64::from(grown as i16) * 0.000_244_140_625) as f32;
        let mut mat: Mat = [0.0; 16];
        mat[0] = size * c;
        mat[1] = size * s;
        mat[4] = -(size * s);
        mat[5] = size * c;
        mat[10] = size;
        mat[12..16].copy_from_slice(&point_through(parent, p));
        // The original keeps the last place it made for a mode with none of its own.
        for k in 0..4 {
            m.set_f32(d.ctx + 0xb0 + k * 4, mat[12 + k as usize]);
        }
        let shape = m.u32(e + sprite::SHAPE);
        if shape == 0 {
            return;
        }
        let wait = m.u8(e + sprite::FRAME_WAIT).wrapping_sub(1);
        m.set_u8(e + sprite::FRAME_WAIT, wait);
        if wait == 0 {
            let mut f = m.u8(e + sprite::FRAME).wrapping_add(1);
            m.set_u8(e + sprite::FRAME, f);
            let count = s16(m, shape + 4);
            if count <= i32::from(f) {
                let last = m.u8(shape + 0x14 + u32::from(m.u8(shape + 4).wrapping_sub(1)) * 8);
                if last & 0x80 == 0 && m.u16(e + sprite::FLAGS) & 0x80 == 0 {
                    m.set_u32(e + sprite::PC, 0);
                    d.out.push(RenderCall::SpriteRelease { index: e, shape });
                    return;
                }
                f = 0;
                m.set_u8(e + sprite::FRAME, 0);
            }
            let t = s16(m, shape + 0x12 + u32::from(f) * 8) / 512;
            m.set_u8(e + sprite::FRAME_WAIT, t as u8);
        }
        if m.u8(owner + 0xb3) & self.part_mask(m.u8(owner + object::TARGET)) != 0 {
            return;
        }
        let f = m.u8(e + sprite::FRAME);
        let pieces = shape.wrapping_add(s16(m, shape + 0x10 + u32::from(f) * 8) as u32);
        let blend = m.u8(pieces.wrapping_add(m.u32(pieces + 4)) + 4);
        d.out.push(RenderCall::Sprite(Box::new(SpriteDraw {
            index: e,
            shape,
            frame: u16::from(f),
            param_flags: 0x80_0000,
            colour,
            matrix: mat,
            work_matrix: Some(mat),
            create: crate::ppp::programs::blend_state(blend),
        })));
    }

    /// A sprite's script command (table c49318): the next pc; None ends the sprite.
    fn sprite_command(
        &mut self,
        d: &mut Drawing,
        obj: u32,
        pc: u32,
        word: u16,
        e: u32,
        owner: u32,
    ) -> Option<u32> {
        let m = &mut *d.m;
        let high = (word >> 8) as u8;
        let body = m.u8(owner + object::TARGET);
        let in_battle = m.u8(d.ctx + frame::IN_BATTLE) != 0;
        let size_of = |api: Option<&(dyn EffectApi + '_)>| -> Option<(f32, f32)> {
            match api {
                Some(a) if in_battle => Some((a.chr_height(body), a.chr_width(body))),
                _ => {
                    log::error!(
                        "GAP: ET sprites: a field body's size (MsGetChrHeight, 82ad70) is not ported"
                    );
                    None
                }
            }
        };
        let vector = usize::from(word >> 8 & 7);
        Some(match word as u8 {
            0 => {
                m.set_u8(d.ctx + frame::YIELD, 0xff);
                return None;
            }
            1 => {
                m.set_u8(d.ctx + frame::YIELD, high);
                pc + 2
            }
            2 => pc.wrapping_add(s16(m, pc + 2) as u32),
            3 => {
                let n = ops::en_index(d.vu, i32::from(high));
                m.set_u8(d.ctx + frame::YIELD, n as u8);
                pc + 2
            }
            command @ 4..=6 => {
                let Some(&base) = VECTORS.get(vector) else {
                    log::error!("GAP: ET sprite command {command} of vector {vector}");
                    return None;
                };
                let scale = VECTOR_SCALES[vector];
                let mut draws = [0.0f32; 3];
                if command == 5 {
                    draws[0] = ops::vu_step(d.vu);
                    d.vu.seed = (draws[0] - 1.887_241_4).to_bits();
                    for v in &mut draws[1..] {
                        *v = ops::vu_step(d.vu);
                        d.vu.seed = (*v - 1.887_241_4).to_bits();
                    }
                }
                let mut at = pc + 2;
                let mut n = 0;
                for k in 0..3u32 {
                    if word & 0x1000 << k == 0 {
                        continue;
                    }
                    let v = ((s16(m, at) * scale) as f32) * 0.000_244_140_62;
                    at += 2;
                    let a = e + base + k * 4;
                    let old = m.f32(a);
                    let new = match command {
                        4 => v,
                        5 => old + (draws[n] * 2.0 - 3.0) * v,
                        _ => v + old,
                    };
                    n += 1;
                    m.set_f32(a, new);
                }
                at
            }
            7 => {
                let file = m.u32(d.inst + header::FILES + u32::from(m.u8(owner + object::FILE)) * 4);
                let shape =
                    m.u32(file.wrapping_add(m.u32(file + 0x10)).wrapping_add((s16(m, pc + 2) * 4) as u32));
                m.set_u32(e + sprite::SHAPE, shape);
                m.set_u32(e + sprite::FLAGS, 0xff01_0000);
                let b = m.u8(owner + 0xb3);
                m.set_u8(e + sprite::FLAGS, b);
                m.set_u32(e + sprite::SIZE, 0x100);
                m.set_u32(e + sprite::COLOUR, 0x8080_8080);
                m.set_u32(e + sprite::COLOUR_STEP, 0);
                m.set_u32(e + sprite::TURN, 0);
                pc + 4
            }
            8 => {
                if word & 0xf000 == 0 {
                    let f = m.u8(e + sprite::FLAGS);
                    m.set_u8(e + sprite::FLAGS, f | 0x80);
                }
                pc + 2
            }
            command @ (9 | 10) => {
                let Some(&field) = HALFWORDS.get(usize::from(word >> 12 & 7)) else {
                    log::error!("GAP: ET sprite command {command} of halfword {}", word >> 12 & 7);
                    return None;
                };
                let v = m.u16(pc + 2);
                let v = if command == 9 {
                    v
                } else {
                    m.u16(e + field).wrapping_add(random_whole(d.vu, i32::from(v as i16)) as u16)
                };
                m.set_u16(e + field, v);
                pc + 4
            }
            11 => {
                let (a, b) = (m.u16(pc + 2), m.u16(pc + 4));
                let field = if word & 0x1000 == 0 { sprite::COLOUR } else { sprite::COLOUR_STEP };
                m.set_u16(e + field, a);
                m.set_u16(e + field + 2, b);
                pc + 6
            }
            12 => {
                let mode = ((word as i16) >> 12) as u8;
                m.set_u8(e + sprite::MODE, mode);
                if mode == 2 {
                    for k in (0..12).step_by(4) {
                        let v = m.u32(e + sprite::PLACE + k);
                        m.set_u32(e + sprite::ORIGIN + k, v);
                    }
                }
                pc + 2
            }
            13 => {
                let mut at = pc + 2;
                for k in 0..4 {
                    if word & 0x1000 << k != 0 {
                        let v = m.u8(at);
                        m.set_u8(e + sprite::COLOUR + k, v);
                        at += 2;
                    }
                }
                at
            }
            14 => {
                let v = m.u8(pc + 2);
                m.set_u8(e + sprite::LOOPS, v);
                pc + 4
            }
            15 => {
                let v = m.u8(e + sprite::LOOPS).wrapping_sub(1);
                m.set_u8(e + sprite::LOOPS, v);
                if v == 0 { pc + 4 } else { pc.wrapping_add(s16(m, pc + 2) as u32) }
            }
            16 => {
                let r = random_whole(d.vu, 0x100) as i16;
                if i32::from(r) < s16(m, pc + 2) { pc + u32::from(m.u16(pc + 4)) } else { pc + 6 }
            }
            17 => {
                let at = e.wrapping_add(s16(m, pc + 2) as u32);
                let (to, step) = (m.u8(pc + 4), m.u8(pc + 5));
                m.set_u8(at + sprite::COLOUR_STEP, step);
                let step = if step == 0 { 1 } else { (step as i8).unsigned_abs() };
                let way = i32::from(to) - i32::from(m.u8(at + sprite::COLOUR));
                m.set_u8(d.ctx + frame::YIELD, (way.abs() / i32::from(step)) as u8);
                pc + 6
            }
            18 => {
                let v = m.u32(owner + u32::from(m.u8(pc + 3)));
                let to = e + u32::from(m.u8(pc + 2));
                m.set_u32(to, v);
                pc + 4
            }
            19 => {
                let first = s16(m, pc + 2);
                let mut n = s16(m, pc + 4);
                if n == -1 {
                    n = i32::from((s16(m, m.u32(e + sprite::SHAPE) + 4) - first) as i16);
                }
                let r = if n != 0 { ops::en_index(d.vu, n) } else { 0 };
                m.set_u8(e + sprite::FRAME, (r + first) as u8);
                m.set_u8(e + sprite::FRAME_WAIT, 1);
                pc + 6
            }
            20 => {
                let list = pc.wrapping_add(s16(m, pc + 2) as u32);
                let count = s16(m, list);
                let r = ops::en_index(d.vu, count).min(count - 1);
                let bone = s16(m, list + 2 + r as u32 * 2);
                let handle = self.chrs.get(usize::from(body)).copied().unwrap_or(0);
                let Some(up) = d.api.as_deref().and_then(|a| a.element_parent(handle, bone as u32)) else {
                    log::error!("GAP: ET sprite command 20: a body with no bones at hand");
                    return None;
                };
                m.set_f32(e + sprite::ORIGIN, bone as f32);
                m.set_f32(e + sprite::ORIGIN + 4, f32::from(up.max(0)));
                let l = ops::vu_step(d.vu);
                d.vu.seed = ((l - 1.0) - 1.887_241_4).to_bits();
                m.set_f32(e + sprite::ORIGIN + 8, l - 1.0);
                m.set_u8(e + sprite::MODE, 4);
                pc + 4
            }
            21 => {
                m.set_u8(e + sprite::MODE, 5);
                let v = s16(m, pc + 2) as f32;
                m.set_f32(e + sprite::ORIGIN, v);
                pc + 4
            }
            22 => {
                let Some(&field) = HALFWORDS.get(usize::from(word >> 12 & 7)) else {
                    log::error!("GAP: ET sprite command 22 of halfword {}", word >> 12 & 7);
                    return None;
                };
                let (h, w) = size_of(d.api.as_deref())?;
                let v = match word & 0xe00 {
                    0 => (f64::from(h.max(w)) / 18.0) as f32,
                    0x400 => (f64::from(w) / 6.0) as f32,
                    _ => {
                        log::error!("GAP: ET sprite command 22 of size {:#x} is not ported", word & 0xe00);
                        return None;
                    }
                };
                let v = v * f32::from(m.u16(e + field) as i16);
                let v = i32::from(v as i32 as i16).max(s16(m, pc + 2)).min(s16(m, pc + 4));
                m.set_u16(e + field, v as u16);
                pc + 6
            }
            23 => {
                let at = e + u32::from(m.u8(pc + 2));
                let slot = m.u8(obj + object::TARGET);
                let handle = self.chrs.get(usize::from(slot)).copied().unwrap_or(0);
                let Some(a) = d.api.as_deref() else {
                    log::error!("GAP: ET sprite command 23 outside the battle is not ported");
                    return None;
                };
                let k = a.chr_scale(handle, slot, in_battle)[1].abs();
                let v = k * m.f32(at);
                m.set_f32(at, v);
                pc + 4
            }
            24 => {
                // The glow of the body's weapon up, or down with the word's first bit.
                let up = word & 0x1000 == 0;
                let i = self.weapon_index(body);
                // (Without one, the place before the table.)
                let was = i.map_or(self.weapon_counters[3] as i8, |i| self.weapon_glow[i]);
                let now = if up { was.saturating_add(1) } else { (i32::from(was) - 1).max(0) as i8 };
                match i {
                    Some(i) => self.weapon_glow[i] = now,
                    None => self.weapon_counters[3] = now as u8,
                }
                pc + 2
            }
            25 => {
                let at = e + u32::from(m.u8(pc + 2));
                let (_, w) = size_of(d.api.as_deref())?;
                let v = m.f32(at) * ((f64::from(w) / 6.0) as f32);
                m.set_f32(at, v);
                pc + 4
            }
            other => {
                log::error!("GAP: ET sprite command {other:#x} is not one the original has");
                return None;
            }
        })
    }
}
