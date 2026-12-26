//! The title's ground without its stripes (Aerugo's own). The picture is a slow ramp of dark blues kept as BC1: 32 steps of
//! red and blue, 64 of green, one pair of colours to a block of 4 × 4, so that the ramp falls into columns 3 to 8 levels
//! apart. Here it is drawn even again as it is loaded: every texel is moved to the mean of the quiet ones round it, by no
//! more than the format's own error, and the levels between two of a byte's are spread as fine noise. Words, lines and
//! the logo stay as they are, and so does ground with a pattern of its own (the engraving at the right).

/// The pictures this is for (the title's, one a language).
pub fn wanted(path: &str) -> bool {
    path.contains("/map/titl/titl00/2d/tex/")
}

/// How far a colour may be from what the file says: half a step of its bits and the block's rounding.
const ERROR: [f32; 3] = [5.0, 3.5, 5.0];
/// A texel whose neighbours (2 to each side) differ by more than this is a drawing's edge.
const EDGE: u8 = 14;
/// The means' reach in blocks, widest first.
const REACH: [usize; 3] = [10, 5, 2];
/// A pattern's own strength, by the mean distance of the texels from their near mean: under the first a ramp's steps
/// alone, over the second left as it is.
const PATTERN: (f32, f32) = (1.6, 2.6);
/// A block's side.
const SIDE: usize = 4;

/// `pixels` (RGBA, `width` texels a row, both sides whole blocks) with its ramps even.
pub fn even(pixels: &mut [u8], width: usize) {
    let height = pixels.len() / 4 / width;
    let size = (width, height);
    let quiet = quiet(pixels, size);
    let grid = (width / SIDE, height / SIDE);
    let counts = blocks(size, |k| f32::from(quiet[k]));
    let file: Vec<Vec<f32>> = (0..3)
        .map(|c| blocks(size, |k| if quiet[k] != 0 { f32::from(pixels[k * 4 + c]) } else { 0.0 }))
        .collect();
    let file: Vec<Vec<f32>> = file.iter().map(|s| over(s, &counts)).collect();
    // How much of a pattern the ground has, over all colours.
    let near: Vec<Vec<f32>> = file.iter().map(|f| mean(f, &counts, grid, 1)).collect();
    let away = blocks(size, |k| {
        if quiet[k] == 0 {
            return 0.0;
        }
        let at = Between::new(k % width, k / width, grid);
        (0..3).map(|c| (f32::from(pixels[k * 4 + c]) - at.of(&near[c])).abs()).sum()
    });
    let pattern = mean(&over(&away, &counts), &counts, grid, 6);
    // The ramps by blocks: ever nearer means, held to what the file says.
    let ramps: Vec<Vec<f32>> = (0..3)
        .map(|c| {
            REACH.iter().fold(file[c].clone(), |now, &reach| {
                let round = mean(&now, &counts, grid, reach);
                round.iter().zip(&file[c]).map(|(r, f)| f + held(r - f, ERROR[c])).collect()
            })
        })
        .collect();
    let row = |(y, line): (usize, &mut [u8])| {
        for (x, texel) in line.chunks_exact_mut(4).enumerate() {
            if quiet[y * width + x] == 0 {
                continue;
            }
            let at = Between::new(x, y, grid);
            let plain = ((PATTERN.1 - at.of(&pattern)) / (PATTERN.1 - PATTERN.0)).clamp(0.0, 1.0);
            for c in 0..3 {
                let v = f32::from(texel[c]);
                let v = v + held(at.of(&ramps[c]) - v, ERROR[c]) * plain;
                texel[c] = (v + noise(x + c * 37, y + c * 17)) as u8;
            }
        }
    };
    let part = threads(height);
    std::thread::scope(|s| {
        for (n, lines) in pixels.chunks_mut(part * width * 4).enumerate() {
            s.spawn(move || {
                lines.chunks_exact_mut(width * 4).enumerate().for_each(|(y, l)| row((n * part + y, l)))
            });
        }
    });
}

/// A move of `d`, held to `most`; past it the mean is not the ramp's own (something else is near) and it counts less, at
/// twice not at all.
fn held(d: f32, most: f32) -> f32 {
    d.clamp(-most, most) * (2.0 - d.abs() / most).clamp(0.0, 1.0)
}

/// Each block's sum of a texel's value.
fn blocks((width, height): (usize, usize), of: impl Fn(usize) -> f32 + Sync) -> Vec<f32> {
    let wide = width / SIDE;
    let mut out = vec![0.0; wide * (height / SIDE)];
    let part = threads(height / SIDE);
    std::thread::scope(|s| {
        for (n, rows) in out.chunks_mut(part * wide).enumerate() {
            let of = &of;
            s.spawn(move || {
                for (y, row) in rows.chunks_exact_mut(wide).enumerate() {
                    for k in 0..SIDE * width {
                        row[k % width / SIDE] += of((n * part + y) * SIDE * width + k);
                    }
                }
            });
        }
    });
    out
}

/// How many of `rows` each thread takes.
fn threads(rows: usize) -> usize {
    rows.div_ceil(std::thread::available_parallelism().map_or(1, |n| n.get().min(8)))
}

fn over(sums: &[f32], counts: &[f32]) -> Vec<f32> {
    sums.iter().zip(counts).map(|(s, n)| if *n > 0.0 { s / n } else { 0.0 }).collect()
}

/// A texel's place between the middles of four blocks.
struct Between {
    at: [usize; 4],
    part: [f32; 2],
}

impl Between {
    fn new(x: usize, y: usize, (wide, high): (usize, usize)) -> Between {
        let along = |v: usize, n: usize| {
            let v = (v as f32 + 0.5) / SIDE as f32 - 0.5;
            let low = v.max(0.0) as usize;
            (low, (low + 1).min(n - 1), (v - low as f32).max(0.0))
        };
        let ((x0, x1, fx), (y0, y1, fy)) = (along(x, wide), along(y, high));
        Between { at: [y0 * wide + x0, y0 * wide + x1, y1 * wide + x0, y1 * wide + x1], part: [fx, fy] }
    }

    fn of(&self, plane: &[f32]) -> f32 {
        let [a, b, c, d] = self.at.map(|k| plane[k]);
        let (top, low) = (a + (b - a) * self.part[0], c + (d - c) * self.part[0]);
        top + (low - top) * self.part[1]
    }
}

/// 1 for a texel with no edge near it, else 0.
fn quiet(pixels: &[u8], (width, height): (usize, usize)) -> Vec<u8> {
    let line = width * 4;
    // The least (or most) of each byte and those up to 2 texels to its sides, then up to 2 rows above and below.
    let five = |pick: fn(u8, u8) -> u8| {
        let mut rows = pixels.to_vec();
        for (row, from) in rows.chunks_exact_mut(line).zip(pixels.chunks_exact(line)) {
            for by in [4, 8] {
                row[by..].iter_mut().zip(from).for_each(|(v, o)| *v = pick(*v, *o));
                row.iter_mut().zip(&from[by..]).for_each(|(v, o)| *v = pick(*v, *o));
            }
        }
        let mut out = rows.clone();
        for by in [line, 2 * line] {
            out[by..].iter_mut().zip(&rows).for_each(|(v, o)| *v = pick(*v, *o));
            out.iter_mut().zip(&rows[by..]).for_each(|(v, o)| *v = pick(*v, *o));
        }
        out
    };
    let (low, high) = std::thread::scope(|s| {
        let low = s.spawn(|| five(u8::min));
        let high = five(u8::max);
        (low.join().expect("no panic"), high)
    });
    let mut out = vec![0; width * height];
    for ((q, l), h) in out.iter_mut().zip(low.chunks_exact(4)).zip(high.chunks_exact(4)) {
        *q = u8::from((0..3).all(|c| h[c] - l[c] <= EDGE));
    }
    out
}

/// The mean of the blocks within `reach` rows and columns by how many quiet texels each has, taken twice (a tent).
fn mean(plane: &[f32], counts: &[f32], (wide, high): (usize, usize), reach: usize) -> Vec<f32> {
    let mut sum: Vec<f32> = plane.iter().zip(counts).map(|(v, n)| v * n).collect();
    let mut count = counts.to_vec();
    let mut column = vec![0.0; high];
    for p in [&mut sum, &mut count] {
        for _ in 0..2 {
            p.chunks_exact_mut(wide).for_each(|row| run(row, reach));
            for x in 0..wide {
                column.iter_mut().enumerate().for_each(|(y, v)| *v = p[y * wide + x]);
                run(&mut column, reach);
                column.iter().enumerate().for_each(|(y, v)| p[y * wide + x] = *v);
            }
        }
    }
    sum.iter().zip(&count).zip(plane).map(|((s, n), v)| if *n > 1e-3 { s / n } else { *v }).collect()
}

/// Every value of a line as the sum of those within `reach`, over how many the reach has.
fn run(line: &mut [f32], reach: usize) {
    let from = line.to_vec();
    let over = 1.0 / (2 * reach + 1) as f64;
    let mut sum: f64 = from[..reach.min(from.len())].iter().map(|&v| f64::from(v)).sum();
    for (k, v) in line.iter_mut().enumerate() {
        if let Some(&next) = from.get(k + reach) {
            sum += f64::from(next);
        }
        if k > reach {
            sum -= f64::from(from[k - reach - 1]);
        }
        *v = (sum * over) as f32;
    }
}

/// Jimenez's interleaved gradient noise, 0 to 1 (as the picture's last step has it: gfx/shaders/finish.comp).
fn noise(x: usize, y: usize) -> f32 {
    (52.982_918 * (x as f32 * 0.067_110_56 + y as f32 * 0.005_837_15).fract()).fract()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: usize = 256;

    /// A ramp of 24 levels over 256 texels kept in steps of 8, with a white bar over it.
    fn picture() -> Vec<u8> {
        (0..WIDTH * 128)
            .flat_map(|k| {
                let (x, y) = (k % WIDTH, k / WIDTH);
                let step = ((x as f32 * 24.0 / 256.0 / 8.0).round() * 8.0) as u8 + 20;
                if (60..64).contains(&y) { [255; 4] } else { [step, step, step, 255] }
            })
            .collect()
    }

    #[test]
    fn a_ramp_comes_out_even_and_a_line_stays() {
        let mut p = picture();
        even(&mut p, WIDTH);
        // The mean of 8 × 8 texels, far from the bar: the ramp itself, where the file's steps are up to 4 away.
        let mean = |p: &[u8], x: usize| {
            (0..64).map(|k| f32::from(p[((8 + k / 8) * WIDTH + x + k % 8) * 4])).sum::<f32>() / 64.0
        };
        let ramp = |x: usize| 20.0 + (x as f32 + 4.0) * 24.0 / 256.0;
        let worst = |p: &[u8]| (48..200).map(|x| (mean(p, x) - ramp(x)).abs()).fold(0.0, f32::max);
        assert!(worst(&picture()) > 3.0);
        assert!(worst(&p) < 1.2, "{}", worst(&p));
        let bar = 58 * WIDTH * 4..66 * WIDTH * 4;
        assert_eq!(p[bar.clone()], picture()[bar]);
        assert!(p.chunks_exact(4).all(|t| t[3] == 255));
    }

    #[test]
    fn a_colour_moves_no_further_than_the_files_error() {
        let (before, mut p) = (picture(), picture());
        even(&mut p, WIDTH);
        assert!(p.iter().zip(&before).all(|(a, b)| a.abs_diff(*b) <= 6));
    }
}
