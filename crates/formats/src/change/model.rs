//! Models and motions as glTF: out of the game's files, and back into them.
//!
//! A model goes out as it stands in its file: every part (a segment of a mesh) with its own material, whose name is what
//! brings the part home again (`mesh0_part3`), the skeleton, the textures, and the motions as animations. The game's
//! models stand on their heads and are ten times as large as people: a node over all of it turns and shrinks them, and is
//! seen through on the way back.

use std::collections::HashMap;

use glam::{Mat3, Mat4, Quat, Vec3};
use serde_json::{Value, json};

use super::cluster::ClusterWriter;
use super::gltf::{Document, Writer};
use crate::mesh::{Mesh, Model, Segment, VertexFormat, read_model, segment_indices, stream_floats};
use crate::motion::{Channel, Motion, MotionGroup, ps2_joint};
use crate::phyre::{Cluster, ObjectId};
use crate::skeleton::{Skeleton, read_skeleton};

/// How the game's space stands in the file: turned right side up, a tenth of the size.
fn game_to_file() -> Mat4 {
    Mat4::from_scale(Vec3::splat(0.1)) * Mat4::from_rotation_x(std::f32::consts::PI)
}

/// What one of the game's motions is called as an animation (in a model's file with its motion file's name before it:
/// `resident0_group0_motion3`).
pub fn motion_name(group: usize, number: usize) -> String {
    format!("group{group}_motion{number}")
}

fn part_name(mesh: usize, part: usize) -> String {
    format!("mesh{mesh}_part{part}")
}

/// A material's name back to its mesh and part (what programs put behind a name, `.001`, does not count).
fn part_of(name: &str) -> Option<(usize, usize)> {
    let (mesh, part) = name.trim().strip_prefix("mesh")?.split_once("_part")?;
    let digits = part.find(|c: char| !c.is_ascii_digit()).unwrap_or(part.len());
    Some((mesh.parse().ok()?, part[..digits].parse().ok()?))
}

/// A mesh's skin: the joints its parts use, each with its bind matrix's number; and each part's own numbering of them.
fn skin_joints(mesh: &Mesh) -> (Vec<(u16, u16)>, Vec<Vec<u16>>) {
    let mut joints: Vec<(u16, u16)> = Vec::new();
    let parts = mesh
        .segments
        .iter()
        .map(|s| {
            let number = |&(h, m): &(u16, u16)| {
                let k = joints.iter().position(|&(j, _)| j == h).unwrap_or_else(|| {
                    joints.push((h, m));
                    joints.len() - 1
                });
                k as u16
            };
            s.skin_bones.iter().map(number).collect()
        })
        .collect();
    (joints, parts)
}

fn vec3s(v: &[f32], width: usize) -> Vec<Vec3> {
    v.chunks_exact(width).map(|c| Vec3::new(c[0], c[1], c[2])).collect()
}

/// A model on its way out.
pub struct Export<'a> {
    pub name: &'a str,
    pub cluster: &'a Cluster,
    /// A texture's picture by its asset name, as a PNG file.
    pub picture: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// The motions by their names (see [`motion_name`]).
    pub motions: Vec<(String, Motion)>,
    /// What the motions' lengths are multiplied by.
    pub motion_scale: f32,
}

impl std::fmt::Debug for Export<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Export").field("name", &self.name).finish_non_exhaustive()
    }
}

impl Export<'_> {
    /// The `.glb` file.
    pub fn write(&self) -> Result<Vec<u8>, String> {
        let model = read_model(self.cluster).map_err(|e| e.to_string())?;
        let mut w = Writer::default();
        w.json["asset"]["extras"] = json!({ "motion_scale": self.motion_scale });
        let mut pictures: HashMap<String, Option<usize>> = HashMap::new();
        let mut top = Vec::new();
        // The nodes of the first skeleton's joints, which the motions move.
        let mut moved: Option<(Skeleton, Vec<usize>)> = None;
        for (m, mesh) in model.meshes.iter().enumerate() {
            let skeleton = read_skeleton(self.cluster, mesh.mesh);
            let (joints, numbering) = skin_joints(mesh);
            let mut primitives = Vec::new();
            for (s, seg) in mesh.segments.iter().enumerate() {
                let material = self.material(&mut w, &mut pictures, mesh, (m, s), seg);
                if let Some(p) = primitive(&mut w, self.cluster, seg, &numbering[s], material) {
                    primitives.push(p);
                }
            }
            if primitives.is_empty() {
                continue;
            }
            let shape = w.push(
                "meshes",
                json!({ "name": format!("mesh{m} {}", mesh.name), "primitives": primitives }),
            );
            let mut node = json!({ "name": format!("mesh{m}"), "mesh": shape });
            match skeleton.filter(|_| !joints.is_empty()) {
                Some(sk) => {
                    let nodes = joint_nodes(&mut w, &sk, &mut top);
                    let binds: Vec<f32> = joints
                        .iter()
                        .flat_map(|&(_, b)| {
                            sk.inverse_bind.get(usize::from(b)).copied().unwrap_or(crate::mesh::IDENTITY)
                        })
                        .collect();
                    let binds = w.floats(&binds, 16, false);
                    let all: Vec<usize> =
                        joints.iter().filter_map(|&(h, _)| nodes.get(usize::from(h)).copied()).collect();
                    let skin = w.push("skins", json!({ "joints": all, "inverseBindMatrices": binds }));
                    node["skin"] = json!(skin);
                    moved.get_or_insert((sk, nodes));
                }
                None => node["matrix"] = json!(mesh.world),
            }
            top.push(w.push("nodes", node));
        }
        if let Some((sk, nodes)) = &moved {
            for (name, motion) in &self.motions {
                animation(&mut w, sk, nodes, motion, name, self.motion_scale);
            }
        }
        let matrix = game_to_file().to_cols_array();
        let root = w.push("nodes", json!({ "name": self.name, "children": top, "matrix": matrix }));
        w.json["scenes"][0]["nodes"] = json!([root]);
        Ok(w.finish())
    }

    fn material(
        &self,
        w: &mut Writer,
        pictures: &mut HashMap<String, Option<usize>>,
        mesh: &Mesh,
        (m, s): (usize, usize),
        seg: &Segment,
    ) -> usize {
        let asset = mesh.materials.get(seg.material as usize).and_then(|x| x.base_texture());
        let picture = asset.and_then(|asset| {
            *pictures.entry(asset.to_owned()).or_insert_with(|| {
                let name = asset.rsplit('/').next().unwrap_or(asset).trim_end_matches(".dds");
                Some(w.picture(name, &(self.picture)(asset)?))
            })
        });
        let mut look = json!({ "metallicFactor": 0.0, "roughnessFactor": 1.0 });
        if let Some(p) = picture {
            look["baseColorTexture"] = json!({ "index": p });
        }
        w.push(
            "materials",
            json!({
                "name": part_name(m, s), "pbrMetallicRoughness": look,
                "alphaMode": "MASK", "alphaCutoff": 0.25, "doubleSided": true,
            }),
        )
    }
}

fn primitive(
    w: &mut Writer,
    cluster: &Cluster,
    seg: &Segment,
    numbering: &[u16],
    material: usize,
) -> Option<Value> {
    let mut attributes = serde_json::Map::new();
    let positions = stream_floats(cluster, seg.positions()?);
    let vertices = positions.len() / 3;
    attributes.insert("POSITION".into(), json!(w.floats(&positions, 3, true)));
    if let Some(n) = seg.normals() {
        let unit: Vec<f32> = vec3s(&stream_floats(cluster, n), 3)
            .into_iter()
            .flat_map(|n| n.try_normalize().unwrap_or(Vec3::Y).to_array())
            .collect();
        attributes.insert("NORMAL".into(), json!(w.floats(&unit, 3, false)));
    }
    let mut sets: Vec<_> = seg.streams.iter().filter(|s| s.semantic == "ST").collect();
    sets.sort_by_key(|s| s.set);
    for (k, s) in sets.into_iter().enumerate() {
        let width = s.format.size() / 4;
        let uv: Vec<f32> = stream_floats(cluster, s).chunks_exact(width).flat_map(|c| [c[0], c[1]]).collect();
        attributes.insert(format!("TEXCOORD_{k}"), json!(w.floats(&uv, 2, false)));
    }
    if let Some((joints, weights)) = skin(cluster, seg) {
        let numbers: Vec<u16> =
            joints.iter().map(|&j| numbering.get(usize::from(j)).copied().unwrap_or(0)).collect();
        attributes.insert("JOINTS_0".into(), json!(w.shorts(&numbers, 4)));
        attributes.insert("WEIGHTS_0".into(), json!(w.floats(&weights.concat(), 4, false)));
    }
    let indices: Vec<u32> =
        segment_indices(cluster, seg).into_iter().filter(|&i| (i as usize) < vertices).collect();
    if indices.is_empty() || !indices.len().is_multiple_of(3) {
        return None;
    }
    let indices = w.words(&indices);
    Some(json!({ "attributes": attributes, "indices": indices, "material": material, "mode": 4 }))
}

/// Each vertex's four joints (by the part's own numbers) and their weights, which make one together; one after another.
fn skin(cluster: &Cluster, seg: &Segment) -> Option<(Vec<u16>, Vec<[f32; 4]>)> {
    let (j, w) = (seg.stream("SkinIndices")?, seg.stream("SkinWeights")?);
    let width = |f: VertexFormat| if f == VertexFormat::U8x4 { 4 } else { f.size() / 4 };
    let four = |c: &[f32]| -> [f32; 4] { std::array::from_fn(|k| c.get(k).copied().unwrap_or(0.0)) };
    let joints: Vec<[f32; 4]> = stream_floats(cluster, j).chunks_exact(width(j.format)).map(four).collect();
    let given = width(w.format);
    let bytes = if w.format == VertexFormat::U8x4 { 255.0 } else { 1.0 };
    let mut weights: Vec<[f32; 4]> = stream_floats(cluster, w).chunks_exact(given).map(four).collect();
    let mut numbers = Vec::with_capacity(joints.len() * 4);
    for (j, w) in joints.iter().zip(&mut weights) {
        *w = w.map(|v| v / bytes);
        if given == 3 {
            w[3] = (1.0 - w[0] - w[1] - w[2]).max(0.0);
        }
        let sum: f32 = w.iter().sum();
        *w = if sum > 0.0 { w.map(|v| v / sum) } else { [1.0, 0.0, 0.0, 0.0] };
        // (glTF wants no joint named without a weight.)
        numbers.extend((0..4).map(|k| if w[k] > 0.0 { j[k] as u16 } else { 0 }));
    }
    Some((numbers, weights))
}

/// The skeleton's joints as nodes in its rest pose: each joint's node.
fn joint_nodes(w: &mut Writer, sk: &Skeleton, top: &mut Vec<usize>) -> Vec<usize> {
    let nodes: Vec<usize> = (0..sk.len())
        .map(|i| {
            let (scale, turn, at) =
                Mat4::from_cols_array(&sk.default_pose[i]).to_scale_rotation_translation();
            let name = sk.names.get(i).cloned().unwrap_or_else(|| format!("joint{i}"));
            w.push(
                "nodes",
                json!({
                    "name": name, "translation": at.to_array(),
                    "rotation": turn.normalize().to_array(), "scale": scale.to_array(),
                }),
            )
        })
        .collect();
    for (i, &node) in nodes.iter().enumerate() {
        let parent = sk.parents.get(i).copied().unwrap_or(-1);
        match usize::try_from(parent).ok().filter(|&p| p < nodes.len() && p != i) {
            Some(p) => {
                let children = &mut w.json["nodes"][nodes[p]]["children"];
                if !children.is_array() {
                    *children = json!([]);
                }
                children.as_array_mut().expect("a list").push(json!(node));
            }
            None => top.push(node),
        }
    }
    nodes
}

fn frame_seconds(motion: &Motion) -> f32 {
    f32::from(0x1E00u16) / f32::from(motion.rate.max(1)) / 30.0
}

fn animation(w: &mut Writer, sk: &Skeleton, nodes: &[usize], motion: &Motion, name: &str, scale: f32) {
    let frames = usize::from(motion.frames.max(1));
    let times: Vec<f32> = (0..frames).map(|f| f as f32 * frame_seconds(motion)).collect();
    let times = w.floats(&times, 1, true);
    let first = w.floats(&[0.0], 1, true);
    let (mut samplers, mut channels) = (Vec::new(), Vec::new());
    for (i, joint) in sk.names.iter().enumerate() {
        let Some(j) = ps2_joint(joint).filter(|&j| j < usize::from(motion.joints)) else { continue };
        let still = |k: std::ops::Range<usize>| {
            motion.channels[j * 9 + k.start..j * 9 + k.end].iter().all(|c| !matches!(c, Channel::Frames(_)))
        };
        let mut before = Quat::IDENTITY;
        let poses: Vec<(Vec3, Quat, Vec3)> = (0..frames)
            .map(|f| {
                let p = motion.joint(j, f);
                let [x, y, z] = p.rotation;
                let mut q = Quat::from_rotation_z(z) * Quat::from_rotation_y(y) * Quat::from_rotation_x(x);
                if q.dot(before) < 0.0 {
                    q = -q;
                }
                before = q;
                (Vec3::from_array(p.translation) * scale, q, Vec3::from_array(p.scale))
            })
            .collect();
        for (path, k, width) in [("rotation", 0..3, 4), ("translation", 3..6, 3), ("scale", 6..9, 3)] {
            let still = still(k);
            let of = if still { &poses[..1] } else { &poses[..] };
            let values: Vec<f32> = of
                .iter()
                .flat_map(|(t, r, s)| match path {
                    "rotation" => r.to_array().to_vec(),
                    "translation" => t.to_array().to_vec(),
                    _ => s.to_array().to_vec(),
                })
                .collect();
            let output = w.floats(&values, width, false);
            let input = if still { first } else { times };
            channels.push(json!({
                "sampler": samplers.len(), "target": { "node": nodes[i], "path": path },
            }));
            samplers.push(json!({ "input": input, "output": output, "interpolation": "LINEAR" }));
        }
    }
    if !channels.is_empty() {
        w.push("animations", json!({ "name": name, "samplers": samplers, "channels": channels }));
    }
}

/// One of the file's vertices, in the game's space.
#[derive(Debug, Clone, Default)]
struct Vertex {
    position: Vec3,
    normal: Option<Vec3>,
    uvs: Vec<[f32; 2]>,
    /// The joints that move it, by their number in the skeleton, and their weights.
    joints: Vec<(u16, f32)>,
}

#[derive(Debug, Clone, Default)]
struct Part {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}

/// The game's model with the shapes of a `.glb` file in it: each of its parts takes the shapes with its material; a part
/// without any is no longer seen.
pub fn into_cluster(cluster: &Cluster, file: &[u8]) -> Result<Vec<u8>, String> {
    let d = Document::parse(file)?;
    let model = read_model(cluster).map_err(|e| e.to_string())?;
    let parts = read_parts(&d, cluster, &model)?;
    if parts.is_empty() {
        return Err("none of its materials is named as the game's parts are (mesh0_part0, …)".into());
    }
    let mut w = ClusterWriter::new(cluster);
    for (m, mesh) in model.meshes.iter().enumerate() {
        let segments = cluster.array_targets(mesh.mesh, "m_meshSegments");
        for (s, (seg, &object)) in mesh.segments.iter().zip(&segments).enumerate() {
            match parts.get(&(m, s)) {
                Some(p) => {
                    set_part(&mut w, cluster, seg, object, p)
                        .map_err(|e| format!("{}: {e}", part_name(m, s)))?;
                }
                // (One triangle without a size: nothing is seen of it.)
                None => set_indices(&mut w, object, &[0, 0, 0], 0)?,
            }
        }
        widen_bounds(&mut w, cluster, mesh, m, &parts)?;
    }
    Ok(w.finish())
}

fn read_parts(
    d: &Document,
    cluster: &Cluster,
    model: &Model,
) -> Result<HashMap<(usize, usize), Part>, String> {
    let worlds = d.worlds();
    let from_file = game_to_file().inverse();
    let mut parts: HashMap<(usize, usize), Part> = HashMap::new();
    for (n, node) in d.list("nodes").iter().enumerate() {
        let index = |v: &Value| v.as_u64().map(|v| v as usize);
        let Some(shape) = index(&node["mesh"]).and_then(|k| d.list("meshes").get(k)) else { continue };
        let skin = index(&node["skin"]).and_then(|k| d.list("skins").get(k));
        for p in shape["primitives"].as_array().into_iter().flatten() {
            let material = index(&p["material"]).and_then(|k| d.list("materials").get(k));
            let name = material.and_then(|m| m["name"].as_str()).unwrap_or("");
            let Some((m, s)) = part_of(name) else {
                log::warn!(
                    "mods: a shape with the material {name:?} is left out: it names no part of the model"
                );
                continue;
            };
            let Some(mesh) = model.meshes.get(m).filter(|x| s < x.segments.len()) else {
                return Err(format!("the game's model has no part {name}"));
            };
            if p["mode"].as_u64().is_some_and(|k| k != 4) {
                return Err(format!("{name} is not made of triangles"));
            }
            // From the file's space to the mesh's own.
            let (to_game, joints) = match skin {
                Some(skin) => skin_space(d, skin, cluster, mesh)?,
                None => {
                    let own = Mat4::from_cols_array(&mesh.world).inverse();
                    (own * from_file * worlds[n], Vec::new())
                }
            };
            add_primitive(d, p, to_game, &joints, parts.entry((m, s)).or_default())
                .map_err(|e| format!("{name}: {e}"))?;
        }
    }
    Ok(parts)
}

/// How a skin's space in the file lies to the game's, by where the joints both know rest; and the game's number of each of
/// the skin's joints.
fn skin_space(
    d: &Document,
    skin: &Value,
    cluster: &Cluster,
    mesh: &Mesh,
) -> Result<(Mat4, Vec<Option<u16>>), String> {
    let sk = read_skeleton(cluster, mesh.mesh).ok_or("the game's model has no skeleton for it")?;
    let nodes = d.list("nodes");
    let names: Vec<&str> = skin["joints"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|j| j.as_u64().and_then(|j| nodes.get(j as usize)?["name"].as_str()).unwrap_or(""))
        .collect();
    let joints: Vec<Option<u16>> =
        names.iter().map(|n| sk.names.iter().position(|s| s == n).map(|k| k as u16)).collect();
    let (binds, _) = d.floats(&skin["inverseBindMatrices"])?;
    let (used, _) = skin_joints(mesh);
    let mut pairs = Vec::new();
    for (k, bind) in binds.chunks_exact(16).enumerate() {
        let Some(&(_, b)) = joints.get(k).copied().flatten().and_then(|j| used.iter().find(|u| u.0 == j))
        else {
            continue;
        };
        let rest = |m: &[f32]| Mat4::from_cols_slice(m).inverse().w_axis.truncate();
        let game = sk.inverse_bind.get(usize::from(b)).ok_or("a joint without a bind matrix")?;
        pairs.push((rest(bind), rest(game)));
    }
    let m = fitted(&pairs)
        .ok_or("its skeleton does not rest as the game's does: keep the joints where they are")?;
    Ok((m, joints))
}

/// The turn by right angles, the size and the way that bring the first points onto the second: none when nothing does.
fn fitted(pairs: &[(Vec3, Vec3)]) -> Option<Mat4> {
    let n = pairs.len() as f32;
    let middle = |f: fn(&(Vec3, Vec3)) -> Vec3| pairs.iter().map(f).sum::<Vec3>() / n;
    let (a, b) = (middle(|p| p.0), middle(|p| p.1));
    let spread = |f: &dyn Fn(&(Vec3, Vec3)) -> Vec3| {
        (pairs.iter().map(|p| f(p).length_squared()).sum::<f32>() / n).sqrt()
    };
    let (from, to) = (spread(&|p| p.0 - a), spread(&|p| p.1 - b));
    if pairs.is_empty() {
        return None;
    }
    // (A skeleton whose joints all rest in one place says nothing about its size.)
    let size = if from > 1e-4 && to > 1e-4 { to / from } else { 1.0 };
    let axes = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Y, Vec3::NEG_Z];
    let turns = axes
        .iter()
        .flat_map(|&x| axes.iter().map(move |&y| (x, y)))
        .filter(|(x, y)| x.dot(*y) == 0.0)
        .map(|(x, y)| Mat3::from_cols(x, y, x.cross(y)));
    let off = |r: &Mat3| {
        pairs.iter().map(|p| (*r * ((p.0 - a) * size) - (p.1 - b)).length_squared()).sum::<f32>() / n
    };
    // (Of turns as good as each other, the first: none at all when that is among them.)
    let mut best: Option<(f32, Mat3)> = None;
    for r in std::iter::once(Mat3::IDENTITY).chain(turns) {
        let e = off(&r);
        if best.is_none_or(|(b, _)| e < b - 1e-6 * to * to) {
            best = Some((e, r));
        }
    }
    let (error, turn) = best?;
    (error.sqrt() <= 0.02 * to.max(1e-3)).then(|| {
        Mat4::from_translation(b)
            * Mat4::from_mat3(turn * Mat3::from_diagonal(Vec3::splat(size)))
            * Mat4::from_translation(-a)
    })
}

fn add_primitive(
    d: &Document,
    p: &Value,
    to_game: Mat4,
    joints: &[Option<u16>],
    out: &mut Part,
) -> Result<(), String> {
    let attribute = |name: &str| -> Result<Option<(Vec<f32>, usize)>, String> {
        let a = &p["attributes"][name];
        if a.is_null() { Ok(None) } else { d.floats(a).map(Some) }
    };
    let (positions, _) = attribute("POSITION")?.ok_or("a shape without places")?;
    let normals = attribute("NORMAL")?;
    let mut uvs = Vec::new();
    while let Some(set) = attribute(&format!("TEXCOORD_{}", uvs.len()))? {
        uvs.push(set.0);
    }
    let mut skins = Vec::new();
    for k in 0..2 {
        if let (Some(j), Some(w)) = (attribute(&format!("JOINTS_{k}"))?, attribute(&format!("WEIGHTS_{k}"))?)
        {
            skins.push((j.0, w.0));
        }
    }
    let turn = Mat3::from_mat4(to_game).inverse().transpose();
    let base = out.vertices.len() as u32;
    let count = positions.len() / 3;
    for (v, place) in vec3s(&positions, 3).into_iter().enumerate() {
        let normal = normals.as_ref().and_then(|(n, _)| n.get(3 * v..3 * v + 3)).map(Vec3::from_slice);
        let mut moved: Vec<(u16, f32)> = Vec::new();
        for (j, w) in &skins {
            for k in 4 * v..4 * v + 4 {
                let (Some(&j), Some(&w)) = (j.get(k), w.get(k)) else { continue };
                if w > 0.0 {
                    let joint = joints.get(j as usize).copied().flatten();
                    moved.push((joint.ok_or("it hangs on a joint the game's skeleton does not have")?, w));
                }
            }
        }
        out.vertices.push(Vertex {
            position: to_game.transform_point3(place),
            normal: normal.map(|n| (turn * n).normalize_or(Vec3::Y)),
            uvs: uvs
                .iter()
                .map(|u| [u.get(2 * v), u.get(2 * v + 1)].map(|c| c.copied().unwrap_or(0.0)))
                .collect(),
            joints: moved,
        });
    }
    let mut indices: Vec<u32> = match p["indices"].is_null() {
        true => (0..count as u32).collect(),
        false => d.floats(&p["indices"])?.0.into_iter().map(|i| i as u32).collect(),
    };
    indices.truncate(indices.len() / 3 * 3);
    if indices.iter().any(|&i| i as usize >= count) {
        return Err("a triangle of vertices that are not there".into());
    }
    // (A mirrored shape's triangles turn the other way.)
    if to_game.determinant() < 0.0 {
        indices.chunks_exact_mut(3).for_each(|t| t.swap(1, 2));
    }
    out.indices.extend(indices.into_iter().map(|i| i + base));
    Ok(())
}

fn set_indices(w: &mut ClusterWriter<'_>, seg: ObjectId, indices: &[u32], last: u32) -> Result<(), String> {
    while !w.indices.len().is_multiple_of(4) {
        w.indices.push(0);
    }
    w.set(seg, "m_indexData.m_offsetInIndexBuffer", w.indices.len() as u32)?;
    w.set(seg, "m_indexData.m_elementCount", indices.len() as u32)?;
    w.set(seg, "m_indexData.m_maximumIndex", last)?;
    w.set(seg, "m_indexData.m_minimumIndex", 0)?;
    let wide = last > 0xffff;
    w.set(seg, "m_indexData.m_dataSize", indices.len() as u32 * if wide { 4 } else { 2 })?;
    w.set(seg, "m_indexData.m_type", if wide { INDEX_U32 } else { INDEX_U16 })?;
    for &i in indices {
        if wide {
            w.indices.extend(i.to_le_bytes());
        } else {
            w.indices.extend((i as u16).to_le_bytes());
        }
    }
    Ok(())
}

const INDEX_U16: u32 = 12;
const INDEX_U32: u32 = 8;

/// The part of the game's model a new one takes the place of, to fill in what the file does not say.
struct Before {
    places: Vec<Vec3>,
    /// Its vertices by the cell they lie in, and the cells' size.
    cells: HashMap<[i32; 3], Vec<usize>>,
    size: f32,
}

impl Before {
    fn new(places: Vec<Vec3>) -> Before {
        let (lo, hi) = places.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
        let size = ((hi - lo).max_element() / 24.0).max(1e-3);
        let mut before = Before { places, cells: HashMap::new(), size };
        for (i, p) in before.places.iter().enumerate() {
            let cell = before.cell(*p);
            before.cells.entry(cell).or_default().push(i);
        }
        before
    }

    fn cell(&self, p: Vec3) -> [i32; 3] {
        (p / self.size).floor().as_ivec3().to_array()
    }

    /// The vertex nearest to a place; of several in one place, the one that faces most the same way.
    fn nearest(&self, p: Vec3, facing: impl Fn(usize) -> f32) -> Option<usize> {
        let c = self.cell(p);
        let see = |best: Option<(f32, f32, usize)>, i: usize| {
            let (d, f) = (self.places[i].distance_squared(p), facing(i));
            let better = best.is_none_or(|(bd, bf, _)| d < bd - 1e-6 || d < bd + 1e-6 && f > bf);
            if better { Some((d, f, i)) } else { best }
        };
        let mut best = None;
        for k in 0..27 {
            let cell = [c[0] + k % 3 - 1, c[1] + k / 3 % 3 - 1, c[2] + k / 9 - 1];
            best = self.cells.get(&cell).into_iter().flatten().copied().fold(best, see);
        }
        if best.is_none_or(|(d, ..)| d > self.size * self.size) {
            best = (0..self.places.len()).fold(best, see);
        }
        best.map(|(.., i)| i)
    }
}

fn set_part(
    w: &mut ClusterWriter<'_>,
    cluster: &Cluster,
    seg: &Segment,
    object: ObjectId,
    part: &Part,
) -> Result<(), String> {
    let old = Before::new(vec3s(&stream_floats(cluster, seg.positions().ok_or("a part without places")?), 3));
    let old_normals = seg.normals().map(|n| vec3s(&stream_floats(cluster, n), 3)).unwrap_or_default();
    let like: Vec<usize> = part
        .vertices
        .iter()
        .map(|v| {
            let facing = |i: usize| v.normal.zip(old_normals.get(i)).map_or(0.0, |(a, b)| a.dot(*b));
            old.nearest(v.position, facing).unwrap_or(0)
        })
        .collect();
    let (across, up) = tangents(part);
    let [across_sign, up_sign] = tangent_signs(cluster, seg);
    let mut sets: Vec<u8> = seg.streams.iter().filter(|s| s.semantic == "ST").map(|s| s.set).collect();
    sets.sort_unstable();

    for block in cluster.array_targets(object, "m_vertexData") {
        let stride = cluster.u32(block, "m_stride").unwrap_or(0) as usize;
        let count = part.vertices.len();
        let mut data = vec![0u8; stride * count];
        for stream in cluster.array_targets(block, "m_streams") {
            let within = cluster.u32(stream, "m_offset").unwrap_or(0) as usize;
            let at_start = cluster.u32(block, "m_offsetInVertexBuffer").unwrap_or(0) as usize + within;
            let Some(s) = seg.streams.iter().find(|s| s.data.start == at_start) else { continue };
            let before = stream_floats(cluster, s);
            let width = before.len() / (s.count as usize).max(1);
            let bytes = s.format == VertexFormat::U8x4;
            let set = sets.iter().position(|&k| k == s.set).unwrap_or(0);
            for (i, v) in part.vertices.iter().enumerate() {
                // What the file does not say stays as it is at the vertex nearest by.
                let mut values: Vec<f32> =
                    (0..width).map(|k| before.get(like[i] * width + k).copied().unwrap_or(0.0)).collect();
                let mut put = |from: &[f32]| values.iter_mut().zip(from).for_each(|(a, b)| *a = *b);
                match s.semantic.as_str() {
                    "Vertex" | "SkinnableVertex" => put(&v.position.to_array()),
                    "Normal" | "SkinnableNormal" => {
                        if let Some(n) = v.normal {
                            put(&n.to_array());
                        }
                    }
                    "ST" => {
                        if let Some(uv) = v.uvs.get(set) {
                            put(uv);
                        }
                    }
                    "Tangent" | "SkinnableTangent" => {
                        if let Some(t) = across.get(i) {
                            put(&(*t * across_sign).to_array());
                        }
                    }
                    "Binormal" | "SkinnableBinormal" => {
                        if let Some(b) = up.get(i) {
                            put(&(*b * up_sign).to_array());
                        }
                    }
                    "SkinWeights" | "SkinIndices" if !v.joints.is_empty() => {
                        let four = four_joints(&v.joints, &seg.skin_bones)?;
                        let one = if bytes { 255.0 } else { 1.0 };
                        let of = |k: usize| {
                            if s.semantic == "SkinWeights" { four[k].1 * one } else { f32::from(four[k].0) }
                        };
                        put(&[of(0), of(1), of(2), of(3)]);
                    }
                    _ => {}
                }
                let to = &mut data[i * stride + within..];
                if bytes {
                    for (b, v) in to.iter_mut().zip(&values) {
                        *b = v.round().clamp(0.0, 255.0) as u8;
                    }
                } else {
                    for (b, v) in to.chunks_exact_mut(4).zip(&values) {
                        b.copy_from_slice(&v.to_le_bytes());
                    }
                }
            }
        }
        while !w.vertices.len().is_multiple_of(16) {
            w.vertices.push(0);
        }
        w.set(block, "m_offsetInVertexBuffer", w.vertices.len() as u32)?;
        w.set(block, "m_elementCount", count as u32)?;
        w.set(block, "m_dataSize", data.len() as u32)?;
        w.vertices.extend(data);
    }
    if part.indices.is_empty() {
        return set_indices(w, object, &[0, 0, 0], 0);
    }
    set_indices(w, object, &part.indices, part.vertices.len() as u32 - 1)
}

/// The four joints that weigh most, by the part's own numbers, and their weights, which make one together.
fn four_joints(joints: &[(u16, f32)], bones: &[(u16, u16)]) -> Result<[(u8, f32); 4], String> {
    let mut all: Vec<(u8, f32)> = Vec::new();
    for &(j, weight) in joints {
        let k = bones.iter().position(|b| b.0 == j).ok_or_else(|| {
            let known: Vec<String> = bones.iter().map(|b| b.0.to_string()).collect();
            format!("it hangs on the joint number {j}; this part can only use {}", known.join(", "))
        })?;
        match all.iter_mut().find(|a| usize::from(a.0) == k) {
            Some(a) => a.1 += weight,
            None => all.push((k as u8, weight)),
        }
    }
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all.resize(4, (0, 0.0));
    let sum: f32 = all.iter().map(|a| a.1).sum();
    Ok(std::array::from_fn(|k| (all[k].0, if sum > 0.0 { all[k].1 / sum } else { 0.0 })))
}

/// The ways the first texture's width and height run over the surface at each vertex.
fn tangents(part: &Part) -> (Vec<Vec3>, Vec<Vec3>) {
    let n = part.vertices.len();
    let (mut across, mut up) = (vec![Vec3::ZERO; n], vec![Vec3::ZERO; n]);
    if part.vertices.iter().any(|v| v.uvs.is_empty()) {
        return (Vec::new(), Vec::new());
    }
    for t in part.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| &part.vertices[t[k] as usize]);
        let (e1, e2) = (b.position - a.position, c.position - a.position);
        let d = |p: &Vertex, k: usize| p.uvs[0][k] - a.uvs[0][k];
        let area = d(b, 0) * d(c, 1) - d(c, 0) * d(b, 1);
        if area.abs() < 1e-12 {
            continue;
        }
        let u = (e1 * d(c, 1) - e2 * d(b, 1)) / area;
        let v = (e2 * d(b, 0) - e1 * d(c, 0)) / area;
        for &i in t {
            across[i as usize] += u;
            up[i as usize] += v;
        }
    }
    for (i, v) in part.vertices.iter().enumerate() {
        let normal = v.normal.unwrap_or(Vec3::Y);
        let flat = |d: Vec3| (d - normal * normal.dot(d)).normalize_or(normal.any_orthonormal_vector());
        (across[i], up[i]) = (flat(across[i]), flat(up[i]));
    }
    (across, up)
}

/// Which way round the game keeps them in this part.
fn tangent_signs(cluster: &Cluster, seg: &Segment) -> [f32; 2] {
    let (Some(p), Some(uv)) = (seg.positions(), seg.stream_in_set("ST", 0)) else { return [1.0; 2] };
    let normals = seg.normals().map(|n| vec3s(&stream_floats(cluster, n), 3)).unwrap_or_default();
    let width = uv.format.size() / 4;
    let uvs = stream_floats(cluster, uv);
    let vertices = vec3s(&stream_floats(cluster, p), 3)
        .into_iter()
        .enumerate()
        .map(|(i, position)| Vertex {
            position,
            normal: normals.get(i).copied(),
            uvs: vec![[0, 1].map(|k| uvs.get(i * width + k).copied().unwrap_or(0.0))],
            joints: Vec::new(),
        })
        .collect();
    let old = Part { vertices, indices: segment_indices(cluster, seg) };
    if old.indices.iter().any(|&i| i as usize >= old.vertices.len()) {
        return [1.0; 2];
    }
    let (across, up) = tangents(&old);
    let sign = |names: [&str; 2], made: &[Vec3]| {
        let Some(s) = names.iter().find_map(|n| seg.stream(n)) else { return 1.0 };
        let width = s.format.size() / 4;
        let kept = stream_floats(cluster, s);
        let same: f32 = kept.chunks_exact(width).zip(made).map(|(k, m)| Vec3::from_slice(k).dot(*m)).sum();
        if same < 0.0 { -1.0 } else { 1.0 }
    };
    [sign(["Tangent", "SkinnableTangent"], &across), sign(["Binormal", "SkinnableBinormal"], &up)]
}

/// The boxes the game judges by whether a mesh is in the picture, made to hold what is new.
fn widen_bounds(
    w: &mut ClusterWriter<'_>,
    cluster: &Cluster,
    mesh: &Mesh,
    m: usize,
    parts: &HashMap<(usize, usize), Part>,
) -> Result<(), String> {
    let all = || parts.iter().filter(|(k, _)| k.0 == m).flat_map(|(_, p)| &p.vertices);
    let mut widen = |object: ObjectId, points: &mut dyn Iterator<Item = Vec3>| -> Result<(), String> {
        let read = |name: &str| cluster.floats(object, name, 3).map(|v| Vec3::from_slice(&v));
        let (Some(min), Some(size)) = (read("m_min"), read("m_size")) else { return Ok(()) };
        let (lo, hi) = points.fold((min, min + size), |(l, h), p| (l.min(p), h.max(p)));
        w.set_floats(object, "m_min", &lo.to_array())?;
        w.set_floats(object, "m_size", &(hi - lo).to_array())
    };
    let boxes = cluster.array_targets(mesh.mesh, "m_skeletonBounds");
    let Some(sk) = read_skeleton(cluster, mesh.mesh).filter(|_| !boxes.is_empty()) else {
        if let Some(b) = cluster.target(mesh.instance, "m_bounds") {
            widen(b, &mut all().map(|v| v.position))?;
        }
        return Ok(());
    };
    let (used, _) = skin_joints(mesh);
    for b in boxes {
        let joint = cluster.u32(b, "m_hierarchyMatrixIndex").unwrap_or(u32::MAX);
        let Some(bind) = used
            .iter()
            .find(|u| u32::from(u.0) == joint)
            .and_then(|u| sk.inverse_bind.get(usize::from(u.1)))
            .map(Mat4::from_cols_array)
        else {
            continue;
        };
        let on = |v: &&Vertex| {
            let most = v.joints.iter().copied().reduce(|a, b| if b.1 > a.1 { b } else { a });
            most.is_some_and(|j| u32::from(j.0) == joint)
        };
        widen(b, &mut all().filter(on).map(|v| bind.transform_point3(v.position)))?;
    }
    Ok(())
}

/// Bytes of a motion record in a group's table, and of the word with the motion's place in it.
const RECORD: usize = 16;
const RECORD_MOTION: usize = 0xC;

/// A motion file with the animations of a `.glb` file in it, each in the place its name says. `own` is the motion file's
/// name: an animation with another's before its own name is not for it.
pub fn into_motions(base: &[u8], file: &[u8], own: &str) -> Result<Vec<u8>, String> {
    let d = Document::parse(file)?;
    let groups = MotionGroup::parse_all(base).map_err(|e| e.to_string())?;
    let word = |at: usize| {
        base.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or("a motion file cut short")
    };
    let scale = d.json["asset"]["extras"]["motion_scale"].as_f64().unwrap_or(0.01) as f32;
    let mut out = base.to_vec();
    let mut used = 0;
    for a in d.list("animations") {
        let name = a["name"].as_str().unwrap_or("");
        let (of, place) = name.trim().split_once("group").unwrap_or(("", ""));
        if !of.is_empty() && of.trim_end_matches('_') != own {
            continue;
        }
        let place = Some(place).and_then(|n| {
            let (g, n) = n.split_once("_motion")?;
            let digits = n.find(|c: char| !c.is_ascii_digit()).unwrap_or(n.len());
            Some((g.parse::<usize>().ok()?, n[..digits].parse::<usize>().ok()?))
        });
        let Some((g, n)) = place else {
            log::warn!("mods: the animation {name:?} is left out: it names no motion (group0_motion0, …)");
            continue;
        };
        let Some(motion) = groups.get(g).and_then(|x| x.motions.get(n)) else {
            return Err(format!("the game's file has no motion {name}"));
        };
        let channels = sampled(&d, a, motion, scale).map_err(|e| format!("{name}: {e}"))?;
        let record = word(word(0xC)? + g * 0x14 + 0x10)? + n * RECORD + RECORD_MOTION;
        let header = word(record)?;
        while !out.len().is_multiple_of(16) {
            out.push(0);
        }
        let at = out.len();
        out[record..record + 4].copy_from_slice(&(at as u32).to_le_bytes());
        out.extend(encoded(base, header, motion, &channels)?);
        used += 1;
    }
    if used == 0 {
        return Err("none of its animations is named as the game's motions are (group0_motion0, …)".into());
    }
    Ok(out)
}

/// An animation's channels in the game's form, one value a frame, for as many frames as the game's motion has: the scripts
/// play it by its frames. A joint it does not move moves as before.
fn sampled(d: &Document, a: &Value, motion: &Motion, scale: f32) -> Result<Vec<Channel>, String> {
    let frames = usize::from(motion.frames.max(1));
    let mut channels = motion.channels.clone();
    let nodes = d.list("nodes");
    let mut length = 0.0f32;
    for c in a["channels"].as_array().into_iter().flatten() {
        let node = c["target"]["node"].as_u64().and_then(|n| nodes.get(n as usize));
        let name = node.and_then(|n| n["name"].as_str()).unwrap_or("");
        let Some(j) = ps2_joint(name).filter(|&j| j < usize::from(motion.joints)) else { continue };
        let sampler =
            c["sampler"].as_u64().and_then(|s| a["samplers"].get(s as usize)).ok_or("no sampler")?;
        let ((times, _), (values, width)) = (d.floats(&sampler["input"])?, d.floats(&sampler["output"])?);
        let cubic = sampler["interpolation"].as_str() == Some("CUBICSPLINE");
        let steps = sampler["interpolation"].as_str() == Some("STEP");
        if times.is_empty() || values.len() != times.len() * width * if cubic { 3 } else { 1 } {
            return Err("an animation that does not read".into());
        }
        length = length.max(times[times.len() - 1]);
        let key = |k: usize| &values[(if cubic { 3 * k + 1 } else { k }) * width..][..width];
        let at = |t: f32| -> Vec<f32> {
            let k = times.partition_point(|&x| x <= t);
            if k == 0 || k == times.len() {
                return key(k.saturating_sub(1)).to_vec();
            }
            let part = if steps { 0.0 } else { (t - times[k - 1]) / (times[k] - times[k - 1]).max(1e-9) };
            let (a, b) = (key(k - 1), key(k));
            if width == 4 {
                return Quat::from_slice(a)
                    .normalize()
                    .slerp(Quat::from_slice(b).normalize(), part)
                    .to_array()
                    .to_vec();
            }
            a.iter().zip(b).map(|(a, b)| a + (b - a) * part).collect()
        };
        let (first, unit) = match c["target"]["path"].as_str() {
            Some("rotation") if width == 4 => (0, 4096.0 / std::f32::consts::TAU),
            Some("translation") if width == 3 => (3, 1.0 / scale.max(1e-6)),
            Some("scale") if width == 3 => (6, 4096.0),
            _ => continue,
        };
        let mut tracks = [const { Vec::new() }; 3];
        let mut before = Vec3::ZERO;
        for f in 0..frames {
            let v = at(f as f32 * frame_seconds(motion));
            let v = if first == 0 {
                before = angles(Quat::from_slice(&v), before);
                before.to_array()
            } else {
                [v[0], v[1], v[2]]
            };
            for (t, v) in tracks.iter_mut().zip(v) {
                t.push((v * unit).round().clamp(-32768.0, 32767.0) as i16);
            }
        }
        for (k, t) in tracks.into_iter().enumerate() {
            let one = t.iter().all(|v| *v == t[0]);
            channels[j * 9 + first + k] = match t[0] {
                0 if one => Channel::Zero,
                4096 if one => Channel::One,
                v if one => Channel::Constant(v),
                _ => Channel::Frames(t),
            };
        }
    }
    let own = (frames - 1) as f32 * frame_seconds(motion);
    if (length - own).abs() > frame_seconds(motion) * 1.5 {
        log::warn!(
            "mods: an animation of {length:.2} s for a motion of {own:.2} s: it is cut or held to the motion's"
        );
    }
    Ok(channels)
}

/// The turns about X, then Y, then Z that make a rotation, near those of the frame before.
fn angles(q: Quat, before: Vec3) -> Vec3 {
    let m = Mat3::from_quat(q.normalize());
    let sy = (-m.x_axis.z).clamp(-1.0, 1.0);
    let (x, y, z) = if sy.abs() < 0.999_99 {
        (m.y_axis.z.atan2(m.z_axis.z), sy.asin(), m.x_axis.y.atan2(m.x_axis.x))
    } else {
        // (Straight up or down, X and Z turn about the same line.)
        ((-m.z_axis.y).atan2(m.y_axis.y), sy.asin(), 0.0)
    };
    use std::f32::consts::{PI, TAU};
    let near = |v: f32, b: f32| v + ((b - v) / TAU).round() * TAU;
    let all = |v: Vec3| Vec3::new(near(v.x, before.x), near(v.y, before.y), near(v.z, before.z));
    let (a, b) = (all(Vec3::new(x, y, z)), all(Vec3::new(x + PI, PI - y, z + PI)));
    if a.distance_squared(before) <= b.distance_squared(before) { a } else { b }
}

/// A motion's bytes: the header, the channels' kinds, their values, and the events as the game's file has them.
fn encoded(base: &[u8], header: usize, motion: &Motion, channels: &[Channel]) -> Result<Vec<u8>, String> {
    let mut out = base.get(header..header + 0x14).ok_or("a motion file cut short")?.to_vec();
    let set =
        |out: &mut Vec<u8>, at: usize, v: usize| out[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes());
    let kinds = out.len();
    set(&mut out, 8, kinds);
    for sixteen in channels.chunks(16) {
        let mut word = 0u32;
        for (k, c) in sixteen.iter().enumerate() {
            let kind = match c {
                Channel::Zero => 0,
                Channel::One => 1,
                Channel::Constant(_) => 2,
                Channel::Frames(_) => 3,
            };
            word |= kind << (2 * k);
        }
        out.extend(word.to_le_bytes());
    }
    let values = out.len();
    set(&mut out, 12, values);
    for c in channels {
        match c {
            Channel::Zero | Channel::One => {}
            Channel::Constant(v) => out.extend(v.to_le_bytes()),
            Channel::Frames(f) => {
                let stream = stream(f)?;
                let size = u16::try_from(stream.len() + 2).map_err(|_| "a motion too long")?;
                out.extend(size.to_le_bytes());
                out.extend(stream);
            }
        }
    }
    if !motion.events.is_empty() {
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
        let from = header
            + u32::from_le_bytes(base[header + 0x10..header + 0x14].try_into().expect("4 bytes")) as usize;
        let mut end = from;
        for _ in &motion.events {
            let words = *base.get(end + 1).ok_or("a motion file cut short")? as i8;
            end += 8 + usize::try_from(words).map_err(|_| "a motion's events that run backwards")? * 4;
        }
        let events = out.len();
        set(&mut out, 0x10, events);
        out.extend(base.get(from..end).ok_or("a motion file cut short")?);
    }
    Ok(out)
}

/// A value a frame as steps from the one before (the reader's [`crate::motion`] turned round).
fn stream(values: &[i16]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut before = 0i16;
    let steps: Vec<i16> = values.iter().map(|&v| v.wrapping_sub(std::mem::replace(&mut before, v))).collect();
    let mut at = 0;
    while at < steps.len() {
        let step = steps[at];
        match step {
            -64..=63 => out.push(step as u8 & 0x7f),
            -8192..=8191 => out.extend([0xC0 | (step & 0x3f) as u8, (step >> 6) as u8]),
            _ => return Err("a joint that moves too far in one frame".into()),
        }
        at += 1;
        let mut again = steps[at..].iter().take_while(|&&s| s == step).count();
        at += again;
        while again > 0 {
            let n = again.min(64);
            out.push(0x80 | (n - 1) as u8);
            again -= n;
        }
    }
    Ok(out)
}
