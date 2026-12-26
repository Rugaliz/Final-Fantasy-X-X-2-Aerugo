//! The map's wave step (913200, once a frame from the main loop's map part: 908550 → 9131d0): the screen wave
//! of underwater scenes. It hands the remaster's Distortion its strength and the 81 points of its 9 × 9 grid —
//! each point's colour and the place of the picture it shows, pushed about by sines along the rows and the
//! columns — and moves the wave's two phases on.
//!
//! The Distortion (one for the whole game) then shows the frame through that grid: each frame it copies the
//! scene into its own picture (blended over the last one by its strength, at most 0.8; a plain copy when it
//! is fresh) and draws the grid from it over the scene (Distortion::renderDistortion 6c2dc0).

use super::Distortion;

/// One point of the Distortion's grid: its colour (the wave's bytes / 128) and the picture's point it shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridPoint {
    pub colour: [f32; 4],
    pub uv: [f32; 2],
}

/// The grid's side: 9 points, 8 squares.
pub const SIDE: usize = 9;

/// The grid as the Distortion makes it (6c28e0, 6c2bb0): white, each point showing its own place. Point
/// `row * 9 + column` stands at (row / 4 − 1, column / 4 − 1) of the screen.
pub fn plain_grid() -> [GridPoint; SIDE * SIDE] {
    std::array::from_fn(|k| GridPoint {
        colour: [1.0; 4],
        uv: [(k / SIDE) as f32 * 0.125, (k % SIDE) as f32 * 0.125],
    })
}

const TWO_PI: f64 = std::f64::consts::TAU;

/// A running phase a step on, kept within a turn (over π: a turn less).
fn moved_on(phase: f32, step: f32) -> f32 {
    let p = (f64::from(step) + f64::from(phase)) as f32;
    if std::f64::consts::PI < f64::from(p) { (f64::from(p) - TWO_PI) as f32 } else { p }
}

fn turn(x: f32) -> f32 {
    (f64::from(x) % TWO_PI) as f32
}

fn sin(x: f32) -> f32 {
    f64::from(x).sin() as f32
}

impl Distortion {
    /// 913200: `camera` is the camera matrix the main loop hands the map (90a140), `screen` the camera's
    /// screen distance (its record's +0xc9c): with the wave's flag 1 they place the water's surface on the
    /// screen, and the wave grows from that line down.
    pub fn wave_step(&mut self, camera: &[f32; 16], screen: f32) {
        let flags = self.flags;
        let [speed, along, amplitude] = self.wave;
        let amp = f64::from(amplitude);
        let (phase_0, phase_1) = (f32::from_bits(self.phases[0]), f32::from_bits(self.phases[1]));
        // The surface's line: the point (0, −height, 1) through the camera matrix's inverse, as a screen line.
        let mut surface = 0.0f32;
        if flags & 1 != 0 {
            let m = camera;
            let place = -(m[6] * m[14] + m[4] * m[12] + m[5] * m[13]);
            let y = place + m[6] - m[5] * self.surface_height;
            let unit = ((208.0 / f64::from(screen)) * 64.0) as f32;
            surface = ((f64::from(y) / f64::from(unit)) * 208.0 - 208.0) as f32;
        }
        // 642f30: the Distortion's strength.
        self.start = (f64::from(self.strength as f32) * 0.007_812_5) as f32;
        let step = (f64::from(along) * 64.0) as f32;
        let (along_3, back_3) = (f64::from(along) * 3.0, -f64::from(phase_0) * 3.0);
        // How much of the wave a point takes (0 at the surface's line, 1 from 128 lines under it), and the
        // columns' running phase: both go on from row to row where a row does not set them.
        let mut share = 0.0f32;
        let mut down = 0.0f32;
        for row in 0..SIDE {
            // The row's two sines for the points' place along the rows.
            let at = if row == 0 { 0.0f32 } else { (row * 64 + 64) as f32 };
            let first = sin(turn((f64::from(along) * f64::from(at) + f64::from(phase_0)) as f32));
            let second = sin(turn((f64::from(at) * along_3 + back_3) as f32));
            let across = (f64::from(row as f32) * 0.125) as f32;
            let mut third = 0.0f32;
            if row != 0 {
                down = turn(phase_1);
                third = turn((-f64::from(phase_1) * 3.0) as f32);
            }
            for column in 0..SIDE {
                if row != 0 {
                    if flags & 1 == 0 {
                        share = 1.0;
                    } else {
                        if flags & 2 == 0 {
                            let line = (f64::from(column as f32) * 52.0) as f32;
                            share = (f64::from(line + surface) * 0.007_812_5) as f32;
                        }
                        share = if share < 0.0 { 0.0 } else { share.min(1.0) };
                    }
                }
                let t = f64::from(share);
                let u = (f64::from(across) + f64::from(first) * amp * t) as f32;
                let v = (f64::from(sin(down)) * amp * t
                    + f64::from((f64::from(column as f32) * 0.125) as f32)) as f32;
                down = moved_on(down, step);
                let u = (f64::from(amplitude) * f64::from(second) / 3.0 * t + f64::from(u)) as f32;
                // The second sine down the columns: the first row counts it from the column, the others run it.
                let sine = if row == 0 {
                    let from = f64::from(along) * 3.0 * f64::from((column * 0x34) as f32)
                        + 3.0 * -f64::from(phase_1);
                    sin(turn(from as f32))
                } else {
                    let s = sin(third);
                    third = moved_on(third, step);
                    s
                };
                let v = (f64::from(sine) * amp / 3.0 * t + f64::from(v)) as f32;
                let (u, v) = (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
                // Above the full wave the colour goes from none (grey, alpha 0) to the wave's.
                let bytes = if flags & 1 == 0 || share >= 1.0 {
                    [u32::from(self.rgb[0]), u32::from(self.rgb[1]), u32::from(self.rgb[2]), 0x80]
                } else {
                    let towards = |c: u8| ((f64::from(c) - 128.0) * t + 128.0) as i64 as u32;
                    [
                        towards(self.rgb[0]),
                        towards(self.rgb[1]),
                        towards(self.rgb[2]),
                        (t * 128.0) as i64 as u32,
                    ]
                };
                // 6c3240: point row × 9 + 8 − column, the picture's v from the bottom.
                self.grid[row * SIDE + (SIDE - 1) - column] = GridPoint {
                    colour: bytes.map(|b| (f64::from(b as f32) * 0.007_812_5) as f32),
                    uv: [u, 1.0 - v],
                };
            }
        }
        self.frames = self.frames.wrapping_add(1);
        self.phases[0] = ((f64::from(speed) * 1.5 + f64::from(phase_0)) as f32).to_bits();
        self.phases[1] = (phase_1 + speed).to_bits();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub struct Case {
        flags: u32,
        height: f32,
        phases: [f32; 2],
        wave: [f32; 3],
        strength: i32,
        rgb: [u8; 3],
        screen: f32,
        camera: [f32; 16],
        strength_set: f32,
        phases_after: [f32; 2],
        points: &'static [(usize, usize, [f32; 4], [f32; 2])],
    }

    include!("wave_cases.rs");

    /// The step against the original's, run offline over four sets of values: every point of the grid, the
    /// strength and the phases.
    #[test]
    fn the_step_matches_the_original() {
        for (n, case) in CASES.iter().enumerate() {
            let mut d = Distortion {
                flags: case.flags,
                surface_height: case.height,
                phases: [case.phases[0].to_bits(), case.phases[1].to_bits(), 0, 0],
                wave: case.wave,
                strength: case.strength,
                rgb: case.rgb,
                ..Distortion::default()
            };
            d.wave_step(&case.camera, case.screen);
            assert_eq!(d.start, case.strength_set, "case {n}: strength");
            for k in 0..2 {
                let after = f32::from_bits(d.phases[k]);
                assert!((after - case.phases_after[k]).abs() < 1e-6, "case {n}: phase {k} {after}");
            }
            assert_eq!(case.points.len(), SIDE * SIDE);
            for &(row, column, colour, [u, v]) in case.points {
                let p = d.grid[row * SIDE + (SIDE - 1) - column];
                let near = |a: f32, b: f32| (a - b).abs() < 2e-6;
                assert!(
                    (0..4).all(|k| near(p.colour[k], colour[k]))
                        && near(p.uv[0], u)
                        && near(1.0 - p.uv[1], v),
                    "case {n}, row {row}, column {column}: {p:?} against {colour:?} ({u}, {v})"
                );
            }
        }
    }
}
