//! The effect library's planar geometry on x/z: headings, turning a point, a line through a circle and the
//! point where a camera line leaves it (op_point_get_line_circle). Each value the original stores is rounded to
//! f32; what stays on the FPU is kept wide (f64 here).

/// The constants the original uses for π and π/2 (doubles of the f32 values).
const PI: f64 = 3.141592025756836;
const HALF_PI: f64 = 1.570796012878418;

fn d(x: f32) -> f64 {
    f64::from(x)
}

/// __ftol2: truncation toward zero.
fn ftol(x: f64) -> i32 {
    x.trunc() as i64 as i32
}

/// 7e6d80(x0, y0, x1, y1): the heading from the first point to the second, by quadrant: the quadrant's quarter
/// turns plus the arctangent of the smaller over the larger part (or its complement).
pub fn heading(x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let dx = x1 - x0;
    let dy = y1 - y0;
    // fcom against 0 sets C0 for "less" and for unordered.
    let below = |v: f32| v.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) && v != 0.0;
    let (q, a, b) = if below(dx) {
        if below(dy) { (2, -dx, -dy) } else { (1, dy, -dx) }
    } else if below(dy) {
        (3, -dy, dx)
    } else {
        (0, dx, dy)
    };
    // "Less" is the only order taking the complement (unordered divides as not less).
    let part = if a.partial_cmp(&b) != Some(std::cmp::Ordering::Less) {
        (d(b) / d(a)).atan() as f32
    } else {
        (HALF_PI - (d(a) / d(b)).atan()) as f32
    };
    (HALF_PI * f64::from(q) + d(part)) as f32
}

/// 7ea9d0(cx, cy, angle, x, y): the point turned about (cx, cy) by −angle's cosine and sine.
pub fn turn_point(cx: f32, cy: f32, angle: f32, x: f32, y: f32) -> (f32, f32) {
    let a = -angle;
    let c = d(a).cos() as f32;
    let s = d(a).sin() as f32;
    let dx = x - cx;
    let dy = y - cy;
    let ox = (d(cx) + (d(s) * d(dy) + d(c) * d(dx))) as f32;
    let oy = ((d(c) * d(dy) - d(s) * d(dx)) + d(cy)) as f32;
    (ox, oy)
}

/// 7e6e50(px, py, r, x0, y0, x1, y1): where the line through (x0, y0) and (x1, y1) crosses the circle about
/// (px, py) of radius r: how many points (0–2) and the points.
pub fn line_circle(px: f32, py: f32, r: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> (u32, [(f32, f32); 2]) {
    let h = heading(x0, y0, x1, y1);
    let ry = py - y0;
    let rx = px - x0;
    let (_, oy) = turn_point(0.0, 0.0, -h, rx, ry);
    let mut out = [(0.0, 0.0); 2];
    if r < oy.abs() {
        return (0, out);
    }
    let half = (d(r) * d(r) - d(oy) * d(oy)).sqrt() as f32;
    let y = py - oy;
    out[0] = turn_point(px, py, h, px + half, y);
    if half == 0.0 {
        return (1, out);
    }
    out[1] = turn_point(px, py, h, px - half, y);
    (2, out)
}

/// 7e7ed0(x0, y0, x1, y1): the angle of (x0 − x1, y0 − y1) in 4096ths of a turn (as −a − 1024, whole, wrapped)
/// and its length.
pub fn angle_of(x0: f32, y0: f32, x1: f32, y1: f32) -> (f32, f32) {
    let t1 = y0 - y1;
    let t0 = x0 - x1;
    let len = (d(t1) * d(t1) + d(t0) * d(t0)).sqrt() as f32;
    let a = d(t1).atan2(d(t0)) as f32;
    let a = (d(a) * 2048.0 / PI) as f32;
    let a = (-d(a) - 1024.0) as f32;
    ((ftol(d(a)) & 0xfff) as f32, len)
}

/// 7e7f60(a, lo, hi): the angle lies between the two (whole 4096ths; the range may wrap).
pub fn angle_between(a: f32, lo: f32, hi: f32) -> bool {
    let a = ftol(d(a)) & 0xfff;
    let lo = ftol(d(lo)) & 0xfff;
    let hi = ftol(d(hi)) & 0xfff;
    if lo <= hi { lo <= a && a <= hi } else { lo <= a || a <= hi }
}

/// op_length_get (7e7fc0): the distance between two points.
pub fn length(a: [f32; 4], b: [f32; 4]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    ((d(dx) * d(dx) + d(dy) * d(dy)) + d(dz) * d(dz)).sqrt() as f32
}

/// op_point_get_line_circle (7e8fd0)(px, pz, r, x0, z0, x1, z1): the points of the line from (x0, z0) toward
/// (x1, z1) inside the circle: with one crossing it as (x, 0, z, 0); with two, the nearer first, none when the
/// line ends before it, and with the far one past the line's end only the near one within ±128 of the line's
/// heading; else those of the two within that range. Only x and z of `out` are written for two crossings.
#[allow(clippy::too_many_arguments)]
pub fn line_circle_point(
    px: f32,
    pz: f32,
    r: f32,
    x0: f32,
    z0: f32,
    x1: f32,
    z1: f32,
    out: &mut [f32; 4],
    out2: &mut [f32; 4],
) -> u32 {
    let (n, pts) = line_circle(px, pz, r, x0, z0, x1, z1);
    match n {
        0 => return 0,
        1 => {
            *out = [pts[0].0, 0.0, pts[0].1, 0.0];
            return 1;
        }
        _ => {}
    }
    let (a01, len01) = angle_of(x0, z0, x1, z1);
    let (mut near, mut far) = (pts[0], pts[1]);
    let (mut a_near, mut len_near) = angle_of(x0, z0, near.0, near.1);
    let (mut a_far, mut len_far) = angle_of(x0, z0, far.0, far.1);
    if len_far < len_near {
        std::mem::swap(&mut near, &mut far);
        std::mem::swap(&mut a_near, &mut a_far);
        std::mem::swap(&mut len_near, &mut len_far);
    }
    if len01 < len_near {
        return 0;
    }
    let hi = (d(a01) + 128.0) as f32;
    let lo = (d(a01) - 128.0) as f32;
    // fcompp far against the line's length: "less" or "equal" (or unordered) takes the second way.
    if len_far > len01 {
        if !angle_between(a_near, lo, hi) {
            return 0;
        }
        out[0] = near.0;
        out[2] = near.1;
        return 1;
    }
    let near_in = angle_between(a_near, lo, hi);
    let far_in = angle_between(a_far, lo, hi);
    if !near_in {
        if !far_in {
            return 0;
        }
        out[0] = far.0;
        out[2] = far.1;
        return 1;
    }
    out[0] = near.0;
    out[2] = near.1;
    if !far_in {
        return 1;
    }
    out2[0] = far.0;
    out2[2] = far.1;
    2
}
