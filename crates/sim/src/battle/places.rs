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
/// lists at +0x10..+0x24 (counts +4..+6), 9 / 10 the set's at +0x40 / +0x50, 0xb a float, 0xc–0xe where the
/// summoner of the aeon `index` stands (MsGetSummonerPos 0–2). A record with its own place (+0x6d4 not 0xff)
/// gives +0x3b0.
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
            let owner = owner.unwrap_or(0);
            let (p, facing) = summoner_place(b, index as u32 as usize & 0xff, kind - 0xc);
            // The Magus Sisters' mean facing into the owner's +0x518.
            if let Some(f) = facing {
                b.records.defer_u32(owner, r::DIRECTION + 4, f.to_bits());
            }
            Some(p)
        }
        _ => None,
    }
}

/// MsGetSummonerPos (7ac2b0)(aeon, which): the aeon's battle place (MsBtlGetPos of its +0x4fc..), and for
/// `which` the point a summoner stands at: a distance along an angle off the aeon's battle facing less π/4, by
/// the aeon's command (+4: 0x3001 10 / +2.443, 0x3002 16 / −2.269, 0x3003 13 / +2.129, 0x3004 14 / +2.304,
/// 0x3006 17 / −2.286, 0x3007 24 / +2.356; 0x3008 by `which` 1–3: 18.6 / −2.094, 14.2 / +1.396, 9.8 / +2.443),
/// added as len·(cos − sin) to x and len·(sin + cos) to z; the Magus Sisters (0x3009–0x300b) at the three
/// sisters' mean place, 10 along their mean facing less 3.927 (that mean also the facing it gives, +0x518).
pub fn summoner_place(b: &Battle, aeon: usize, which: i32) -> (Vec4, Option<f32>) {
    let d = f64::from;
    let a = b.records.get(aeon);
    let place_of = |s: usize| {
        let r = b.records.get(s);
        let (set, kind, index) = (r.u8_at(0x4fc) as i8, r.u8_at(r::KIND) as i8, r.u8_at(0x4fe) as i8);
        table_place(b, Some(s), i32::from(set), i32::from(kind), i32::from(index)).unwrap_or([0.0; 4])
    };
    let mut p = place_of(aeon);
    let base = (d(battle_facing(a)) - 0.785_398_185_253_143_3) as f32;
    let turned = |k: f64| (d(base) + k) as f32;
    let (len, angle, facing) = match a.u32_at(4) {
        0x3001 if which != 0 => (10.0f32, turned(2.443_461_179_733_276_4), None),
        0x3002 if which != 0 => (16.0, turned(-2.268_928_050_994_873), None),
        0x3003 if which != 0 => (13.0, turned(2.129_301_786_422_729_5), None),
        0x3004 if which != 0 => (14.0, turned(2.303_834_676_742_553_7), None),
        0x3006 if which != 0 => (17.0, turned(-2.286_381_244_659_424), None),
        0x3007 if which != 0 => (24.0, turned(2.356_194_496_154_785), None),
        0x3008 => match which {
            1 => (18.6, turned(-2.094_395_160_675_049), None),
            2 => (14.2, turned(1.396_263_480_186_462_4), None),
            3 => (9.8, turned(2.443_461_179_733_276_4), None),
            _ => return (p, None),
        },
        0x3009..=0x300b => {
            let mut sum = [0.0f32; 4];
            let (mut first, mut total) = (0.0f32, 0.0f32);
            for k in 0..3 {
                let s = 0xf + k;
                sum = add(sum, place_of(s));
                let f = battle_facing(b.records.get(s));
                if k == 0 {
                    first = super::natives::near_angle(0.0, f);
                    total = first;
                } else {
                    total = (d(super::natives::near_angle(first, f)) + d(total)) as f32;
                }
            }
            p = [sum[0] / 3.0, sum[1] / 3.0, sum[2] / 3.0, sum[3] / 3.0];
            let mean = (d(total) / 3.0) as f32;
            if which == 0 {
                return (p, Some(mean));
            }
            (10.0, (d(mean) - 3.926_990_985_870_361_3) as f32, Some(mean))
        }
        _ => return (p, None),
    };
    let (c, s) = (d(angle).cos() as f32, d(angle).sin() as f32);
    p[0] = (d(p[0]) + (d(c) - d(s)) * d(len)) as f32;
    p[2] = ((d(s) + d(c)) * d(len) + d(p[2])) as f32;
    (p, facing)
}

/// MsGetChrBtlPos: the record's battle place (the table's by +0x4fc / +0x4fd / +0x4fe), raised by its height
/// (+0x534) unless asleep or fallen (unless +0xde7), or with +0x50d; with +0x6dd its body's place at that height.
pub fn battle_place(b: &Battle, slot: usize) -> Vec4 {
    battle_place_with(b, slot, true)
}

/// [`battle_place`], with or without the record's own place override (+0x6d4 / +0x3b0).
fn battle_place_with(b: &Battle, slot: usize, own: bool) -> Vec4 {
    if slot >= r::FULL_SLOTS {
        return [0.0; 4];
    }
    let rec = b.records.get(slot);
    let (set, kind, index) = (rec.u8_at(0x4fc) as i8, rec.u8_at(0x4fd) as i8, rec.u8_at(0x4fe) as i8);
    let owner = own.then_some(slot);
    let mut p =
        table_place(b, owner, i32::from(set), i32::from(kind), i32::from(index)).unwrap_or_else(|| {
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

/// 796ea0: the record's body's place: a record carried by another (+0x43f) with a body sits at its carrier's
/// option point +0x441; without a body its battle place. w is 1.
pub fn body_place(b: &Battle, slot: usize) -> Vec4 {
    let rec = b.records.get(slot);
    let carrier = rec.u8_at(0x43f);
    if carrier != 0xff && usize::from(carrier) < r::FULL_SLOTS && b.bodies.get(usize::from(carrier)).is_some()
    {
        let mut p = option_point(b, usize::from(carrier), usize::from(rec.u8_at(0x441)));
        p[3] = 1.0;
        return p;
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

/// 835730: the body starts over where it is (+0x194 bit 4 unless bit 0) and its cloth with it (Ch_ClothReset).
pub fn reset_body(b: &mut Battle, slot: usize) {
    if let Some(body) = b.bodies.get_mut(slot) {
        let f = body.chr.u32(crate::chr::FLAGS);
        if f & 1 == 0 {
            body.chr.set_u32(crate::chr::FLAGS, f | 0x10);
        }
        // (Ch_ClothReset.)
        body.cloth_reset = true;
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

/// MsSetEndDir (793260): the record is to face back (+0x49c the battle facing + π).
pub fn set_end_dir(b: &mut Battle, slot: usize) {
    let rec = b.records.get_mut(slot);
    let f = (f64::from(battle_facing(rec)) + f64::from(std::f32::consts::PI)) as f32;
    rec.set_f32(0x49c, f);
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

/// 7956e0: the record's body's place (796ea0), the zero vector for a slot with no record.
pub fn chr_place(b: &Battle, slot: usize) -> Vec4 {
    if slot < r::FULL_SLOTS { body_place(b, slot) } else { [0.0; 4] }
}

/// Ch_OptposGet on a battle body: option point `key` of its last batch (else its draw place, w 1); the zero
/// vector without a body.
pub fn option_point(b: &Battle, slot: usize, key: usize) -> Vec4 {
    let Some(body) = b.bodies.get(slot) else { return [0.0; 4] };
    match &body.frame {
        Some(f) => crate::chr::elements::point(&f.points, key, [f.world[12], f.world[13], f.world[14]]),
        None => {
            let p = body.chr.pos();
            [p[0], p[1], p[2], 1.0]
        }
    }
}

/// The height MsGetChrBottomPos and MsGetChrCameraPos add to a place: half the record's height (MsSetChrHeight)
/// for a record with +0x505 or in a special formation (DAT c9ce).
fn raised(b: &Battle, slot: usize, p: &mut Vec4) {
    if b.records.get(slot).u8_at(0x505) != 0 || b.special() {
        let h = super::natives::chr_height(b, slot);
        p[1] = (f64::from(h) * 0.5 + f64::from(p[1])) as f32;
    }
}

/// MsGetChrInfo (794060)(slot, kind, option, near): one value of a record, in x or as a point: 1 its body's
/// place, 2 its facing, 3 its height, 4 its width, 5 its battle place, 6 its battle facing pair, 7 its target
/// facing nearest `near` (MsGetChrTargetDir), 8 its bottom (MsGetChrBottomPos), 9 its camera place
/// (MsGetChrCameraPos), 10 its camera height, 0xb its camera width, 0xc its place ahead (MsGetMoveTargetDist),
/// 0xd its option point `option` less its place. Other kinds give the zero vector and are not counted (false).
/// (MsGetChrCameraPos's rule for DAT c9dd with +0xdcc 2 is left out: nothing sets c9dd.)
pub fn chr_info(b: &Battle, slot: usize, kind: u32, option: i32, near_to: f32) -> (Vec4, bool) {
    let rec = b.records.get(slot);
    let one = |v: f32| [v, 0.0, 0.0, 0.0];
    let has = slot < r::FULL_SLOTS;
    let body = b.bodies.get(slot);
    let v = match kind {
        1 => chr_place(b, slot),
        2 => one(facing(b, slot).unwrap_or(0.0)),
        3 => one(super::natives::chr_height(b, slot)),
        4 => one(width(b, slot)),
        5 => battle_place(b, slot),
        6 => {
            let k = 4 * (rec.u8_at(0x511) as i8) as usize;
            [rec.f32_at(r::DIRECTION + k), rec.f32_at(0x524 + k), 0.0, 0.0]
        }
        7 => {
            let v = match (has, rec.u8_at(0x510)) {
                (false, _) => 0.0,
                (true, 0) => rec.f32_at(0x49c),
                (true, _) => rec.f32_at(0x53c),
            };
            one(super::natives::near_angle(near_to, v))
        }
        8 if has => {
            let mut p = body_place(b, slot);
            raised(b, slot, &mut p);
            p
        }
        9 if has => {
            if let Some(o) = body.and_then(|b| b.org) {
                [o[12], o[13], o[14], 1.0]
            } else {
                let mut p = body_place(b, slot);
                raised(b, slot, &mut p);
                p[3] = 1.0;
                p
            }
        }
        8 | 9 => [0.0; 4],
        10 => one(body.map_or(0.0, |body| body.chr.f32(0x4f4) * rec.f32_at(0x3a4))),
        0xb => one(body.map_or(0.0, |body| body.chr.f32(0x4ec) * rec.f32_at(0x3a8))),
        0xc => move_target_place(b, slot),
        0xd => match body {
            Some(_) => sub(option_point(b, slot, option as usize), chr_place(b, slot)),
            None => [0.0; 4],
        },
        _ => return ([0.0; 4], false),
    };
    (v, true)
}

/// 795170(kind, targets, option): the average of MsGetChrInfo `kind` over the slots of `targets` (each added
/// to the zero vector; divided by how many it knew), the first slot's x the `near` of the rest; and that count.
/// Kinds with 0x100 ask the workers instead (MsAtelChrInfo, `option` the worker; no running worker known here).
pub fn average_info(b: &Battle, kind: u32, targets: u32, option: i32) -> (Vec4, i32) {
    if kind & 0x100 != 0 {
        let (v, n) = atel_chr_info(b, option, kind & 0xff, -1);
        return (v.unwrap_or([0.0; 4]), n);
    }
    let mut sum = [0.0f32; 4];
    let mut n = 0;
    let mut near_to = None;
    for t in (0..r::FULL_SLOTS).filter(|&t| targets >> t & 1 != 0) {
        let (v, known) = chr_info(b, t, kind & 0xff, option, near_to.unwrap_or(0.0));
        sum = add(sum, v);
        n += i32::from(known);
        near_to.get_or_insert(sum[0]);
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
    targets_apart_of(b, slot, chosen_targets(b, b.records.get(slot).u32_at(r::TARGETS)))
}

/// 796d70 itself: whether `targets` are others than the record (see [`targets_apart`]).
fn targets_apart_of(b: &Battle, slot: usize, targets: u32) -> bool {
    let own = 1u32 << (slot & 0x1f);
    if targets == own || targets == 0 {
        return false;
    }
    if targets & own != 0 && b.records.get(slot).u8_at(0x3f8) != 0 && targets.count_ones() > 2 {
        return false;
    }
    true
}

/// MsAtelChrInfo (7975c0)(worker, kind): the machine's workers' own values, averaged: −0x15 / −5 every worker
/// shown (86d950: kind byte 1 with a body: in a battle its combatant's, ready to be shown), −2 the running one
/// (`current`), else that worker (none out of range). Per worker (7984c0): 1 / 8 / 9 its place (86b1e0: in a
/// battle its combatant's body), 2 its facing, 7 its facing + π, 3 / 10 18, 4 / 0xb 10 (into x), others nothing.
/// The sum over the count (w 0) and 1; none and 0 when no worker counts (the out vector then untouched).
pub fn atel_chr_info(b: &Battle, worker: i32, kind: u32, current: i32) -> (Option<Vec4>, i32) {
    let count = b.worker_slots.len() as i32;
    let slot_of = |w: i32| {
        let s = usize::from(*b.worker_slots.get(usize::try_from(w).ok()?)?);
        (s < r::FULL_SLOTS).then_some(s)
    };
    let info = |w: i32, sum: &mut Vec4| {
        let s = slot_of(w);
        let facing = || s.and_then(|s| facing(b, s)).unwrap_or(0.0);
        match kind {
            1 | 8 | 9 => {
                let p = s.map_or([0.0; 4], |s| body_place(b, s));
                for k in 0..3 {
                    sum[k] += p[k];
                }
            }
            2 => sum[0] += facing(),
            7 => sum[0] += (f64::from(facing()) + f64::from(std::f32::consts::PI)) as f32,
            3 | 10 => sum[0] += 18.0,
            4 | 0xb => sum[0] += 10.0,
            _ => {}
        }
    };
    let mut sum = [0.0f32; 4];
    let n = if worker == -0x15 || worker == -5 {
        let shown = |w: i32| {
            slot_of(w)
                .is_some_and(|s| b.bodies.get(s).is_some() && b.records.get(s).u8_at(r::DISPLAY_READY) != 0)
        };
        let mut n = 0;
        for w in (0..count).filter(|&w| shown(w)) {
            info(w, &mut sum);
            n += 1;
        }
        if n < 1 {
            return (None, 0);
        }
        n
    } else {
        let w = if worker == -2 { current } else { worker };
        if w < 0 || w >= count {
            return (None, 0);
        }
        info(w, &mut sum);
        1
    };
    let k = n as f32;
    (Some([sum[0] / k, sum[1] / k, sum[2] / k, 0.0]), 1)
}

/// 7969f0(slot, targets): the facings toward the command (+0x49c, MsNearRag from 0 of the way + pi): the
/// record's from its battle place toward its targets' average battle place (787900; its battle facing when they
/// are not others, 796d70), each other record's from the record toward it when it is a target, else the record's
/// battle facing.
pub fn face_command(b: &mut Battle, slot: usize, targets: u32) {
    let half_turn = f64::from(std::f32::consts::PI);
    let facing = |b: &Battle, s: usize| if s < r::FULL_SLOTS { battle_facing(b.records.get(s)) } else { 0.0 };
    let here = battle_place(b, slot);
    let mut f = facing(b, slot);
    if targets_apart_of(b, slot, targets) {
        let (there, _) = average_info(b, 5, chosen_targets(b, targets), 0);
        f = polar(there, Some(here)).0;
    }
    let toward = |f: f32| super::natives::near_angle(0.0, (f64::from(f) + half_turn) as f32);
    if slot < r::FULL_SLOTS {
        b.records.get_mut(slot).set_f32(0x49c, toward(f));
    }
    for other in (0..r::FULL_SLOTS).filter(|&o| o != slot) {
        let f = if targets >> other & 1 == 0 {
            facing(b, slot)
        } else {
            polar(here, Some(battle_place(b, other))).0
        };
        b.records.get_mut(other).set_f32(0x49c, toward(f));
    }
}

/// A record's head turns to its one target (other than itself); with none or several it looks ahead. (Records
/// with a model whose head may turn.)
pub fn head_target(b: &mut Battle, slot: usize, targets: u32) {
    if slot >= r::FULL_SLOTS {
        return;
    }
    let mut others = (0..r::FULL_SLOTS).filter(|&s| s != slot && targets >> s & 1 != 0);
    let target = match (others.next(), others.next()) {
        (Some(s), None) => s as u8,
        _ => 0xff,
    };
    let has_body = b.bodies.get(slot).is_some();
    let rec = b.records.get_mut(slot);
    if !has_body || rec.u8_at(0x437) == 0 {
        return;
    }
    rec.set_u8(0x438, target);
    rec.set_u8(0x439, 5);
}

/// MsGetTargetInfo: the record's targets' (+0xdc0, 787900) average `kind`, their width (4) and height (3).
pub fn target_info(b: &Battle, slot: usize, kind: u32) -> (Vec4, f32, f32) {
    let targets = chosen_targets(b, b.records.get(slot).u32_at(r::TARGETS));
    let (p, _) = average_info(b, kind, targets, 0);
    let (w, _) = average_info(b, 4, targets, 0);
    let (h, _) = average_info(b, 3, targets, 0);
    (p, w[0], h[0])
}

/// MsGetMoveTargetDist (7a93e0): where the record will be the frames ahead (DAT 1136424) asked for: in a damage
/// motion its damage place (+0x3c0); else its body's place, along its spline (kind 7: plus the spline's point at
/// (frame + ahead) / frames), or toward its move's point (a run: the distance its speeds cover over those frames,
/// at most what is left; a timed move: where it is at frame + ahead, +0x4a0 / +0x4a4 left as they were).
pub fn move_target_place(b: &Battle, slot: usize) -> Vec4 {
    let rec = b.records.get(slot);
    if rec.u8_at(r::IN_DAMAGE_MOTION) != 0 {
        return [rec.f32_at(0x3c0), rec.f32_at(0x3c4), rec.f32_at(0x3c8), rec.f32_at(0x3cc)];
    }
    let mut p = chr_place(b, slot);
    let kind = rec.u8_at(0x415);
    let frame = i32::from(rec.u16_at(0x452));
    let ahead = b.globals.move_ahead.get();
    if kind & 0x7f == 7 {
        let frames = f32::from(rec.u16_at(0x45a));
        let mut at = (frame + ahead) as f32;
        if frames < at {
            at = frames;
        }
        let t = (f64::from(at.trunc()) / f64::from(frames.trunc())) as f32;
        let spline = usize::from(rec.u16_at(0x454));
        if let Some(points) = b.globals.splines.get(spline) {
            let count = points[0][0].to_bits() as i32;
            if let Some(q) = super::moves::calc_spline(&points[1..], count, t, true) {
                p = add(p, q);
            }
        }
        return p;
    }
    if kind & 0x7f == 0 {
        return p;
    }
    let (point, short) = move_point(b, slot, kind);
    if !move_point_known(b, slot, kind) {
        return p;
    }
    if kind & 0x80 != 0 {
        let (mut speed, step, top) = (rec.f32_at(0x460), rec.f32_at(0x468), rec.f32_at(0x464));
        let mut covered = 0.0f32;
        for _ in 0..ahead.max(0) {
            speed += step;
            if top < speed {
                speed = top;
            }
            covered += speed;
        }
        let rest = distance(p, point);
        if rest < covered {
            covered = rest;
        }
        return add(p, toward_point(point, p, covered));
    }
    match super::moves::timed_place_at(b, slot, ahead + frame, short, point) {
        Some((q, _, _)) => q,
        None => p,
    }
}

/// 7a9ac0 9's set-up: once per move (+0x417), the last attacker's place (+0xded) kept at +0x3d0.
pub fn move_point_setup(b: &mut Battle, slot: usize, kind: u8) {
    if kind & 0x7f != 9 || b.records.get(slot).u8_at(0x417) != 0 {
        return;
    }
    let p = chr_place(b, usize::from(b.records.get(slot).u8_at(r::LAST_ATTACKER)));
    let rec = b.records.get_mut(slot);
    rec.set_u8(0x417, 1);
    for (k, v) in p.into_iter().enumerate() {
        rec.set_f32(0x3d0 + k * 4, v);
    }
}

/// MsSetTargetDir (7ab190)(slot, v, angle): `v` turned by `angle` in x / z, the other way when the record's battle
/// place (its own place override +0x6d4 left out) lies on the lower side of `v`'s heading (seen from `v` as a
/// point, as the original takes it).
fn set_target_dir(b: &Battle, slot: usize, v: Vec4, angle: f32) -> Vec4 {
    let d = f64::from;
    let (h, _, _) = polar(v, None);
    let place = battle_place_own(b, slot);
    let (hp, _, _) = polar(place, Some(v));
    let n = super::natives::near_angle(h, hp);
    let angle = if n - h < 0.0 { -angle } else { angle };
    let (x, z) = (v[0], v[2]);
    let (s, c) = (d(angle).sin() as f32, d(angle).cos() as f32);
    let mut out = v;
    out[0] = (d(x) * d(c) - d(z) * d(s)) as f32;
    out[2] = (d(c) * d(z) + d(x) * d(s)) as f32;
    out
}

/// MsGetChrBtlPos with the record's own place override (+0x6d4) left out.
fn battle_place_own(b: &Battle, slot: usize) -> Vec4 {
    battle_place_with(b, slot, false)
}

/// Whether 7a9ac0 gives a point for the move (its fifth output 0): not for kind 0xc on a record that targets
/// only itself, nor for the kinds it writes nothing for (7, 0x10).
fn move_point_known(b: &Battle, slot: usize, kind: u8) -> bool {
    match kind & 0x7f {
        7 | 0x10 => false,
        0xc => 1u32 << (slot & 0x1f) != b.records.get(slot).u32_at(r::TARGETS),
        _ => true,
    }
}

/// MsGetMoveTargetPos (7c45e0)(a, b, len): the vector from `b` to `a` cut to `len`; w is a's.
fn toward_point(a: Vec4, b: Vec4, len: f32) -> Vec4 {
    let d = f64::from;
    let v = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let (y2, z2) = ((d(v[1]) * d(v[1])) as f32, (d(v[2]) * d(v[2])) as f32);
    let sq = (d((d(z2) + d(y2)) as f32) + d(v[0]) * d(v[0])) as f32;
    let k = if sq.abs() == 0.0 { 0.0 } else { (1.0 / d(sq).sqrt()) as f32 };
    [
        (d(len) * d(k) * d(v[0])) as f32,
        (d(v[1]) * d(k) * d(len)) as f32,
        (d(len) * d(k) * d(v[2])) as f32,
        a[3],
    ]
}

/// 7a9ac0: the point a move of `kind` goes for, and how far short of it it stops: 1 the battle place, 6 its own
/// place, 8 the last attacker's (+0xded), 10 the slot +0x416's (both widths and +0x488 short), 2 / 0xb / 0xc the
/// targets' (the widths and +0x488 short, lowered by +0x498 × their height; 0xc where they will be), 3 the
/// escaping place, 4 / 5 the called aeon's, 9 away from the attacker, 0xd / 0xe at the ground, 0xf / 0x11 the
/// lead's, 0x12 the summoner's; 7, 0x10 and the rest leave the point as it was.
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
                // The frames ahead its targets' places are asked for: +0x40c + 1, less the frames gone (+0x452)
                // once the move is under way (+0x418).
                let rec = b.records.get(slot);
                let mut ahead = i32::from(rec.u8_at(0x40c)) + 1;
                if rec.u8_at(0x418) != 0 {
                    ahead -= i32::from(rec.u16_at(0x452));
                }
                b.globals.move_ahead.set(ahead);
            }
            let (mut p, w, h) = target_info(b, slot, k);
            if alone {
                return (p, 0.0);
            }
            let off = short_of(b, &mut p, w, h, kind & 0x7f != 0xb);
            (p, off)
        }
        // 3: its escaping place (MsGetChrEscapePos).
        3 => (escape_place(b, slot), 0.0),
        // 4 / 5: the called aeon's (DAT c9e8) battle place, or its escaping one (MsBtlGetPos 0).
        k @ (4 | 5) => {
            let aeon = usize::from(b.globals.called_aeon);
            let a = b.records.get(aeon);
            let (set, kind, index) = (a.u8_at(0x4fc) as i8, a.u8_at(r::KIND) as i8, a.u8_at(0x4fe) as i8);
            let kind = i32::from(kind) + if k == 5 { 3 } else { 0 };
            let p = table_place(b, Some(aeon), i32::from(set), kind, i32::from(index)).unwrap_or_else(|| {
                log::error!("GAP: battle the aeon's place ({set}, {kind}, {index}) is not in the table");
                [0.0; 4]
            });
            (p, 0.0)
        }
        // 0xd: its battle place at its ground less a quarter of its height.
        0xd => {
            let mut p = battle_place(b, slot);
            let ground = ground(b, slot);
            let h = super::natives::chr_height(b, slot);
            p[1] = (f64::from(ground) - f64::from(h) * 0.25) as f32;
            (p, 0.0)
        }
        // 0xe: its place at its ground.
        0xe => {
            let mut p = chr_place(b, slot);
            p[1] = ground(b, slot);
            (p, 0.0)
        }
        // 0xf: its lead's (+0x14) option point 0xe.
        0xf => (option_point(b, usize::from(rec.u8_at(0x14)), 0xe), 0.0),
        // 0x11: 10 ahead of its lead along the lead's facing.
        0x11 => {
            let lead = usize::from(rec.u8_at(0x14));
            let p = chr_place(b, lead);
            let facing = facing(b, lead).unwrap_or(0.0);
            (add(p, from_polar(None, facing, 0.0, 10.0)), 0.0)
        }
        // 9: 10 away from the last attacker's place as it was (+0x3d0, kept by [`move_point_setup`]) from where the
        // move starts (+0x390; its body's place before it does), turned a quarter turn's half toward its battle
        // place with +0x411 (MsSetTargetDir).
        9 => {
            let at = |o: usize| [rec.f32_at(o), rec.f32_at(o + 4), rec.f32_at(o + 8), rec.f32_at(o + 12)];
            let from = if rec.u8_at(0x415) == 0 { chr_place(b, slot) } else { at(0x390) };
            let mut v = toward_point(from, at(0x3d0), 10.0);
            if rec.u8_at(0x411) != 0 {
                v = set_target_dir(b, slot, v, std::f32::consts::FRAC_PI_4);
            }
            (add(from, v), 0.0)
        }
        // 0x12: where the called aeon's summoner stands (MsGetSummonerPos 3).
        0x12 => {
            let (p, facing) = summoner_place(b, usize::from(b.globals.called_aeon), 3);
            if let Some(f) = facing {
                b.records.defer_u32(slot, r::DIRECTION + 4, f.to_bits());
            }
            (p, 0.0)
        }
        k => {
            log::error!(
                "GAP: battle move point kind {k:#x}: 7a9ac0 leaves the caller's point as it was (its stack); taken \
                 as the body's place here"
            );
            (body_place(b, slot), 0.0)
        }
    }
}

/// 794fb0: the record's body's ground (0 without one).
fn ground(b: &Battle, slot: usize) -> f32 {
    match b.bodies.get(slot) {
        Some(body) if slot < r::FULL_SLOTS => body.chr.f32(crate::chr::GROUND),
        _ => 0.0,
    }
}

/// MsVectorNormal (7c44a0): x, y, z over their length ((z² + y²) + x², none for 0), w kept.
fn vector_normal(v: [f32; 4]) -> [f32; 4] {
    let (y2, z2) = (v[1] * v[1], v[2] * v[2]);
    let l2 = z2 + y2 + v[0] * v[0];
    let s = if l2.abs() == 0.0 { 0.0 } else { 1.0 / (f64::from(l2).sqrt() as f32) };
    [s * v[0], v[1] * s, s * v[2], v[3]]
}

/// MsBattleSpecial (79d430, at 7972e0 after the motion upkeep) for special battles 2 / 3: the matrix of slot
/// 0x14's element at option point 0xe (2) or 5 (3) (79df90), its three rows normalised; then the sea and the
/// special object's turn (Yn_SeaSetMatrix, yiSetRotTransDObj: the renderer's). Mode 1: the sea's sway
/// (`special::frame`).
pub fn special_frame(b: &mut Battle) {
    let key = match b.globals.special_mode {
        1 => {
            super::special::frame(b);
            return;
        }
        2 => 0xe,
        3 => 5,
        _ => return,
    };
    if let Some(m) = b.bodies.get(0x14).and_then(|body| super::bodies::option_element_matrix(body, key)) {
        let mut m = m;
        for row in 0..3 {
            let v = vector_normal([m[4 * row], m[4 * row + 1], m[4 * row + 2], m[4 * row + 3]]);
            m[4 * row..4 * row + 4].copy_from_slice(&v);
        }
        b.globals.special_matrix = Some(m);
    }
    b.field_calls.push(super::FieldCall::SeaFlow([0.0, 6.0]));
    super::natives::gap_once(
        b,
        "special battle 2 / 3's sea matrix (Yn_SeaSetMatrix) is not handed to its map's background object \
         (rcbgFPm565Proc010 922fe0, maps 0x235 and 0x236)",
    );
}

/// MsTransSpPos (79e1b0)(0, p): in special battles 2 / 3 the place turned by the special matrix with its
/// translation cleared (7c1550: the matrix times p, w included, `special::transform`); in special battle 1 by the sea
/// (`special::trans`).
pub fn trans_special(b: &Battle, p: &mut Vec4) {
    let unset = |what: &str| {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            log::error!("GAP: battle MsTransSpPos read {what} before its frame set it (unset memory)");
        });
    };
    match b.globals.special_mode {
        1 => {
            let done = b.globals.sea.as_ref().is_some_and(|sea| super::special::trans(sea, 0, p));
            if !done {
                // The block's turn (+0x800) is user_malloc's until the first frame writes it.
                unset("special battle 1's turn");
            }
        }
        2 | 3 => {
            let Some(mut m) = b.globals.special_matrix else {
                // The block is user_malloc's (79de60), never cleared: before the frame sets the matrix the original
                // reads whatever that memory holds.
                unset("the special battle's matrix");
                return;
            };
            m[12..15].fill(0.0);
            *p = super::special::transform(&m, *p);
        }
        _ => {}
    }
}

/// MsSetDirThetaMode (796940): which battle facing the record keeps (+0x511): 2 linked by status bit 11, 3 with
/// its own place (+0x6d4), 1 while an aeon is out (DAT c9e7), else 0. Returns it.
pub fn set_dir_theta_mode(b: &mut Battle, slot: usize) -> u8 {
    let rec = b.records.get(slot);
    let mode = if rec.u16_at(r::STATUS) & 0x800 != 0 {
        2
    } else if rec.u8_at(0x6d4) != 0xff {
        3
    } else {
        u8::from(b.globals.aeon_out)
    };
    b.records.get_mut(slot).set_u8(0x511, mode);
    mode
}

/// MsGetChrCenter (794b70)(first, count): the mean battle place of the records on the field (+0xdc8) among the
/// `count` from `first` (the zero vector for none).
pub fn chr_center(b: &Battle, first: usize, count: usize) -> Vec4 {
    let mut p = [0.0f32; 4];
    let mut n = 0;
    for s in first..first + count {
        if b.records.get(s & 0xff).u8_at(r::ACTIVE) != 0 {
            p = add(p, battle_place(b, s & 0xff));
            n += 1;
        }
    }
    if n > 0 {
        let k = n as f32;
        p = [p[0] / k, p[1] / k, p[2] / k, p[3] / k];
    }
    p
}

/// MsCalcChrDir (793ba0): the heading from the record's battle place toward the other side's centre moved
/// toward its own side's by the rate (DAT bde4): a character toward the monsters' (0x14, 8) less the rate of the
/// way from the party's (0, 0x12); a monster the other way round (MsNearRag from 0).
pub fn calc_chr_dir(b: &Battle, slot: usize) -> f32 {
    let party = chr_center(b, 0, 0x12);
    let monsters = chr_center(b, 0x14, 8);
    let k = b.globals.chr_dir_rate;
    let (from, to) = if r::is_monster_slot(slot) { (monsters, party) } else { (party, monsters) };
    let way = sub(to, from);
    let aim = add(to, [way[0] * k, way[1] * k, way[2] * k, way[3] * k]);
    let h = polar(aim, Some(battle_place(b, slot))).0;
    super::natives::near_angle(0.0, h)
}

/// MsVectorNormal2 (78f6a0): a record standing (not fallen, no status bit 2, no +0x617 bit 0) that may start a
/// damage motion (MsCheckSetMotion 0) turns back (+0x41c) and plays motion 0 (7ab360 with a wait, mode 1).
pub fn vector_normal2(b: &mut Battle, slot: usize) {
    let rec = b.records.get(slot);
    if rec.u8_at(r::DEATH_STATE) == 0
        && rec.u8_at(r::STATUS) & 4 == 0
        && rec.u8_at(0x617) & 1 == 0
        && super::moves::check_set_motion(rec, 0)
    {
        b.records.get_mut(slot).set_u8(0x41c, 1);
        let q =
            super::moves::MotionRequest { slot: slot as u8, motion: 0, wait: true, command_wait: 0, mode: 1 };
        b.motion_requests.push(super::moves::Deferred::Motion(q));
    }
}

/// MsThreatProcess (7af920, after a command a cover answered, DAT c9fb): each record on the field covering
/// another (+0x6d4, its attacker +0x6d3) goes between them: its own place (+0x3b0) the covered one's battle place
/// moved toward the attacker by both widths + 5 (MsGetMoveTargetPos), facing the attacker from there (+0x520;
/// +0x411, MsSetDirThetaMode 3), its motion 0x3c (0x3d with status word 2 bit 13); the attacker plays 0x34 when
/// it may (MsCheckSetMotion 0).
pub fn threat_moves(b: &mut Battle) {
    for u in 0..r::FULL_SLOTS {
        let rec = b.records.get(u);
        if rec.u8_at(r::ACTIVE) == 0 {
            continue;
        }
        let (covered, attacker) = (rec.u8_at(0x6d4), rec.u8_at(0x6d3));
        if covered == 0xff {
            continue;
        }
        let (covered, attacker) = (usize::from(covered), usize::from(attacker));
        b.records.get_mut(u).set_u8(0x411, 1);
        let from = battle_place(b, attacker);
        let to = battle_place(b, covered);
        let len = (f64::from(width(b, u)) + f64::from(width(b, covered)) + 5.0) as f32;
        let own = add(to, toward_point(from, to, len));
        let h = polar(from, Some(own)).0;
        let rec = b.records.get_mut(u);
        for (k, v) in own.into_iter().enumerate() {
            rec.set_f32(0x3b0 + 4 * k, v);
        }
        rec.set_f32(0x520, h);
        set_dir_theta_mode(b, u);
        let motion = i32::from(b.records.get(u).u16_at(r::STATUS2) >> 13 & 1) | 0x3c;
        let q = super::moves::MotionRequest { slot: u as u8, motion, wait: false, command_wait: 0, mode: 1 };
        b.motion_requests.push(super::moves::Deferred::Motion(q));
        if super::moves::check_set_motion(b.records.get(attacker), 0) {
            let q = super::moves::MotionRequest {
                slot: attacker as u8,
                motion: 0x34,
                wait: false,
                command_wait: 0,
                mode: 1,
            };
            b.motion_requests.push(super::moves::Deferred::Motion(q));
        }
    }
}

/// 7af8a0: whether the cover's moves are over: none of the covering records on the field nor those they cover
/// still away from their places (+0x508); each pair joins the effect's targets (DAT c8d4) on the way.
pub fn threat_moves_done(b: &mut Battle) -> bool {
    for u in 0..r::FULL_SLOTS {
        let rec = b.records.get(u);
        let covered = rec.u8_at(0x6d4);
        if covered == 0xff || rec.u8_at(r::ACTIVE) == 0 {
            continue;
        }
        b.globals.effect_targets |= 1 << (covered & 0x1f) | 1 << (u & 0x1f);
        if rec.u8_at(0x508) != 0 || b.records.get(usize::from(covered)).u8_at(0x508) != 0 {
            return false;
        }
    }
    true
}

/// 7af800 (MsDeleteInputCue): after a cover (DAT c9fb), every covering record lets its place go
/// (MsDefensePosOff: +0x6d3 / +0x6d4 none, MsSetDirThetaMode).
pub fn threat_end(b: &mut Battle) {
    if b.globals.threat == 0 {
        return;
    }
    for u in 0..r::FULL_SLOTS {
        if b.records.get(u).u8_at(0x6d4) != 0xff {
            b.records.get_mut(u).set_u16(0x6d3, 0xffff);
            set_dir_theta_mode(b, u);
        }
    }
    b.globals.threat = 0;
}
