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

use crate::auto_scale::AutoScale;
use crate::launcher::{EntryStatus, InstallSource, Launcher, LauncherAction, entry_status};
use crate::options::{self, Facts, Id};
use crate::scene::SceneState;
use crate::settings::{MusicSet, Settings, VoiceLanguage};
use crate::settings_ui::{Held, Panel, Tab};
use crate::viewer::{Viewer, ViewerAction};

/// The launcher's pictures a second at most.
const LAUNCHER_RATE: u32 = 60;

/// The rate that keeps a display of this one within its variable range: each picture has a 3600th of a second to spare, the
/// usual margin (60: 59, 144: 138, 165: 157, 240: 224).
fn below(rate: f32) -> u32 {
    (rate - rate * rate / 3600.0).max(1.0) as u32
}

/// Start-up choices resolved from the command line and settings.
#[derive(Debug, Clone)]
pub struct StartOptions {
    /// There was no settings file.
    pub first_start: bool,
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
    /// The settings window over a game or tool.
    panel: Panel,
    facts: Facts,
    held: Held,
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
    /// The settings the Esc menu's rows were last made from.
    esc_offered: Option<Settings>,
    /// The window is the launcher's: its own size, never the full screen.
    launcher_window: bool,
    /// Since when the full screen is waited for, and how often it was asked for again.
    full_screen: (Instant, u32),
    renderer: Renderer,
    egui: EguiSdl,
    limiter: FrameLimiter,
    /// Another window has the keyboard.
    away: bool,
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
    /// Nothing has been saved yet.
    first_save: bool,
    /// The 3D resolution's own way with [`crate::settings::GraphicsSettings::auto_scale`].
    auto_scale: AutoScale,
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
        let mut settings = opts.settings;
        let ffx_ready =
            entry_status(opts.install.as_ref().map(|(i, _)| i), GameId::Ffx) == EntryStatus::Ready;
        // (A game or tool named on the command line starts in its own window.)
        let straight = opts.test_scene
            || opts.viewer
            || opts.ffx2_field.is_some()
            || ffx_ready && (opts.new_game || opts.load_steam.is_some());
        let own = &settings.launcher;
        let (width, height) = match straight {
            true => (settings.window.width.max(640), settings.window.height.max(360)),
            false if own.width > 0 && own.height > 0 => (own.width, own.height),
            false => (1120, 630),
        };
        let platform = Platform::new(&WindowConfig {
            title: "Aerugo".into(),
            width,
            height,
            fullscreen: straight && settings.window.fullscreen,
            fit: (!straight && (own.width == 0 || own.height == 0))
                .then_some(crate::launcher::window_size as fn(_) -> _),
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
        crate::phyre::translations::open(
            &aerugo_platform::cache_dir().join("shaders"),
            &crate::phyre::float_controls(&renderer),
        );
        let mut file_settings = opts.file_settings;
        if opts.first_start {
            let card = renderer.card();
            settings.graphics = settings.graphics.for_card(card);
            // (They are the player's from now on, saved like a change of theirs.)
            file_settings.graphics = file_settings.graphics.for_card(card);
            let preset = settings.graphics.preset();
            log::info!("first start: {preset:?} (a card of its own: {}, {} MiB)", card.0, card.1 >> 20);
        }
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
            panel: Panel::default(),
            facts: Facts {
                sizes: platform.display_modes(),
                sync: renderer.available_present_modes().to_vec(),
                rays: renderer.can_ask_rays(),
            },
            held: Held::default(),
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
            away: false,
            limiter: FrameLimiter::new(Some(settings.graphics.frame_limit)),
            quads: Vec::new(),
            ui,
            applied: settings.clone(),
            launch: settings,
            // (Without a file yet: whatever they are, they are new.)
            saved: file_settings.clone(),
            launch_file: file_settings,
            first_save: opts.first_start,
            auto_scale: AutoScale::default(),
            settings_path: opts.settings_path,
            last_save: Instant::now(),
            esc_offered: None,
            launcher_window: !straight,
            full_screen: (Instant::now(), 0),
            last_frame: Instant::now(),
            frame_log: std::env::var_os("AERUGO_FRAME_LOG").map(|_| FrameLog::default()),
            quit: false,
            cjk_fonts: false,
            renderer,
        };
        app.choose_saves();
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
            if let Some(v) = app.ui.viewer.as_mut() {
                v.developer = true;
            }
            if let (Some(v), Some(event)) = (app.ui.viewer.as_mut(), start_field) {
                v.open_field(event);
            }
        }
        Ok(app)
    }

    pub fn run(&mut self) -> Result<()> {
        while !self.quit {
            // (The launcher stands still nearly always: no card needs to draw it hundreds of times a second.)
            let own = self.picture_limit();
            let limit = match self.ui.screen {
                Screen::Launcher if own == 0 || own > LAUNCHER_RATE => LAUNCHER_RATE,
                _ => own,
            };
            self.limiter.set_limit(Some(limit));
            self.limiter.wait();
            // (A display of a variable rate shows a picture when it is handed in: to wait here for the last one while it waits
            // for the next would hold both up until the display's slowest rate. The limit keeps the queue empty there.)
            if !self.applied.graphics.variable_rate {
                self.renderer.wait_shown();
            }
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
            self.esc_settings();
            // The game's Config has the soundtrack too: its choice is the setting from then on.
            if let Some(original) = self.ui.viewer.as_mut().and_then(Viewer::take_music_choice) {
                self.ui.settings.game.music = if original { MusicSet::Original } else { MusicSet::Arranged };
            }
            let settings = &self.ui.settings;
            if let Some(v) = &mut self.ui.viewer {
                v.set_skip_scenes(settings.game.skip_scenes);
                aerugo_sim::button_icons::set_pictures(settings.game.button_pictures.shown());
                v.set_text_size(settings.game.text_size);
                v.set_audio(
                    settings.audio.volumes(self.away),
                    settings.game.voice == VoiceLanguage::Japanese,
                    settings.game.music == MusicSet::Original,
                );
            }
            self.renderer.resize(self.platform.drawable_size());
            self.settle_full_screen();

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

            self.window_for_screen();
            if let Some((width, height, rgba)) = self.ui.launcher.take_picture() {
                self.launcher_picture(width, height, &rgba);
            }
            self.egui.ui_scale = match self.ui.screen {
                Screen::Launcher => {
                    let (w, h) = self.platform.window.size();
                    let k = self.platform.window.pixel_density() / self.platform.display_scale().max(0.1);
                    crate::launcher::scale_for(w, h) * k * self.ui.settings.ui.scale
                }
                _ => self.ui.settings.ui.scale,
            };
            self.ui.held.keys = crate::keys::numbers_held(&self.keys_held);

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
            self.follow_card(elapsed);
            self.apply_settings();
        }
        self.remember_window_size();
        self.save_settings();
        Ok(())
    }

    /// The most pictures a second (0: as many as there are): the player's limit, and with a variable display rate one just
    /// below the display's. (At that rate itself the display would only wait as any other, with every picture a little later.)
    fn picture_limit(&self) -> u32 {
        let own = self.applied.graphics.frame_limit;
        if !self.applied.graphics.variable_rate {
            return own;
        }
        match self.platform.refresh_rate() {
            Some(rate) if own == 0 => below(rate),
            Some(rate) => own.min(below(rate)),
            None => own,
        }
    }

    /// The automatic 3D resolution looks at the card's time for the last picture.
    fn follow_card(&mut self, elapsed: Duration) {
        let Some(ms) = self.renderer.take_card_ms() else { return };
        if !self.applied.graphics.auto_scale || self.ui.screen != Screen::Viewer {
            return;
        }
        // (60, or the player's own limit when that is lower.)
        let limit = self.picture_limit();
        let rate = if limit > 0 { limit.min(60) } else { 60 };
        let before = self.auto_scale.scale();
        self.auto_scale.picture(ms, elapsed.as_secs_f32(), rate as f32);
        if self.auto_scale.scale() != before {
            log::info!("3D resolution: {} % (the card took {ms:.1} ms)", self.auto_scale.scale());
        }
    }

    /// What the Esc menu changed goes into the settings (saved with them), and it shows them as they are.
    fn esc_settings(&mut self) {
        let Some(v) = &mut self.ui.viewer else {
            self.esc_offered = None;
            return;
        };
        let settings = &mut self.ui.settings;
        let size = (settings.window.width, settings.window.height);
        let (options, bindings) = v.take_setting_changes();
        if !options.is_empty() {
            let offered = self.esc_offered.clone().unwrap_or_else(|| settings.clone());
            for (number, value) in options {
                log::info!("the Esc menu sets {:?} to {value}", Id::from_number(number));
                options::set_from_esc(settings, &offered, &self.ui.facts, number, value);
            }
        }
        for (slot, key) in bindings {
            settings.set_binding(slot, key);
        }
        // A new size is the window's at once (62bf00; full screen keeps the desktop's).
        let w = &settings.window;
        if (w.width, w.height) != size
            && !w.fullscreen
            && let Err(e) = self.platform.set_window_size(w.width, w.height)
        {
            log::warn!("{e:#}");
        }
        aerugo_sim::button_icons::set_bindings(&settings.game.key_bindings);
        if !v.esc_menu_up() && self.esc_offered.as_ref() != Some(&*settings) {
            let pages = options::esc_pages(settings, &self.ui.facts, v.language());
            v.set_esc_settings(&settings.game.key_bindings, pages);
            self.esc_offered = Some(settings.clone());
        }
    }

    /// A full-screen window that does not cover the display after a moment is asked to again, a few times; it is said how it
    /// came out (a variable display rate needs it whole).
    fn settle_full_screen(&mut self) {
        let full = !self.launcher_window && self.ui.settings.window.fullscreen;
        let (since, asked) = &mut self.full_screen;
        if !full {
            (*since, *asked) = (Instant::now(), 0);
            return;
        }
        if *asked > 3 || since.elapsed() < Duration::from_millis(700) {
            return;
        }
        let size = self.platform.drawable_size();
        if self.platform.covers_display() != Some(false) {
            let rate = self.platform.refresh_rate().unwrap_or(0.0);
            log::info!("full screen: {}x{}, the display at {rate:.0} a second", size.0, size.1);
            *asked = 4;
            return;
        }
        *asked += 1;
        *since = Instant::now();
        log::warn!("full screen: the window is only {}x{}, asked again", size.0, size.1);
        for on in [false, true] {
            if let Err(e) = self.platform.set_fullscreen(on) {
                log::warn!("{e:#}");
            }
        }
    }

    /// The launcher has a window of its own size, never the full screen; a game or tool the one of the settings.
    fn window_for_screen(&mut self) {
        let launcher = self.ui.screen == Screen::Launcher;
        if launcher == self.launcher_window {
            return;
        }
        self.remember_window_size();
        self.launcher_window = launcher;
        let s = &self.ui.settings;
        let full = !launcher && s.window.fullscreen;
        let size = match (launcher, s.launcher.width, s.launcher.height) {
            (false, ..) => (s.window.width.max(640), s.window.height.max(360)),
            (true, w, h) if w > 0 && h > 0 => (w, h),
            _ => crate::launcher::window_size(self.platform.window_room().unwrap_or((1920, 1080))),
        };
        if !full && let Err(e) = self.platform.set_fullscreen(false) {
            log::warn!("{e:#}");
        }
        // (Also under the full screen: the size it has when that is left; one that fits, see `Platform::new`.)
        let size = match (full, self.platform.window_room()) {
            (true, Some(room)) => aerugo_platform::fitting(size, room),
            _ => size,
        };
        if let Err(e) = self.platform.center_window(size.0, size.1) {
            log::warn!("{e:#}");
        }
        if full && let Err(e) = self.platform.set_fullscreen(true) {
            log::warn!("{e:#}");
        }
    }

    fn launcher_picture(&mut self, width: u32, height: u32, rgba: &[u8]) {
        let desc = aerugo_gfx::texture::TextureDesc {
            format: aerugo_gfx::texture::TexFormat::Rgba8,
            width,
            height,
            levels: 1,
            layers: 1,
            cube: false,
            data: vec![rgba],
            name: "launcher picture",
        };
        let made = self.renderer.create_interface_texture(&desc);
        match made.and_then(|t| self.renderer.ui_texture(t, 0, 0, false)) {
            Ok(id) => self.ui.launcher.set_picture(id),
            Err(e) => log::warn!("the launcher's picture: {e:#}"),
        }
    }

    fn render_info(&self) -> RenderInfo {
        let sc = self.renderer.swapchain();
        RenderInfo {
            device: self.renderer.device_name().to_owned(),
            extent: (sc.extent.width, sc.extent.height),
            format: format!("{:?}", sc.format),
            present_mode: sc.present_mode,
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
                        // (The launcher stays a window: the switch is the game's.)
                        Some(Keycode::F11) if !self.launcher_window => {
                            self.ui.settings.window.fullscreen = !self.ui.settings.window.fullscreen
                        }
                        Some(Keycode::Return) if alt && !self.launcher_window => {
                            self.ui.settings.window.fullscreen = !self.ui.settings.window.fullscreen;
                        }
                        Some(Keycode::Escape) if !egui_wants => self.escape(),
                        _ => {}
                    }
                }
                Event::KeyUp { scancode: Some(s), .. } => {
                    self.keys_held.remove(&s);
                }
                Event::Window { win_event: WindowEvent::FocusLost, .. } => {
                    self.keys_held.clear();
                    self.away = true;
                }
                Event::Window { win_event: WindowEvent::FocusGained, .. } => self.away = false,
                _ => {}
            }
        }
    }

    /// Escape: the settings close, else the game screen takes it (its pause menu, or past a movie), else a viewer is
    /// left.
    fn escape(&mut self) {
        if self.ui.screen == Screen::Launcher {
            self.ui.launcher.escape();
        } else if self.ui.show_settings && self.ui.panel.takes_keys() {
            // (The binding being taken has it.)
        } else if self.ui.show_settings {
            self.ui.show_settings = false;
            if let Some(v) = &mut self.ui.viewer {
                v.ignore_escape();
            }
        } else if !self.ui.viewer.as_ref().is_some_and(|v| v.is_game()) {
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
        self.ui.held.pad = state.held_numbers();
        // (A button being taken for a binding is nothing else.)
        if self.ui.launcher.takes_keys() || self.ui.show_settings && self.ui.panel.takes_keys() {
            state.buttons = 0;
        }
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
                if bit == bit::CANCEL
                    && self.ui.screen == Screen::Launcher
                    && !egui::Popup::is_any_open(&self.egui.ctx)
                    && self.ui.launcher.escape()
                {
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
                    self.choose_saves();
                }
                LauncherAction::BringSaves => {
                    self.ui.launcher.notice = Some(match crate::savedir::bring_over() {
                        Ok(b) if b.no_room > 0 => {
                            format!("{} saves copied; {} found no free place", b.copied, b.no_room)
                        }
                        Ok(b) => format!("{} saves copied", b.copied),
                        Err(e) => format!("The saves could not be copied: {e}"),
                    });
                    self.ui.launcher.saves_changed();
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
                            self.choose_saves();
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

    /// The folder the saves go to, by the game's place and the settings.
    fn choose_saves(&mut self) {
        let game = self.ui.launcher.current().map(|i| i.root.clone());
        crate::savedir::select(game.as_deref(), self.ui.settings.game.own_saves);
        self.ui.launcher.saves_changed();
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
        if self.ui.settings.game.own_saves != self.applied.game.own_saves {
            self.choose_saves();
        }
        let new = self.ui.settings.clone();
        let old = &self.applied;
        if new.window.fullscreen != old.window.fullscreen
            && !self.launcher_window
            && let Err(e) = self.platform.set_fullscreen(new.window.fullscreen)
        {
            log::warn!("{e:#}");
        }
        if new.graphics.present_mode != old.graphics.present_mode
            && let Some(mode) = PresentMode::from_name(&new.graphics.present_mode)
        {
            self.renderer.set_present_mode(mode);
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
        let mut picture = new.graphics.picture();
        if new.graphics.auto_scale {
            picture.render_scale = self.auto_scale.scale();
        }
        self.renderer.time_frames(new.graphics.auto_scale);
        self.renderer.set_picture(picture);
        if (new.graphics.texture_quality, new.graphics.texture_enlarge)
            != (old.graphics.texture_quality, old.graphics.texture_enlarge)
            && let Some(v) = &self.ui.viewer
        {
            v.reload_textures(&mut self.renderer);
        }
        self.applied = new;
        if self.last_save.elapsed() > Duration::from_secs(1) {
            self.save_settings();
        }
    }

    fn remember_window_size(&mut self) {
        let (w, h) = self.platform.window.size();
        if self.launcher_window {
            if !self.platform.window.is_maximized() {
                (self.ui.settings.launcher.width, self.ui.settings.launcher.height) = (w, h);
            }
        } else if !self.ui.settings.window.fullscreen {
            self.ui.settings.window.width = w;
            self.ui.settings.window.height = h;
        }
    }

    fn save_settings(&mut self) {
        self.last_save = Instant::now();
        let to_save = without_untouched_overrides(&self.ui.settings, &self.launch, &self.launch_file);
        if to_save == self.saved && !self.first_save {
            return;
        }
        match to_save.save(&self.settings_path) {
            Ok(()) => (self.saved, self.first_save) = (to_save, false),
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
            state.launcher.pad = state.pad_focus;
            let shown = crate::launcher::Shown {
                settings: &mut state.settings,
                facts: &state.facts,
                held: &state.held,
                device: &info.device,
            };
            if let Some(a) = state.launcher.ui(ui, shown) {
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
        let frame = egui::Frame::window(&ctx.global_style());
        egui::Window::new("Settings")
            .open(&mut open)
            .collapsible(false)
            .default_size([640.0, 520.0])
            .order(egui::Order::Foreground)
            .frame(frame.fill(crate::settings_ui::colours::PANEL))
            .show(&ctx, |ui| {
                crate::settings_ui::style(ui);
                const TABS: [Tab; 4] = [Tab::ALL[0], Tab::ALL[1], Tab::ALL[2], Tab::ALL[3]];
                state.panel.tabs(ui, &TABS, state.pad_focus);
                if let Tab::Options(section) = state.panel.tab {
                    state.panel.options(ui, section, &mut state.settings, &state.facts);
                }
            });
        state.show_settings = open;
    }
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
    fn a_variable_display_gets_a_little_less_than_its_rate() {
        assert_eq!([60.0, 144.0, 165.0, 240.0].map(super::below), [59, 138, 157, 224]);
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
