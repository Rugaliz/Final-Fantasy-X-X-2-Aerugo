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

/// A vertex of a skin record: its place (thousandths), the part's vertex it writes and its weight (of 10000).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkinVertex {
    pub place: [i16; 3],
    pub vertex: u16,
    pub weight: u16,
}

/// A bone's share of a part's skin: the vertices it places alone, those it places first with a weight, and
/// those it adds to.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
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
        let skin_count = usize::from(u16_at(d, model + 8)?);
        let skin_at = model + u32_at(d, model + 0x14)?;
        let mut skin = Vec::with_capacity(skin_count);
        for k in 0..skin_count {
            let a = skin_at + k * 12;
            let kind = u16_at(d, a + 6)?;
            if kind == 0 {
                log::error!("GAP: cloth: a skin record of kind 0 (6ee570's layout) is not read");
                return None;
            }
            skin.push(skin_record(
                d,
                model + u32_at(d, a + 8)?,
                u16_at(d, a)?,
                u16_at(d, a + 2)?,
                u16_at(d, a + 4)?,
            )?);
        }
        Some(ClothModel { parts, colliders, skin })
    }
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
            Some(SkinVertex { place: place(a)?, vertex: u16_at(d, a + 6)?, weight: 10000 })
        })
        .collect::<Option<_>>()?;
    o += n * 8;
    let weighted = |o: &mut usize| -> Option<Vec<SkinVertex>> {
        let n = usize::from(u16_at(d, *o)?);
        *o += 2;
        let v = (0..n)
            .map(|i| {
                let a = *o + i * 10;
                Some(SkinVertex { place: place(a)?, vertex: u16_at(d, a + 6)?, weight: u16_at(d, a + 8)? })
            })
            .collect::<Option<_>>()?;
        *o += n * 10;
        Some(v)
    };
    let first = weighted(&mut o)?;
    let added = weighted(&mut o)?;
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
