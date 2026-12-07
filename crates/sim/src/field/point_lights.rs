//! The point lights effects place for the characters (pppFpPointLight): the frame's count and the light slots
//! asked for, the table of lights (made as large as the frames ask for and kept), and what a body takes from
//! them (graphicCharacterLightingSetLightMatrix).
//!
//! The remaster's character shader multiplies the light by its colour's fourth value, which the engine always
//! leaves at 0: in the remaster a point light never shows on a character.

/// A point light: its place, radius, colour (0 to 1 a component, more when the effect asks), how it falls off
/// over the radius (the exponent; 0: not at all) and the light of the three it counts for.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PointLight {
    pub place: [f32; 3],
    pub radius: f32,
    pub colour: [f32; 3],
    pub attenuation: f32,
    pub slot: i8,
    pub on: bool,
}

/// What an effect asks for: a light (the colour's components from 0 to 255).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Request {
    pub place: [f32; 3],
    pub radius: f32,
    pub colour: [i32; 3],
    pub attenuation: f32,
    pub slot: u8,
}

/// The engine's point lights.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PointLights {
    pub lights: Vec<PointLight>,
    /// The lights asked for this frame, the slots they named (a bit each), and how many the effects may place.
    asked: usize,
    slots: u32,
    room: usize,
    /// The campfire map's flicker: its clock.
    campfire: Option<f32>,
}

fn scaled(colour: [i32; 3]) -> [f32; 3] {
    colour.map(|c| c as f32 / 255.0)
}

impl PointLights {
    /// A scene's lights: none, but for the campfire map's own (a model named znkd06: 6ab0d0, its flicker 6ab630).
    pub fn of_map(map_model: Option<&str>) -> PointLights {
        if !map_model.is_some_and(|m| m.contains("znkd06")) {
            return PointLights::default();
        }
        let fire = PointLight {
            place: [-17.0, -1.5, 30.0],
            radius: 30.0,
            colour: scaled([3; 3]),
            attenuation: 2.0,
            slot: 0,
            on: true,
        };
        PointLights { lights: vec![fire], campfire: Some(0.01), ..PointLights::default() }
    }

    /// The campfire's frame: its light's grey level jumps seven times a second.
    pub fn flicker(&mut self, seconds: f32) {
        let Some(clock) = self.campfire.filter(|&t| 0.0 < t) else { return };
        let seed = (f64::from(clock) * 7.0) as i64 as u32;
        let level = (f64::from(noise(seed)) * 0.059_999_998_658_895_49 + 0.600_000_023_841_857_9) as f32;
        let next = clock + seconds;
        self.campfire = Some(if f64::from(next) > 1000.0 { 0.01 } else { next });
        if let Some(light) = self.lights.first_mut() {
            light.colour = scaled([(f64::from(level) * 255.0) as i32; 3]);
        }
    }

    /// The map effects' run starts.
    pub fn begin(&mut self) {
        self.asked = 0;
        self.slots = 0;
    }

    /// An effect's light (its frame's update): placed while there is room.
    pub fn ask(&mut self, r: &Request) {
        if self.asked < self.room
            && let Some(light) = self.lights.get_mut(self.asked)
        {
            *light = PointLight {
                place: r.place,
                radius: r.radius,
                colour: scaled(r.colour),
                attenuation: if r.attenuation == 0.0 { 2.0 } else { r.attenuation },
                slot: r.slot as i8,
                on: true,
            };
        }
        self.slots |= 1u32.wrapping_shl(u32::from(r.slot) & 0x1f);
        self.asked += 1;
    }

    /// The map effects' run ends (pppFpPointLightProc): the table grows to what was asked (the lights it had go
    /// on, their colours through whole numbers), the lights no one asked for go off. The slots asked for, for
    /// every body's light flags, when the effects place lights.
    pub fn end(&mut self) -> Option<u8> {
        if self.room < self.asked {
            let had = self.room;
            self.lights.resize(had, PointLight::default());
            for l in &mut self.lights {
                l.colour = scaled(l.colour.map(|c| (f64::from(c) * 255.0) as i32));
                l.on = true;
            }
            self.lights.resize(self.asked, PointLight::default());
            self.room = self.asked;
        } else {
            let (asked, room) = (self.asked, self.room.min(self.lights.len()));
            self.lights[asked.min(room)..room].iter_mut().for_each(|l| l.on = false);
        }
        (0 < self.room).then_some(self.slots as u8)
    }

    /// A body's light from them, at its middle: the direction and colour of the light slot of the last one in
    /// reach, summed over every one of that slot (none in reach: white from below, along the engine's y).
    pub fn on_body(&self, middle: [f32; 3]) -> BodyLight {
        let mut colours = [[0.0f32; 3]; 4];
        let mut directions = [[0.0f32; 3]; 4];
        let mut last = None;
        for light in self.lights.iter().filter(|l| l.on) {
            let mut away: [f32; 3] = std::array::from_fn(|i| middle[i] - light.place[i]);
            let squared = f64::from(away[0]) * f64::from(away[0])
                + f64::from(away[1]) * f64::from(away[1])
                + f64::from(away[2]) * f64::from(away[2]);
            let distance = f64::from(squared.sqrt() as f32);
            let left = f64::from(light.radius) - distance;
            if 0.0 > left as f32 {
                continue;
            }
            let strength = if light.attenuation == 0.0 {
                1.0
            } else {
                let reach = (1.0 - (left as f32) as f64 / f64::from(light.radius)) as f32;
                let fall = f64::from(reach).powf(f64::from(light.attenuation)) as f32;
                (1.0 - f64::from(fall)) as f32
            };
            let placed = light.place.iter().all(|v| !v.is_nan())
                && light.attenuation.abs() < LARGEST
                && strength.abs() < LARGEST;
            let slot = usize::from(light.slot as u8 & 3);
            let length = away.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>() as f32;
            if length.abs() < 0.01 {
                away = [0.0, if away[1] < 0.0 { -1.0 } else { 1.0 }, 0.0];
            }
            let toward = crate::chr::elements::normalize([-away[0], -away[1], away[2], 0.0]);
            for i in 0..3 {
                colours[slot][i] += strength * light.colour[i];
                directions[slot][i] += strength * toward[i];
            }
            last = Some((slot, placed));
        }
        let Some((slot, true)) = last else {
            return BodyLight { direction: [0.0, 1.0, 0.0], colour: [1.0; 3] };
        };
        let mut colour = colours[slot].map(|c| c * 2.0);
        let most = colour[0].max(colour[1]).max(colour[2]);
        if 2.0 < most {
            colour = colour.map(|c| c * (2.0 / most));
        }
        BodyLight { direction: directions[slot], colour }
    }
}

/// What counts as a number a light's values may take.
const LARGEST: f32 = 999_999.0;

/// The light a body takes from the point lights.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyLight {
    pub direction: [f32; 3],
    pub colour: [f32; 3],
}

impl Default for BodyLight {
    fn default() -> Self {
        BodyLight { direction: [0.0, 1.0, 0.0], colour: [1.0; 3] }
    }
}

impl BodyLight {
    /// The character shader's two matrices (LgtMatVec, LgtMatClr): the light's values down the first column,
    /// the direction made a unit one, the colour's fourth 0.
    pub fn matrices(&self) -> ([f32; 16], [f32; 16]) {
        let d = self.direction;
        let squared = d[2] * d[2] + d[1] * d[1] + d[0] * d[0];
        let direction = if 0.0001 < squared {
            let inverse = (1.0 / f64::from(f64::from(squared).sqrt() as f32)) as f32;
            d.map(|v| inverse * v)
        } else {
            d
        };
        let column = |v: [f32; 3]| {
            let mut m = [0.0; 16];
            for (i, x) in v.into_iter().enumerate() {
                m[i * 4] = x;
            }
            m
        };
        (column(direction), column(self.colour))
    }
}

/// The remaster's noise of a whole number (0 to 1).
fn noise(seed: u32) -> f32 {
    let s = seed ^ 0x00bc_602f;
    let a = s.wrapping_mul(0x9e37_79b9);
    let b = a >> 26 ^ s.wrapping_mul(0x8dde_6e40) ^ a;
    let c = b.wrapping_mul(0x9e37_79b9);
    let n = (c >> 12 ^ b.wrapping_mul(0xc6ef_3720)).wrapping_add(c);
    (f64::from(n as f32) * 2.328_306_436_538_696_3e-10) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIGHT: Request =
        Request { place: [10.0, 0.0, 0.0], radius: 20.0, colour: [255, 0, 0], attenuation: 0.0, slot: 1 };

    #[test]
    fn room_comes_a_frame_later() {
        let mut p = PointLights::default();
        p.begin();
        p.ask(&LIGHT);
        assert_eq!(p.end(), Some(2));
        assert!(!p.lights[0].on);
        p.begin();
        p.ask(&LIGHT);
        assert_eq!(p.end(), Some(2));
        assert!(p.lights[0].on && p.lights[0].attenuation == 2.0);
        p.begin();
        assert_eq!(p.end(), Some(0));
        assert!(!p.lights[0].on);
    }

    #[test]
    fn a_body_in_reach() {
        let mut p = PointLights::default();
        for _ in 0..2 {
            p.begin();
            p.ask(&LIGHT);
            p.end();
        }
        // Ten units of twenty: 1 − 0.5² of the colour, twice over.
        let l = p.on_body([0.0; 3]);
        assert_eq!(l.colour, [1.5, 0.0, 0.0]);
        assert_eq!(l.direction, [0.75, 0.0, 0.0]);
        let (vec, clr) = l.matrices();
        assert_eq!((vec[0], clr[0], clr[12]), (1.0, 1.5, 0.0));
        assert_eq!(p.on_body([100.0, 0.0, 0.0]), BodyLight::default());
    }
}
