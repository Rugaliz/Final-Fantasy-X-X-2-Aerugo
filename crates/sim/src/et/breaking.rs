//! ET own opcode b (opu2_0582, a70910): the last foe's end (magic 0x246). Its body is taken apart into the sixths of its
//! triangles, a ring closing on it wipes them away, dots of light leave where the ring cuts them, and glints turn
//! about it as points and short lines. The lists live on the effect's op heap, each named by its object's +0xbc.

use super::mdc::op_mul_m;
use super::ops::{chara_scale, deg_get, ftol, no_get, op_malloc, op_random, parent_matrix, rt_m};
use super::{Hooks, Machine, frame, object};
use crate::chr::elements::{IDENTITY, Mat, apply4};
use crate::ppp::sdk::EffectApi;
use crate::ppp::{RenderCall, Space, SpecksDraw, SpecksKind};

/// Where an object keeps its list.
const LIST: u32 = 0xbc;
/// A list's head: how many places it has, and how many things were ever put in it.
const PLACES: u32 = 0;
const PUT: u32 = 4;
const HEAD: u32 = 0x10;

/// A glint (0x20 bytes): its circle's half width, height and depth, its size, its angle and turn, its tail's length,
/// its life, its colour and the frames it still comes up in.
mod glint {
    pub const SIZE: u32 = 0x20;
    pub const PLACE: u32 = 0;
    pub const SCALE: u32 = 0xc;
    pub const ANGLE: u32 = 0x10;
    pub const TURN: u32 = 0x12;
    pub const TAIL: u32 = 0x14;
    pub const LIFE: u32 = 0x16;
    pub const COLOUR: u32 = 0x18;
    pub const COMING: u32 = 0x1c;
}

/// A piece of the body (0x80 bytes): its texture words, whether the ring cuts it (+9), its corners on the texture and in
/// the world, its middle, and each corner's strength.
mod piece {
    pub const HEAD: u32 = 0x40;
    pub const SIZE: u32 = 0x80;
    pub const CUT: u32 = 9;
    pub const UVS: u32 = 0x10;
    pub const STRENGTH: u32 = 0x1c;
    pub const CORNERS: u32 = 0x40;
    pub const MIDDLE: u32 = 0x70;
}

/// A dot (0x30 bytes): its life and strength, its distance from the ring's middle and what that grows by, how far along
/// it went, its speed there and what that grows by, its angle and turn, the ring's middle.
mod dot {
    pub const SIZE: u32 = 0x30;
    pub const LIFE: u32 = 0;
    pub const STRENGTH: u32 = 2;
    pub const FAR: u32 = 8;
    pub const LEAVING: u32 = 0xc;
    pub const ALONG: u32 = 0x10;
    pub const SPEED: u32 = 0x14;
    pub const SPEEDING: u32 = 0x18;
    pub const ANGLE: u32 = 0x1c;
    pub const TURN: u32 = 0x1e;
    pub const MIDDLE: u32 = 0x20;
}

fn sixteenth(v: f32, k: f64) -> f32 {
    (f64::from(v) * k) as f32
}

const PART: f64 = 0.003_906_25;

fn i16_at(m: &Space, at: u32) -> i32 {
    i32::from(m.u16(at) as i16)
}

fn three(m: &Space, at: u32) -> [f32; 3] {
    std::array::from_fn(|k| m.f32(at + 4 * k as u32))
}

fn get_mat(m: &Space, at: u32) -> Mat {
    std::array::from_fn(|k| m.f32(at + 4 * k as u32))
}

/// The opcode by the word's top nibble; the next pc.
pub fn run(
    machine: &mut Machine,
    m: &mut Space,
    ctx: u32,
    pc: u32,
    word: u16,
    api: &mut Option<&mut (dyn EffectApi + '_)>,
    hooks: &mut dyn Hooks,
) -> Option<u32> {
    let obj = m.u32(ctx + frame::OBJECT);
    let heap = m.u32(ctx + 0x3a8);
    let paused = m.u16(ctx + 0x212) != 0;
    let number = m.u16(pc + 2);
    let named = |machine: &Machine, m: &Space, id: u16| no_get(machine, m, ctx + frame::HEADER, obj, id);
    Some(match word >> 12 {
        // The glints' list made.
        0 => {
            let n = i32::from(number as i16) as u32;
            let at = op_malloc(m, heap, n.wrapping_mul(glint::SIZE).wrapping_add(HEAD));
            m.set_u32(obj + LIST, at);
            m.set_u32(at + PLACES, n);
            m.set_u32(at + PUT, 0);
            pc + 4
        }
        // The glints drawn: their circle as wide as the script says (/ 256), as deep as the object's +0x3c.
        1 => {
            let wide = sixteenth(f32::from(number as i16), PART);
            let deep = sixteenth(m.f32(obj + 0x3c), PART);
            let mut own = IDENTITY;
            (own[0], own[5], own[10]) = (wide, wide, deep);
            for k in 0..3 {
                own[12 + k] += m.f32(obj + 0x90 + 4 * k as u32);
            }
            let matrix = op_mul_m(&get_mat(m, parent_matrix(machine, m, ctx, obj)), &own);
            glints(m, m.u32(obj + LIST), m.u8(obj + 0xc2), matrix, paused, hooks);
            pc + 4
        }
        2 => {
            if !paused {
                let list = m.u32(named(machine, m, number) + LIST);
                new_glint(m, list, obj);
            }
            pc + 4
        }
        4 => {
            let slot = m.u8(obj + object::TARGET);
            let body = machine.chr(slot, api);
            let Some(a) = api.as_deref_mut() else { return Some(pc + 2) };
            a.set_texture_base(body, false, -1, 0x3c00);
            a.set_texture_base(body, true, -1, 12000);
            let Some(mesh) = a.whole_mesh(body) else {
                log::error!(
                    "GAP: ET own opcode b 4: body {body:#x}'s PS2 mesh is not read: nothing to break"
                );
                return Some(pc + 2);
            };
            let count: usize = mesh.parts.iter().flat_map(|p| &p.runs).map(Vec::len).sum();
            let at = op_malloc(m, heap, count as u32 * 6 * piece::SIZE + piece::HEAD);
            m.set_u32(obj + LIST, at);
            let size = chara_scale(a, body, slot, 256.0, m.u8(ctx + frame::IN_BATTLE) != 0);
            let stands = rt_m(&size, three(m, obj + 0x30), three(m, obj + 0x90));
            take_apart(m, at, &mesh, &stands);
            pc + 2
        }
        // The pieces drawn in the numbered object's ring. (831300 / 8311d0: the PS2 models' textures loaded again.)
        5 => {
            let ring = named(machine, m, number);
            let list = m.u32(obj + LIST);
            wipe(m, list, ring);
            let body = machine.chr(m.u8(obj + object::TARGET), api);
            let model = api.as_deref().map_or(0, |a| a.chr_model(body));
            let texture = match model {
                0x10b0 => Some((model, [0x100, 0x200])),
                0x10ad | 0x10ae => Some((model, [0x200, 0x200])),
                _ => {
                    log::error!(
                        "GAP: ET own opcode b 5: model {model:#x} has no texture here (the original says so too)"
                    );
                    None
                }
            };
            let (places, colours, uvs) = pieces(m, list);
            hooks.release_render(RenderCall::Specks(Box::new(SpecksDraw {
                object: list,
                ref_index: 0,
                kind: SpecksKind::Pieces { uvs, texture },
                blend: m.u8(obj + 0xc2),
                matrix: get_mat(m, ctx + frame::VIEW),
                places,
                colours,
            })));
            pc + 4
        }
        // The dots' list made, all its places free.
        6 => {
            let n = i32::from(number as i16) as u32;
            let at = op_malloc(m, heap, n.wrapping_mul(dot::SIZE).wrapping_add(HEAD));
            m.set_u32(obj + LIST, at);
            m.set_u32(at + PLACES, n);
            m.set_u32(at + PUT, 0);
            for k in 0..n {
                m.set_u16(at + HEAD + k * dot::SIZE + dot::LIFE, 0);
            }
            pc + 4
        }
        // The dots: new ones where the second object's ring cuts the first's pieces, then all of them on and drawn.
        7 => {
            let from = m.u32(named(machine, m, number) + LIST);
            let matrix = op_mul_m(&get_mat(m, parent_matrix(machine, m, ctx, obj)), &IDENTITY);
            let ring = named(machine, m, m.u16(pc + 4));
            let list = m.u32(obj + LIST);
            if !paused {
                new_dots(m, list, from, obj, ring, hooks.vu());
            }
            let (places, colours) = dots(m, list, paused);
            hooks.release_render(RenderCall::Specks(Box::new(SpecksDraw {
                object: list,
                ref_index: 0,
                kind: SpecksKind::Points,
                blend: m.u8(obj + 0xc2),
                matrix,
                places,
                colours,
            })));
            pc + 6
        }
        // The screen out to white.
        8 => {
            if let Some(a) = api.as_deref_mut() {
                a.screen_fade(1, false, true);
            }
            pc + 2
        }
        _ => pc,
    })
}

/// a73740: a glint put in the list's next place, as its object is now.
fn new_glint(m: &mut Space, list: u32, obj: u32) {
    let places = m.u32(list + PLACES);
    if places == 0 {
        log::error!("GAP: ET own opcode b 2: a list of no places (the original divides by it)");
        return;
    }
    let put = m.u32(list + PUT);
    let g = list + HEAD + put % places * glint::SIZE;
    m.set_f32(g + glint::PLACE + 4, m.f32(obj + 0x94));
    m.set_f32(g + glint::PLACE, sixteenth(m.f32(obj + 0x40), PART));
    m.set_f32(g + glint::PLACE + 8, sixteenth(m.f32(obj + 0x48), PART));
    m.set_f32(g + glint::SCALE, sixteenth(m.f32(obj + 0x3c), 0.0625));
    m.set_u16(g + glint::ANGLE, ftol(m.f32(obj + 0x30)) as u16);
    let turn = ftol(m.f32(obj + 0x34)) as f32;
    m.set_u16(g + glint::TURN, ftol(sixteenth(turn, PART)) as u16);
    m.set_u16(g + glint::TAIL, (ftol(m.f32(obj + 0x38)) as i16).max(0) as u16);
    m.set_u16(g + glint::LIFE, (ftol(m.f32(obj + 0x4c)) + 0x10) as u16);
    m.set_u32(g + glint::COLOUR, m.u32(obj + 0xc8));
    m.set_u8(g + glint::COMING, 8);
    m.set_u32(list + PUT, put.wrapping_add(1));
}

/// InitVFXRenderDataLine (a72b80): the glints a step on (unless paused), those with a tail as lines along their circle,
/// fading to its end, the others as points.
fn glints(m: &mut Space, list: u32, blend: u8, matrix: Mat, paused: bool, hooks: &mut dyn Hooks) {
    let sine = crate::traced_tables::sine();
    let all: Vec<u32> = (0..m.u32(list + PLACES)).map(|k| list + HEAD + k * glint::SIZE).collect();
    let segments = |m: &Space, g: u32| match i16_at(m, g + glint::TAIL) / 16 {
        n if n > 0x3f => 0x20,
        n => n,
    };
    let tails = all.iter().any(|&g| segments(m, g) != 0);
    let (mut points, mut point_colours) = (Vec::new(), Vec::new());
    let mut lines: [crate::ppp::LineRun; 2] = Default::default();
    let mut side = 0;
    for g in all {
        let coming = m.u8(g + glint::COMING) as i8;
        let mut strength = if coming != 0 {
            if !paused {
                m.set_u8(g + glint::COMING, (coming - 1) as u8);
            }
            (8 - i32::from(coming)) * 0x10
        } else {
            let life = i16_at(m, g + glint::LIFE);
            if life == 0 {
                continue;
            }
            if !paused {
                m.set_u16(g + glint::LIFE, (life - 1) as u16);
            }
            if life < 0x10 { life << 3 } else { 0x80 }
        };
        let mut angle = m.u16(g + glint::ANGLE);
        if !paused {
            angle = angle.wrapping_add(m.u16(g + glint::TURN));
        }
        angle &= 0xfff;
        m.set_u16(g + glint::ANGLE, angle);
        let place = three(m, g + glint::PLACE);
        let scale = m.f32(g + glint::SCALE);
        let at = |angle: i32| {
            let (s, c) = (sine[(angle & 0xfff) as usize], sine[((angle + 0x400) & 0xfff) as usize]);
            let on = |v: f32, r: f32| (f64::from(v) * f64::from(r) * f64::from(scale)) as f32;
            [on(s, place[0]), place[1], on(c, place[2])]
        };
        let rgb: [f32; 3] =
            std::array::from_fn(|k| f32::from(m.u8(g + glint::COLOUR + k as u32)) * 0.003_906_25);
        let lit = |strength: i32| [rgb[0], rgb[1], rgb[2], strength as f32 * 0.003_906_25];
        let n = segments(m, g);
        let mut angle = i32::from(angle);
        if n == 0 {
            points.push(at(angle));
            point_colours.push(lit(strength));
            continue;
        }
        if !tails {
            continue;
        }
        let (step, fading) = (i16_at(m, g + glint::TAIL) / n, -0x80 / n);
        let (places, colours, indices) = &mut lines[side];
        for k in 0..n {
            places.push(at(angle));
            colours.push(lit(strength));
            if k > 0 {
                let i = places.len() as u16 - 1;
                indices.extend([i.wrapping_sub(1), i]);
            }
            angle += step;
            strength = (strength + fading).max(0);
        }
        side ^= 1;
    }
    if tails {
        hooks.release_render(RenderCall::Specks(Box::new(SpecksDraw {
            object: list,
            ref_index: 0,
            kind: SpecksKind::Lines(lines),
            blend,
            matrix,
            places: Vec::new(),
            colours: Vec::new(),
        })));
    }
    hooks.release_render(RenderCall::Specks(Box::new(SpecksDraw {
        object: list,
        ref_index: 0x1000,
        kind: SpecksKind::Points,
        blend,
        matrix,
        places: points,
        colours: point_colours,
    })));
}

/// opus_0582_break_make (a71780): each triangle of the body in the world cut into six about its middle.
fn take_apart(m: &mut Space, list: u32, mesh: &crate::chr::solid::Standing, stands: &Mat) {
    let mut at = list + piece::HEAD;
    let mut count = 0u16;
    for part in &mesh.parts {
        let mut bone = part.bone;
        for c in &mut bone[12..15] {
            *c = (f64::from(*c) * 1000.0) as f32;
        }
        let world = op_mul_m(stands, &bone);
        for t in part.runs.iter().flatten() {
            let v = t.vertices.map(|v| {
                let p = part.vertices.get(usize::from(v)).copied().unwrap_or([0.0; 4]);
                apply4(&world, [p[0], p[1], p[2], 1.0])
            });
            let third = |a: f32, b: f32, c: f32| ((f64::from(a) + f64::from(b) + f64::from(c)) / 3.0) as f32;
            let half = |a: f32, b: f32| ((f64::from(a) + f64::from(b)) * 0.5) as f32;
            let mid = |a: usize, b: usize| -> ([f32; 3], [f32; 2]) {
                (
                    std::array::from_fn(|k| half(v[a][k], v[b][k])),
                    std::array::from_fn(|k| half(t.uvs[a][k], t.uvs[b][k])),
                )
            };
            let own = |a: usize| ([v[a][0], v[a][1], v[a][2]], t.uvs[a]);
            let middle: ([f32; 3], [f32; 2]) = (
                std::array::from_fn(|k| third(v[0][k], v[1][k], v[2][k])),
                std::array::from_fn(|k| third(t.uvs[0][k], t.uvs[1][k], t.uvs[2][k])),
            );
            let around = [own(0), mid(0, 1), own(1), mid(1, 2), own(2), mid(2, 0)];
            for k in 0..6 {
                let corners = [middle, around[k], around[(k + 1) % 6]];
                for o in 0..piece::SIZE / 4 {
                    m.set_u32(at + 4 * o, 0);
                }
                for (c, (place, uv)) in corners.iter().enumerate() {
                    let c = c as u32 * 0x10;
                    for (k, v) in uv.iter().enumerate() {
                        m.set_f32(at + piece::UVS + c + 4 * k as u32, *v);
                    }
                    for (k, v) in place.iter().enumerate() {
                        m.set_f32(at + piece::CORNERS + c + 4 * k as u32, *v);
                    }
                }
                for k in 0..3 {
                    let mean = third(corners[0].0[k], corners[1].0[k], corners[2].0[k]);
                    m.set_f32(at + piece::MIDDLE + 4 * k as u32, mean);
                }
                at += piece::SIZE;
                count = count.wrapping_add(1);
            }
        }
    }
    m.set_u16(list, count);
}

/// The ring's part of opus_0582_break_draw (a70d70): a corner's strength by how far it is (in the plane across x) from
/// the ring's middle: none past its radius (+0x30), whole within its width (+0x34) of it, and between them less and less;
/// a piece with a corner there is cut.
fn wipe(m: &mut Space, list: u32, ring: u32) {
    let radius = m.f32(ring + 0x30);
    let width = m.f32(ring + 0x34);
    let inner = (radius - width).max(0.0);
    let slope = if 0.1 <= f64::from(width) { (128.0 / f64::from(width)) as f32 } else { 0.0 };
    let middle = three(m, ring + 0x90);
    for i in 0..u32::from(m.u16(list)) {
        let p = list + piece::HEAD + i * piece::SIZE;
        m.set_u8(p + piece::CUT, 0);
        for c in 0..3 {
            let corner = three(m, p + piece::CORNERS + c * 0x10);
            let (y, z) =
                (f64::from(middle[1]) - f64::from(corner[1]), f64::from(middle[2]) - f64::from(corner[2]));
            let far = (y * y + z * z).sqrt() as f32;
            let strength = if radius <= far {
                0.0
            } else if far <= inner {
                128.0
            } else {
                m.set_u8(p + piece::CUT, 1);
                (radius - far) * slope
            };
            m.set_u8(p + piece::STRENGTH + c * 0x10, ftol(strength) as u8);
        }
    }
}

/// The pieces' corners, their colours and where they are on the texture.
#[allow(clippy::type_complexity)]
fn pieces(m: &Space, list: u32) -> (Vec<[f32; 3]>, Vec<[f32; 4]>, Vec<[f32; 2]>) {
    let mut out = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..u32::from(m.u16(list)) {
        for c in 0..3 {
            let p = list + piece::HEAD + i * piece::SIZE + c * 0x10;
            out.0.push(three(m, p + piece::CORNERS));
            out.1.push([0.5, 0.5, 0.5, f32::from(m.u8(p + piece::STRENGTH)) * 0.003_906_25]);
            out.2.push([m.f32(p + piece::UVS), m.f32(p + piece::UVS + 4)]);
        }
    }
    out
}

/// The first half of opus_0582_dot_draw (a72380): each cut piece adds the object's +0x3c (256ths of a dot), and the
/// dots that makes leave the ring's edge at the piece's angle.
fn new_dots(m: &mut Space, list: u32, from: u32, obj: u32, ring: u32, vu: &mut crate::ppp::VuRand) {
    let places = m.u32(list + PLACES);
    let mut due = 0i32;
    for i in 0..u32::from(m.u16(from)) {
        let p = from + piece::HEAD + i * piece::SIZE;
        if m.u8(p + piece::CUT) == 0 {
            continue;
        }
        due = due.wrapping_add(ftol(m.f32(obj + 0x3c)));
        if due <= 0 {
            continue;
        }
        let new = ((due as u32 - 1) >> 8) + 1;
        due = due.wrapping_sub((new << 8) as i32);
        if places == 0 {
            log::error!("GAP: ET own opcode b 7: a list of no places (the original divides by it)");
            return;
        }
        let middle = three(m, p + piece::MIDDLE);
        for _ in 0..new {
            let put = m.u32(list + PUT);
            let d = list + HEAD + put % places * dot::SIZE;
            m.set_f32(d + dot::ALONG, op_random(vu, 2.0) + middle[0]);
            m.set_f32(d + dot::SPEED, sixteenth(m.f32(obj + 0x40), PART));
            m.set_f32(d + dot::SPEEDING, sixteenth(m.f32(obj + 0x44), 0.000_244_140_625));
            let (angle, _) = deg_get(m.f32(ring + 0x94), m.f32(ring + 0x98), middle[1], middle[2]);
            m.set_f32(d + dot::FAR, (m.f32(ring + 0x30) - m.f32(ring + 0x34)) + op_random(vu, 2.0));
            let leaving = m.f32(obj + 0x48);
            let spread = op_random(vu, sixteenth(leaving, 0.015_625));
            m.set_f32(d + dot::LEAVING, sixteenth(spread + leaving, PART));
            m.set_u16(d + dot::ANGLE, ftol(angle) as u16);
            let turn = ftol(op_random(vu, m.f32(obj + 0x34)) + m.f32(obj + 0x30)) as i16;
            m.set_u16(d + dot::TURN, ftol(sixteenth(f32::from(turn), PART)) as u16);
            for k in 0..4 {
                m.set_u32(d + dot::MIDDLE + 4 * k, m.u32(ring + 0x90 + 4 * k));
            }
            m.set_u16(d + dot::LIFE, ftol(m.f32(obj + 0x4c)) as u16);
            m.set_u32(list + PUT, put.wrapping_add(1));
        }
    }
}

/// Its second half: the dots alive a step on (unless paused), and where they are.
fn dots(m: &mut Space, list: u32, paused: bool) -> (Vec<[f32; 3]>, Vec<[f32; 4]>) {
    let sine = crate::traced_tables::sine();
    let mut out = (Vec::new(), Vec::new());
    for i in 0..m.u32(list + PLACES) {
        let d = list + HEAD + i * dot::SIZE;
        let life = m.u16(d + dot::LIFE);
        if life == 0 {
            continue;
        }
        if !paused {
            m.set_u16(d + dot::ANGLE, m.u16(d + dot::ANGLE).wrapping_add(m.u16(d + dot::TURN)));
            let life = life - 1;
            m.set_u16(d + dot::LIFE, life);
            m.set_f32(d + dot::FAR, m.f32(d + dot::LEAVING) + m.f32(d + dot::FAR));
            let (speed, more) = (m.f32(d + dot::SPEED), m.f32(d + dot::SPEEDING));
            m.set_f32(d + dot::SPEED, more + speed);
            let along = f64::from(more) + f64::from(speed) + f64::from(m.f32(d + dot::ALONG));
            m.set_f32(d + dot::ALONG, along as f32);
            m.set_u8(d + dot::STRENGTH, if life < 0x20 { (life << 2) as u8 } else { 0x80 });
        }
        let angle = usize::from(m.u16(d + dot::ANGLE) & 0xfff);
        let far = f64::from(m.f32(d + dot::FAR));
        let middle = three(m, d + dot::MIDDLE);
        let on = |v: f32, c: f32| (f64::from(v) * far + f64::from(c)) as f32;
        out.0.push([
            middle[0] + m.f32(d + dot::ALONG),
            on(sine[angle], middle[1]),
            on(sine[(angle + 0x400) & 0xfff], middle[2]),
        ]);
        out.1.push([0.5, 0.5, 0.5, f32::from(m.u8(d + dot::STRENGTH)) * 0.003_906_25]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chr::solid::{Standing, StandingPart, Triangle};

    const LIST_AT: u32 = 0x1000;
    const RING: u32 = 0x3000;

    /// One triangle about the ring's middle: six pieces about its own middle; a ring as wide as it leaves them whole, one
    /// that ends short of its corners cuts them, one gone takes them away.
    #[test]
    fn a_ring_wipes_the_pieces() {
        let mut m = Space {
            regions: vec![crate::ppp::Region { base: LIST_AT, bytes: vec![0; 0x3000] }],
            ..Space::default()
        };
        let mut bone = IDENTITY;
        bone[12] = 0.002;
        let mesh = Standing {
            texture: "".into(),
            parts: vec![StandingPart {
                bone,
                vertices: vec![[0.0, 0.0, 30.0, 1.0], [0.0, 30.0, -30.0, 1.0], [0.0, -30.0, -30.0, 1.0]],
                normals: Vec::new(),
                runs: vec![vec![Triangle { vertices: [0, 1, 2], normals: [0; 3], uvs: [[0.0; 2]; 3] }]],
            }],
        };
        take_apart(&mut m, LIST_AT, &mesh, &IDENTITY);
        assert_eq!(m.u16(LIST_AT), 6);
        // (The bone's place in thousandths.)
        let first = LIST_AT + piece::HEAD;
        assert_eq!(three(&m, first + piece::CORNERS), [2.0, 0.0, -10.0]);
        assert_eq!(three(&m, first + piece::CORNERS + 0x10), [2.0, 0.0, 30.0]);
        let strengths =
            |m: &Space| -> Vec<u8> { (0..3).map(|c| m.u8(first + piece::STRENGTH + c * 0x10)).collect() };
        for (radius, want, cut) in [(100.0, [128, 128, 128], 0), (32.0, [128, 25, 128], 1), (0.0, [0; 3], 0)]
        {
            m.set_f32(RING + 0x30, radius);
            m.set_f32(RING + 0x34, 10.0);
            wipe(&mut m, LIST_AT, RING);
            assert_eq!((strengths(&m), m.u8(first + piece::CUT)), (want.to_vec(), cut), "radius {radius}");
        }
    }
}
