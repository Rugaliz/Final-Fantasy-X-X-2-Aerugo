//! The guide map's unexplored ground (the walk table, on four maps alone: 91ce50): 64 × 64 squares of 40 units, a bit
//! each in the save, set round the player as it walks (91f420); those not yet set are drawn into the stencil the
//! map's model is tested against (rcbgGuideUpdateWalk 91ecb0, "RenderMiniMapFog"). Checked against the original's code
//! run offline (re/tools/emu/guide_map.py). Trace: re/spec/guide-map.md.

use super::camera::Camera;
use super::draw::FrameBox;
use super::model::Model;

/// The maps with a walk table (the save image's +4; the game's event table has no file for any of them) and where the save keeps them (+0x350c, 0x200 bytes each).
const MAPS: [u16; 4] = [0x246, 0x248, 0x24e, 0x24f];
const TABLES: usize = 0x350c;
const TABLE: usize = 0x200;
/// A square's side.
const SQUARE: f64 = 40.0;
/// What the original gives an explored square's corners for a depth (its bit as an unsigned word, −1): past the 2D
/// camera's far plane.
const EXPLORED: f32 = 4_294_967_296.0;

fn d(x: f32) -> f64 {
    f64::from(x)
}

/// 91ce50: where the save keeps the map's walk table.
pub fn table_of(map: u16) -> Option<std::ops::Range<usize>> {
    let i = MAPS.iter().position(|&m| m == map)?;
    Some(TABLES + i * TABLE..TABLES + (i + 1) * TABLE)
}

/// 91f420: the squares round the player (a diamond two across) marked as walked.
pub fn walk(table: &mut [u8], model: &Model, x: f32, z: f32) {
    let near = (d(model.min[0]) * 10.0) as f32;
    let far = (d(model.max[2]) * 10.0) as f32;
    let column = ((d(x) - d(near)) / SQUARE) as i32;
    let row = ((d(far) - d(z)) / SQUARE) as i32;
    const ACROSS: [i32; 13] = [0, -1, 0, 1, -2, -1, 0, 1, 2, -1, 0, 1, 0];
    const DOWN: [i32; 13] = [-2, -1, -1, -1, 0, 0, 0, 0, 0, 1, 1, 1, 2];
    for (a, b) in ACROSS.iter().zip(DOWN) {
        let cell = (row + b).clamp(0, 0x3f) * 0x40 + (column + a).clamp(0, 0x3f);
        if let Some(byte) = table.get_mut((cell >> 3) as usize) {
            *byte |= 1 << (cell & 7);
        }
    }
}

/// rcbgGuideUpdateWalk 91ecb0: the squares of the rows near the frame, each four corners (x, y in the 2D camera's HD
/// space, z 0 or [`EXPLORED`]); `corner` is the screen corner the guide map stands in.
pub fn squares(
    table: &[u8],
    model: &Model,
    camera: &Camera,
    frame: &FrameBox,
    corner: u32,
) -> Vec<[[f32; 3]; 4]> {
    let across = (1920.0 * 0.001_953_125_f64) as f32;
    let down = (1080.0 / 416.0_f64) as f32;
    let (half_w, half_h) = (960.0f32, 540.0f32);
    let (sx, ox, sy, oy) = match corner {
        1..=4 => {
            let x = if corner <= 2 { -1317.0 } else { -1243.0 };
            let y = if corner % 2 == 1 { -1820.0 } else { -1860.0 };
            (
                (d(across) * 0.75) as f32,
                (d(across) * x - d(half_w)) as f32,
                down,
                (d(down) * y - d(half_h)) as f32,
            )
        }
        _ => (0.75, 0.0, 1.0, 0.0),
    };
    let [_, top, _, bottom] = frame.placed();
    let (top, bottom) = ((d(top) - 40.0) as f32, (d(bottom) + 40.0) as f32);
    let left = ((d(model.min[0]) - 2.0) * 10.0) as f32;
    let far = ((d(model.max[2]) + 2.0) * 10.0) as f32;
    let on_screen = |x: f32, z: f32, depth: f32| {
        let [px, py] = camera.project([x, 0.0, z]);
        [(d(px) * d(sx) + d(ox)) as f32, (d(py) * d(sy) + d(oy)) as f32, depth]
    };
    let mut out = Vec::new();
    for row in 0..0x40usize {
        let z = (d(far) - row as f64 * SQUARE) as f32;
        let next = (d(z) - SQUARE) as f32;
        if bottom < camera.project([left, 0.0, next])[1] || top > camera.project([left, 0.0, z])[1] {
            continue;
        }
        let mut x = left;
        for column in 0..0x40usize {
            let walked = table.get(row * 8 + column / 8).is_some_and(|b| b >> (column % 8) & 1 != 0);
            let depth = if walked { EXPLORED } else { 0.0 };
            let right = (d(x) + SQUARE) as f32;
            out.push([
                on_screen(x, z, depth),
                on_screen(x, next, depth),
                on_screen(right, z, depth),
                on_screen(right, next, depth),
            ]);
            x = right;
        }
    }
    out
}
