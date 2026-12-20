//! User settings, stored as TOML in the user folder.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub const SETTINGS_FILE: &str = "settings.toml";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub window: WindowSettings,
    pub graphics: GraphicsSettings,
    pub ui: UiSettings,
    pub audio: AudioSettings,
    pub game: GameSettings,
    pub gamepad: GamepadSettings,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSettings {
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphicsSettings {
    /// Fifo, fifo-relaxed, mailbox or immediate.
    pub present_mode: String,
    /// Frame rate cap in Hz; 0 = uncapped.
    pub frame_limit: u32,
    /// Prefer the GPU whose name contains this text; empty = automatic.
    pub gpu: String,
    pub validation: bool,
    /// Multisample anti-aliasing of the 3D view, in samples per pixel (1 = off; the remaster's high setting is 8).
    pub msaa: u32,
    /// Sharpen the 3D view with the remaster's unsharp mask.
    pub sharpen: bool,
    /// The remaster's ambient occlusion: 0 off, 1 low, 2 medium, 3 high.
    pub hdao: u32,
    /// The remaster's brightness (0–100; 50 leaves the picture as it is).
    pub brightness: u32,
    /// The remaster's shadow setting (its `Shadow` value): 1, 2, 3 → shadow maps of 4096, 2048, 1024 texels;
    /// 0 draws none. The high preset's 1 is the default.
    pub shadow: u32,
    /// Anisotropic filtering, in samples (0 and 1: off). The remaster takes its setting's number, 0 to 4, as the
    /// samples, so its menu's "1x" to "16x" are 0, 1, 2, 3 and 4 (the high preset's "16x": 4).
    pub anisotropy: u32,
    /// The remaster's SMAA quality (0 off, 1–4).
    pub smaa: u32,
    pub glow: bool,
    pub motion_blur: bool,
    /// Motion blended between the game's 30 steps a second.
    pub smooth_motion: bool,
    /// The picture kept with more than 8 bits a colour and shown with 10 where the screen takes them (from the next
    /// start).
    pub deep_colour: bool,
    /// The 3D picture's size in percent of the window's.
    pub render_scale: u32,
    /// Keep the whole picture 16:9, with black bars in windows of another shape.
    pub wide_bars: bool,
    /// The remaster's texture quality: 0 high, 1 medium, 2 low.
    pub texture_quality: u32,
    /// Aerugo's own: how many times the textures are doubled as they are loaded, their edges followed (0 to 2).
    pub texture_enlarge: u32,
    /// The remaster's colour correction switch. Its Esc menu shows and keeps it, and nothing reads it: the
    /// remaster never draws the maps' colour correction, whatever it says.
    pub color_correction: bool,
    /// The remaster's FXAA post filter, in SMAA's place (`smaa` 0).
    pub fxaa: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    /// Zoom applied on top of the display scale.
    pub scale: f32,
    /// The asset viewer tab shown last.
    pub viewer_tab: String,
}

/// The audio language: the voices, the movies' sound (their `_us` or `_jp` files) and the cutscene timing that goes
/// with them (native 0253), whatever the text language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceLanguage {
    English,
    Japanese,
}

impl VoiceLanguage {
    pub fn label(self) -> &'static str {
        match self {
            VoiceLanguage::English => "English",
            VoiceLanguage::Japanese => "Japanese",
        }
    }
}

/// Which recording of the FFX soundtrack plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MusicSet {
    /// The remaster's rearranged soundtrack.
    #[default]
    Arranged,
    /// The original PS2 soundtrack.
    Original,
}

impl MusicSet {
    pub fn label(self) -> &'static str {
        match self {
            MusicSet::Arranged => "Remastered",
            MusicSet::Original => "Original (PS2)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameSettings {
    /// Install folder chosen by the user; empty = automatic discovery.
    pub dir: Option<PathBuf>,
    /// The audio language (voices and movies).
    pub voice: VoiceLanguage,
    pub music: MusicSet,
    /// Text language code (us, jp, de, fr, it, es, kr, cn, ch).
    pub text_language: String,
    /// The key and pad bindings (GameSetting.ini's ffxKeyBinding: a key number a slot), as the Esc menu sets
    /// them; the remaster's defaults until changed.
    pub key_bindings: Vec<i32>,
    /// Start at the title's New Game / Load Game choice: the opening screen, the logos and the credits scene before it
    /// are passed over (Aerugo's own).
    pub skip_intro: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GamepadSettings {
    /// The right face button confirms and the bottom one cancels.
    pub swap_confirm: bool,
    pub vibration: bool,
}

/// The volumes in percent: the master over the others; movies have the master's alone (as the remaster's).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    pub mute: bool,
    pub master: u32,
    pub music: u32,
    pub sfx: u32,
    pub voice: u32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self { mute: false, master: 100, music: 100, sfx: 100, voice: 100 }
    }
}

impl AudioSettings {
    pub fn volumes(&self) -> aerugo_audio::Volumes {
        let part = |v: u32| v.min(100) as f32 / 100.0;
        aerugo_audio::Volumes {
            master: if self.mute { 0.0 } else { part(self.master) },
            music: part(self.music),
            voice: part(self.voice),
            sfx: part(self.sfx),
        }
    }
}

impl Default for GamepadSettings {
    fn default() -> Self {
        Self { swap_confirm: false, vibration: true }
    }
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self { width: 1600, height: 900, fullscreen: false }
    }
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self {
            present_mode: "fifo".into(),
            frame_limit: 0,
            gpu: String::new(),
            validation: false,
            msaa: 8,
            sharpen: true,
            hdao: 3,
            brightness: 50,
            shadow: 1,
            anisotropy: 4,
            smaa: 4,
            glow: true,
            motion_blur: true,
            smooth_motion: true,
            deep_colour: true,
            render_scale: 100,
            wide_bars: false,
            texture_quality: 0,
            texture_enlarge: 1,
            color_correction: true,
            fxaa: false,
        }
    }
}

/// Sets of the quality settings. The first three are the remaster's own presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Low,
    Medium,
    High,
    Best,
}

impl Preset {
    pub const ALL: [Preset; 4] = [Preset::Low, Preset::Medium, Preset::High, Preset::Best];

    pub fn label(self) -> &'static str {
        match self {
            Preset::Low => "Low",
            Preset::Medium => "Medium",
            Preset::High => "High (the remaster's)",
            Preset::Best => "Best",
        }
    }
}

impl GraphicsSettings {
    /// These settings with a preset's quality: the remaster's own three (b7cbb8: the settings words 11 to 18,
    /// the colour correction on in each), and Best, High with 16× filtering.
    pub fn with_preset(&self, p: Preset) -> GraphicsSettings {
        let (texture_quality, anisotropy, shadow, msaa, (smaa, fxaa), sharpen, hdao) = match p {
            Preset::Low => (2, 0, 0, 1, (0, false), false, 0),
            Preset::Medium => (1, 2, 3, 2, (0, true), true, 1),
            Preset::High => (0, 4, 1, 8, (4, false), true, 3),
            Preset::Best => (0, 16, 1, 8, (4, false), true, 3),
        };
        GraphicsSettings {
            texture_quality,
            anisotropy,
            shadow,
            msaa,
            smaa,
            fxaa,
            sharpen,
            hdao,
            color_correction: true,
            ..self.clone()
        }
    }

    /// The preset these settings are, if any.
    pub fn preset(&self) -> Option<Preset> {
        Preset::ALL.into_iter().find(|&p| self.with_preset(p) == *self)
    }

    pub fn picture(&self) -> aerugo_gfx::PictureSettings {
        aerugo_gfx::PictureSettings {
            anisotropy: self.anisotropy.clamp(1, 16),
            smaa: self.smaa.min(4),
            fxaa: self.fxaa,
            texture_quality: self.texture_quality.min(2),
            texture_enlarge: self.texture_enlarge.min(2),
            glow: self.glow,
            motion_blur: self.motion_blur,
            smooth_motion: self.smooth_motion,
            render_scale: self.render_scale.clamp(50, 200),
            wide_bars: self.wide_bars,
        }
    }
}

impl Default for UiSettings {
    fn default() -> Self {
        Self { scale: 1.0, viewer_tab: "tables".into() }
    }
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            dir: None,
            voice: VoiceLanguage::English,
            music: MusicSet::Arranged,
            text_language: "us".into(),
            key_bindings: default_bindings(),
            skip_intro: false,
        }
    }
}

/// The remaster's default bindings, but the pad's bottom face button confirms and the right one cancels (the
/// user's decision for Aerugo, 2026-12-01: slots 18 / 19 take A / B where the remaster has B / A).
pub fn default_bindings() -> Vec<i32> {
    let mut b = aerugo_sim::traced_tables::KEY_BINDINGS.to_vec();
    b[crate::keys::PAD_CONFIRM] = PAD_A;
    b[crate::keys::PAD_CANCEL] = PAD_B;
    b
}

/// The pad's bottom and right face buttons (the remaster's numbers).
const PAD_A: i32 = 12;
const PAD_B: i32 = 13;

impl Settings {
    /// The launcher's "the right face button confirms" from the bindings, and back: setting it puts B on confirm
    /// and A on cancel (or the other way round).
    pub fn sync_swap(&mut self, swap_changed: bool) {
        let b = &mut self.game.key_bindings;
        if b.len() <= crate::keys::PAD_CANCEL {
            return;
        }
        if swap_changed {
            let (c, x) = if self.gamepad.swap_confirm { (PAD_B, PAD_A) } else { (PAD_A, PAD_B) };
            b[crate::keys::PAD_CONFIRM] = c;
            b[crate::keys::PAD_CANCEL] = x;
        } else {
            self.gamepad.swap_confirm = b[crate::keys::PAD_CONFIRM] == PAD_B;
        }
    }

    /// The settings as the remaster's settings object's words, for its Esc menu
    /// ([`aerugo_sim::escmenu::setting`]).
    pub fn esc_words(&self) -> Vec<i32> {
        use aerugo_sim::escmenu::setting as w;
        let (a, g) = (&self.audio, &self.graphics);
        let mut words = vec![0; w::COUNT];
        words[w::RESOLUTION] = ((self.window.width as i32) << 16) | (self.window.height as i32 & 0xffff);
        words[w::SCREEN_MODE] = if self.window.fullscreen { 2 } else { 0 };
        words[w::MUTE] = i32::from(a.mute);
        words[w::MASTER] = a.master as i32;
        words[w::VOICE] = a.voice as i32;
        words[w::MUSIC] = a.music as i32;
        words[w::SFX] = a.sfx as i32;
        words[w::BRIGHTNESS] = g.brightness as i32;
        words[w::VSYNC] = i32::from(g.present_mode.starts_with("fifo"));
        words[w::ANISOTROPY] = g.anisotropy.min(4) as i32;
        words[w::SHADOW] = g.shadow as i32;
        words[w::TEXTURE_QUALITY] = g.texture_quality as i32;
        words[w::MSAA] = if g.msaa > 1 { g.msaa as i32 } else { 0 };
        words[w::COLOR_CORRECTION] = i32::from(g.color_correction);
        words[w::POST_AA] = if g.smaa > 0 { g.smaa as i32 + 1 } else { i32::from(g.fxaa) };
        words[w::UNSHARP] = i32::from(g.sharpen);
        words[w::HDAO] = g.hdao as i32;
        for (k, &b) in self.game.key_bindings.iter().take(w::BINDING_SLOTS).enumerate() {
            words[w::BINDINGS + k] = b;
        }
        words
    }

    /// A word the Esc menu changed, into the settings (what Aerugo cannot do is said).
    pub fn set_esc_word(&mut self, n: usize, v: i32) {
        use aerugo_sim::escmenu::setting as w;
        let u = v.max(0) as u32;
        let (a, g) = (&mut self.audio, &mut self.graphics);
        match n {
            w::RESOLUTION => {
                self.window.width = (v >> 16) as u32 & 0xffff;
                self.window.height = v as u32 & 0xffff;
            }
            w::SCREEN_MODE => {
                if v == 1 {
                    log::error!(
                        "GAP: exclusive full screen (the Esc menu's screen mode 1) is shown borderless"
                    );
                }
                self.window.fullscreen = v != 0;
            }
            w::MASTER => a.master = u.min(100),
            w::VOICE => a.voice = u.min(100),
            w::MUSIC => a.music = u.min(100),
            w::SFX => a.sfx = u.min(100),
            w::BRIGHTNESS => g.brightness = u.min(100),
            w::VSYNC => g.present_mode = if v != 0 { "fifo" } else { "immediate" }.into(),
            // (More than the menu's highest stays while the menu keeps its highest.)
            w::ANISOTROPY if u >= 4 => g.anisotropy = g.anisotropy.max(4),
            w::ANISOTROPY => g.anisotropy = u,
            w::SHADOW => g.shadow = u.min(3),
            w::TEXTURE_QUALITY => g.texture_quality = u.min(2),
            w::MSAA => g.msaa = u.max(1),
            // (Kept only, as in the remaster.)
            w::COLOR_CORRECTION => g.color_correction = v != 0,
            w::POST_AA => {
                g.fxaa = v == 1;
                g.smaa = if v >= 2 { (u - 1).min(4) } else { 0 };
            }
            w::UNSHARP => g.sharpen = v != 0,
            w::HDAO => g.hdao = u.min(3),
            n if (w::BINDINGS..w::COUNT).contains(&n) => {
                let b = &mut self.game.key_bindings;
                if b.len() < w::BINDING_SLOTS {
                    b.resize(w::BINDING_SLOTS, 0);
                }
                b[n - w::BINDINGS] = v;
            }
            other => log::error!("GAP: the Esc menu's settings word {other} has no setting here"),
        }
    }

    /// Load settings. A missing file gives defaults; an unreadable one is kept aside as `.bad` and replaced
    /// by defaults so a broken file never prevents start-up.
    pub fn load(path: &Path) -> Settings {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Settings::default(),
            Err(e) => {
                log::warn!("cannot read {}: {e}; using defaults", path.display());
                return Settings::default();
            }
        };
        match toml::from_str(&text) {
            Ok(s) => s,
            Err(e) => {
                let bad = path.with_extension("toml.bad");
                log::warn!("invalid settings in {} ({e}); moved to {}", path.display(), bad.display());
                std::fs::rename(path, &bad).ok();
                Settings::default()
            }
        }
    }

    /// Write atomically (temporary file, then rename).
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let text = toml::to_string_pretty(self)?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).with_context(|| format!("writing {}", tmp.display()))?;
        std::fs::rename(&tmp, path).with_context(|| format!("replacing {}", path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_swap_option_follows_the_pad_bindings() {
        let mut s = Settings::default();
        assert!(!s.gamepad.swap_confirm);
        s.gamepad.swap_confirm = true;
        s.sync_swap(true);
        assert_eq!(&s.game.key_bindings[18..20], &[13, 12]);
        s.game.key_bindings[18] = 12;
        s.sync_swap(false);
        assert!(!s.gamepad.swap_confirm);
    }

    #[test]
    fn the_esc_menu_words_go_back_to_the_same_settings() {
        let mut s = Settings::default();
        s.graphics.msaa = 4;
        s.graphics.smaa = 0;
        s.graphics.fxaa = true;
        s.graphics.texture_quality = 2;
        s.graphics.color_correction = false;
        s.graphics.anisotropy = 3;
        s.window.fullscreen = true;
        let words = s.esc_words();
        let mut back = Settings::default();
        for (n, &v) in words.iter().enumerate().skip(1) {
            if n != aerugo_sim::escmenu::setting::MUTE && n < 19 && !(3..5).contains(&n) {
                back.set_esc_word(n, v);
            }
        }
        assert_eq!(back.graphics, s.graphics);
        assert_eq!(back.window, s.window);
        assert_eq!(back.audio, s.audio);
        // Filtering past the menu's highest is kept by it.
        s.graphics.anisotropy = 16;
        let w = aerugo_sim::escmenu::setting::ANISOTROPY;
        assert_eq!(s.esc_words()[w], 4);
        s.set_esc_word(w, 4);
        assert_eq!(s.graphics.anisotropy, 16);
        s.set_esc_word(w, 2);
        assert_eq!(s.graphics.anisotropy, 2);
    }

    /// The remaster's presets as its settings words 11 to 18 (b7cbb8), through the Esc menu's words.
    #[test]
    fn presets_are_the_remasters() {
        let rows = [
            (Preset::Low, [0, 0, 2, 0, 1, 0, 0, 0]),
            (Preset::Medium, [2, 3, 1, 2, 1, 1, 1, 1]),
            (Preset::High, [4, 1, 0, 8, 1, 5, 1, 3]),
        ];
        for (p, words) in rows {
            let s = Settings { graphics: GraphicsSettings::default().with_preset(p), ..Settings::default() };
            assert_eq!(s.esc_words()[11..=18], words, "{p:?}");
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aerugo-settings-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn round_trip() {
        let dir = temp_dir("rt");
        let path = dir.join(SETTINGS_FILE);
        let mut s = Settings::default();
        s.window.fullscreen = true;
        s.graphics.frame_limit = 240;
        s.graphics.present_mode = "mailbox".into();
        s.game.voice = VoiceLanguage::Japanese;
        s.game.dir = Some(PathBuf::from("/games/ffx"));
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn missing_fields_take_defaults() {
        let s: Settings = toml::from_str("[graphics]\nframe_limit = 144\n").unwrap();
        assert_eq!(s.graphics.frame_limit, 144);
        assert_eq!(s.graphics.present_mode, "fifo");
        assert_eq!(s.window, WindowSettings::default());
    }

    #[test]
    fn presets() {
        let s = GraphicsSettings { render_scale: 150, ..GraphicsSettings::default() };
        assert_eq!(s.preset(), Some(Preset::High));
        for p in Preset::ALL {
            let set = s.with_preset(p);
            assert_eq!((set.preset(), set.render_scale), (Some(p), 150));
        }
        assert_eq!(GraphicsSettings { msaa: 4, ..s }.preset(), None);
    }

    #[test]
    fn broken_file_is_set_aside() {
        let dir = temp_dir("bad");
        let path = dir.join(SETTINGS_FILE);
        std::fs::write(&path, "this is = = not toml").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        assert!(path.with_extension("toml.bad").exists());
        assert!(!path.exists());
        std::fs::remove_dir_all(dir).ok();
    }
}
