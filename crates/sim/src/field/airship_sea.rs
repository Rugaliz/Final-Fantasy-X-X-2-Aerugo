//! The sea below the airship (rcbgFPm565, 922f50..923230): maps 0x235 and 0x236 (ssbt00, ssbt01) have a background
//! object that keeps the sea of model tiles, its two sprays and the map's object 10 on the matrix special battles 2
//! and 3 give it (Yn_SeaSetMatrix: Sin's element). Trace: re/spec/special-battles.md.

use super::FieldState;
use super::map_fx::{self, MapEffects};
use super::ship_spray::{background_label, id_on};
use crate::chr::elements::{IDENTITY, Mat, mul};
use crate::ppp::programs::set_matrix;

/// The maps' numbers (the save image's +4, or the battle's area).
const MAPS: [u16; 2] = [0x235, 0x236];
/// The table's effects (c5e6b0): each at the origin, unturned and unscaled, on from the start.
const EFFECTS: [i32; 3] = [0x5a, 0x5b, 0x5c];
/// The map object that goes with the sea.
const OBJECT: usize = 10;

/// The background object while its map is loaded.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum AirshipSea {
    /// The map's load has not made its object yet.
    #[default]
    New,
    /// Another map's: none.
    None,
    /// The effects are still to be bound.
    Made,
    Running,
}

/// The background's step (91a8c0): the object made once after the map's load, then its frame.
pub fn frame(g: &mut FieldState, image: &[u8]) {
    if g.airship_sea == AirshipSea::New {
        let here = background_label(g, image).is_some_and(|n| MAPS.contains(&n));
        g.airship_sea = if here { AirshipSea::Made } else { AirshipSea::None };
    }
    match g.airship_sea {
        AirshipSea::Made if bind(&mut g.map_effects) => g.airship_sea = AirshipSea::Running,
        AirshipSea::Running => run(g),
        _ => {}
    }
}

/// 9223b0 with the table's kind 5: the stick alone places the effect. Stops at an effect the map does not have.
fn bind(fx: &mut MapEffects) -> bool {
    let mut any = false;
    for id in EFFECTS {
        let Some(e) = fx.first(id) else { return any };
        // (pppFpResetStick, then the binding's own.)
        e.flags = e.flags & !0xf | 0x100 | 0x60;
        (e.bind_target, e.bind_element) = (0, 0);
        e.stick = IDENTITY;
        id_on(fx, id);
        any = true;
    }
    any
}

/// rcbgFPm565Proc010 (922fe0): once the sea has both its objects.
fn run(g: &mut FieldState) {
    let sea = g.sea_matrix;
    if !map_fx::give_sea_matrix(g, &sea) {
        return;
    }
    for id in EFFECTS {
        if let Some(e) = g.map_effects.first(id) {
            e.stick = mul(&sea, &own_frame(&e.part.place));
        }
    }
    let mut turn = sea;
    turn[12..15].fill(0.0);
    g.keyframes.give_matrix(OBJECT, turn);
}

/// pppSetMatrix (717410): an effect's own place (+0x40), turn (+0x50, about X, Y and Z) and scale (+0x60).
fn own_frame(place: &[f32; 12]) -> Mat {
    let mut m = set_matrix(0, std::array::from_fn(|k| place[4 + k].to_bits()));
    for row in 0..3 {
        for v in &mut m[row * 4..row * 4 + 3] {
            *v *= place[8 + row];
        }
    }
    m[12..15].copy_from_slice(&place[..3]);
    m
}
