//! The character engine's cloth: the data a PS2 model carries for it and the files beside the remaster's
//! model.
//!
//! A model's part can have cloth groups: sets of the part's vertices the engine moves itself (Ch_Cloth) from
//! the skinned mesh's pinned vertices, a pull down, the wind, a constraint program and the model's colliders.
//! The remaster draws its own meshes from the result: each cloth segment's vertices ride triangles of a
//! group (the `.cdf` lists them).
//!
//! This module reads the data; the layouts are the ones the engine's code walks (Ch_Cloth, Ch_ClothReset, the
//! skin of the cloth parts and the `.cdf`'s reader).

fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn i16_at(d: &[u8], o: usize) -> Option<i16> {
    u16_at(d, o).map(|v| v as i16)
}

fn u32_at(d: &[u8], o: usize) -> Option<usize> {
    d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

fn f32_at(d: &[u8], o: usize) -> Option<f32> {
    d.get(o..o + 4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// One record of a constraint program: two of the group's points and the length between them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Link {
    pub a: i16,
    pub b: i16,
    pub length: f32,
    pub length_squared: f32,
}

/// A run of a constraint program: its kind (1 too long, the second point follows; 2 too long, both move; 3 / 4
/// the same when too short; 5 / 6 always) and its records.
#[derive(Debug, Clone, PartialEq)]
pub struct Constraint {
    pub kind: i16,
    pub links: Vec<Link>,
}

/// A point a group carries besides its vertices: a place on an element of the model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtraPoint {
    pub place: [f32; 4],
    pub element: i16,
}

/// A cloth group of a part.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// How many of its vertices (the first ones) take the skinned mesh's places each frame.
    pub pinned: i16,
    /// The pull down (times the model's scale).
    pub weight: f32,
    /// Its vertices: indices into the part's vertex buffer.
    pub vertices: Vec<u16>,
    pub program: Vec<Constraint>,
    /// The model's colliders that push its free vertices.
    pub colliders: Vec<i16>,
    pub extras: Vec<ExtraPoint>,
    /// What a step keeps of the velocity.
    pub damping: f32,
    /// The last vertices, which skip the colliders.
    pub tail: i16,
}

/// A collider of the model: a sphere (kind 0), a plane (1) or a capsule (2) on an element.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Collider {
    pub radius: f32,
    pub factor: f32,
    pub kind: i16,
    pub element: i16,
    pub length: f32,
    pub centre: [f32; 4],
    pub axis: [f32; 4],
}

/// A vertex of a skin record: its place (thousandths), the part's vertex it writes and its weight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkinVertex {
    pub place: [i16; 3],
    pub vertex: u16,
    pub weight: f32,
}

/// A bone's share of a part's skin: the vertices it places alone, those it places first with a weight, and
/// those it adds to.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkinRecord {
    pub bone: u16,
    pub part: u16,
    pub base: u16,
    pub whole: Vec<SkinVertex>,
    pub first: Vec<SkinVertex>,
    pub added: Vec<SkinVertex>,
}

/// A part of the model with its cloth.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Part {
    pub bone: u16,
    pub vertex_count: u16,
    /// The part's vertices at rest (thousandths).
    pub bind: Vec<[i16; 3]>,
    pub groups: Vec<Group>,
}

impl Part {
    /// The part's vertex buffer as it starts: the rest vertices.
    fn rest_buffer(&self) -> Vec<V4> {
        self.bind.iter().map(|v| [f32::from(v[0]), f32::from(v[1]), f32::from(v[2]), 1.0]).collect()
    }
}

/// What a PS2 model carries for the cloth.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClothModel {
    pub parts: Vec<Part>,
    pub colliders: Vec<Collider>,
    /// The skin records in the model's order (all of them: the cloth parts' are the ones run).
    pub skin: Vec<SkinRecord>,
}

impl ClothModel {
    /// From a `.chr` file: the model block's part list (+0x10, 0x28-byte records: +0 the bone, +4 the vertex
    /// count, +8 the bind vertices, +0x18 the cloth groups' count, +0x1c their offset), its colliders (+0x2c
    /// the count, +0x30 the offset, 0x40 bytes each) and its skin records (+8 the count, +0x14 the list).
    /// None when no part has a group (or the model keeps its parts in the short records, which have none).
    pub fn from_chr(d: &[u8]) -> Option<ClothModel> {
        let model = u32_at(d, 0x10)?;
        let ident = u16_at(d, model + 4)?;
        if ident > 0x830 && ident < 0x1314 {
            return None;
        }
        let part_count = usize::from(u16_at(d, model + 6)?);
        let list = model + u32_at(d, model + 0x10)?;
        let mut parts = Vec::with_capacity(part_count);
        for k in 0..part_count {
            let at = list + k * 0x28;
            let vertex_count = u16_at(d, at + 4)?;
            let group_count = usize::from(u16_at(d, at + 0x18)?);
            let mut part = Part { bone: u16_at(d, at)?, vertex_count, bind: Vec::new(), groups: Vec::new() };
            if group_count != 0 {
                let bind = model + u32_at(d, at + 8)?;
                part.bind = (0..usize::from(vertex_count))
                    .map(|v| {
                        let o = bind + v * 6;
                        Some([i16_at(d, o)?, i16_at(d, o + 2)?, i16_at(d, o + 4)?])
                    })
                    .collect::<Option<_>>()?;
                let groups = model + u32_at(d, at + 0x1c)?;
                part.groups =
                    (0..group_count).map(|g| group(d, model, groups + g * 0x24)).collect::<Option<_>>()?;
            }
            parts.push(part);
        }
        if parts.iter().all(|p| p.groups.is_empty()) {
            return None;
        }
        let collider_count = usize::from(u16_at(d, model + 0x2c)?);
        let colliders_at = model + u32_at(d, model + 0x30)?;
        let colliders = (0..collider_count)
            .map(|c| {
                let a = colliders_at + c * 0x40;
                let v = |o: usize| {
                    Some([f32_at(d, o)?, f32_at(d, o + 4)?, f32_at(d, o + 8)?, f32_at(d, o + 12)?])
                };
                Some(Collider {
                    radius: f32_at(d, a)?,
                    factor: f32_at(d, a + 4)?,
                    kind: i16_at(d, a + 8)?,
                    element: i16_at(d, a + 10)?,
                    length: f32_at(d, a + 0xc)?,
                    centre: v(a + 0x10)?,
                    axis: v(a + 0x20)?,
                })
            })
            .collect::<Option<_>>()?;
        let skin = skin_records(d, model)?;
        Some(ClothModel { parts, colliders, skin })
    }
}

/// The model block's skin records (+8 the count, +0x14 the list).
pub(super) fn skin_records(d: &[u8], model: usize) -> Option<Vec<SkinRecord>> {
    let skin_count = usize::from(u16_at(d, model + 8)?);
    let skin_at = model + u32_at(d, model + 0x14)?;
    let mut skin = Vec::with_capacity(skin_count);
    for k in 0..skin_count {
        let a = skin_at + k * 12;
        let kind = u16_at(d, a + 6)?;
        let (at, bone, part, base) =
            (model + u32_at(d, a + 8)?, u16_at(d, a)?, u16_at(d, a + 2)?, u16_at(d, a + 4)?);
        skin.push(if kind == 0 {
            skin_record_bytes(d, at, bone, part, base)?
        } else {
            skin_record(d, at, bone, part, base)?
        });
    }
    Some(skin)
}

fn group(d: &[u8], model: usize, at: usize) -> Option<Group> {
    let vertex_count = usize::try_from(i16_at(d, at + 0x1c)?).ok()?;
    let vertices_at = model + u32_at(d, at + 8)?;
    let vertices = (0..vertex_count).map(|i| u16_at(d, vertices_at + i * 2)).collect::<Option<_>>()?;
    // The program: runs of a 12-byte head (the kind, the count) and that many 12-byte records, to kind 0.
    let mut program = Vec::new();
    let mut p = model + u32_at(d, at + 0xc)?;
    loop {
        let kind = i16_at(d, p)?;
        if kind == 0 {
            break;
        }
        let count = usize::try_from(i16_at(d, p + 2)?).ok()?;
        p += 12;
        let links = (0..count)
            .map(|i| {
                let o = p + i * 12;
                Some(Link {
                    a: i16_at(d, o)?,
                    b: i16_at(d, o + 2)?,
                    length: f32_at(d, o + 4)?,
                    length_squared: f32_at(d, o + 8)?,
                })
            })
            .collect::<Option<_>>()?;
        p += count * 12;
        program.push(Constraint { kind, links });
    }
    let collider_count = usize::try_from(*d.get(at + 0x12)? as i8).ok()?;
    let colliders_at = model + u32_at(d, at + 0x14)?;
    let colliders = (0..collider_count).map(|i| i16_at(d, colliders_at + i * 2)).collect::<Option<_>>()?;
    let extra_count = usize::try_from(*d.get(at + 0x13)? as i8).ok()?;
    let extras_at = model + u32_at(d, at + 0x20)?;
    let extras = (0..extra_count)
        .map(|i| {
            let o = extras_at + i * 0x20;
            Some(ExtraPoint {
                place: [f32_at(d, o)?, f32_at(d, o + 4)?, f32_at(d, o + 8)?, f32_at(d, o + 12)?],
                element: i16_at(d, o + 0x10)?,
            })
        })
        .collect::<Option<_>>()?;
    Some(Group {
        pinned: i16_at(d, at)?,
        weight: f32_at(d, at + 4)?,
        vertices,
        program,
        colliders,
        extras,
        damping: f32_at(d, at + 0x18)?,
        tail: i16_at(d, at + 0x1e)?,
    })
}

/// A skin record of kind 1 (6ed9e0's layout): u16 n, u16, n × 8 bytes (x, y, z, the vertex); u16 n, n × 10
/// bytes (x, y, z, the vertex, the weight); u16 n, n × 10 bytes again (the added ones).
fn skin_record(d: &[u8], mut o: usize, bone: u16, part: u16, base: u16) -> Option<SkinRecord> {
    let place = |o: usize| Some([i16_at(d, o)?, i16_at(d, o + 2)?, i16_at(d, o + 4)?]);
    let n = usize::from(u16_at(d, o)?);
    o += 4;
    let whole = (0..n)
        .map(|i| {
            let a = o + i * 8;
            Some(SkinVertex { place: place(a)?, vertex: u16_at(d, a + 6)?, weight: 1.0 })
        })
        .collect::<Option<_>>()?;
    o += n * 8;
    let weighted = |o: &mut usize| -> Option<Vec<SkinVertex>> {
        let n = usize::from(u16_at(d, *o)?);
        *o += 2;
        let v = (0..n)
            .map(|i| {
                let a = *o + i * 10;
                Some(SkinVertex {
                    place: place(a)?,
                    vertex: u16_at(d, a + 6)?,
                    weight: f32::from(u16_at(d, a + 8)?) * 0.0001,
                })
            })
            .collect::<Option<_>>()?;
        *o += n * 10;
        Some(v)
    };
    let first = weighted(&mut o)?;
    let added = weighted(&mut o)?;
    Some(SkinRecord { bone, part, base, whole, first, added })
}

/// A skin record of kind 0 (6ee570's layout): u16 n, u16, n × 8 bytes (x, y, z, the vertex); then runs of a
/// head (u16 n — 0xffff ends them —, u16 the vertices' high byte) and n × 8 bytes (x, y, z, a weight byte of
/// 255, the vertex's low byte), the first runs placing and, after the 0xffff head, the next adding.
fn skin_record_bytes(d: &[u8], mut o: usize, bone: u16, part: u16, base: u16) -> Option<SkinRecord> {
    let place = |o: usize| Some([i16_at(d, o)?, i16_at(d, o + 2)?, i16_at(d, o + 4)?]);
    let n = usize::from(u16_at(d, o)?);
    o += 4;
    let whole = (0..n)
        .map(|i| {
            let a = o + i * 8;
            Some(SkinVertex { place: place(a)?, vertex: u16_at(d, a + 6)?, weight: 1.0 })
        })
        .collect::<Option<_>>()?;
    o += n * 8;
    let runs = |o: &mut usize| -> Option<Vec<SkinVertex>> {
        let mut out = Vec::new();
        loop {
            let n = u16_at(d, *o)?;
            let high = usize::from(u16_at(d, *o + 2)?) << 8;
            *o += 4;
            if n == 0xffff {
                return Some(out);
            }
            for i in 0..usize::from(n) {
                let a = *o + i * 8;
                out.push(SkinVertex {
                    place: place(a)?,
                    vertex: (high + usize::from(*d.get(a + 7)?)) as u16,
                    weight: f32::from(*d.get(a + 6)?) / 255.0,
                });
            }
            *o += usize::from(n) * 8;
        }
    };
    let first = runs(&mut o)?;
    let added = runs(&mut o)?;
    Some(SkinRecord { bone, part, base, whole, first, added })
}

/// A triangle of a cloth group as the `.cdf` lists it: three of the part's vertices and its own number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Triangle {
    pub vertices: [i16; 3],
    pub id: u16,
}

/// The `.cdf` beside a remaster model: the cloth's box and each group's triangles.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClothTriangles {
    /// The box's two corners (the file's values × 1000).
    pub min: [f32; 3],
    pub max: [f32; 3],
    /// (the part, the group, its triangles), in the file's order.
    pub groups: Vec<(u16, u16, Vec<Triangle>)>,
}

impl ClothTriangles {
    /// From the file (826340): six floats, then blocks of a head (u16 the part — 0xffff ends —, u16 the group,
    /// i16 the triangle count, two bytes) and 0x20-byte triangles (three u16 vertices, a u16, 24 bytes more).
    pub fn from_cdf(d: &[u8]) -> Option<ClothTriangles> {
        let f = |i: usize| f32_at(d, i * 4).map(|v| v * 1000.0);
        let mut out =
            ClothTriangles { min: [f(0)?, f(1)?, f(2)?], max: [f(3)?, f(4)?, f(5)?], groups: Vec::new() };
        let mut o = 0x18;
        loop {
            let part = u16_at(d, o)?;
            if part == 0xffff {
                break;
            }
            let group = u16_at(d, o + 2)?;
            let count = usize::try_from(i16_at(d, o + 4)?).ok()?;
            o += 8;
            let triangles = (0..count)
                .map(|i| {
                    let a = o + i * 0x20;
                    Some(Triangle {
                        vertices: [i16_at(d, a)?, i16_at(d, a + 2)?, i16_at(d, a + 4)?],
                        id: u16_at(d, a + 6)?,
                    })
                })
                .collect::<Option<_>>()?;
            o += count * 0x20;
            out.groups.push((part, group, triangles));
        }
        Some(out)
    }
}

// ---------------------------------------------------------------------------------------------------------
// The run time.

use super::elements::{Mat, apply4, mul};

type V4 = [f32; 4];

/// A part's cloth at run time (the character's part record: its vertex buffer +8, the cloth's work +0xc, its
/// last place +0x1c, the vertices the cloth owns +0x30, whether it has run +0x34).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PartState {
    /// The part's vertices in its bone's space (thousandths): the skinned mesh's, then the cloth's.
    pub buffer: Vec<V4>,
    /// The vertices the skin writes after the first frame: those of the `.cdf`'s triangles and of the groups.
    pub owned: Vec<bool>,
    pub ran: bool,
    pub last_place: [f32; 3],
    /// Per group: its points' places, then their velocities, then their last places.
    pub work: Vec<Vec<V4>>,
}

/// A body's cloth at run time.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClothState {
    pub parts: Vec<PartState>,
    /// The colliders in the part's space (centre, axis), as the last part left them.
    pub colliders: Vec<(V4, V4)>,
    /// The cloth jobs' own C run-time random numbers (the original runs the cloth on worker threads, whose
    /// rand() state is their own; here one sequence a body).
    pub rand: crate::field::face::CrtRand,
    /// The skin ran with every vertex once (the first frame's).
    skinned: bool,
}

/// What the cloth reads of the world outside the body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Env {
    /// The scene's number as the cloth's special cases know it (DAT 12fbc40).
    pub scene: u32,
    pub story: u16,
    pub battle: bool,
    /// The magic file running (MagicFile_GetMagicId).
    pub magic: i32,
    /// The scene's wind (4036): strength, heading and pitch in degrees.
    pub wind: [f32; 3],
}

/// The cloth settings a new body takes (Ch_Allocate: Ch_ClothEnableGrav(1), 824920 and the table at c495b0):
/// the gravity flag (+0x820 bit 0), a first frame that counts as a reset (+0x810 1), the steps a frame
/// (+0x812) and the cap (+0x81c) by model, and the two factors of the body's own motion (+0x814 / +0x818).
pub fn allocate(chr: &mut super::Chr) {
    let id = chr.u16(0);
    chr.set_u32(0x820, chr.u32(0x820) | 1);
    chr.set_f32(0x81c, if matches!(id, 2 | 3 | 0x2d | 0x66 | 0x67) { 2.0 } else { 0.0 });
    chr.set_u16(0x810, 1);
    chr.set_u16(
        0x812,
        match id {
            1 | 4 | 0x2c | 0x65 | 0x68 | 0x7a | 2 | 3 | 0x2d | 0x66 | 0x67 => 10,
            6 | 0x6a => 0xf,
            7 | 0x6b => 0x14,
            _ => 1,
        },
    );
    let (up, across) = match id {
        2 | 0x29 => (1.0, 0.2),
        6 => (1.6, 0.15),
        7 | 0x6b => (1.0, 0.3),
        0x2b | 0x79 => (1.0, 0.05),
        0x2c | 0x2d | 0x7a | 0x66 => (1.0, 0.1),
        0x6a => (1.6, 0.1),
        _ => (1.0, 0.5),
    };
    chr.set_f32(0x814, up);
    chr.set_f32(0x818, across);
}

impl ClothState {
    /// A body's cloth for its model, as the body's allocation leaves it: the parts' buffers hold the model's
    /// rest vertices as they are (Ch_ModelCreatePacket), the groups' work starts from them (the allocation
    /// ends with the place's reset), and the `.cdf`'s triangles' vertices are the cloth's own.
    pub fn new(chr: &mut super::Chr, model: &ClothModel, triangles: Option<&ClothTriangles>) -> ClothState {
        let mut parts: Vec<PartState> = model
            .parts
            .iter()
            .map(|p| PartState {
                buffer: p.rest_buffer(),
                owned: vec![false; usize::from(p.vertex_count)],
                ran: false,
                last_place: [0.0; 3],
                work: p
                    .groups
                    .iter()
                    .map(|g| vec![[0.0; 4]; (g.vertices.len() + g.extras.len()) * 3])
                    .collect(),
            })
            .collect();
        for (part, _, tris) in triangles.iter().flat_map(|t| t.groups.iter()) {
            let Some(p) = parts.get_mut(usize::from(*part)) else { continue };
            for v in tris.iter().flat_map(|t| t.vertices) {
                if let Some(o) = usize::try_from(v).ok().and_then(|v| p.owned.get_mut(v)) {
                    *o = true;
                }
            }
        }
        let mut state = ClothState {
            parts,
            colliders: vec![([0.0; 4], [0.0; 4]); model.colliders.len()],
            rand: Default::default(),
            skinned: false,
        };
        // Ch_TextureSetup: a body whose model has a part with groups has cloth.
        chr.set_u32(super::FLAGS, chr.u32(super::FLAGS) | 0x20_0000);
        state.reset(chr, model);
        state
    }

    /// Ch_ClothReset (824670): every group's points take the part's buffer's places, their velocities 0, and
    /// the body's next step does not read its own motion (+0x194 bit 0x800000).
    pub fn reset(&mut self, chr: &mut super::Chr, model: &ClothModel) {
        if chr.u32(super::FLAGS) & 0x20_0000 == 0 {
            return;
        }
        for (p, part) in self.parts.iter_mut().zip(&model.parts) {
            for (work, g) in p.work.iter_mut().zip(&part.groups) {
                let n = g.vertices.len() + g.extras.len();
                for (i, &v) in g.vertices.iter().enumerate() {
                    let place = p.buffer.get(usize::from(v)).copied().unwrap_or([0.0; 4]);
                    work[i] = place;
                    work[n + i] = [0.0, 0.0, 0.0, work[n + i][3]];
                    work[2 * n + i] = place;
                }
            }
        }
        chr.set_u32(super::FLAGS, chr.u32(super::FLAGS) | 0x80_0000);
    }

    /// 832110(chr, 0): the PS2 skin of the parts with cloth — each skin record's vertices through
    /// inverse(element[base]) · element[bone] into the part's buffer (thousandths); all of a part's vertices
    /// until its cloth has run, then only the ones the cloth owns.
    pub fn skin(&mut self, model: &ClothModel, elems: &[Mat]) {
        let mut base = (usize::MAX, super::elements::IDENTITY);
        for r in &model.skin {
            let part = usize::from(r.part);
            let Some(state) = self.parts.get_mut(part) else { continue };
            if model.parts.get(part).is_none_or(|p| p.groups.is_empty()) {
                continue;
            }
            let (Some(b), Some(e)) = (elems.get(usize::from(r.base)), elems.get(usize::from(r.bone))) else {
                continue;
            };
            if base.0 != usize::from(r.base) {
                base = (usize::from(r.base), crate::ppp::driver::rigid_inverse(b));
            }
            let m = mul(&base.1, e);
            let only_owned = state.ran;
            let place = |v: &SkinVertex| {
                let p = [
                    f32::from(v.place[0]) / 1000.0,
                    f32::from(v.place[1]) / 1000.0,
                    f32::from(v.place[2]) / 1000.0,
                    1.0,
                ];
                apply4(&m, p)
            };
            for v in &r.whole {
                let i = usize::from(v.vertex);
                if i < state.buffer.len() && (!only_owned || state.owned[i]) {
                    let p = place(v);
                    state.buffer[i] = [p[0] * 1000.0, p[1] * 1000.0, p[2] * 1000.0, 1.0];
                }
            }
            for v in &r.first {
                let i = usize::from(v.vertex);
                if i < state.buffer.len() && (!only_owned || state.owned[i]) {
                    let w = v.weight;
                    let p = place(v);
                    state.buffer[i] = [p[0] * w * 1000.0, p[1] * w * 1000.0, p[2] * w * 1000.0, 1.0];
                }
            }
            for v in &r.added {
                let i = usize::from(v.vertex);
                if i < state.buffer.len() && (!only_owned || state.owned[i]) {
                    let w = v.weight;
                    let p = place(v);
                    let o = &mut state.buffer[i];
                    *o = [o[0] + p[0] * w * 1000.0, o[1] + p[1] * w * 1000.0, o[2] + p[2] * w * 1000.0, o[3]];
                }
            }
        }
        self.skinned = true;
    }
}

fn sub3(a: V4, b: V4) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[2] * b[2] + a[0] * b[0] + a[1] * b[1]
}

/// 824e60: a vector turned by a matrix's first three columns.
fn turn(m: &Mat, v: [f32; 3]) -> V4 {
    std::array::from_fn(|i| v[2] * m[8 + i] + v[1] * m[4 + i] + m[i] * v[0])
}

/// An element's matrix with its place in thousandths (as the cloth reads the elements).
fn in_thousandths(e: &Mat) -> Mat {
    let mut m = *e;
    m[12] *= 1000.0;
    m[13] *= 1000.0;
    m[14] *= 1000.0;
    m
}

/// 845640: an angle brought into ±3.141592 by whole turns.
fn wrap(mut a: f32) -> f32 {
    const HALF: f64 = 3.141_592_025_756_836;
    while f64::from(a) > HALF {
        a = (f64::from(a) - 2.0 * HALF) as f32;
    }
    while f64::from(a) < -HALF {
        a = (f64::from(a) + 2.0 * HALF) as f32;
    }
    a
}

/// 8450d0: the wind's direction from its heading and pitch in degrees.
fn wind_direction(heading: f32, pitch: f32) -> [f32; 3] {
    const HALF: f64 = 3.141_592_025_756_836;
    let p = wrap((f64::from(pitch) * HALF / 180.0) as f32);
    let y = f64::from(p).sin() as f32;
    let h = wrap((f64::from(heading) * HALF / 180.0) as f32);
    let c = f64::from(p).cos() as f32;
    [f64::from(h).sin() as f32 * c, y, f64::from(h).cos() as f32 * c]
}

/// 824b40: by how much a group's colliders are widened (by model, part and group; 1.03 for most).
fn collider_factor(model: u16, motion: u32, scene: u32, part: usize, group: usize) -> f32 {
    let two_scenes = scene == 0x15d || scene == 0x84;
    if model == 6 && part == 3 && group == 0 {
        return if two_scenes { 1.0 } else { 1.05 };
    }
    if model == 3 {
        if part == 4 && group == 0 && scene == 0x107 {
            return 1.165;
        }
        if (part == 1 && group == 1) || (part == 2 && group == 1) {
            return 1.0;
        }
    }
    if model == 0x67 && part == 1 && group == 0 {
        return if motion == 0x67_100b || motion == 0x67_100c { 1.2 } else { 1.0 };
    }
    if (model == 7 && part == 0 && group == 3) || (model == 0x6b && part == 2 && group < 2) {
        return 1.25;
    }
    if scene != 0x17d || model != 0x66 || group > 1 { 1.03 } else { 1.0 }
}

/// A constraint run over a group's points (822890 … 822cf0).
fn constrain(c: &Constraint, points: &mut [V4]) {
    for l in &c.links {
        let (Ok(a), Ok(b)) = (usize::try_from(l.a), usize::try_from(l.b)) else { continue };
        if a >= points.len() || b >= points.len() {
            continue;
        }
        let d = sub3(points[b], points[a]);
        let q = dot3(d, d);
        let set = |p: &mut V4, v: [f32; 3]| {
            p[0] = v[0];
            p[1] = v[1];
            p[2] = v[2];
        };
        let one_sided = |points: &mut [V4]| {
            let k = l.length / f64::from(q).sqrt() as f32;
            let pa = points[a];
            set(&mut points[b], [pa[0] + k * d[0], pa[1] + d[1] * k, pa[2] + k * d[2]]);
        };
        let both = |points: &mut [V4]| {
            let len = f64::from(q).sqrt() as f32;
            let k = ((len - l.length) / len) * 0.5;
            let m = [k * d[0], d[1] * k, k * d[2]];
            let (pa, pb) = (points[a], points[b]);
            set(&mut points[a], [pa[0] + m[0], pa[1] + m[1], pa[2] + m[2]]);
            set(&mut points[b], [pb[0] - m[0], pb[1] - m[1], pb[2] - m[2]]);
        };
        match c.kind {
            1 if l.length_squared < q => one_sided(points),
            2 if l.length_squared < q => both(points),
            3 if q < l.length_squared => one_sided(points),
            4 if q < l.length_squared => both(points),
            5 => {
                if q.abs() <= 1e-5 {
                    let pa = points[a];
                    set(&mut points[b], [pa[0], pa[1], pa[2]]);
                } else {
                    one_sided(points);
                }
            }
            6 => {
                if (f64::from(q).sqrt() as f32).abs() <= 1e-5 {
                    let pb = points[b];
                    set(&mut points[a], [pb[0], pb[1], pb[2]]);
                } else {
                    both(points);
                }
            }
            _ => {}
        }
    }
}

/// Ch_Cloth (822de0): a frame of the body's cloth. `world` is the body's world matrix (+0x1d0), `elems` its
/// element matrices, `scale` the model block's +0x3c (1000 over the model's size). The parts' buffers hold the
/// skinned mesh ([`ClothState::skin`]) coming in and the cloth's vertices going out.
///
/// Not ported, each loud when met: the floor plane of a reset (+0x820 bit 3) and the collider tweak of model 2
/// in scene 0x107.
pub fn step(
    state: &mut ClothState,
    chr: &mut super::Chr,
    model: &ClothModel,
    world: &Mat,
    elems: &[Mat],
    scale: f32,
    env: &Env,
) {
    use super::FLAGS;
    if chr.u32(FLAGS) & 0x20_0000 == 0 || chr.u32(FLAGS) & 0x40_0000 == 0 {
        return;
    }
    let id = chr.u16(0);
    let motion = chr.u32(super::MOTION);
    if chr.u32(0x820) & 8 != 0 {
        chr.set_u32(0x820, chr.u32(0x820) & !4);
        log::error!("GAP: cloth: the floor plane of a reset (+0x820 bit 3) is not ported");
    }
    let (heading, pitch, strength) = if chr.u32(super::FLAGS2) & 2 == 0 {
        (env.wind[1], env.wind[2], env.wind[0])
    } else {
        (chr.f32(0x804), chr.f32(0x808), chr.f32(0x80c))
    };
    let mut strength = strength * scale;
    let wind = wind_direction(heading, pitch);
    let two_scenes = env.scene == 0x15d || env.scene == 0x84;
    if id != 0x4001 && id != 1 && two_scenes && env.story < 2 && 399.0 < strength {
        return;
    }
    if env.scene == 0xc0 {
        strength = 2000.0;
    }
    if env.magic == 0x1b4
        && (id == 0x1120 || id == 0x1154)
        && (motion == 0x3008_101a || motion == 0x3008_101b)
    {
        return;
    }
    let (mut up, mut across) = (chr.f32(0x814), chr.f32(0x818));
    let moved =
        [chr.f32(0x684) - chr.f32(0x694), chr.f32(0x688) - chr.f32(0x698), chr.f32(0x68c) - chr.f32(0x69c)];
    let mut rise = chr.f32(0x10) - chr.f32(0x20);
    let mut speed = f64::from(dot3(moved, moved)).sqrt() as f32;
    let mut cap = 0.0f32;
    let half = chr.u32(0x820) & 2 != 0;
    let threshold = if !env.battle {
        match (speed <= 0.1, half) {
            (true, false) => 0.3,
            (true, true) => 0.15,
            (false, false) => 3.4,
            (false, true) => 1.7,
        }
    } else {
        chr.set_u32(0x820, chr.u32(0x820) & !4);
        speed = 0.0;
        rise = 0.0;
        if id == 3 && (motion == 0x3_10b0 || motion == 0x3_10b1) {
            up = 0.0;
            across = 0.0;
        }
        if chr.f32(0x81c) != 0.0 {
            cap = chr.f32(0x81c);
        }
        17.0
    };
    chr.set_u32(0x820, chr.u32(0x820) & !2);
    let scale_squared = scale * scale;
    let flags = chr.u32(0x820);
    let rise = scale_squared * rise;
    let first = chr.u16(0x810) != 0;
    let frame_steps = i32::from(chr.u16(0x812) as i16);
    let (mut steps, mut big_pull) = (0, false);
    if (id != 6 && id != 7) || !two_scenes || (!first && speed <= threshold && flags & 4 == 0) {
        if first || threshold < speed || flags & 4 != 0 {
            steps = frame_steps;
            big_pull = true;
        }
    } else {
        steps = frame_steps * 2;
    }
    chr.set_u32(0x820, flags & !4);
    let own_motion = chr.u32(FLAGS) & 0x80_0000 == 0;
    let gravity = flags & 1 != 0;
    loop {
        for (k, part) in model.parts.iter().enumerate() {
            if part.groups.is_empty() {
                continue;
            }
            let Some(bone) = elems.get(usize::from(part.bone)) else { continue };
            let Some(p) = state.parts.get_mut(k) else { continue };
            let bone = in_thousandths(bone);
            let part_world = mul(world, &bone);
            let place = [part_world[12], part_world[13], part_world[14]];
            let mut keep_velocity = !first;
            let mut pull = [0.0f32; 3];
            if own_motion {
                let m = [p.last_place[0] - place[0], p.last_place[1] - place[1], p.last_place[2] - place[2]];
                let far = f64::from(dot3(m, m)).sqrt() as f32;
                if far <= threshold {
                    let lift = m[1] * scale_squared;
                    let mut q = (far / 1.7) * (far / 1.7);
                    if cap != 0.0 && chr.f32(0x81c) < q {
                        q = chr.f32(0x81c);
                    }
                    if gravity {
                        pull[1] = (lift + rise) * up;
                    }
                    pull[0] = scale_squared * m[0] * q * across;
                    pull[2] = q * across * scale_squared * m[2];
                } else {
                    steps = frame_steps;
                    keep_velocity = false;
                    big_pull = true;
                }
            }
            p.last_place = place;
            let to_part = crate::ppp::driver::rigid_inverse(&part_world);
            for (c, w) in model.colliders.iter().zip(state.colliders.iter_mut()) {
                let Some(e) = usize::try_from(c.element).ok().and_then(|e| elems.get(e)) else { continue };
                if c.kind == 2 || c.kind == 1 {
                    w.1 = turn(e, [c.axis[0], c.axis[1], c.axis[2]]);
                }
                let at = apply4(&mul(world, &in_thousandths(e)), c.centre);
                let mut centre = apply4(&to_part, at);
                centre[0] *= scale_squared;
                centre[1] *= scale_squared;
                centre[2] *= scale_squared;
                w.0 = centre;
            }
            let from_bone = crate::ppp::driver::rigid_inverse(&bone);
            for (g, group) in part.groups.iter().enumerate() {
                let Some(work) = p.work.get_mut(g) else { continue };
                let vertices = group.vertices.len();
                let n = vertices + group.extras.len();
                let damping = if keep_velocity { group.damping } else { 0.0 };
                if !p.ran {
                    for &v in &group.vertices {
                        if let Some(o) = p.owned.get_mut(usize::from(v)) {
                            *o = true;
                        }
                    }
                }
                let gust = (state.rand.rand() % 1000) as f32 * strength;
                let mut force = [gust * wind[0] + pull[0], 0.0, gust * wind[2] + pull[2]];
                force[1] = if big_pull {
                    scale * 100.0 * 1000.0
                } else {
                    group.weight * scale + wind[1] * gust + pull[1]
                };
                force[1] += group.weight * scale;
                let force = turn(&to_part, force);
                for (j, e) in group.extras.iter().enumerate() {
                    let Some(m) = usize::try_from(e.element).ok().and_then(|i| elems.get(i)) else {
                        continue;
                    };
                    work[vertices + j] = apply4(&mul(&from_bone, &in_thousandths(m)), e.place);
                }
                let pinned = usize::try_from(group.pinned).unwrap_or(0).min(vertices);
                for (point, &v) in work.iter_mut().zip(&group.vertices).take(pinned) {
                    *point = p.buffer.get(usize::from(v)).copied().unwrap_or([0.0; 4]);
                }
                for i in pinned..vertices {
                    if keep_velocity {
                        let v = work[n + i];
                        work[i][0] += v[0] + force[0];
                        work[i][1] += v[1] + force[1];
                        work[i][2] += v[2] + force[2];
                    } else {
                        work[i][0] += force[0];
                        work[i][1] += force[1];
                        work[i][2] += force[2];
                    }
                }
                for run in &group.program {
                    constrain(run, &mut work[..n]);
                }
                if env.scene == 0x107 && (0x532..0x53d).contains(&env.story) && id == 2 && k == 2 && g == 2 {
                    // (Auron in kami0100: this group's first two colliders lower.)
                    for (&c, down) in group.colliders.iter().zip([2700.0, 1600.0]) {
                        if let Some(w) = usize::try_from(c).ok().and_then(|c| state.colliders.get_mut(c)) {
                            w.0[1] = (f64::from(w.0[1]) + down) as f32;
                        }
                    }
                }
                let tail = usize::try_from(group.tail).unwrap_or(0).min(vertices);
                let factor = collider_factor(id, motion, env.scene, k, g);
                for i in pinned..vertices {
                    if i < vertices - tail {
                        for &ci in &group.colliders {
                            let Ok(ci) = usize::try_from(ci) else { continue };
                            let (Some(c), Some(w)) = (model.colliders.get(ci), state.colliders.get(ci))
                            else {
                                continue;
                            };
                            let reach = factor * c.radius;
                            let reach_squared = c.factor * factor * factor;
                            let d = sub3(work[i], w.0);
                            let axis = [w.1[0], w.1[1], w.1[2]];
                            match c.kind {
                                0 => {
                                    let q = dot3(d, d);
                                    if q < reach_squared {
                                        let len = f64::from(q).sqrt() as f32;
                                        let out = reach - len;
                                        work[i][0] += (d[0] / len) * out;
                                        work[i][1] += (d[1] / len) * out;
                                        work[i][2] += out * (d[2] / len);
                                    }
                                }
                                2 => {
                                    let along = dot3(d, axis);
                                    let on = [along * axis[0], axis[1] * along, along * axis[2]];
                                    let off = [d[0] - on[0], d[1] - on[1], d[2] - on[2]];
                                    let along = c.length * along;
                                    let q = along * along + dot3(off, off);
                                    if q < reach_squared {
                                        let k = reach / f64::from(q).sqrt() as f32;
                                        work[i][0] = w.0[0] + k * d[0];
                                        work[i][1] = w.0[1] + d[1] * k;
                                        work[i][2] = w.0[2] + k * d[2];
                                    }
                                }
                                1 => {
                                    let side = dot3(d, axis);
                                    if side < 0.0 {
                                        let side = side * 1.2;
                                        work[i][0] -= side * axis[0];
                                        work[i][1] -= axis[1] * side;
                                        work[i][2] -= side * axis[2];
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    work[i][3] = 1.0;
                    let at = work[i];
                    if let Some(o) = p.buffer.get_mut(usize::from(group.vertices[i])) {
                        *o = at;
                    }
                    let last = work[2 * n + i];
                    work[n + i][0] = (at[0] - last[0]) * damping;
                    work[n + i][1] = (at[1] - last[1]) * damping;
                    work[n + i][2] = (at[2] - last[2]) * damping;
                    work[2 * n + i] = at;
                }
            }
            p.ran = true;
        }
        let more = steps != 0;
        steps -= 1;
        big_pull = false;
        if !more {
            break;
        }
    }
    chr.set_u32(FLAGS, chr.u32(FLAGS) & !0x80_0000);
    chr.set_u16(0x810, 0);
}

// ---------------------------------------------------------------------------------------------------------
// The remaster's meshes on the cloth.

/// How a vertex of a remaster cloth segment rides the cloth: a triangle of its group (0xffff: none, the
/// vertex stays skinned), its three weights there and, when it stands off the triangle (`off`), its height
/// along the triangle's normal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VertexMap {
    pub off: bool,
    pub triangle: u16,
    pub height: f32,
    pub weights: [f32; 3],
}

/// A remaster mesh segment drawn from the cloth: where it is in the model, the PS2 part and the group id it
/// names (`m_clothmodelIndex`, `m_clothIndex`), and its vertices' maps.
#[derive(Debug, Clone, PartialEq)]
pub struct SegmentMap {
    pub mesh: usize,
    pub segment: usize,
    pub part: u16,
    pub group: u16,
    pub vertices: Vec<VertexMap>,
}

/// 829870: whether a triangle (by its number) is one a segment's vertices may ride, by model, part, group and
/// the segment's sub-id (its group id / 100).
fn triangle_allowed(model: u16, part: u16, group: u16, sub: u16, id: u16) -> bool {
    let t = id / 100;
    if model == 3 {
        if part == 2 && group == 2 {
            return t == 1;
        }
    } else if model == 0x67 && part == 1 && group == 1 {
        return t == 1;
    }
    if sub == 0 || u32::from(id) == u32::from(sub) * 100 + u32::from(group) {
        return true;
    }
    let tail = |sub: u16, t: u16| match sub {
        2 => matches!(t, 2 | 0xd | 0xf | 0x15 | 0x10 | 0xb),
        0xc => matches!(t, 4 | 0xc | 0x13),
        0x12 => matches!(t, 0x12 | 3 | 7 | 10),
        5 => matches!(t, 5 | 8),
        _ => true,
    };
    match model {
        2 => match (part, group) {
            (0, _) => true,
            (2, 0xc) => {
                if (sub == 2 || sub == 4) && t != 2 && t != 4 {
                    false
                } else if sub != 1 && sub != 3 {
                    true
                } else {
                    t == 1 || t == 3
                }
            }
            (2, 0xd) => {
                if (sub == 1 || sub == 2) && t != 1 && t != 2 {
                    false
                } else if sub != 3 && sub != 4 {
                    true
                } else {
                    t == 3 || t == 4
                }
            }
            _ => false,
        },
        4 => {
            if part != 0 || group != 10 || ((1..=9).contains(&sub) && (t == 0 || t > 9)) {
                false
            } else if !(10..=18).contains(&sub) {
                true
            } else {
                (10..0x13).contains(&t)
            }
        }
        7 => {
            if part != 0 {
                false
            } else if group == 6 {
                if sub == 1 { matches!(t, 1 | 6 | 0x11 | 9 | 0xe | 0x14) } else { tail(sub, t) }
            } else if group == 2 {
                match sub {
                    1 => t == 1 || t == 4,
                    2 => t == 2 || t == 5,
                    3 => t == 3 || t == 6,
                    _ => true,
                }
            } else {
                false
            }
        }
        0x29 => {
            if part != 0 || group != 6 {
                false
            } else if sub == 1 {
                matches!(t, 1 | 6 | 7 | 9 | 0xe | 0x14)
            } else {
                tail(sub, t)
            }
        }
        0x68 => {
            if part != 2 || group != 0xc {
                false
            } else if sub == 2 {
                !(3..=10).contains(&t)
            } else if sub != 9 {
                true
            } else {
                (3..0xb).contains(&t)
            }
        }
        _ => false,
    }
}

/// 8316d0: the groups whose remaster vertices all stand off their triangles.
fn stands_off(model: u16, part: u16, group_id: u16) -> bool {
    let g = group_id;
    (model == 0x66 && part == 2 && matches!(g, 10 | 0xb | 8))
        || (model == 4 && matches!(g, 10 | 9))
        || (model == 0x68 && g == 10)
        || (model == 7 && g == 6)
        || (model == 3 && ((part == 1 && g == 1) || (part == 2 && matches!(g, 1 | 2))))
        || (model == 0x67 && part == 1 && matches!(g, 1 | 0))
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// What InsideTriangle reads of a part and one of its groups.
struct MapGroup<'a> {
    model: u16,
    part: u16,
    group: u16,
    /// The part's bind vertices and the matrix they go through (the part's bone's element matrix at rest, its
    /// place in thousandths), when the model has skin records.
    bind: &'a [[i16; 3]],
    rest: Option<&'a Mat>,
    triangles: &'a [Triangle],
}

/// InsideTriangle (828c10): the triangle of the group a place (thousandths, model space) rides — the nearest
/// to its plane among those the place's weights fall in (within −0.1 … 1.1, widened by 0.2 a round, one more
/// round after the first find taking a triangle 15 times nearer) —, its weights there and its signed
/// distance from the plane. None when no triangle takes it in 50 rounds.
fn inside_triangle(g: &MapGroup<'_>, place: [f32; 3], sub: u16) -> Option<(u16, [f32; 3], f32)> {
    let count = g.triangles.len().min(0x300);
    let mut weights = vec![[0.0f32; 3]; count];
    let mut distance = vec![0.0f32; count];
    let mut height = vec![0.0f32; count];
    let allowed: Vec<bool> =
        g.triangles[..count].iter().map(|t| triangle_allowed(g.model, g.part, g.group, sub, t.id)).collect();
    for (i, t) in g.triangles[..count].iter().enumerate() {
        if !allowed[i] {
            continue;
        }
        let vertex = |k: usize| -> Option<[f32; 3]> {
            let b = g.bind.get(usize::try_from(t.vertices[k]).ok()?)?;
            let v = [f32::from(b[0]), f32::from(b[1]), f32::from(b[2]), 1.0];
            let v = match g.rest {
                Some(m) => apply4(m, v),
                None => v,
            };
            Some([v[0], v[1], v[2]])
        };
        let (Some(v0), Some(v1), Some(v2)) = (vertex(0), vertex(1), vertex(2)) else { continue };
        let e1 = [v1[0] - v0[0], v1[1] - v0[1], v1[2] - v0[2]];
        let e2 = [v2[0] - v0[0], v2[1] - v0[1], v2[2] - v0[2]];
        let n = cross3(e1, e2);
        let above = dot3(n, place) - dot3(n, v0);
        let nn = dot3(n, n);
        let t_along = above / nn;
        let squared = t_along * above;
        let foot = [place[0] - n[0] * t_along, place[1] - n[1] * t_along, place[2] - n[2] * t_along];
        let far = f64::from(squared).sqrt() as f32;
        height[i] = if t_along <= 0.0 { -far } else { far };
        let a = v0[2] * v2[1] - v0[1] * v2[2];
        let b = v1[1] * v2[2] - v2[1] * v1[2];
        let det = v0[0] * b + v1[0] * a + v2[0] * (v1[2] * v0[1] - v1[1] * v0[2]);
        let (w0, w1) = if det.abs() <= 1e-5 {
            let len = f64::from(nn).sqrt() as f32;
            let unit = [n[0] / len, n[1] / len, n[2] / len];
            let whole = dot3(unit, n);
            let p0 = [v0[0] - foot[0], v0[1] - foot[1], v0[2] - foot[2]];
            let p1 = [v1[0] - foot[0], v1[1] - foot[1], v1[2] - foot[2]];
            let p2 = [v2[0] - foot[0], v2[1] - foot[1], v2[2] - foot[2]];
            (dot3(unit, cross3(p1, p2)) / whole, dot3(unit, cross3(p2, p0)) / whole)
        } else {
            let inv = 1.0 / det;
            (
                inv * (foot[0] * b
                    + foot[2] * (v1[0] * v2[1] - v2[0] * v1[1])
                    + foot[1] * (v1[2] * v2[0] - v1[0] * v2[2])),
                ((v2[0] * v0[1] - v2[1] * v0[0]) * foot[2]
                    + a * foot[0]
                    + (v2[2] * v0[0] - v2[0] * v0[2]) * foot[1])
                    * inv,
            )
        };
        weights[i] = [w0, w1, (1.0 - w0) - w1];
        distance[i] = squared;
    }
    let (mut low, mut high) = (-0.1f32, 1.1f32);
    let mut pass = 0;
    let mut best: Option<usize> = None;
    let mut nearest = f32::from_bits(0x4e80_0000);
    for _ in 0..0x32 {
        if pass == 0 {
            nearest = f32::from_bits(0x4e80_0000);
        }
        for i in 0..count {
            if !allowed[i] || !weights[i].iter().all(|&w| w <= high && low <= w) {
                continue;
            }
            if pass == 1 {
                if distance[i] * 15.0 < nearest {
                    nearest = distance[i];
                    pass = 2;
                    best = Some(i);
                }
            } else if distance[i] < nearest {
                nearest = distance[i];
                best = Some(i);
            }
        }
        if best.is_some() {
            if pass != 0 {
                break;
            }
            pass = 1;
        }
        low -= 0.2;
        high += 0.2;
    }
    best.map(|i| (i as u16, weights[i], height[i]))
}

/// What the mapping reads of a remaster cloth segment: where it is, the part and group id it names, its
/// vertices' places at rest and its cloth stream's values as loaded.
#[derive(Debug, Clone, PartialEq)]
pub struct SegmentSource {
    pub mesh: usize,
    pub segment: usize,
    pub part: u16,
    pub group: u16,
    pub places: Vec<[f32; 3]>,
    pub values: Vec<[f32; 3]>,
}

/// Ch_PreCalcActiveClothMesh (827e90) for one segment, with no cached mapping: each vertex's triangle. A
/// vertex whose loaded cloth values are all at most 0.3 is not on the cloth; one with x (or z) at least 0.3
/// and y and z under 0.3 — or any in a group that stands off (8316d0) — stands off its triangle; the others
/// lie on a triangle of the plain group (the id's last two digits). `rest` are the model's element matrices
/// at rest.
pub fn map_segment(
    id: u16,
    model: &ClothModel,
    triangles: &ClothTriangles,
    rest: &[Mat],
    source: &SegmentSource,
) -> SegmentMap {
    let none = VertexMap { off: false, triangle: 0xffff, height: 0.0, weights: [0.0; 3] };
    let mut out = SegmentMap {
        mesh: source.mesh,
        segment: source.segment,
        part: source.part,
        group: source.group,
        vertices: vec![none; source.places.len()],
    };
    let Some(part) = model.parts.get(usize::from(source.part)) else { return out };
    let group_index = source.group % 100;
    if usize::from(group_index) >= part.groups.len() {
        return out;
    }
    let Some((_, _, tris)) = triangles.groups.iter().find(|(p, g, _)| *p == source.part && *g == group_index)
    else {
        return out;
    };
    let rest_matrix = rest.get(usize::from(part.bone)).map(in_thousandths);
    let g = MapGroup {
        model: id,
        part: source.part,
        group: group_index,
        bind: &part.bind,
        rest: if model.skin.is_empty() { None } else { rest_matrix.as_ref() },
        triangles: tris,
    };
    let special = id == 0x66 && source.part == 2 && source.group == 10;
    for (i, (place, value)) in source.places.iter().zip(&source.values).enumerate() {
        let place = [place[0] * 1000.0, place[1] * 1000.0, place[2] * 1000.0];
        let (mut x, y, z) = (value[0].abs(), value[1].abs(), value[2].abs());
        let mut small_x = x <= 0.3;
        if special && !(0.3 <= y && 0.3 <= z) {
            x = 0.1;
            small_x = true;
        }
        if small_x && y <= 0.3 && z <= 0.3 {
            continue;
        }
        let entry = if 0.3 <= x || 0.3 <= z {
            if (y < 0.3 && z < 0.3) || stands_off(id, source.part, source.group) {
                inside_triangle(&g, place, source.group / 100).map(|(t, w, h)| VertexMap {
                    off: true,
                    triangle: t,
                    height: h,
                    weights: w,
                })
            } else {
                inside_triangle(&g, place, source.group / 100).map(|(t, w, _)| VertexMap {
                    off: false,
                    triangle: t,
                    height: 0.0,
                    weights: w,
                })
            }
        } else {
            inside_triangle(&g, place, 0).map(|(t, w, _)| VertexMap {
                off: false,
                triangle: t,
                height: 0.0,
                weights: w,
            })
        };
        match entry {
            Some(e) => out.vertices[i] = e,
            None => out.vertices[i] = VertexMap { off: 0.3 <= x || 0.3 <= z, ..none },
        }
    }
    out
}

/// Ch_CalcActiveClothMesh (82dbc0) for one segment: its vertices' cloth places (the part's bone's space,
/// thousandths) from the part's buffer — the triangle's corners by the weights, and for a vertex that stands
/// off, along the triangle's normal by its height (× 1.1; × 3 for model 1's part 0 group 2). Vertices not on
/// the cloth stay 0.
pub fn segment_places(
    id: u16,
    triangles: &ClothTriangles,
    state: &ClothState,
    map: &SegmentMap,
) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0f32; 3]; map.vertices.len()];
    let group_index = map.group % 100;
    let (Some(part), Some((_, _, tris))) = (
        state.parts.get(usize::from(map.part)),
        triangles.groups.iter().find(|(p, g, _)| *p == map.part && *g == group_index),
    ) else {
        return out;
    };
    let all_off = stands_off(id, map.part, map.group);
    let reach = if id == 1 && map.part == 0 && group_index == 2 { 3.0 } else { 1.1f32 };
    for (o, v) in out.iter_mut().zip(&map.vertices) {
        if v.triangle == 0xffff {
            continue;
        }
        let Some(t) = tris.get(usize::from(v.triangle)) else { continue };
        let corner = |k: usize| {
            usize::try_from(t.vertices[k]).ok().and_then(|i| part.buffer.get(i)).map(|p| [p[0], p[1], p[2]])
        };
        let (Some(a), Some(b), Some(c)) = (corner(0), corner(1), corner(2)) else { continue };
        let w = v.weights;
        let at = [
            c[0] * w[2] + b[0] * w[1] + w[0] * a[0],
            c[1] * w[2] + b[1] * w[1] + w[0] * a[1],
            c[2] * w[2] + b[2] * w[1] + w[0] * a[2],
        ];
        *o = if !all_off && !v.off {
            at
        } else {
            let n = cross3([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
            let k = v.height * (1.0 / f64::from(dot3(n, n)).sqrt() as f32) * reach;
            [at[0] + k * n[0], at[1] + n[1] * k, at[2] + k * n[2]]
        };
    }
    out
}

// ---------------------------------------------------------------------------------------------------------
// A model's cloth as the game runs it.

/// Everything a model's cloth needs: the PS2 model's data, the `.cdf`'s triangles, the remaster segments'
/// maps and the model block's cloth scale (+0x3c: 1000 over its size).
#[derive(Debug, Clone, PartialEq)]
pub struct ClothData {
    pub id: u16,
    pub model: ClothModel,
    pub triangles: ClothTriangles,
    pub maps: Vec<SegmentMap>,
    pub scale: f32,
}

/// What a frame of a body's cloth gives the draw: per PS2 part with cloth the matrix that takes a cloth place
/// to the body's model space as the remaster draws it (the part's bone's element matrix, its place in
/// thousandths, over a thousand: the body's World, which has the model's size in it, × this is the shaders' ClothWorld), and per
/// remaster cloth segment its vertices' cloth places.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClothDraw {
    pub parts: Vec<Option<Mat>>,
    /// (the mesh, the segment, the PS2 part, the places).
    pub segments: Vec<(usize, usize, u16, Vec<[f32; 3]>)>,
}

impl ClothData {
    /// A model's cloth from its files: the PS2 model (`chr`), the `.cdf` beside the remaster's model and that
    /// model's cluster (its cloth segments' rest places and loaded cloth values). `rest` are the model's
    /// element matrices at rest, `size` its block's. None when the model has no cloth; a
    /// model with cloth and no `.cdf`, or no cloth segment, is reported.
    pub fn load(
        id: u16,
        chr: &[u8],
        cdf: Option<&[u8]>,
        cluster: Option<&aerugo_formats::phyre::Cluster>,
        rest: &[Mat],
        size: f32,
    ) -> Option<ClothData> {
        let model = ClothModel::from_chr(chr)?;
        let Some(triangles) = cdf.and_then(ClothTriangles::from_cdf) else {
            log::error!("GAP: cloth: model {id:#x} has cloth groups and no .cdf: its cloth is not run");
            return None;
        };
        let meshes = cluster.and_then(|c| aerugo_formats::mesh::read_model(c).ok().map(|m| (c, m)));
        let Some((cluster, hd)) = meshes else {
            log::error!("GAP: cloth: model {id:#x}'s remaster model was not read: its cloth is not run");
            return None;
        };
        let mut maps = Vec::new();
        for (m, mesh) in hd.meshes.iter().enumerate() {
            for (s, seg) in mesh.segments.iter().enumerate() {
                let Some((part, group)) = seg.cloth else { continue };
                let (Some(places), Some(values)) = (seg.positions(), seg.stream("Color")) else {
                    log::error!(
                        "GAP: cloth: model {id:#x} mesh {m} segment {s} has no place or cloth stream"
                    );
                    continue;
                };
                let p = aerugo_formats::mesh::stream_floats(cluster, places);
                let v = aerugo_formats::mesh::stream_floats(cluster, values);
                let byte = matches!(values.format, aerugo_formats::mesh::VertexFormat::U8x4);
                let per =
                    if matches!(values.format, aerugo_formats::mesh::VertexFormat::F32x3) { 3 } else { 4 };
                let source = SegmentSource {
                    mesh: m,
                    segment: s,
                    part,
                    group,
                    places: p.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(),
                    values: v
                        .chunks_exact(per)
                        .map(|c| {
                            if byte { [c[0] / 255.0, c[1] / 255.0, c[2] / 255.0] } else { [c[0], c[1], c[2]] }
                        })
                        .collect(),
                };
                maps.push(map_segment(id, &model, &triangles, rest, &source));
            }
        }
        // 63a810 skips the segments whose cloth indices (+0x20 / +0x24) are 0xffff: a model with cloth groups and no
        // such segment (f021) keeps its cloth object with no cloth in it; Ch_Cloth still steps, nothing draws it.
        log::info!(
            "cloth: model {id:#x}: {} groups, {} cloth segments, {} of {} vertices on the cloth",
            model.parts.iter().map(|p| p.groups.len()).sum::<usize>(),
            maps.len(),
            maps.iter().flat_map(|m| &m.vertices).filter(|v| v.triangle != 0xffff).count(),
            maps.iter().map(|m| m.vertices.len()).sum::<usize>(),
        );
        Some(ClothData { id, model, triangles, maps, scale: 1000.0 / size })
    }

    /// A frame of a body's cloth (the draw's set-up and the cloth job: 832110, Ch_Cloth,
    /// Ch_CalcActiveClothMesh, 8314c0's matrices): the skin of the cloth parts, the solver, then what the draw
    /// takes.
    pub fn frame(
        &self,
        state: &mut ClothState,
        chr: &mut super::Chr,
        world: &Mat,
        elems: &[Mat],
        env: &Env,
    ) -> ClothDraw {
        state.skin(&self.model, elems);
        step(state, chr, &self.model, world, elems, self.scale, env);
        let parts = self
            .model
            .parts
            .iter()
            .map(|p| {
                if p.groups.is_empty() {
                    return None;
                }
                let mut m = in_thousandths(elems.get(usize::from(p.bone))?);
                for c in 0..4 {
                    for r in 0..3 {
                        m[c * 4 + r] *= 0.001;
                    }
                }
                Some(m)
            })
            .collect();
        let segments = self
            .maps
            .iter()
            .map(|map| {
                (map.mesh, map.segment, map.part, segment_places(self.id, &self.triangles, state, map))
            })
            .collect();
        ClothDraw { parts, segments }
    }
}
