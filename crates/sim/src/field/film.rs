//! The remaster's film mode (8223a0, each frame of the main loop). On seven events a pre-rendered layer is the
//! PS2 picture's film grain. While that layer is shown the remaster hides it, loads five textures of its own and
//! draws them over the picture through the menu's quad bridge (63df70): a noise sheet at a new place each
//! frame, a tint, a vignette, and three dirt specks every third frame. The overlay fades with the screen's
//! fades (the channels keep its ratio: [`super::screen_fx::FilmFade`]).

use super::FieldState;
use crate::ui2d::{Corner, Fill, Image, UiCommand};

const FOLDER: &str = "ffx_data/gamedata/ps3data/map/dream/fp/tex/d3d11";
/// The dirt specks' textures, in the order they are thrown.
const DIRT: [&str; 3] = ["dirt01", "dirt02", "dirt03"];
/// The overlay's alphas (63df70's word 0x5ac81e6e, low byte first): the dirt, the noise, the vignette, the
/// tint.
const ALPHAS: [u8; 4] = [0x6e, 0x1e, 0xc8, 0x5a];

fn texture(name: &str) -> Option<Image> {
    Some(Image::Asset(format!("{FOLDER}/{name}.dds.phyre")))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Film {
    /// The textures were asked for and have not come back yet.
    loading: bool,
    /// The textures' loads that came back ([12fb8f4]: all five are in at 5).
    pub loads: u8,
    /// The dirt's turn ([ccb46c]): specks are thrown on turn 0 of three.
    pub dirt_turn: u8,
    /// This frame's overlay. (63df70 also keeps its rectangles to redraw them under the pause, but the main
    /// loop returns before the film's frame while the pause is up: nothing is drawn then.)
    pub quads: Vec<UiCommand>,
}

/// One frame (8223a0): the film mode by the event's grain layers.
pub fn frame(g: &mut FieldState, story: u16) {
    g.globals.film.quads.clear();
    // The loads asked for come back from the loader's own thread in the original (666740 counts them); here
    // they are in by the frame after the one that asked.
    if std::mem::take(&mut g.globals.film.loading) {
        g.globals.film.loads = 5;
    }
    match g.scene {
        Some(0x86 | 0xa5 | 0xbf | 0xf9 | 0xfc) => one_layer(g, story, 0),
        Some(0x129) => two_layers(g, story, 3, 4),
        Some(0x187) => two_layers(g, story, 7, 8),
        _ => {
            if g.globals.screen.film.on {
                reset(g);
            }
        }
    }
}

/// 822580: the mode by one layer's first word (its low byte: the layer is there; bits 0 and 1: hidden).
fn one_layer(g: &mut FieldState, story: u16, layer: i32) {
    let flags = g.pre_bg.layer_flags(layer);
    if flags as u8 == 0 {
        return;
    }
    if flags & 3 == 0 {
        start(g);
        g.pre_bg.film_layer(layer, false);
        if g.globals.film.loads == 5 {
            overlay(g, story);
        }
    } else if g.globals.screen.film.on && g.globals.film.loads != 0 {
        reset(g);
        g.pre_bg.film_layer(layer, true);
    }
}

/// 822620: the same by two layers (on while either is there and shown).
fn two_layers(g: &mut FieldState, story: u16, a: i32, b: i32) {
    let (fa, fb) = (g.pre_bg.layer_flags(a), g.pre_bg.layer_flags(b));
    let off = |f: u32| f as u8 == 0 || f & 3 != 0;
    if !(off(fa) && off(fb)) {
        start(g);
        for (layer, f) in [(a, fa), (b, fb)] {
            if f as u8 != 0 {
                g.pre_bg.film_layer(layer, false);
            }
        }
        if g.globals.film.loads == 5 {
            overlay(g, story);
        }
    } else if (fa & 3 != 0 || fb & 3 != 0) && g.globals.screen.film.on && g.globals.film.loads != 0 {
        reset(g);
        for (layer, f) in [(a, fa), (b, fb)] {
            if f as u8 != 0 {
                g.pre_bg.film_layer(layer, true);
            }
        }
    }
}

/// The mode goes on: its textures are asked for (67c8c0).
fn start(g: &mut FieldState) {
    if !g.globals.screen.film.on {
        g.globals.screen.film.on = true;
        g.globals.film.loads = 0;
        g.globals.film.loading = true;
        log::trace!("film: the mode goes on (event {:#x})", g.scene.unwrap_or(0));
    }
}

/// 822410 (with the textures let go, 67ebc0): the mode and its fade back to their start.
fn reset(g: &mut FieldState) {
    g.globals.screen.film.reset();
    g.globals.film.loads = 0;
    g.globals.film.loading = false;
    log::trace!("film: the mode goes off");
}

/// 63df70: the overlay's quads, their alphas by the fade.
fn overlay(g: &mut FieldState, story: u16) {
    let fade = g.globals.screen.film;
    let mut alphas = ALPHAS;
    let kept_whole = g.scene == Some(0x86) && story == 0x38e && fade.mode == 0;
    if !kept_whole && (0..6).contains(&fade.mode) {
        if !fade.seen || fade.ratio == 1.0 {
            return;
        }
        for a in &mut alphas {
            *a = (f64::from(*a) * (1.0 - f64::from(fade.ratio))).round_ties_even() as u8;
        }
    }
    let [dirt, noise, vignette, tint] = alphas;
    let unit = |r: i32| (f64::from(r) / 32767.0) as f32;
    let (u, v) = (unit(g.crt_rand.rand()), unit(g.crt_rand.rand()));
    let whole = |u0: f32, v0: f32, u1: f32, v1: f32, rgba: [u8; 4]| {
        (Corner { x: 0.0, y: 0.0, u: u0, v: v0, rgba }, Corner { x: 512.0, y: 416.0, u: u1, v: v1, rgba })
    };
    let rect =
        |(a, b): (Corner, Corner), image: Option<Image>| UiCommand::Rect { a, b, image, fill: Fill::Columns };
    let sheets = [
        (whole(u, v, u + 1.875, v + 1.054_687_5, [0xbe, 0xbe, 0xbe, noise]), texture("noise")),
        (whole(0.0, 0.0, 1.0, 1.0, [0xba, 0x9e, 0x55, tint]), None),
        (whole(0.0, 0.0, 1.0, 1.0, [0x80, 0x80, 0x80, vignette]), texture("vignette")),
    ];
    g.globals.film.quads.extend(sheets.into_iter().map(|(c, image)| rect(c, image)));
    if g.globals.film.dirt_turn == 0 {
        g.globals.film.dirt_turn = 1;
        for name in DIRT {
            let x = (f64::from(g.crt_rand.rand()) * 512.0 / 32767.0) as f32;
            let y = (f64::from(g.crt_rand.rand()) * 416.0 / 32767.0) as f32;
            let rgba = [0x80, 0x80, 0x80, dirt];
            let speck = (
                Corner { x, y, u: 0.0, v: 0.0, rgba },
                Corner { x: x + 10.5, y: y + 10.5, u: 1.0, v: 1.0, rgba },
            );
            g.globals.film.quads.push(rect(speck, texture(name)));
        }
    } else {
        g.globals.film.dirt_turn += 1;
        if g.globals.film.dirt_turn == 3 {
            g.globals.film.dirt_turn = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alphas_of(f: &Film) -> Vec<u8> {
        f.quads
            .iter()
            .map(|q| match q {
                UiCommand::Rect { a, .. } => a.rgba[3],
                _ => 0,
            })
            .collect()
    }

    fn state_with_layer(flags: u32) -> FieldState {
        let mut g = FieldState { scene: Some(0xf9), ..FieldState::default() };
        g.pre_bg = super::super::pre_bg::PreBg::with_layer_flags(&[flags]);
        g
    }

    #[test]
    fn the_overlay_comes_once_the_textures_are_in_and_throws_dirt_every_third_frame() {
        let mut g = state_with_layer(0x10);
        frame(&mut g, 0);
        assert!(g.globals.screen.film.on && g.globals.film.quads.is_empty());
        assert!(g.pre_bg.remaster[0].hidden && !g.pre_bg.remaster[0].material_visible);
        frame(&mut g, 0);
        // The noise, the tint, the vignette, three specks.
        assert_eq!(alphas_of(&g.globals.film), [0x1e, 0x5a, 0xc8, 0x6e, 0x6e, 0x6e]);
        frame(&mut g, 0);
        assert_eq!(g.globals.film.quads.len(), 3);
        frame(&mut g, 0);
        assert_eq!(g.globals.film.quads.len(), 3);
        frame(&mut g, 0);
        assert_eq!(g.globals.film.quads.len(), 6);
    }

    #[test]
    fn hiding_the_layer_ends_the_mode_and_shows_the_layer_again() {
        let mut g = state_with_layer(0x10);
        frame(&mut g, 0);
        frame(&mut g, 0);
        g.pre_bg = super::super::pre_bg::PreBg::with_layer_flags(&[0x11]);
        g.pre_bg.film_layer(0, false);
        frame(&mut g, 0);
        assert!(!g.globals.screen.film.on && g.globals.film.quads.is_empty() && g.globals.film.loads == 0);
        assert!(!g.pre_bg.remaster[0].hidden && g.pre_bg.remaster[0].material_visible);
    }

    #[test]
    fn a_fade_scales_the_alphas_and_a_full_one_draws_nothing() {
        let mut g = state_with_layer(0x10);
        frame(&mut g, 0);
        g.globals.screen.film.mode = 4;
        g.globals.screen.film.seen = true;
        g.globals.screen.film.ratio = 0.5;
        frame(&mut g, 0);
        // 0x1e, 0x5a, 0xc8 and 0x6e halved, ties to even: 15, 45, 100, 55.
        assert_eq!(alphas_of(&g.globals.film), [15, 45, 100, 55, 55, 55]);
        g.globals.screen.film.ratio = 1.0;
        frame(&mut g, 0);
        assert!(g.globals.film.quads.is_empty());
        // A fade that never set the ratio: nothing either.
        g.globals.screen.film.ratio = 0.0;
        g.globals.screen.film.seen = false;
        g.globals.screen.film.mode = 5;
        frame(&mut g, 0);
        assert!(g.globals.film.quads.is_empty());
    }

    #[test]
    fn another_event_ends_the_mode() {
        let mut g = state_with_layer(0x10);
        frame(&mut g, 0);
        g.scene = Some(0x11);
        frame(&mut g, 0);
        assert!(!g.globals.screen.film.on);
    }
}
