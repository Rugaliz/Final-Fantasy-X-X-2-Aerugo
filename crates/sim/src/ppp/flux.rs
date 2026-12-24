//! 0341 (mtgz0200, before the battle with Seymour Flux; overlay 1007ce28: set-up 10001170, run 10001370, draw
//! 100014d0): six parts about the bodies of actors 7 and 0x14, in four stages by the event bits (the highest one set of
//! 4 to 1). In the third some of a part's particles are led to the middle of actor 0x14's elements 0x13 and 0x23. Its
//! fiftieth frame of the last stage ends the effect. Decompile: work/decomp/magic0341.

use super::Part;
use super::bit_parts::place_frame;
use super::driver::{Effect, Host, Signals};
use crate::chr::elements::{Mat, apply4};

/// The parts, by their record in the file's group.
const CLOUD: usize = 0;
const GATHERED: usize = 1;
const AT_FEET: usize = 2;
const ABOVE: usize = 3;
const FLARE: usize = 4;
const DRAWN: usize = 5;
/// Their places (words) and sizes.
const PLACES: [[u32; 3]; 6] =
    [[0xc273_8103, 0xc121_a210, 0xc261_e0ee], [0; 3], [0; 3], [0; 3], [0; 3], [0; 3]];
const SIZES: [u32; 6] = [0x3d95_8106, 0x3df9_da16, 0x3cf5_c28f, 0x3cf5_c28f, 0x3d1b_a5e3, 0x3ee6_6666];
/// How far the parts are from the elements they follow (the file's vectors): off actor 7's element 0x23, and off the
/// middle of actor 0x14's two.
const ABOVE_FROM: u32 = 0x1007_ce20;
const DRAWN_FROM: u32 = 0x1007_d460;
const GATHERED_FROM: u32 = 0x1007_d470;
const FLARE_FROM: u32 = 0x1007_d480;
const FIRST_ACTOR: i32 = 7;
const SECOND_ACTOR: i32 = 0x14;
const CORE: i32 = 0x23;
const OTHER: i32 = 0x13;
/// The frames of the second stage its parts start stepping at, and those of the last until it is over.
const FEET_FROM: i32 = 0x14;
const FLARE_AT: i32 = 0x46;
const ABOVE_AT: i32 = 0x50;
const OVER_AT: i32 = 0x32;
/// The particles the hook leads: those of this kind (their program's +0xe), and where it writes.
const LED: u8 = 2;
const LED_TO: u32 = 0xa0;

/// Its state: the parts, which run, each stage's frames and whether it has started.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Flux {
    parts: [Part; 6],
    running: [bool; 6],
    frames: [i32; 4],
    started: [bool; 4],
}

impl Effect {
    fn flux_element(&self, h: &Host, actor: i32, element: i32) -> [f32; 3] {
        match h.bodies.actor_body(actor).and_then(|w| h.bodies.body_element_matrix(w, element)) {
            Some(m) => [m[12], m[13], m[14]],
            None => {
                log::error!("GAP: effect 341: actor {actor:#x}'s element {element:#x} has no place");
                [0.0; 3]
            }
        }
    }

    fn flux_start(&mut self, f: &mut Flux, h: &mut Host, k: usize) {
        let mut part = self.event_part(h, k as u32);
        let s = f32::from_bits(SIZES[k]);
        let [x, y, z] = PLACES[k].map(f32::from_bits);
        part.place = [x, y, z, 1.0, 0.0, 0.0, 0.0, f32::from_bits(1), s, s, s, 1.0];
        f.parts[k] = part;
        f.running[k] = true;
    }

    fn flux_step(&mut self, f: &mut Flux, h: &mut Host, k: usize) {
        if f.running[k] {
            let mut part = f.parts[k];
            let frame = place_frame(&part.place);
            let done = self.event_part_step(h, &mut part, frame);
            f.parts[k] = part;
            f.running[k] = !done;
        }
    }

    /// Part `k` where actor 7's element 0x23 is, and the file's vector `from` on.
    fn flux_follow(&self, f: &mut Flux, h: &Host, k: usize, from: u32) {
        let at = self.flux_element(h, FIRST_ACTOR, CORE);
        for (c, v) in at.into_iter().enumerate() {
            f.parts[k].place[c] = self.space.f32(from + 4 * c as u32) + v;
        }
    }

    /// The middle of actor 0x14's two elements.
    fn flux_middle(&self, h: &Host) -> [f32; 3] {
        let (a, b) = (self.flux_element(h, SECOND_ACTOR, OTHER), self.flux_element(h, SECOND_ACTOR, CORE));
        std::array::from_fn(|c| (a[c] + b[c]) * 0.5)
    }

    /// 0x280 (716710) with 10001400 for the particles of kind 2: where the middle is as part `k` sees it.
    fn flux_lead(&mut self, f: &Flux, h: &Host, k: usize) {
        let part = &f.parts[k];
        let to = apply4(&seen_from(&part.place), {
            let [x, y, z] = self.flux_middle(h);
            [x, y, z, 1.0]
        });
        let mut o = part.objects;
        while o != 0 {
            let (next, program) = (self.space.u32(o), self.space.u32(o + 8));
            if self.space.u8(program + 0xe) == LED {
                for (c, v) in to.into_iter().enumerate() {
                    self.space.set_f32(o + LED_TO + 4 * c as u32, v);
                }
            }
            o = next;
        }
    }

    /// The draw (100014d0).
    pub(super) fn flux_draw(&mut self, f: &mut Flux, h: &mut Host) -> Signals {
        let mut s = Signals::default();
        if !self.ready {
            return s;
        }
        self.render.clear();
        *h.paused = !h.ticking;
        let bits = h.event_bits;
        if let Some(stage) = (0..4).rev().find(|n| bits & (2 << n) != 0) {
            let frame = f.frames[stage];
            let first = frame == 0 && !std::mem::replace(&mut f.started[stage], true);
            match stage {
                0 => {
                    if first {
                        self.flux_start(f, h, CLOUD);
                    }
                    self.flux_step(f, h, CLOUD);
                }
                1 => {
                    if first {
                        self.flux_start(f, h, AT_FEET);
                        if let Some(at) =
                            h.bodies.actor_body(FIRST_ACTOR).and_then(|w| h.bodies.body_position(w))
                        {
                            f.parts[AT_FEET].place[0..3].copy_from_slice(&at);
                        }
                        self.flux_start(f, h, ABOVE);
                        self.flux_start(f, h, FLARE);
                    }
                    if FEET_FROM <= frame {
                        self.flux_step(f, h, AT_FEET);
                    }
                    if FLARE_AT <= frame {
                        self.flux_follow(f, h, FLARE, FLARE_FROM);
                        self.flux_step(f, h, FLARE);
                    }
                    if ABOVE_AT <= frame {
                        self.flux_follow(f, h, ABOVE, ABOVE_FROM);
                        self.flux_step(f, h, ABOVE);
                    }
                    self.flux_step(f, h, CLOUD);
                }
                2 => {
                    if first {
                        self.flux_start(f, h, DRAWN);
                    }
                    self.flux_follow(f, h, ABOVE, ABOVE_FROM);
                    self.flux_follow(f, h, DRAWN, DRAWN_FROM);
                    self.flux_lead(f, h, DRAWN);
                    for k in [DRAWN, ABOVE, AT_FEET] {
                        self.flux_step(f, h, k);
                    }
                }
                _ => {
                    if first {
                        self.flux_start(f, h, GATHERED);
                    }
                    let at = self.flux_middle(h);
                    for (c, v) in at.into_iter().enumerate() {
                        f.parts[GATHERED].place[c] = self.space.f32(GATHERED_FROM + 4 * c as u32) + v;
                    }
                    self.flux_step(f, h, GATHERED);
                    self.flux_step(f, h, ABOVE);
                }
            }
            if h.ticking {
                f.frames[stage] += 1;
            }
        }
        s.done = f.frames[3] == OVER_AT;
        s
    }
}

/// What a part's place block undoes: its turn back (by the fourth of its angles, 1, as the file has it: the turn about Y is
/// the second), each row by its size, its place away.
fn seen_from(place: &[f32; 12]) -> Mat {
    let mut m = super::ego::turn(0, [0, place[7].to_bits().wrapping_neg(), 0]).unwrap_or_default();
    for c in 0..3 {
        let k = 1.0 / place[8 + c];
        for v in &mut m[4 * c..4 * c + 3] {
            *v *= k;
        }
        m[12 + c] = -(place[c] * k);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads_with_its_six_parts() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0341.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(341, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for k in 0..6 {
            assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + 4 * k), 0, "record {k}");
        }
    }

    #[test]
    fn a_part_sees_its_own_place_at_its_origin() {
        let at = [3.0, -4.0, 5.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 1.0];
        let seen = apply4(&seen_from(&at), [4.0, -4.0, 5.0, 1.0]);
        assert_eq!(seen, [2.0, 0.0, 0.0, 1.0]);
    }
}
