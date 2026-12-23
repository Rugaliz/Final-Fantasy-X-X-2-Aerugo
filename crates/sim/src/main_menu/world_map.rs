//! The world map (menu module 0x17, 8e2960): the Map used from the Items screen. The picture fades in over the screen,
//! with a pointer where the last event placed one (the menu script's scene30) and the place's name, until Cancel.

use super::draw::Draw;
use super::{pad, sound, u16_at};
use crate::menu_seq::Player;
use crate::ui2d::{Image, UiCommand, hd_to_ps2_x, hd_to_ps2_y};
use aerugo_formats::menu_script::MenuScript;

/// The pointer's scene and its layer, drawn over the map's window.
const POINTER: &str = "scene30";
const POINTER_LAYER: usize = 8;
/// The save's place on the map (native 016e), twice the 512 × 416 screen's.
const PLACE: usize = 0xb4;
/// The fade a frame, and its end.
const STEP: i32 = 6;
const SHOWN: i32 = 0x80;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorldMap {
    state: u8,
    /// The window: how far it has faded in and its step (none before the picture is read).
    window: Option<(i32, i32)>,
    scenes: Option<Player>,
    /// The pointer's pieces this frame.
    pointer: Vec<UiCommand>,
}

/// What the map's draw needs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorldMapView {
    pub fade: u8,
    pub pointer: Vec<UiCommand>,
}

impl WorldMap {
    /// A frame of the module; the sound it plays, and whether it is over.
    pub fn update(&mut self, pressed: u16) -> (Option<u32>, bool) {
        let fade = self.window.map_or(0, |w| w.0);
        match self.state {
            // 2 and 3: the picture asked for and read.
            0..=3 | 6 => self.state += 1,
            4 => {
                self.window = Some((0, STEP));
                self.state = 5;
            }
            5 if fade == SHOWN => self.state = 6,
            7 if pressed & pad::CANCEL != 0 => {
                self.state = 8;
                return (Some(sound::BACK), false);
            }
            8 => {
                if let Some(s) = self.scenes.as_mut() {
                    s.stop(POINTER);
                }
                if let Some(w) = self.window.as_mut() {
                    w.1 = -STEP;
                }
                self.state = 9;
            }
            9 if fade == 0 => self.state = 10,
            10 => return (None, true),
            _ => {}
        }
        (None, false)
    }

    /// 8e2b30 and the draw's own steps: the fade, and the pointer asked for (and placed) while the map is whole.
    pub fn window(&mut self, script: Option<&MenuScript>, save: &[u8]) {
        self.pointer.clear();
        let Some((fade, step)) = self.window.as_mut() else { return };
        *fade = (*fade + *step).clamp(0, SHOWN);
        let Some(script) = script else { return };
        let scenes = self.scenes.get_or_insert_with(|| Player::new(script));
        scenes.frame();
        let at = [PLACE, PLACE + 2].map(|o| i32::from(u16_at(save, o) as i16));
        if *fade == SHOWN && at != [0, 0] {
            scenes.start(script, POINTER, false, false);
            if let Some(s) = script.scene(POINTER).and_then(|n| scenes.scenes.get_mut(n)) {
                s.offset = [(at[0] / 2) as i16, (at[1] / 2 - 0x10) as i16];
            }
        }
        scenes.draw(script, POINTER_LAYER, false, &mut self.pointer);
    }

    pub fn view(&self) -> Option<WorldMapView> {
        let (fade, _) = self.window?;
        Some(WorldMapView { fade: fade as u8, pointer: self.pointer.clone() })
    }
}

impl Draw<'_, '_> {
    /// TOMenuDrawWorldMapWindow; then the pointer's scene.
    pub(super) fn world_map(&mut self, v: &WorldMapView) {
        let shade = u32::from(v.fade) << 24 | 0x80_8080;
        self.c.image_box(Image::WorldMap, 0.0, 0.0, 512.0, 416.0, [0.0, 0.0, 1.0, 1.0], shade, shade);
        if i32::from(v.fade) == SHOWN {
            let (hx, hy) = (hd_to_ps2_x, hd_to_ps2_y);
            let plate = [hx(445.0), hy(951.0), hx(1130.0), hy(55.0)];
            self.shape(-1, plate, [0.0, 544.0, 1600.0, 599.0], 0x8080_8080, 0x80_8080);
            let word = [hx(445.0), hy(933.0), hx(360.0), hy(24.0)];
            let uv = [0.529_296_9, 0.465_820_3, 0.880_859_4, 0.489_257_8];
            self.shape(200, word, uv, 0x8080_8080, 0x8080_8080);
            let place = &self.v.place;
            self.f.text(self.c, place, [hx(535.0), hy(954.0)], crate::menu_text::colour::WHITE, 0.78);
        }
        self.c.effect_ui(&v.pointer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_fades_in_waits_for_cancel_and_fades_out() {
        let mut m = WorldMap::default();
        let mut frames = 0;
        while m.view().is_none_or(|v| i32::from(v.fade) < SHOWN) {
            assert_eq!(m.update(pad::CANCEL), (None, false));
            m.window(None, &[]);
            frames += 1;
        }
        assert_eq!(frames, 4 + 22);
        for _ in 0..5 {
            m.update(0);
            m.window(None, &[]);
        }
        assert_eq!(m.update(pad::CANCEL), (Some(sound::BACK), false));
        let mut out = 0;
        while !m.update(0).1 {
            m.window(None, &[]);
            out += 1;
        }
        // 22 steps of 6 from 0x80, and the frame that sees the end.
        assert_eq!(out, 23);
        assert_eq!(m.view().unwrap().fade, 0);
    }
}
