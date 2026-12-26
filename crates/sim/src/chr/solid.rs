//! A body's PS2 mesh as plain triangles: what an effect breaks into pieces (the remaster draws its own model, and makes
//! only the pieces from this one).

use super::cloth::{SkinRecord, SkinVertex, skin_records};
use super::elements::{Mat, apply4, mul};

fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(d: &[u8], o: usize) -> Option<usize> {
    d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// Three of a part's vertices, their normals and where each is on the texture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangle {
    pub vertices: [u16; 3],
    pub normals: [u16; 3],
    pub uvs: [[f32; 2]; 3],
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Part {
    pub bone: u16,
    /// The part's vertices at rest (thousandths).
    pub bind: Vec<[f32; 4]>,
    pub normals: Vec<[f32; 4]>,
    /// Its triangles in runs of one texture and one kind of packet.
    pub runs: Vec<Vec<Triangle>>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SolidModel {
    pub parts: Vec<Part>,
    pub skin: Vec<SkinRecord>,
}

/// A vertex of a packet: its place and normal in the part's lists, its place on the texture in sixteenths of a texel.
/// With its top bit set an index is that many vertices back (three corners of 4 thirds each; a normal's counts from one
/// place further on).
fn corner(d: &[u8], at: usize) -> Option<[u16; 4]> {
    let back = |v: u16| 2 * (usize::from(v & 0x7fff) * 4 / 3);
    let v = u16_at(d, at)?;
    let v = if v & 0x8000 != 0 { u16_at(d, at - back(v))? } else { v };
    let n = u16_at(d, at + 2)?;
    let n = if n & 0x8000 != 0 { u16_at(d, (at + 2).checked_sub(4 + back(n))?)? } else { n };
    Some([v, n, u16_at(d, at + 4)?, u16_at(d, at + 6)?])
}

impl SolidModel {
    /// From a `.chr` file: the model block's part list as [`super::cloth::ClothModel::from_chr`] reads it, each part's
    /// triangle packets (+6 the count, +0x10 the list of 12 bytes: the flags (1 strips), a byte, the texture, u16 +4
    /// the count, +8 the data; 842c80, 844370, 845820) and the texture block's sizes (83cdd0, 83d250). None for a model
    /// that keeps its parts in the short records.
    pub fn from_chr(d: &[u8]) -> Option<SolidModel> {
        let model = u32_at(d, 0x10)?;
        let ident = u16_at(d, model + 4)?;
        if ident > 0x830 && ident < 0x1314 {
            return None;
        }
        let textures = u32_at(d, 0x18)?;
        let sizes: Vec<[u16; 2]> = (0..usize::from(u16_at(d, textures + 4)?))
            .map(|k| {
                let at = textures + u32_at(d, textures + 0x14)? + 0x10 * k;
                // (Up to the next power of two.)
                let whole = |v: u16| v.max(1).next_power_of_two();
                Some([whole(u16_at(d, at + 4)?), whole(u16_at(d, at + 6)?)])
            })
            .collect::<Option<_>>()?;
        let list = model + u32_at(d, model + 0x10)?;
        let mut parts = Vec::new();
        for k in 0..usize::from(u16_at(d, model + 6)?) {
            let at = list + k * 0x28;
            let bind_at = model + u32_at(d, at + 8)?;
            let bind = (0..usize::from(u16_at(d, at + 4)?))
                .map(|v| {
                    let c =
                        |c: usize| u16_at(d, bind_at + v * 6 + 2 * c).map_or(0.0, |x| f32::from(x as i16));
                    [c(0), c(1), c(2), 1.0]
                })
                .collect();
            let normals_at = model + u32_at(d, at + 0xc)?;
            let normals = (0..usize::from(u16_at(d, at + 0x16)?))
                .map(|n| {
                    let c =
                        |c: usize| u16_at(d, normals_at + n * 6 + 2 * c).map_or(0.0, |x| f32::from(x as i16));
                    crate::ppp::rcef::vu0_normalize([c(0), c(1), c(2), 1.0])
                })
                .collect();
            let packets = model + u32_at(d, at + 0x10)?;
            let mut runs: Vec<Vec<Triangle>> = Vec::new();
            let mut last = None;
            for j in 0..usize::from(u16_at(d, at + 6)?) {
                let p = packets + 12 * j;
                let head = [*d.get(p)?, *d.get(p + 1)?, *d.get(p + 2)?];
                let size = *sizes.get(usize::from(head[2]))?;
                let mut add = |t: [[u16; 4]; 3]| {
                    if last != Some(head) {
                        runs.push(Vec::new());
                        last = Some(head);
                    }
                    // (Kept as whole 4096ths.)
                    let on = |v: u16, size: u16| {
                        let w = (f64::from(v) * 4096.0 / (f64::from(size) * 16.0)).round_ties_even();
                        f32::from(w as i32 as u16) * 0.000_244_140_62
                    };
                    let uvs = t.map(|c| [on(c[2], size[0]), on(c[3], size[1])]);
                    runs.last_mut()?.push(Triangle {
                        vertices: t.map(|c| c[0]),
                        normals: t.map(|c| c[1]),
                        uvs,
                    });
                    Some(())
                };
                let count = usize::from(u16_at(d, p + 4)?);
                let mut data = model + u32_at(d, p + 8)?;
                if head[0] & 1 == 0 {
                    for i in 0..count / 3 {
                        let c = |c: usize| corner(d, data + 0x18 * i + 8 * c);
                        add([c(0)?, c(1)?, c(2)?])?;
                    }
                    continue;
                }
                for _ in 0..count {
                    let byte = |o: usize| d.get(data + o).copied().map(usize::from);
                    let mut v = data + byte(1)?;
                    for s in 0..byte(2)? {
                        let mut strip: Vec<[u16; 4]> = Vec::new();
                        for i in 0..byte(4 + s)? {
                            strip.push(corner(d, v)?);
                            v += 8;
                            if i > 1 {
                                let (a, b) = if i % 2 == 0 { (i - 1, i - 2) } else { (i - 2, i - 1) };
                                add([strip[a], strip[b], strip[i]])?;
                            }
                        }
                    }
                    data += byte(0)? * 0x10;
                }
            }
            parts.push(Part { bone: u16_at(d, at)?, bind, normals, runs });
        }
        Some(SolidModel { parts, skin: skin_records(d, model)? })
    }

    /// 830450: the bytes each part's copy as PS2 packets takes (842c80 without a place to write to): a head, each run's
    /// head, its triangles, an end.
    pub fn packet_sizes(&self) -> Vec<u32> {
        let run = |r: &Vec<Triangle>| 0x20 + 0x1c * r.len() as u32;
        self.parts.iter().map(|p| 0x30 + p.runs.iter().map(run).sum::<u32>()).collect()
    }

    /// 832110(chr, 1): every part's vertices as the body stands, in its bone's space (thousandths).
    pub fn vertices(&self, elems: &[Mat]) -> Vec<Vec<[f32; 4]>> {
        let mut out: Vec<Vec<[f32; 4]>> = self.parts.iter().map(|p| p.bind.clone()).collect();
        for r in &self.skin {
            let Some(buffer) = out.get_mut(usize::from(r.part)) else { continue };
            let (Some(base), Some(e)) = (elems.get(usize::from(r.base)), elems.get(usize::from(r.bone)))
            else {
                continue;
            };
            let m = mul(&crate::ppp::driver::rigid_inverse(base), e);
            let place = |v: &SkinVertex| {
                let c = v.place.map(|c| f32::from(c) / 1000.0);
                let p = apply4(&m, [c[0], c[1], c[2], 1.0]);
                [p[0] * v.weight * 1000.0, p[1] * v.weight * 1000.0, p[2] * v.weight * 1000.0]
            };
            for v in r.whole.iter().chain(&r.first) {
                if let Some(o) = buffer.get_mut(usize::from(v.vertex)) {
                    let p = place(v);
                    *o = [p[0], p[1], p[2], 1.0];
                }
            }
            for v in &r.added {
                if let Some(o) = buffer.get_mut(usize::from(v.vertex)) {
                    let p = place(v);
                    *o = [o[0] + p[0], o[1] + p[1], o[2] + p[2], o[3]];
                }
            }
        }
        out
    }
}

/// A body's mesh as it stands: its shown parts, and the texture the remaster puts on the pieces.
#[derive(Debug, Clone, PartialEq)]
pub struct Standing {
    pub texture: std::sync::Arc<str>,
    pub parts: Vec<StandingPart>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StandingPart {
    /// The part's bone's element matrix.
    pub bone: Mat,
    pub vertices: Vec<[f32; 4]>,
    /// (At rest: the skin does not turn them.)
    pub normals: Vec<[f32; 4]>,
    pub runs: Vec<Vec<Triangle>>,
}

impl SolidModel {
    /// 803360: the parts not hidden, under the body's element matrices `elems`.
    pub fn standing(&self, elems: &[Mat], hidden: &[bool], model_path: &str) -> Option<Standing> {
        // createU16MeshBreakRenderDataBuffer: <its folder>/tex/d3d11/<its name>.dds.phyre, whatever its materials take.
        let (dir, _) = model_path.split_once("/mdl/")?;
        let name = dir.rsplit('/').next()?;
        let vertices = self.vertices(elems);
        let parts = self.parts.iter().zip(vertices).enumerate();
        Some(Standing {
            texture: format!("{dir}/tex/d3d11/{name}.dds.phyre").into(),
            parts: parts
                .filter(|(k, _)| !hidden.get(*k).copied().unwrap_or(false))
                .map(|(_, (p, vertices))| {
                    Some(StandingPart {
                        bone: *elems.get(usize::from(p.bone))?,
                        vertices,
                        normals: p.normals.clone(),
                        runs: p.runs.clone(),
                    })
                })
                .collect::<Option<_>>()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every triangle of a few models takes vertices its part has and stays on its texture; a model at rest keeps its
    /// skinned vertices near the rest ones.
    #[test]
    fn real_models_give_whole_triangles() {
        let Some(install) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&install).unwrap();
        for id in [1u16, 4, 0x1001, 0x1072, 0x1010] {
            let path = crate::field::chr_path(aerugo_formats::Game::Ffx, id).unwrap();
            let d = vfs.read(&path).unwrap();
            let m = SolidModel::from_chr(&d).unwrap_or_else(|| panic!("{id:#x}"));
            let mut count = 0;
            for p in &m.parts {
                for t in p.runs.iter().flatten() {
                    count += 1;
                    assert!(t.vertices.iter().all(|&v| usize::from(v) < p.bind.len()), "{id:#x} {t:?}");
                    assert!(t.uvs.iter().flatten().all(|u| (0.0..=2.0).contains(u)), "{id:#x} {t:?}");
                }
            }
            assert!(count > 300, "{id:#x}: {count} triangles");
            let written: std::collections::BTreeSet<(u16, u16)> = m
                .skin
                .iter()
                .flat_map(|r| r.whole.iter().chain(&r.first).map(|v| (r.part, v.vertex)))
                .collect();
            let all: usize = m.parts.iter().map(|p| p.bind.len()).sum();
            assert!(written.len() * 10 > all * 9, "{id:#x}: {} of {all} vertices skinned", written.len());
        }
    }
}
