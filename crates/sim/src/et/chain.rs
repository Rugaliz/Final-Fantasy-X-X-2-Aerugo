//! Chains of sprites (opcode 4a): the trail behind an object, drawn along the places it has been (opp_anm_sippo, draw
//! kind 0xa), and drool hanging from one (opp_anm_yodare, kind 0x11: the Chocobo Eater's), whose links fall and
//! drag after the point above them, down to the ground.

use super::draw::Drawing;
use super::ops::{self, get_mat, point_through};
use super::{Machine, frame, header, object};
use crate::chr::elements::Mat;
use crate::ppp::{FieldSprite, RenderCall, ShapeFieldDraw, Space, SpriteDraw};

pub(super) const TRAIL: u8 = 0xa;
pub(super) const DROOL: u8 = 0x11;

/// The object's words: the chain, the shape, its pieces by time, how many.
const CHAIN: u32 = 0xbc;
const SHAPE: u32 = 0xd4;
const PIECES: u32 = 0xe0;
const PIECE_COUNT: u32 = 0xe8;
/// The shapes' time, and its step a frame.
const TIME: u32 = 0xe4;
const TIME_STEP: u32 = 0x200;
/// The object a drool takes its looks at the end from, and how far over the ground it stops (sixteenths; 10000: nowhere).
const TIP: u32 = 0xa8;
const FLOOR: u32 = 0xaa;

/// A chain's words, then its ring of points (16 bytes each: the place and how far along the ring it lies).
#[allow(clippy::module_inception)]
mod chain {
    pub const FLAGS: u32 = 2;
    pub const SIZE: u32 = 4;
    pub const NEWEST: u32 = 6;
    pub const COUNT: u32 = 8;
    pub const OWNER: u32 = 0xa;
    pub const POINTS: u32 = 0x10;
    /// FLAGS: how far each point lies is kept.
    pub const MEASURED: u16 = 0x8000;
}

fn vec4(m: &Space, at: u32) -> [f32; 4] {
    std::array::from_fn(|k| m.f32(at + 4 * k as u32))
}

fn set_vec4(m: &mut Space, at: u32, v: [f32; 4]) {
    for (k, v) in v.into_iter().enumerate() {
        m.set_f32(at + 4 * k as u32, v);
    }
}

fn point_at(points: u32, i: u16, size: u16) -> u32 {
    points + if size == 0 { 0 } else { u32::from(i % size) * 0x10 }
}

/// 7e6110: `place` the chain's newest point, or (`oldest`, while there is room) its last; the distances again.
pub(super) fn add_point(m: &mut Space, c: u32, place: [f32; 4], oldest: bool, owner: u16) {
    let (size, count) = (m.u16(c + chain::SIZE), m.u16(c + chain::COUNT));
    let points = c + chain::POINTS;
    if !oldest {
        let newest = m.u16(c + chain::NEWEST).wrapping_add(1);
        m.set_u16(c + chain::NEWEST, newest);
        set_vec4(m, point_at(points, newest, size), place);
        if count < size {
            m.set_u16(c + chain::COUNT, count + 1);
        }
        if owner != 0 {
            m.set_u16(c + chain::OWNER, owner);
        }
    } else if count < size {
        let mut newest = m.u16(c + chain::NEWEST);
        let at = if count == 0 {
            newest = newest.wrapping_add(1);
            m.set_u16(c + chain::NEWEST, newest);
            points
        } else {
            point_at(points, newest.wrapping_sub(count), size)
        };
        set_vec4(m, at, place);
        m.set_u16(c + chain::COUNT, count + 1);
    }
    if m.u16(c + chain::FLAGS) & chain::MEASURED == 0 {
        return;
    }
    let mut i = m.u16(c + chain::NEWEST);
    let mut at = point_at(points, i, size);
    m.set_f32(at + 0xc, 0.0);
    let mut far = 0.0f32;
    for _ in 1..m.u16(c + chain::COUNT) {
        i = i.wrapping_sub(1);
        let next = point_at(points, i, size);
        far += distance(vec4(m, at), vec4(m, next));
        m.set_f32(next + 0xc, far);
        at = next;
    }
}

fn distance(a: [f32; 4], b: [f32; 4]) -> f32 {
    let d: [f32; 3] = std::array::from_fn(|k| b[k] - a[k]);
    f64::from(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() as f32
}

/// Opcode 4a (81b9b0): the object a chain of the shape `shape` (OEF2 kind 4), `size` points long; a drool's points all
/// start at the object.
pub(super) fn make(m: &mut Space, heap: u32, obj: u32, shape: u32, size: u16, drool: bool) {
    m.set_u32(obj + SHAPE, shape);
    m.set_u32(obj + 0xc0, 0x48_0080);
    m.set_u32(obj + 0xc4, 0);
    let frames = m.u16(shape + 6) as i16;
    let entry = |k: i16| shape + 0x10 + 8 * k as u32;
    let time: i32 = (0..frames).map(|k| i32::from(m.u16(entry(k) + 2) as i16)).sum();
    m.set_u16(obj + PIECE_COUNT, (time / 0x100) as u16);
    let points = u32::from(size) * 0x10;
    let links = if drool { points } else { 0 };
    let words = ((time / 0x100) as u32 * 4 + 0xf) & 0x7fff_fff0;
    let c = ops::op_malloc(m, heap, words + links + points + 0x10);
    m.set_u32(obj + CHAIN, c);
    set_vec4(m, c, [0.0; 4]);
    m.set_u16(c + chain::FLAGS, chain::MEASURED | 1);
    m.set_u16(c + chain::SIZE, size);
    m.set_u16(c + chain::NEWEST, 0xffff);
    let mut at = c + chain::POINTS + points + links;
    m.set_u32(obj + PIECES, at);
    for k in 0..frames {
        let pieces = shape.wrapping_add(m.u16(entry(k)) as i16 as u32);
        let shown = i32::from(m.u16(entry(k) + 2) as i16);
        for _ in (0..shown).step_by(0x100) {
            m.set_u32(at, pieces);
            at += 4;
        }
    }
    if drool {
        m.set_u8(obj + 0xbb, DROOL);
        let place = vec4(m, obj + 0x90);
        for k in 0..u32::from(size) {
            add_point(m, c, place, false, 0);
            set_vec4(m, c + chain::POINTS + points + k * 0x10, place);
        }
    } else {
        m.set_u8(obj + 0xbb, TRAIL);
    }
}

/// The sprites along a chain: their first and how many, the way between two, their size, colour and time from the first,
/// each with its change to the next.
struct Along {
    skipped: i32,
    count: i32,
    apart: f32,
    size: (f32, f32),
    colour: [(f32, f32); 4],
    time: (u32, u32),
}

impl Along {
    /// `total` sprites less the first `looks(+0x4c)`, from the looks of the object `from` to those of `to`; the run of
    /// `looks` is `length` long at most.
    fn of(m: &Space, looks: u32, from: u32, to: u32, unit: f64, length: f32) -> Option<Along> {
        let total = m.f32(looks + 0x30);
        let whole = ops::ftol(total);
        if whole <= 0 {
            return None;
        }
        let skipped = ops::ftol(m.f32(looks + 0x4c));
        if whole - skipped <= 0 {
            return None;
        }
        Some(Along {
            skipped,
            count: whole - skipped,
            apart: 0.0,
            size: (0.0, 0.0),
            colour: std::array::from_fn(|k| {
                let c = |o: u32| f32::from(m.u8(o + 0xc8 + k as u32));
                let step = (c(to) - c(from)) / whole as f32;
                (step * skipped as f32 + c(from), step)
            }),
            time: (0, (ops::ftol(m.f32(looks + 0x38)) as u32).wrapping_mul(-2i32 as u32)),
        })
        .map(|mut a| {
            a.apart = unit as f32;
            if a.apart <= 0.0 {
                a.apart = 0.0;
            } else if length < total * a.apart {
                a.apart = length / total;
            }
            a
        })
    }

    /// The first's size `from` changing by `step`, `skipped` of them on.
    fn sized(mut self, from: f32, step: f32) -> Along {
        self.size = (from - self.skipped as f32 * step, step);
        self
    }
}

impl Machine {
    /// The sprites of `a` along `points` (a ring of `size`, `known` of them) from the point `first` back.
    #[allow(clippy::too_many_arguments)]
    fn along(
        &self,
        m: &Space,
        obj: u32,
        mut a: Along,
        points: u32,
        size: u16,
        known: u16,
        first: u16,
        world: &Mat,
    ) -> Vec<FieldSprite> {
        let lift = m.u16(obj + 0xc6) as i16;
        let shape = m.u32(obj + SHAPE);
        let frames = m.u16(shape + 6) as i16;
        let mut out = Vec::new();
        let (mut at, mut passed, mut far) = (first, 0u16, 0.0f32);
        for slot in 0..a.count {
            let mut next = point_at(points, at.wrapping_sub(1), size);
            while m.f32(next + 0xc) < far {
                at = at.wrapping_sub(1);
                passed += 1;
                if known <= passed {
                    return out;
                }
                next = point_at(points, at.wrapping_sub(1), size);
            }
            let (from, to) = (vec4(m, point_at(points, at, size)), vec4(m, next));
            let length = distance(from, to);
            let on = far - from[3];
            let place: [f32; 4] = std::array::from_fn(|k| match k {
                3 => 1.0,
                _ if length == 0.0 => from[k],
                _ => (on * (to[k] - from[k])) / length + from[k],
            });
            let scale = (f64::from(a.size.0) * 0.000_244_140_625) as f32;
            let mut matrix: Mat = [0.0; 16];
            (matrix[0], matrix[5], matrix[10]) = (scale, scale, scale);
            matrix[12..16].copy_from_slice(&point_through(world, [place[0], place[1], place[2]]));
            let work_matrix = (lift != 0).then(|| {
                let mut w = matrix;
                w[14] += f32::from(lift) * 0.0625;
                w
            });
            let count = u32::from(m.u16(obj + PIECE_COUNT)).max(1);
            let pieces = m.u32(m.u32(obj + PIECES) + (a.time.0 >> 8) % count * 4);
            let of = |k: i16| shape.wrapping_add(m.u16(shape + 0x10 + 8 * k as u32) as i16 as u32);
            out.push(FieldSprite {
                frame: (0..frames).find(|&k| of(k) == pieces).unwrap_or(0) as u16,
                colour: a.colour.map(|c| ops::ftol(c.0) as u8),
                matrix,
                work_matrix,
                slot: slot as u32,
                age: 0,
            });
            for c in &mut a.colour {
                c.0 += c.1;
            }
            a.size.0 -= a.size.1;
            a.time.0 = a.time.0.wrapping_add(a.time.1);
            far += a.apart;
        }
        out
    }

    /// The blend a new entry of the object's shape takes: its first frame's first piece's.
    fn chain_blend(m: &Space, obj: u32) -> u32 {
        let pieces = m.u32(m.u32(obj + PIECES));
        crate::ppp::programs::blend_state(m.u8(pieces.wrapping_add(m.u32(pieces + 4)) + 4))
    }

    /// The object's time on (that of `clock`'s object), unless its shape stands still.
    fn chain_time(m: &mut Space, obj: u32, clock: u32) {
        let flags = m.u16(obj + 0xc0) & 0x4000;
        m.set_u16(obj + 0xc0, flags);
        if flags == 0 {
            let t = m.u32(clock + TIME).wrapping_add(TIME_STEP);
            m.set_u32(clock + TIME, t);
        }
    }

    /// Opp_anm_sippo: each sprite an entry of its own, from the newest place back.
    pub(super) fn draw_trail_chain(&mut self, d: &mut Drawing, obj: u32) {
        let m = &mut *d.m;
        let c = m.u32(obj + CHAIN);
        let count = m.u16(c + chain::COUNT);
        if m.u8(obj + 0xb3) & self.part_mask(m.u8(obj + object::TARGET)) != 0 || count == 0 {
            return;
        }
        let owner =
            m.u32(d.ctx + frame::HEADER + header::OBJECTS) + u32::from(m.u16(c + chain::OWNER)) * 0x100;
        let (size, newest) = (m.u16(c + chain::SIZE), m.u16(c + chain::NEWEST));
        let points = c + chain::POINTS;
        let oldest = point_at(points, newest.wrapping_sub(count).wrapping_add(1), size);
        let apart = f64::from(m.f32(obj + 0x34)) * 0.003_906_25;
        let Some(mut a) = Along::of(m, obj, owner, obj, apart, m.f32(oldest + 0xc)) else { return };
        a.time.0 = m.u32(obj + TIME);
        let step = (m.f32(owner + 0x3c) - m.f32(obj + 0x3c)) / m.f32(obj + 0x30);
        let a = a.sized(m.f32(owner + 0x3c), step);
        let world = get_mat(m, ops::parent_matrix(self, m, d.ctx, obj));
        let (shape, create) = (m.u32(obj + SHAPE), Self::chain_blend(m, obj));
        for s in self.along(m, obj, a, points, size, count, newest, &world) {
            d.out.push(RenderCall::Sprite(Box::new(SpriteDraw {
                index: obj + s.slot,
                shape,
                frame: s.frame,
                param_flags: 0x80 << 16,
                colour: s.colour,
                matrix: s.matrix,
                work_matrix: s.work_matrix,
                create,
            })));
        }
        Self::chain_time(m, obj, obj);
    }

    /// Opp_anm_yodare: the links fall (by the tip object's +0x40..) and are drawn back to a link's length from the one above, none under
    /// the ground; with all of them on it the object's +0xb0 takes 1. Then the sprites along them, one entry.
    pub(super) fn draw_drool(&mut self, d: &mut Drawing, obj: u32) {
        let m = &mut *d.m;
        let slot = m.u8(obj + object::TARGET);
        if m.u8(obj + 0xb3) & self.part_mask(slot) != 0 {
            return;
        }
        let tip = ops::no_get(self, m, d.ctx + frame::HEADER, obj, m.u16(obj + TIP));
        let c = m.u32(obj + CHAIN);
        let over = m.u16(obj + FLOOR) as i16;
        let floor = if over < 10000 {
            let ground = d.api.as_deref().map_or(0.0, |a| a.chr_ground(a.chr_handle(slot)));
            (f64::from(ground) + f64::from(over) * 0.0625) as f32
        } else {
            65536.0
        };
        let size = m.u16(c + chain::SIZE);
        let links = c + chain::POINTS + u32::from(size) * 0x10;
        let link = (f64::from(m.f32(obj + 0x4c)) / f64::from(size) * 0.0625) as f32;
        let fall: [f32; 3] = std::array::from_fn(|k| m.f32(tip + 0x40 + 4 * k as u32) * 0.003_906_25);
        let mut landed = 0;
        let mut above = vec4(m, point_at(c + chain::POINTS, m.u16(c + chain::NEWEST), size));
        above[3] = 0.0;
        if floor < above[1] {
            above[1] = floor;
            landed += 1;
        }
        let mut at = links + (u32::from(size) - 1) * 0x10;
        set_vec4(m, at, above);
        let mut far = link;
        for _ in 1..size {
            at -= 0x10;
            let p = vec4(m, at);
            let way: [f32; 3] = std::array::from_fn(|k| (p[k] + fall[k]) - above[k]);
            let way = crate::ppp::rcef::vu0_normalize([way[0], way[1], way[2], 0.0]);
            let mut p: [f32; 4] = std::array::from_fn(|k| way[k] * link + above[k]);
            p[3] = far;
            if floor <= p[1] {
                p[1] = floor;
                landed += 1;
            }
            set_vec4(m, at, p);
            above = p;
            far += link;
        }
        if i32::from(size) <= landed {
            let v = m.u16(obj + 0xb0) | 1;
            m.set_u16(obj + 0xb0, v);
        }
        let apart = f64::from(m.f32(tip + 0x34) / m.f32(tip + 0x30)) * 0.0625;
        let Some(mut a) = Along::of(m, tip, obj, tip, apart, m.f32(links + 0xc)) else { return };
        a.time.0 = m.u32(obj + TIME);
        let step = (m.f32(obj + 0x3c) - m.f32(tip + 0x3c)) / m.f32(tip + 0x30);
        let a = a.sized(m.f32(obj + 0x3c), step);
        let world = get_mat(m, ops::parent_matrix(self, m, d.ctx, obj));
        let sprites = self.along(m, obj, a, links, size, m.u16(c + chain::COUNT), size - 1, &world);
        d.out.push(RenderCall::ShapeField(Box::new(ShapeFieldDraw {
            object: obj,
            ref_index: 0,
            shape: m.u32(obj + SHAPE),
            flags: 0x80,
            create: Self::chain_blend(m, obj),
            sprites,
        })));
        Self::chain_time(m, obj, tip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ring of three takes a fourth point over its first, and each point knows how far it lies from the newest.
    #[test]
    fn a_chain_measures_its_points() {
        let mut m = Space::default();
        let c = 0x1000;
        m.regions.push(crate::ppp::Region { base: c, bytes: vec![0; 0x40] });
        m.set_u16(c + chain::FLAGS, chain::MEASURED);
        m.set_u16(c + chain::SIZE, 3);
        m.set_u16(c + chain::NEWEST, 0xffff);
        for x in [0.0, 1.0, 3.0, 7.0] {
            add_point(&mut m, c, [x, 0.0, 0.0, 1.0], false, 0);
        }
        assert_eq!((m.u16(c + chain::NEWEST), m.u16(c + chain::COUNT)), (3, 3));
        let points = c + chain::POINTS;
        assert_eq!(vec4(&m, point_at(points, 3, 3)), [7.0, 0.0, 0.0, 0.0]);
        assert_eq!(vec4(&m, point_at(points, 2, 3)), [3.0, 0.0, 0.0, 4.0]);
        assert_eq!(vec4(&m, point_at(points, 1, 3)), [1.0, 0.0, 0.0, 6.0]);
    }
}
