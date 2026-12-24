//! 0519 (sins0600, before the last battle with him; overlay 102066d8: set-up 10002b30, run 10002d60, draw 10004020):
//! Jecht becomes Braska's Final Aeon. The event bits, the highest one set of 7 to 0, count eight clocks; at set counts of
//! theirs parts start about the two bodies, stop and show again. From the fourth clock's start to the fifth bit the picture
//! is the effect's own: every body hidden, the scene's sky and lights off, the background black, its own camera along a
//! curve. A white flash and a radial blur go over it. Decompile: work/decomp/magic0519.

use super::Part;
use super::bit_parts::place_frame;
use super::driver::{Effect, Host, Signals};
use super::event_effects_bsil::place_block;
use crate::chr::elements::{IDENTITY, apply4, mul};

/// The clocks (102a8c6c, 8c58, 7830, 8c50, 8c48, 8c54, 8c40, 8c3c): −1 until their bit counts them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clock {
    Opening,
    Breaking,
    Swap,
    Away,
    Back,
    Rising,
    Burning,
    Last,
}

/// The clocks each event bit (0 to 7) counts.
const COUNTS: [&[Clock]; 8] = [
    &[Clock::Opening],
    &[Clock::Opening, Clock::Breaking],
    &[Clock::Swap],
    &[Clock::Away],
    &[Clock::Back, Clock::Away],
    &[Clock::Rising],
    &[Clock::Burning],
    &[Clock::Last],
];

/// How a part is placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Hold {
    /// At its offset from an element of its body, or from the middle of two; with no element, at its offset.
    #[default]
    Place,
    /// In the element's own matrix.
    Bone,
    /// In front of the camera.
    Camera,
}

/// A part to start: how it is held, its body's elements (−1 none), its offset (words), its record in the file's group,
/// its turn and its size (a word).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Piece {
    hold: Hold,
    elements: [i32; 2],
    offset: [u32; 3],
    record: u32,
    turn: [i32; 3],
    size: u32,
}

const fn piece(elements: [i32; 2], offset: [u32; 3], record: u32, size: u32) -> Piece {
    Piece { hold: Hold::Place, elements, offset, record, turn: [0; 3], size }
}

/// The parts, by the count of their clock, with their place in the table (Jecht's from 0, the aeon's from 12).
const TENTH: u32 = 0x3dcc_cccd;
const CRACKS: (usize, Piece) = (0, piece([-1, -1], [0x3da5_8c4c, 0, 0xc252_5004], 0, 0x3d54_fdf4));
const LIGHT: (usize, Piece) = (1, piece([-1, -1], [0xbf67_677f, 0, 0xc25b_021e], 1, 0x3d23_d70a));
const HANDS: (usize, Piece) =
    (2, piece([0x44, 0x45], [0xbf7f_ffef, 0xbf80_0000, 0xbfe6_6666], 2, 0x3cac_0831));
const SHELL: (usize, Piece) =
    (0, Piece { hold: Hold::Bone, ..piece([0x20, -1], [0x4180_0000, 0, 0], 4, TENTH) });
const BURST: (usize, Piece) = (1, piece([-1, -1], [0xbf51_b4dd, 0xc18f_32f9, 0xc258_b685], 3, 0x3cfd_f3b6));
const CORE: (usize, Piece) = (2, piece([0x20, -1], [0x3dcc_c038, 0xbf4c_cccd, 0x3fd9_9991], 12, 0x3be5_6042));
const BEFORE_CAMERA: (usize, Piece) = (
    2,
    Piece {
        hold: Hold::Camera,
        turn: [-0x2400, 0, 0],
        ..piece([-1, -1], [0x3d44_6306, 0x402b_222d, 0x411a_2662], 13, 0x3ba3_d70a)
    },
);
const AWAY: (usize, Piece) = (0, piece([-1, -1], [0; 3], 5, TENTH));
const RISING: [(usize, Piece); 2] =
    [(12, piece([0x2a, -1], [0; 3], 6, TENTH)), (13, piece([0x2e, -1], [0; 3], 6, TENTH))];
const FLOOR: (usize, Piece) = (14, piece([-1, -1], [0x3e4c_cccd, 0xbecc_cccd, 0x40c9_998d], 11, TENTH));
const BURNING: [(usize, Piece); 6] = [
    (15, piece([0x22, -1], [0x4139_996d, 0xc153_32e7, 0xc0f9_9976], 10, 0x3e0a_3d71)),
    (16, piece([0x43, -1], [0xc0ec_ccbe, 0xc0fc_ccbe, 0xc0f9_998b], 10, 0x3e4c_cc47)),
    (17, piece([0x1e, -1], [0xbf99_999a, 0x410e_663b, 0xc0df_fe93], 10, 0x3e0b_4352)),
    (18, piece([0x3f, -1], [0x404c_ccc0, 0x419f_32df, 0xbf8c_ccb4], 10, 0x3e59_1601)),
    (
        19,
        Piece {
            turn: [0, -0xa00, 0],
            ..piece([0x1e, -1], [0xc0dc_cc77, 0xc11e_6621, 0xc119_9961], 9, 0x3de7_6c05)
        },
    ),
    (
        20,
        Piece {
            turn: [0, -0x2400, 0],
            ..piece([0x3f, -1], [0x4101_9992, 0xbfa6_6656, 0xc0b6_662c], 9, 0x3def_9db2)
        },
    ),
];
const LAST: [(usize, Piece); 2] =
    [(21, piece([0x4c, -1], [0; 3], 6, TENTH)), (22, piece([0x4f, -1], [0; 3], 6, TENTH))];

const PARTS: usize = 24;
/// The parts of the table's first half are Jecht's, the rest the aeon's (looked up on the rising clock's 10).
const HALF: usize = 12;
const JECHT: u32 = 0x20ee;
const FINAL_AEON: u32 = 0x1084;
/// The display flags the effect's own picture is without.
const SCENE_FLAGS: [u32; 3] = [1, 4, 0x10];
/// The palette and page ranges put up from the file's second set.
const RANGES: [(u16, i16); 3] = [(0, 0x13), (0x14, 0x27), (0x28, 0x31)];
/// The work buffer's particle memory (pppInitEnv).
const PARTICLES: u32 = 0x8_0000;

/// The camera's curves (its places, then where it looks): the first cut's over its frames, then the second's one place.
const EYE: [(u32, i32); 2] = [(0x1020_6fe0, 4), (0x1020_66cc, 1)];
const LOOK: [(u32, i32); 2] = [(0x1020_669c, 4), (0x1020_7010, 1)];
const CUT: [i32; 2] = [0x82, 0x3e8];
const SCREEN_DISTANCE: f32 = 1024.0;

/// One side of the camera on its way (10001c70): how far along its places, a frame's step, the frames left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Way {
    at: f32,
    step: f32,
    left: i32,
    runs: bool,
    place: [f32; 3],
}

/// The effect's own camera: its handle, the frames since it started, the cut, the eye's way and the look's.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Cuts {
    handle: u32,
    frame: i32,
    cut: usize,
    ways: [Way; 2],
}

/// Its state.
#[derive(Debug, Clone, PartialEq)]
pub struct FinalAeon {
    clocks: [i32; 8],
    parts: [Part; PARTS],
    pieces: [Option<Piece>; PARTS],
    running: [bool; PARTS],
    /// Jecht's body and the aeon's (0 none).
    bodies: [u32; 2],
    set_up: bool,
    cuts: Option<Cuts>,
    back: [i32; 4],
}

impl Default for FinalAeon {
    fn default() -> Self {
        FinalAeon {
            clocks: [-1; 8],
            parts: [Part::default(); PARTS],
            pieces: [None; PARTS],
            running: [false; PARTS],
            bodies: [0; 2],
            set_up: false,
            cuts: None,
            back: [0; 4],
        }
    }
}

/// 10001130: a number at `x` between those of `at` (`n` of them), eased toward the middle of its neighbours.
fn between(x: f32, n: i32, at: impl Fn(i32) -> f32) -> f32 {
    let i = x as i32;
    let mut a = at(i);
    let mut b = if i == n - 1 { a } else { at(i + 1) };
    let along = x - i as f32;
    if along < 0.5 {
        if i != 0 {
            a += ((at(i - 1) + b) * 0.5 - a) / (1.51 / (0.5 - along));
        }
    } else {
        let next = if i < n - 2 { i + 2 } else { n - 1 };
        b += ((at(next) + a) * 0.5 - b) / (1.51 / (along - f32::from_bits(0x3eff_ffde)));
    }
    if along == 0.0 { a } else { (b - a) / (1.0 / along) + a }
}

impl Cuts {
    /// 10002320: the cut's ways from now to its last frame.
    fn start(&mut self) {
        let frames = CUT[self.cut] - self.frame;
        for (w, n) in self.ways.iter_mut().zip([EYE[self.cut].1, LOOK[self.cut].1]) {
            (w.at, w.left, w.runs) = (0.0, frames, true);
            w.step = 1.0 / (frames as f32 / n as f32);
        }
    }
}

impl Effect {
    /// Ch_ElemGetMatrix (0x3b0) of a body by its handle.
    fn aeon_element(&self, h: &Host, handle: u32, element: i32) -> Option<crate::chr::elements::Mat> {
        let m = h
            .api
            .as_deref()
            .and_then(|api| Some(mul(&api.chr_root(handle)?, &api.element_base(handle, element as u32)?)));
        if m.is_none() {
            log::error!("GAP: effect 519: body {handle}'s element {element:#x} has no place");
        }
        m
    }

    fn aeon_part(&mut self, o: &mut FinalAeon, h: &mut Host, (k, p): (usize, Piece)) {
        let mut part = self.event_part(h, p.record);
        part.place = place_block(p.offset.map(f32::from_bits), p.turn, f32::from_bits(p.size));
        o.parts[k] = part;
        o.pieces[k] = Some(p);
        o.running[k] = true;
    }

    /// 10002cf0: no part runs, the particle memory anew.
    fn aeon_clear(&mut self, o: &mut FinalAeon) {
        o.running = [false; PARTS];
        self.env.pool = super::Pool::init(&mut self.space, self.layout.work, PARTICLES);
    }

    fn aeon_textures(&mut self, h: &mut Host, (first, last): (u16, i16)) {
        if let Some(m) = h.et.as_deref_mut() {
            crate::et::ops::texture_variant(&mut m.texture_variant, self.magic, first, last);
        }
    }

    /// The scene as it was (or away): its flags, its background, its bodies.
    fn aeon_scene(&mut self, h: &mut Host, back: Option<[i32; 4]>) {
        let Some(api) = h.api.as_deref_mut() else { return };
        for f in SCENE_FLAGS {
            if back.is_some() {
                api.display_set(f);
            } else {
                api.display_clear(f);
            }
        }
        api.set_back_colour(back.unwrap_or_default());
    }

    /// The run (10002d60).
    pub(super) fn aeon_run(&mut self, o: &mut FinalAeon, h: &mut Host) -> Signals {
        let mut s = Signals::default();
        if !std::mem::replace(&mut o.set_up, true)
            && let Some(api) = h.api.as_deref_mut()
        {
            // 10002b30.
            o.bodies[0] = api.body_of_model(JECHT);
            api.effect_cameras_end();
        }
        if h.ticking {
            if let Some(bit) = (0..8).rev().find(|b| h.event_bits & 1 << b != 0) {
                for &c in COUNTS[bit] {
                    o.clocks[c as usize] += 1;
                }
                if bit == 5
                    && o.clocks[Clock::Rising as usize] == 10
                    && let Some(api) = h.api.as_deref_mut()
                {
                    o.bodies[1] = api.body_of_model(FINAL_AEON);
                }
            }
            s.done = self.aeon_events(o, h);
            if let Some(c) = o.cuts.as_mut() {
                // 100025b0.
                let was = c.frame;
                c.frame += 1;
                if was == CUT[c.cut] && c.cut + 1 < CUT.len() {
                    c.cut += 1;
                    c.start();
                }
            }
        }
        self.aeon_camera(o, h);
        s
    }

    /// What starts and stops at this frame's counts; whether the effect is over.
    fn aeon_events(&mut self, o: &mut FinalAeon, h: &mut Host) -> bool {
        let at = |o: &FinalAeon, c: Clock| o.clocks[c as usize];
        match at(o, Clock::Opening) {
            100 => self.aeon_part(o, h, CRACKS),
            0x87 => self.aeon_part(o, h, LIGHT),
            0x8a => self.aeon_part(o, h, HANDS),
            0x122 => {
                self.aeon_clear(o);
                self.aeon_part(o, h, SHELL);
                self.aeon_part(o, h, BURST);
            }
            _ if at(o, Clock::Breaking) == 0x290 => self.aeon_part(o, h, CORE),
            _ => {}
        }
        let breaking = at(o, Clock::Breaking);
        if breaking == 0x2e1 {
            if o.running[CORE.0] {
                let mut part = o.parts[CORE.0];
                self.event_part_free(h, &mut part);
                o.parts[CORE.0] = part;
            }
            self.aeon_part(o, h, BEFORE_CAMERA);
        }
        match breaking {
            0x106 | 0x14d | 0x20f | 0x2e1 => {
                o.running[SHELL.0] = false;
                return false;
            }
            0x122 | 0x1a4 | 0x23f => {
                o.running[SHELL.0] = true;
                return false;
            }
            _ => {}
        }
        if at(o, Clock::Swap) == 0 {
            self.aeon_clear(o);
            self.aeon_textures(h, RANGES[0]);
        } else if at(o, Clock::Swap) == 0x1e {
            self.aeon_textures(h, RANGES[1]);
        } else if at(o, Clock::Away) == 0 {
            if let Some(api) = h.api.as_deref_mut() {
                for b in api.model_bodies() {
                    api.hide_effect(b, true);
                }
                o.back = api.back_colour();
            }
            self.aeon_scene(h, None);
            self.aeon_clear(o);
            let mut cuts = Cuts::default();
            if let Some(api) = h.api.as_deref_mut() {
                cuts.handle = api.camera_get(8, 0, 7);
            }
            cuts.start();
            o.cuts = Some(cuts);
            self.aeon_part(o, h, AWAY);
        } else if at(o, Clock::Back) == 0 {
            self.aeon_clear(o);
            o.cuts = None;
            if let Some(api) = h.api.as_deref_mut() {
                api.effect_cameras_end();
                for b in api.model_bodies() {
                    api.hide_effect(b, false);
                }
            }
            self.aeon_scene(h, Some(o.back));
        } else if at(o, Clock::Rising) == 0 {
            self.aeon_textures(h, RANGES[2]);
        } else if at(o, Clock::Rising) == 200 {
            RISING.into_iter().for_each(|p| self.aeon_part(o, h, p));
        } else if at(o, Clock::Burning) == 0 {
            self.aeon_part(o, h, FLOOR);
        } else if at(o, Clock::Burning) == 100 {
            BURNING.into_iter().for_each(|p| self.aeon_part(o, h, p));
        } else if at(o, Clock::Last) == 0 {
            LAST.into_iter().for_each(|p| self.aeon_part(o, h, p));
        } else if at(o, Clock::Last) == 300 {
            self.aeon_scene(h, Some(o.back));
            return true;
        }
        false
    }

    /// 10001690: the effect's camera along its curves, turned a quarter turn about Y (100022b0), 1024 from its screen.
    fn aeon_camera(&mut self, o: &mut FinalAeon, h: &mut Host) {
        let Some(c) = o.cuts.as_mut() else { return };
        for (k, curve) in [EYE[c.cut], LOOK[c.cut]].into_iter().enumerate() {
            let w = &mut c.ways[k];
            if h.ticking && w.runs {
                w.left -= 1;
                let number = |i: i32, axis: u32| self.space.f32(curve.0 + 12 * i as u32 + 4 * axis);
                if w.left == 0 {
                    w.place = std::array::from_fn(|a| number(curve.1 - 1, a as u32));
                    w.runs = false;
                } else {
                    w.at += w.step;
                    w.place = std::array::from_fn(|a| between(w.at, curve.1, |i| number(i, a as u32)));
                }
            }
        }
        let turn = super::ego::turn(0, [0, 0xc000, 0]).unwrap_or(IDENTITY);
        let [eye, look] = c.ways.map(|w| apply4(&turn, [w.place[0], w.place[1], w.place[2], 1.0]));
        if let Some(api) = h.api.as_deref_mut() {
            api.camera_set_vec(c.handle, 1, eye);
            api.camera_set_vec(c.handle, 0, look);
            api.camera_set_roll(c.handle, 0.0);
            api.camera_set_distance(c.handle, SCREEN_DISTANCE);
        }
    }

    /// The draw (10004020): the parts, then the flash or the blur.
    pub(super) fn aeon_draw(&mut self, o: &mut FinalAeon, h: &mut Host) -> Signals {
        if !self.ready {
            return Signals::default();
        }
        self.render.clear();
        *h.paused = !h.ticking;
        for k in 0..PARTS {
            if o.running[k]
                && let Some(p) = o.pieces[k]
            {
                self.aeon_step(o, h, k, p);
            }
        }
        // 100026b0: white, up over 5 frames and gone after 15 more.
        let flash = o.clocks[Clock::Opening as usize] - 0x11e;
        let away = o.clocks[Clock::Away as usize] - 0xa0;
        if (0..0x1e).contains(&flash) {
            if (1..0x13).contains(&flash) {
                let a = if flash < 5 { flash * 0x80 / 4 } else { (0x13 - flash) * 0x80 / 0xf };
                if let Some(m) = h.et.as_deref_mut() {
                    let blend = super::programs::blend_state(0x48);
                    m.screen_fade([1.0, 1.0, 1.0, (a & 0xff) as f32 * 0.007_812_5], blend);
                }
            }
        } else if (0..0x50).contains(&away) {
            // 10002600: the radial blur, in and out over 40 frames each.
            let a = if away < 0x28 { away } else { 0x50 - away } * 0x70 / 0x28;
            if 0 < a
                && let Some(m) = h.et.as_deref_mut()
            {
                m.blur_effect(0);
                m.blur_params(
                    [1.0, 1.0, 1.0, a as f32 * 0.007_812_5],
                    [f32::from_bits(0x3f81_0000), f32::from_bits(0x3f81_3b14)],
                    [0.5, 0.5, 0.0, 0.0],
                );
            }
        }
        Signals::default()
    }

    /// 100027a0: a part placed as it is held, and stepped.
    fn aeon_step(&mut self, o: &mut FinalAeon, h: &mut Host, k: usize, p: Piece) {
        let body = o.bodies[k / HALF];
        let offset = p.offset.map(f32::from_bits);
        let mut part = o.parts[k];
        let done = match p.hold {
            Hold::Place => {
                let mut at = [0.0; 3];
                if p.elements[0] != -1 {
                    let Some(m) = self.aeon_element(h, body, p.elements[0]) else { return };
                    at = [m[12], m[13], m[14]];
                    if p.elements[1] != -1 {
                        let Some(m) = self.aeon_element(h, body, p.elements[1]) else { return };
                        at = std::array::from_fn(|c| (at[c] + m[12 + c]) * 0.5);
                    }
                }
                for c in 0..3 {
                    part.place[c] = offset[c] + at[c];
                }
                part.place[3] = 1.0;
                let frame = place_frame(&part.place);
                self.event_part_step(h, &mut part, frame)
            }
            Hold::Bone => {
                let Some(mut m) = self.aeon_element(h, body, p.elements[0]) else { return };
                let size = part.place[8] * 1000.0;
                m[..12].iter_mut().for_each(|v| *v *= size);
                let at = apply4(&m, [offset[0], offset[1], offset[2], 1.0]);
                m[12..16].copy_from_slice(&[at[0], at[1], at[2], 1.0]);
                self.event_part_step(h, &mut part, m)
            }
            Hold::Camera => {
                part.place[..3].copy_from_slice(&offset);
                part.place[3] = 1.0;
                self.event_part_before_camera(h, &mut part)
            }
        };
        o.parts[k] = part;
        o.running[k] &= !done;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads_with_its_fourteen_parts() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0519.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(519, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for k in 0..14 {
            assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + 4 * k), 0, "record {k}");
        }
        // The camera's first and last places.
        assert_eq!(e.space.f32(EYE[0].0), f32::from_bits(0x42c4_0ffa));
        assert_eq!(e.space.f32(LOOK[1].0 + 8), -212.0);
    }

    #[test]
    fn a_curve_goes_through_its_places() {
        let v = [1.0, 5.0, 2.0, 7.0];
        for (i, want) in v.into_iter().enumerate().skip(1) {
            let got = between(i as f32, 4, |k| v[k as usize]);
            // (At a place itself it is eased a third of the way to its neighbours' middle.)
            let next = v.get(i + 1).copied().unwrap_or(want);
            let eased = want + ((v[i - 1] + next) * 0.5 - want) / (1.51 / 0.5);
            assert!((got - eased).abs() < 1e-5, "{i}: {got} {eased}");
        }
        assert_eq!(between(0.0, 4, |k| v[k as usize]), 1.0);
        assert_eq!(between(0.7, 1, |_| 3.0), 3.0);
    }

    #[test]
    fn the_first_cut_ends_on_its_last_place() {
        let mut c = Cuts::default();
        c.start();
        assert_eq!((c.ways[0].left, c.ways[0].step), (0x82, 1.0 / (130.0 / 4.0)));
        (c.frame, c.cut) = (0x83, 1);
        c.start();
        assert_eq!(c.ways[1].left, 869);
    }
}
