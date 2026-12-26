//! Where a window goes: its size around its text, its corner from the script's point, inside the screen's edges, and
//! out of the way of windows that stood apart from it before the edges moved them.

use super::Record;

/// What the avoidance knows of a window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marks {
    /// In the lists, and placed by its text.
    listed: bool,
    placed: bool,
    /// Nothing moved it across, or up and down, since it was placed.
    free: [bool; 2],
    /// Its corner in whole units as the script has it, and where it is now.
    asked: [i32; 2],
    now: [i32; 2],
}

impl Default for Marks {
    fn default() -> Marks {
        Marks { listed: false, placed: false, free: [true; 2], asked: [999_999; 2], now: [999_999; 2] }
    }
}

/// The room around a text, and the largest window.
const ROOM: [f32; 2] = [32.0, 16.0];
const LARGEST: [f32; 2] = [496.0, 400.0];
/// The screen's edges for a window's corner.
const FIRST: [f32; 2] = [41.4, 33.199_997];
const LAST: [f64; 2] = [469.000_030_517_578_1, 381.874_084_472_656_25];
/// How far a window past the last edge goes back: past the second number, and the third more.
const BACK: [(f64, f64); 2] = [(472.000_030_517_578_1, 3.0), (382.874_084_472_656_25, 1.0)];
/// The corners the avoidance starts from stay in the frame.
const FRAME: [f64; 2] = [504.0, 408.0];

/// Events whose windows stay where they are put.
const NO_AVOIDANCE: [u16; 6] = [0x18f, 0x25a, 0xbc, 0xbd, 0xbf, 0xff];

fn sum(a: f32, b: f32) -> f64 {
    f64::from(a) + f64::from(b)
}

/// Moves a window inside the screen's edges; whether it moved, across and down.
fn into_screen(r: &mut Record) -> [bool; 2] {
    [0, 1].map(|k| {
        let mut moved = false;
        if r.at[k] < FIRST[k] {
            (r.at[k], moved) = (FIRST[k], true);
        }
        let end = sum(r.size[k], r.at[k]);
        if LAST[k] < end {
            r.at[k] = (f64::from(r.at[k]) - ((end - BACK[k].0) + BACK[k].1)) as f32;
            moved = true;
        }
        moved
    })
}

/// Places a window just opened; `empty` is one whose message has nothing in it.
pub(super) fn place(records: &mut [Record; 8], w: usize, empty: bool, event: Option<u16>) {
    let r = &mut records[w];
    r.marks = Marks { listed: true, placed: true, ..Marks::default() };
    if empty {
        (r.align, r.frameless, r.flags) = (4, false, 1);
        r.at = [256.0, 208.0];
        r.centre = r.at;
        r.size = [r.text_size[0] + 32.0, r.text_size[1] + 88.0];
        return;
    }
    r.at = r.from.map(|v| v as f32);
    if r.flags & super::FLAG_LARGE != 0 {
        r.flags |= super::FLAG_GOES_ON;
        r.at[1] += 416.0;
    }
    // (A size the script gives is replaced by the text's as well, but its width has no largest.)
    r.size = [r.text_size[0] + ROOM[0], r.text_size[1] + ROOM[1]];
    if r.mode & 8 == 0 {
        r.size[0] = r.size[0].min(LARGEST[0]);
    }
    if r.large() {
        r.size = [r.size[0] - ROOM[0], r.size[1] - ROOM[1]];
    }
    r.size[1] = r.size[1].min(LARGEST[1]);
    let back = match r.align {
        1 => [0.0, 1.0],
        2 => [1.0, 0.0],
        3 => [1.0, 1.0],
        4 => [0.5, 0.5],
        _ => [0.0, 0.0],
    };
    for k in 0..2 {
        r.at[k] = (f64::from(r.at[k]) - f64::from(r.size[k]) * back[k]) as f32;
        let corner = (r.at[k] as i32).max(8);
        let past = sum(r.size[k], corner as f32) - FRAME[k];
        r.marks.asked[k] = if past > 0.0 { (f64::from(corner) - past) as i32 } else { corner };
    }
    let moved = into_screen(r);
    r.marks.free = moved.map(|m| !m);
    r.marks.now = r.at.map(|v| v as i32);
    if !event.is_some_and(|e| NO_AVOIDANCE.contains(&e)) {
        avoid(records);
        if !event.is_some_and(|e| e == 0x160 || (0x129..=0x131).contains(&e)) {
            balloons_apart(records);
        }
    }
    let r = &mut records[w];
    r.centre = [0, 1].map(|k| (f64::from(r.at[k]) + f64::from(r.size[k]) * 0.5) as f32);
}

/// Moves window `which` by as much as the screen's edges changed the distance of `a` and `b` along `k`.
fn shift(records: &mut [Record; 8], k: usize, which: usize, a: usize, b: usize, forward: bool) {
    if a == b {
        return;
    }
    let (ma, mb) = (records[a].marks, records[b].marks);
    let by = ((mb.now[k] - mb.asked[k]) - ma.now[k]) + ma.asked[k];
    let r = &mut records[which];
    r.at[k] = (f64::from(by * if forward { 1 } else { -1 }) + f64::from(r.at[k])) as f32;
    r.marks.now[k] = r.at[k] as i32;
}

/// Whether the texts of two windows overlap along `k`, by where the windows are now.
fn overlap(records: &[Record; 8], k: usize, a: usize, b: usize) -> bool {
    let (ra, rb) = (&records[a], &records[b]);
    let d = ra.marks.now[k] - rb.marks.now[k];
    d >= 0 && f64::from(d) - f64::from(rb.text_size[k]) <= 0.0
        || d <= 0 && f64::from(-d) - f64::from(ra.text_size[k]) <= 0.0
}

/// Two windows that the edges put on the same line stand in each other's way across it where they did not as asked:
/// one goes back by what the edges moved it. Every pair is looked at, and all windows are inside the edges again.
fn avoid(records: &mut [Record; 8]) {
    for a in 0..8 {
        for b in 0..8 {
            if records[a].marks.now[0] == 0 || records[a].marks.now[1] == 0 {
                continue;
            }
            let up = |r: &Record| r.marks.listed && (r.phase as u8) < super::Phase::TextLeaves as u8;
            if up(&records[a]) && up(&records[b]) {
                avoid_pair(records, a, b);
            }
            for r in records.iter_mut() {
                into_screen(r);
                r.marks.now = r.at.map(|v| v as i32);
            }
        }
    }
}

fn avoid_pair(records: &mut [Record; 8], a: usize, b: usize) {
    // Along `k` both were moved by the edges: do they now meet along the other way?
    for (k, across) in [(0, 1), (1, 0)] {
        if records[a].marks.free[k] || records[b].marks.free[k] {
            continue;
        }
        for at_start in [false, true] {
            let (ra, rb) = (&records[a], &records[b]);
            let end = |r: &Record| sum(r.at[k], r.text_size[k]);
            let level = if at_start { ra.at[k] == rb.at[k] } else { end(ra) == end(rb) };
            if !level {
                continue;
            }
            let (ma, mb) = (ra.marks, rb.marks);
            let wide_a = f64::from(ra.text_size[across]);
            let wide_b = f64::from(rb.text_size[across]);
            let (now_a, now_b) = (f64::from(ma.now[across]), f64::from(mb.now[across]));
            let from_a = ma.asked[k] >= mb.asked[k] && now_b <= now_a + wide_a && now_a <= now_b + wide_a;
            let from_b = mb.now[across] <= ma.now[across] && wide_b + now_b <= now_a;
            if !(from_a || from_b) {
                continue;
            }
            let (long_a, long_b) = (f64::from(ra.text_size[k]), f64::from(rb.text_size[k]));
            let (asked_a, asked_b) = (f64::from(ma.asked[k]), f64::from(mb.asked[k]));
            let which = match (at_start, k) {
                (true, _) => {
                    if ma.asked[k] < mb.asked[k] {
                        b
                    } else {
                        a
                    }
                }
                // (Across, the original adds the first window's width to both.)
                (false, 0) if asked_b + long_a <= asked_a + long_a => b,
                (false, 1) if asked_b + long_b < asked_a + long_a => b,
                _ => a,
            };
            shift(records, k, which, a, b, at_start);
        }
    }
    let (fa, fb) = (records[a].marks.free, records[b].marks.free);
    let one_moved = !fa[0] && fb[0] || !fa[1] && fb[1];
    if one_moved && records[a].marks.placed && records[b].marks.placed && overlap(records, 0, a, b) {
        records[b].marks.free[0] = false;
        if overlap(records, 1, a, b) {
            records[b].marks.free[1] = false;
            follow(records, a, b);
        }
    }
}

/// The free window `b` goes out of the way as far as the other was moved.
fn follow(records: &mut [Record; 8], a: usize, b: usize) {
    for k in 0..2 {
        // `b` after `a`, then before it (down the screen the other way round): their texts met as asked.
        for after in if k == 0 { [true, false] } else { [false, true] } {
            let (first, second) = if after { (&records[a], &records[b]) } else { (&records[b], &records[a]) };
            let from = first.marks.asked[k];
            let meets = second.marks.asked[k] >= from
                && f64::from(second.marks.now[k] - from) - f64::from(first.text_size[k]) <= 0.0;
            if meets {
                shift(records, k, b, a, b, after == (k == 1));
            }
        }
    }
}

/// How far apart balloons go, and a window beside one that asks (its hand stands out).
const APART: f64 = 3.0;
const HAND_ROOM: i32 = 0xf;
/// The edges a balloon may go to, and a way that is shut.
const BALLOON_FIRST: [f64; 2] = [38.400_001_525_878_906, 31.199_998_855_590_82];
const BALLOON_LAST: [f64; 2] = [472.000_030_517_578_1, 382.874_084_472_656_25];
const SHUT: [i32; 2] = [0x200, 0x1a0];

/// Every window that meets another one, one of the two a balloon, goes the shortest way out of it that is open.
fn balloons_apart(records: &mut [Record; 8]) {
    for a in 0..8 {
        for b in 0..8 {
            let (ra, rb) = (&records[a], &records[b]);
            let shown = |r: &Record| r.marks.listed && (r.phase as u8) < super::Phase::TextLeaves as u8;
            if a == b
                || ra.script_at == rb.script_at
                || !shown(ra)
                || !shown(rb)
                || (ra.mode | rb.mode) & super::BALLOON == 0
            {
                continue;
            }
            let meets = |k: usize| {
                let d = ra.marks.now[k] - rb.marks.now[k];
                d >= 0 && f64::from(d) - f64::from(rb.size[k]) <= 0.0
                    || d <= 0 && f64::from(-d) - f64::from(ra.size[k]) <= 0.0
            };
            if !(meets(0) && meets(1)) {
                continue;
            }
            let [across, down] = [0, 1].map(|k| {
                let hand = |r: &Record| if k == 0 && r.mode & super::ASKS != 0 { HAND_ROOM } else { 0 };
                let (at, size) = (f64::from(ra.at[k]), f64::from(ra.size[k]));
                let (start, end) = (f64::from(rb.at[k]), sum(rb.size[k], rb.at[k]));
                let mut back = (size - start + at + APART) as i32 + hand(rb);
                let mut on = (end - at + APART) as i32 + hand(ra);
                if start - size < BALLOON_FIRST[k] {
                    back = SHUT[k];
                }
                if end + size > BALLOON_LAST[k] {
                    on = SHUT[k];
                }
                if back > on { (on, 1) } else { (back, -1) }
            });
            let (k, (by, way)) = match (across.0 == SHUT[0], down.0 == SHUT[1]) {
                (true, true) => continue,
                (true, false) => (1, down),
                (false, true) => (0, across),
                _ if across.0 >= down.0 => (1, down),
                _ => (0, across),
            };
            let r = &mut records[a];
            r.at[k] = (f64::from(by * way) + f64::from(r.at[k])) as f32;
            r.marks.now[k] = r.at[k] as i32;
        }
    }
}

/// A window with a size of its own on the very place of another takes that one's size and place.
pub(super) fn take_twin_size(records: &mut [Record; 8], opened: usize, event: Option<u16>) {
    if event.is_some_and(|e| matches!(e, 0x18f | 0x25a)) {
        return;
    }
    for a in 0..8 {
        for b in 0..8 {
            let (ra, rb) = (&records[a], &records[b]);
            let twins = a != b && ra.on && rb.on && ra.mode & 8 != 0 && ra.script_at == rb.script_at;
            if !(twins && ra.marks.listed && rb.marks.listed && ra.marks.placed) {
                continue;
            }
            let middle = |r: &Record, k: usize| f64::from(r.size[k]) * 0.5 + f64::from(r.at[k]);
            let apart = |k| ((middle(ra, k) - middle(rb, k)) as i32).abs();
            if apart(0) > 15 || apart(1) > 20 {
                continue;
            }
            let (size, at) = (rb.text_size, rb.at);
            records[b].marks.placed = false;
            let r = &mut records[a];
            r.marks.placed = false;
            r.size = [size[0] + 32.0, size[1] + 16.0];
            r.at = [at[0].max(FIRST[0]), at[1]];
            // (The width at the right edge is that of the window just opened.)
            let (x, wide) = (records[a].at[0], &records[opened]);
            if LAST[0] < sum(x, wide.size[0]) {
                let end = sum(wide.at[0], wide.size[0]);
                records[a].at[0] = (f64::from(x) - ((end - BACK[0].0) + BACK[0].1)) as f32;
            }
            let r = &mut records[a];
            r.at[1] = r.at[1].max(FIRST[1]);
            let end = sum(r.size[1], r.at[1]);
            if LAST[1] < end {
                r.at[1] = (f64::from(r.at[1]) - ((end - BACK[1].0) + BACK[1].1)) as f32;
            }
            r.marks.now = r.at.map(|v| v as i32);
            r.centre = [0, 1].map(|k| middle(r, k) as f32);
            break;
        }
    }
}

/// In one scene the windows after the first keep under it: the lowest a centre may stand there.
pub(super) fn scene_limit(records: &[Record; 8], event_path: &str) -> Option<f32> {
    let first = &records[0];
    (event_path.contains("/open0300/") && first.on)
        .then(|| (f64::from(first.size[1]) + f64::from(first.centre[1])).trunc() as f32)
}
