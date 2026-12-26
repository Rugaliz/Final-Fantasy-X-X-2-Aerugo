//! How far a body's drawn model reaches as it stands: the boxes of the remaster's mesh instances, or of the joints in them.

use super::elements::{IDENTITY, Mat, apply4};
use aerugo_formats::mesh::{Mesh, read_model};
use aerugo_formats::motion::ps2_joint;
use aerugo_formats::phyre::Cluster;
use aerugo_formats::skeleton::{Skeleton, read_skeleton};

/// A least and a greatest corner.
pub type Reach = [[f32; 3]; 2];

#[derive(Debug, Clone, PartialEq)]
struct Instance {
    /// The PS2 parts it draws.
    parts: Vec<i32>,
    /// Its own node's matrix, for an instance no part places.
    node: Mat,
    /// Its box in the file (its least corner, its size).
    still: Reach,
    skeleton: Option<Skeleton>,
}

/// What of a drawn model its reach is worked out from.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnModel {
    instances: Vec<Instance>,
}

impl DrawnModel {
    pub fn read(file: Vec<u8>) -> Option<DrawnModel> {
        let cluster = Cluster::parse(file).ok()?;
        let one = |m: &Mesh| Instance {
            parts: m.segments.iter().map(|s| s.part).collect(),
            node: m.world,
            still: [m.bounds_min, m.bounds_size],
            skeleton: read_skeleton(&cluster, m.mesh),
        };
        Some(DrawnModel { instances: read_model(&cluster).ok()?.meshes.iter().map(one).collect() })
    }

    /// 63c430 for every part `k` with the matrix `places[k]`: the instances that draw it, else the `k`-th.
    fn placed(&self, places: &[Mat]) -> Vec<Mat> {
        let mut out: Vec<Mat> = self.instances.iter().map(|i| i.node).collect();
        for (k, m) in places.iter().enumerate() {
            let mut any = false;
            for (i, o) in self.instances.iter().zip(&mut out) {
                if i.parts.contains(&(k as i32)) {
                    *o = *m;
                    any = true;
                }
            }
            if !any && let Some(o) = out.get_mut(k) {
                *o = *m;
            }
        }
        out
    }

    /// 63a410: all instances' boxes, each following its joints through the pose. `places` are the parts' matrices, `elems`
    /// the body's elements (a joint `SkeletonNode_n` is element n).
    pub fn reach(&self, places: &[Mat], elems: &[Mat]) -> Reach {
        let mut all = [[16_777_216.0f32; 3], [-16_777_216.0f32; 3]];
        for (i, m) in self.instances.iter().zip(self.placed(places)) {
            let [low, size] = i
                .skeleton
                .as_ref()
                .and_then(|s| s.bounds_of(&joints(s, elems)))
                .map_or(i.still, |(low, size)| [low, size]);
            // (Only the two corners go through the matrix.)
            let corner = |c: [f32; 3]| apply4(&m, [c[0], c[1], c[2], 1.0]);
            let (a, b) = (corner(low), corner([0, 1, 2].map(|k| low[k] + size[k])));
            for k in 0..3 {
                all[0][k] = all[0][k].min(a[k].min(b[k]));
                all[1][k] = all[1][k].max(a[k].max(b[k]));
            }
        }
        all
    }

    /// 63a610: the joints that lie in that.
    pub fn joints_reach(&self, places: &[Mat], elems: &[Mat]) -> Reach {
        let whole = self.reach(places, elems);
        let mut all = [[16_777_216.0f32; 3], [-16_777_216.0f32; 3]];
        for (i, m) in self.instances.iter().zip(self.placed(places)) {
            let Some(s) = &i.skeleton else { continue };
            for j in joints(s, elems) {
                let p = apply4(&m, [j[12], j[13], j[14], 1.0]);
                if (0..3).all(|k| (whole[0][k]..=whole[1][k]).contains(&p[k])) {
                    for k in 0..3 {
                        all[0][k] = all[0][k].min(p[k]);
                        all[1][k] = all[1][k].max(p[k]);
                    }
                }
            }
        }
        all
    }
}

/// The matrix of every part in the body's own space: the space itself for a skinned part, its bone's for a rigid one
/// (10003ce0 with the unit matrix).
pub fn part_places(rig: &crate::field::ChrRig, elems: &[Mat]) -> Vec<Mat> {
    rig.part_bones
        .iter()
        .zip(&rig.skinned)
        .map(
            |(&b, &skinned)| {
                if skinned { IDENTITY } else { elems.get(usize::from(b)).copied().unwrap_or(IDENTITY) }
            },
        )
        .collect()
}

/// A skeleton's joints in the model's space: the body's elements, as the joints hang from each other as the bones do.
fn joints(s: &Skeleton, elems: &[Mat]) -> Vec<Mat> {
    let one = |name: &String| ps2_joint(name).and_then(|j| elems.get(j)).copied();
    s.names
        .iter()
        .map(|name| {
            one(name).unwrap_or_else(|| {
                log::error!("GAP: the joint {name:?} of a drawn model is none of its body's elements");
                IDENTITY
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(x: f32) -> Mat {
        let mut m = IDENTITY;
        m[12] = x;
        m
    }

    #[test]
    fn rigid_parts_reach_as_far_as_they_are_placed() {
        let one = |part| Instance {
            parts: vec![part],
            node: IDENTITY,
            still: [[-1.0, -2.0, -3.0], [2.0, 4.0, 6.0]],
            skeleton: None,
        };
        let m = DrawnModel { instances: vec![one(1), one(0)] };
        assert_eq!(m.reach(&[moved(5.0), moved(-5.0)], &[]), [[-6.0, -2.0, -3.0], [6.0, 2.0, 3.0]]);
        // A part no instance draws takes the instance of its number.
        let m = DrawnModel { instances: vec![one(7), one(0)] };
        assert_eq!(m.placed(&[moved(1.0), moved(2.0)]), [IDENTITY, moved(2.0)]);
    }

    /// A model at rest reaches about as far as its PS2 mesh.
    #[test]
    fn real_models_reach_as_far_as_their_meshes() {
        let Some(install) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&install).unwrap();
        for id in [0x1002u16, 0x1030, 0x104d] {
            let game = aerugo_formats::Game::Ffx;
            let chr = vfs.read(&crate::field::chr_path(game, id).unwrap()).unwrap();
            let rig = crate::field::chr_rig(&chr).unwrap();
            let solid = crate::chr::solid::SolidModel::from_chr(&chr).unwrap();
            let at_rest: Vec<_> = rig
                .bones
                .iter()
                .map(|b| crate::chr::elements::Joint::at_rest(b.rotation, b.translation, b.scale))
                .collect();
            let parents: Vec<_> = rig.bones.iter().map(|b| b.parent).collect();
            let elems = crate::chr::elements::element_matrices(&parents, &at_rest);
            let places = part_places(&rig, &elems);
            let model =
                DrawnModel::read(vfs.read(&crate::field::model_path(game, id).unwrap()).unwrap()).unwrap();
            let [low, high] = model.reach(&places, &elems);
            let mut mesh = [[f32::MAX; 3], [f32::MIN; 3]];
            for (part, places) in solid.parts.iter().zip(solid.vertices(&elems)) {
                for v in places {
                    let v = [v[0] / 1000.0, v[1] / 1000.0, v[2] / 1000.0, 1.0];
                    let p = apply4(&elems[usize::from(part.bone)], v);
                    for k in 0..3 {
                        mesh[0][k] = mesh[0][k].min(p[k]);
                        mesh[1][k] = mesh[1][k].max(p[k]);
                    }
                }
            }
            for k in 0..3 {
                let tall = mesh[1][k] - mesh[0][k];
                assert!(
                    (low[k] - mesh[0][k]).abs() < tall * 0.5 && (high[k] - mesh[1][k]).abs() < tall * 0.5,
                    "{id:#x}: {low:?} {high:?} against {mesh:?}"
                );
            }
        }
    }
}
