//! The band of fire and water along the top of the title: seventy pictures the remaster plays over the title's background,
//! under its menu (63e920 → 65b5b0, in the main loop right after the film mode's frame).
//!
//! The switch [25d5ebc] goes on with the first background layer the title's script shows (91a830, by native 800f: the map
//! te/test20), and off with the next event's start (8732ef) and a new game's (native 023d, 856520).

use super::FieldState;
use crate::ui2d::{Corner, Fill, Image, UiCommand};

const TITLE: u16 = 0x17;
const PICTURES: u8 = 70;
/// The band's size in the PS2's units, from the frame's top left.
const SIZE: [f32; 2] = [512.0, 175.0];
const COLOUR: [u8; 4] = [255, 255, 255, 100];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TitleWater {
    pub on: bool,
    /// The next picture ([ccba09]: goes on where it was when the title comes back).
    picture: u8,
    /// This frame's.
    pub quad: Option<UiCommand>,
}

impl TitleWater {
    /// 91a830: the scripts show a background layer.
    pub fn layer_shown(&mut self, scene: Option<u16>) {
        self.on |= scene == Some(TITLE);
    }
}

/// One frame of the main loop.
pub fn frame(g: &mut FieldState) {
    let water = &mut g.globals.title_water;
    water.on &= g.scene == Some(TITLE);
    water.quad = water.on.then(|| {
        let name = format!("ffx_data/gamedata/ps3data/menu/titl/d3d11/water_{:02}.dds.phyre", water.picture);
        water.picture = (water.picture + 1) % PICTURES;
        UiCommand::Rect {
            a: Corner { x: 0.0, y: 0.0, u: 0.0, v: 0.0, rgba: COLOUR },
            b: Corner { x: SIZE[0], y: SIZE[1], u: 1.0, v: 1.0, rgba: COLOUR },
            image: Some(Image::Asset(name)),
            fill: Fill::Columns,
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(g: &FieldState) -> Option<String> {
        match g.globals.title_water.quad.as_ref()? {
            UiCommand::Rect { image: Some(Image::Asset(name)), .. } => {
                Some(name.rsplit('_').next()?.trim_end_matches(".dds.phyre").to_owned())
            }
            _ => None,
        }
    }

    #[test]
    fn the_band_plays_on_the_title_once_its_background_shows() {
        let mut g = FieldState { scene: Some(TITLE), ..FieldState::default() };
        frame(&mut g);
        assert_eq!(picture(&g), None);
        g.globals.title_water.layer_shown(g.scene);
        for n in 0..75 {
            frame(&mut g);
            assert_eq!(picture(&g), Some(format!("{:02}", n % 70)));
        }
        // Another event: gone, and not back for its layers.
        g.scene = Some(0x84);
        frame(&mut g);
        g.globals.title_water.layer_shown(g.scene);
        frame(&mut g);
        assert_eq!(picture(&g), None);
    }
}
