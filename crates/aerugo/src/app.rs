//! The main loop: events, simulation, egui and rendering.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use aerugo_debug_ui::widgets::FrameTimeGraph;
use aerugo_debug_ui::{EguiSdl, egui};
use aerugo_gfx::{ContextOptions, EguiFrame, FrameInput, PresentMode, Quad, Renderer};
use aerugo_platform::pads::{Pads, Presses, VirtualPad, bit};
use aerugo_platform::sdl3;
use aerugo_platform::sdl3::event::{Event, WindowEvent};
use aerugo_platform::sdl3::keyboard::{Keycode, Mod};
use aerugo_platform::{FrameLimiter, Platform, WindowConfig};
use aerugo_vfs::{GameId, Install, Language};
use anyhow::Result;

use crate::launcher::{EntryStatus, InstallSource, Launcher, LauncherAction, entry_status};
use crate::scene::SceneState;
use crate::settings::{GraphicsSettings, MusicSet, Preset, Settings, VoiceLanguage};
use crate::viewer::{Viewer, ViewerAction};

const FRAME_LIMIT_PRESETS: [u32; 8] = [0, 30, 60, 120, 144, 165, 240, 360];

/// Start-up choices resolved from the command line and settings.
#[derive(Debug, Clone)]
pub struct StartOptions {
    pub settings_path: PathBuf,
    /// Settings as stored in the file.
    pub file_settings: Settings,
    /// Settings with command-line overrides applied; these are what the session uses.
    pub settings: Settings,
    pub install: Option<(Install, InstallSource)>,
    pub notice: Option<String>,
    pub test_scene: bool,
    /// Open the asset viewer instead of the launcher.
    pub viewer: bool,
    /// Open the viewer's field runner on this event.
    pub field: Option<String>,
    /// Open FFX-2's game screen on this event.
    pub ffx2_field: Option<String>,
    /// Start a new game of FFX on the game screen.
    pub new_game: bool,
    /// A save file of the original release to continue from on the game screen.
    pub load_steam: Option<std::path::PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Launcher,
    TestScene,
    Viewer,
}

/// Renderer facts shown in the UI, copied once per frame.
#[derive(Debug, Clone)]
struct RenderInfo {
    device: String,
    extent: (u32, u32),
    format: String,
    present_mode: PresentMode,
    available: Vec<PresentMode>,
}

/// State the egui code reads and edits.
#[derive(Debug)]
struct UiState {
    screen: Screen,
    launcher: Launcher,
    scene: SceneState,
    viewer: Option<Viewer>,
    settings: Settings,
    show_debug: bool,
    show_settings: bool,
    /// A gamepad is there: a window that opens takes the focus.
    pad_focus: bool,
    graph: FrameTimeGraph,
    last_frame_ms: f32,
}

#[derive(Debug, Clone, PartialEq)]
enum Action {
    Launcher(LauncherAction),
    BackToLauncher,
}

/// Fields drop in declaration order: GPU objects (including the window surface) first, then egui (which owns an
/// SDL cursor), and the SDL platform last.
pub struct App {
    /// The display's full screen modes (read once, for the Esc menu's resolutions).
    display_modes: Option<Vec<(u32, u32)>>,
    renderer: Renderer,
    egui: EguiSdl,
    limiter: FrameLimiter,
    quads: Vec<Quad>,
    ui: UiState,
    /// Settings as last applied, to detect edits.
    applied: Settings,
    /// Effective settings at start (file plus command-line overrides).
    launch: Settings,
    /// The settings file as it was at start; untouched command-line overrides keep these values.
    launch_file: Settings,
    /// Settings as last written to the file.
    saved: Settings,
    settings_path: PathBuf,
    last_save: Instant,
    last_frame: Instant,
    /// `AERUGO_FRAME_LOG`: each second's frame times (the whole frame, the UI and game step, the render) logged.
    frame_log: Option<FrameLog>,
    quit: bool,
    cjk_fonts: bool,
    pads: Option<Pads>,
    pad_presses: Presses,
    /// The keyboard's keys held (as SDL reports them; the game reads them through the remaster's bindings).
    keys_held: std::collections::HashSet<aerugo_platform::sdl3::keyboard::Scancode>,
    /// `AERUGO_PAD`: a pad played by a script.
    pad_script: Option<PadScript>,
    platform: Platform,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App").field("renderer", &self.renderer).finish_non_exhaustive()
    }
}

impl App {
    pub fn new(opts: StartOptions) -> Result<Self> {
        let start_in_viewer = opts.viewer;
        let new_game = opts.new_game;
        let load_steam = opts.load_steam.clone();
        let start_field = opts.field.clone();
        let settings = opts.settings;
        let platform = Platform::new(&WindowConfig {
            title: "Aerugo".into(),
            width: settings.window.width.max(640),
            height: settings.window.height.max(360),
            fullscreen: settings.window.fullscreen,
        })?;
        let present_mode =
            PresentMode::from_name(&settings.graphics.present_mode).unwrap_or(PresentMode::Fifo);
        let gpu = Some(settings.graphics.gpu.clone()).filter(|g| !g.is_empty());
        let extensions = platform.vulkan_instance_extensions()?;
        let mut renderer = Renderer::new(
            &platform.window,
            &extensions,
            platform.drawable_size(),
            present_mode,
            &ContextOptions {
                validation: settings.graphics.validation,
                preferred_gpu: gpu,
                deep_colour: settings.graphics.deep_colour,
            },
        )?;
        log::info!("renderer ready on {}", renderer.device_name());
        match renderer.set_msaa(settings.graphics.msaa) {
            Ok(n) => log::info!("3D view multisampling: {n}×"),
            Err(e) => log::warn!("multisampling: {e:#}"),
        }
        renderer.set_sharpen(settings.graphics.sharpen);
        renderer.set_hdao(settings.graphics.hdao);
        renderer.set_brightness(settings.graphics.brightness);
        renderer.set_shadow(settings.graphics.shadow);
        renderer.set_picture(settings.graphics.picture());

        let mut egui = EguiSdl::new();
        egui.ui_scale = settings.ui.scale;
        let mut launcher = Launcher::new(opts.install);
        launcher.notice = opts.notice;
        let ui = UiState {
            screen: if opts.test_scene { Screen::TestScene } else { Screen::Launcher },
            launcher,
            scene: SceneState::new(),
            viewer: None,
            settings: settings.clone(),
            show_debug: opts.test_scene,
            show_settings: false,
            pad_focus: false,
            graph: FrameTimeGraph::default(),
            last_frame_ms: 0.0,
        };
        let pads = Pads::new(&platform.sdl).map_err(|e| log::warn!("{e:#}")).ok();
        let mut app = Self {
            pads,
            pad_presses: Presses::default(),
            keys_held: Default::default(),
            pad_script: PadScript::from_env(),
            platform,
            egui,
            limiter: FrameLimiter::new(Some(settings.graphics.frame_limit)),
            quads: Vec::new(),
            ui,
            applied: settings.clone(),
            launch: settings,
            launch_file: opts.file_settings.clone(),
            saved: opts.file_settings,
            settings_path: opts.settings_path,
            last_save: Instant::now(),
            display_modes: None,
            last_frame: Instant::now(),
            frame_log: std::env::var_os("AERUGO_FRAME_LOG").map(|_| FrameLog::default()),
            quit: false,
            cjk_fonts: false,
            renderer,
        };
        let ffx_ready = entry_status(app.ui.launcher.current(), GameId::Ffx) == EntryStatus::Ready;
        if let Some(place) = opts.ffx2_field {
            app.open_game();
            if let Some(Err(e)) = app.ui.viewer.as_mut().map(|v| v.open_ffx2(&place)) {
                log::error!("{e}");
                app.ui.viewer = None;
                app.ui.screen = Screen::Launcher;
                app.ui.launcher.notice = Some(e);
            }
        } else if let Some(path) = load_steam.filter(|_| ffx_ready) {
            app.open_game();
            let started = std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|d| app.ui.viewer.as_mut().map_or(Ok(()), |v| v.continue_from_steam(&d)));
            if let Err(e) = started {
                log::warn!("{}: {e}", path.display());
            }
        } else if new_game && ffx_ready {
            app.open_game();
            // With an event named too, the game screen starts there instead of the title (for testing).
            if let (Some(v), Some(event)) = (app.ui.viewer.as_mut(), start_field.clone()) {
                v.open_field(event);
            }
        } else if start_in_viewer {
            app.open_viewer();
            if let (Some(v), Some(event)) = (app.ui.viewer.as_mut(), start_field) {
                v.open_field(event);
            }
        }
        Ok(app)
    }

    pub fn run(&mut self) -> Result<()> {
        while !self.quit {
            self.limiter.wait();
            self.renderer.wait_shown();
            let now = Instant::now();
            let elapsed = now - self.last_frame;
            self.last_frame = now;
            self.ui.last_frame_ms = elapsed.as_secs_f32() * 1000.0;
            self.ui.graph.push(self.ui.last_frame_ms);

            self.handle_events();
            self.pad_frame(elapsed.as_secs_f32());
            // The keyboard as the game reads it (with or without a pad).
            if let Some(v) = &mut self.ui.viewer {
                v.set_keys(&self.keys_held);
            }
            // The Esc menu's settings words: what it changed goes into the settings (saved with them), and it
            // starts from them.
            if let Some(v) = &mut self.ui.viewer {
                let resolution = self.ui.settings.window.width << 16 | self.ui.settings.window.height;
                for (n, value) in v.take_setting_changes() {
                    log::info!("the Esc menu sets settings word {n} to {value}");
                    self.ui.settings.set_esc_word(n, value);
                }
                // A new resolution sizes the window (62bf00; full screen keeps the desktop's).
                let w = &self.ui.settings.window;
                if w.width << 16 | w.height != resolution
                    && !w.fullscreen
                    && let Err(e) = self.platform.set_window_size(w.width, w.height)
                {
                    log::warn!("{e:#}");
                }
                aerugo_sim::button_icons::set_bindings(&self.ui.settings.game.key_bindings);
                let mut modes =
                    self.display_modes.get_or_insert_with(|| self.platform.display_modes()).clone();
                // (A display that names none, as SDL's offscreen one: the size in use, for the video page's rows
                // go by their place.)
                if modes.is_empty() {
                    modes.push((self.ui.settings.window.width, self.ui.settings.window.height));
                }
                v.set_esc_settings(self.ui.settings.esc_words(), modes);
            }
            // The game's Config has the soundtrack too: its choice is the setting from then on.
            if let Some(original) = self.ui.viewer.as_mut().and_then(Viewer::take_music_choice) {
                self.ui.settings.game.music = if original { MusicSet::Original } else { MusicSet::Arranged };
            }
            let settings = &self.ui.settings;
            if let Some(v) = &mut self.ui.viewer {
                v.set_audio(
                    settings.audio.volumes(),
                    settings.game.voice == VoiceLanguage::Japanese,
                    settings.game.music == MusicSet::Original,
                );
            }
            self.renderer.resize(self.platform.drawable_size());

            self.quads.clear();
            if self.ui.screen == Screen::TestScene {
                // The square the scene lives in, so letterboxing is visible.
                self.quads.push(Quad {
                    center: [0.0, 0.0],
                    half_size: [1.0, 1.0],
                    rotation: 0.0,
                    color: [0.07, 0.07, 0.09, 1.0],
                });
                let mut items = Vec::new();
                self.ui.scene.update(elapsed, &mut items);
                self.quads.extend(items);
            }

            let info = self.render_info();
            let clipboard = self.platform.video.clipboard();
            let mouse = self.platform.sdl.mouse();
            let mut actions = Vec::new();
            let ui_state = &mut self.ui;
            let renderer = &mut self.renderer;
            let ui_start = Instant::now();
            let mut frame = self.egui.run(&self.platform.window, &mouse, &clipboard, |ui| {
                draw_ui(ui, ui_state, renderer, &info, &mut actions);
            });
            let ui_time = ui_start.elapsed();
            for action in actions {
                self.handle_action(action);
            }

            let render_start = Instant::now();
            let presented = self.renderer.render(&FrameInput {
                clear_color: [0.03, 0.03, 0.04, 1.0],
                quads: &self.quads,
                egui: Some(EguiFrame {
                    textures: &frame.textures,
                    primitives: &frame.primitives,
                    pixels_per_point: frame.pixels_per_point,
                }),
            });
            // Texture changes were applied by the renderer (or must be dropped with an error); egui requires an
            // explicit acknowledgement either way.
            frame.textures.clear();
            if let Some(log) = &mut self.frame_log {
                log.add(elapsed, ui_time, render_start.elapsed());
            }
            let presented = presented?;
            if !presented && self.platform.drawable_size().0 == 0 {
                std::thread::sleep(Duration::from_millis(16)); // Minimized
            }
            self.apply_settings();
        }
        self.remember_window_size();
        self.save_settings();
        Ok(())
    }

    fn render_info(&self) -> RenderInfo {
        let sc = self.renderer.swapchain();
        RenderInfo {
            device: self.renderer.device_name().to_owned(),
            extent: (sc.extent.width, sc.extent.height),
            format: format!("{:?}", sc.format),
            present_mode: sc.present_mode,
            available: sc.available_modes.clone(),
        }
    }

    fn handle_events(&mut self) {
        let events: Vec<Event> = self.platform.events.poll_iter().collect();
        for event in events {
            if EguiSdl::is_paste(&event)
                && let Ok(text) = self.platform.video.clipboard().clipboard_text()
            {
                self.egui.paste(text);
            }
            let egui_wants = self.egui.handle_event(&event);
            if let Some(pads) = &mut self.pads {
                pads.handle_event(&event);
            }
            match event {
                Event::Quit { .. } | Event::Window { win_event: WindowEvent::CloseRequested, .. } => {
                    self.quit = true;
                }
                Event::KeyDown { keycode, scancode, keymod, repeat: false, .. } => {
                    if let Some(s) = scancode {
                        self.keys_held.insert(s);
                    }
                    let alt = keymod.intersects(Mod::LALTMOD | Mod::RALTMOD);
                    match keycode {
                        Some(Keycode::F3) => self.ui.show_debug = !self.ui.show_debug,
                        Some(Keycode::F11) => {
                            self.ui.settings.window.fullscreen = !self.ui.settings.window.fullscreen
                        }
                        Some(Keycode::Return) if alt => {
                            self.ui.settings.window.fullscreen = !self.ui.settings.window.fullscreen;
                        }
                        Some(Keycode::Escape) if !egui_wants => self.escape(),
                        _ => {}
                    }
                }
                Event::KeyUp { scancode: Some(s), .. } => {
                    self.keys_held.remove(&s);
                }
                Event::Window { win_event: WindowEvent::FocusLost, .. } => self.keys_held.clear(),
                _ => {}
            }
        }
    }

    /// Escape: the settings close, else the game screen takes it (its pause menu, or past a movie), else a viewer is
    /// left.
    fn escape(&mut self) {
        if self.ui.show_settings {
            self.ui.show_settings = false;
            if let Some(v) = &mut self.ui.viewer {
                v.ignore_escape();
            }
        } else if self.ui.screen != Screen::Launcher && !self.ui.viewer.as_ref().is_some_and(|v| v.is_game())
        {
            self.handle_action(Action::BackToLauncher);
        }
    }

    /// The gamepad: its buttons stand for the keys of the launcher, the menus and the game's windows; the game screen
    /// takes the buttons and sticks themselves too, and its vibration drives the motors.
    fn pad_frame(&mut self, dt: f32) {
        if let Some(script) = &mut self.pad_script {
            script.play();
        }
        let Some(pads) = &mut self.pads else { return };
        let settings = &self.ui.settings.gamepad;
        let mut state = pads.state();
        state.buttons = crate::keys::pad_buttons(state.held);
        let game = self.ui.viewer.as_ref().filter(|v| v.is_game());
        let levels = game.map(|v| v.vibration()).filter(|_| settings.vibration).unwrap_or_default();
        // (The event step hands both levels on doubled.)
        pads.rumble(levels[0].saturating_mul(2), levels[1].saturating_mul(2));
        // The left stick moves through menus; on the game screen otherwise it is the game's own.
        let menus = self.ui.show_settings || game.is_none_or(|v| v.takes_directions());
        let mut buttons = state.buttons;
        if menus {
            buttons |= state.stick_directions();
        }
        let (released, pressed) = self.pad_presses.step(buttons, dt);
        let game_start = !self.ui.show_settings && self.ui.viewer.as_ref().is_some_and(|v| v.takes_start());
        for (bit, key) in PAD_KEYS {
            // (On the game screen Start is the game's pause, not the app's Escape.)
            if bit == bit::START && game_start {
                continue;
            }
            if released & bit != 0 {
                self.egui.push_key(key, false);
            }
            if pressed & bit != 0 {
                // (Cancel closes a list of the settings, then the settings, and nothing under them.)
                if bit == bit::CANCEL && self.ui.show_settings {
                    if egui::Popup::is_any_open(&self.egui.ctx) {
                        self.egui.push_key(egui::Key::Escape, true);
                        self.egui.push_key(egui::Key::Escape, false);
                        if let Some(v) = &mut self.ui.viewer {
                            v.ignore_escape();
                        }
                    } else {
                        self.ui.show_settings = false;
                    }
                    continue;
                }
                if bit == bit::START {
                    self.escape();
                }
                self.egui.push_key(key, true);
            }
        }
        self.ui.pad_focus = state.connected;
        if let Some(v) = &mut self.ui.viewer {
            v.set_pad(state, pressed, self.ui.show_settings);
        }
    }

    fn handle_action(&mut self, action: Action) {
        match action {
            Action::BackToLauncher => {
                self.ui.screen = Screen::Launcher;
                if let Some(mut v) = self.ui.viewer.take() {
                    v.close(&mut self.renderer);
                }
            }
            Action::Launcher(a) => match a {
                LauncherAction::StartGame(game) => {
                    let status = entry_status(self.ui.launcher.current(), game);
                    if status == EntryStatus::Ready && game == GameId::Ffx {
                        self.open_game();
                    } else {
                        self.ui.launcher.notice = Some(format!("{}: {}", game.title(), status.describe()));
                    }
                }
                LauncherAction::OpenTestScene => {
                    self.ui.scene = SceneState::new();
                    self.ui.screen = Screen::TestScene;
                    self.ui.show_debug = true;
                }
                LauncherAction::OpenViewer => self.open_viewer(),
                LauncherAction::OpenSettings => self.ui.show_settings = true,
                LauncherAction::UseFolder(dir) => {
                    let install = Install::inspect(dir);
                    if install.is_usable() {
                        self.ui.settings.game.dir = Some(install.root.clone());
                        self.ui.launcher.notice = None;
                    } else {
                        self.ui.launcher.notice =
                            Some(format!("No game data found in {}", install.root.display()));
                    }
                    self.ui.launcher.set_install(install, InstallSource::Manual);
                }
                LauncherAction::Rescan => {
                    let found = crate::launcher::choose_install(
                        None,
                        self.ui.settings.game.dir.clone(),
                        aerugo_vfs::install::discover,
                    );
                    match found {
                        Some((install, source)) => {
                            self.ui.launcher.notice = None;
                            self.ui.launcher.set_install(install, source);
                        }
                        None => {
                            self.ui.launcher.notice = Some("No install found in any Steam library.".into())
                        }
                    }
                }
                LauncherAction::Quit => self.quit = true,
            },
        }
    }

    /// Start a new game of FFX on the game screen.
    fn open_game(&mut self) {
        if !self.cjk_fonts {
            aerugo_debug_ui::fonts::add_cjk_fallbacks(&self.egui.ctx);
            self.cjk_fonts = true;
        }
        let lang = Language::from_code(&self.ui.settings.game.text_language).unwrap_or(Language::English);
        let japanese = self.ui.settings.game.voice == VoiceLanguage::Japanese;
        let original = self.ui.settings.game.music == MusicSet::Original;
        self.ui.viewer = Some(Viewer::open_game(
            self.ui.launcher.current(),
            lang,
            &self.platform.sdl,
            japanese,
            original,
            self.ui.settings.game.skip_intro,
        ));
        self.ui.screen = Screen::Viewer;
    }

    fn open_viewer(&mut self) {
        if !self.cjk_fonts {
            aerugo_debug_ui::fonts::add_cjk_fallbacks(&self.egui.ctx);
            self.cjk_fonts = true;
        }
        let lang = Language::from_code(&self.ui.settings.game.text_language).unwrap_or(Language::English);
        let japanese = self.ui.settings.game.voice == VoiceLanguage::Japanese;
        let original = self.ui.settings.game.music == MusicSet::Original;
        self.ui.viewer = Some(Viewer::open(
            self.ui.launcher.current(),
            lang,
            &self.platform.sdl,
            japanese,
            original,
            &self.ui.settings.ui.viewer_tab,
        ));
        self.ui.screen = Screen::Viewer;
    }

    /// Apply settings the user edited this frame.
    fn apply_settings(&mut self) {
        let swap_changed = self.ui.settings.gamepad.swap_confirm != self.applied.gamepad.swap_confirm;
        self.ui.settings.sync_swap(swap_changed);
        let new = self.ui.settings.clone();
        let old = &self.applied;
        if new.window.fullscreen != old.window.fullscreen
            && let Err(e) = self.platform.set_fullscreen(new.window.fullscreen)
        {
            log::warn!("{e:#}");
        }
        if new.graphics.present_mode != old.graphics.present_mode
            && let Some(mode) = PresentMode::from_name(&new.graphics.present_mode)
        {
            self.renderer.set_present_mode(mode);
        }
        if new.graphics.frame_limit != old.graphics.frame_limit {
            self.limiter.set_limit(Some(new.graphics.frame_limit));
        }
        if new.graphics.msaa != old.graphics.msaa
            && let Err(e) = self.renderer.set_msaa(new.graphics.msaa)
        {
            log::warn!("multisampling: {e:#}");
        }
        if new.graphics.sharpen != old.graphics.sharpen {
            self.renderer.set_sharpen(new.graphics.sharpen);
        }
        if new.graphics.hdao != old.graphics.hdao {
            self.renderer.set_hdao(new.graphics.hdao);
        }
        if new.graphics.brightness != old.graphics.brightness {
            self.renderer.set_brightness(new.graphics.brightness);
        }
        if new.graphics.shadow != old.graphics.shadow {
            self.renderer.set_shadow(new.graphics.shadow);
        }
        self.renderer.set_picture(new.graphics.picture());
        if (new.graphics.texture_quality, new.graphics.texture_enlarge)
            != (old.graphics.texture_quality, old.graphics.texture_enlarge)
            && let Some(v) = &self.ui.viewer
        {
            v.reload_textures(&mut self.renderer);
        }
        if new.ui.scale != old.ui.scale {
            self.egui.ui_scale = new.ui.scale;
        }
        self.applied = new;
        if self.last_save.elapsed() > Duration::from_secs(1) {
            self.save_settings();
        }
    }

    fn remember_window_size(&mut self) {
        if !self.ui.settings.window.fullscreen {
            let (w, h) = self.platform.window.size();
            self.ui.settings.window.width = w;
            self.ui.settings.window.height = h;
        }
    }

    fn save_settings(&mut self) {
        self.last_save = Instant::now();
        let to_save = without_untouched_overrides(&self.ui.settings, &self.launch, &self.launch_file);
        if to_save == self.saved {
            return;
        }
        match to_save.save(&self.settings_path) {
            Ok(()) => self.saved = to_save,
            Err(e) => log::warn!("saving settings: {e:#}"),
        }
    }
}

/// Settings to write: command-line overrides the user did not change in the UI keep their file value.
fn without_untouched_overrides(current: &Settings, launch: &Settings, file: &Settings) -> Settings {
    fn keep<T: Clone + PartialEq>(cur: &T, launch: &T, file: &T) -> T {
        if cur == launch { file.clone() } else { cur.clone() }
    }
    let mut out = current.clone();
    out.window.fullscreen =
        keep(&current.window.fullscreen, &launch.window.fullscreen, &file.window.fullscreen);
    out.graphics = crate::settings::GraphicsSettings {
        present_mode: keep(
            &current.graphics.present_mode,
            &launch.graphics.present_mode,
            &file.graphics.present_mode,
        ),
        frame_limit: keep(
            &current.graphics.frame_limit,
            &launch.graphics.frame_limit,
            &file.graphics.frame_limit,
        ),
        gpu: keep(&current.graphics.gpu, &launch.graphics.gpu, &file.graphics.gpu),
        validation: keep(
            &current.graphics.validation,
            &launch.graphics.validation,
            &file.graphics.validation,
        ),
        msaa: keep(&current.graphics.msaa, &launch.graphics.msaa, &file.graphics.msaa),
        sharpen: keep(&current.graphics.sharpen, &launch.graphics.sharpen, &file.graphics.sharpen),
        hdao: keep(&current.graphics.hdao, &launch.graphics.hdao, &file.graphics.hdao),
        brightness: keep(
            &current.graphics.brightness,
            &launch.graphics.brightness,
            &file.graphics.brightness,
        ),
        shadow: keep(&current.graphics.shadow, &launch.graphics.shadow, &file.graphics.shadow),
        // (No command-line option changes the others.)
        ..current.graphics.clone()
    };
    out.game.dir = keep(&current.game.dir, &launch.game.dir, &file.game.dir);
    out
}

fn draw_ui(
    ui: &mut egui::Ui,
    state: &mut UiState,
    renderer: &mut Renderer,
    info: &RenderInfo,
    actions: &mut Vec<Action>,
) {
    let ctx = ui.ctx().clone();
    match state.screen {
        Screen::Launcher => {
            state.launcher.pad = state.pad_focus && !state.show_settings;
            if let Some(a) = state.launcher.ui(ui) {
                actions.push(Action::Launcher(a));
            }
        }
        Screen::Viewer => {
            if let Some(viewer) = &mut state.viewer {
                match viewer.ui(ui, renderer) {
                    Some(ViewerAction::Back) => actions.push(Action::BackToLauncher),
                    Some(ViewerAction::Settings) => state.show_settings = true,
                    None => {}
                }
                if state.settings.ui.viewer_tab != viewer.tab_name() {
                    state.settings.ui.viewer_tab = viewer.tab_name().to_owned();
                }
            }
        }
        Screen::TestScene => {
            egui::Panel::top("scene-bar").show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("< Launcher").clicked() {
                        actions.push(Action::BackToLauncher);
                    }
                    ui.label(
                        "Timing test scene: 30 Hz simulation, drawn at display rate. F3 toggles the panel.",
                    );
                });
            });
        }
    }

    if state.show_debug {
        let mut open = true;
        egui::Window::new("Debug").open(&mut open).default_pos([16.0, 64.0]).default_width(340.0).show(
            &ctx,
            |ui| {
                let avg = state.graph.average_ms();
                let fps = if avg > 0.0 { 1000.0 / avg } else { 0.0 };
                ui.monospace(format!("{fps:6.1} fps  {avg:5.2} ms  max {:5.2} ms", state.graph.max_ms()));
                state.graph.ui(ui);
                ui.separator();
                present_mode_combo(ui, &mut state.settings, info);
                frame_limit_combo(ui, &mut state.settings);
                if state.screen == Screen::TestScene {
                    ui.separator();
                    state.scene.controls_ui(ui);
                }
                ui.separator();
                egui::CollapsingHeader::new("Renderer").default_open(false).show(ui, |ui| {
                    ui.label(format!("GPU: {}", info.device));
                    ui.label(format!("Swapchain: {}×{} {}", info.extent.0, info.extent.1, info.format));
                    ui.label(format!("Present mode: {}", info.present_mode.label()));
                });
            },
        );
        state.show_debug = open;
    }

    if state.show_settings {
        let mut open = true;
        // (Over the game screen's pause menu.)
        egui::Window::new("Settings")
            .open(&mut open)
            .collapsible(false)
            .default_size([400.0, 760.0])
            .order(egui::Order::Foreground)
            .vscroll(true)
            .show(&ctx, |ui| settings_ui(ui, &mut state.settings, info, state.pad_focus));
        state.show_settings = open;
    }
}

fn present_mode_combo(ui: &mut egui::Ui, settings: &mut Settings, info: &RenderInfo) {
    let current = PresentMode::from_name(&settings.graphics.present_mode).unwrap_or(PresentMode::Fifo);
    egui::ComboBox::from_label("Presentation").selected_text(current.label()).show_ui(ui, |ui| {
        for mode in PresentMode::ALL {
            let available = info.available.contains(&mode);
            let mut text = mode.label().to_owned();
            if !available {
                text.push_str(" (unsupported)");
            }
            let response = ui.add_enabled(available, egui::Button::selectable(mode == current, text));
            if response.clicked() {
                settings.graphics.present_mode = mode.name().into();
            }
        }
    });
}

fn frame_limit_combo(ui: &mut egui::Ui, settings: &mut Settings) {
    let label = |hz: u32| if hz == 0 { "Uncapped".to_owned() } else { format!("{hz} Hz") };
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("frame-limit")
            .selected_text(label(settings.graphics.frame_limit))
            .show_ui(ui, |ui| {
                for hz in FRAME_LIMIT_PRESETS {
                    ui.selectable_value(&mut settings.graphics.frame_limit, hz, label(hz));
                }
            });
        ui.add(egui::DragValue::new(&mut settings.graphics.frame_limit).range(0..=1000).suffix(" Hz"));
        ui.label("Frame limit");
    });
}

/// With a gamepad, the focus goes to this widget when nothing in this window's layer has it.
pub fn take_focus(ui: &egui::Ui, widget: &egui::Response, pad: bool) {
    let id = egui::Id::new("pad-focus-layer");
    let layer = ui.layer_id();
    let seen = ui.data(|d| d.get_temp::<egui::LayerId>(id));
    if pad && (seen != Some(layer) || ui.memory(|m| m.focused().is_none())) {
        widget.request_focus();
        ui.data_mut(|d| d.insert_temp(id, layer));
    }
}

/// The keys a gamepad's buttons stand for.
const PAD_KEYS: [(u32, egui::Key); 12] = [
    (bit::CONFIRM, egui::Key::Enter),
    (bit::CANCEL, egui::Key::Backspace),
    (bit::SQUARE, egui::Key::Q),
    (bit::TRIANGLE, egui::Key::T),
    (bit::L1, egui::Key::Z),
    (bit::R1, egui::Key::C),
    (bit::SELECT, egui::Key::H),
    (bit::START, egui::Key::Escape),
    (bit::UP, egui::Key::ArrowUp),
    (bit::RIGHT, egui::Key::ArrowRight),
    (bit::DOWN, egui::Key::ArrowDown),
    (bit::LEFT, egui::Key::ArrowLeft),
];

/// A pad of SDL's own played by `AERUGO_PAD`, for runs with nobody at the pad: entries separated by `;`, each
/// `<from>-<to>:<names>` in seconds from the start (names separated by commas: SDL's button names, or `lx=`, `ly=`,
/// `rx=`, `ry=` and −1..1, y down).
#[derive(Debug)]
struct PadScript {
    pad: VirtualPad,
    entries: Vec<(f32, f32, Vec<String>)>,
    start: Instant,
}

impl PadScript {
    fn from_env() -> Option<PadScript> {
        let text = std::env::var("AERUGO_PAD").ok().filter(|t| !t.is_empty())?;
        let entries = text
            .split(';')
            .filter_map(|e| {
                let (span, names) = e.trim().split_once(':')?;
                let (a, b) = span.split_once('-')?;
                Some((a.parse().ok()?, b.parse().ok()?, names.split(',').map(str::to_owned).collect()))
            })
            .collect();
        sdl3::hint::set("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
        let pad = VirtualPad::new().map_err(|e| log::warn!("AERUGO_PAD: {e:#}")).ok()?;
        Some(PadScript { pad, entries, start: Instant::now() })
    }

    fn play(&mut self) {
        use sdl3::gamepad::{Axis, Button};
        let now = self.start.elapsed().as_secs_f32();
        let on = |name: &str| {
            let playing = self.entries.iter().filter(|e| (e.0..e.1).contains(&now));
            playing.flat_map(|e| &e.2).find_map(|n| match n.split_once('=') {
                Some((axis, v)) => (axis == name).then(|| v.parse::<f32>().unwrap_or(0.0)),
                None => (n == name).then_some(1.0),
            })
        };
        let buttons = [
            ("south", Button::South),
            ("east", Button::East),
            ("west", Button::West),
            ("north", Button::North),
            ("back", Button::Back),
            ("start", Button::Start),
            ("l1", Button::LeftShoulder),
            ("r1", Button::RightShoulder),
            ("up", Button::DPadUp),
            ("down", Button::DPadDown),
            ("left", Button::DPadLeft),
            ("right", Button::DPadRight),
        ];
        let axes = [("lx", Axis::LeftX), ("ly", Axis::LeftY), ("rx", Axis::RightX), ("ry", Axis::RightY)];
        let buttons = buttons.map(|(n, b)| (b, on(n).is_some()));
        let axes = axes.map(|(n, a)| (a, (on(n).unwrap_or(0.0) * 32767.0) as i16));
        for (b, down) in buttons {
            self.pad.button(b, down);
        }
        for (a, v) in axes {
            self.pad.axis(a, v);
        }
    }
}

/// A drop-down list of a setting's values.
fn choice(ui: &mut egui::Ui, label: &str, value: &mut u32, values: &[(u32, &str)]) {
    let now = values.iter().find(|v| v.0 == *value).map_or_else(|| value.to_string(), |v| v.1.to_owned());
    egui::ComboBox::from_label(label).selected_text(now).show_ui(ui, |ui| {
        for &(v, name) in values {
            ui.selectable_value(value, v, name);
        }
    });
}

fn quality_ui(ui: &mut egui::Ui, g: &mut GraphicsSettings) {
    let now = g.preset();
    egui::ComboBox::from_label("Preset").selected_text(now.map_or("Custom", Preset::label)).show_ui(
        ui,
        |ui| {
            for p in Preset::ALL {
                if ui.selectable_label(now == Some(p), p.label()).clicked() {
                    *g = g.with_preset(p);
                }
            }
        },
    );
    choice(
        ui,
        "Texture filtering (anisotropic)",
        &mut g.anisotropy,
        &[(0, "Off"), (2, "2×"), (3, "3×"), (4, "4× (the remaster's \"16x\")"), (8, "8×"), (16, "16×")],
    );
    choice(ui, "Anti-aliasing (MSAA)", &mut g.msaa, &[(1, "Off"), (2, "2×"), (4, "4×"), (8, "8×")]);
    // The remaster's one setting for both filters: off, FXAA, SMAA low … ultra.
    let mut filter = if g.smaa > 0 { g.smaa + 1 } else { u32::from(g.fxaa) };
    choice(
        ui,
        "Edge smoothing",
        &mut filter,
        &[(0, "Off"), (1, "FXAA"), (2, "SMAA low"), (3, "SMAA medium"), (4, "SMAA high"), (5, "SMAA ultra")],
    );
    (g.smaa, g.fxaa) = (filter.saturating_sub(1), filter == 1);
    choice(ui, "Texture quality", &mut g.texture_quality, &[(2, "Low"), (1, "Medium"), (0, "High")]);
    choice(
        ui,
        "Texture enlargement (smooth edges up close)",
        &mut g.texture_enlarge,
        &[(0, "Off (as the remaster)"), (1, "2×"), (2, "4× (more video memory)")],
    );
    choice(
        ui,
        "Shadows",
        &mut g.shadow,
        &[(0, "Off"), (3, "Low (1024)"), (2, "Medium (2048)"), (1, "High (4096)")],
    );
    ui.add_enabled_ui(g.msaa > 1, |ui| {
        choice(
            ui,
            "Ambient occlusion (HDAO)",
            &mut g.hdao,
            &[(0, "Off"), (1, "Low"), (2, "Medium"), (3, "High")],
        );
    })
    .response
    .on_disabled_hover_text("The game's ambient occlusion needs MSAA.");
    if g.msaa <= 1 && g.hdao > 0 {
        ui.weak("Ambient occlusion is off without MSAA.");
    }
    ui.add(egui::Slider::new(&mut g.render_scale, 50..=200).step_by(5.0).suffix("%").text("3D resolution"));
    ui.checkbox(&mut g.sharpen, "Sharpen (the remaster's unsharp mask)");
    ui.checkbox(&mut g.glow, "Glow");
    ui.checkbox(&mut g.motion_blur, "Motion blur");
    ui.checkbox(&mut g.smooth_motion, "Smooth motion (more than the game's 30 pictures a second)");
    ui.checkbox(&mut g.deep_colour, "10-bit colour, against bands in fades (from the next start)");
    ui.add(egui::Slider::new(&mut g.brightness, 0..=100).text("Brightness (50: as the game)"));
}

fn settings_ui(ui: &mut egui::Ui, settings: &mut Settings, info: &RenderInfo, pad: bool) {
    ui.heading("Display");
    let first = ui.checkbox(&mut settings.window.fullscreen, "Fullscreen (F11)");
    take_focus(ui, &first, pad);
    present_mode_combo(ui, settings, info);
    frame_limit_combo(ui, settings);
    ui.add(egui::Slider::new(&mut settings.ui.scale, 0.5..=3.0).text("Interface scale"));
    ui.checkbox(&mut settings.graphics.wide_bars, "Keep the picture 16:9 (black bars)");

    ui.separator();
    ui.heading("Picture");
    quality_ui(ui, &mut settings.graphics);

    ui.separator();
    ui.heading("Sound");
    let audio = &mut settings.audio;
    ui.checkbox(&mut audio.mute, "Mute");
    ui.add_enabled_ui(!audio.mute, |ui| {
        for (volume, name) in [
            (&mut audio.master, "Master volume"),
            (&mut audio.music, "Music"),
            (&mut audio.sfx, "Sound effects"),
            (&mut audio.voice, "Voices"),
        ] {
            ui.add(egui::Slider::new(volume, 0..=100).suffix(" %").text(name));
        }
    });
    ui.horizontal(|ui| {
        ui.label("FFX music:");
        for m in [MusicSet::Arranged, MusicSet::Original] {
            ui.radio_value(&mut settings.game.music, m, m.label());
        }
    });

    ui.separator();
    ui.heading("Game start");
    ui.checkbox(&mut settings.game.skip_intro, "Skip the logos and the intro: start at New Game / Load Game");

    ui.separator();
    ui.heading("Gamepad");
    ui.checkbox(&mut settings.gamepad.vibration, "Vibration");
    ui.checkbox(&mut settings.gamepad.swap_confirm, "Right face button confirms, bottom one cancels");

    ui.separator();
    ui.heading("Language");
    ui.horizontal(|ui| {
        ui.label("Audio (voices and movies):");
        for v in [VoiceLanguage::English, VoiceLanguage::Japanese] {
            ui.radio_value(&mut settings.game.voice, v, v.label());
        }
    });
    let current = Language::from_code(&settings.game.text_language).map_or("?", Language::name);
    egui::ComboBox::from_label("Text").selected_text(current).show_ui(ui, |ui| {
        for lang in Language::ALL {
            ui.selectable_value(&mut settings.game.text_language, lang.code().to_owned(), lang.name());
        }
    });

    ui.separator();
    ui.heading("Advanced (restart required)");
    ui.horizontal(|ui| {
        ui.label("Preferred GPU:");
        ui.add(egui::TextEdit::singleline(&mut settings.graphics.gpu).hint_text(info.device.as_str()));
    });
    ui.checkbox(&mut settings.graphics.validation, "Vulkan validation layer");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_are_not_persisted_unless_changed() {
        let file = Settings::default();
        let mut launch = file.clone();
        launch.graphics.frame_limit = 144; // From --fps-limit
        launch.window.fullscreen = true; // From --fullscreen
        let mut current = launch.clone();
        current.ui.scale = 1.5; // Edited in the UI
        current.window.fullscreen = false; // Toggled back in the UI
        let saved = without_untouched_overrides(&current, &launch, &file);
        assert_eq!(saved.graphics.frame_limit, 0);
        assert!(!saved.window.fullscreen);
        assert_eq!(saved.ui.scale, 1.5);
        current.graphics.frame_limit = 240;
        assert_eq!(without_untouched_overrides(&current, &launch, &file).graphics.frame_limit, 240);
    }

    #[test]
    fn toggling_back_restores_the_launch_value() {
        // No overrides: fullscreen on, saved, then off again must save off.
        let file = Settings::default();
        let launch = file.clone();
        let mut current = launch.clone();
        current.window.fullscreen = true;
        assert!(without_untouched_overrides(&current, &launch, &file).window.fullscreen);
        current.window.fullscreen = false;
        assert!(!without_untouched_overrides(&current, &launch, &file).window.fullscreen);
    }
}

/// A second's frame times for `AERUGO_FRAME_LOG` (ms: the mean and the worst of each part).
#[derive(Debug, Default)]
struct FrameLog {
    frames: u32,
    total: [f32; 3],
    worst: [f32; 3],
    since: Option<Instant>,
}

impl FrameLog {
    fn add(&mut self, frame: Duration, ui: Duration, render: Duration) {
        let since = *self.since.get_or_insert_with(Instant::now);
        let parts = [frame, ui, render].map(|d| d.as_secs_f32() * 1000.0);
        for (k, v) in parts.into_iter().enumerate() {
            self.total[k] += v;
            self.worst[k] = self.worst[k].max(v);
        }
        self.frames += 1;
        if since.elapsed() >= Duration::from_secs(1) {
            let n = self.frames as f32;
            let [f, u, r] = self.total.map(|t| t / n);
            let [fw, uw, rw] = self.worst;
            log::info!(
                "frames: {} in {:.2} s; frame {f:.2} ms (worst {fw:.2}), ui and game {u:.2} ({uw:.2}), render {r:.2} ({rw:.2})",
                self.frames,
                since.elapsed().as_secs_f32()
            );
            *self = Self::default();
        }
    }
}
