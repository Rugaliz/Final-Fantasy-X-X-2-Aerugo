//! The battle's places: the vector steps the battle's moves use (each with the original's f32 stores), the
//! battle file's place table (chunk 3, DAT 112a9b0, MsBtlGetPos), a record's battle place (MsGetChrBtlPos), its
//! body's place and facing (796ea0 / 796150 / MsSetChrPosReset, MsMoveSpline / 82b1b0) and the points a move
//! goes for (7a9ac0, MsGetTargetInfo).

use super::Battle;
use super::records::{self as r, Fields};

/// A point or vector as the battle keeps them (x, y, z, w).
pub type Vec4 = [f32; 4];

/// 7c40b0 MsSubPoint: `a − b` in each of x, y, z (w kept from `a`).
pub fn sub(a: Vec4, b: Vec4) -> Vec4 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3]]
}

/// 7c1480 MsAddPoint: `a + b` in each of x, y, z (w kept from `a`).
pub fn add(a: Vec4, b: Vec4) -> Vec4 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3]]
}

/// The squares' sum the length steps keep: x², y², z² each stored, then y² + x², then z² + that.
fn squares(v: Vec4) -> f32 {
    let (x, y, z) = (v[0] * v[0], v[1] * v[1], v[2] * v[2]);
    z + (y + x)
}

/// 7c4280 MsGetChrWidth: a vector's length (√|x² + y² + z²| as f32, then + 0).
pub fn length(v: Vec4) -> f32 {
    squares(v).abs().sqrt() + 0.0
}

/// 7c2ec0 MsGetChrMoveFrameRest: the distance between two points.
pub fn distance(a: Vec4, b: Vec4) -> f32 {
    length(sub(a, b))
}

/// 7c43a0 MsSetMove: a vector's length on the ground (x and z).
pub fn ground_length(v: Vec4) -> f32 {
    let (x, z) = (v[0] * v[0], v[2] * v[2]);
    (z + x).abs().sqrt() + 0.0
}

/// 7c3030: the distance between two points on the ground (x and z).
pub fn ground_distance(a: Vec4, b: Vec4) -> f32 {
    let (dx, dz) = (a[0] - b[0], a[2] - b[2]);
    let (x, z) = (dx * dx, dz * dz);
    (z + x).abs().sqrt() + 0.0
}

/// 7c44a0 MsVectorNormal: x, y, z times 1 / length (0 for a zero vector); w kept.
pub fn normal(v: Vec4) -> Vec4 {
    let s = squares(v).abs();
    let inv = if s == 0.0 { 0.0 } else { (1.0 / f64::from(s.sqrt())) as f32 };
    [v[0] * inv, v[1] * inv, v[2] * inv, v[3]]
}

/// 7c2e10 MsMulVector: every component times `k`.
pub fn scale(v: Vec4, k: f32) -> Vec4 {
    [v[0] * k, v[1] * k, v[2] * k, k * v[3]]
}

/// The f32 angle the original's atan gives (CRT atan of the f32 ratio, stored as f32).
fn atan(t: f32) -> f32 {
    f64::from(t).atan() as f32
}

/// π as the angle steps subtract it (the double at b92288).
const PI_DOUBLE: f64 = 3.141_592_741_012_573_2;
/// ±π/2 (the f32s at b43d38 / b551d0).
const HALF_PI: f32 = f32::from_bits(0x3fc9_0fdb);

/// 7c4990 MsVectorRect2Polar: `p` (less `origin`) as its heading on the ground (atan(z / x), less π with x < 0,
/// ±π/2 with x = 0 by z), its pitch (atan(y / ground length), ±π/2 when that is not finite) and its length.
pub fn polar(p: Vec4, origin: Option<Vec4>) -> (f32, f32, f32) {
    let v = origin.map_or(p, |o| [p[0] - o[0], p[1] - o[1], p[2] - o[2], p[3] - o[3]]);
    let (xx, yy, zz) = (v[0] * v[0], v[1] * v[1], v[2] * v[2]);
    let all = zz + (xx + yy);
    let ground = zz + xx;
    let len = all.abs().sqrt() + 0.0;
    let ground_len = 0.0 + ground.abs().sqrt();
    let heading = if v[0] == 0.0 {
        if v[2] < 0.0 || v[2].is_nan() { -HALF_PI } else { HALF_PI }
    } else {
        let t = v[2] / v[0];
        if v[0] > 0.0 { atan(t) } else { (f64::from(atan(t)) - PI_DOUBLE) as f32 }
    };
    let t2 = v[1] / ground_len;
    let pitch = if !t2.is_finite() {
        if v[1] >= 0.0 { HALF_PI } else { -HALF_PI }
    } else if 0.0 < ground_len {
        atan(t2)
    } else {
        (f64::from(atan(t2)) - PI_DOUBLE) as f32
    };
    (heading, pitch, len)
}

/// 7c47c0 MsCameraSetStartPos: the vector of `len` along `heading` and `pitch` (cos pitch · cos heading, sin
/// pitch, cos pitch · sin heading, each product stored), plus `origin`'s x, y, z when given; w 0.
pub fn from_polar(origin: Option<Vec4>, heading: f32, pitch: f32, len: f32) -> Vec4 {
    let (cp, sp) = (f64::from(pitch).cos() as f32, f64::from(pitch).sin() as f32);
    let (ch, sh) = (f64::from(heading).cos() as f32, f64::from(heading).sin() as f32);
    let (dx, dz) = (ch * cp, cp * sh);
    let mut out = [dx * len, sp * len, dz * len, 0.0 * len];
    if let Some(o) = origin {
        out[0] += o[0];
        out[1] += o[1];
        out[2] += o[2];
    }
    out
}

/// MsNearRag (7c04c0).
pub fn near(from: f32, to: f32) -> f32 {
    super::natives::near_angle(from, to)
}

/// MsBtlGetPos (reading): the place table's point `index` of kind `kind` in set `set`: 2 the set's own, 3–8 the
/// lists at +0x10..+0x24 (counts +4..+6), 9 / 10 the set's at +0x40 / +0x50, 0xb a float. A record with its own
/// place (+0x6d4 not 0xff) gives +0x3b0. Summoners' places (0xc–0xe) are not ported.
pub fn table_place(b: &Battle, owner: Option<usize>, set: i32, kind: i32, index: i32) -> Option<Vec4> {
    let t = &b.places;
    if set < 0 || set >= i32::from(t.u8_at(1)) {
        return None;
    }
    let base = if t.u8_at(0) == 0 {
        set as usize * 0x60
    } else {
        if kind != 3 {
            return None;
        }
        set as usize * 0x20
    };
    if let Some(slot) = owner
        && b.records.get(slot).u8_at(0x6d4) != 0xff
    {
        let rec = b.records.get(slot);
        return Some([rec.f32_at(0x3b0), rec.f32_at(0x3b4), rec.f32_at(0x3b8), rec.f32_at(0x3bc)]);
    }
    let point = |at: usize| [t.f32_at(at), t.f32_at(at + 4), t.f32_at(at + 8), t.f32_at(at + 12)];
    let listed = |count_at: usize, list_at: usize| {
        if index < 0 || index >= i32::from(t.u8_at(base + count_at)) {
            return None;
        }
        Some(point(t.u32_at(base + list_at) as usize + index as usize * 0x10))
    };
    match kind {
        2 => Some(point(base + 0x30)),
        3 => listed(4, 0x10),
        4 => listed(5, 0x18),
        5 => listed(6, 0x20),
        6 => listed(4, 0x14),
        7 => listed(5, 0x1c),
        8 => listed(6, 0x24),
        9 => Some(point(base + 0x40)),
        10 => Some(point(base + 0x50)),
        0xc..=0xe => {
            log::error!("GAP: battle the summoners' places (MsGetSummonerPos) are not ported");
            None
        }
        _ => None,
    }
}

/// MsGetChrBtlPos: the record's battle place (the table's by +0x4fc / +0x4fd / +0x4fe), raised by its height
/// (+0x534) unless asleep or fallen (unless +0xde7), or with +0x50d; with +0x6dd its body's place at that height.
pub fn battle_place(b: &Battle, slot: usize) -> Vec4 {
    if slot >= r::FULL_SLOTS {
        return [0.0; 4];
    }
    let rec = b.records.get(slot);
    let (set, kind, index) = (rec.u8_at(0x4fc) as i8, rec.u8_at(0x4fd) as i8, rec.u8_at(0x4fe) as i8);
    let mut p =
        table_place(b, Some(slot), i32::from(set), i32::from(kind), i32::from(index)).unwrap_or_else(|| {
            log::trace!("battle: slot {slot:#x}'s place ({set}, {kind}, {index}) is not in the table");
            [0.0; 4]
        });
    let rec = b.records.get(slot);
    log::trace!(
        "battle: slot {slot:#x}'s table place ({set}, {kind}, {index}) {p:?}, height {}",
        rec.f32_at(r::HEIGHT)
    );
    if (rec.u8_at(r::STATUS_COUNTERS) == 0 && (rec.u8_at(r::DEATH_STATE) == 0 || rec.u8_at(0xde7) != 0))
        || rec.u8_at(0x50d) != 0
    {
        p[1] += rec.f32_at(r::HEIGHT);
    }
    if rec.u8_at(0x6dd) != 0 {
        let y = p[1];
        p = body_place(b, slot);
        p[1] = y;
    }
    p
}

/// MsGetChrEscapePos: the place table's point of the record's set, kind + 3 and index (no height); none when
/// the table has none (loud).
pub fn escape_place(b: &Battle, slot: usize) -> Vec4 {
    let rec = b.records.get(slot);
    let (set, kind, index) = (rec.u8_at(0x4fc) as i8, rec.u8_at(r::KIND) as i8, rec.u8_at(0x4fe) as i8);
    table_place(b, Some(slot), i32::from(set), i32::from(kind) + 3, i32::from(index)).unwrap_or_else(|| {
        log::error!(
            "GAP: battle slot {slot:#x}'s escaping place ({set}, {kind} + 3, {index}) is not in the table"
        );
        [0.0; 4]
    })
}

/// 796ea0: the record's body's place (one carried by another, +0x43f, is not ported); without a body its battle
/// place. w is 1.
pub fn body_place(b: &Battle, slot: usize) -> Vec4 {
    let rec = b.records.get(slot);
    if rec.u8_at(0x43f) != 0xff {
        log::error!("GAP: battle a carried body's place (Ch_OptposGet on +0x43f) is not ported");
    }
    let mut p = match b.bodies.get(slot) {
        Some(body) => {
            let q = body.chr.pos();
            [q[0], q[1], q[2], 0.0]
        }
        None => battle_place(b, slot),
    };
    p[3] = 1.0;
    p
}

/// 796150: the body goes to `p` (all of it in gravity mode 0, Ch_SetPos3; else x and z, MsSetChrPos).
pub fn set_body_place(b: &mut Battle, slot: usize, p: Vec4) {
    let gravity = b.records.get(slot).u8_at(r::GRAVITY_MODE);
    let Some(body) = b.bodies.get_mut(slot) else { return };
    let y = if gravity == 0 { p[1] } else { body.chr.pos()[1] };
    body.chr.set_pos([p[0], y, p[2]]);
}

/// MsSetChrPosReset (796220): the body goes to `p` and starts over there (835730: +0x194 bit 4 unless bit 0).
pub fn reset_body_place(b: &mut Battle, slot: usize, p: Vec4) {
    set_body_place(b, slot, p);
    reset_body(b, slot);
}

/// 835730: the body starts over where it is (+0x194 bit 4 unless bit 0).
pub fn reset_body(b: &mut Battle, slot: usize) {
    if let Some(body) = b.bodies.get_mut(slot) {
        let f = body.chr.u32(crate::chr::FLAGS);
        if f & 1 == 0 {
            body.chr.set_u32(crate::chr::FLAGS, f | 0x10);
        }
        log::trace!("battle: the body's cloth reset (Ch_ClothReset) is not ported");
    }
}

/// 82b1b0 / MsSetBtlPosReset: the body faces `f` (+0x158, 0 when not finite: Ch_SetRot) and heads that way
/// (+0x168).
pub fn set_facing(b: &mut Battle, slot: usize, f: f32) {
    log::trace!("battle: slot {slot:#x} faces {f}");
    let Some(body) = b.bodies.get_mut(slot) else { return };
    body.chr.set_f32(crate::chr::FACING, if f.is_finite() { f } else { 0.0 });
    body.chr.set_f32(crate::chr::HEADING, f);
}

/// MsMoveSpline: the body's facing (+0x158); none without a body.
pub fn facing(b: &Battle, slot: usize) -> Option<f32> {
    b.bodies.get(slot).map(|body| body.chr.f32(crate::chr::FACING))
}

/// The record's battle facing (+0x514, or +0x518 with +0x511).
pub fn battle_facing(rec: &[u8]) -> f32 {
    rec.f32_at(r::DIRECTION + 4 * (rec.u8_at(0x511) as i8) as usize)
}

/// MsVectorLen: the body's width (+0x4e4 × the model's z scale +0x3a8); 0 without a body.
pub fn width(b: &Battle, slot: usize) -> f32 {
    if b.bodies.get(slot).is_none() {
        return 0.0;
    }
    let rec = b.records.get(slot);
    rec.f32_at(0x4e4) * rec.f32_at(0x3a8)
}

/// 787900: of several targets, those with +0xdda (all of them when fewer than two).
fn chosen_targets(b: &Battle, targets: u32) -> u32 {
    let mut n = 0;
    let mut marked = 0;
    for t in (0..r::FULL_SLOTS).filter(|&t| targets >> t & 1 != 0) {
        n += 1;
        if b.records.get(t).u8_at(0xdda) != 0 {
            marked |= 1 << t;
        }
    }
    if n > 1 { marked } else { targets }
}

/// MsGetChrInfo's values a move reads of a target: 1 its body's place, 4 its width, 0xc its place in the frames
/// ahead (MsGetMoveTargetDist); the others are not ported.
fn chr_info(b: &Battle, slot: usize, kind: u32) -> Option<Vec4> {
    match kind {
        1 => Some(body_place(b, slot)),
        4 => Some([width(b, slot), 0.0, 0.0, 0.0]),
        0xc => Some(move_target_place(b, slot)),
        3 => {
            log::error!("GAP: battle a target's height (MsSetChrHeight) is not ported");
            Some([0.0; 4])
        }
        _ => {
            log::error!("GAP: battle target info {kind} (MsGetChrInfo) is not ported");
            None
        }
    }
}

/// 795170: the average of `kind` over the slots of `targets` (each added to a zero vector, then divided by the
/// count).
fn average_info(b: &Battle, kind: u32, targets: u32) -> (Vec4, i32) {
    let mut sum = [0.0f32; 4];
    let mut n = 0;
    for t in (0..r::FULL_SLOTS).filter(|&t| targets >> t & 1 != 0) {
        if let Some(v) = chr_info(b, t, kind) {
            sum = add(sum, v);
            n += 1;
        }
    }
    if n > 0 {
        let k = n as f32;
        sum = [sum[0] / k, sum[1] / k, sum[2] / k, sum[3] / k];
    }
    (sum, n)
}

/// 796d70: whether the record's targets are others: not none or itself alone, nor (with +0x3f8) more than two
/// including itself.
pub fn targets_apart(b: &Battle, slot: usize) -> bool {
    let targets = chosen_targets(b, b.records.get(slot).u32_at(r::TARGETS));
    let own = 1u32 << (slot & 0x1f);
    if targets == own || targets == 0 {
        return false;
    }
    if targets & own != 0 && b.records.get(slot).u8_at(0x3f8) != 0 && targets.count_ones() > 2 {
        return false;
    }
    true
}

/// MsGetTargetInfo: the record's targets' (+0xdc0, 787900) average `kind`, their width (4) and height (3).
pub fn target_info(b: &Battle, slot: usize, kind: u32) -> (Vec4, f32, f32) {
    let targets = chosen_targets(b, b.records.get(slot).u32_at(r::TARGETS));
    let (p, _) = average_info(b, kind, targets);
    let (w, _) = average_info(b, 4, targets);
    let (h, _) = average_info(b, 3, targets);
    (p, w[0], h[0])
}

/// MsGetMoveTargetDist for a record that stands still (its damage place +0x3c0 while in a damage motion, else
/// its body's place); moving records' places ahead are not ported.
pub fn move_target_place(b: &Battle, slot: usize) -> Vec4 {
    let rec = b.records.get(slot);
    if rec.u8_at(r::IN_DAMAGE_MOTION) != 0 {
        return [rec.f32_at(0x3c0), rec.f32_at(0x3c4), rec.f32_at(0x3c8), rec.f32_at(0x3cc)];
    }
    if rec.u8_at(0x415) & 0x7f != 0 {
        log::error!("GAP: battle a moving target's place ahead (MsGetMoveTargetDist) is not ported");
    }
    body_place(b, slot)
}

/// 7a9ac0: the point a move of `kind` goes for, and how far short of it it stops: 1 the battle place, 6 its own
/// place, 8 the last attacker's (+0xded), 10 the slot +0x416's (both widths and +0x488 short), 2 / 0xb / 0xc the
/// targets' (the widths and +0x488 short, lowered by +0x498 × their height; 0xc where they will be). Escape,
/// summon and model points, the splines and the move-away kind are not ported.
pub fn move_point(b: &Battle, slot: usize, kind: u8) -> (Vec4, f32) {
    let rec = b.records.get(slot);
    let alone = 1u32 << (slot & 0x1f) == rec.u32_at(r::TARGETS);
    let short_of = |b: &Battle, p: &mut Vec4, w: f32, h: f32, with_width: bool| {
        let rec = b.records.get(slot);
        p[1] -= rec.f32_at(0x498) * h;
        let extra = f64::from(rec.f32_at(0x488));
        if with_width { (f64::from(width(b, slot)) + f64::from(w) + extra) as f32 } else { extra as f32 }
    };
    match kind & 0x7f {
        1 => (battle_place(b, slot), 0.0),
        6 => (body_place(b, slot), 0.0),
        8 => (body_place(b, usize::from(rec.u8_at(r::LAST_ATTACKER))), 0.0),
        10 => {
            let other = usize::from(rec.u8_at(0x416));
            let p = body_place(b, other);
            (
                p,
                (f64::from(width(b, slot)) + f64::from(width(b, other)) + f64::from(rec.f32_at(0x488)))
                    as f32,
            )
        }
        2 | 0xb | 0xc => {
            let k = if kind & 0x7f == 0xc && !alone { 0xc } else { 1 };
            if k == 0xc {
                log::trace!(
                    "battle: the frames ahead of a kind-0xc move (DAT 1136424) only matter for moving targets"
                );
            }
            let (mut p, w, h) = target_info(b, slot, k);
            if alone {
                return (p, 0.0);
            }
            let off = short_of(b, &mut p, w, h, kind & 0x7f != 0xb);
            (p, off)
        }
        k => {
            log::error!("GAP: battle move point kind {k:#x} (7a9ac0) is not ported");
            (body_place(b, slot), 0.0)
        }
    }
}
