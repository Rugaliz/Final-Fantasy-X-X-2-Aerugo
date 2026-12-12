//! The sea's wave values the scripts switch (805c / 806b → graphicWaveStrength 66e850): the remaster looks up
//! display object 0x1e in the scene's object tree (+0x1198: `m_objID` → its mesh instances in the cluster's
//! order), takes the second instance's material set (+0x10 `m_materialSet`) and its first material, and sets
//! these PhyreWaveShader parameters in that `PMaterial`'s parameter buffer by name (each only when its effect
//! variant has it; WaterWaveController setters 6f5760–6f59a0): every draw with that material takes them. The
//! values stay in the buffer until the map is loaded again, so a switch that sets fewer of them leaves the
//! others as the last one set them. Traced constants: b92180, b3eb48, b43d10, b43d04, b34254, b10f38, b43d30,
//! b43d28, b92194, b10f3c, b92338.

/// The display object whose instance carries the sea.
pub const SEA_OBJECT: i32 = 0x1e;
/// Which of its instances (in the cluster's order).
pub const SEA_INSTANCE: usize = 1;

/// The scroll speeds' two groups: 6f5870 sets a group only when the effect has all four of its parameters.
pub const SCROLL_GROUPS: [[&str; 4]; 2] = [
    ["ScrollSpeed_tex0_X", "ScrollSpeed_tex0_Y", "ScrollSpeed_nml1_X", "ScrollSpeed_nml1_Y"],
    ["ScrollSpeed_tex1_X", "ScrollSpeed_tex1_Y", "ScrollSpeed_nml2_X", "ScrollSpeed_nml2_Y"],
];

/// What the switches applied since the map loaded left in the sea's parameter buffer (none: its own value).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SeaWaves {
    pub multi_tex_blend: Option<f32>,
    pub foam: Option<f32>,
    /// sineWaveStrength, sineWave2Strength.
    pub sine: Option<[f32; 2]>,
    /// circleWaveHorizontalStrength, circleWaveVerticalStrength.
    pub circle: Option<[f32; 2]>,
    pub draught_offset: Option<f32>,
    pub buoyancy_fix: Option<f32>,
    /// The scroll speeds of each group (X and Y of the texture, the same for the normal map).
    pub scroll: Option<[[f32; 2]; 2]>,
}

impl SeaWaves {
    /// graphicWaveStrength with the switch [25d5eb8] (0, 1 or 2; any other sets nothing).
    pub fn apply(&mut self, switch: u32) {
        match switch {
            0 => {
                self.multi_tex_blend = Some(0.25);
                self.foam = Some(0.6);
                self.circle = Some([0.1, 0.1]);
                self.scroll = Some([[0.0; 2]; 2]);
            }
            1 => {
                self.multi_tex_blend = Some(0.48);
                self.foam = Some(1.0);
                self.sine = Some([0.1, 0.1]);
                self.circle = Some([1.3, 1.1]);
                self.draught_offset = Some(0.0);
                self.buoyancy_fix = Some(1.0);
                self.scroll = Some([[-0.5; 2]; 2]);
            }
            // (The sine waves' setter gets no values: they stay.)
            2 => {
                self.multi_tex_blend = Some(0.35);
                self.foam = Some(0.8);
                self.circle = Some([0.5, 0.4]);
                self.scroll = Some([[0.0; 2]; 2]);
            }
            _ => {}
        }
    }

    /// The value set for a parameter, by its name. A scroll speed's group applies only where the material has
    /// all four of the group's parameters (`has`).
    pub fn value(&self, name: &str, has: impl Fn(&str) -> bool) -> Option<f32> {
        match name {
            "MultiTexBlendFactor" => self.multi_tex_blend,
            "foamStrength" => self.foam,
            "sineWaveStrength" => self.sine.map(|v| v[0]),
            "sineWave2Strength" => self.sine.map(|v| v[1]),
            "circleWaveHorizontalStrength" => self.circle.map(|v| v[0]),
            "circleWaveVerticalStrength" => self.circle.map(|v| v[1]),
            "draughtOffset" => self.draught_offset,
            "buoyancyFix" => self.buoyancy_fix,
            _ => {
                let (group, at) = SCROLL_GROUPS
                    .iter()
                    .enumerate()
                    .find_map(|(g, names)| names.iter().position(|&n| n == name).map(|i| (g, i)))?;
                if !SCROLL_GROUPS[group].iter().all(|&n| has(n)) {
                    return None;
                }
                self.scroll.map(|s| s[group][at % 2])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_leave_what_they_do_not_set() {
        let mut s = SeaWaves::default();
        s.apply(1);
        s.apply(2);
        let all = |_: &str| true;
        assert_eq!(s.value("sineWaveStrength", all), Some(0.1));
        assert_eq!(s.value("circleWaveVerticalStrength", all), Some(0.4));
        assert_eq!(s.value("buoyancyFix", all), Some(1.0));
        assert_eq!(s.value("ScrollSpeed_nml1_Y", all), Some(0.0));
        // The wave shader has no tex1 scroll: the second group is left alone.
        let wave = |n: &str| !n.contains("tex1");
        assert_eq!(s.value("ScrollSpeed_nml2_X", wave), None);
        assert_eq!(s.value("ScrollSpeed_tex0_X", wave), Some(0.0));
    }
}
