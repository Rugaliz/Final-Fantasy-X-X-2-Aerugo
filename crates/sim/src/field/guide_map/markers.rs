//! The guide map's markers: the event's list of workers shown on it (86b740), what rcbgGuideUpdateEx 91da80 makes of
//! each, and the doors (91cf10). Checked against the original's code run offline (re/tools/emu/guide_map.py).
//! Trace: re/spec/guide-map.md.

use super::camera::Camera;
use super::draw::{self, Colour, FrameBox, Shapes};
use crate::field::FieldState;
use crate::workers::math::{turn_toward, wrap};
use crate::workers::{Worker, p, scene, state};

/// A worker's guide map words: the angle its door arrow keeps (+0xb4, −10000 until it has one) and the marker's
/// flags the scripts set over the list's (+0xbc, bit 31: 0147, 0148).
pub const DOOR_ANGLE: u32 = 0xb4;
pub const SCRIPT_FLAGS: u32 = 0xbc;
const NO_ANGLE: f32 = -10000.0;
/// The worker's flags (+0x36): shown on the guide map.
const ON_GUIDE_MAP: u16 = 0x800;

/// Marker flags: the player's own, and a door (drawn after the others).
pub const PLAYER: u32 = 0x800;
pub const DOOR: u32 = 0x2000;

const TURN: f64 = 6.283_185_482_025_146_5;

fn d(x: f32) -> f64 {
    f64::from(x)
}

/// What an event's script file says of the guide map: its markers (the block at +0x2c, its table at +0x18: a worker
/// and flags each) and the map's turn (86ab80: one a page at the block's +0x3c, +0x44; else the block's +0x14).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EventMarkers {
    pub list: Vec<(u16, u32)>,
    turn: f32,
    page_turns: Option<Vec<f32>>,
}

impl EventMarkers {
    /// From the event's script data.
    pub fn read(data: &[u8]) -> EventMarkers {
        let u32_at = |at: usize| {
            data.get(at..at.checked_add(4)?).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let offset = |at: usize| u32_at(at).filter(|&o| o != 0).map(|o| o as usize);
        let Some(block) = offset(0x2c) else { return EventMarkers::default() };
        let mut out = EventMarkers {
            turn: u32_at(block + 0x14).map_or(0.0, f32::from_bits),
            ..EventMarkers::default()
        };
        if let Some(table) = offset(block + 0x18) {
            let count = u32_at(table).unwrap_or(0) as i32;
            for i in 0..count.max(0) as usize {
                let entry = table + i * 8;
                let (Some(flags), Some(worker)) = (u32_at(entry + 4), u32_at(entry + 8)) else {
                    log::error!("GAP: the event's guide map markers run past its script ({i} of {count})");
                    break;
                };
                out.list.push((worker as u16, flags));
            }
        }
        if let Some(pages) = offset(block + 0x3c) {
            out.page_turns =
                Some((0..0x40).map_while(|i| u32_at(pages + 0x44 + i * 4)).map(f32::from_bits).collect());
        }
        out
    }

    /// 86b9a0: how far the map of a page is turned (radians).
    pub fn turn(&self, page: i16) -> f32 {
        match &self.page_turns {
            Some(list) => {
                usize::try_from(page).ok().and_then(|i| list.get(i)).copied().unwrap_or_else(|| {
                    log::error!("GAP: the event has no guide map turn for page {page}");
                    0.0
                })
            }
            None => self.turn,
        }
    }
}

/// A marker as 86b740 hands it out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marker {
    pub worker: usize,
    pub flags: u32,
    /// Flags the first loop draws it by instead (event 0x99's).
    pub drawn_as: Option<u32>,
    pub pos: [f32; 3],
    pub facing: f32,
    /// The worker's two points (86a720, 86a390; the same point twice but for lines), and that it is a line
    /// (kinds 2 and 5).
    pub ends: [[f32; 3]; 2],
    pub line: bool,
}

fn marker_of(worker: &Worker, index: usize, flags: u32) -> Marker {
    let point = |at: u32| [worker.pf(at), worker.pf(at + 4), worker.pf(at + 8)];
    let line = matches!(worker.kind, 2 | 5);
    let first = point(p::X);
    let second = if line { point(p::PITCH) } else { first };
    // AtelGetActorCenterPos 86a2f0: a line's middle.
    let pos = if line { std::array::from_fn(|k| (second[k] + first[k]) * 0.5) } else { first };
    let facing = if matches!(worker.kind, 2 | 3 | 5 | 6) { 0.0 } else { worker.pf(p::YAW) };
    Marker { worker: index, flags, drawn_as: None, pos, facing, ends: [first, second], line }
}

/// The event's markers that show now, in the list's order (86b710, 86b740: each with its place in the list): with the
/// system block on, the workers whose guide map bit is set; the flags a script gave the worker go before the list's,
/// and the player's worker is the player's marker while 0149's switch is on.
pub fn shown(g: &FieldState) -> Vec<(usize, Marker)> {
    let sys = &g.workers.sys;
    if sys.state & state::ON == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, &(id, listed)) in g.guide_markers.list.iter().enumerate() {
        let index = usize::from(id);
        // (atel_worker_by_index: the first for one past the last.)
        let index = if index < g.workers.list.len() { index } else { 0 };
        let Some(worker) = g.workers.list.get(index) else { continue };
        let own = worker.u32(SCRIPT_FLAGS);
        let mut flags = if own & 0x8000_0000 != 0 { own & 0x7fff_ffff } else { listed };
        if sys.scene & scene::PLAYER_ON_GUIDE_MAP != 0 && i32::from(sys.player) == i32::from(id) {
            flags |= PLAYER;
        }
        if worker.kind == 4 {
            log::error!(
                "guide map marker {i}: worker {id} has no position (the original reads a null pointer)"
            );
            continue;
        }
        if worker.flags2() & ON_GUIDE_MAP != 0 {
            out.push((i, marker_of(worker, index, flags)));
        }
    }
    out
}

/// What the markers are drawn with.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    /// The fade's alpha / 128.
    pub alpha_factor: f32,
    /// The map's turn (added to the arrows' facing).
    pub turn: f32,
    /// The frames the object has drawn (the blink's and the doors').
    pub frames: i32,
    pub frame: FrameBox,
}

/// 91da80's marker loops: the plain ones in the list's order, then the doors, then the player's.
pub fn draw(
    shapes: &mut Shapes,
    markers: &[Marker],
    camera: &Camera,
    look: &Look,
    mut door_angle: impl FnMut(usize) -> f32,
    mut keep_door_angle: impl FnMut(usize, f32),
) {
    let blink = draw::blink_alpha(look.frames, look.alpha_factor);
    let ground = |p: [f32; 3]| camera.project([p[0], 0.0, p[2]]);
    let mut player = None;
    for m in markers {
        let flags = m.drawn_as.unwrap_or(m.flags);
        if flags == 0 || flags & DOOR != 0 {
            continue;
        }
        let at = ground(m.pos);
        if flags & PLAYER != 0 {
            player = Some((m, at));
            continue;
        }
        let ends = m.line.then(|| m.ends.map(|p| camera.project(p)));
        draw::marker(shapes, flags, at, ends, m.facing + look.turn, look.alpha_factor, blink);
    }
    for m in markers.iter().filter(|m| m.flags & DOOR != 0) {
        let Some((_, from)) = player else {
            log::error!(
                "GAP: a guide map door with no player's marker (91cf10 then reads unset stack memory)"
            );
            break;
        };
        let before = door_angle(m.worker);
        let after = door(shapes, look, from, ground(m.pos), m.ends.map(ground), m.line, before);
        keep_door_angle(m.worker, after);
    }
    if let Some((m, at)) = player {
        draw::player(shapes, at, m.facing + look.turn, look.alpha_factor);
    }
}

/// 91cd00: where a → b meets c → e, when both reach.
fn crossing(a: [f32; 2], b: [f32; 2], c: [f32; 2], e: [f32; 2]) -> Option<[f32; 2]> {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ce = [e[0] - c[0], e[1] - c[1]];
    let (p, q) = (d(ce[0]) * d(ab[1]), d(ab[0]) * d(ce[1]));
    let across = (p - q) as f32;
    if across <= 1e-5 && across >= -1e-5 {
        return None;
    }
    let on = ((d(c[1] - a[1]) * d(ab[0]) - d(c[0] - a[0]) * d(ab[1])) / d(across)) as f32;
    if !(0.0..=1.0).contains(&on) {
        return None;
    }
    let back = (q - p) as f32;
    let t = ((d(a[1] - c[1]) * d(ce[0]) - d(a[0] - c[0]) * d(ce[1])) / d(back)) as f32;
    (0.0..=1.0)
        .contains(&t)
        .then(|| std::array::from_fn(|k| (d(a[k]) * (1.0 - d(t)) + d(b[k]) * d(t)) as f32))
}

/// 91cc00: the point of the line a → b nearest `from` (kept between the two with `between`).
fn nearest(a: [f32; 2], b: [f32; 2], from: [f32; 2], between: bool) -> [f32; 2] {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let squared = (d(dx) * d(dx) + d(dy) * d(dy)) as f32;
    let mut t = if squared > 0.0 {
        let along = (d(a[1] - from[1]) * d(dy) + d(a[0] - from[0]) * d(dx)) as f32;
        (-d(along) / d(squared)) as f32
    } else {
        0.0
    };
    if between {
        t = t.clamp(0.0, 1.0);
    }
    [(d(a[0]) + d(t) * d(dx)) as f32, (d(t) * d(dy) + d(a[1])) as f32]
}

/// 91f530: how far the player stands from a door: 1 past 0.2 of the frame's half width (and then `true`), 0 within
/// 0.15 of it, between them its share.
fn distance_share(from: [f32; 2], ends: [[f32; 2]; 2], frame: &FrameBox) -> (f32, bool) {
    let [left, _, right, _] = frame.placed();
    let half = (d((left - right).abs()) * 0.5) as f32;
    let inner = (d(half) * 0.150_000_005_960_464_48) as f32;
    let outer = (d(half) * 0.200_000_002_980_232_24) as f32;
    let at = nearest(ends[0], ends[1], from, true);
    let (dx, dy) = (from[0] - at[0], from[1] - at[1]);
    let squared = (d(dx) * d(dx) + d(dy) * d(dy)) as f32;
    if ((d(outer) * d(outer)) as f32) < squared {
        return (1.0, true);
    }
    let far = d(squared).sqrt() as f32;
    let share = (d((d(far) - d(inner)) as f32) / (d(outer) - d(inner))) as f32;
    (share.clamp(0.0, 1.0), false)
}

/// The turn an arrow from the player towards (x, y) takes (921360's unit vector, its arc cosine, the other way below).
fn turn_towards(x: f32, y: f32) -> f32 {
    let length = (d(x) * d(x) + d(y) * d(y)).sqrt() as f32;
    let unit = if length > 0.0 {
        let k = (1.0 / d(length)) as f32;
        [(d(k) * d(x)) as f32, (d(y) * d(k)) as f32]
    } else {
        [0.0, 0.0]
    };
    let turn = d(unit[0]).acos() as f32;
    if unit[1] > 0.0 { (TURN - d(turn)) as f32 } else { turn }
}

/// A door (91cf10): an arrow from the player to it, where the way leaves the guide map's frame or at the door, coloured
/// and ringed by the frame count's sixteenths; a door's line keeps the angle the player stood across it (`kept`, the
/// new one given back), and the arrow turns to that as the player comes near. Into the 2D layer's own list, so the
/// frame does not cut it.
fn door(
    shapes: &mut Shapes,
    look: &Look,
    player: [f32; 2],
    at: [f32; 2],
    ends: [[f32; 2]; 2],
    line: bool,
    mut kept: f32,
) -> f32 {
    let [left, top, right, bottom] = look.frame.placed();
    let (tl, tr, bl, br) = ([left, top], [right, top], [left, bottom], [right, bottom]);
    let place = crossing(player, at, tl, tr)
        .or_else(|| crossing(player, at, bl, br))
        .or_else(|| crossing(player, at, tl, bl))
        .or_else(|| crossing(player, at, tr, br))
        .unwrap_or(at);
    let (share, mut far) = distance_share(player, ends, &look.frame);
    if kept == NO_ANGLE {
        far = true;
    }
    if far {
        let across = nearest(ends[0], ends[1], player, false);
        kept = turn_towards(across[0] - player[0], across[1] - player[1]);
    }
    let mut turn = turn_towards(at[0] - player[0], at[1] - player[1]);
    if line && !far {
        let off = wrap(kept - turn).abs();
        turn = turn_toward(kept, turn, (d(off) * d(share)) as f32);
    }
    let phase = (f64::from((look.frames & 0xf) as f32) / 15.0) as f32;
    let full = draw::COLOURS[1];
    let mixed = |k: usize, from: f64| ((d(full[k]) - from) * d(phase) + from) as f32;
    let colour: Colour =
        [mixed(0, 204.0), mixed(1, 96.0), mixed(2, 32.0), (d(look.alpha_factor) * 128.0) as f32];
    let guide = std::mem::replace(&mut shapes.kind, draw::PLAIN_KIND);
    shapes.arrow(place[0], place[1], 6.0, turn, colour);
    let mut ring = draw::PLAYER_RING;
    ring[3] = (d(ring[3]) * d(look.alpha_factor)) as f32;
    shapes.ring(place[0], place[1], (d(phase) * 10.0) as f32, ring);
    shapes.kind = guide;
    kept
}
