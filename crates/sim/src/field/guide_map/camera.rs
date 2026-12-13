//! The guide map's camera (rcbgGuideUpdateEx 91da80, up to the frame): a look from above on the map's middle, or on
//! the player when the map is too large for the farthest camera distance, through a projection of its own for the
//! 2D marks and through the remaster's guide camera for the model. Checked against the original's code run offline
//! (re/tools/emu/guide_map.py). Trace: re/spec/guide-map.md.

use super::model::Model;
use crate::battle::special::turn_y;
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, vu0_inverse};
use crate::event_camera::view::{projection, view_matrix};

fn d(x: f32) -> f64 {
    f64::from(x)
}

/// What the camera reads besides the object and its model.
#[derive(Debug, Clone, Copy)]
pub struct Surroundings {
    /// The event's number ([1330844]).
    pub event: u16,
    /// The scene draws in three dimensions (graphicIs3DScene [ccb9c0]), not as a cropped picture's.
    pub three_d: bool,
    /// The first screen slot's distance, middle, depth buffer range and planes ([113701c], [1137020] / [1137024],
    /// [1137000] / [1137004], [1137008] / [113700c]).
    pub distance: f32,
    pub middle: [f32; 2],
    pub depth: [f32; 2],
    pub planes: [f32; 2],
    /// The background's current scene: the game units of one of its own (+0xf4), and whether its layers are in the
    /// PS2's own memory (+0xfc), which deepens its planes.
    pub units: f32,
    pub deep: bool,
    /// The page's turn (86b9a0, radians).
    pub turn: f32,
    /// The player's marker (none: the event lists none).
    pub player: Option<[f32; 3]>,
}

/// The camera's matrices.
#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    /// 9204b0's look.
    pub view: Mat,
    /// The map turned about the place looked at (the model's +0x100).
    pub turned: Mat,
    /// From the game's ground to the PS2's 2D space (before the divide).
    pub marks: Mat,
    /// The model's place in the remaster's scene ([230fce0], the look's inverse, times the object's +0x10; the last
    /// row set: 717620).
    pub model_world: Mat,
}

/// The look's picture scaled for the model (+0x10 takes it after the view): what makes the remaster's camera, with
/// the scene's lens, show the model where the guide map's own projection puts the marks.
fn lens_scale(at: &Surroundings) -> [f32; 2] {
    let tan = 0.392_699_092_626_571_66_f64.tan() as f32;
    let seen = match at.event {
        0xec => 724.07,
        0x142 => 579.4,
        _ => ((d(at.distance) + d(at.distance)) * d(tan)) as f32,
    };
    let mut x = (645.119_995_117_187_5 / d(seen)) as f32;
    let high = (d(x) * 1.166_666_626_930_236_8 * 416.0 / 448.0) as f32;
    if at.three_d {
        x = (0.982_800_006_866_455_1 * d(x)) as f32;
        return [x, (0.982_800_006_866_455_1 * d(high)) as f32];
    }
    let mut y = (d(high) * 1.330_000_042_915_344_2 * 416.0 / 448.0) as f32;
    const FLAT: f64 = 0.865_000_009_536_743_2;
    if matches!(at.event, 0x131 | 0xb4 | 0xb6 | 0x100 | 0xb5 | 0xf3) {
        x = (d(x) * 0.800_000_011_920_929) as f32;
        y = (d(y) * FLAT) as f32;
    }
    match at.event {
        0xab => {
            x = (d(x) * FLAT) as f32;
            y = (FLAT * d(y)) as f32;
        }
        0x9e => {
            x = (d(x) * 1.100_000_023_841_858) as f32;
            y = (d(y) * 1.164_999_961_853_027_3) as f32;
        }
        0x114 | 0x142 => {
            x = (d(x) * 0.969_999_015_331_268_3) as f32;
            y = (d(y) * 1.039_999_008_178_711) as f32;
        }
        _ => {}
    }
    [x, y]
}

/// 9202e0: the 45° projection of the 2D marks about the guide map's centre.
fn marks_projection(at: &Surroundings, centre: [f32; 2]) -> Mat {
    let tan = (45.0 * 0.5 * 0.017_453_292_384_743_69_f64).tan() as f32;
    let wide = (d(at.distance) * 2.0 * d(tan)) as f32;
    let x = (512.0 / d(wide)) as f32;
    let y = (1.166_666_626_930_236_8 * d(x)) as f32;
    let planes = if at.deep {
        [(d(at.planes[0]) * 10.0) as f32, (d(at.planes[1]) * 65536.0 * 2.0) as f32]
    } else {
        at.planes
    };
    let middle = [at.middle[0] + centre[0], at.middle[1] + centre[1]];
    projection(at.distance, [x, y], middle, at.depth, planes)
}

fn translation(v: [f32; 3]) -> Mat {
    let mut m = IDENTITY;
    (m[12], m[13], m[14]) = (v[0], v[1], v[2]);
    m
}

/// The camera for a model at the guide map's `scale` (size / 256) and `centre` (from the frame's middle), no farther
/// than `farthest`.
pub fn camera(model: &Model, scale: f32, centre: [f32; 2], farthest: f32, at: &Surroundings) -> Camera {
    let mut target = model.centre();
    let mut eye = target;
    eye[1] = (d(eye[1]) - (d(model.extent()) * 4.0) / d(scale)) as f32;
    let top = -farthest;
    if top > eye[1] {
        eye[1] = top;
        if let Some([x, _, z]) = at.player {
            // 91cb70.
            let per_unit = (1.0 / d(at.units)) as f32;
            target = [x, 0.0, z, 1.0].map(|v| v * per_unit);
        }
    }
    // 9204b0: both in game units (9200a0; w kept).
    let placed = |v: [f32; 4]| [v[0] * at.units, v[1] * at.units, v[2] * at.units, v[3]];
    let view = view_matrix(placed(eye), placed(target), [0.0, 0.0, 1.0, 0.0], 0.0);
    // 91cae0: the place the map turns about, at ten game units to one of the model's.
    let pivot = [target[0] * 10.0, target[1] * 10.0, target[2] * 10.0];
    let turned = mul(&turn_y(&IDENTITY, at.turn), &translation(pivot.map(|v| -v)));
    let turned = mul(&translation(pivot), &turned);
    let [sx, sy] = lens_scale(at);
    let mut stretch = IDENTITY;
    (stretch[0], stretch[5]) = (sx, sy);
    let model_view = mul(&stretch, &mul(&view, &mul(&turned, &model.local)));
    let mut model_world = mul(&vu0_inverse(&view), &model_view);
    (model_world[3], model_world[7], model_world[11], model_world[15]) = (0.0, 0.0, 0.0, 1.0);
    let marks = mul(&marks_projection(at, centre), &mul(&view, &turned));
    Camera { view, turned, marks, model_world }
}

impl Camera {
    /// A place on the ground (or any point) in the PS2's 2D space (6ed2e0 and its divide 6ed420).
    pub fn project(&self, p: [f32; 3]) -> [f32; 2] {
        let v = apply4(&self.marks, [p[0], p[1], p[2], 1.0]);
        [v[0] / v[3], v[1] / v[3]]
    }
}
