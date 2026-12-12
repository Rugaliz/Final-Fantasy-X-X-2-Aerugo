//! The remaster's character lighting (Phyre::CharacterLighting, one object for the whole game): what the
//! characters' shaders take of the field's three lights and its ambient.
//!
//! Each light's colour is the field's, times a scale the object keeps: (1 − k) × 1.2 × the map's intensity ×
//! 1.16 on a map with pre-rendered layers × 0.95 (the ambient: × 1.05). k dims a light by its brightness
//! against the brightest, through the map's glow settings; it is worked out again only when the ambient is set
//! and at a map's set-up, from the brightnesses as they were stored at each light's last change, so it depends
//! on the order the scripts set the lights in. A map's set-up takes the intensities (and a pitch and yaw to
//! turn each light by) from the map's GlobalCamera; a map's unload puts the state back.
//!
//! The object lives for the whole game. An event's start (AtelEventSetUp) sets the four default colours
//! (Sg_EventjumpInit: lights 0, 1, 2, then the ambient), then, when its header names a map, unloads the last
//! map (AtelMapLoad 9093b0: 909ea0) and asks for the new one. The new map's set-up runs when its files are
//! in, at the start of a scene render (PhyreScene::render 668930 -> 658ae0 -> fieldMapInitialize): the
//! running original has it after the event's first step, so the colours the scripts set in that step come
//! before it. A battle on its own map and the field's map after it go through the same unload and set-up.

use super::FieldLights;

/// What a map's GlobalCamera gives the lighting and the glow (`m_charcterLightIntensity`, `m_charcterLightPitch`,
/// `m_characterLightYaw`; the glow's upper and lower thresholds, gain and spread).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapLight {
    pub intensity: [f32; 4],
    pub pitch: [f32; 4],
    pub yaw: [f32; 4],
    pub glow: [f32; 4],
}

impl MapLight {
    pub fn from_settings(s: &aerugo_formats::mesh::SceneSettings) -> MapLight {
        MapLight {
            intensity: s.character_light_intensity,
            pitch: s.character_light_pitch,
            yaw: s.character_light_yaw,
            glow: s.glow,
        }
    }
}

/// The characters' light as their shaders take it (game space).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ShaderLight {
    pub lights: [([f32; 3], [f32; 3]); 3],
    pub ambient: [f32; 3],
    pub shade_coeff: f32,
}

/// The glow settings the scene context holds without a GlobalCamera, and on the maps that take none.
const NO_GLOW: [f32; 4] = [1.0, 1.0, 0.0, 0.0];
/// The least lower threshold a map's glow keeps.
const GLOW_LOWER_FLOOR: f32 = 0.35;
/// The maps whose glow the set-up turns off: Zanarkand's dock always, and two maps while the story value is 0
/// (the attract demo's).
const MAP_ZNKD06: u32 = 0x199;
const MAP_CDSP02: u32 = 0x12ea;
const MAP_BSYT00: u32 = 0x1733;

#[derive(Debug, Clone, PartialEq)]
pub struct CharacterLighting {
    /// The colours as the field set them: the three lights, then the ambient.
    pub raw: [[f32; 3]; 4],
    /// The map's intensities.
    pub intensity: [f32; 4],
    /// The degrees each light is turned by.
    pub pitch: [f32; 3],
    pub yaw: [f32; 3],
    /// The dimming shares, and each light's brightness as stored at its last change.
    pub k: [f32; 4],
    pub stored: [f32; 4],
    /// The scales (a light's intensity; the ambient's own).
    pub scale: [f32; 4],
    /// The map has no pre-rendered layers (with them the scales take × 1.16).
    pub no_layers: bool,
    /// The map's name, once a map's set-up gave it.
    pub name: Option<String>,
    /// The scene's ambient as the ambient's refresh writes it.
    pub ambient: [f32; 3],
    /// The scene context's glow settings (a map's set-up fills them).
    pub glow: [f32; 4],
}

impl Default for CharacterLighting {
    fn default() -> CharacterLighting {
        CharacterLighting::new()
    }
}

impl CharacterLighting {
    /// The object as the game's start makes it (6a63f0, from graphicInitialize): intensities 1, no turn, no
    /// shares, the ambient's scale 1.2; the scene context's glow as the application makes it (620780). The
    /// lights' colours and scales are first written by the first event's start.
    pub fn new() -> CharacterLighting {
        CharacterLighting {
            raw: [[0.0; 3]; 4],
            intensity: [1.0; 4],
            pitch: [0.0; 3],
            yaw: [0.0; 3],
            k: [0.0; 4],
            stored: [0.0; 4],
            scale: [0.0, 0.0, 0.0, 1.2],
            no_layers: false,
            name: None,
            ambient: [0.0; 3],
            glow: [1.137, 0.307, 0.321, 0.0],
        }
    }

    /// The object as the boot event leaves it for the events after it: that event's map has no GlobalCamera,
    /// so its set-up turned the scene context's glow off (the rest is written anew by the next event's start).
    pub fn past_the_boot_event() -> CharacterLighting {
        CharacterLighting { glow: NO_GLOW, ..CharacterLighting::new() }
    }

    fn vivid(&self, i: usize) -> bool {
        let names: &[&str] =
            if i < 3 { &["znkd10", "znkd14", "znkd08", "znkd09"] } else { &["znkd14", "znkd08", "znkd09"] };
        self.name.as_ref().is_some_and(|n| names.iter().any(|m| n.contains(m)))
    }

    /// The colour a light's brightness is taken from (and the ambient is written as): on four Zanarkand maps
    /// pushed away from grey (6a9b40 with 2.6) and cut to 0..1.
    fn pushed(&self, i: usize) -> [f32; 3] {
        let c = self.raw[i];
        if !self.vivid(i) {
            return c;
        }
        let grey = ((f64::from(c[1]) + f64::from(c[0]) + f64::from(c[2])) * 0.333) as f32;
        c.map(|x| ((x - grey) * 2.6 + grey).clamp(0.0, 1.0))
    }

    /// 6a6e90: one light's scale and stored brightness from its share, the map's intensity and the layers'
    /// factor; the ambient's also writes the scene's ambient.
    fn refresh(&mut self, i: usize) {
        let layers = f64::from(if self.no_layers { 1.0f32 } else { 1.16f32 });
        let c = self.pushed(i).map(f64::from);
        let share = 1.0 - f64::from(self.k[i]);
        if i != 3 {
            let scale = (share * 1.2 * f64::from(self.intensity[i]) * layers * 0.95) as f32;
            self.scale[i] = scale;
            self.stored[i] = ((c[2] * 0.2 + c[0] * 0.3 + c[1] * 0.5) * f64::from(scale)) as f32;
        } else {
            let scale = (share * 1.2 * f64::from(self.intensity[3]) * layers * 1.05) as f32;
            self.scale[3] = scale;
            self.ambient = c.map(|x| (f64::from(scale) * x) as f32);
            self.stored[3] = ((c[2] * 0.2 + c[1] * 0.5 + c[0] * 0.3) * f64::from(scale)) as f32;
        }
    }

    /// 6a7550: the dimming shares anew. The brightest light is taken from the brightnesses as stored (each
    /// with its old share); every share goes to 0 with a refresh; then each share comes from its fresh
    /// brightness against that brightest one, through the glow's thresholds, gain and spread.
    fn update(&mut self) {
        let [upper, lower, gain, spread] = self.glow;
        let span = (upper - lower).clamp(0.01, 1.1);
        let (gain, spread) = (gain.clamp(0.01, 0.99), spread.clamp(0.01, 0.99));
        let mut brightest = 0.0f32;
        for i in 0..4 {
            if brightest < self.stored[i] {
                brightest = self.stored[i];
            }
            self.k[i] = 0.0;
            self.refresh(i);
        }
        if brightest > 0.01 {
            let strength = (gain * gain + spread * spread).clamp(0.01, 1.4);
            for i in 0..4 {
                let mut x = self.stored[i] / brightest;
                if x <= upper {
                    if x < lower {
                        x = lower;
                    }
                } else {
                    x = upper;
                }
                let share = (f64::from(strength) * f64::from((x - lower) / span) * 0.5) as f32;
                self.k[i] = share.clamp(0.01, 0.99);
            }
            for i in 0..4 {
                self.refresh(i);
            }
        }
    }

    /// The field set a light's colour (Sg_LightSetColor3 836310 → 63cb00): kept and refreshed; the ambient's
    /// also works the dimming shares out anew.
    pub fn set_colour(&mut self, i: usize, rgb: [f32; 3]) {
        if i > 3 {
            return;
        }
        self.raw[i] = rgb;
        self.refresh(i);
        if i == 3 {
            self.update();
        }
    }

    /// A map's set-up (PhyreScene::fieldMapInitialize: the scene context's glow from the map's GlobalCamera,
    /// 66f140, then 66eb20): the intensities and the turns from the camera, the layers' factor, the map's
    /// name, and on a map without layers (not Zanarkand's dock) the dimming shares. Without a GlobalCamera
    /// only the glow goes back to none.
    pub fn map_setup(
        &mut self,
        camera: Option<&MapLight>,
        no_layers: bool,
        name: &str,
        map_id: u32,
        story: u16,
    ) {
        let demo_map = matches!(map_id, MAP_CDSP02 | MAP_BSYT00) && story == 0;
        self.glow = match camera {
            Some(c) if map_id != MAP_ZNKD06 && !demo_map => {
                [c.glow[0], c.glow[1].max(GLOW_LOWER_FLOOR), c.glow[2], c.glow[3]]
            }
            _ => NO_GLOW,
        };
        let Some(camera) = camera else { return };
        for i in 0..4 {
            self.intensity[i] = camera.intensity[i];
            self.refresh(i);
        }
        for i in 0..3 {
            self.pitch[i] = camera.pitch[i];
            self.yaw[i] = camera.yaw[i];
        }
        if map_id == MAP_CDSP02 && story == 0 {
            for i in 0..4 {
                self.intensity[i] = 1.0;
                self.refresh(i);
            }
        }
        self.no_layers = no_layers;
        for i in 0..4 {
            self.refresh(i);
        }
        self.name = Some(name.to_owned());
        if no_layers && !name.contains("znkd06") {
            self.update();
        }
    }

    /// A map's unload (PhyreScene::fieldMapUnload → 6aa010): the layers' factor back on, the intensities 1,
    /// the turns 0 (each light refreshed, still with its share), the ambient's scale 1, then the shares and the
    /// stored brightnesses 0 and the name gone.
    pub fn reset(&mut self) {
        self.no_layers = false;
        for i in 0..3 {
            self.refresh(i);
            self.intensity[i] = 1.0;
            self.pitch[i] = 0.0;
            self.yaw[i] = 0.0;
            self.refresh(i);
        }
        self.intensity[3] = 1.0;
        self.scale[3] = 1.0;
        self.stored = [0.0; 4];
        self.k = [0.0; 4];
        self.name = None;
    }

    /// The vector towards light `i` (game space) for the direction the field keeps: its opposite, turned by the
    /// map's yaw then pitch (6a7280, after every direction set 6aa9f0: degrees × 3.14 / 180, only past 0.001;
    /// in the scene's space, where x and y are the game's negated).
    pub fn towards(&self, i: usize, dir: [f32; 3]) -> [f32; 3] {
        let turn = |degrees: f32| f64::from(degrees) / 180.0 * 3.14;
        let (pitch, yaw) = (turn(self.pitch[i]), turn(self.yaw[i]));
        if pitch.abs() <= 0.001 && yaw.abs() <= 0.001 {
            return [-dir[0], -dir[1], -dir[2]];
        }
        let d = dir.map(f64::from);
        let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let (x, y, z) = (d[0] / length, d[1] / length, -d[2] / length);
        let (x, z) = (x * yaw.cos() + z * yaw.sin(), -x * yaw.sin() + z * yaw.cos());
        let (y, z) = (y * pitch.cos() - z * pitch.sin(), y * pitch.sin() + z * pitch.cos());
        [-x as f32, -y as f32, z as f32]
    }

    /// What the characters' shaders take: for each light the vector towards it and its colour, the ambient, and
    /// the shade coefficient.
    pub fn shader_values(&self, lights: &FieldLights) -> ShaderLight {
        ShaderLight {
            lights: std::array::from_fn(|i| (self.towards(i, lights.0[i].direction()), self.colour(i))),
            ambient: self.ambient,
            shade_coeff: self.shade_coeff(),
        }
    }

    /// The colour light `i` shines with: the field's colour times the light's scale.
    pub fn colour(&self, i: usize) -> [f32; 3] {
        self.raw[i].map(|c| c * self.scale[i])
    }

    /// The characters' shade coefficient (setShadeCoeff 6aaef0): the ambient's intensity × 0.208125.
    pub fn shade_coeff(&self) -> f32 {
        (f64::from(self.intensity[3]) * 0.208125) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 2e-6
    }

    /// An event's start: the four default colours, then the last map's unload.
    fn event_start(l: &mut CharacterLighting) {
        for i in 0..4 {
            l.set_colour(i, FieldLights::default().0[i].color);
        }
        l.reset();
    }

    /// The game's state once an event on a map without a GlobalCamera has started.
    fn after_a_map_without_camera() -> CharacterLighting {
        let mut l = CharacterLighting::new();
        event_start(&mut l);
        l.map_setup(None, false, "", 0x2682, 0);
        l
    }

    /// The running original at the start of an event on a map without a GlobalCamera, after another such
    /// event (the attract demo's first frames): every light's scale 1.309176, the ambient's 1, the scene's
    /// ambient as the defaults' refresh left it, no glow.
    #[test]
    fn an_event_start_matches_the_original() {
        let mut l = after_a_map_without_camera();
        event_start(&mut l);
        l.map_setup(None, false, "", 0x2682, 0);
        assert_eq!((l.intensity, l.k, l.stored, l.no_layers), ([1.0; 4], [0.0; 4], [0.0; 4], false));
        assert_eq!((l.name.as_deref(), l.glow), (None, NO_GLOW));
        for i in 0..3 {
            assert!(near(l.scale[i], 1.309_176), "{:?}", l.scale);
        }
        assert_eq!(l.scale[3], 1.0);
        for (a, b) in l.ambient.iter().zip([0.453_955_77, 0.510_700_2, 0.595_816_9]) {
            assert!(near(*a, b), "{:?}", l.ambient);
        }
    }

    /// The states the running original showed on bsvr0200 (map bsvr02: intensities 1.6, 1.3, 1, ambient 0.8;
    /// glow 1, 0.35, 0.202, 0.4): after the event's first step and the map's set-up, and after each of the
    /// script's two later sets of the four lights.
    #[test]
    fn besaid_village_matches_the_original() {
        let mut l = after_a_map_without_camera();
        event_start(&mut l);
        let sets = |l: &mut CharacterLighting, colours: [[f32; 3]; 4]| {
            for (i, c) in colours.into_iter().enumerate() {
                l.set_colour(i, c);
            }
        };
        let check =
            |l: &CharacterLighting, k: [f32; 4], stored: [f32; 4], scale: [f32; 4], ambient: [f32; 3]| {
                for i in 0..4 {
                    assert!(near(l.k[i], k[i]), "k {:?}", l.k);
                    assert!(near(l.stored[i], stored[i]), "stored {:?}", l.stored);
                    assert!(near(l.scale[i], scale[i]), "scale {:?}", l.scale);
                }
                for i in 0..3 {
                    assert!(near(l.ambient[i], ambient[i]), "ambient {:?}", l.ambient);
                }
            };
        let (light_0, light_1) =
            ([0.447_058_83, 0.525_490_2, 0.603_921_6], [0.411_764_7, 0.490_196_08, 0.525_490_2]);
        sets(&mut l, [light_0, light_1, [0.0; 3], [0.160_784_32, 0.196_078_43, 0.196_078_43]]);
        let camera = MapLight {
            intensity: [1.6, 1.3, 1.0, 0.8],
            pitch: [0.0; 4],
            yaw: [0.0; 4],
            glow: [1.0, 0.35, 0.202, 0.4],
        };
        l.map_setup(Some(&camera), true, "/map/bsvr/bsvr02/", 0x17a8, 200);
        check(
            &l,
            [0.100_402_005, 0.061_951_324, 0.01, 0.01],
            [0.849_389_9, 0.658_567_55, 0.0, 0.185_104_39],
            [1.640_866_8, 1.390_188_1, 1.1286, 0.997_920_04],
            [0.160_449_89, 0.195_670_6, 0.195_670_6],
        );
        sets(
            &mut l,
            [
                [0.274_509_82, 0.352_941_2, 0.470_588_24],
                [0.352_941_2, 0.431_372_55, 0.470_588_24],
                [0.156_862_75, 0.164_705_89, 0.180_392_16],
                [0.235_294_12, 0.254_901_98, 0.254_901_98],
            ],
        );
        check(
            &l,
            [0.100_402_005, 0.100_402_005, 0.01, 0.012_886_909],
            [0.579_129_46, 0.554_194_75, 0.186_772_24, 0.247_777_01],
            [1.640_866_8, 1.333_204_3, 1.1286, 0.995_01],
            [0.234_120_01, 0.253_63, 0.253_63],
        );
        let light_2 = [0.078_431_375, 0.078_431_375, 0.098_039_22];
        sets(&mut l, [light_0, light_1, light_2, [0.156_862_75, 0.196_078_43, 0.196_078_43]]);
        check(
            &l,
            [0.100_402_005, 0.073_609_74, 0.01, 0.01],
            [0.849_389_9, 0.650_382_64, 0.092_943_534, 0.183_930_37],
            [1.640_866_8, 1.372_910_4, 1.1286, 0.997_920_04],
            [0.156_536_47, 0.195_670_6, 0.195_670_6],
        );
        assert!(near(l.shade_coeff(), 0.8 * 0.208_125));
    }

    /// The attract demo's map (Zanarkand's dock: intensities 1.2, 0.5, 1, 1; its glow off, no dimming at its
    /// set-up) as the original showed it after the event's first step and the map's set-up.
    #[test]
    fn the_dock_matches_the_original() {
        let mut l = after_a_map_without_camera();
        event_start(&mut l);
        l.set_colour(0, [0.901_960_8, 0.839_215_7, 0.482_352_94]);
        l.set_colour(1, [0.847_058_83, 0.552_941_2, 0.262_745_1]);
        l.set_colour(2, [0.070_588_24, 0.070_588_24, 0.050_980_393]);
        l.set_colour(3, [0.133_333_34, 0.172_549_02, 0.203_921_57]);
        let camera = MapLight {
            intensity: [1.2, 0.5, 1.0, 1.0],
            pitch: [0.0; 4],
            yaw: [0.0; 4],
            glow: [1.0, 0.3, 0.5, 0.5],
        };
        l.map_setup(Some(&camera), true, "/map/znkd/znkd06/", MAP_ZNKD06, 0);
        assert_eq!(l.glow, NO_GLOW);
        assert_eq!(l.k, [0.01; 4]);
        let stored = [1.065_398_5, 0.329_064_37, 0.075_24, 0.208_389_2];
        let scale = [1.354_32, 0.5643, 1.1286, 1.2474];
        for i in 0..4 {
            assert!(near(l.stored[i], stored[i]), "stored {:?}", l.stored);
            assert!(near(l.scale[i], scale[i]), "scale {:?}", l.scale);
        }
        for (a, b) in l.ambient.iter().zip([0.166_320_01, 0.215_237_66, 0.254_371_8]) {
            assert!(near(*a, b), "{:?}", l.ambient);
        }
    }

    /// 6a7280 run offline (re/tools/emu/light_aim.py): the field's direction (0.1, -0.95, 0.2) turned by a yaw
    /// of 25 degrees, and by a pitch of 10; the scene's vector is (x, y, -z) of it before the turn.
    #[test]
    fn a_light_turns_by_the_map_s_yaw_and_pitch() {
        let mut l = CharacterLighting::new();
        let dir = [0.1, -0.95, 0.2];
        assert_eq!(l.towards(0, dir), [-0.1, 0.95, -0.2]);
        let scene = |t: [f32; 3]| [-t[0], -t[1], t[2]];
        l.yaw[0] = 25.0;
        for (a, b) in scene(l.towards(0, dir)).iter().zip([0.006_308, -0.973_399, -0.229_028]) {
            assert!((a - b).abs() < 2e-6, "yaw {:?}", l.towards(0, dir));
        }
        (l.yaw[0], l.pitch[0]) = (0.0, 10.0);
        for (a, b) in scene(l.towards(0, dir)).iter().zip([0.102_463, -0.923_059, -0.370_76]) {
            assert!((a - b).abs() < 2e-6, "pitch {:?}", l.towards(0, dir));
        }
    }

    /// A battle on its own map (bika03_70: group 4 of bika03, map 0x41b = btlmap bika03_b): the battle script's
    /// set-up pass (worker 2, entry 0: four 4013s, then 8038(0), 803a(0), 803c(105), 803e(0, 0, 0)) runs at
    /// step 10, before the map's set-up at the next render; bika03_b's GlobalCamera: intensities 1, 1, 1, 2,
    /// glow 1, 0.35, 0.065, 0.4, fog (0.2, 0.19, 0.162) 60 to 2000, curve 0.95, limit 110. The lighting as
    /// re/tools/charlight_model.py gives it (the set-up before the sets, as Aerugo had it, gives k₁ 0.013447 and
    /// scale₁ 1.12467 instead); the fog the camera's; the calls the set-up does not touch kept.
    #[test]
    fn a_battle_maps_setup_comes_after_the_battle_scripts_sets() {
        use crate::battle::FieldCall as C;
        use crate::field::FieldState;
        use crate::field::fog::{HdFog, HdScene, MapScene};
        let mut g = FieldState { map_has_layers: false, ..FieldState::default() };
        g.globals.hd_scene = HdScene::past_the_boot_event();
        // The field before it: bsvr02 set up (the lighting's glow is the field map's until the battle map's
        // set-up); then the battle map's load unloads it.
        event_start(&mut g.globals.chr_light);
        let field = MapLight {
            intensity: [1.6, 1.3, 1.0, 0.8],
            pitch: [0.0; 4],
            yaw: [0.0; 4],
            glow: [1.0, 0.35, 0.202, 0.4],
        };
        g.globals.chr_light.map_setup(Some(&field), true, "/map/bsvr/bsvr02/", 0x17a8, 200);
        g.globals.chr_light.reset();
        g.map_model =
            Some("ffx_data/gamedata/ps3data/btlmap/bika/bika03_b/mdl/d3d11/bika03_b.dae.phyre".into());
        g.map_light = Some(MapLight {
            intensity: [1.0, 1.0, 1.0, 2.0],
            pitch: [0.0; 4],
            yaw: [0.0; 4],
            glow: [1.0, 0.35, 0.065, 0.4],
        });
        let fog = HdFog { colour: [0.2, 0.19, 0.162], near: 60.0, far: 2000.0, curve: 0.95, limit: 110.0 };
        g.map_scene = Some(MapScene {
            transformed_fog_colour: [0.0; 3],
            fog,
            back: [0.235_294_12, 0.274_509_82, 0.392_156_87],
        });
        let mut calls = vec![
            C::Light { light: 0, rgb: [230, 240, 250], yaw: 320, pitch: 55 },
            C::Light { light: 1, rgb: [110, 110, 100], yaw: 150, pitch: 20 },
            C::Light { light: 2, rgb: [70, 70, 60], yaw: 250, pitch: 290 },
            C::Light { light: 3, rgb: [30, 40, 40], yaw: 0, pitch: 0 },
            C::PageSwitch(7),
            C::FogNear(0.0),
            C::FogFar(0.0),
            C::FogLimit(105.0),
            C::FogColour([0, 0, 0]),
        ];
        g.battle_map_setup(&mut calls);
        assert_eq!(calls, vec![C::PageSwitch(7)]);
        let l = &g.globals.chr_light;
        let close = |a: &[f32], b: &[f64]| a.iter().zip(b).all(|(x, y)| (f64::from(*x) - y).abs() < 2e-6);
        assert!(close(&l.k, &[0.082_112_5, 0.019_241_664, 0.01, 0.01]), "k {:?}", l.k);
        assert!(
            close(&l.stored, &[0.980_735_8, 0.473_533_2, 0.300_96, 0.361_990_59]),
            "stored {:?}",
            l.stored
        );
        assert!(close(&l.scale, &[1.046_391_75, 1.118_064_5, 1.1286, 2.4948]), "scale {:?}", l.scale);
        assert!(close(&l.ambient, &[0.293_505_88, 0.391_341_18, 0.391_341_18]), "ambient {:?}", l.ambient);
        assert!(l.no_layers);
        let shown = g.globals.hd_scene.shown;
        assert_eq!((shown.colour, shown.near, shown.far, shown.curve), (fog.colour, 60.0, 2000.0, 0.95));
        assert!((shown.limit - 110.0 / 255.0).abs() < 1e-7, "{shown:?}");
    }
}
