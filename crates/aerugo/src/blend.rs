//! What is drawn between two of the game's steps (30 a second): matrices, the map's moving objects and the
//! effects, each drawn a share of the way from where it was a step ago.

use std::collections::HashMap;

use aerugo_sim::field::map_objects::ObjectPose;
use aerugo_sim::ppp::vfx::{Mesh, Motion, Placed, Segment};
use glam::{Mat4, Vec3, Vec4Swizzles};

type Mat = [f32; 16];

/// What moves farther than this in one step (game units) jumped.
const JUMP: f32 = 60.0;
/// An effect that turns more than this (radians) in one step does not spin: it shows another turn each step.
const EFFECT_TURN: f32 = 1.2;
/// An effect that took over from one just gone is no farther from it than this.
const TAKEN_OVER: f32 = 20.0;
/// A map object's angle that changes more than this in one step was set anew.
const OBJECT_TURN: f32 = 1.0;
/// A texture that moves more than this in one step shows another picture, rather than scrolling.
const SCROLL: f32 = 0.04;

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A matrix in its scale, rotation and place, when those are all there is to it.
fn parts(m: &Mat4) -> Option<(Vec3, glam::Quat, Vec3)> {
    if m.row(3) != glam::Vec4::W || m.determinant().abs() < 1e-12 {
        return None;
    }
    let (s, r, p) = m.to_scale_rotation_translation();
    let back = Mat4::from_scale_rotation_translation(s, r, p);
    let size = s.abs().max_element();
    let whole = (0..3).all(|c| (back.col(c) - m.col(c)).abs().max_element() <= size * 1e-3);
    (whole && r.is_finite()).then_some((s, r, p))
}

/// The matrix `t` of the way from `a` to `b`; turned the short way, or not turned when they are more than
/// `max_turn` (radians) apart.
pub fn matrix(a: &Mat4, b: &Mat4, t: f32, max_turn: f32) -> Mat4 {
    if a == b {
        return *b;
    }
    match (parts(a), parts(b)) {
        (Some((s0, r0, p0)), Some((s1, r1, p1))) => {
            let r = if r0.angle_between(r1) > max_turn { r1 } else { r0.slerp(r1, t) };
            Mat4::from_scale_rotation_translation(s0.lerp(s1, t), r, p0.lerp(p1, t))
        }
        _ => {
            let mut out = Mat4::ZERO;
            for c in 0..4 {
                *out.col_mut(c) = a.col(c).lerp(b.col(c), t);
            }
            out
        }
    }
}

/// The map's display objects `t` of the way from `prev`.
pub fn objects(prev: &[ObjectPose], cur: &[ObjectPose], t: f32) -> Vec<ObjectPose> {
    let mut out = cur.to_vec();
    if prev.len() != cur.len() {
        return out;
    }
    for (a, b) in prev.iter().zip(&mut out) {
        if a == b {
            continue;
        }
        if let (Some(a), Some(b)) = (&a.position, &mut b.position) {
            let far = (Vec3::from_slice(a) - Vec3::from_slice(b)).length();
            if far > JUMP {
                continue;
            }
            *b = std::array::from_fn(|k| mix(a[k], b[k], t));
        }
        if let (Some((a, from)), Some((b, to))) = (&a.rotation, &mut b.rotation)
            && from == to
        {
            let turns: [f32; 3] = std::array::from_fn(|k| aerugo_script::natives::wrap_angle(b[k] - a[k]));
            if turns.iter().all(|d| d.abs() <= OBJECT_TURN) {
                for k in 0..3 {
                    b[k] = a[k] + turns[k] * t;
                }
            }
        }
        if let (Some(a), Some(b)) = (&a.morph, &mut b.morph) {
            *b = std::array::from_fn(|k| mix(a[k], b[k], t));
        }
    }
    out
}

/// The effects `t` of the way from `prev`: each thing that was already drawn a step ago. An effect that plays over and over
/// begins as a new thing each time (the haze before the camera in the Blitzball sphere, every 60 steps); what hangs on the
/// camera then still has to go with it, so the new one is moved as a whole from where the one that has just gone was.
pub fn effects(prev: &[Mesh], cur: &[Mesh], t: f32) -> Vec<Mesh> {
    // (A thing's meshes are told apart by their shader, then by their order.)
    type Key = (u64, u32, u32, usize);
    fn keyed(meshes: &[Mesh]) -> impl Iterator<Item = (Key, &Mesh)> {
        let mut seen: HashMap<(u64, u32, u32), usize> = HashMap::new();
        meshes.iter().map(move |m| {
            let k = (m.life, m.ref_index, m.properties);
            let n = seen.entry(k).or_default();
            *n += 1;
            ((k.0, k.1, k.2, *n), m)
        })
    }
    let before: HashMap<Key, &Mesh> = keyed(prev).collect();
    let lives: std::collections::HashSet<u64> = cur.iter().map(|m| m.life).collect();
    let mut gone: HashMap<(u32, u32), Vec<&Mesh>> = HashMap::new();
    for m in prev.iter().filter(|m| m.life != 0 && !lives.contains(&m.life)) {
        gone.entry((m.ref_index, m.properties)).or_default().push(m);
    }
    let mut new: HashMap<(u32, u32), usize> = HashMap::new();
    keyed(cur)
        .map(|(key, m)| {
            let mut out = m.clone();
            if m.life == 0 {
                return out;
            }
            match before.get(&key) {
                Some(p) => effect(p, &mut out, t),
                None => {
                    let kind = (m.ref_index, m.properties);
                    let n = new.entry(kind).or_default();
                    if let Some(p) = gone.get(&kind).and_then(|g| g.get(*n).or(g.last())) {
                        taken_over(p, &mut out, t);
                    }
                    *n += 1;
                }
            }
            out
        })
        .collect()
}

/// A new thing `m` in the place of `gone`, which was drawn a step ago and is no more: only its world is between the two.
/// (Not one made of parts: its world is the camera's, and each part has its place against that.)
fn taken_over(gone: &Mesh, m: &mut Mesh, t: f32) {
    if !matches!((&gone.motion, &m.motion), (Motion::World, Motion::World)) {
        return;
    }
    let (w0, w1) = (Mat4::from_cols_array(&gone.world), Mat4::from_cols_array(&m.world));
    if (w1.w_axis - w0.w_axis).xyz().length() > TAKEN_OVER {
        return;
    }
    m.world = matrix(&w0, &w1, t, EFFECT_TURN).to_cols_array();
    if let (Some(a), Some(b)) = (&gone.z_matrix, &mut m.z_matrix) {
        *b = matrix(&Mat4::from_cols_array(a), &Mat4::from_cols_array(b), t, EFFECT_TURN).to_cols_array();
    }
}

fn effect(prev: &Mesh, m: &mut Mesh, t: f32) {
    let (w0, w1) = (Mat4::from_cols_array(&prev.world), Mat4::from_cols_array(&m.world));
    match (&prev.motion, &m.motion) {
        (Motion::World, Motion::World) => {
            if (w1.w_axis - w0.w_axis).xyz().length() > JUMP {
                return;
            }
            m.world = matrix(&w0, &w1, t, EFFECT_TURN).to_cols_array();
            if let (Some(a), Some(b)) = (&prev.body_copy, &mut m.body_copy) {
                b.alpha = mix(a.alpha, b.alpha, t);
                if let (Some(a), Some(b)) = (a.cut, &mut b.cut) {
                    *b = std::array::from_fn(|k| mix(a[k], b[k], t));
                }
            }
            if let (Some(a), Some(b)) = (&prev.z_matrix, &mut m.z_matrix) {
                let (a, to) = (Mat4::from_cols_array(a), Mat4::from_cols_array(b));
                *b = matrix(&a, &to, t, EFFECT_TURN).to_cols_array();
            }
            for (a, b) in prev.segments.iter().zip(&mut m.segments) {
                if same_vertices(a, b) {
                    lerp_places(a, b, None, t);
                    lerp_colours(a, b, 0..b.colours.len(), 0, t);
                    scroll(a, b, t);
                }
            }
        }
        (Motion::Parts(from), Motion::Parts(to)) => {
            let before: HashMap<u32, &Placed> = from.iter().map(|p| (p.slot, p)).collect();
            let unworld = w1.inverse();
            let (Some(a), Some(b)) = (prev.segments.first(), m.segments.first_mut()) else { return };
            for part in to {
                let Some(p) = before.get(&part.slot).filter(|p| p.age <= part.age) else { continue };
                part_moved(p, part, (&w0, &w1, &unworld), b, t);
                if p.count == part.count && a.file == b.file {
                    let range = part.first as usize..(part.first + part.count) as usize;
                    lerp_colours(a, b, range, p.first as usize, t);
                }
            }
        }
        (Motion::Vertices, Motion::Vertices) => {
            if prev.segments.len() != m.segments.len() {
                return;
            }
            // (The vertices of a step ago in this step's camera space.)
            let moved = (w0 != w1).then(|| w1.inverse() * w0);
            let shows_frame = m.distortion.is_some();
            for (a, b) in prev.segments.iter().zip(&mut m.segments) {
                if same_vertices(a, b) && lerp_places(a, b, moved, t) {
                    lerp_colours(a, b, 0..b.colours.len(), 0, t);
                    // (What shows the frame shows it from where it is.)
                    if shows_frame {
                        for (a, b) in a.uvs.iter().zip(&mut b.uvs) {
                            *b = std::array::from_fn(|k| mix(a[k], b[k], t));
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

fn same_vertices(a: &Segment, b: &Segment) -> bool {
    a.positions.len() == b.positions.len()
        && a.colours.len() == b.colours.len()
        && a.uvs.len() == b.uvs.len()
        && a.file == b.file
}

/// The vertices between; `false` (and none moved) when some jumped.
fn lerp_places(a: &Segment, b: &mut Segment, moved: Option<Mat4>, t: f32) -> bool {
    let from = |p: &[f32; 3]| moved.map_or(Vec3::from(*p), |m| m.transform_point3(Vec3::from(*p)));
    if b.lines {
        // (Drops of rain, each on its own: one that has jumped came in again on the other side.)
        for (a, b) in a.positions.chunks(2).zip(b.positions.chunks_mut(2)) {
            if (from(&a[0]) - Vec3::from(b[0])).length() <= JUMP {
                for (a, b) in a.iter().zip(b) {
                    *b = from(a).lerp(Vec3::from(*b), t).to_array();
                }
            }
        }
        return true;
    }
    if a.positions.iter().zip(&b.positions).any(|(a, b)| (from(a) - Vec3::from(*b)).length() > JUMP) {
        return false;
    }
    for (a, b) in a.positions.iter().zip(&mut b.positions) {
        *b = from(a).lerp(Vec3::from(*b), t).to_array();
    }
    true
}

fn lerp_colours(a: &Segment, b: &mut Segment, range: std::ops::Range<usize>, first: usize, t: f32) {
    let Some(to) = b.colours.get_mut(range) else { return };
    let Some(from) = a.colours.get(first..first + to.len()) else { return };
    for (a, b) in from.iter().zip(to) {
        *b = std::array::from_fn(|k| mix(a[k], b[k], t));
    }
}

/// A texture that scrolls (every coordinate by the same little).
fn scroll(a: &Segment, b: &mut Segment, t: f32) {
    let (Some(a0), Some(b0)) = (a.uvs.first(), b.uvs.first()) else { return };
    let by: [f32; 2] = std::array::from_fn(|k| b0[k] - a0[k]);
    let scrolls = |(a, b): (&[f32; 2], &[f32; 2])| (0..2).all(|k| (b[k] - a[k] - by[k]).abs() < 1e-3);
    if by == [0.0; 2] || by.iter().any(|d| d.abs() > SCROLL) || !a.uvs.iter().zip(&b.uvs).all(scrolls) {
        return;
    }
    for uv in &mut b.uvs {
        *uv = std::array::from_fn(|k| uv[k] - by[k] * (1.0 - t));
    }
}

/// A part's vertices (and its quads' depth corners) moved from where this step's matrix placed them to where
/// the matrix between the two steps' does; `worlds`: the meshes' worlds a step ago and now, and the inverse.
fn part_moved(p: &Placed, part: &Placed, worlds: (&Mat4, &Mat4, &Mat4), b: &mut Segment, t: f32) {
    let (w0, w1, unworld) = worlds;
    // Where the matrix between places the piece's own points; none when it jumped.
    let between = |from: Mat4, to: Mat4| -> Option<Mat4> {
        let (from, to) = (*w0 * from, *w1 * to);
        if (to.w_axis - from.w_axis).xyz().length() > JUMP {
            return None;
        }
        let m = *unworld * matrix(&from, &to, t, EFFECT_TURN);
        m.is_finite().then_some(m)
    };
    let (Some(from), Some(to)) = (upright(&p.drawn), upright(&part.drawn)) else { return };
    let own = to.inverse();
    let Some(place) = between(from, to) else { return };
    let drawn = place * own;
    let range = part.first as usize..(part.first + part.count) as usize;
    if let Some(places) = b.positions.get_mut(range.clone()) {
        for at in places {
            *at = drawn.transform_point3(Vec3::from(*at)).to_array();
        }
    }
    // (The matrix of the depth corners often has no area, every axis along one line: it cannot be undone. The
    // piece's own corners come from the drawn ones.)
    let work = match (&p.work, &part.work) {
        (Some(a), Some(b)) => between(Mat4::from_cols_array(a), Mat4::from_cols_array(b)),
        _ => None,
    };
    for q in b.z_quads.iter_mut().filter(|q| range.contains(&usize::from(q.first))) {
        let corners = Mat4::from_cols_array(&q.drawn);
        q.drawn = (drawn * corners).to_cols_array();
        q.work = match work {
            Some(work) => work * (own * corners),
            None => drawn * Mat4::from_cols_array(&q.work),
        }
        .to_cols_array();
    }
}

/// The matrix of a flat piece with its third axis, which does not show, made upright; none when the piece has no
/// area.
fn upright(m: &Mat) -> Option<Mat4> {
    let mut m = Mat4::from_cols_array(m);
    let (x, y) = (m.x_axis.xyz(), m.y_axis.xyz());
    let across = x.cross(y);
    if across.length() <= x.length() * y.length() * 1e-4 {
        return None;
    }
    m.z_axis = across.normalize_or_zero().extend(0.0);
    (m.determinant().abs() >= 1e-12).then_some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A moving object is between its two places and turns the short way round; one that jumped is not.
    #[test]
    fn objects_move_between_steps() {
        let pose = |x: f32, turn: f32| ObjectPose {
            position: Some([x, 0.0, 0.0, 1.0]),
            rotation: Some(([0.0, turn, 0.0, 1.0], 2)),
            morph: None,
        };
        let out = objects(&[pose(0.0, 3.1), pose(0.0, 0.0)], &[pose(8.0, -3.1), pose(500.0, 0.1)], 0.5);
        assert_eq!(out[0].position.unwrap()[0], 4.0);
        assert!((out[0].rotation.unwrap().0[1].abs() - std::f32::consts::PI).abs() < 1e-3);
        assert_eq!(out[1], pose(500.0, 0.1));
    }

    fn quad(world: Mat4, drawn: Mat4, age: u32) -> Mesh {
        let corners = [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0f32]];
        let seg = Segment {
            positions: corners.map(|[x, y]| drawn.transform_point3(Vec3::new(x, y, 0.0)).to_array()).to_vec(),
            colours: vec![[1.0; 4]; 4],
            uvs: vec![[0.0; 2]; 4],
            ..Segment::default()
        };
        Mesh {
            ref_index: 0,
            object: 1,
            properties: 2,
            world: world.to_cols_array(),
            z_matrix: None,
            depth: aerugo_sim::ppp::vfx::Depth::Unsorted,
            finals: false,
            flash: None,
            specular: None,
            body_copy: None,
            lights: None,
            ps2_light: None,
            situation: None,
            frame_event: None,
            segments: vec![seg],
            dim: false,
            z_correction: None,
            camera_fadeout: None,
            distortion: None,
            life: 5,
            motion: Motion::Parts(vec![Placed {
                slot: 0,
                age,
                first: 0,
                count: 4,
                drawn: drawn.to_cols_array(),
                work: None,
            }]),
        }
    }

    fn middle(m: &Mesh) -> Vec3 {
        let w = Mat4::from_cols_array(&m.world);
        m.segments[0].positions.iter().map(|p| w.transform_point3(Vec3::from(*p))).sum::<Vec3>() / 4.0
    }

    /// A sprite between two steps is between its two places in the world, whatever the camera did; its corners
    /// keep their size as it turns; a flat matrix does too; one that took a dead one's place stays where it is.
    #[test]
    fn sprites_move_between_steps() {
        let (v0, v1) = (Mat4::from_rotation_y(0.1), Mat4::from_rotation_y(0.25));
        for flat in [1.0, 0.0] {
            let at = |v: &Mat4, x: f32, turn: f32| {
                v.inverse()
                    * Mat4::from_translation(Vec3::new(x, 2.0, 30.0))
                    * Mat4::from_rotation_z(turn)
                    * Mat4::from_scale(Vec3::new(2.0, 2.0, flat))
            };
            let a = quad(v0, at(&v0, 0.0, 0.0), 1);
            let b = quad(v1, at(&v1, 4.0, 1.0), 2);
            let out = &effects(&[a], &[b], 0.5)[0];
            assert!((middle(out) - Vec3::new(2.0, 2.0, 30.0)).length() < 1e-3, "{}", middle(out));
            let p = &out.segments[0].positions;
            assert!(((Vec3::from(p[0]) - Vec3::from(p[1])).length() - 4.0).abs() < 1e-3);
        }
        let a = quad(v0, Mat4::from_translation(Vec3::X), 8);
        let b = quad(v0, Mat4::from_translation(Vec3::Y), 0);
        assert_eq!(effects(&[a], std::slice::from_ref(&b), 0.5)[0], b);
    }

    /// What hangs before the camera goes with it also in the step in which it begins anew; another thing far off does not
    /// come from there, and one that is still there does not hand its place on.
    #[test]
    fn a_thing_begun_anew_goes_on_with_the_camera() {
        let at = |x: f32, life: u64| {
            let mut m = quad(Mat4::from_translation(Vec3::X * x), Mat4::IDENTITY, 0);
            (m.motion, m.life) = (Motion::World, life);
            m
        };
        let x = |m: &Mesh| m.world[12];
        assert_eq!(x(&effects(&[at(0.0, 5)], &[at(4.0, 6)], 0.25)[0]), 1.0);
        assert_eq!(x(&effects(&[at(0.0, 5)], &[at(40.0, 6)], 0.25)[0]), 40.0);
        let both = effects(&[at(0.0, 5)], &[at(4.0, 5), at(8.0, 6)], 0.25);
        assert_eq!((x(&both[0]), x(&both[1])), (1.0, 8.0));
    }

    /// A sprite whose depth matrix has every axis along one line keeps its depth corners between their two places.
    #[test]
    fn flat_depth_matrices_move_between_steps() {
        let line = |y: f32| {
            Mat4::from_cols_array(&[
                -1.167_233_5,
                -0.087_897_666,
                0.374_141_78,
                0.0,
                0.692_335_7,
                0.052_135_833,
                -0.221_919_36,
                0.0,
                0.144_592_61,
                0.010_888_441,
                -0.046_347_316,
                0.0,
                120.0,
                y,
                457.0,
                1.0,
            ])
        };
        let corners = Mat4::from_cols_array(&[
            -1.0, -1.0, 0.0, 1.0, 1.0, -1.0, 0.0, 1.0, -1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 0.0, 1.0,
        ]);
        let at = |y: f32, age: u32| {
            let drawn = Mat4::from_translation(Vec3::new(120.0, y, 457.0)) * Mat4::from_rotation_z(0.3);
            let mut m = quad(Mat4::IDENTITY, drawn, age);
            m.segments[0].z_quads = vec![aerugo_sim::ppp::vfx::ZQuad {
                first: 0,
                drawn: (drawn * corners).to_cols_array(),
                work: (line(y) * corners).to_cols_array(),
                fade: None,
            }];
            let Motion::Parts(parts) = &mut m.motion else { unreachable!() };
            parts[0].work = Some(line(y).to_cols_array());
            m
        };
        let out = &effects(&[at(-58.0, 1)], &[at(-57.0, 2)], 0.5)[0];
        let work = Mat4::from_cols_array(&out.segments[0].z_quads[0].work);
        assert!(work.abs_diff_eq(line(-57.5) * corners, 1e-3), "{work:?}");
    }
}
