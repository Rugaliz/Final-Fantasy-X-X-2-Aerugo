//! Models and motions of a real installation out to glTF and back again (runs only when `AERUGO_GAME_DIR` is set).

use aerugo_formats::change::model::{Export, into_cluster, into_motions, motion_name};
use aerugo_formats::mesh::{self, Model};
use aerugo_formats::motion::{MotionGroup, motion_dir};
use aerugo_formats::phyre::Cluster;
use aerugo_formats::skeleton::read_skeleton;
use aerugo_vfs::{GAME_DIR_ENV, Vfs, install_from_env};
use glam::{Mat4, Vec3};

fn vfs() -> Option<Vfs> {
    let Some(inst) = install_from_env() else {
        eprintln!("skipped: set {GAME_DIR_ENV} to a game installation to run this test");
        return None;
    };
    let mut vfs = Vfs::new();
    vfs.mount_install(&inst).unwrap_or_else(|e| panic!("{e}"));
    Some(vfs)
}

fn paths(vfs: &Vfs, ends: &str, within: &str) -> Vec<String> {
    let all = vfs.archives().flat_map(|(_, a)| a.entries());
    let mut p: Vec<String> =
        all.map(|e| e.path.clone()).filter(|p| p.ends_with(ends) && p.contains(within)).collect();
    p.sort();
    p.dedup();
    p
}

/// Each corner of each triangle of each part: its place as the skin at rest puts it, and its texture point.
fn corners(c: &Cluster, model: &Model) -> Vec<Vec<(Vec3, [f32; 2])>> {
    let mut out = Vec::new();
    for m in &model.meshes {
        let skeleton = read_skeleton(c, m.mesh);
        for s in &m.segments {
            let floats = |n: &str| s.stream(n).map(|x| (mesh::stream_floats(c, x), x.format.size() / 4));
            let places = mesh::stream_floats(c, s.positions().unwrap());
            let uv = floats("ST");
            let (joints, weights) =
                (s.stream("SkinIndices").map(|x| mesh::stream_floats(c, x)), floats("SkinWeights"));
            let palette = skeleton.as_ref().map(|sk| {
                // (A pose of its own for each joint: a wrong one shows.)
                let world: Vec<[f32; 16]> = (0..sk.len())
                    .map(|i| {
                        let f = i as f32;
                        Mat4::from_translation(Vec3::new(f, -2.0 * f, f * 0.5)).to_cols_array()
                    })
                    .collect();
                sk.palette(&world, s)
            });
            let corner = |i: u32| {
                let i = i as usize;
                let p = Vec3::from_slice(&places[3 * i..]);
                let uv = uv.as_ref().map_or([0.0; 2], |(v, n)| [v[n * i], v[n * i + 1]]);
                let (Some(pal), Some(j), Some((w, n))) = (&palette, &joints, &weights) else {
                    return (p, uv);
                };
                if pal.is_empty() {
                    return (p, uv);
                }
                let mut w: Vec<f32> = w[n * i..n * (i + 1)].to_vec();
                if w.len() == 3 {
                    w.push((1.0 - w.iter().sum::<f32>()).max(0.0));
                }
                let sum: f32 = w.iter().sum();
                let moved = (0..4)
                    .map(|k| Mat4::from_cols_array(&pal[j[4 * i + k] as usize]).transform_point3(p) * w[k])
                    .sum::<Vec3>();
                (moved / sum, uv)
            };
            out.push(mesh::segment_indices(c, s).into_iter().map(corner).collect());
        }
    }
    out
}

#[test]
fn models_come_back_as_they_went() {
    let Some(vfs) = vfs() else { return };
    let all: Vec<String> =
        ["/chr/", "/map/"].iter().flat_map(|w| paths(&vfs, ".dae.phyre", w)).step_by(9).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let (wrong, done) = (std::sync::Mutex::new(Vec::new()), std::sync::atomic::AtomicUsize::new(0));
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                while let Some(path) = all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let Ok(c) = Cluster::parse(vfs.read(path).unwrap()) else { continue };
                    let Ok(model) = mesh::read_model(&c) else { continue };
                    let e = Export {
                        name: "x",
                        cluster: &c,
                        picture: &|_| None,
                        motions: Vec::new(),
                        motion_scale: 0.01,
                    };
                    let file = e.write().unwrap();
                    let back = match into_cluster(&c, &file) {
                        Ok(b) => Cluster::parse(b).unwrap(),
                        // (A model without a triangle has nothing to bring back.)
                        Err(_) if corners(&c, &model).iter().all(Vec::is_empty) => continue,
                        Err(e) => {
                            wrong.lock().unwrap().push(format!("{path}: {e}"));
                            continue;
                        }
                    };
                    let (a, b) = (corners(&c, &model), corners(&back, &mesh::read_model(&back).unwrap()));
                    let size = a.iter().flatten().map(|p| p.0.abs().max_element()).fold(1.0, f32::max);
                    for (k, (a, b)) in a.iter().zip(&b).enumerate() {
                        let off = a.iter().zip(b).map(|(a, b)| a.0.distance(b.0)).fold(0.0, f32::max);
                        let uv = a.iter().zip(b).any(|(a, b)| a.1 != b.1);
                        if !a.is_empty() && (a.len() != b.len() || off > size * 1e-4 || uv) {
                            let (n, m) = (a.len(), b.len());
                            wrong
                                .lock()
                                .unwrap()
                                .push(format!("{path} part {k}: {n} / {m} corners, off {off}, uv {uv}"));
                            break;
                        }
                    }
                    done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            });
        }
    });
    let (wrong, done) = (wrong.into_inner().unwrap(), done.into_inner());
    eprintln!("{done} models, {} wrong: {:#?}", wrong.len(), &wrong[..wrong.len().min(12)]);
    assert!(done > 100 && wrong.is_empty());
}

#[test]
fn motions_come_back_as_they_went() {
    let Some(vfs) = vfs() else { return };
    let (mut done, mut worst) = (0, 0.0f32);
    for path in
        paths(&vfs, ".dae.phyre", "/ffx_data/").iter().chain(&paths(&vfs, ".dae.phyre", "/chr/")).step_by(17)
    {
        let Some(dir) = motion_dir(path) else { continue };
        let Some(file) = paths(&vfs, ".mgrp", &dir).into_iter().find(|p| vfs.size(p).unwrap_or(0) > 16)
        else {
            continue;
        };
        let base = vfs.read(&file).unwrap();
        let Ok(groups) = MotionGroup::parse_all(&base) else { continue };
        let c = Cluster::parse(vfs.read(path).unwrap()).unwrap();
        let motions: Vec<_> = groups
            .iter()
            .enumerate()
            .flat_map(|(g, x)| x.motions.iter().enumerate().map(move |(n, m)| (g, n, m.clone())))
            .take(6)
            .collect();
        let named = motions.iter().map(|(g, n, m)| (motion_name(*g, *n), m.clone())).collect();
        let e = Export { name: "x", cluster: &c, picture: &|_| None, motions: named, motion_scale: 0.01 };
        let Ok(made) = into_motions(&base, &e.write().unwrap(), "x") else { continue };
        let back = MotionGroup::parse_all(&made).unwrap();
        for (g, n, m) in &motions {
            let b = &back[*g].motions[*n];
            assert_eq!((b.frames, b.joints, b.rate, &b.events), (m.frames, m.joints, m.rate, &m.events));
            for j in 0..usize::from(m.joints) {
                for f in 0..usize::from(m.frames) {
                    let (a, b) = (m.joint(j, f).matrix(1.0), b.joint(j, f).matrix(1.0));
                    let turn = (0..12).map(|k| (a[k] - b[k]).abs()).fold(0.0, f32::max);
                    let way = (12..15).map(|k| (a[k] - b[k]).abs()).fold(0.0, f32::max);
                    worst = worst.max(turn).max(way / 1000.0);
                    assert!(
                        turn < 0.02 && way <= 2.0,
                        "{file} group {g} motion {n} joint {j} frame {f}: {turn} {way}"
                    );
                }
            }
        }
        done += 1;
    }
    eprintln!("{done} motion files, off by {worst} at most");
    assert!(done > 20);
}
