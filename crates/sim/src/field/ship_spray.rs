//! The S.S. Liki's spray (rcbgFPm097, 9223b0..922970): map 97 (slik02) has a background object of type 0x20008,
//! made with the map's own effects (922010 → 921a50 → 9225a0), in the field and in its battle. It binds nine of the
//! map's effects: two to the ship (map group 1), shown while the sea leans to their side; three to the sea; three
//! to Sin's fin. Each frame of the background's step it places them by the place and turn of the sea of model
//! tiles (the third work of effect 90's program). Trace: re/spec/sea.md.

use super::FieldState;
use super::map_fx::{self, FLAG_10, MapEffects, SEA_PLACE, SEA_TURN};
use crate::chr::elements::{IDENTITY, Mat, mul};
use crate::et::ops::turn;

/// The map's number.
const SHIP_MAP: u16 = 0x61;
/// Sin's fin (m113).
const FIN_MODEL: u16 = 0x1071;

/// What a record's effect goes with (its +6).
#[derive(Debug, Clone, Copy, PartialEq)]
enum With {
    /// 2: the map's group (pppFpSetStickMap).
    MapGroup(u32),
    /// 3: the sea.
    Sea,
    /// 4: the fin, at its element 0's place, and the sea.
    Fin,
}

/// A record of the table (c5e4b8, 0x38 bytes each): the effect, what it goes with, whether it runs from the
/// start (+7), its place (+8), turn in degrees (+0x18) and scale (+0x28).
struct Record {
    effect: i32,
    with: With,
    on: bool,
    place: [f32; 3],
    turn: [f32; 3],
    scale: [f32; 3],
}

const fn record(effect: i32, with: With, on: bool, v: [[f32; 3]; 3]) -> Record {
    Record { effect, with, on, place: v[0], turn: v[1], scale: v[2] }
}

const RECORDS: [Record; 9] = [
    record(1, With::MapGroup(1), false, [[80.0, 0.0, 280.0], [0.0, 180.0, 50.0], [0.5, 0.7, 0.8]]),
    record(2, With::Sea, true, [[0.0, -4.0, 340.0], [0.0, 180.0, 0.0], [1.1, 1.1, 1.1]]),
    record(3, With::MapGroup(1), true, [[0.0, 10.0, 310.0], [0.0, 180.0, 0.0], [1.2, 1.2, 1.2]]),
    record(4, With::MapGroup(1), false, [[-80.0, 0.0, 280.0], [0.0, 180.0, -50.0], [0.5, 0.7, 0.8]]),
    record(5, With::Fin, false, [[-54.0, 0.0, -153.0], [0.0, 18.0, 0.0], [0.9, 0.9, 0.9]]),
    record(6, With::Fin, false, [[-81.0, 22.5, -234.0], [0.0, 18.0, 0.0], [0.6, 0.6, 0.6]]),
    record(7, With::Sea, true, [[50.0, -4.0, -135.0], [0.0, 180.0, 0.0], [0.2, 0.2, 0.2]]),
    record(8, With::Sea, true, [[-50.0, -4.0, -135.0], [0.0, 180.0, 0.0], [0.2, 0.2, 0.2]]),
    record(9, With::Fin, false, [[-63.0, 0.0, 324.0], [0.0, 18.0, 0.0], [0.5, 0.5, 0.5]]),
];

/// The engine's angle units (4096 a turn) in a degree (b678ec) and in a radian.
const DEGREE: f32 = f32::from_bits(0x4136_0b61);
const RADIAN: f32 = f32::from_bits(0x4422_f983);

/// The spray of one side (rcbgFPm097shibuki, 0x14 bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Side {
    /// +0: 0 off, 1 rising, 2 up, 3 falling.
    state: u32,
    /// +4: its record's effect (and number, from 1).
    effect: i32,
    /// +8: the sea's lean it shows beyond; +0xc: the frames it rises and falls in, +0x10 how far it is.
    lean: f32,
    length: i32,
    count: i32,
}

/// The background object while its map is loaded.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum ShipSpray {
    /// The map's load has not made its object yet.
    #[default]
    New,
    /// Another map's: none.
    None,
    /// 9225d0: the effects are still to be bound.
    Made,
    /// 922600 each frame: the two sides once the fin has been seen (+0x10, +0x18, +0x2c).
    Running(Option<[Side; 2]>),
}

/// 921ba0: which map's background object the module makes: the running battle's label (the three stages' own first
/// formations, else none), or the event's map number (the save image's +4).
pub(super) fn background_label(g: &FieldState, image: &[u8]) -> Option<u16> {
    let battle = g.battle.filter(|b| b.1).and_then(|(b, _)| {
        let area = g.encounters.as_ref()?.areas.get(b.area)?;
        Some((area.id, b.formation_id))
    });
    match battle {
        Some((area, formation)) => (formation == 0 && matches!(area, 0x61 | 0x235 | 0x236)).then_some(area),
        None => image.get(4..6).map(|b| u16::from_le_bytes([b[0], b[1]])),
    }
}

/// The background's step (91a8c0): the object made once after the map's load, then its frame.
pub fn frame(g: &mut FieldState, image: &[u8]) {
    if g.ship_spray == ShipSpray::New {
        let here = background_label(g, image) == Some(SHIP_MAP);
        g.ship_spray = if here { ShipSpray::Made } else { ShipSpray::None };
    }
    match g.ship_spray {
        ShipSpray::Made if bind(&mut g.map_effects) => g.ship_spray = ShipSpray::Running(None),
        ShipSpray::Running(sides) => {
            let sea = map_fx::sea(g, SEA_TURN).zip(map_fx::sea(g, SEA_PLACE));
            let fin = fin(g);
            g.ship_spray = ShipSpray::Running(run(&mut g.map_effects, sides, sea, fin));
        }
        _ => {}
    }
}

/// pppFpIDon (729700), pppFpIDoff (729660): the effect runs again from its start, or drains; pppFpIDdispOff (729570) and
/// pppFpIDdispOn (7295b0): hidden, or not.
pub(super) fn id_on(fx: &mut MapEffects, id: i32) {
    fx.each(id, |e| {
        e.state = 0;
        e.mode = 0;
    });
}

pub(super) fn id_off(fx: &mut MapEffects, id: i32) {
    fx.each(id, |e| e.mode = 1);
}

fn hide(fx: &mut MapEffects, id: i32, hidden: bool) {
    fx.each(id, |e| e.flags = if hidden { e.flags | FLAG_10 } else { e.flags & !FLAG_10 });
}

/// 9223b0: the records' effects bound, each placed by its record, on or off; stops at an effect the map does not
/// have. Whether any was bound.
fn bind(fx: &mut MapEffects) -> bool {
    let mut any = false;
    for r in &RECORDS {
        let stick = record_matrix(r, r.scale);
        let Some(e) = fx.first(r.effect) else { return any };
        // (pppFpResetStick, then the binding's own.)
        e.flags &= !0xf;
        (e.bind_target, e.bind_element) = (0, 0);
        match r.with {
            With::MapGroup(group) => {
                e.flags |= 2;
                e.bind_target = group;
            }
            With::Sea | With::Fin => e.flags |= 4,
        }
        e.flags |= 0x60;
        e.stick = stick;
        if r.on {
            id_on(fx, r.effect);
        } else {
            id_off(fx, r.effect);
        }
        any = true;
    }
    any
}

/// rcbgFPm097Proc010 (922600), with the sea's turn and place and the fin's element 0 and facing.
fn run(
    fx: &mut MapEffects,
    mut sides: Option<[Side; 2]>,
    sea: Option<([f32; 3], [f32; 3])>,
    fin: Option<(Mat, f32)>,
) -> Option<[Side; 2]> {
    if sides.is_none() && fin.is_some() {
        for r in RECORDS.iter().filter(|r| r.with == With::Fin) {
            id_on(fx, r.effect);
        }
        sides = Some([Side::new(fx, 1, -0.15), Side::new(fx, 4, 0.15)]);
    }
    let Some((sea_turn, sea_place)) = sea else { return sides };
    // The sea's lean alone, at its place.
    let lean = scaled(sea_turn, RADIAN)[2];
    let sea = turned(&IDENTITY, [0.0, 0.0, lean], sea_place);
    for r in &RECORDS {
        let stick = match (r.with, &fin) {
            (With::Sea, _) => mul(&sea, &record_matrix(r, r.scale)),
            (With::Fin, Some((element, facing))) => {
                let mut offset = IDENTITY;
                offset[12..15].copy_from_slice(&r.place);
                let d = f64::from;
                let about = scaled(r.turn, DEGREE)[1];
                let about = (d(about) - (d(*facing) * 651.898_620_605_468_8 + 1024.0)) as f32;
                let mut size = IDENTITY;
                (size[0], size[5], size[10]) = (r.scale[0], r.scale[1], r.scale[2]);
                let size = turned(&size, [0.0, about, 0.0], [0.0; 3]);
                // The element's place at height 0 (the object's +0x14, always 0).
                let mut at = IDENTITY;
                (at[12], at[14]) = (element[12], element[14]);
                mul(&sea, &mul(&at, &mul(&size, &offset)))
            }
            _ => continue,
        };
        if let Some(e) = fx.first(r.effect) {
            e.stick = stick;
        }
    }
    if let Some(sides) = &mut sides {
        for side in sides {
            side.step(fx, sea_turn[2]);
        }
    }
    sides
}

impl Side {
    /// rcbgFPm097shibukiInit (922930): not shown.
    fn new(fx: &mut MapEffects, effect: i32, lean: f32) -> Side {
        hide(fx, effect, true);
        Side { state: 0, effect, lean, length: 0x1e, count: 0 }
    }

    /// rcbgFPm097shibukiProc (922970): the spray comes up over its frames once the sea leans beyond its lean, and
    /// goes down once it does not; its height is the share of its way up.
    fn step(&mut self, fx: &mut MapEffects, sea: f32) {
        let beyond = (self.lean < 0.0 && sea < self.lean) || (0.0 < self.lean && self.lean < sea);
        let mut share = 0.0;
        let way = |count: i32, length: i32| (f64::from(count) / f64::from(length as f32)) as f32;
        match self.state {
            0 if beyond => {
                hide(fx, self.effect, false);
                id_on(fx, self.effect);
                self.state = 1;
            }
            1 => {
                self.count += 1;
                share = way(self.count, self.length);
                if self.length <= self.count {
                    self.state = 2;
                }
            }
            2 => {
                share = 1.0;
                if (self.lean < 0.0 && self.lean < sea) || (0.0 < self.lean && sea < self.lean) {
                    self.state = 3;
                }
            }
            3 => {
                self.count -= 1;
                share = way(self.count, self.length);
                if self.count < 1 {
                    hide(fx, self.effect, true);
                    id_off(fx, self.effect);
                    self.state = 0;
                }
            }
            _ => {}
        }
        let r = &RECORDS[self.effect as usize - 1];
        let stick = record_matrix(r, [r.scale[0], share, r.scale[2]]);
        if let Some(e) = fx.first(self.effect) {
            e.stick = stick;
        }
    }
}

/// Sin's fin's body (rcefGetChrHandleFromID 92e1e0: the first with its model): its element 0's matrix (833c30) and
/// its facing (82ace0).
fn fin(g: &FieldState) -> Option<(Mat, f32)> {
    if let Some(b) = &g.battle_state {
        let body = b.bodies.slots.iter().flatten().find(|body| body.model == FIN_MODEL)?;
        let element = match body.frame.as_ref() {
            Some(f) => {
                let listed = crate::battle::bodies::element_listed(body, 0);
                crate::chr::elements::element_matrix(&f.world, &f.elems, 0, listed).unwrap_or(f.world)
            }
            None => IDENTITY,
        };
        return Some((element, wrapped(body.chr.f32(crate::chr::FACING))));
    }
    let w = g.actors.iter().position(|a| a.model == Some(FIN_MODEL))?;
    let chr = g.chrs.get(w)?.as_ref()?;
    Some((g.body_element_matrix(w, 0).unwrap_or(IDENTITY), wrapped(chr.f32(crate::chr::FACING))))
}

/// Ch_GetRot (82ba70): an angle brought within half a turn.
fn wrapped(mut angle: f32) -> f32 {
    while 3.141592 < f64::from(angle) {
        angle = (f64::from(angle) - 6.283184) as f32;
    }
    while f64::from(angle) < -3.141592 {
        angle = (f64::from(angle) + 6.283184) as f32;
    }
    angle
}

/// 922290: a record's own matrix with this scale: scaled, turned, at its place.
fn record_matrix(r: &Record, scale: [f32; 3]) -> Mat {
    let mut m = IDENTITY;
    (m[0], m[5], m[10]) = (scale[0], scale[1], scale[2]);
    turned(&m, scaled(r.turn, DEGREE), r.place)
}

/// 9224b0: a vector times a number.
fn scaled(v: [f32; 3], by: f32) -> [f32; 3] {
    v.map(|x| (f64::from(x) * f64::from(by)) as f32)
}

/// RcMat4fSetScaleVec3f (7e9a30): `m` turned about Y, X and Z by the angles (4096 a turn), then moved.
pub(crate) fn turned(m: &Mat, angles: [f32; 3], by: [f32; 3]) -> Mat {
    let mut m = turn(m, b'y', angles[1]);
    m = turn(&m, b'x', angles[0]);
    m = turn(&m, b'z', angles[2]);
    for k in 0..3 {
        m[12 + k] = (f64::from(by[k]) + f64::from(m[12 + k])) as f32;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 38 frames against the original run offline (re/tools/emu/ship_spray.py): every effect's flags, bind, state,
    /// mode and stick, hashed frame on frame.
    #[test]
    fn frames_match_the_original() {
        let mut table = vec![0u8; 0x40 + 0x20 + 9 * 0x50 + 0x50];
        table[..4].copy_from_slice(b"MAP1");
        table[0x38..0x3c].copy_from_slice(&0x40u32.to_le_bytes());
        table[0x44..0x46].copy_from_slice(&9u16.to_le_bytes());
        for i in 0..9u16 {
            let at = 0x40 + 0x64 + 0x50 * usize::from(i);
            table[at..at + 2].copy_from_slice(&(i + 1).to_le_bytes());
        }
        let mut fx = MapEffects::from_map_package(&table);
        for e in &mut fx.0 {
            e.state = MapEffects::RESET;
            e.flags = 0x13;
        }
        let element: Mat =
            [0.5, 0.1, 0.0, 0.0, 0.0, 0.7, 0.2, 0.0, 0.3, 0.0, 0.9, 0.0, 714.02, -20.0, 467.1, 1.0];
        let frames = [(0.0, [0.0; 3], None, 1), (-0.2, [1.5, 2.25, -3.0], Some(1.2), 33)]
            .into_iter()
            .chain([(-0.1, [0.0; 3], Some(-2.9), 2), (0.31, [4.0, 5.0, 6.0], Some(3.0), 2)]);
        let want = [
            (0, 0xce988b63bb735b8e),
            (1, 0x52b6c61c4decfc6e),
            (10, 0x8980a9b77d8c11e0),
            (33, 0x1000fa002f433ba7),
            (35, 0x7850571bea5c1e97),
            (37, 0xfbe3bd02571e838),
        ];
        let (mut hash, mut n) = (0xcbf2_9ce4_8422_2325u64, 0);
        let mut sides = None;
        for (lean, place, facing, count) in frames {
            for _ in 0..count {
                if n == 0 {
                    assert!(bind(&mut fx));
                } else {
                    let fin = facing.map(|f| (element, wrapped(f)));
                    sides = run(&mut fx, sides, Some(([0.0, 0.0, lean], place)), fin);
                }
                for e in &fx.0 {
                    let stick = e.stick.map(|v| if v == 0.0 { 0 } else { v.to_bits() });
                    for v in [e.flags, e.bind_target, e.state, u32::from(e.mode)].into_iter().chain(stick) {
                        hash = (hash ^ u64::from(v)).wrapping_mul(0x100_0000_01b3);
                    }
                }
                if let Some(w) = want.iter().find(|w| w.0 == n) {
                    assert_eq!(hash, w.1, "frame {n}");
                }
                n += 1;
            }
        }
    }
}
