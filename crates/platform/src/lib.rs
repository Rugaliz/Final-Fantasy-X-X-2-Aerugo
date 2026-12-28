//! Platform layer: SDL3 window and events, gamepads, user directories, frame pacing.

mod folders;
pub mod terminal;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};

pub mod pads;

pub use sdl3;

/// Window creation options.
#[derive(Debug, Clone)]
pub struct WindowConfig {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
    /// Makes the size from the room on the display, in place of `width` and `height`.
    pub fit: Option<fn((u32, u32)) -> (u32, u32)>,
}

/// SDL3 context, the main window and its event pump.
pub struct Platform {
    pub sdl: sdl3::Sdl,
    pub video: sdl3::VideoSubsystem,
    pub window: sdl3::video::Window,
    pub events: sdl3::EventPump,
}

impl std::fmt::Debug for Platform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Platform").field("window_id", &self.window.id()).finish_non_exhaustive()
    }
}

impl Platform {
    pub fn new(config: &WindowConfig) -> Result<Self> {
        let sdl = sdl3::init().map_err(|e| anyhow!("SDL init failed: {e}"))?;
        let video = sdl.video().map_err(|e| anyhow!("SDL video init failed: {e}"))?;
        let (width, height) = match config.fit {
            Some(fit) => Self::room(&video).map_or((config.width, config.height), fit),
            None => (config.width, config.height),
        };
        // (Full screen from a window that fits: one as large as the display is first squeezed between the system's bars, and
        // some window managers leave it at that size. A display's variable rate then never comes on.)
        let (width, height) = match (config.fullscreen, Self::room(&video)) {
            (true, Some(room)) => fitting((width, height), room),
            _ => (width, height),
        };
        let mut builder = video.window(&config.title, width, height);
        builder.vulkan().resizable().high_pixel_density().position_centered();
        let mut window = builder.build().context("creating the window")?;
        if config.fullscreen {
            window.set_fullscreen(true).map_err(|e| anyhow!("fullscreen: {e}"))?;
        }
        let events = sdl.event_pump().map_err(|e| anyhow!("SDL event pump: {e}"))?;
        video.text_input().start(&window);
        Ok(Self { sdl, video, window, events })
    }

    /// Vulkan instance extensions SDL needs for presenting to this window.
    pub fn vulkan_instance_extensions(&self) -> Result<Vec<String>> {
        self.window.vulkan_instance_extensions().map_err(|e| anyhow!("SDL Vulkan extensions: {e}"))
    }

    /// Drawable size in physical pixels.
    pub fn drawable_size(&self) -> (u32, u32) {
        self.window.size_in_pixels()
    }

    /// Ratio of physical pixels to logical units (HiDPI).
    pub fn display_scale(&self) -> f32 {
        self.window.display_scale()
    }

    pub fn set_fullscreen(&mut self, on: bool) -> Result<()> {
        self.window.set_fullscreen(on).map_err(|e| anyhow!("fullscreen: {e}"))
    }

    /// The window's size (its client area).
    pub fn set_window_size(&mut self, width: u32, height: u32) -> Result<()> {
        self.window.set_size(width, height).map_err(|e| anyhow!("window size: {e}"))
    }

    /// Whether the window covers its display, as a full-screen one has to (none when the display cannot be told).
    pub fn covers_display(&self) -> Option<bool> {
        let b = self.window.get_display().ok()?.get_bounds().ok()?;
        let (w, h) = self.window.size();
        Some(w >= b.width() && h >= b.height())
    }

    /// The window's client area made this large, in the middle of its display.
    pub fn center_window(&mut self, width: u32, height: u32) -> Result<()> {
        self.set_window_size(width, height)?;
        let middle = sdl3::video::WindowPos::Centered;
        if !self.window.set_position(middle, middle) {
            log::debug!("the window cannot be moved here");
        }
        Ok(())
    }

    /// The room on the first display, without the system's bars (none when it cannot be told).
    pub fn room(video: &sdl3::VideoSubsystem) -> Option<(u32, u32)> {
        let r = video.get_primary_display().ok()?.get_usable_bounds().ok()?;
        Some((r.width(), r.height()))
    }

    /// The room on the window's display.
    pub fn window_room(&self) -> Option<(u32, u32)> {
        let r = self.window.get_display().ok()?.get_usable_bounds().ok()?;
        Some((r.width(), r.height()))
    }

    /// How often the window's display shows a picture, in a second (none when it cannot be told).
    pub fn refresh_rate(&self) -> Option<f32> {
        let mode = self.window.get_display().ok()?.get_mode().ok()?;
        (mode.refresh_rate > 0.0).then_some(mode.refresh_rate)
    }

    /// The full screen modes of the window's display (width, height), as the system lists them.
    pub fn display_modes(&self) -> Vec<(u32, u32)> {
        let Ok(d) = self.window.get_display() else { return Vec::new() };
        d.get_fullscreen_modes()
            .map(|ms| ms.iter().map(|m| (m.w.max(0) as u32, m.h.max(0) as u32)).collect())
            .unwrap_or_default()
    }
}

/// A window's size that leaves some of the display's `room` free, its shape kept.
pub fn fitting((w, h): (u32, u32), room: (u32, u32)) -> (u32, u32) {
    let k = (room.0 as f32 * 0.85 / w.max(1) as f32).min(room.1 as f32 * 0.85 / h.max(1) as f32).min(1.0);
    ((w as f32 * k) as u32, (h as f32 * k) as u32)
}

/// The user's documents folder (where Windows games keep their saves).
pub fn documents_dir() -> Option<PathBuf> {
    folders::documents()
}

/// The user's folder of pictures.
pub fn pictures_dir() -> Option<PathBuf> {
    folders::pictures()
}

/// The name of Aerugo's folder among the user's settings, and the one it had before.
const FOLDER: &str = "ffx_x-2_aerugo";
const OLD_FOLDER: &str = "aerugo";
/// The folder next to the executable: with `--portable`, and when the user's own cannot be written.
const PORTABLE_FOLDER: &str = "aerugo-portable";

/// Whether the app runs portable (`--portable`: settings and saves next to the executable).
static PORTABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_portable(portable: bool) {
    PORTABLE.store(portable, std::sync::atomic::Ordering::Relaxed);
}

/// Show a folder in the system's file manager; it is made when it is not there.
pub fn open_folder(dir: &Path) -> std::result::Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.canonicalize().map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = path.to_string_lossy().replace('\\', "/");
    // (Windows writes a long path's mark before it.)
    let path = path.trim_start_matches("//?/").trim_start_matches('/');
    let mut url = String::from("file:///");
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => {
                url.push(b as char)
            }
            _ => url.push_str(&format!("%{b:02X}")),
        }
    }
    sdl3::url::open_url(&url).map_err(|e| format!("{}: {e}", dir.display()))
}

pub fn portable() -> bool {
    PORTABLE.load(std::sync::atomic::Ordering::Relaxed)
}

/// The folder chosen for the saves (none: Aerugo's own).
static SAVES: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

/// The folder the game saves into and loads from.
pub fn saves_dir() -> PathBuf {
    let chosen = SAVES.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    chosen.unwrap_or_else(own_saves_dir)
}

pub fn set_saves_dir(dir: Option<PathBuf>) {
    *SAVES.write().unwrap_or_else(std::sync::PoisonError::into_inner) = dir;
}

/// The folder of Aerugo's own saves.
pub fn own_saves_dir() -> PathBuf {
    user_dir().join("saves")
}

/// The folder of Aerugo's settings and saves, chosen once: the system's place for a program's settings (Linux:
/// `$XDG_CONFIG_HOME` or `~/.config`; Windows: `%APPDATA%`; macOS: `~/Library/Application Support`), else, when that cannot
/// be written, a folder next to the executable. What the folder's old name held is copied into it the first time.
pub fn user_dir() -> PathBuf {
    static CHOSEN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    CHOSEN
        .get_or_init(|| {
            let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from));
            let beside = exe.unwrap_or_else(|| PathBuf::from(".")).join(PORTABLE_FOLDER);
            choose_dir(folders::settings().filter(|_| !portable()), beside)
        })
        .clone()
}

/// The folder for what can be made again (translated shaders): the system's for caches (Linux: `$XDG_CACHE_HOME` or
/// `~/.cache`; Windows: `%LOCALAPPDATA%`), else a folder of the settings'.
pub fn cache_dir() -> PathBuf {
    let own = || user_dir().join("cache");
    if portable() {
        return own();
    }
    match folders::cache().map(|d| d.join(FOLDER)) {
        Some(d) if writable(&d).is_ok() => d,
        _ => own(),
    }
}

fn choose_dir(system: Option<PathBuf>, beside: PathBuf) -> PathBuf {
    let Some(system) = system else { return beside };
    let dir = system.join(FOLDER);
    let new = !dir.exists();
    if let Err(e) = writable(&dir) {
        log::warn!(
            "{} cannot be written ({e}); settings and saves go to {}",
            dir.display(),
            beside.display()
        );
        return beside;
    }
    let old = system.join(OLD_FOLDER);
    if new && old.is_dir() {
        match copy_dir(&old, &dir) {
            Ok(n) => log::info!("{n} files copied from {} to {}", old.display(), dir.display()),
            // (Half a copy would hide the saves left behind for good: the old folder stays in use.)
            Err(e) => {
                log::error!("copying {} to {}: {e}; the old folder is used", old.display(), dir.display());
                if let Err(e) = std::fs::remove_dir_all(&dir) {
                    log::error!("removing the unfinished copy {}: {e}", dir.display());
                }
                return old;
            }
        }
    }
    dir
}

/// The folder made, and a file written into it and taken away again.
pub fn writable(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let probe = dir.join(format!(".write-test-{}", std::process::id()));
    std::fs::write(&probe, b"")?;
    std::fs::remove_file(&probe)
}

/// The files of `from` (its folders' too) copied into `to`, their dates kept: how many.
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(to)?;
    let mut n = 0;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            n += copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
            let date = entry.metadata()?.modified()?;
            std::fs::File::options().write(true).open(&target)?.set_modified(date)?;
            n += 1;
        }
    }
    Ok(n)
}

/// Caps the frame rate by sleeping until the next frame deadline. Sleeps coarsely, then spins the last
/// stretch for accuracy. A limit of `None` disables it.
#[derive(Debug, Clone)]
pub struct FrameLimiter {
    limit_hz: Option<u32>,
    next: Option<Instant>,
}

const SPIN_MARGIN: Duration = Duration::from_micros(1500);

impl FrameLimiter {
    pub fn new(limit_hz: Option<u32>) -> Self {
        Self { limit_hz: limit_hz.filter(|&hz| hz > 0), next: None }
    }

    pub fn set_limit(&mut self, limit_hz: Option<u32>) {
        let limit_hz = limit_hz.filter(|&hz| hz > 0);
        if limit_hz != self.limit_hz {
            self.limit_hz = limit_hz;
            self.next = None;
        }
    }

    pub fn limit(&self) -> Option<u32> {
        self.limit_hz
    }

    /// Call once per frame, before starting the frame's work.
    pub fn wait(&mut self) {
        let Some(hz) = self.limit_hz else { return };
        let period = Duration::from_nanos(1_000_000_000 / hz as u64);
        let now = Instant::now();
        let target = match self.next {
            // If we fell more than a frame behind, restart the schedule instead of bursting.
            Some(t) if t + period > now => t,
            _ => now,
        };
        if target > now + SPIN_MARGIN {
            std::thread::sleep(target - now - SPIN_MARGIN);
        }
        while Instant::now() < target {
            std::hint::spin_loop();
        }
        self.next = Some(target + period);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aerugo-platform-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_window_leaves_room() {
        assert_eq!(fitting((3440, 1440), (3440, 1400)), (2842, 1190));
        assert_eq!(fitting((1280, 720), (3440, 1400)), (1280, 720));
    }

    #[test]
    fn the_old_folder_is_copied_once_and_left_alone() {
        let root = temp_dir("move");
        let old = root.join(OLD_FOLDER);
        std::fs::create_dir_all(old.join("saves")).unwrap();
        std::fs::write(old.join("settings.toml"), "a").unwrap();
        std::fs::write(old.join("saves/ffx_001"), "save").unwrap();
        let date = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        std::fs::File::options()
            .write(true)
            .open(old.join("saves/ffx_001"))
            .unwrap()
            .set_modified(date)
            .unwrap();
        let dir = choose_dir(Some(root.clone()), root.join("beside"));
        assert_eq!(dir, root.join(FOLDER));
        assert_eq!(std::fs::read(dir.join("saves/ffx_001")).unwrap(), b"save");
        assert_eq!(std::fs::metadata(dir.join("saves/ffx_001")).unwrap().modified().unwrap(), date);
        // Later changes to the old folder are not taken again, and it is still there.
        std::fs::write(old.join("settings.toml"), "b").unwrap();
        assert_eq!(choose_dir(Some(root.clone()), root.join("beside")), dir);
        assert_eq!(std::fs::read(dir.join("settings.toml")).unwrap(), b"a");
        assert!(old.join("saves/ffx_001").exists());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_place_that_cannot_be_written_gives_the_folder_beside_the_executable() {
        let root = temp_dir("locked");
        // (A file where the folder should be: it cannot be made, whoever runs the test.)
        std::fs::write(root.join(FOLDER), "").unwrap();
        assert_eq!(choose_dir(Some(root.clone()), root.join("beside")), root.join("beside"));
        assert_eq!(choose_dir(None, root.join("beside")), root.join("beside"));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn limiter_holds_the_rate() {
        let mut l = FrameLimiter::new(Some(200));
        let start = Instant::now();
        for _ in 0..41 {
            l.wait();
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        assert!((195.0..260.0).contains(&ms), "40 frames at 200 Hz took {ms:.1} ms");
    }

    #[test]
    fn unlimited_does_not_wait() {
        let mut l = FrameLimiter::new(None);
        let start = Instant::now();
        for _ in 0..1000 {
            l.wait();
        }
        assert!(start.elapsed() < Duration::from_millis(50));
        assert_eq!(FrameLimiter::new(Some(0)).limit(), None);
    }
}

/// A moment as the local calendar has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
}

/// `t` in local time (SDL's calendar: the system's time zone).
pub fn local_time(t: std::time::SystemTime) -> Option<LocalTime> {
    let nanos = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    let ticks = i64::try_from(nanos).ok()?;
    let mut dt = sdl3::sys::time::SDL_DateTime::default();
    // SAFETY: SDL_TimeToDateTime only writes the date-time it is given, which lives through the call.
    let ok = unsafe { sdl3::sys::time::SDL_TimeToDateTime(ticks, &mut dt, true) };
    ok.then_some(LocalTime {
        year: dt.year,
        month: dt.month,
        day: dt.day,
        hour: dt.hour,
        minute: dt.minute,
        second: dt.second,
    })
}
