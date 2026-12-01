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
    /// Anisotropic filtering, in samples (1 = off; the remaster's high setting is 4).
    pub anisotropy: u32,
    /// The remaster's SMAA quality (0 off, 1–4).
    pub smaa: u32,
    pub glow: bool,
    pub motion_blur: bool,
    /// Motion blended between the game's 30 steps a second.
    pub smooth_motion: bool,
    /// The 3D picture's size in percent of the window's.
    pub render_scale: u32,
    /// Keep the whole picture 16:9, with black bars in windows of another shape.
    pub wide_bars: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    /// Zoom applied on top of the display scale.
    pub scale: f32,
    /// The asset viewer tab shown last.
    pub viewer_tab: String,
}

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
    pub voice: VoiceLanguage,
    pub music: MusicSet,
    /// Text language code (us, jp, de, fr, it, es, kr, cn, ch).
    pub text_language: String,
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
            render_scale: 100,
            wide_bars: false,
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
    /// These settings with a preset's quality. (The remaster's medium uses FXAA, which Aerugo does not have: SMAA's
    /// lowest stands for it. Best is High with 16× filtering.)
    pub fn with_preset(&self, p: Preset) -> GraphicsSettings {
        let (anisotropy, shadow, msaa, smaa, sharpen, hdao) = match p {
            Preset::Low => (1, 0, 1, 0, false, 0),
            Preset::Medium => (2, 3, 2, 1, true, 1),
            Preset::High => (4, 1, 8, 4, true, 3),
            Preset::Best => (16, 1, 8, 4, true, 3),
        };
        GraphicsSettings { anisotropy, shadow, msaa, smaa, sharpen, hdao, ..self.clone() }
    }

    /// The preset these settings are, if any.
    pub fn preset(&self) -> Option<Preset> {
        Preset::ALL.into_iter().find(|&p| self.with_preset(p) == *self)
    }

    pub fn picture(&self) -> aerugo_gfx::PictureSettings {
        aerugo_gfx::PictureSettings {
            anisotropy: self.anisotropy.clamp(1, 16),
            smaa: self.smaa.min(4),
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
        }
    }
}

impl Settings {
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
