//! Skeletons of skinned meshes: the joint hierarchy with its default pose, and the skeleton (inverse bind)
//! matrices that segments' skin indices refer to.

use crate::mesh::{IDENTITY, Segment, mul};
use crate::phyre::{Cluster, ObjectId};

#[derive(Debug, Clone, PartialEq)]
pub struct Skeleton {
    pub names: Vec<String>,
    /// Parent joint, or -1 for roots.
    pub parents: Vec<i32>,
    /// Column-major local matrices of the default pose (relative to the parent).
    pub default_pose: Vec<[f32; 16]>,
    /// Column-major skeleton matrices: model space → joint space at bind time.
    pub inverse_bind: Vec<[f32; 16]>,
    /// The joints' boxes (`m_skeletonBounds`): the mesh's bounds follow them through the pose.
    pub bounds: Vec<JointBounds>,
}

/// A joint's box in its hierarchy matrix's space (`PSkeletonJointBounds`: `m_min`, `m_hierarchyMatrixIndex`,
/// `m_size`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JointBounds {
    pub min: [f32; 3],
    pub joint: u32,
    pub size: [f32; 3],
}

fn matrices(cluster: &Cluster, objs: Vec<ObjectId>) -> Vec<[f32; 16]> {
    objs.into_iter()
        .map(|m| cluster.floats(m, "m_elements", 16).and_then(|f| f.try_into().ok()).unwrap_or(IDENTITY))
        .collect()
}

/// The skeleton of a `PMesh`, if it has joints.
pub fn read_skeleton(cluster: &Cluster, mesh: ObjectId) -> Option<Skeleton> {
    let default_pose = matrices(cluster, cluster.array_targets(mesh, "m_defaultPose"));
    if default_pose.is_empty() {
        return None;
    }
    let inverse_bind = matrices(cluster, cluster.array_targets(mesh, "m_skeletonMatrices"));
    let names = cluster
        .array_targets(mesh, "m_matrixNames")
        .into_iter()
        .map(|s| cluster.string(s, "m_buffer").unwrap_or_default())
        .collect();
    let parents = match cluster.array(mesh, "m_matrixParents", 4) {
        Some(a) => {
            let n = default_pose.len();
            let bytes = cluster.array_bytes(mesh, a, n * 4);
            bytes.chunks_exact(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
        }
        None => vec![-1; default_pose.len()],
    };
    let bounds = cluster
        .array_targets(mesh, "m_skeletonBounds")
        .into_iter()
        .filter_map(|b| {
            Some(JointBounds {
                min: cluster.floats(b, "m_min", 3)?.try_into().ok()?,
                joint: cluster.u32(b, "m_hierarchyMatrixIndex")?,
                size: cluster.floats(b, "m_size", 3)?.try_into().ok()?,
            })
        })
        .collect();
    Some(Skeleton { names, parents, default_pose, inverse_bind, bounds })
}

impl Skeleton {
    pub fn len(&self) -> usize {
        self.default_pose.len()
    }

    pub fn is_empty(&self) -> bool {
        self.default_pose.is_empty()
    }

    /// World (model-space) matrices from local ones. Parents may come after children in the list.
    pub fn world(&self, local: &[[f32; 16]]) -> Vec<[f32; 16]> {
        let n = local.len();
        let mut world: Vec<Option<[f32; 16]>> = vec![None; n];
        fn resolve(
            i: usize,
            sk: &Skeleton,
            local: &[[f32; 16]],
            world: &mut Vec<Option<[f32; 16]>>,
            depth: usize,
        ) -> [f32; 16] {
            if let Some(w) = world[i] {
                return w;
            }
            let p = sk.parents.get(i).copied().unwrap_or(-1);
            let w = if p >= 0 && (p as usize) < local.len() && p as usize != i && depth < 512 {
                let pw = resolve(p as usize, sk, local, world, depth + 1);
                mul(&pw, &local[i])
            } else {
                local[i]
            };
            world[i] = Some(w);
            w
        }
        (0..n).map(|i| resolve(i, self, local, &mut world, 0)).collect()
    }

    /// The mesh instance's bounds from the pose (PMeshInstance::updateBoundsFromSkeleton 4f96a0): each joint
    /// box's eight corners through its joint's model-space matrix (`world`: the global hierarchy matrices; an
    /// index past them takes none), all gathered into one box: its least corner and its size. None without
    /// joint boxes: the bounds stay the file's.
    pub fn bounds_of(&self, world: &[[f32; 16]]) -> Option<([f32; 3], [f32; 3])> {
        if self.bounds.is_empty() {
            return None;
        }
        let (mut lo, mut hi) = ([f32::MAX; 3], [-f32::MAX; 3]);
        for b in &self.bounds {
            let m = world.get(b.joint as usize).copied().unwrap_or(IDENTITY);
            for corner in 0..8 {
                let p: [f32; 3] =
                    std::array::from_fn(|k| b.min[k] + if corner >> k & 1 != 0 { b.size[k] } else { 0.0 });
                for k in 0..3 {
                    let v = m[k] * p[0] + m[4 + k] * p[1] + m[8 + k] * p[2] + m[12 + k];
                    lo[k] = lo[k].min(v);
                    hi[k] = hi[k].max(v);
                }
            }
        }
        Some((lo, std::array::from_fn(|k| hi[k] - lo[k])))
    }

    /// The joint palette of a segment: for each skin index, world(hierarchy joint) × skeleton matrix.
    pub fn palette(&self, world: &[[f32; 16]], segment: &Segment) -> Vec<[f32; 16]> {
        segment
            .skin_bones
            .iter()
            .map(|&(h, s)| {
                let w = world.get(h as usize).copied().unwrap_or(IDENTITY);
                let ib = self.inverse_bind.get(s as usize).copied().unwrap_or(IDENTITY);
                mul(&w, &ib)
            })
            .collect()
    }
}

/// Largest absolute difference from the identity.
pub fn identity_error(m: &[f32; 16]) -> f32 {
    m.iter().zip(IDENTITY.iter()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}
