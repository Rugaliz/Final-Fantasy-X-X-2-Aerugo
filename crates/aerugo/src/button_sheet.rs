//! PlayStation button pictures (Aerugo's own; the remaster has an Xbox pad's only): the game's pad sheet with its lettered
//! buttons drawn over, cell for cell.

/// How much larger than the game's sheet ours is.
const LARGER: usize = 3;
/// The sheet's cells across and down.
const CELLS: (usize, usize) = (12, 8);

type Point = (f32, f32);

fn to_line(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// How far a point is from the nearest of some strokes, each a line through its points.
fn to_strokes(p: Point, strokes: &[&[Point]]) -> f32 {
    let lines = strokes.iter().flat_map(|s| s.windows(2)).map(|w| to_line(p, w[0], w[1]));
    lines.fold(f32::MAX, f32::min)
}

/// A letter or figure in a box one unit wide and high (y down).
fn strokes(of: char) -> &'static [&'static [Point]] {
    match of {
        'L' => &[&[(0.1, 0.0), (0.1, 1.0), (0.9, 1.0)]],
        'R' => &[
            &[(0.1, 1.0), (0.1, 0.0), (0.65, 0.0), (0.88, 0.13), (0.88, 0.4), (0.65, 0.53), (0.1, 0.53)],
            &[(0.5, 0.53), (0.92, 1.0)],
        ],
        '1' => &[&[(0.2, 0.22), (0.55, 0.0), (0.55, 1.0)]],
        '2' => &[&[(0.1, 0.2), (0.3, 0.0), (0.7, 0.0), (0.88, 0.2), (0.88, 0.4), (0.1, 1.0), (0.92, 1.0)]],
        _ => &[&[
            (0.1, 0.12),
            (0.3, 0.0),
            (0.7, 0.0),
            (0.88, 0.17),
            (0.88, 0.33),
            (0.65, 0.48),
            (0.4, 0.48),
            (0.65, 0.48),
            (0.88, 0.64),
            (0.88, 0.83),
            (0.7, 1.0),
            (0.3, 1.0),
            (0.1, 0.88),
        ]],
    }
}

#[derive(Clone, Copy)]
enum Picture {
    Square,
    Cross,
    Circle,
    Triangle,
    /// A shoulder button with its name.
    Shoulder(char, char),
    /// A stick pressed in.
    Stick(char, char),
}

/// The colour of a picture at a point of its cell (−1 to 1 from the middle, y down): red, green, blue and how much of it.
fn colour(picture: Picture, p: Point, pixel: f32) -> [f32; 4] {
    let edge = |distance: f32| (0.5 - distance / pixel).clamp(0.0, 1.0);
    let round = (p.0.hypot(p.1)) - 0.86;
    let body = match picture {
        Picture::Shoulder(..) => {
            let (x, y) = ((p.0.abs() - 0.66).max(0.0), (p.1.abs() - 0.46).max(0.0));
            x.hypot(y) - 0.2
        }
        _ => round,
    };
    let named = |a: char, b: char| {
        let place = |q: f32| ((p.0 - q) / 0.44, (p.1 + 0.36) / 0.72);
        let near = |c: char, q: f32| {
            let at = place(q);
            // (The box is higher than wide: distances are measured in the cell's own units.)
            let own: Vec<Vec<Point>> =
                strokes(c).iter().map(|s| s.iter().map(|v| (v.0 * 0.44, v.1 * 0.72)).collect()).collect();
            let own: Vec<&[Point]> = own.iter().map(Vec::as_slice).collect();
            to_strokes((at.0 * 0.44, at.1 * 0.72), &own)
        };
        (near(a, -0.5).min(near(b, 0.06)) - 0.075, [0.95, 0.95, 0.95])
    };
    let (sign, light) = match picture {
        Picture::Cross => (
            to_strokes(p, &[&[(-0.4, -0.4), (0.4, 0.4)], &[(-0.4, 0.4), (0.4, -0.4)]]) - 0.075,
            [0.56, 0.74, 1.0],
        ),
        Picture::Circle => ((p.0.hypot(p.1) - 0.44).abs() - 0.075, [1.0, 0.5, 0.48]),
        Picture::Square => {
            let s = 0.38;
            (to_strokes(p, &[&[(-s, -s), (s, -s), (s, s), (-s, s), (-s, -s)]]) - 0.075, [0.96, 0.62, 0.88])
        }
        Picture::Triangle => {
            let corners = [(0.0, -0.52), (0.47, 0.3), (-0.47, 0.3), (0.0, -0.52)];
            (to_strokes(p, &[&corners]) - 0.075, [0.45, 0.88, 0.7])
        }
        Picture::Shoulder(a, b) | Picture::Stick(a, b) => named(a, b),
    };
    // The button: dark, lighter to the top, with a light rim.
    let shade = 0.17 - 0.07 * p.1;
    let rim = edge((body + 0.06).abs() - 0.03) * 0.35;
    let on = edge(sign);
    let base = shade + rim;
    let mix = |c: f32| base + (c - base) * on;
    [mix(light[0]), mix(light[1]), mix(light[2]), edge(body)]
}

/// The game's pad sheet (RGBA, `w` × `h`, its rows from the bottom up as the game keeps them) with PlayStation buttons:
/// the pixels and their size.
pub fn playstation(sheet: &[u8], w: usize, h: usize) -> (Vec<u8>, usize, usize) {
    let (nw, nh) = (w * LARGER, h * LARGER);
    let mut out = vec![0u8; nw * nh * 4];
    // The rest of the sheet larger, by how much of its pixels is seen.
    for y in 0..nh {
        for x in 0..nw {
            let at = |v: usize, most: usize| {
                let f = ((v as f32 + 0.5) / LARGER as f32 - 0.5).clamp(0.0, (most - 1) as f32);
                (f as usize, (f as usize + 1).min(most - 1), f.fract())
            };
            let ((x0, x1, fx), (y0, y1, fy)) = (at(x, w), at(y, h));
            let mut sum = [0.0f32; 4];
            for (sx, sy, share) in [
                (x0, y0, (1.0 - fx) * (1.0 - fy)),
                (x1, y0, fx * (1.0 - fy)),
                (x0, y1, (1.0 - fx) * fy),
                (x1, y1, fx * fy),
            ] {
                let p = &sheet[(sy * w + sx) * 4..][..4];
                let seen = f32::from(p[3]) * share;
                (0..3).for_each(|k| sum[k] += f32::from(p[k]) * seen);
                sum[3] += seen;
            }
            let to = &mut out[(y * nw + x) * 4..][..4];
            (0..3).for_each(|k| to[k] = (sum[k] / sum[3].max(1e-3)).round() as u8);
            to[3] = sum[3].round() as u8;
        }
    }
    let buttons = [
        (0, 0, Picture::Square),
        (1, 0, Picture::Cross),
        (2, 0, Picture::Circle),
        (3, 0, Picture::Triangle),
        (4, 0, Picture::Shoulder('L', '1')),
        (5, 0, Picture::Shoulder('R', '1')),
        (6, 0, Picture::Shoulder('L', '2')),
        (7, 0, Picture::Shoulder('R', '2')),
        (10, 0, Picture::Stick('L', '3')),
        (11, 0, Picture::Stick('R', '3')),
        (0, 4, Picture::Stick('L', '3')),
        (1, 4, Picture::Stick('R', '3')),
    ];
    let (cw, ch) = (nw / CELLS.0, nh / CELLS.1);
    for (column, row, picture) in buttons {
        for y in 0..ch {
            for x in 0..cw {
                let p = |v: usize, of: usize| (v as f32 + 0.5) / of as f32 * 2.0 - 1.0;
                let c = colour(picture, (p(x, cw), p(y, ch)), 2.0 / cw as f32);
                // (From the bottom up: the sheet's first row of cells is its last rows of pixels, upside down.)
                let to = ((nh - 1 - (row * ch + y)) * nw + column * cw + x) * 4;
                (0..4).for_each(|k| out[to + k] = (c[k].clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
    }
    (out, nw, nh)
}

#[cfg(test)]
mod tests {
    /// The lettered buttons are drawn over, the arrows and pills stay.
    #[test]
    fn only_the_lettered_buttons_change() {
        let (w, h) = (408, 272);
        let sheet = [10, 200, 30, 255].repeat(w * h);
        let (px, nw, nh) = super::playstation(&sheet, w, h);
        let at = |column: usize, row: usize| {
            let (x, y) = (column * nw / 12 + nw / 24, nh - 1 - (row * nh / 8 + nh / 16));
            <[u8; 4]>::try_from(&px[(y * nw + x) * 4..][..4]).unwrap()
        };
        assert_eq!((nw, nh), (1224, 816));
        assert_eq!(at(8, 0), [10, 200, 30, 255]);
        assert_eq!(at(0, 1), [10, 200, 30, 255]);
        let cross = at(1, 0);
        assert!(cross[2] > 230 && cross[0] < 180, "{cross:?}");
    }
}
