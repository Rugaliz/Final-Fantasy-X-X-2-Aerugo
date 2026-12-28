//! Field runner: an event's script running at 30 Hz on its map, with actors, message windows, the script camera,
//! player control (WASD, Enter to confirm), a worker inspector and native coverage.
//!
//! The same runner is the game screen ([`FieldView::game`]): the field fills the window through the scene's own
//! camera, with game message boxes and a pause menu, and no developer panels.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use aerugo_audio::AudioOutput;
use aerugo_debug_ui::egui;
use aerugo_formats::Game;
use aerugo_formats::motion::ps2_joint;
use aerugo_formats::phyre::Cluster;
use aerugo_gfx::game::{BufferHandle, GameOp, TargetRef};
use aerugo_gfx::{Renderer, TextureHandle};
use aerugo_script::Wait;
use aerugo_sim::FixedTimestep;

use crate::snapshot::SimCommand;
use aerugo_sim::field::{Event, Input};
use aerugo_sim::save::{SaveGame, write_atomically};
use aerugo_vfs::{Language, Vfs};
use glam::{Mat4, Vec3};

use super::filelist::FileList;
use super::maps::{best_camera, camera_view_proj, fit_layers};
use super::models::{OrbitCamera, game_to_view};
use super::movies::MoviePlayer;
use crate::assets::{ModelInfo, read_model_info};
use aerugo_gfx::aspect::{AspectMode, clip_transform};
use aerugo_platform::pads::{PadState, bit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CameraMode {
    /// Orbit around the player (or freely).
    Follow,
    /// The camera the scripts set.
    Script,
    /// The map's stored camera, framing its pre-rendered background.
    Map,
}

struct Session {
    /// The event, behind a lock: the steps and the windows take it in turn (towards the steps on a thread of
    /// their own; the draw does not take it: it reads the snapshot and the facts below).
    event: Arc<std::sync::Mutex<Event>>,
    /// The scene's fixed facts: the event's path, and its map and layers.
    path: String,
    map_model: Option<String>,
    map_layers: Option<String>,
    /// The newest step's snapshot (made when the draw first asks after a step).
    snapshot: Option<Arc<crate::snapshot::FrameSnapshot>>,
    /// The step a button in a menu brought on before its time: its 2D layer is drawn already, the scene takes it at
    /// the clock's next step, which it stands for.
    ahead: Option<Arc<crate::snapshot::FrameSnapshot>>,
    /// The accumulation captures the draw has taken (the snapshot's number once drawn).
    captures_seen: u32,
    /// The broken screen's keepings, and the step whose frame the motion blur kept last.
    broken_seen: u32,
    blur_tick: u64,
    /// The game time (steps) of the last picture drawn.
    picture_at: f64,
    lines_seen: u32,
    /// The radial blur's run count the last drawn frame saw (its first frame copies the picture once).
    radial_seen: u32,
    map: Option<ModelInfo>,
    /// The scene settings of the map a battle was last fought on (its model).
    battle_scene: Option<(String, Option<aerugo_formats::mesh::SceneSettings>)>,
    layers: Option<ModelInfo>,
    /// The fights that may start here, made ready ahead.
    fights: FightsAhead,
    /// Where a loaded save had the player, applied once the player is known.
    restore_position: Option<[f32; 3]>,
    /// Events a map change could lead to (when more than one).
    jump_choices: Vec<String>,
    /// Stored cameras of the map's 2D layers.
    map_cameras: Option<Vec<aerugo_formats::camera::Camera>>,
    /// The pre-rendered background's layer meshes (the map's 2D model).
    prebg: Vec<PreBgQuad>,
    notes: Vec<String>,
    /// Drawing with the remaster's own shaders (the game screen).
    phyre: crate::phyre::field::FieldRenderer,
    /// The 2D layer (message windows) and the base font it lays text out with.
    ui: crate::phyre::ui::UiRenderer,
    grid: crate::phyre::sphere_grid::GridRenderer,
    guide_map: crate::phyre::guide_map::GuideMapRenderer,
    font: Option<Option<aerugo_formats::ftc::Ftc>>,
}

/// The look ahead at the fights of a place ([`aerugo_sim::field::battle_ahead`]).
#[derive(Default)]
struct FightsAhead {
    /// The place looked at last, and the pictures until the next look.
    place: Option<aerugo_sim::field::battle_ahead::Place>,
    wait: u32,
    reading: Option<std::sync::mpsc::Receiver<Vec<String>>>,
}

/// Pictures between two looks at whether the place's fights are others, and the time a picture gives to making them ready.
const FIGHTS_LOOK_EVERY: u32 = 30;
const FIGHTS_TIME: std::time::Duration = std::time::Duration::from_micros(1500);

impl Session {
    /// Make what the fights that may start here show ready, a little with each picture: else the picture stands still while
    /// the first one is read and uploaded.
    fn fights_ahead(&mut self, vfs: &Arc<Vfs>, renderer: &mut Renderer) {
        if let Some(models) = self.fights.reading.as_ref().and_then(|r| r.try_recv().ok()) {
            self.fights.reading = None;
            log::debug!("fights ahead: {models:?}");
            self.phyre.want_ahead(models);
        }
        self.phyre.work_ahead(vfs, renderer, FIGHTS_TIME);
        if self.fights.wait > 0 {
            self.fights.wait -= 1;
            return;
        }
        self.fights.wait = FIGHTS_LOOK_EVERY;
        // (One look at a time.)
        if self.fights.reading.is_some() {
            return;
        }
        let found = {
            let event = self.event();
            let place = event.battle_place();
            (place.is_some() && place != self.fights.place).then(|| event.battles_ahead()).flatten()
        };
        if let Some(fights) = found {
            self.fights.place = Some(fights.place.clone());
            let (tx, rx) = std::sync::mpsc::channel();
            let vfs = vfs.clone();
            std::thread::spawn(move || {
                vfs.forget_ahead();
                let _ = tx.send(fights.read(&vfs));
            });
            self.fights.reading = Some(rx);
        }
    }
}

pub struct FieldView {
    files: Option<FileList>,
    session: Option<Session>,
    error: Option<String>,
    lang: Language,
    /// The graphics clock (the choice cursor sways with it).
    started: std::time::Instant,
    /// The play time counter's last time (DAT 1325b84: whole seconds of the application's clock).
    play_clock_last: f32,
    /// `AERUGO_SHOTS`: the next shot's number.
    shots: u32,
    clock: FixedTimestep,
    last: Option<Instant>,
    paused: bool,
    step_once: bool,
    confirm: bool,
    alt: bool,
    cancel: bool,
    last_stick: [f32; 2],
    /// The field renderer between two scenes when the next one did not open.
    kept_renderer: Option<crate::phyre::field::FieldRenderer>,
    /// `AERUGO_SIM_THREAD` on the game screen: the thread that runs the steps (made with the first event), and
    /// its steps taken in so far.
    sim_thread: bool,
    stepper: Option<crate::stepper::Stepper>,
    /// Aerugo's play-test tools: the game speed (F7) and the last tool's note on screen.
    play_speed: u32,
    toast: Option<(String, Instant)>,
    select_before: bool,
    seen_steps: u64,
    /// `AERUGO_INPUT`: buttons by step, for runs with nobody at the keyboard.
    scripted: Option<ScriptedInput>,
    /// `AERUGO_TURBO`: steps per drawn frame, and the steps run so far (the shots' clock then).
    turbo: Option<u32>,
    /// `AERUGO_TURBO=<n>,<step>`: from that step on one a frame (to look at pictures that follow each other).
    turbo_until: Option<u64>,
    steps_run: u64,
    /// The 2D lists' ways between the steps.
    glides: crate::glide::Glides,
    /// When the last picture was asked for, and how long pictures take.
    picture: (Option<Instant>, f32),
    /// Draw between the last two ticks (smooth above 30 Hz); the share of the next tick elapsed.
    interpolate: bool,
    alpha: f32,
    /// The snapshot of the tick before the current one (what the draw blends from).
    previous: Option<Arc<crate::snapshot::FrameSnapshot>>,
    /// How far the camera turned in the tick before the current one and in it (0 for a cut), and which tick that is.
    camera_turns: (u64, f32, f32),
    orbit: OrbitCamera,
    follow_player: bool,
    camera_mode: CameraMode,
    aspect: AspectMode,
    show_layers: bool,
    request: (usize, u16, u8),
    /// Event scripts by the map number in their header, per game (built when first needed).
    map_index: HashMap<Game, HashMap<i16, Vec<String>>>,
    follow_jumps: bool,
    pending_open: Option<String>,
    /// The next open is a map change that activates the loading screen.
    loading_screen_due: bool,
    /// The remaster's loading screen (ld00–ld19 over loadingbg).
    loading: aerugo_sim::field::loading::LoadingScreen,
    loading_bg: Option<TextureHandle>,
    loading_frames: [Option<TextureHandle>; 20],
    loading_miss: bool,
    /// An FFX event number to open (a remaster save's first word), named once the game's files are at hand.
    pending_open_number: Option<i32>,
    /// The Load Game screen's list, read when the screen opens (dropped when it closes).
    load_slots: Option<Vec<(String, SaveGame)>>,
    /// The remaster's save / load screen while a save sphere's or the load's menu is up.
    save_screen: Option<super::save_screen::SaveScreen>,
    /// The remaster's special features (Turbo, Supercharge, Encounter, Auto Battle, Hide HUD).
    features: super::features::Features,
    /// The opening screen the game plays at boot, before any game step (due: read at the first frame).
    opening: Option<aerugo_sim::flash::opening::OpeningView>,
    opening_due: bool,
    /// Aerugo's own: the way to the title's New Game / Load Game choice is run through fast, behind black, with Start
    /// held (the setting, or a button during the opening screen or the logos).
    to_title_menu: bool,
    /// The pause screen's movie (made with the game screen; none when it did not read).
    pause_screen: Option<aerugo_sim::flash::pause::PauseView>,
    /// The autosave's prompt movie (read at boot) and the prompt while it is up.
    autosave_movie: Option<std::sync::Arc<aerugo_sim::flash::Movie>>,
    autosave_prompt: Option<aerugo_sim::flash::autosave::AutoSavingView>,
    pause_screen_due: bool,
    /// The Esc menu (the remaster's, on the game screen) and the input word it saw last frame.
    esc_menu: Option<aerugo_sim::escmenu::EscMenu>,
    /// The bindings and the settings' rows the Esc menu shows, and what it changed.
    esc_bindings: Vec<i32>,
    esc_pages: aerugo_sim::escmenu::EscPages,
    setting_changes: Vec<(u16, i32)>,
    binding_changes: Vec<(usize, i32)>,
    /// The soundtrack the game chose (its Config's Music, or a script), for the app's settings.
    music_choice: Option<bool>,
    esc_held_before: u32,
    /// The mouse on the HD screen (1920 × 1080) as the last frame's picture placed it (none off it).
    esc_pointer: Option<[f32; 2]>,
    /// `AERUGO_ESC`: Escape pressed at these seconds of wall time (runs with nobody at the keyboard), and the time
    /// looked at last.
    esc_script: Vec<f32>,
    esc_script_at: f32,
    /// `AERUGO_FEATURE_KEYS=<seconds>:<bits>,…`: the special features' key bits pressed at these seconds of wall
    /// time (runs with nobody at the keyboard).
    feature_script: Vec<(f32, u32)>,
    feature_script_at: f32,
    /// The engine's file table (event numbers to scripts), read at the first frame.
    file_table: Option<aerugo_sim::field::FileTable>,
    /// A save to put in place once its event is open.
    pending_restore: Option<Restore>,
    slot: u32,
    import_path: String,
    /// The movie the scripts play, drawn over the field.
    movie: MoviePlayer,
    /// Japanese voices (from the next event on) and the PS2 music.
    pub japanese_voices: bool,
    pub original_music: bool,
    /// The remaster's music layer (made with the first field; it plays on across map changes).
    music: Option<crate::music_layer::MusicLayer>,
    /// The remaster's voice layer.
    voices: Option<crate::voice_layer::VoiceLayer>,
    /// The remaster's sound-effect layer.
    sfx: Option<crate::sfx_layer::SfxLayer>,
    /// FFX-2's silence was reported.
    ffx2_silence: bool,
    /// The game screen: no developer panels, the scene camera, game message boxes, a pause menu.
    game: bool,
    /// The pause menu is open (game screen).
    pause_menu: bool,
    /// The pause menu's Settings was pressed; the next Escape is another window's.
    open_settings: bool,
    pub ignore_escape: bool,
    /// The gamepad, whether another window is open over the screen, whether a menu takes the directions, and the levels
    /// of the pad's motors.
    pad: PadState,
    pad_covered: bool,
    menu_up: bool,
    /// One of the game's full-screen menus is up.
    full_menu_up: bool,
    pub vibration: [u8; 2],
    /// Scenes being skipped, and how the player wants it.
    skip: crate::scene_skip::SceneSkip,
    pub skip_scenes: crate::settings::SkipScenes,
    /// Photo mode while it is on, and whether its buttons were held before.
    photo: Option<super::photo::Photo>,
    photo_buttons: bool,
    /// The size of the message windows and their texts in percent.
    pub text_size: u32,
    /// When the skip began, for the log: the steps and the time.
    skip_from: Option<(u64, Instant)>,
    /// The time its steps and their sounds took.
    skip_spent: [std::time::Duration; 2],
    /// `AERUGO_FREE_SAVES=<dir>`: the save image written each time the player gets control back, and how often that was.
    free_saves: (u32, bool),
    /// Steps in a row in which the skipped scene only read the presses.
    skip_waits: u32,
    /// The keyboard's keys held and the pad word they gave the frame before; the device used last (the input
    /// manager's +0xa8: a pad button sets it, a bound key with the pad idle clears it) and the pad's confirm
    /// button (the button pictures follow both).
    keys: std::collections::HashSet<aerugo_platform::sdl3::keyboard::Scancode>,
    keys_before: u32,
    /// The pad's buttons pressed since the last frame.
    pad_pressed: u32,
    pad_in_use: bool,
    /// A scripted run's keys in the battle menu (`AERUGO_BATTLE_KEYS`), and the steps the character has waited.
    battle_keys: Option<BattleKeys>,
    battle_waited: u32,
    /// A lost battle ended the game (AtelJumpGameOver: the system event 0x17 the map change opens follows).
    game_over: bool,
    /// The menu modes without a port whose stand-in window was reported.
    reported_menus: std::collections::HashSet<u32>,
    /// The buttons pressed since the last tick while an overdrive window is open (its pad word: the menu's
    /// triangle T, square Q, L1 Z, R1 C besides confirm, cancel and the d-pad).
    window_pad: u32,
    /// The player asked to leave the game (game screen).
    quit: bool,
}

/// FFX event numbers (what map changes name) and their events, as recordings of the original showed them. The
/// original reads its table of event files at run time; until that table is read here, these cover the first
/// chapter, and other targets fall back to the map number in the script headers.
const FFX_EVENTS: &[(i32, &str)] = &[
    (23, "te/test20"),
    (48, "bj/bjyt0000"),
    (49, "bj/bjyt0200"),
    (50, "bj/bjyt0300"),
    (52, "bj/bjyt0600"),
    (63, "bj/bjyt0400"),
    (64, "cd/cdsp0700"),
    (71, "cd/cdsp0000"),
    (74, "bj/bjyt0700"),
    (132, "zn/znkd0600"),
    (165, "zn/znkd0500"),
    (288, "cd/cdsp0100"),
    (348, "me/memochek"),
    (349, "lo/loopdemo"),
    (366, "zn/znkd0800"),
    (367, "zn/znkd0900"),
    (368, "zn/znkd1000"),
    (370, "zn/znkd1200"),
    (371, "zn/znkd1300"),
    (376, "zn/znkd1400"),
    (384, "op/open0100"),
    (385, "op/open0200"),
    (389, "zn/znkd0801"),
];

/// The frame the remaster draws the field in (16:9; wider windows get bars or crop around it).
pub const FIELD_FRAME: f32 = 16.0 / 9.0;

/// The vertical field of view as the remaster builds it (setCameraMatrixToPhyreScene): 2·atan(the lens half height
/// / the screen distance), the half height from the screen slot (CamMem::lens_half_height, 240 for its starting
/// values); the distance is 1024 until a script sets one.
pub fn field_fov_y(screen_distance: f32, half_height: f32) -> f32 {
    let d = if screen_distance > 1.0 { screen_distance } else { 1024.0 };
    (2.0 * (f64::from(half_height) / f64::from(d)).atan()) as f32
}

/// Where a map model goes in game space: its display objects scaled by MAP_OBJECT_SCALE (graphicObjectSetRotation),
/// x and y negated as every World the remaster sets (66d810, graphicObjectSetTranslation's (−x, −y, z)).
pub fn map_place() -> Mat4 {
    let s = crate::phyre::field::MAP_OBJECT_SCALE;
    Mat4::from_scale(Vec3::new(-s, -s, s))
}

/// The scene camera's view and projection in the field frame (before the aspect policy): eye and focus in game
/// space, the vertical field of view, the roll, and the map's extent in game units (which keeps the whole map
/// inside the far plane however close the focus is).
pub fn script_camera(eye: [f32; 3], focus: [f32; 3], fov_y: f32, roll: f32, extent: f32) -> Mat4 {
    let r = game_to_view();
    let (eye, focus) = (r.transform_point3(Vec3::from(eye)), r.transform_point3(Vec3::from(focus)));
    let d = (focus - eye).length().max(1.0);
    let far = (d * 200.0).max(extent * 2.0 + (eye - focus).length());
    let near = (d * 0.01).clamp(0.05, 1.0);
    Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0))
        * Mat4::perspective_rh(fov_y, FIELD_FRAME, near, far)
        * Mat4::from_rotation_z(roll)
        * Mat4::look_at_rh(eye, focus, Vec3::Y)
        * r
}

/// A map model's bounds in view space (for framing the orbit camera on it).
fn map_view_bounds(m: &ModelInfo) -> (Vec3, Vec3) {
    let t = game_to_view() * map_place();
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for i in 0..8 {
        let c = Vec3::new(
            if i & 1 == 0 { m.min.x } else { m.max.x },
            if i & 2 == 0 { m.min.y } else { m.max.y },
            if i & 4 == 0 { m.min.z } else { m.max.z },
        );
        let p = t.transform_point3(c);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo, hi)
}

/// The event file of an FFX event number, when the table has it.
fn ffx_event_path(n: i32) -> Option<String> {
    let (_, e) = FFX_EVENTS.iter().find(|(k, _)| *k == n)?;
    let name = e.rsplit('/').next().unwrap_or(e);
    Some(format!("ffx_ps2/ffx/master/jppc/event/obj/{e}/{name}.ebp"))
}

/// A joint of the character engine's pose: rotations in turns, translations in 1/4096 file units (the engine
/// multiplies them by the model's scale and 4096), scales.
/// A body's element values, the model's translation scale, its turned elements and the joints it holds (see the snapshot's).
type BodyPose = (Vec<Option<[f32; 9]>>, f32, Vec<(usize, [f32; 16])>, &'static [usize]);

/// A model's part matrices from its PS2 bones (as the character engine composes them each frame: a bone's world
/// is its parent's × its own local matrix, the motion's values where a motion sets the joint and the `.chr`
/// defaults elsewhere): World for skinned parts, World × the part's bone for rigid ones.
fn rig_parts(rig: &aerugo_sim::field::ChrRig, pose: Option<&BodyPose>, world: Mat4) -> Vec<Mat4> {
    let mut bones: Vec<Mat4> = Vec::with_capacity(rig.bones.len());
    for (i, b) in rig.bones.iter().enumerate() {
        let turned = pose.and_then(|(_, _, turned, _)| turned.iter().find(|(e, _)| *e == i));
        let local = match pose.and_then(|(j, scale, ..)| j.get(i).copied().flatten().map(|v| (v, *scale))) {
            _ if turned.is_some() => turned.map(|t| t.1).unwrap_or_default(),
            Some((v, scale)) => engine_joint(v).matrix(scale),
            None => aerugo_formats::motion::JointPose {
                rotation: b.rotation,
                translation: b.translation,
                scale: b.scale,
            }
            .matrix(1.0),
        };
        let parent = b.parent.and_then(|p| bones.get(p).copied()).unwrap_or(Mat4::IDENTITY);
        bones.push(parent * Mat4::from_cols_array(&local));
    }
    rig.part_bones
        .iter()
        .zip(&rig.skinned)
        .map(|(&b, &skinned)| {
            if skinned { world } else { world * bones.get(usize::from(b)).copied().unwrap_or(Mat4::IDENTITY) }
        })
        .collect()
}

fn engine_joint(v: [f32; 9]) -> aerugo_formats::motion::JointPose {
    let tau = std::f32::consts::TAU;
    aerugo_formats::motion::JointPose {
        rotation: [v[0] * tau, v[1] * tau, v[2] * tau],
        translation: [v[3] * 4096.0, v[4] * 4096.0, v[5] * 4096.0],
        scale: [v[6], v[7], v[8]],
    }
}

/// The game state the next event starts with: a save file's (its music and texture video start too), or the running
/// game's, carried through a map change.
#[derive(Debug)]
enum Restore {
    Loaded(SaveGame),
    MapChange(SaveGame),
}

/// The menu the title asks for to load a game.
const LOAD_GAME_MENU: u32 = 0x4010_0000;

/// The first event of a new game: the title script (it checks the memory card, shows the title menu and starts
/// the opening).
const FFX2_EVENTS: &str = "ffx_ps2/ffx2/master/jppc/event/obj";
const FFX_TITLE_EVENT: &str = "ffx_ps2/ffx/master/jppc/event/obj/te/test20/test20.ebp";
/// The events the title script goes through before its menu: the logos and the credits scene.
const LOGOS_EVENT: &str = "/memochek.ebp";
const CREDITS_EVENT: &str = "/loopdemo.ebp";
/// The steps a drawn frame takes on the way to the title menu when it is passed over.
const TO_TITLE_STEPS: u32 = 20;

impl std::fmt::Debug for FieldView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FieldView").finish_non_exhaustive()
    }
}

fn game_of(path: &str) -> Game {
    if path.contains("/ffx2/") { Game::Ffx2 } else { Game::Ffx }
}

impl Session {
    /// The event, locked (one lock at a time: a second one in the same statement would wait for ever).
    fn event(&self) -> std::sync::MutexGuard<'_, Event> {
        self.event.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl FieldView {
    pub fn new(lang: Language) -> FieldView {
        FieldView {
            files: None,
            session: None,
            battle_keys: BattleKeys::from_env(),
            battle_waited: 0,
            game_over: false,
            reported_menus: Default::default(),
            window_pad: 0,
            error: None,
            lang,
            started: std::time::Instant::now(),
            play_clock_last: 0.0,
            shots: 0,
            clock: FixedTimestep::new(30, 4),
            last: None,
            paused: false,
            step_once: false,
            confirm: false,
            alt: false,
            cancel: false,
            last_stick: [0.0, 0.0],
            kept_renderer: None,
            camera_turns: (0, 0.0, 0.0),
            sim_thread: std::env::var_os("AERUGO_SIM_THREAD").is_some(),
            stepper: None,
            play_speed: 1,
            toast: None,
            select_before: false,
            seen_steps: 0,
            scripted: std::env::var("AERUGO_INPUT").ok().map(|s| ScriptedInput::parse(&s)),
            turbo: std::env::var("AERUGO_TURBO")
                .ok()
                .and_then(|n| n.split(',').next()?.parse().ok())
                .filter(|&n| n > 0),
            turbo_until: std::env::var("AERUGO_TURBO").ok().and_then(|n| n.split_once(',')?.1.parse().ok()),
            steps_run: 0,
            glides: Default::default(),
            picture: (None, 0.0),
            interpolate: true,
            alpha: 1.0,
            previous: None,
            orbit: OrbitCamera::framing(Vec3::splat(-100.0), Vec3::splat(100.0)),
            follow_player: true,
            camera_mode: CameraMode::Follow,
            aspect: AspectMode::Crop,
            show_layers: false,
            request: (0, 2, 3),
            map_index: HashMap::new(),
            follow_jumps: true,
            pending_open: None,
            loading_screen_due: false,
            loading: aerugo_sim::field::loading::LoadingScreen::default(),
            loading_bg: None,
            loading_frames: [None; 20],
            loading_miss: false,
            pending_open_number: None,
            load_slots: None,
            save_screen: None,
            features: Default::default(),
            opening: None,
            opening_due: false,
            to_title_menu: false,
            pause_screen: None,
            autosave_movie: None,
            autosave_prompt: None,
            pause_screen_due: true,
            esc_menu: None,
            esc_bindings: Vec::new(),
            esc_pages: Default::default(),
            setting_changes: Vec::new(),
            binding_changes: Vec::new(),
            music_choice: None,
            esc_held_before: 0,
            esc_pointer: None,
            feature_script_at: 0.0,
            feature_script: std::env::var("AERUGO_FEATURE_KEYS")
                .ok()
                .map(|v| {
                    v.split(',')
                        .filter_map(|e| {
                            let (t, b) = e.split_once(':')?;
                            Some((
                                t.trim().parse().ok()?,
                                u32::from_str_radix(b.trim().trim_start_matches("0x"), 16).ok()?,
                            ))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            esc_script: std::env::var("AERUGO_ESC")
                .unwrap_or_default()
                .split(',')
                .filter_map(|t| t.trim().parse().ok())
                .collect(),
            esc_script_at: 0.0,
            skip: Default::default(),
            skip_scenes: Default::default(),
            photo: None,
            photo_buttons: false,
            text_size: 100,
            skip_from: None,
            skip_spent: Default::default(),
            free_saves: (0, false),
            skip_waits: 0,
            file_table: None,
            pending_restore: None,
            slot: 0,
            import_path: String::new(),
            movie: MoviePlayer::new(),
            japanese_voices: false,
            original_music: false,
            music: None,
            voices: None,
            sfx: None,
            ffx2_silence: false,
            game: false,
            pause_menu: false,
            open_settings: false,
            ignore_escape: false,
            pad: PadState::default(),
            pad_covered: false,
            menu_up: false,
            full_menu_up: false,
            vibration: [0; 2],
            keys: Default::default(),
            keys_before: 0,
            pad_pressed: 0,
            pad_in_use: false,
            quit: false,
        }
    }

    /// The game screen, starting a new game of FFX at its title script.
    pub fn game(lang: Language) -> FieldView {
        let mut v = FieldView::new(lang);
        v.game = true;
        v.camera_mode = CameraMode::Script;
        v.follow_player = true;
        v.movie.full_volume();
        v.open_later(FFX_TITLE_EVENT.to_owned());
        v.opening_due = true;
        v
    }

    /// The game screen at an event of FFX-2 (`NAME[@ENTRANCE[,STORY]]`), as a new game arrives there.
    pub fn game_ffx2(lang: Language, vfs: &Vfs, place: &str) -> Result<FieldView, String> {
        use aerugo_sim::ffx2::start;
        let table =
            aerugo_sim::field::FileTable::of(vfs, Game::Ffx2).ok_or("FFX-2's file table does not read")?;
        let arrival = start::parse(place, |name| {
            table.event_number(&format!("{FFX2_EVENTS}/{}/{name}/{name}.ebp", name.get(..2)?))
        })
        .ok_or_else(|| {
            format!("{place}: no such event of FFX-2 (NAME[@ENTRANCE[,STORY]], as open0100@0,510)")
        })?;
        let mut v = FieldView::game(lang);
        v.opening_due = false;
        v.pending_open = table.event_script(usize::from(arrival.event));
        v.pending_restore = Some(Restore::MapChange(start::new_game(arrival, vfs, lang)));
        Ok(v)
    }

    /// The game screen continuing from a save file of the original release (read, never written): the event
    /// its save image names (word 0), with the image in place.
    pub fn game_from_steam(lang: Language, data: &[u8]) -> Result<FieldView, String> {
        let mut save = SaveGame::import_steam(Game::Ffx, data).map_err(|e| e.to_string())?;
        resume_place(&mut save);
        let mut v = FieldView::game(lang);
        // (Resuming a file straight away is the viewer's own start, not the game's boot: no opening.)
        v.opening_due = false;
        v.to_title_menu = false;
        v.pending_open = None;
        v.pending_open_number = Some(i32::from(u16::from_le_bytes([save.image[0], save.image[1]])));
        v.pending_restore = Some(Restore::Loaded(save));
        Ok(v)
    }

    /// The language of the game text.
    pub fn language(&self) -> Language {
        self.lang
    }

    /// Whether the player chose to leave the game (cleared by asking).
    pub fn set_pad(&mut self, pad: PadState, pressed: u32, covered: bool) {
        let held_before = self.pad.buttons;
        self.pad = pad;
        self.pad_covered = covered;
        self.pad_pressed |= pressed;
        self.window_pad |=
            trigger_from_pad(pressed, held_before, self.pause_menu, covered, self.takes_start());
    }

    /// The keyboard's keys held, and the pad's confirm button (`swap`: its right face button).
    pub fn set_keys(&mut self, keys: &std::collections::HashSet<aerugo_platform::sdl3::keyboard::Scancode>) {
        self.keys.clone_from(keys);
    }

    /// Start goes to the game (its pause), unless the app's own menu is up.
    /// The opening screen, the logos and the credits scene are passed over.
    pub fn go_to_title_menu(&mut self) {
        self.opening_due = false;
        self.opening = None;
        self.to_title_menu = true;
    }

    /// Where the way to the title menu stands: `Some(true)` once its choice is up, `None` in any other event.
    fn title_way(&self) -> Option<bool> {
        let s = self.session.as_ref()?;
        if s.path == FFX_TITLE_EVENT {
            return Some(s.event().state.windows.get(2).is_some_and(|w| w.atel_state == 2));
        }
        (s.path.ends_with(LOGOS_EVENT) || s.path.ends_with(CREDITS_EVENT)).then_some(false)
    }

    /// F10, or both sticks pressed in: photo mode on; its own input while it is.
    fn photo_mode(&mut self, ui: &egui::Ui) {
        let sticks = self.pad.held & (1 << 21) != 0 && self.pad.held & (1 << 22) != 0;
        let sticks = sticks && !std::mem::replace(&mut self.photo_buttons, sticks);
        let asked = sticks || ui.input(|i| i.key_pressed(egui::Key::F10));
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        match &mut self.photo {
            Some(photo) => {
                if photo.frame(ui, &self.pad, dt) || sticks || self.session.is_none() {
                    self.photo = None;
                    self.paused = false;
                    self.ignore_escape = true;
                }
            }
            None if asked && self.game && !self.paused && !self.pause_menu => {
                let free = self.opening.is_none() && !self.full_menu_up && !self.skip.running();
                let film = self
                    .session
                    .as_ref()
                    .is_none_or(|s| s.event().state.movie.as_ref().is_some_and(|m| m.playing));
                if free && !film {
                    self.photo = Some(super::photo::Photo::new());
                    self.paused = true;
                }
            }
            None => {}
        }
    }

    /// A scene is being skipped.
    pub fn skipping(&self) -> bool {
        self.skip.running()
    }

    /// Before a step of a scene that is skipped: its film cut short, and the buttons it waits for, now and then.
    fn skipped_input(&mut self) -> Input {
        let Some(s) = &self.session else { return Input::default() };
        let mut event = s.event();
        if event.movie_plays() {
            event.skip_movie();
        }
        // (Never with nothing waiting: the press would start the next conversation.)
        // (A scene that has read the presses for a minute without anything else coming of it waits for one.)
        let press = match event.awaits_press() {
            Some(p) if self.steps_run.is_multiple_of(3) => p,
            None if event.reads_presses() && !event.state.user_control => {
                self.skip_waits += 1;
                if self.skip_waits > 1800 && self.skip_waits.is_multiple_of(30) { 0x20 } else { 0 }
            }
            _ => {
                self.skip_waits = 0;
                0
            }
        };
        let confirm = press & 0x20 != 0;
        let pad = if confirm { 0 } else { press };
        let clock = self.clock_seed();
        Input { confirm, pad, held: press, analog: self.pad.connected, clock, ..Input::default() }
    }

    /// The frame's watch over the scene: whether it is skipped from here, or up to here.
    fn watch_scene(&mut self, audio: Option<&AudioOutput>, ran: u32, held: bool, talks: bool, dt: f32) {
        use crate::settings::SkipScenes;
        let before = self.skip.running();
        if let Some(s) = self.session.as_ref().filter(|_| self.game && self.opening.is_none()) {
            let flow = s.event().flow();
            if self.skip_scenes != SkipScenes::Never {
                self.skip.watch(flow, held, dt);
            }
            self.free_save(flow);
            if !before {
                self.skip.observe(flow, ran, talks, self.skip_scenes == SkipScenes::Always);
            }
        }
        self.skip_log(audio);
    }

    fn free_save(&mut self, flow: aerugo_sim::field::skip::Flow) {
        let free = flow == aerugo_sim::field::skip::Flow::Free;
        if free
            && !std::mem::replace(&mut self.free_saves.1, free)
            && let Ok(dir) = std::env::var("AERUGO_FREE_SAVES")
            && let Some(s) = &self.session
        {
            let event = s.event();
            let name = format!("{dir}/{:03}-{}.bin", self.free_saves.0, event.name);
            self.free_saves.0 += 1;
            if let Err(e) = std::fs::write(&name, event.save().image) {
                log::warn!("{name}: {e}");
            }
        }
        self.free_saves.1 = free;
    }

    fn skip_log(&mut self, audio: Option<&AudioOutput>) {
        match (self.skip.running(), self.skip_from) {
            (true, None) => {
                self.skip_from = Some((self.steps_run, Instant::now()));
                log::info!("scene: skipped from here");
            }
            (false, Some((steps, at))) => {
                self.skip_from = None;
                if let Some(a) = audio {
                    a.stop_passing();
                }
                let flow = self.session.as_ref().map(|s| s.event().flow());
                let steps = self.steps_run - steps;
                let seconds = at.elapsed().as_secs_f32();
                let [game, sound] = std::mem::take(&mut self.skip_spent).map(|d| d.as_secs_f32());
                log::info!(
                    "scene: {:.0} s of it skipped in {seconds:.1} s ({game:.1} the game, {sound:.1} its sounds), \
                     now {flow:?}",
                    steps as f32 / 30.0
                );
            }
            _ => {}
        }
    }

    /// What stands on the screen while a scene is skipped, and the line about holding cancel.
    fn paint_skip(&self, ui: &egui::Ui, rect: egui::Rect) {
        let of = |words: [&'static str; 5]| match self.lang {
            Language::French => words[1],
            Language::Spanish => words[2],
            Language::German => words[3],
            Language::Italian => words[4],
            _ => words[0],
        };
        let size = (rect.height() * 0.026).max(13.0);
        let corner = rect.right_bottom() - egui::vec2(size * 1.6, size * 1.6);
        let font = egui::FontId::proportional(size);
        let white = |a: u8| egui::Color32::from_white_alpha(a);
        let place = |r: egui::Rect| r.expand2(egui::vec2(size * 0.6, size * 0.35));
        if self.skip.running() {
            let words = [
                "Skipping the scene…",
                "Scène passée…",
                "Saltando la escena…",
                "Szene wird übersprungen…",
                "Scena saltata…",
            ];
            ui.painter().text(corner, egui::Align2::RIGHT_BOTTOM, of(words), font, white(170));
        } else if let Some(far) = self.skip.hint() {
            let words = [
                "Hold cancel to skip the scene",
                "Maintenir annuler pour passer la scène",
                "Mantén cancelar para saltar la escena",
                "Abbrechen halten, um die Szene zu überspringen",
                "Tieni premuto annulla per saltare la scena",
            ];
            let text = ui.painter().layout_no_wrap(of(words).to_owned(), font, white(230));
            let at = egui::Rect::from_min_size(corner - text.size(), text.size());
            let plate = place(at);
            ui.painter().rect_filled(plate, size * 0.3, egui::Color32::from_black_alpha(150));
            let done = egui::Rect::from_min_size(plate.min, egui::vec2(plate.width() * far, plate.height()));
            ui.painter().rect_filled(done, size * 0.3, white(60));
            ui.painter().galley(at.min, text, white(230));
        }
    }

    pub fn takes_start(&self) -> bool {
        self.game && !self.pause_menu
    }

    pub fn takes_directions(&self) -> bool {
        self.pause_menu || self.menu_up
    }

    pub fn take_settings(&mut self) -> bool {
        std::mem::take(&mut self.open_settings)
    }

    pub fn take_quit(&mut self) -> bool {
        std::mem::take(&mut self.quit)
    }

    /// What the Esc menu changed, for the app's settings: options and bindings.
    pub fn take_setting_changes(&mut self) -> (Vec<(u16, i32)>, Vec<(usize, i32)>) {
        (std::mem::take(&mut self.setting_changes), std::mem::take(&mut self.binding_changes))
    }

    pub fn set_esc_settings(&mut self, bindings: &[i32], pages: aerugo_sim::escmenu::EscPages) {
        if let Some(menu) = &mut self.esc_menu {
            menu.set_settings(bindings, &pages);
        }
        self.esc_bindings = bindings.to_vec();
        self.esc_pages = pages;
    }

    pub fn esc_menu_up(&self) -> bool {
        self.esc_menu.as_ref().is_some_and(aerugo_sim::escmenu::EscMenu::is_up)
    }

    pub fn take_music_choice(&mut self) -> Option<bool> {
        self.music_choice.take()
    }

    pub fn close(&mut self, renderer: &mut Renderer, audio: Option<&AudioOutput>) {
        // (The step thread lets go of the event first: it waits for a step in flight to end.)
        if let Some(stepper) = &self.stepper {
            stepper.set_event(None, None);
        }
        self.movie.close(renderer, audio);
        if let Some(mut m) = self.music.take() {
            m.close(audio);
        }
        if let Some(mut v) = self.voices.take() {
            v.close(audio);
        }
        if let Some(mut x) = self.sfx.take() {
            x.close(audio);
        }
        if let Some(mut s) = self.session.take() {
            s.grid.clear(renderer);
            s.phyre.clear(renderer);
        }
        if let Some(mut p) = self.kept_renderer.take() {
            p.clear(renderer);
        }
    }

    /// The clock's value for the random streams (798950: the local time's bytes XORed, plus 1). None in scripted and fast
    /// runs, which are meant to repeat.
    fn clock_seed(&self) -> u32 {
        if self.scripted.is_some() || self.turbo.is_some() {
            return 0;
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let (s, ms) = (now.as_secs(), now.subsec_millis());
        let parts = [s % 60, s / 60 % 60, s / 3600 % 24, s / 86400 % 31, u64::from(ms / 4)];
        parts.iter().fold(0, |a, b| a ^ (*b as u32 & 0xff)) + 1
    }

    fn open(&mut self, vfs: &Arc<Vfs>, renderer: &mut Renderer, audio: Option<&AudioOutput>, path: &str) {
        // The character engine's motion files carry over: an event change drops all but the shared party file.
        // A game that starts (from the title) or loads reads the party file with its first motion file.
        let previous = self.session.as_ref().map(|s| (s.event().state.motion_groups.clone(), s.path.clone()));
        // The engine's globals and the sound driver outlive the event; its sounds stop.
        let kept = self.session.as_ref().map(|s| s.event().hand_over());
        // The music and the voice play on across an event change.
        let (music, voices, sfx) = (self.music.take(), self.voices.take(), self.sfx.take());
        // The field renderer goes on to the next scene with its programs (built once, whatever scene uses
        // them); what belongs to the scene it leaves is let go.
        let mut phyre = self
            .session
            .as_mut()
            .map(|s| std::mem::take(&mut s.phyre))
            .or_else(|| self.kept_renderer.take())
            .unwrap_or_default();
        phyre.clear_scene(renderer);
        self.close(renderer, audio);
        // PhyreScene::initScene lets the autosave's prompt go.
        self.autosave_prompt = None;
        (self.music, self.voices, self.sfx) = (music, voices, sfx);
        self.error = None;
        let game = game_of(path);
        let mut event = match Event::load(vfs, game, path, self.lang) {
            Ok(mut e) => {
                e.sets_up_battles = true;
                e.state.voice.japanese = self.japanese_voices;
                e
            }
            Err(e) => {
                self.error = Some(e);
                self.kept_renderer = Some(phyre);
                return;
            }
        };
        // The map and its layers start reading on worker threads now, beside the rest of the open.
        phyre.prefetch(vfs, event.map_model.iter().chain(event.map_layers.iter()).map(String::as_str));
        // So do the models its header lists, which the original reads before the event runs.
        phyre.prefetch(vfs, event.listed_models().iter().map(String::as_str));
        let mut notes = Vec::new();
        let mut load = |p: &Option<String>| -> Option<ModelInfo> {
            let p = p.as_ref()?;
            match read_model_info(vfs, p) {
                Ok(m) => Some(m),
                Err(e) => {
                    notes.push(format!("{p}: {e}"));
                    None
                }
            }
        };
        let map = load(&event.map_model);
        let layers = load(&event.map_layers);
        if event.map_model.is_none() {
            notes.push("No map found for this event name.".into());
        }
        if let Some(m) = &map {
            let (lo, hi) = map_view_bounds(m);
            self.orbit = OrbitCamera::framing(lo, hi);
        }
        let from_title = previous.as_ref().is_some_and(|(_, p)| p == FFX_TITLE_EVENT);
        if let Some((mut groups, _)) = previous {
            groups.remove_all_but_party();
            event.state.motion_groups = groups;
        }
        if kept.is_none() && path != FFX_TITLE_EVENT {
            // A start past the boot event (a save continued, an event opened): what it sets for the rest of the game.
            event.state.globals.reveal_speed = [2.0; 2];
            event.state.globals.chr_light =
                aerugo_sim::field::chr_light::CharacterLighting::past_the_boot_event();
            event.state.globals.hd_scene = aerugo_sim::field::fog::HdScene::past_the_boot_event();
            // The title fades out before it loads a save or starts a game; the event fades in.
            event.state.globals.screen.fade(1, false, false);
        }
        let boots = kept.is_none() && self.pending_restore.is_none();
        if let Some(k) = kept {
            event.take_over(k);
        }
        if boots {
            event.boot();
        }
        if matches!(self.pending_restore, Some(Restore::Loaded(_))) || from_title {
            event.state.motion_groups.party_pending = true;
        }
        let mut restore_position = None;
        match self.pending_restore.take() {
            Some(Restore::Loaded(save)) => {
                event.restore(&save);
                // 648540(3) once the file is in: its music and texture video.
                event.loaded(&save.image);
                restore_position = save.position;
                notes.push("save image restored".into());
            }
            Some(Restore::MapChange(save)) => event.restore(&save),
            None => {}
        }
        let map_cameras = event
            .map_layers
            .as_ref()
            .and_then(|p| vfs.read(p).ok())
            .and_then(|d| Cluster::parse(d).ok())
            .map(|c| aerugo_formats::camera::read_cameras(&c))
            .filter(|c| !c.is_empty());
        let prebg = event.map_layers.as_deref().map(|p| read_prebg_quads(vfs, p)).unwrap_or_default();
        log::info!("field: {path} (map {})", event.map_model.as_deref().unwrap_or("none"));
        self.session = Some(Session {
            battle_scene: None,
            restore_position,
            jump_choices: Vec::new(),
            map_cameras,
            prebg,
            path: event.path.clone(),
            map_model: event.map_model.clone(),
            map_layers: event.map_layers.clone(),
            event: Arc::new(std::sync::Mutex::new(event)),
            map,
            layers,
            notes,
            phyre,
            ui: Default::default(),
            grid: Default::default(),
            guide_map: Default::default(),
            font: None,
            snapshot: None,
            ahead: None,
            // (The scene's own models come first.)
            fights: FightsAhead { wait: 2 * FIGHTS_LOOK_EVERY, ..FightsAhead::default() },
            captures_seen: 0,
            broken_seen: 0,
            blur_tick: 0,
            picture_at: 0.0,
            lines_seen: 0,
            radial_seen: 0,
        });
        self.last = None;
        self.previous = None;
        self.clock.reset();
    }

    /// Open an event on the next frame.
    /// The script of an FFX event number: the engine's file table (once read), else the first chapter's list.
    fn event_path(&self, n: i32) -> Option<String> {
        usize::try_from(n)
            .ok()
            .and_then(|k| self.file_table.as_ref()?.event_script(k))
            .or_else(|| ffx_event_path(n))
    }

    pub fn open_later(&mut self, event: String) {
        self.pending_open = Some(event);
    }

    fn tick(&mut self, input: Input, vfs: &Vfs) {
        let Some(s) = &mut self.session else { return };
        let mut event = s.event.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        crate::stepper::step_event(&mut event, vfs, input, &mut s.restore_position);
    }

    /// The title's Load Game screen (game screen): the saved games; loading one goes on from where it was saved,
    /// Back returns to the title.
    fn load_menu(&mut self, ui: &mut egui::Ui) {
        // Aerugo's slotN.aesv files, the game's saves (ffx_NNN), then those in Aerugo's own folder that are not among them;
        // read once while the screen is up.
        let slots = self.load_slots.take().unwrap_or_else(|| {
            let dir = aerugo_platform::own_saves_dir();
            let mut slots: Vec<(String, SaveGame)> = Vec::new();
            for n in 1..=9 {
                if let Some(s) = std::fs::read(dir.join(format!("slot{n}.aesv")))
                    .ok()
                    .and_then(|b| SaveGame::from_bytes(&b).ok())
                {
                    slots.push((format!("Aerugo slot {n}"), s));
                }
            }
            slots.extend(steam_saves(&aerugo_platform::saves_dir()));
            let left = crate::savedir::left_behind();
            for (name, save) in steam_saves(&dir) {
                if left.iter().any(|f| f.ends_with(&name)) {
                    slots.push((format!("Aerugo's own {name}"), save));
                }
            }
            slots
        });
        let mut chosen = None;
        let mut back = false;
        let mut pad = self.pad.connected && !self.pad_covered && !self.pause_menu;
        egui::Area::new(egui::Id::new("game-load"))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                game_frame().show(ui, |ui| {
                    ui.set_min_width(420.0);
                    ui.label(egui::RichText::new("Load Game").size(26.0).color(egui::Color32::WHITE));
                    ui.add_space(8.0);
                    if slots.is_empty() {
                        ui.label(
                            egui::RichText::new("No saved games yet.")
                                .size(18.0)
                                .color(egui::Color32::from_gray(210)),
                        );
                    }
                    // (A long list scrolls; the story value is the save image's word at 0xbec.)
                    let height = ui.ctx().content_rect().height() * 0.6;
                    egui::ScrollArea::vertical().max_height(height).show(ui, |ui| {
                        for (n, save) in &slots {
                            let number = i32::from(u16::from_le_bytes([save.image[0], save.image[1]]));
                            let event = save.event.clone().or_else(|| self.event_path(number));
                            let place = event.as_deref().and_then(|e| e.rsplit('/').nth(1)).unwrap_or("?");
                            let story =
                                save.image.get(0xbec..0xbee).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
                            let label = format!("{n} · {place} · story {story}");
                            let save_button = ui.button(egui::RichText::new(label).size(18.0));
                            crate::app::take_focus(ui, &save_button, std::mem::take(&mut pad));
                            if save_button.has_focus() {
                                save_button.scroll_to_me(None);
                            }
                            if save_button.clicked() {
                                chosen = Some(save.clone());
                            }
                        }
                    });
                    ui.add_space(8.0);
                    if ui.button(egui::RichText::new("Back").size(18.0)).clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Backspace))
                    {
                        back = true;
                    }
                });
            });
        if let Some(mut save) = chosen {
            resume_place(&mut save);
            // A remaster save resumes at the event its image names (+0), as game_from_steam does.
            let number = i32::from(u16::from_le_bytes([save.image[0], save.image[1]]));
            match save.event.clone().or_else(|| self.event_path(number)) {
                Some(ev) => {
                    self.pending_open = Some(ev);
                    self.pending_restore = Some(Restore::Loaded(save));
                }
                None => log::error!("load: event {number} of the save is not in the game's file table"),
            }
        } else if back {
            if let Some(s) = &mut self.session {
                s.event().leave_save_screen(false);
            }
        } else {
            self.load_slots = Some(slots);
        }
    }

    /// The save / load screen's frame: opened with the menu, a step each game step since; its end closes the menu
    /// (saved or left) or loads the file chosen.
    fn save_screen_frame(&mut self, vfs: &Arc<Vfs>, mode: u32) {
        use aerugo_sim::field::menu_mode;
        let Some(s) = &mut self.session else { return };
        if self.save_screen.is_none() {
            let mut event = s.event();
            self.save_screen = super::save_screen::SaveScreen::open(
                vfs,
                &mut event,
                menu_mode::kind(mode) == menu_mode::SAVE,
            );
            if self.save_screen.is_none() {
                event.leave_save_screen(false);
                return;
            }
        }
        // A step of the screen for each game step the menu held (their pads, as the field recorded them).
        let mut ended = None;
        let mut event = s.event();
        let pads = std::mem::take(&mut event.state.menu_pads);
        for pad in pads {
            let Some(screen) = self.save_screen.as_mut() else { break };
            ended = screen.step(&mut event, pad);
            if ended.is_some() {
                break;
            }
        }
        drop(event);
        match ended {
            Some(super::save_screen::Ended::AlbhedEnded) => self.save_screen = None,
            Some(super::save_screen::Ended::Closed) => {
                self.save_screen = None;
                s.event().leave_save_screen(false);
            }
            Some(super::save_screen::Ended::Load(bytes)) => {
                self.save_screen = None;
                s.event().state.globals.menu_value_fa = 1;
                match SaveGame::import_steam(aerugo_formats::Game::Ffx, &bytes) {
                    Ok(save) => self.restore(save),
                    Err(e) => log::error!("load: the file chosen does not read: {e}"),
                }
            }
            None => {}
        }
    }

    /// The save screen in its Al Bhed mode (01c5 on worker 0x5045): opened when the field asks, a step each game
    /// step it held; its end is the field's (the result, the letters).
    fn albhed_screen_frame(&mut self, vfs: &Arc<Vfs>) {
        let Some(s) = &mut self.session else { return };
        let mut event = s.event();
        if self.save_screen.is_none() {
            self.save_screen = super::save_screen::SaveScreen::open_mode(
                vfs,
                &mut event,
                aerugo_sim::saveload::Mode::AlbhedRead,
            );
            if self.save_screen.is_none() {
                log::error!("GAP: the save screen's Al Bhed mode did not open; the field waits on it");
                return;
            }
        }
        let pads = std::mem::take(&mut event.state.menu_pads);
        for pad in pads {
            let Some(screen) = self.save_screen.as_mut() else { break };
            if screen.step(&mut event, pad).is_some() {
                self.save_screen = None;
                break;
            }
        }
    }

    /// A save resumes at the place it was saved for, as game_from_steam does.
    fn restore(&mut self, mut save: SaveGame) {
        resume_place(&mut save);
        let number = i32::from(u16::from_le_bytes([save.image[0], save.image[1]]));
        match save.event.clone().or_else(|| self.event_path(number)) {
            Some(ev) => {
                self.pending_open = Some(ev);
                self.pending_restore = Some(Restore::Loaded(save));
            }
            None => log::error!("load: event {number} of the save is not in the game's file table"),
        }
    }

    /// The menu the scripts asked for: saving (save spheres), shops; others just close.
    fn menu_window(&mut self, ui: &mut egui::Ui, mode: u32) {
        if self.game && mode == LOAD_GAME_MENU {
            self.load_menu(ui);
            return;
        }
        use aerugo_sim::field::menu_mode;
        use aerugo_sim::items;
        let slot = &mut self.slot;
        let pad = self.pad.connected && !self.pad_covered && !self.pause_menu;
        let reported_menus = &mut self.reported_menus;
        let Some(s) = &mut self.session else { return };
        let mut close = false;
        egui::Window::new("Menu").collapsible(false).resizable(true).show(ui.ctx(), |ui| {
            let mut event = s.event.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let ev = &mut *event;
            let image = &mut ev.vm.memory.global[0];
            ui.label(format!("Gil: {}", items::gil(image)));
            match menu_mode::kind(mode) {
                menu_mode::SAVE => {
                    ui.label("Save sphere");
                    ui.horizontal(|ui| {
                        ui.label("File ffx_");
                        ui.add(egui::DragValue::new(slot).range(0..=199));
                        if ui.button("Save").clicked() {
                            // The remaster's own file (its header and checksum); the counter goes up per save.
                            ev.state.globals.save_counter = ev.state.globals.save_counter.saturating_add(1);
                            let counter = ev.state.globals.save_counter;
                            let lang = ev.state.language_type.unwrap_or(0) as u8;
                            let bytes = ev.save().export_steam(counter, lang, &ev.state.globals.menu_party);
                            crate::savedir::before_write();
                            let path = aerugo_platform::saves_dir().join(format!("ffx_{slot:03}"));
                            s.notes.push(match write_atomically(&path, &bytes) {
                                Ok(()) => format!("saved to {}", path.display()),
                                Err(e) => format!("save failed: {e}"),
                            });
                        }
                    });
                }
                _ => {
                    if reported_menus.insert(mode) {
                        log::error!(
                            "GAP: menu mode {mode:#010x} (8aa780) is not ported: a stand-in window shows"
                        );
                    }
                    ui.label(format!("Menu {mode:#010x} is not implemented yet."));
                }
            }
            let button = ui.button("Close");
            crate::app::take_focus(ui, &button, pad);
            if button.clicked() || (pad && ui.input(|i| i.key_pressed(egui::Key::Backspace))) {
                close = true;
            }
        });
        if close {
            SimCommand::CloseMenu.apply(&mut s.event(), None);
        }
    }

    /// The sound layers after steps of the game: the queue's commands (music, voice, sound effects), then
    /// each layer's update once a step (30 times a second, as the game's), and their answer to "does this
    /// sound play" (sound command 0x3f) for the game.
    fn sound_step(&mut self, vfs: &Arc<Vfs>, audio: Option<&AudioOutput>, steps: u32) {
        let Some(s) = &mut self.session else { return };
        {
            // (The layers read FFX's sound projects: FFX-2's numbers name other sounds.)
            let st = &mut s.event().state;
            if st.game == Some(Game::Ffx2) {
                let asked = std::mem::take(&mut st.sound.cmds);
                if !asked.is_empty() && !std::mem::replace(&mut self.ffx2_silence, true) {
                    log::error!("GAP: FFX-2's music, voices and sound effects do not play yet");
                }
                return;
            }
        }
        let music =
            self.music.get_or_insert_with(|| crate::music_layer::MusicLayer::new(vfs, self.original_music));
        let mut locked = s.event.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let st = &mut locked.state;
        let event = u32::from(st.scene.unwrap_or(0));
        if let Some(original) = st.music_original.take() {
            self.original_music = original;
            self.music_choice = Some(original);
        }
        music.set_original(vfs, audio, event, self.original_music);
        music.voice_single_project = st.voice.single_project;
        music.run(vfs, audio, event, &mut st.sound.cmds);
        let voices = self.voices.get_or_insert_with(crate::voice_layer::VoiceLayer::new);
        voices.run(vfs, audio, st.scene.unwrap_or(0), &mut st.voice, &mut st.sound.cmds);
        let japanese = st.voice.japanese;
        let sfx = self.sfx.get_or_insert_with(|| crate::sfx_layer::SfxLayer::new(japanese));
        sfx.run(vfs, audio, &st.sound.kept_list, &mut st.sound.cmds);
        for _ in 0..steps {
            music.tick(audio, event);
            voices.tick(audio);
            sfx.tick(audio, 1.0 / 30.0);
        }
        st.sound.sfx_playing = sfx.playing();
    }

    /// The Esc menu's frame: its input, what it asks (sounds, pauses, quitting); the game held while it is up.
    fn esc_menu_frame(
        &mut self,
        vfs: &Arc<Vfs>,
        audio: Option<&AudioOutput>,
        esc_pressed: bool,
        held: u32,
        (mouse_down, wheel): (bool, Vec<f32>),
        ms: f64,
    ) {
        let Some(menu) = &mut self.esc_menu else {
            if esc_pressed {
                log::error!("GAP: no Esc menu (its movie did not read)");
            }
            return;
        };
        let game = match &self.session {
            Some(s) => {
                let e = s.event();
                let image = &e.vm.memory.global[0];
                aerugo_sim::escmenu::EscGame {
                    story: image.get(0xbec..0xbee).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])),
                    menu_running: e.state.menu.is_some(),
                    event: i32::from(e.state.scene.unwrap_or(0)),
                    sound_effects_paused: self.sfx.as_ref().is_some_and(crate::sfx_layer::SfxLayer::paused),
                    voice_paused: self.voices.as_ref().is_some_and(|v| v.state_word() != 0),
                    movie_playing: self.movie.is_playing(),
                }
            }
            None => aerugo_sim::escmenu::EscGame::default(),
        };
        let input = aerugo_sim::escmenu::EscInput {
            esc_pressed,
            held,
            held_before: std::mem::replace(&mut self.esc_held_before, held),
            stick: [self.pad.left[0], -self.pad.left[1]],
            pad_down: self.pad.held_numbers(),
            keys_down: crate::keys::numbers_held(&self.keys),
            mouse: self.esc_pointer,
            mouse_down,
            wheel,
        };
        menu.frame(input, &game, ms);
        self.pause_menu = menu.is_up();
        let asks = std::mem::take(&mut menu.asks);
        let mut sounds = false;
        for a in asks {
            use aerugo_sim::escmenu::EscAsk;
            match a {
                EscAsk::Click(n) => {
                    if let Some(s) = &self.session {
                        s.event().state.sound.play_simple_pub(n as i32 | i32::MIN, 0x3f, 0x7f);
                        sounds = true;
                    }
                }
                EscAsk::SoundEffectsPaused(on) | EscAsk::VoicePaused(on) => {
                    let id = if matches!(a, EscAsk::SoundEffectsPaused(_)) { 0x3a } else { 8 };
                    if let Some(s) = &self.session {
                        s.event().state.sound.host_command(id, [i32::from(on), 0, 0, 0]);
                        sounds = true;
                    }
                }
                EscAsk::MoviePaused(on) => self.movie.set_paused(on, audio),
                EscAsk::Quit => {
                    self.pause_menu = false;
                    self.quit = true;
                }
                EscAsk::Setting(id, v) => self.setting_changes.push((id, v)),
                EscAsk::Binding(slot, key) => self.binding_changes.push((slot, key)),
                EscAsk::ChangeParameter(k) => {
                    if let Some(s) = &self.session {
                        s.event().esc_change_parameter(k);
                    }
                }
            }
        }
        // (The game is held: its sound commands run now.)
        if sounds {
            self.sound_step(vfs, audio, 0);
        }
    }

    /// The special features' frame: what the game shows them, their keys, their asks (tips, icons, Turbo's mute:
    /// Sg_SetMuteSound 821c60 → commands 0x39, 0x3a and the voice's mute), their state into the game's; Turbo's
    /// speed (1, 2 or 4).
    fn features_frame(&mut self, pressed: u32, before: &crate::snapshot::HostView) -> u32 {
        let Some(s) = &self.session else { return 1 };
        let (game, refused) = {
            let mut e = s.event();
            let refused = std::mem::take(&mut e.state.auto_battle_refused);
            let image = &e.vm.memory.global[0];
            let game = aerugo_sim::special_features::Game {
                event: i32::from(e.state.scene.unwrap_or(0)),
                story: image.get(0xbec..0xbee).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])),
                battle: e.state.battle.as_ref().is_some_and(|b| b.1),
                // 7816b0: the area record's first word << 16 + the formation's id byte ([112a9fc]: the group's
                // +5 + 2 · formation); the magic file a battle plays ([c64ca0] while loaded).
                battle_id: e
                    .state
                    .battle
                    .as_ref()
                    .filter(|b| b.1)
                    .and_then(|(b, _)| {
                        let table = e.state.encounters.as_ref()?;
                        let area = table.areas.get(b.area)?;
                        Some((u32::from(area.id) << 16) + u32::from(b.formation_id))
                    })
                    .unwrap_or(0),
                battle_magic: e
                    .state
                    .battle_state
                    .as_ref()
                    .and_then(|b| b.magic_file)
                    .and_then(|m| u32::try_from(m).ok()),
                battle_menu: e.state.battle_state.as_ref().is_some_and(|b| b.menu.slot.is_some()),
                player_control: e.state.user_control,
                movie: e.state.movie.as_ref().is_some_and(|m| m.playing),
                save_screen: self.save_screen.is_some(),
                menu: e.state.menu.is_some(),
                sphere_grid: false,
                overdrive_input: before.battle.as_ref().is_some_and(|b| b.limit_window.is_some()),
                tips_up: self.features.tips_up(),
            };
            (game, refused)
        };
        if refused {
            self.features.state.auto_battle_refused(&game);
        }
        self.features.frame(pressed, &game);
        let speed = self.features.state.speed(&game);
        let menu = self.esc_menu.as_ref();
        let mutes = self.features.take_asks(|n| menu.map(|m| m.raw_text(n)).unwrap_or_default());
        let mut e = s.event();
        for on in mutes {
            let sound = &mut e.state.sound;
            sound.host_command(0x39, [0; 4]);
            sound.host_command(0x3a, [i32::from(on), 0, 0, 0]);
            sound.host_command(0, [i32::from(on), 2, 0, 0]);
        }
        e.state.specials = self.features.state.clone();
        speed as u32
    }

    /// Aerugo's play-test tools (not the original's; F1–F5 are its special features): F6 (or the pad's Select during a
    /// movie) skips the movie to its end, F7 steps the game speed (1×, 2×, 4×, 8×), F8 saves to the quick slot,
    /// F9 loads it. Each shows a note at the top left for two seconds.
    fn play_test_tools(&mut self, ui: &egui::Ui, movie_playing: bool) {
        let (f6, f7, f8, f9) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::F6),
                i.key_pressed(egui::Key::F7),
                i.key_pressed(egui::Key::F8),
                i.key_pressed(egui::Key::F9),
            )
        });
        let select_now = self.pad.buttons & bit::SELECT != 0;
        let select = select_now && !std::mem::replace(&mut self.select_before, select_now);
        let path = aerugo_platform::own_saves_dir().join("quick.aesv");
        let mut note = None;
        if (f6 || select)
            && movie_playing
            && let Some(s) = &self.session
        {
            SimCommand::SkipMovie.apply(&mut s.event(), None);
            note = Some("movie skipped".to_owned());
        }
        if f7 {
            self.play_speed = match self.play_speed {
                1 => 2,
                2 => 4,
                4 => 8,
                _ => 1,
            };
            note = Some(format!("game speed {}x", self.play_speed));
        }
        if f8 && let Some(s) = &self.session {
            let bytes = {
                let mut event = s.event();
                event.saves_music();
                event.save().to_bytes()
            };
            note = Some(match write_atomically(&path, &bytes) {
                Ok(()) => "quick save written".to_owned(),
                Err(e) => format!("quick save failed: {e}"),
            });
        }
        if f9 {
            let loaded = std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| SaveGame::from_bytes(&b).map_err(|e| e.to_string()));
            note = Some(match loaded {
                Ok(save) => {
                    if let Some(ev) = save.event.clone() {
                        self.pending_open = Some(ev);
                    }
                    self.pending_restore = Some(Restore::Loaded(save));
                    "quick save loaded".to_owned()
                }
                Err(e) => format!("quick load failed: {e}"),
            });
        }
        if let Some(n) = note {
            log::info!("play-test: {n}");
            self.toast = Some((n, Instant::now()));
        }
        if let Some((text, at)) = &self.toast {
            if at.elapsed().as_secs_f32() < 2.0 {
                egui::Area::new(egui::Id::new("play-test-toast"))
                    .anchor(egui::Align2::LEFT_TOP, egui::vec2(16.0, 16.0))
                    .order(egui::Order::Foreground)
                    .show(ui.ctx(), |ui| {
                        game_frame().show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(text.as_str()).size(18.0).color(egui::Color32::WHITE),
                            );
                        });
                    });
            } else {
                self.toast = None;
            }
        }
    }

    /// The play time (86ca20, a callback of the original's display interrupt: every displayed frame, whatever runs):
    /// the save image's +0xbc counts the application clock's seconds — once more than 1.001 s went by since the last
    /// count, the time gone added and cut to a whole second, the last count the clock's whole seconds — up to
    /// 3599999 (999:59:59), where it stays. (Runs with nobody at the keyboard count game time, so that they repeat.)
    fn count_play_time(&mut self) {
        let Some(s) = &self.session else { return };
        let now = match self.turbo {
            Some(_) => (self.steps_run as f64 / 30.0) as f32,
            None => self.started.elapsed().as_secs_f32(),
        };
        let mut e = s.event();
        let Some(play) = e.vm.memory.global[0].get_mut(0xbc..0xc0) else { return };
        let count = u32::from_le_bytes([play[0], play[1], play[2], play[3]]);
        let gone = now - self.play_clock_last;
        if count > 3_599_998 {
            play.copy_from_slice(&3_599_999u32.to_le_bytes());
            return;
        }
        if gone <= 1.001 {
            return;
        }
        // (The count through a float, the time gone added in the x87's precision, cut.)
        let counted = (f64::from(count as f32) + f64::from(gone)).trunc() as u32;
        play.copy_from_slice(&counted.to_le_bytes());
        self.play_clock_last = now.trunc();
    }

    /// Start or stop the movie player to follow the scripts' movie.
    fn sync_movie(&mut self, vfs: &Arc<Vfs>, renderer: &mut Renderer, audio: Option<&AudioOutput>) {
        let want = self.session.as_ref().and_then(|s| crate::snapshot::HostView::of(&s.event()).movie);
        if want.as_deref() != self.movie.playing_path() {
            // (RenderVideoAndItsUI 653960's scene over the film: the frame's draw, with the snapshot's film_scene.)
            match want {
                Some(path) => self.movie.open(vfs, renderer, audio, path),
                None => self.movie.close(renderer, audio),
            }
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        vfs: &Arc<Vfs>,
        renderer: &mut Renderer,
        audio: Option<&AudioOutput>,
    ) {
        let mut picked = None;
        if !self.game {
            let files = self.files.get_or_insert_with(|| FileList::new(vfs, |p| p.ends_with(".ebp")));
            egui::Panel::left("field-files").resizable(true).default_size(260.0).show(ui, |ui| {
                picked = files.ui(ui);
            });
        }
        if self.file_table.is_none() {
            self.file_table = aerugo_sim::field::FileTable::load(vfs);
        }
        if std::mem::take(&mut self.opening_due) {
            self.opening = super::opening::start(vfs, self.lang);
        }
        if self.game && self.pause_screen.is_none() && std::mem::take(&mut self.pause_screen_due) {
            self.pause_screen = super::opening::pause_screen(vfs);
            self.autosave_movie = super::opening::autosave_movie(vfs);
            self.esc_menu =
                super::opening::esc_menu(vfs, self.lang, self.esc_bindings.clone(), self.esc_pages.clone());
            self.features.load(vfs, aerugo_sim::field::language_type(self.lang).unwrap_or(0));
        }
        // The opening's last frame (Finish called) has been drawn: the game's steps begin.
        if self.opening.as_ref().is_some_and(|o| o.finished) {
            log::info!("the opening screen finished");
            self.opening = None;
        }
        if let Some(n) = self.pending_open_number.take() {
            match self.event_path(n) {
                Some(p) => self.pending_open = Some(p),
                None => {
                    log::error!("load: event {n} of the save is not in the game's file table");
                    self.pending_restore = None;
                    self.pending_open = Some(FFX_TITLE_EVENT.to_owned());
                }
            }
        }
        if let Some(p) = picked.or_else(|| self.pending_open.take()) {
            let started = Instant::now();
            self.open(vfs, renderer, audio, &p);
            crate::phyre::slow("an event's open", &p, started);
            if std::mem::take(&mut self.loading_screen_due) && started.elapsed().as_secs_f32() > 1.5 {
                self.loading.activate();
                self.loading.drawing = true;
                self.loading.update(started.elapsed().as_secs_f32());
                self.loading.drawing = false;
                self.loading.asked = false;
            }
        }
        // Input and timing.
        // The keyboard through the remaster's bindings (crate::keys): the arrows walk (Shift held: slower), C or
        // Enter confirms and talks, X or Backspace cancels, Z talks with the second button, Escape skips a movie
        // (on the game screen, otherwise pauses).
        self.photo_mode(ui);
        // (In photo mode nothing is the game's.)
        if self.photo.is_some() {
            self.keys.clear();
            self.pad = PadState { connected: self.pad.connected, ..PadState::default() };
        }
        let keys_word = crate::keys::pad_word(&self.keys);
        let keys_pressed = keys_word & !self.keys_before;
        self.keys_before = keys_word;
        // The device used last (632a30): a pad button sets it; a bound key with the pad and its stick idle clears
        // it.
        if self.pad.buttons != 0 {
            self.pad_in_use = true;
        } else if keys_word != 0 && self.pad.left == [0.0; 2] {
            self.pad_in_use = false;
        }
        let k = |pos: u32, neg: u32| {
            f32::from(u8::from(keys_word & pos != 0)) - f32::from(u8::from(keys_word & neg != 0))
        };
        let stick = [k(bit::RIGHT, bit::LEFT), k(bit::UP, bit::DOWN)];
        let now = keys_pressed | std::mem::take(&mut self.pad_pressed);
        let (confirm_now, alt_now, cancel_now) =
            (now & bit::CONFIRM != 0, now & bit::SQUARE != 0, now & bit::CANCEL != 0);
        let walk = ui.input(|i| i.modifiers.shift);
        let stick = if self.pad.left == [0.0; 2] { stick } else { self.pad.left };
        let pad_held = if self.takes_start() { self.pad.buttons } else { self.pad.buttons & !bit::START };
        let escape =
            ui.input(|i| i.key_pressed(egui::Key::Escape)) && !std::mem::take(&mut self.ignore_escape);
        let escape = escape && self.photo.is_none();
        let now_s = self.started.elapsed().as_secs_f32();
        let from = std::mem::replace(&mut self.esc_script_at, now_s);
        let escape = escape || self.esc_script.iter().any(|&t| from < t && t <= now_s);
        // The buttons held, as the scripts' word has them (confirm 0x20, with Start 0x800 on the game screen so
        // that a key also skips the logos to the title; cancel 0x40; the second talk button 0x80; the d-pad).
        let game = self.game;
        let held = (pad_held
            | keys_word
            | if (pad_held | keys_word) & bit::CONFIRM != 0 && game { bit::START } else { 0 })
            & !aerugo_sim::special_features::key::ALL;
        // What the windows read of the game as the frame begins (before its steps).
        let before =
            self.session.as_ref().map(|s| crate::snapshot::HostView::of(&s.event())).unwrap_or_default();
        if before.battle.as_ref().is_some_and(|b| b.limit_window.is_some() || b.waiting.is_some()) {
            self.window_pad |= keys_pressed;
        }
        // Triangle (V) opens the main menu on the game screen; the Start key pauses the game.
        if self.game && !self.pause_menu && keys_pressed & bit::TRIANGLE != 0 {
            self.window_pad |= bit::TRIANGLE;
        }
        if self.takes_start() && keys_pressed & bit::START != 0 {
            self.window_pad |= bit::START;
        }
        // Aerugo's own: a button during the opening screen or the logos goes straight to the title menu.
        if self.game && !self.pause_menu {
            let button = now & (bit::CONFIRM | bit::CANCEL | bit::START) != 0;
            let logos = self.session.as_ref().is_some_and(|s| s.path.ends_with(LOGOS_EVENT));
            if button && (self.opening.is_some() || logos) {
                self.go_to_title_menu();
            }
        }
        if self.to_title_menu && (self.session.is_some() && self.title_way() != Some(false)) {
            self.to_title_menu = false;
        }
        let (confirm_now, cancel_now, alt_now) =
            if self.to_title_menu { (false, false, false) } else { (confirm_now, cancel_now, alt_now) };
        let held = if self.to_title_menu { bit::START } else { held };
        let movie_playing =
            self.session.as_ref().is_some_and(|s| s.event().state.movie.as_ref().is_some_and(|m| m.playing));
        // The Esc menu (the keyboard's Esc; during a movie too, which it pauses, as the original). While it is up the
        // game is held: no steps, its input withheld (the original skips the game's update).
        if self.game && !self.pause_menu {
            self.play_test_tools(ui, movie_playing);
        }
        if self.game {
            let esc_pressed = escape && self.opening.is_none();
            let held = keys_word | self.pad.buttons;
            let ms = self.last.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0);
            if self.loading.state != 0 {
                self.loading.update((ms as f32) / 1000.0);
            }
            let mouse = ui.input(|i| {
                let wheel = i
                    .events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::MouseWheel { delta, .. } if delta.y != 0.0 => Some(delta.y.signum()),
                        _ => None,
                    })
                    .collect::<Vec<f32>>();
                (i.pointer.primary_down(), wheel)
            });
            self.esc_menu_frame(vfs, audio, esc_pressed, held, mouse, ms);
        }
        let (stick, confirm_now, alt_now, cancel_now) = if self.pause_menu {
            ([0.0, 0.0], false, false, false)
        } else {
            (stick, confirm_now, alt_now, cancel_now)
        };
        let talks = confirm_now || alt_now;
        self.confirm |= confirm_now;
        self.alt |= alt_now;
        self.cancel |= cancel_now;
        // The special features (the scene update's part, skipped while the Esc menu holds the game): their keys,
        // Turbo's speed for this frame's steps.
        // (Under AERUGO_TURBO the scripted feature keys go by game time, 30 steps a second.)
        let (f_from, f_now) = match self.turbo {
            Some(_) => {
                let now = self.steps_run as f32 / 30.0;
                (std::mem::replace(&mut self.feature_script_at, now), now)
            }
            None => (from, now_s),
        };
        let scripted_features = self
            .feature_script
            .iter()
            .filter(|&&(t, _)| f_from < t && t <= f_now)
            .fold(0, |w, &(_, b)| w | b);
        let turbo = if self.game && !self.pause_menu {
            self.features_frame(
                (keys_pressed | scripted_features) & aerugo_sim::special_features::key::ALL,
                &before,
            )
        } else {
            1
        };
        let now = Instant::now();
        self.features.advance(self.last.map_or(0.0, |t| (now - t).as_secs_f64() * 1000.0));
        let elapsed = self.last.map_or(std::time::Duration::ZERO, |t| now - t);
        self.last = Some(now);
        let steps = if self.paused || self.pause_menu {
            self.alpha = 1.0;
            u32::from(std::mem::take(&mut self.step_once))
        } else {
            let s = self.clock.advance(elapsed);
            self.alpha = s.alpha;
            s.ticks
        };
        // The game screen never draws a scene whose scripts have not run yet (the original's first frame of an
        // event runs them before its draw): a scene just opened takes its first step now.
        // (The opening's frames go by the clock alone, or the fast-forward's count.)
        let clock_steps = match self.turbo {
            Some(n) if !self.paused && !self.pause_menu => n,
            _ => steps,
        };
        let steps = steps * self.play_speed * turbo;
        if let Some(stepper) = &self.stepper {
            stepper.set_speed(self.play_speed * turbo);
        }
        let unstepped = self.game && self.session.as_ref().is_some_and(|s| !s.event().arrived);
        let steps = if unstepped && !self.paused && !self.pause_menu { steps.max(1) } else { steps };
        // AERUGO_TURBO=<n>: n steps every drawn frame, whatever the clock says (a scripted run nobody watches;
        // sound and movies no longer keep time with it).
        let steps = match self.turbo {
            Some(n) if !self.paused && !self.pause_menu => {
                self.alpha = 1.0;
                if self.turbo_until.is_some_and(|until| self.steps_run >= until) { 1 } else { n }
            }
            _ if self.to_title_menu && !self.paused && !self.pause_menu => TO_TITLE_STEPS,
            _ => steps,
        };
        // The steps on a thread of their own (asked for, on the game screen, and not in a scripted or
        // fast-forward run): this frame only runs a new scene's first step itself (before its first draw), hands
        // the thread the buttons and takes in what it has published.
        let skipping = self.skip.running() && !self.paused && !self.pause_menu;
        let threaded = self.sim_thread
            && !skipping
            && self.game
            && self.scripted.is_none()
            && self.turbo.is_none()
            && !self.to_title_menu;
        if skipping && let Some(t) = &self.stepper {
            t.set_running(false);
        }
        let steps = if threaded { u32::from(unstepped && !self.paused && !self.pause_menu) } else { steps };
        // While the opening plays the game takes no steps (initscene's loop only draws it): a movie frame for each
        // of the clock's.
        let steps = match &mut self.opening {
            Some(o) => {
                for _ in 0..clock_steps {
                    o.advance();
                    if o.finished {
                        break;
                    }
                }
                0
            }
            None => steps,
        };
        // A button in a menu is answered at once: the next step is run before its time, its 2D layer drawn from now on;
        // the clock's next step is then that one (so the game keeps its 30 steps a second, and its scene its pace).
        let pressed = self.confirm || self.cancel || self.alt || self.window_pad != 0;
        let early = pressed
            && steps == 0
            && self.menu_up
            && !threaded
            && self.game
            && !self.paused
            && !self.pause_menu
            && self.scripted.is_none()
            && self.turbo.is_none()
            && self.opening.is_none()
            && self.session.as_ref().is_some_and(|s| s.ahead.is_none());
        // (A scene is skipped for a part of the frame, however many steps that makes.)
        let skip_until = skipping.then(|| Instant::now() + std::time::Duration::from_millis(60));
        let mut steps = if skipping { u32::MAX - 1 } else { steps };
        let steps_before = self.steps_run;
        if steps > 0
            && let Some(s) = &mut self.session
            && let Some(ahead) = s.ahead.take()
        {
            self.previous = s.snapshot.replace(ahead);
            steps -= 1;
        }
        for _ in 0..steps + u32::from(early) {
            if let Some(until) = skip_until {
                let left = self.session.as_ref().is_some_and(|s| s.event().state.jump.is_none());
                if !left || !self.skip.running() || self.pending_open.is_some() || Instant::now() >= until {
                    break;
                }
            }
            // (The title's choice is up, or another event opens: the fast way ends on that very step.)
            if self.to_title_menu && (self.title_way() != Some(false) || self.pending_open.is_some()) {
                break;
            }
            let scene_from = self.previous.clone().filter(|_| early);
            // (A fast-forward run draws the steps as they are.)
            if let Some(s) = &mut self.session {
                self.previous = match self.turbo {
                    Some(_) => None,
                    None if skipping => None,
                    None => Some(s.snapshot.take().unwrap_or_else(|| {
                        Arc::new(crate::snapshot::FrameSnapshot::of(
                            &s.event.lock().unwrap_or_else(std::sync::PoisonError::into_inner),
                        ))
                    })),
                };
            }
            // AERUGO_INPUT: the scripted buttons of this step, over the keyboard's.
            let scripted = match (&mut self.scripted, &self.session) {
                (Some(script), Some(s)) => {
                    let mut event = s.event();
                    // `menu=<mode>@<step>`: the menu asked for once the player has control from that step on.
                    if let Some((mode, at)) = script.menu
                        && script.step >= at
                        && event.state.user_control
                        && event.state.menu.is_none()
                    {
                        event.state.menu = Some(aerugo_sim::field::MenuRequest { mode, open: false });
                        script.menu = None;
                        script.opened_menu = Some(mode);
                    }
                    // `battle=<name>@<step>`: that battle started as a script would (7002).
                    if let Some((name, at)) = &script.battle
                        && script.step >= *at
                        && event.state.user_control
                        && event.state.battle.is_none()
                    {
                        let table = event.state.encounters.clone();
                        let found = table.as_ref().and_then(|t| match name.rsplit_once('_') {
                            Some((area, n)) => {
                                let area = t.areas.iter().find(|a| a.name == area)?;
                                t.label(u32::from(area.id) << 16 | n.parse::<u32>().ok()?)
                            }
                            None => t.label(u32::from_str_radix(name, 16).ok()?),
                        });
                        if found.is_none() {
                            log::error!("scripted run: no battle {name}");
                        }
                        event.state.battle_flag = 0;
                        event.state.battle = found.map(|b| (b, false));
                        script.battle = None;
                    }
                    // `AERUGO_BATTLE_COMMANDS` for monsters: `<slot>:<command>[:<target slot, ff the party>]`.
                    if let Some(b) = event.state.battle_state.as_mut()
                        && b.chosen_for_monsters.is_empty()
                        && let Ok(text) = std::env::var("AERUGO_BATTLE_COMMANDS")
                    {
                        let chosen = text.split(',').filter_map(|entry| {
                            let mut v = entry.split(':').map(|x| u16::from_str_radix(x.trim(), 16));
                            let (slot, command) = (v.next()?.ok()?, v.next()?.ok()?);
                            let on = match v.next().and_then(Result::ok) {
                                None => 0,
                                Some(0xff) => (0..3)
                                    .map(|k| b.front_line[k])
                                    .filter(|&s| s != 0xff)
                                    .fold(0, |all, s| all | 1 << s),
                                Some(s) => 1 << s,
                            };
                            (slot >= 0x14).then_some((slot as u8, command, on))
                        });
                        b.chosen_for_monsters = chosen.collect();
                    }
                    // Where a scripted run stands, every five seconds (for a run nobody watches).
                    if script.step.is_multiple_of(150) {
                        let st = &event.state;
                        log::info!(
                            "scripted run: step {} tick {} control {} movie {:?} menu {:?} battle {} windows {:?} \
                             fades {:?} voice {} talk {}",
                            script.step,
                            event.tick,
                            st.user_control,
                            st.movie.as_ref().map(|m| m.playing),
                            event.open_menu(),
                            event.running_battle().is_some(),
                            st.windows
                                .iter()
                                .enumerate()
                                .filter(|(_, w)| w.to.text.on || w.atel_state != 0)
                                .map(|(i, w)| {
                                    let (t, f) = (&w.to.text, &w.to.frame);
                                    format!(
                                        "#{i} msg {:?} state {} mode {:#x} flags {:#x} counts {:#x} style {:?} \
                                         text(on {} hidden {} phase {} state {} shown {}/{} wait {} choices {}) \
                                         frame(on {} state {}) active {} choice {:?}",
                                        w.message,
                                        w.atel_state,
                                        w.mode,
                                        w.flags,
                                        w.entry_counts,
                                        w.style,
                                        t.on,
                                        t.hidden,
                                        t.phase,
                                        t.state,
                                        t.shown,
                                        t.count,
                                        t.wait,
                                        t.choices,
                                        f.on,
                                        f.state,
                                        w.to.active,
                                        w.to.choice,
                                    )
                                })
                                .collect::<Vec<_>>(),
                            st.globals.screen.passes.iter().map(|p| p.alpha).collect::<Vec<_>>(),
                            st.voice.playing,
                            st.talk.is_some(),
                        );
                    }
                    script.step(&event.state, &s.path)
                }
                _ => ScriptedStep::default(),
            };
            let stick = if scripted.stick == [0.0, 0.0] { stick } else { scripted.stick };
            let held = held | scripted.held;
            self.window_pad |= scripted.pad;
            self.confirm |= scripted.confirm;
            self.cancel |= scripted.cancel;
            let stick_pressed = stick != [0.0, 0.0] && self.last_stick == [0.0, 0.0];
            self.last_stick = stick;
            // A scripted run's keys in the battle menu.
            if let Some(keys) = &self.battle_keys {
                let waits =
                    self.session.as_ref().is_some_and(|s| s.event().battle_awaits_command().is_some());
                self.battle_waited = if waits { self.battle_waited + 1 } else { 0 };
                if waits {
                    self.window_pad |= keys.at(self.battle_waited);
                }
            }
            let input = Input {
                stick,
                confirm: std::mem::take(&mut self.confirm),
                cancel: std::mem::take(&mut self.cancel),
                alt: std::mem::take(&mut self.alt),
                stick_pressed,
                walk,
                pad: std::mem::take(&mut self.window_pad),
                held: if self.pause_menu { 0 } else { held },
                right_stick: if self.pause_menu { [0.0; 2] } else { self.pad.right },
                analog: self.pad.connected,
                clock: self.clock_seed(),
            };
            let input = if skipping { self.skipped_input() } else { input };
            let started = Instant::now();
            self.tick(input, vfs);
            if let Some(s) = &mut self.session {
                s.snapshot = None;
                if early {
                    // (The scene goes on between the two steps it was between.)
                    let step = Arc::new(crate::snapshot::FrameSnapshot::of(&s.event()));
                    s.ahead = Some(step);
                    s.snapshot = std::mem::replace(&mut self.previous, scene_from);
                }
            }
            crate::phyre::slow("a game step", "", started);
            self.steps_run += 1;
            let stepped = Instant::now();
            self.sound_step(vfs, audio, 1);
            if skipping {
                self.skip_spent[0] += stepped - started;
                self.skip_spent[1] += stepped.elapsed();
            }
            if skipping && let Some(s) = &self.session {
                let flow = s.event().flow();
                self.skip.observe(flow, 1, false, false);
            }
        }
        if threaded {
            let clock = self.clock_seed();
            let stepper = self.stepper.get_or_insert_with(|| crate::stepper::Stepper::new(vfs.clone()));
            match &mut self.session {
                Some(s) => {
                    if !stepper.has_event(&s.event) {
                        stepper.set_event(Some(s.event.clone()), s.restore_position.take());
                    }
                }
                None => stepper.set_event(None, None),
            }
            stepper.set_running(
                self.session.is_some() && !self.paused && !self.pause_menu && self.opening.is_none(),
            );
            stepper.push_input(crate::stepper::StepInput {
                stick,
                walk,
                held: if self.pause_menu { 0 } else { held },
                confirm: std::mem::take(&mut self.confirm),
                cancel: std::mem::take(&mut self.cancel),
                alt: std::mem::take(&mut self.alt),
                pad: std::mem::take(&mut self.window_pad),
                right_stick: if self.pause_menu { [0.0; 2] } else { self.pad.right },
                analog: self.pad.connected,
                clock,
            });
            let (ran, at) = {
                let p = stepper.published();
                let ran = p.steps - self.seen_steps;
                self.seen_steps = p.steps;
                if ran > 0 {
                    self.previous = p.previous.clone();
                    if let (Some(s), Some(snapshot)) = (&mut self.session, &p.snapshot) {
                        s.snapshot = Some(snapshot.clone());
                    }
                }
                (ran, p.at)
            };
            // The share of the next step's time gone by (the blend between the last two steps).
            self.alpha = at.map_or(1.0, |at| {
                (at.elapsed().as_secs_f32() / crate::stepper::Stepper::period().as_secs_f32()).clamp(0.0, 1.0)
            });
            if ran > 0 {
                self.steps_run += ran;
                self.sound_step(vfs, audio, ran.min(4) as u32);
            }
        }
        let ran = (self.steps_run - steps_before) as u32;
        let cancel_held = (pad_held | keys_word) & bit::CANCEL != 0;
        self.watch_scene(audio, ran, cancel_held, talks, elapsed.as_secs_f32().min(0.1));
        self.sync_movie(vfs, renderer, audio);
        // The pause screen: what the game's pause told it, then its frames (one a clock tick, shown or not).
        if let (Some(view), Some(s)) = (&mut self.pause_screen, &self.session) {
            let calls = std::mem::take(&mut s.event().state.pause.calls);
            for c in calls {
                match c {
                    aerugo_sim::field::pause::Call::Show(word) => view.show(word),
                    aerugo_sim::field::pause::Call::Hide => view.hide(),
                    aerugo_sim::field::pause::Call::Off => view.shown = false,
                }
            }
            for _ in 0..clock_steps {
                view.advance();
            }
        }
        // The autosave the game wrote this frame: the file, then the prompt (a new one each time).
        if let Some(s) = &self.session
            && let Some(file) = s.event().state.autosave_file.take()
        {
            super::save_screen::write_autosave(&file);
            self.autosave_prompt =
                self.autosave_movie.clone().map(aerugo_sim::flash::autosave::AutoSavingView::new);
        }
        if let Some(view) = &mut self.autosave_prompt {
            for _ in 0..clock_steps {
                view.advance();
            }
        }
        // What the windows read of the game after the frame's steps.
        let mut host =
            self.session.as_ref().map(|s| crate::snapshot::HostView::of(&s.event())).unwrap_or_default();
        self.vibration = if self.pause_menu || self.skip.running() { [0; 2] } else { host.vibration };
        self.count_play_time();
        self.full_menu_up = host.open_menu.is_some();
        self.menu_up = host.open_menu.is_some()
            || host.battle.as_ref().is_some_and(|b| b.limit_window.is_some() || b.waiting.is_some());
        // (The results screen and the main menu are the game's own.)
        use aerugo_sim::field::menu_mode;
        // The save / load screen (the remaster's own) on the game screen: a step of it a game step. A scripted run
        // leaves save spheres at once unless it asked for the menu itself (`menu=`); the title's Load screen it plays.
        let save_mode = host.open_menu.filter(|&m| {
            self.game
                && matches!(menu_mode::kind(m), menu_mode::SAVE | menu_mode::LOAD)
                && self
                    .scripted
                    .as_ref()
                    .is_none_or(|s| s.opened_menu == Some(m) || menu_mode::kind(m) == menu_mode::LOAD)
        });
        // 01c5 on worker 0x5045: the save screen in its Al Bhed mode while the field holds for it.
        let albhed = self.game
            && self.session.as_ref().is_some_and(|s| s.event().state.globals.albhed_read.screen_up());
        match save_mode {
            Some(mode) => self.save_screen_frame(vfs, mode),
            None if albhed => self.albhed_screen_frame(vfs),
            None => self.save_screen = None,
        }
        // (The main menu, the results, the shops, the name entry, the help screens, the lessons and the save screen are
        // the game's own screens; the others stand-ins.)
        if let Some(mode) = host.open_menu.filter(|&m| {
            !menu_mode::is_results(m)
                && m != menu_mode::MAIN
                && !menu_mode::is_module_alone(m)
                && !matches!(menu_mode::kind(m), menu_mode::HELP | menu_mode::LESSON)
                && save_mode != Some(m)
        }) {
            self.menu_window(ui, mode);
            // A scripted run closes the stand-in menu itself (its Close button), nobody being there to.
            if self.scripted.is_some()
                && mode != LOAD_GAME_MENU
                && let Some(s) = &mut self.session
            {
                log::info!("scripted run: menu {mode:#010x} closed");
                SimCommand::CloseMenu.apply(&mut s.event(), None);
            }
        }
        // Battles run in the sim; this window stands in for the battle screen and menu: it lists who fights and,
        // while a character waits for a command, offers its menus (the command lists) and then every combatant
        // as the target (the command's own targeting rules are the sim's).
        // (The event sets its battles up itself, at the end of the step that starts one. One that is not set
        // up here was started outside a step: it is set up now and the view taken again.)
        if host.battle.as_ref().is_some_and(|b| !b.set_up)
            && let Some(s) = &mut self.session
        {
            let mut event = s.event();
            SimCommand::SetUpBattle.apply(&mut event, Some(vfs));
            host = crate::snapshot::HostView::of(&event);
        }
        if let Some(s) = &mut self.session
            && let Some(view) = host.battle.as_ref()
        {
            let b = view.battle;
            let (name, roster, waiting) = (&view.name, &view.roster, view.waiting);
            let mut chosen: Option<u16> = None;
            let mut pick: Option<([u16; 2], String)> = None;
            let mut skip = false;
            // Outside the game screen: who fights, and the overdrive input window's state (the game screen
            // draws the window itself).
            if !self.game {
                egui::Window::new("Battle").collapsible(false).show(ui.ctx(), |ui| {
                    if !self.game {
                        ui.label(format!(
                            "{} battle {name} (group {}, formation {}).",
                            if b.scripted { "Scripted" } else { "Random" },
                            b.group,
                            b.formation
                        ));
                        for c in roster {
                            ui.label(format!(
                                "{:#04x} {}: HP {}/{} MP {}/{} wait {}",
                                c.slot, c.name, c.hp, c.max_hp, c.mp, c.max_mp, c.wait
                            ));
                        }
                        skip = ui.button("End the battle (host)").clicked();
                    }
                    if let Some(w) = &view.limit_window {
                        limit_window_ui(ui, w);
                    }
                });
            }
            let mut pays = 0;
            // A scripted run fights by itself: the first plain command of the menus (Attack) on the first
            // enemy standing, or the command `AERUGO_BATTLE_COMMANDS` names for the character
            // (`<slot>:<command>[+<technique>][:<target slot>[:<gil>]]` separated by commas, hexadecimal but
            // for the gil it pays; the target slot ff: every enemy).
            if self.scripted.is_some()
                && let Some(slot) = waiting
                && self.battle_keys.as_ref().is_none_or(|k| k.over(self.battle_waited))
            {
                let command = view
                    .menus
                    .iter()
                    .flat_map(|(_, entries)| entries.iter().cloned())
                    .find(|e| e.window.is_none());
                let target = roster.iter().find(|c| c.slot >= 0x14 && c.hp > 0);
                let forced = std::env::var("AERUGO_BATTLE_COMMANDS").ok().and_then(|t| {
                    t.split(',').find_map(|entry| {
                        let number = |x: &str| u16::from_str_radix(x.trim(), 16).ok();
                        let mut v = entry.split(':');
                        (number(v.next()?)? == u16::from(slot)).then_some(())?;
                        let (command, technique) = v.next()?.split_once('+').map_or_else(
                            || entry.split(':').nth(1).and_then(number).map(|c| (c, 0xff)),
                            |(c, t)| number(c).zip(number(t)),
                        )?;
                        let on = v.next().and_then(number);
                        let gil = v.next().and_then(|g| g.trim().parse().ok()).unwrap_or(0);
                        Some(([command, technique], on, gil))
                    })
                });
                if let (Some((id, on, gil)), Some(t)) = (forced, target) {
                    log::info!("scripted run: {slot:#04x} uses the command {id:x?}");
                    pick = Some((id, String::new()));
                    chosen = Some(on.unwrap_or(t.slot as u16));
                    pays = gil;
                } else if let (Some(e), Some(t)) = (command, target) {
                    log::info!("scripted run: {:#04x} uses {} on {:#04x}", slot, e.name, t.slot);
                    pick = Some(([e.id, 0xff], e.name.clone()));
                    chosen = Some(t.slot as u16);
                }
            }
            if let (Some(target), Some((command, _))) = (chosen, pick.take()) {
                // (0xff: every enemy standing.)
                let enemies = roster.iter().filter(|c| c.slot >= 0x14 && c.hp > 0);
                let targets =
                    if target == 0xff { enemies.fold(0, |all, c| all | 1 << c.slot) } else { 1 << target };
                SimCommand::BattleCommand { command, targets, gil: pays }.apply(&mut s.event(), None);
            }
            if (skip || view.finished.is_some()) && SimCommand::FinishBattle.apply(&mut s.event(), None) {
                self.game_over = true;
            }
        }
        // (AtelJumpGameOver: the game goes to the system event 0x17, which the map change below opens.)
        if std::mem::take(&mut self.game_over) {
            log::info!("field: the game over");
        }
        self.handle_jump(vfs);
        if !self.game {
            egui::Panel::right("field-info").resizable(true).default_size(360.0).show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.info_ui(ui));
            });
        }
        let panel = if self.game {
            egui::CentralPanel::no_frame().frame(egui::Frame::NONE.fill(egui::Color32::BLACK))
        } else {
            egui::CentralPanel::default_margins()
        };
        panel.show(ui, |ui| {
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().warn_fg_color, e);
            }
            if self.session.is_none() {
                if !self.game {
                    ui.label("Pick an event on the left. WASD walks the player, Enter confirms messages.");
                }
                return;
            }
            let rect = ui.available_rect_before_wrap();
            // The game's picture keeps 16:9 in a window of another shape when asked to.
            let shown = match self.game && renderer.picture().wide_bars {
                true => {
                    let w = rect.width().min(rect.height() * FIELD_FRAME);
                    egui::Rect::from_center_size(rect.center(), egui::vec2(w, w / FIELD_FRAME))
                }
                false => rect,
            };
            if shown != rect {
                ui.painter().rect_filled(rect, 0.0, egui::Color32::BLACK);
            }
            // (Nothing of a scene that is skipped is drawn, nor loaded to be drawn.)
            if self.skip.running() {
                ui.painter().rect_filled(rect, 0.0, egui::Color32::BLACK);
            } else {
                ui.scope_builder(egui::UiBuilder::new().max_rect(shown), |ui| {
                    self.viewport(ui, vfs, renderer)
                });
            }
            self.paint_skip(ui, shown);
            if let Some(photo) = &self.photo {
                photo.paint(ui, shown);
            }
        });
        // (The app's own pause menu is off the game screen: the Esc menu stands there.)
        if self.pause_menu && !self.game {
            self.pause_ui(ui);
        }
        ui.ctx().request_repaint();
    }

    /// Events whose header names map `n` (variants for other platforms and test events left out).
    fn jump_candidates(&mut self, vfs: &Vfs, game: Game, n: i16) -> Vec<String> {
        // Event numbers name scripts through the engine's file table.
        if let Some(path) = usize::try_from(n)
            .ok()
            .and_then(|n| aerugo_sim::field::FileTable::of(vfs, game)?.event_script(n))
            .or_else(|| ffx_event_path(i32::from(n)).filter(|_| game == Game::Ffx))
        {
            return vec![path];
        }
        let index = self.map_index.entry(game).or_insert_with(|| {
            let mut index: HashMap<i16, Vec<String>> = HashMap::new();
            let root = if game == Game::Ffx { "ffx_ps2/ffx/" } else { "ffx_ps2/ffx2/" };
            let paths: Vec<String> = vfs
                .archives()
                .flat_map(|(_, a)| a.entries().iter().map(|e| e.path.clone()))
                .filter(|p| p.starts_with(root) && p.ends_with(".ebp"))
                .collect();
            for p in paths {
                let Ok(d) = vfs.read(&p) else { continue };
                if let Some(m) = aerugo_formats::script::Script::parse(&d).ok().and_then(|s| s.map_number()) {
                    index.entry(m).or_default().push(p);
                }
            }
            index
        });
        let name = |p: &String| p.rsplit('/').next().unwrap_or(p).to_owned();
        let mut v: Vec<String> = index
            .get(&n)
            .into_iter()
            .flatten()
            .filter(|p| {
                let n = name(p);
                !n.starts_with("psv") && !n.starts_with("cn_") && !n.starts_with("test")
            })
            .cloned()
            .collect();
        v.sort();
        v
    }

    /// Carry out a map change the scripts asked for when it leads to one event.
    fn handle_jump(&mut self, vfs: &Vfs) {
        let Some(s) = &self.session else { return };
        let (jump, game) = {
            let event = s.event();
            (event.state.jump, event.game)
        };
        let Some((target, entrance)) = jump else { return };
        let candidates = self.jump_candidates(vfs, game, target as i16);
        let Some(s) = &mut self.session else { return };
        log::info!("field: map change to {target} entrance {entrance}: {candidates:?}");
        if (self.follow_jumps && candidates.len() == 1) || (self.game && !candidates.is_empty()) {
            s.notes.push(format!("jump to map {target} entrance {entrance}: {}", candidates[0]));
            self.pending_open = Some(candidates[0].clone());
            // The game goes on in the next event: the save image carries over as the map change left it (the
            // map and entrance moved to the previous ones, the new ones in their place).
            let event = s.event();
            let mut save = event.save();
            save.position = None;
            // The loading screen is activated for this change (graphicActivateLoadingScreen): the original
            // fades it in only once the blocking load has run 1.5 s (LoadingScreen__update, state 0 → 1).
            self.loading_screen_due = event.state.next_loading_screen;
            self.pending_restore = Some(Restore::MapChange(save));
        } else {
            s.notes.push(format!(
                "jump to map {target} entrance {entrance}: {} candidate events",
                candidates.len()
            ));
            s.jump_choices = candidates;
        }
        s.event().state.jump = None;
    }

    fn info_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.paused, "Pause");
            ui.checkbox(&mut self.interpolate, "Smooth")
                .on_hover_text("Draw between the last two 30 Hz ticks (the simulation is unchanged)");
            if ui.button("Step").clicked() {
                self.paused = true;
                self.step_once = true;
            }
            ui.checkbox(&mut self.show_layers, "2D layers");
        });
        ui.horizontal(|ui| {
            ui.label("Camera");
            ui.radio_value(&mut self.camera_mode, CameraMode::Follow, "follow");
            ui.radio_value(&mut self.camera_mode, CameraMode::Script, "script");
            ui.radio_value(&mut self.camera_mode, CameraMode::Map, "map");
            ui.checkbox(&mut self.follow_player, "track player");
        });
        ui.horizontal(|ui| {
            ui.label("Aspect");
            ui.radio_value(&mut self.aspect, AspectMode::Crop, "crop");
            ui.radio_value(&mut self.aspect, AspectMode::Fit, "fit");
        });
        let Some(s) = &mut self.session else { return };
        let mut event = s.event.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let ev = &mut *event;
        ui.label(format!(
            "{} · tick {} · {} · {} workers · player {:?}",
            ev.name,
            ev.tick,
            if ev.initialized() { "running" } else { "init phase" },
            ev.vm.workers.len(),
            ev.state.player
        ));
        for n in s.notes.iter().rev().take(6) {
            ui.weak(n);
        }
        ui.checkbox(&mut self.follow_jumps, "Follow map changes");
        // Saves: own container per slot; import of a Steam release save's image.
        let dir = aerugo_platform::own_saves_dir();
        let path = dir.join(format!("slot{}.aesv", self.slot));
        ui.horizontal(|ui| {
            ui.label("Slot");
            ui.add(egui::DragValue::new(&mut self.slot).range(1..=9));
            if ui.button("Save").clicked() {
                let bytes = ev.save().to_bytes();
                let msg = match write_atomically(&path, &bytes) {
                    Ok(()) => format!("saved to {}", path.display()),
                    Err(e) => format!("save failed: {e}"),
                };
                s.notes.push(msg);
            }
            if ui.button("Load").clicked() {
                let loaded = std::fs::read(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|b| SaveGame::from_bytes(&b).map_err(|e| e.to_string()));
                match loaded {
                    Ok(save) => {
                        if let Some(ev) = save.event.clone() {
                            self.pending_open = Some(ev);
                        }
                        self.pending_restore = Some(Restore::Loaded(save));
                    }
                    Err(e) => s.notes.push(format!("load failed: {e}")),
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Steam save");
            ui.text_edit_singleline(&mut self.import_path);
            if ui.button("Import").clicked() {
                let imported = std::fs::read(&self.import_path)
                    .map_err(|e| e.to_string())
                    .and_then(|b| SaveGame::import_steam(ev.game, &b).map_err(|e| e.to_string()));
                match imported {
                    Ok(save) => {
                        ev.restore(&save);
                        s.notes.push("Steam save image put in place".into());
                    }
                    Err(e) => s.notes.push(format!("import failed: {e}")),
                }
            }
        });
        if !s.jump_choices.is_empty() {
            ui.label("Map change to one of:");
            for p in &s.jump_choices {
                if ui.button(p.rsplit('/').next().unwrap_or(p)).clicked() {
                    self.pending_open = Some(p.clone());
                }
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Request: worker");
            ui.add(
                egui::DragValue::new(&mut self.request.0).range(0..=ev.vm.workers.len().saturating_sub(1)),
            );
            ui.label("entry");
            ui.add(egui::DragValue::new(&mut self.request.1).range(1..=64));
            ui.label("level");
            ui.add(egui::DragValue::new(&mut self.request.2).range(0..=8));
            if ui.button("Send").clicked() {
                let (w, e, l) = self.request;
                let ok = ev.request(w, l, e);
                s.notes.push(format!(
                    "request worker {w} entry {e} level {l}: {}",
                    if ok { "queued" } else { "refused" }
                ));
            }
        });
        ui.separator();
        ui.strong("Message windows");
        for (i, w) in
            ev.state.windows.iter().enumerate().filter(|(_, w)| w.atel_state != 0 || w.message.is_some())
        {
            let text =
                w.message.and_then(|m| ev.state.messages.get(m)).map(|m| m.raw.clone()).unwrap_or_default();
            ui.label(format!("{i} (state {}) #{:?}: {text}", w.atel_state, w.message));
        }
        ui.separator();
        ui.strong("Workers");
        egui::Grid::new("workers").striped(true).show(ui, |ui| {
            for h in ["#", "kind", "lvl", "entry", "pc", "wait", "queue", "body"] {
                ui.strong(h);
            }
            ui.end_row();
            for w in &ev.vm.workers {
                if !w.active {
                    continue;
                }
                ui.label(w.index.to_string());
                ui.label(w.kind.to_string());
                ui.label(w.level.to_string());
                ui.label(w.entry.to_string());
                ui.monospace(format!("{:05x}", w.context().pc));
                ui.label(match w.context().wait {
                    Wait::None => String::new(),
                    Wait::Signal { target, entry, .. } => format!("w{target} e{entry}"),
                    Wait::Idle { target, entry } => format!("idle w{target} e{entry}"),
                });
                ui.label(w.queue.len().to_string());
                let a = ev.state.actors.get(w.index);
                ui.label(a.and_then(|a| a.model).map(|m| format!("{m:04x}")).unwrap_or_default());
                ui.end_row();
            }
        });
        ui.separator();
        ui.collapsing("Native coverage", |ui| {
            ui.monospace(ev.natives.coverage.report(ev.game));
        });
        if !ev.vm.faults.is_empty() {
            ui.collapsing(format!("Faults ({})", ev.vm.faults.len()), |ui| {
                for (w, pc, f) in ev.vm.faults.iter().take(50) {
                    ui.monospace(format!("w{w} {pc:05x} {f:?}"));
                }
            });
        }
    }

    /// LoadingScreen__render (6e4ea0): loadingbg under the animation frame. ColourScale alpha is the screen
    /// alpha / 0.6 for the background and the screen alpha for the frame. UvScaleBias flips V.
    fn paint_loading(&mut self, ui: &egui::Ui, vfs: &Vfs, renderer: &mut Renderer, rect: egui::Rect) {
        if !self.loading.visible() || self.loading.alpha <= 0.0 {
            return;
        }
        const BG: &str = "ffx_data/gamedata/ps3data/menu/loading/D3D11/loadingbg.dds.phyre";
        if self.loading_bg.is_none() && !self.loading_miss {
            match crate::assets::load_picture(vfs, renderer, BG) {
                Ok(h) => self.loading_bg = Some(h),
                Err(e) => {
                    self.loading_miss = true;
                    log::error!("GAP: {BG} could not be read: {e}");
                }
            }
        }
        let frame = (self.loading.frame % 20) as usize;
        if self.loading_frames[frame].is_none() && !self.loading_miss {
            let path = format!("ffx_data/gamedata/ps3data/menu/loading/D3D11/ld{frame:02}.dds.phyre");
            match crate::assets::load_picture(vfs, renderer, &path) {
                Ok(h) => self.loading_frames[frame] = Some(h),
                Err(e) => {
                    self.loading_miss = true;
                    log::error!("GAP: {path} could not be read: {e}");
                }
            }
        }
        let paint = |ui: &egui::Ui, renderer: &mut Renderer, handle: TextureHandle, alpha: f32| {
            let Ok(id) = renderer.ui_texture(handle, 0, 0, false) else { return };
            let a = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            let flip = egui::Rect::from_min_max(egui::pos2(0.0, 1.0), egui::pos2(1.0, 0.0));
            egui::Image::new((id, rect.size()))
                .tint(egui::Color32::from_rgba_unmultiplied(255, 255, 255, a))
                .uv(flip)
                .paint_at(ui, rect);
        };
        if let Some(h) = self.loading_bg {
            paint(ui, renderer, h, self.loading.alpha / 0.6);
        }
        if let Some(h) = self.loading_frames[frame] {
            paint(ui, renderer, h, self.loading.alpha);
        }
    }

    fn viewport(&mut self, ui: &mut egui::Ui, vfs: &Arc<Vfs>, renderer: &mut Renderer) {
        use crate::phyre::parts::part;
        part("scene, blend");
        let Some(s) = &mut self.session else { return };
        // The scene's models are read on worker threads from the moment they are known: the map and its
        // layers, and each body as the scripts bind it (shown or not yet), so that a body's first draw has only
        // its upload left.
        let frame_snapshot = match &s.snapshot {
            Some(snapshot) => snapshot.clone(),
            None => {
                let snapshot = Arc::new(crate::snapshot::FrameSnapshot::of(&s.event()));
                s.snapshot = Some(snapshot.clone());
                snapshot
            }
        };
        let bound = &frame_snapshot.bound_models;
        // A battle fought on another map than the field's draws that map, with its scene settings.
        let (map_model, map_layers) = match &frame_snapshot.scene.battle_map {
            Some((model, layers)) => (Some(model.clone()), layers.clone()),
            None => (s.map_model.clone(), s.map_layers.clone()),
        };
        let settings = match &frame_snapshot.scene.battle_map {
            Some((model, _)) => {
                if s.battle_scene.as_ref().is_none_or(|(m, _)| m != model) {
                    let scene = vfs
                        .read(model)
                        .ok()
                        .and_then(|d| Cluster::parse(d).ok())
                        .and_then(|c| aerugo_formats::mesh::scene_settings(&c));
                    s.battle_scene = Some((model.clone(), scene));
                }
                s.battle_scene.as_ref().and_then(|(_, scene)| *scene)
            }
            None => s.map.as_ref().and_then(|m| m.scene),
        };
        let scene_models = map_model.iter().chain(map_layers.iter()).chain(bound.iter());
        s.phyre.prefetch(vfs, scene_models.map(String::as_str));
        if self.game {
            s.fights_ahead(vfs, renderer);
        }
        let size = ui.available_size();
        let ppp = ui.ctx().pixels_per_point();
        let px = ((size.x * ppp).round().max(1.0) as u32, (size.y * ppp).round().max(1.0) as u32);
        // The 3D picture's size (the 2D layer is drawn at the window's).
        let picture = renderer.picture();
        // A full-screen menu of the game's (main menu, shops, name entry, results, save screen) fills a wide window's sides
        // with its own picture.
        renderer.set_side_fill(self.game && self.full_menu_up);
        let drawn_px = match self.game {
            true => (scaled(px.0, picture.render_scale), scaled(px.1, picture.render_scale)),
            false => px,
        };
        let id = match renderer.viewport_texture(px) {
            Ok(id) => id,
            Err(e) => {
                ui.label(format!("{e:#}"));
                return;
            }
        };
        let response = ui.add(egui::Image::new((id, size)).sense(egui::Sense::click_and_drag()));
        let loading_rect = response.rect;
        // The mouse on the 2D layer's 16:9 frame, in HD units (the Esc menu's stage covers it).
        let area = centred_16_9(px);
        self.esc_pointer = ui.input(|i| i.pointer.hover_pos()).map(|p| {
            let o = (p - response.rect.min) * ppp;
            let margin = [(px.0 - area.0) as f32 / 2.0, (px.1 - area.1) as f32 / 2.0];
            [(o.x - margin[0]) * 1920.0 / area.0 as f32, (o.y - margin[1]) * 1080.0 / area.1 as f32]
        });
        // While the Esc menu shows its own cursor the system's is hidden (Mouse.hide).
        // The game screen has no other use for it, but the app's own windows over it have.
        let esc_menu = self.esc_menu.as_ref().filter(|m| m.is_up() && m.view.shown());
        let over_window = ui
            .input(|i| i.pointer.latest_pos())
            .and_then(|p| ui.ctx().layer_id_at(p))
            .is_some_and(|l| l.order != egui::Order::Background);
        let own_cursor = esc_menu.is_none_or(|m| m.view.hides_system_cursor());
        if own_cursor && (self.game && !over_window || response.hovered() && esc_menu.is_some()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        }
        self.orbit.handle(ui, &response);
        // The step's snapshot: the draw reads the scene's settings and the bodies from it, not from the game's
        // state.
        let (snap, bodies, geometry, layer2d) = (
            &frame_snapshot.scene,
            &frame_snapshot.bodies,
            &frame_snapshot.geometry,
            &s.ahead.as_ref().unwrap_or(&frame_snapshot).layer2d,
        );
        let scene_only = self.photo.is_some().then(|| layer2d.scene_only());
        let layer2d = scene_only.as_ref().unwrap_or(layer2d);
        if self.follow_player
            && let Some(pos) = frame_snapshot.player_pos
        {
            self.orbit.target = game_to_view().transform_point3(Vec3::from(pos));
        }
        let aspect = size.x / size.y.max(1.0);
        // The scene camera draws a 16:9 frame (the remaster's), the PS2 map cameras their layers' frame; both
        // follow the aspect policy around it.
        let mode = self.aspect;
        let policy = |base: Mat4, design: f32| {
            Mat4::from_cols_array(&clip_transform(design, aspect, mode, [0.0, 0.0]).matrix()) * base
        };
        let map_camera = s.layers.as_ref().and_then(|layers| {
            let cams = s.map_cameras.as_ref()?;
            let fitted: Vec<_> = cams.iter().map(|c| fit_layers(c, Some(layers))).collect();
            let shapes: Vec<_> =
                fitted.iter().map(|f| f.map(|[l, r, t, b]| (0.0, (r - l) / (b - t)))).collect();
            let i = best_camera(&shapes);
            let f = fitted.get(i).copied().flatten()?;
            let d = (f[1] - f[0]) / (f[3] - f[2]);
            // The camera looks down its −Z axis; view space is game space turned half way round X.
            let w = &cams[i].world;
            Some((policy(camera_view_proj(&cams[i], d, Some(f)), d), w[10].atan2(-w[8])))
        });
        // The heading the stick is relative to: where the drawn camera looks, on the ground plane.
        // Between the last two ticks: positions, headings and the camera blend by the share of the next tick
        // elapsed, except across jumps (teleports, camera cuts, new actors).
        let smooth = self.interpolate && (!self.game || renderer.picture().smooth_motion);
        // How long this picture is shown, as the last ones were (a hitch counts as a step).
        let asked = Instant::now();
        let took = self.picture.0.replace(asked).map_or(0.0, |t| (asked - t).as_secs_f32()).min(1.0 / 30.0);
        self.picture.1 += (took - self.picture.1) * 0.2;
        let glide = (smooth && self.turbo.is_none()).then_some(self.picture.1);
        let alpha = if smooth { self.alpha } else { 1.0 };
        if self.camera_turns.0 != self.steps_run {
            let view = &frame_snapshot.view;
            let before = self.camera_turns.2;
            let turned = self.previous.as_ref().filter(|p| !view.cut_from(&p.view, before));
            let turned = turned.and_then(|p| view.camera_from(&p.view)).map_or(0.0, |c| c.0);
            self.camera_turns = (self.steps_run, before, turned);
        }
        let turned_before = self.camera_turns.1;
        let previous = self
            .previous
            .as_ref()
            .filter(|p| alpha < 1.0 && !frame_snapshot.view.cut_from(&p.view, turned_before));
        let mut view = frame_snapshot.view.clone().blended_from(previous.map(|p| &p.view), alpha);
        aerugo_gfx::watch::say(0, self.steps_run as u32);
        aerugo_gfx::watch::say(1, (alpha * 1000.0) as u32);
        aerugo_gfx::watch::say(2, u32::from(previous.is_some()));
        // (RUST_LOG=smooth=trace: each drawn picture's share of the step and where its camera is.)
        log::trace!(
            target: "smooth",
            "at {:.2} ms: share {alpha:.3} of step {}, {}; eye {:?}, player {:?}",
            self.started.elapsed().as_secs_f64() * 1000.0,
            self.steps_run,
            match (&self.previous, previous) {
                (None, _) => "no step before",
                (Some(_), None) => "the view cut, or no blend",
                _ => "blended",
            },
            view.eye,
            view.actors.first().map(|a| a.0)
        );
        let blended = previous.map(|p| bodies.blended_from(&p.bodies, alpha));
        let bodies = blended.as_ref().unwrap_or(bodies);
        // (Another map's objects and effects are not the ones of a step ago.)
        let previous =
            previous.filter(|p| p.scene.map_id == snap.map_id && p.scene.battle_map == snap.battle_map);
        let blended = previous.map(|p| geometry.blended_from(&p.geometry, alpha));
        let geometry = blended.as_ref().unwrap_or(geometry);
        let mut blended = snap.clone();
        if let Some(p) = previous {
            blended.blend_from(&p.scene, alpha);
        }
        let snap = &blended;
        // A pre-rendered background's picture (the title's is drawn flat, with the 2D layer).
        let title = aerugo_sim::field::pre_bg::TITLE_MAPS.contains(&snap.map_id);
        let over_scene = prebg_over_scene(&s.prebg);
        let backdrop = map_layers.as_deref().filter(|_| self.game && layer2d.prebg_on && !title);
        let own_camera = backdrop.and(layer2d.prebg_camera);
        let backdrop = backdrop.filter(|_| !over_scene);
        // (A pre-rendered picture has one camera: photo mode shows it as it is.)
        let mut lens = field_fov_y(snap.screen_distance, snap.lens_half_height);
        let mut photo_up = None;
        if let (Some(photo), None, Some(eye), Some(focus)) =
            (&mut self.photo, own_camera, view.eye, view.focus)
        {
            let (eye, focus, up, fov) = photo.camera(eye, focus, lens);
            (view.eye, view.focus, lens, photo_up) = (Some(eye.into()), Some(focus.into()), fov, Some(up));
        }
        let (cam_eye, cam_focus) = match own_camera {
            Some(c) => (Some(c.eye), Some(c.at)),
            None => (view.eye, view.focus),
        };
        // The game screen shows the scene's camera; the orbit camera only stands in until a script sets one.
        if self.game {
            self.camera_mode = if cam_eye.is_some() && cam_focus.is_some() {
                CameraMode::Script
            } else {
                CameraMode::Follow
            };
        }
        let map_camera = map_camera.map(|(vp, _)| vp);
        let view_proj = match (self.camera_mode, cam_eye, cam_focus, map_camera) {
            (CameraMode::Script, Some(eye), Some(focus), _) => {
                let extent = s.map.as_ref().map_or(0.0, |m| (m.max - m.min).length() * 10.0);
                policy(script_camera(eye, focus, lens, snap.roll, extent), FIELD_FRAME)
            }
            (CameraMode::Map, _, _, Some(vp)) => vp,
            _ => self.orbit.view_proj(aspect),
        };
        // Everything is drawn with the remaster's own shaders: the game screen's script camera as the original's,
        // the viewer's other cameras through their view-projection.
        let mut scene = match (self.game, self.camera_mode, cam_eye, cam_focus) {
            (true, CameraMode::Script, Some(eye), Some(focus)) if own_camera.is_some() => {
                let c = own_camera.expect("checked");
                let wide = drawn_px.0 as f32 / drawn_px.1.max(1) as f32;
                let shape = if layer2d.prebg_cropped { 4.0 / 3.0 } else { wide };
                crate::phyre::scene::SceneConstants::scene_camera(
                    Vec3::from(eye),
                    Vec3::from(focus),
                    Vec3::from(c.up),
                    (c.fov_y(), shape),
                    (drawn_px.0 as f32, drawn_px.1 as f32),
                )
            }
            (true, CameraMode::Script, Some(eye), Some(focus)) if photo_up.is_some() => {
                let size = (drawn_px.0 as f32, drawn_px.1 as f32);
                crate::phyre::scene::SceneConstants::scene_camera(
                    Vec3::from(eye),
                    Vec3::from(focus),
                    photo_up.expect("checked"),
                    (lens, size.0 / size.1.max(1.0)),
                    size,
                )
            }
            (true, CameraMode::Script, Some(eye), Some(focus)) => {
                crate::phyre::scene::SceneConstants::camera_lens(
                    Vec3::from(eye),
                    Vec3::from(focus),
                    lens,
                    drawn_px.0 as f32,
                    drawn_px.1 as f32,
                )
            }
            _ => crate::phyre::scene::SceneConstants::from_view_proj(view_proj, px.0 as f32, px.1 as f32),
        };
        // The picture's crop, on it and on the 3D scene.
        let frame = centred_16_9(px);
        // The frame's shift: a scene's own offset, the screen's shakes.
        let shift = Mat4::from_translation(Vec3::new(snap.screen_offset[0], snap.screen_offset[1], 0.0));
        // (A picture with no camera, a logo: the layers need only a depth.)
        let camera_set = matches!((cam_eye, cam_focus), (Some(eye), Some(focus)) if eye != focus);
        let backdrop_projection = backdrop.map(|_| {
            if !camera_set {
                scene = crate::phyre::scene::SceneConstants::camera(
                    Vec3::ZERO,
                    Vec3::Z,
                    0.0,
                    drawn_px.0 as f32,
                    drawn_px.1 as f32,
                );
            }
            if layer2d.prebg_cropped && own_camera.is_none() && self.camera_mode == CameraMode::Script {
                scene.lens(field_fov_y(snap.screen_distance, snap.lens_half_height), 4.0 / 3.0);
            }
            let player = layer2d.player.and_then(|p| view.actors.get(p)).map(|a| {
                let p = scene.projection * scene.view * glam::Vec4::new(-a.0[0], -a.0[1], a.0[2], 1.0);
                p.y / p.w
            });
            use aerugo_sim::field::pre_bg::{Bias, scene_bias};
            let bias = match (layer2d.prebg_bias, player) {
                (Some(Bias::Fixed(b)), _) => b,
                (Some(Bias::Player), Some(y)) => Bias::of_player(y),
                _ => 0.0,
            };
            let window = [px.0 as f32, px.1 as f32];
            let frame = [frame.0 as f32, frame.1 as f32];
            let placed = |bias: f32| backdrop_place(layer2d.prebg_cropped, bias, frame, window);
            if layer2d.prebg_cropped {
                scene.place(placed(bias + scene_bias(snap.map_id)) * shift);
            }
            // The layers' 512 × 448 frame, y down.
            let flat = Mat4::from_cols_array(&[
                2.0 / 512.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -2.0 / 448.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                1.0,
                0.5,
                1.0,
            ]);
            placed(bias) * shift * flat
        });
        if self.game && snap.screen_offset != [0.0; 2] && !(backdrop.is_some() && layer2d.prebg_cropped) {
            scene.place(shift);
        }
        if self.game {
            // The fog as the remaster's fog manager holds it: the map's own from its set-up, with what the
            // scripts set since.
            scene.fog_color = snap.fog.colour;
            scene.fog_near = snap.fog.near;
            scene.fog_far = snap.fog.far;
            scene.fog_curve = snap.fog.curve;
            scene.fog_limit = snap.fog.limit;
        }
        match settings.as_ref().filter(|_| self.game) {
            Some(set) => {
                // The scene's background: the map's, until a script sets one (8045 → yiSetBackColor).
                scene.background =
                    snap.background.unwrap_or([set.background[0], set.background[1], set.background[2]]);
            }
            None if self.game => {}
            None => scene.background = [0.05, 0.05, 0.08],
        }
        // The game screen with no camera set: the original's camera is then at the origin looking at itself
        // (its eye and focus both (0, 0, 0): loopdemo's first 250 frames in the recorded runs) and its frame
        // shows no scene, black (the attract demo's first credits are on black in the capture). Nothing of the
        // scene is drawn and the background is black; the viewer's orbit camera does not stand in.
        let no_camera = self.game
            && match (cam_eye, cam_focus) {
                (Some(eye), Some(focus)) => eye == focus,
                _ => true,
            };
        if no_camera {
            scene.background = [0.0; 3];
        }
        // Scene time: the event's ticks at 30 a second, plus the share of the next.
        scene.time = (snap.tick as f32 + alpha) / 30.0;
        let cl = snap.chr_light;
        let lighting = crate::phyre::field::Lighting {
            lights: cl.lights,
            ambient: cl.ambient,
            shade_coeff: cl.shade_coeff,
        };
        // Alpha 0 (native 5033) hides a character as the original does; under 1 it draws blended.
        let mut paths = Vec::new();
        // (A hidden body only for the effects' draws that name it: a specular slot, a copy.)
        let named = |a: &&crate::snapshot::BodySnapshot| {
            geometry.vfx.iter().any(|m| {
                m.specular
                    .as_deref()
                    .map(|s| s.body)
                    .or(m.body_copy.map(|c| c.body))
                    .or(m.ps2_light.as_deref().map(|p| p.body))
                    == Some(a.worker)
            })
        };
        let hidden = bodies.hidden.iter().filter(named).map(|a| (a, true));
        for (a, hidden) in bodies.actors.iter().map(|a| (a, false)).chain(hidden) {
            let (pos, yaw) = (a.pos, a.yaw);
            // The character engine's pose (each PS2 joint the motions set) and the model's translation scale.
            let pose = a.pose.clone().map(|p| (p, a.scale, a.turned.clone(), a.joints_at_rest));
            let drawn = [pos[0] + a.draw_offset[0], pos[1] + a.draw_offset[1], pos[2] + a.draw_offset[2]];
            // The remaster's run-time material colour: the character's colour × (shade × 0.85 + 0.15); the
            // colour is also its shade colour. (The shade is the body's own, +0x36c: Ch_IdShadeCalc 834110 takes it
            // at the body's place, wherever an event motion's root carries what is drawn.)
            let rgb = a.rgb;
            let k = a.shade * 0.85 + 0.15;
            let world = match &a.world {
                Some(w) => Mat4::from_cols_array(w),
                None => {
                    crate::phyre::field::character_world(drawn, yaw) * Mat4::from_scale(Vec3::from(a.size))
                }
            };
            let (mut parts, mut all_skinned) = match &a.rig {
                Some(r) => (rig_parts(r, pose.as_ref(), world), r.skinned.iter().all(|&s| s)),
                None => (Vec::new(), false),
            };
            for (k, m) in &a.parts_placed {
                if let Some(part) = parts.get_mut(*k) {
                    *part = Mat4::from_cols_array(m);
                    all_skinned = false;
                }
            }
            paths.push((
                a.path.clone(),
                (world, parts, all_skinned),
                pose,
                rgb,
                k,
                a.alpha,
                (a.face.as_deref(), a.face_layers.as_slice()),
                (
                    a.caster.clone(),
                    a.cloth.clone(),
                    a.parts_hidden.clone(),
                    a.parts_alpha.clone(),
                    a.point_light,
                ),
                (
                    a.hsv_pass,
                    a.hsv_scale,
                    a.worker,
                    hidden,
                    (a.bone_params.as_slice(), a.surface.as_ref()),
                    a.situation,
                ),
            ));
        }
        let poses: Vec<_> = paths
            .iter()
            .map(|(_, _, pose, ..)| {
                move |_: usize, sk: &aerugo_formats::skeleton::Skeleton| {
                    let mut local = sk.default_pose.clone();
                    if let Some((joints, scale, turned, held)) = pose {
                        for (i, name) in sk.names.iter().enumerate() {
                            let Some(j) = ps2_joint(name).filter(|j| !held.contains(j)) else { continue };
                            if let Some((_, m)) = turned.iter().find(|(e, _)| *e == j) {
                                local[i] = *m;
                            } else if let Some(v) = joints.get(j).copied().flatten() {
                                local[i] = engine_joint(v).matrix(*scale);
                            }
                        }
                    }
                    local
                }
            })
            .collect();
        let actors: Vec<crate::phyre::field::ActorDraw<'_>> = paths
            .iter()
            .zip(&poses)
            .map(
                |(
                    (
                        path,
                        (world, parts, all_skinned),
                        _,
                        rgb,
                        k,
                        alpha,
                        (face, layers),
                        (caster, cloth, hidden, alphas, point_light),
                        (hsv_pass, hsv_scale, body, only_effects, (bones, surface), situation),
                    ),
                    pose,
                )| {
                    crate::phyre::field::ActorDraw {
                        path,
                        world: *world,
                        parts: parts.clone(),
                        all_skinned: *all_skinned,
                        pose,
                        material: [rgb[0] * k, rgb[1] * k, rgb[2] * k, *alpha],
                        shade: *rgb,
                        face: *face,
                        face_layers: layers,
                        caster: caster.clone(),
                        cloth: cloth.as_deref(),
                        point_light: *point_light,
                        parts_hidden: hidden,
                        parts_alpha: alphas,
                        hsv_pass: *hsv_pass,
                        hsv_scale: *hsv_scale,
                        bone_params: bones,
                        surface: *surface,
                        body: Some(*body),
                        only_effects: *only_effects,
                        situation: *situation,
                    }
                },
            )
            .collect();
        let msaa = renderer.msaa();
        let (hdao, unsharp, brightness) = renderer.post_settings();
        let anisotropy = picture.anisotropy as f32;
        use crate::phyre::post::MotionBlur;
        // The steps gone by since the last picture.
        let now = snap.tick as f64 + f64::from(alpha);
        let gone = (now - std::mem::replace(&mut s.picture_at, now)).clamp(0.0, 8.0) as f32;
        // With a shape of the scripts or the guide map on the screen (the 2D effects' list, PhyreScene +0x3860), and with
        // the title's band ([25d5ebc]), the
        // fades come after the whole 2D layer, and none while the game is paused; not in events 0x163 and 0x164
        // ([ccb9c4]) and not for the magics that fade the scene itself (668930 at 66a7bb, 66ac94).
        let fades_in_scene = aerugo_sim::ppp::vfx::fades_in_scene(geometry.magic);
        let fades_last = self.game
            && !fades_in_scene
            && !matches!(snap.event, 0x163 | 0x164)
            && (!layer2d.shapes.is_empty() || layer2d.guide_map.is_some() || layer2d.title_water.is_some());
        // (The strongest of the lights the characters stand in, towards it in the scene's space.)
        let strength = |c: [f32; 3]| c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
        let main_light = cl
            .lights
            .iter()
            .filter(|(_, c)| strength(*c) > 0.0)
            .max_by(|a, b| strength(a.1).total_cmp(&strength(b.1)))
            .map(|(d, _)| [-d[0], -d[1], d[2]]);
        let [shadows, colours, magic, mirrors] = picture.rays.map(|on| on && renderer.can_ask_rays());
        let rays = crate::phyre::rays::RayChoices { shadows, colours, magic, mirrors };
        crate::phyre::rays::want(rays.any());
        let post = crate::phyre::post::PostSettings {
            // (With the rays' shadows the fine shade in folds and corners is always the full occlusion's: rays are too few for it.
            // They tell the wide one, and take the contact shadows' place.)
            hdao: if hdao > 3 || rays.shadows { 0 } else { hdao },
            own_occlusion: hdao > 3 || rays.shadows,
            contact_shadows: picture.contact_shadows && !rays.shadows,
            reflections: picture.reflections || rays.mirrors,
            rays,
            main_light,
            // The scene context's glow as the map's set-up left it (PhyreScene::setupPostProcessParams: the
            // GlobalCamera's, its lower threshold at least 0.35, off on Zanarkand's dock and two demo maps).
            glow: settings.as_ref().filter(|_| picture.glow).map(|_| snap.scene_glow),
            unsharp,
            // (698730, 695740: neither filter on events 0x17 and 0x15c.)
            smaa: if matches!(snap.event, 0x17 | 0x15c) { 0 } else { picture.smaa },
            upscale: picture.upscale,
            fxaa: picture.fxaa && picture.smaa == 0 && !matches!(snap.event, 0x17 | 0x15c),
            brightness,
            anisotropy,
            fades: if fades_last { Vec::new() } else { snap.fades.clone() },
            fades_in_scene,
            // (A capture is taken by the first frame drawn that has not seen its number.)
            accumulation_capture: std::mem::replace(&mut s.captures_seen, snap.accumulation_captures)
                != snap.accumulation_captures,
            accumulation_blend: snap.accumulation_blend,
            broken_screen: snap.broken_screen.clone(),
            keep_last: std::mem::replace(&mut s.broken_seen, snap.broken_captures) != snap.broken_captures,
            // A centre given as a point of the scene (6c4290): (−x, −y, z, 1) through the view-projection,
            // ((x / w + 1) / 2, (y / w + 1) / 2).
            clears_depth: snap.clears_depth,
            characters_after_blur: snap.characters_apart == Some(0x14),
            characters_by_situation: snap.characters_apart.is_some_and(|magic| magic != 0x14),
            radial_blur: snap.radial_blur.map(|mut b| {
                // The first frame of a run (BlurEffectEx +0x3c = 1) takes the picture itself first, once.
                let first = std::mem::replace(&mut s.radial_seen, b.run) != b.run && b.run == 1;
                if let Some(p) = b.point {
                    let c = scene.projection * scene.view * glam::Vec4::new(-p[0], -p[1], p[2], 1.0);
                    b.centre = [(c.x / c.w + 1.0) * 0.5, (c.y / c.w + 1.0) * 0.5];
                }
                (b, first)
            }),
            wave: snap.wave.clone().map(|(copy, grid)| crate::phyre::post::ScreenWave {
                step: snap.tick,
                copy: copy.map(|w| if smooth { 1.0 - (1.0 - w.clamp(0.0, 1.0)).powf(gone) } else { w }),
                smooth,
                grid,
            }),
            radial_lines: snap.radial_lines.clone().map(|l| {
                let fresh = std::mem::replace(&mut s.lines_seen, l.starts) != l.starts;
                (l, fresh)
            }),
            // (The game blends its last picture over each of its 30 a second. With pictures between the steps the
            // last one weighs by the steps gone by: the trail fades as fast, and does not jump at every step.)
            motion_blur: snap.motion_blur.filter(|_| picture.motion_blur).map(|(w, skip)| {
                let new_step = std::mem::replace(&mut s.blur_tick, snap.tick) != snap.tick;
                MotionBlur {
                    weight: (!skip).then_some(if smooth { w.clamp(0.0, 1.0).powf(gone) } else { w }),
                    keep: new_step || smooth,
                    smooth,
                }
            }),
            second_view: snap.second_view.map(|v| v.2),
            glow_over_effects: geometry.magic == Some(0x2b9),
            keep_frame: geometry.magic.is_some_and(aerugo_sim::ppp::vfx::keeps_frame),
        };
        // The map's 2D layers sit where the map does (ten times their file size).
        let layers: Vec<(&str, Mat4)> = map_layers
            .as_deref()
            .filter(|_| self.show_layers && s.layers.is_some())
            .map(|p| (p, Mat4::from_scale(Vec3::splat(10.0))))
            .into_iter()
            .collect();
        let objects = crate::phyre::field::Objects {
            hidden_map_groups: snap.hidden_map_groups,
            map_alpha_fast: snap.map_alpha_fast,
            sky_off: snap.sky_off,
            sea_waves: snap.sea_waves,
            map_colour: snap.map_colour,
            // (The picture's own lens, its fog, its shift: only the place it is seen from is another.)
            second_view: snap.second_view.map(|(eye, focus, _)| {
                let from = crate::phyre::scene::SceneConstants::camera_lens(
                    Vec3::from(eye),
                    Vec3::from(focus),
                    field_fov_y(snap.screen_distance, snap.lens_half_height),
                    drawn_px.0 as f32,
                    drawn_px.1 as f32,
                );
                crate::phyre::scene::SceneConstants { eye: from.eye, view: from.view, ..scene }
            }),
            map_yiq: snap.map_yiq,
            map: map_model.as_deref().filter(|_| !no_camera),
            map_poses: &geometry.map_poses,
            texture_animations: geometry.texture_animations.as_ref(),
            models: if no_camera { &[] } else { &layers },
            prebg: backdrop.zip(backdrop_projection).map(|(model, projection)| {
                crate::phyre::field::PreBgDraw {
                    model,
                    scene: layer2d.prebg_scene,
                    layers: &layer2d.prebg_layers,
                    animations: layer2d.prebg_animations.as_ref(),
                    projection,
                }
            }),
            actors: if no_camera { &[] } else { &actors },
            // (Over a film the scene is drawn without the effects: they come only with b00a's [112a00c].)
            vfx: if no_camera || snap.film_scene { &[] } else { &geometry.vfx },
            vfx_sort: aerugo_sim::ppp::vfx::sort_mode(geometry.magic, snap.map_id),
            texture_video: geometry.texture_video.as_ref().filter(|_| !no_camera),
            world_texture: geometry.world_texture.filter(|_| !no_camera),
            // The map table's story progress: the save image's u16 at 0xbec (global area 0 is the save image).
            shadow: Some(crate::phyre::field::ShadowSetup {
                map_id: snap.map_id,
                event: snap.event,
                progress: snap.progress,
                quality: renderer.shadow(),
            }),
        };
        let post = self.game.then_some(&post);
        // Windows the game's 2D layer drew (the rest keep the stand-in).
        let mut drawn_windows: Vec<usize> = Vec::new();
        let frame_started = Instant::now();
        // While a movie plays the frame takes the movie path (PhyreScene::render 668930 with [112a008] →
        // RenderVideoAndItsUI 653960): the movie is the frame's base (black before its first picture) and the
        // scene is not drawn; the 2D layer, the screen fades and the screens go over it below.
        // With 76efc0 and [c40e2c] (films 0x20, 0x2e, 0x46, 0x48 on their maps, until b00d) the main colour and depth are
        // cleared, the film drawn into them, then the scene over it (64fbb0: no post chain, no effects).
        let movie_base = if self.movie.is_playing() && snap.film_scene {
            let scene_frame =
                s.phyre.frame(vfs, renderer, &objects, &scene, &lighting, px, px, 1, None, anisotropy, false);
            scene_frame.and_then(|mut scene_frame| {
                let color = s.phyre.main_color()?;
                let mut film = self.movie.base_frame_into(vfs, renderer, px, TargetRef::Target(color))?;
                scene_frame
                    .ops
                    .retain(|op| !matches!(op, GameOp::ClearColor(TargetRef::Target(t), _) if *t == color));
                // (The film goes in after the scene's other clears and shadow maps, before its first draw.)
                let at = scene_frame.ops.iter().position(|op| matches!(op, GameOp::Draw(_))).unwrap_or(0);
                // (The film's vertices go after the scene's transient data, its bindings moved with them.)
                while !scene_frame.transient.len().is_multiple_of(16) {
                    scene_frame.transient.push(0);
                }
                let base = scene_frame.transient.len() as u64;
                scene_frame.transient.extend_from_slice(&film.transient);
                for op in &mut film.ops {
                    if let GameOp::Draw(d) = op {
                        for b in d.vertex_buffers.iter_mut().filter(|b| b.buffer == BufferHandle::TRANSIENT) {
                            b.offset += base;
                        }
                    }
                }
                scene_frame.ops.splice(at..at, film.ops);
                Some(scene_frame)
            })
        } else {
            self.movie.base_frame(vfs, renderer, px)
        };
        let movie_path = movie_base.is_some();
        let built = match movie_base {
            Some(base) => Some(base),
            None => s.phyre.frame(
                vfs, renderer, &objects, &scene, &lighting, drawn_px, px, msaa, post, anisotropy, false,
            ),
        };
        let (programs, programs_ms) = std::mem::take(&mut s.phyre.programs.built);
        crate::phyre::slow(
            "the frame's draw list",
            &format!("{programs} programs built in {programs_ms:.1} ms"),
            frame_started,
        );
        if let Some(mut frame) = built {
            part("2D layer");
            // The 2D layer keeps its 16:9 frame in the middle of a window of another shape.
            let area = centred_16_9(px);
            // The event's 2D shapes (the credits), from the event's texture folder.
            let shapes = &layer2d.shapes;
            let picture = if title || over_scene && layer2d.prebg_on {
                shown_prebg(layer2d, &s.prebg)
            } else {
                Vec::new()
            };
            let black = title && !picture.is_empty() || backdrop.is_some() && layer2d.prebg_cropped;
            // (With the map's own pictures up they come first, the shapes over them: the airship's search.)
            let pictures_first = self.game && !shapes.is_empty() && !picture.is_empty();
            if pictures_first {
                let mut canvas = aerugo_sim::ui2d::Canvas::in_window(area, px);
                prebg_onto(&mut canvas, layer2d, &picture, over_scene);
                let canvas = self.glides.show("pictures", canvas, glide);
                let code = self.lang.code();
                s.ui.draw(vfs, renderer, &mut s.phyre.programs, &canvas, code, px, area, &mut frame);
            }
            if !shapes.is_empty() {
                let dir = aerugo_sim::field::shapes::texture_folder(&s.path, self.lang).unwrap_or_default();
                s.phyre.draw_2d_shapes(vfs, renderer, shapes, &dir, px, area, &mut frame);
            }
            if self.game {
                let lang = self.lang;
                let font = s.font.get_or_insert_with(|| {
                    let font = aerugo_sim::menu_text::load_font(vfs, lang);
                    if font.is_none() {
                        log::error!("GAP: {} has no menu font: no text and no menus", lang.name());
                    }
                    font
                });
                if let Some(font) = font.as_ref() {
                    let icons = aerugo_sim::button_icons::ButtonIcons::shown(self.pad_in_use);
                    let (canvas, drawn) = message_canvas(
                        layer2d,
                        if pictures_first { &[] } else { &picture },
                        over_scene,
                        black,
                        font,
                        area,
                        px,
                        lang,
                        // The graphics clock (game time under AERUGO_TURBO, so that a run repeats exactly).
                        match self.turbo {
                            Some(_) => self.steps_run as f32 / 30.0,
                            None => self.started.elapsed().as_secs_f32(),
                        },
                        icons,
                        self.text_size,
                        &|p| {
                            // (The remaster projects the point and keeps whole pixels of the screen.)
                            let hd = scene.view * glam::Vec4::new(-p[0], -p[1], p[2], 1.0);
                            let clip = scene.projection * hd;
                            let (hw, hh) = (px.0 as f32 * 0.5, px.1 as f32 * 0.5);
                            let (fw, fh) = (area.0 as f32 * 0.5, area.1 as f32 * 0.5);
                            (clip.w > 0.0).then(|| {
                                let x = (clip.x / clip.w * hw).trunc() / (fw / 256.0) + 256.0;
                                let y = (-clip.y / clip.w * hh).trunc() / (fh / 208.0) + 208.0;
                                [x, y]
                            })
                        },
                    );
                    // The guide map's frame and model, before the rest of the 2D layer.
                    if let Some(shown) = &layer2d.guide_map {
                        let before = previous.and_then(|p| p.layer2d.guide_map.as_ref());
                        let between = before
                            .filter(|p| alpha < 1.0 && !std::sync::Arc::ptr_eq(p, shown))
                            .map(|p| crate::phyre::guide_map::between(p, shown, alpha));
                        let shown = between.as_ref().unwrap_or(shown);
                        let fov_y = own_camera.map_or_else(
                            || field_fov_y(snap.screen_distance, snap.lens_half_height),
                            |c| c.fov_y(),
                        );
                        let aspect = if layer2d.prebg_cropped { 4.0 / 3.0 } else { FIELD_FRAME };
                        s.guide_map.draw(
                            vfs,
                            renderer,
                            &mut s.phyre.programs,
                            &mut s.ui,
                            shown,
                            crate::phyre::guide_map::Lens { fov_y, aspect },
                            lang.code(),
                            px,
                            area,
                            &mut frame,
                        );
                    }
                    let canvas = self.glides.show("windows", canvas, glide);
                    s.ui.draw(
                        vfs,
                        renderer,
                        &mut s.phyre.programs,
                        &canvas,
                        lang.code(),
                        px,
                        area,
                        &mut frame,
                    );
                    drawn_windows = drawn;
                    // Over a movie the screen fades come after the 2D layer (653960: 6ae450's delegations, else
                    // 697490), not in the post chain.
                    if movie_path || fades_last && !snap.game_paused {
                        let game = self.movie.playing_path().map_or(Game::Ffx, crate::assets::game_of_path);
                        s.phyre.movie_fades(
                            vfs,
                            renderer,
                            game,
                            &snap.fades,
                            px,
                            &scene,
                            anisotropy,
                            &mut frame,
                        );
                    }
                    // The opening screen over black (its clear colour) and nothing else.
                    // (On the fast way to the title menu the black alone.)
                    if self.opening.is_some() || self.to_title_menu {
                        let mut c = aerugo_sim::ui2d::Canvas::in_window(area, px);
                        let [x, y, w, h] = c.window();
                        c.fill_box(x, y, w, h, 0x8000_0000);
                        if let Some(o) = &self.opening {
                            o.draw(&mut c);
                        }
                        let c = self.glides.show("opening", c, glide);
                        s.ui.draw(
                            vfs,
                            renderer,
                            &mut s.phyre.programs,
                            &c,
                            lang.code(),
                            px,
                            area,
                            &mut frame,
                        );
                    }
                    // The autosave's prompt.
                    if let Some(view) = &self.autosave_prompt {
                        let mut c = aerugo_sim::ui2d::Canvas::in_window(area, px);
                        view.draw(&mut c);
                        // (A film frame by frame, of thousands of small pieces: as it is, not between its frames.)
                        s.ui.draw(
                            vfs,
                            renderer,
                            &mut s.phyre.programs,
                            &c,
                            lang.code(),
                            px,
                            area,
                            &mut frame,
                        );
                    }
                    // The pause screen's movie over the scene.
                    if let Some(view) = self.pause_screen.as_ref().filter(|v| v.shown) {
                        let mut c = aerugo_sim::ui2d::Canvas::in_window(area, px);
                        view.draw(&mut c);
                        let c = self.glides.show("pause", c, glide);
                        s.ui.draw(
                            vfs,
                            renderer,
                            &mut s.phyre.programs,
                            &c,
                            lang.code(),
                            px,
                            area,
                            &mut frame,
                        );
                    }
                    // The save / load screen's movie over the rest.
                    if let Some(screen) = &self.save_screen {
                        let mut c = aerugo_sim::ui2d::Canvas::in_window(area, px);
                        screen.screen.view.draw(&mut c);
                        let c = self.glides.show("save", c, glide);
                        s.ui.draw(
                            vfs,
                            renderer,
                            &mut s.phyre.programs,
                            &c,
                            lang.code(),
                            px,
                            area,
                            &mut frame,
                        );
                    }
                    // The special features' icons and tip box.
                    {
                        let mut c = aerugo_sim::ui2d::Canvas::in_window(area, px);
                        self.features.draw(&mut c);
                        let c = self.glides.show("features", c, glide);
                        if !c.draws.is_empty() {
                            s.ui.draw(
                                vfs,
                                renderer,
                                &mut s.phyre.programs,
                                &c,
                                lang.code(),
                                px,
                                area,
                                &mut frame,
                            );
                        }
                    }
                    // The Esc menu over everything, while its IggyMenu is visible (a28ef0: on at showEscMenu, off at its
                    // close and at Resume, 68fcf0).
                    if let Some(menu) = self.esc_menu.as_ref().filter(|m| m.is_up() && m.view.shown()) {
                        let mut c = aerugo_sim::ui2d::Canvas::in_window(area, px);
                        menu.view.draw(&mut c);
                        let c = self.glides.show("esc", c, glide);
                        s.ui.draw(
                            vfs,
                            renderer,
                            &mut s.phyre.programs,
                            &c,
                            lang.code(),
                            px,
                            area,
                            &mut frame,
                        );
                    }
                    // The Sphere Grid (the layer manager's lists, DrawMiniMap 652a10), over the 2D layer.
                    if let Some(g) = layer2d.main_menu.as_ref().and_then(|m| m.sphere_grid.as_ref()) {
                        // (Its particle effects through the scene's main camera, the field's: PhyreScene's view projection.)
                        let g = &self.glides.board(g, glide);
                        let camera = crate::phyre::sphere_grid::EffectCamera { scene: &scene, anisotropy };
                        s.grid.draw(
                            vfs,
                            renderer,
                            &mut s.phyre.programs,
                            g,
                            px,
                            0..11,
                            Some(camera),
                            &mut frame,
                        );
                        // The tags' names (the font's layer 0xd), then the rest.
                        let metrics = aerugo_sim::msgwin::Metrics::font_screen();
                        let f = aerugo_sim::menu_text::MenuFont { font, metrics: &metrics, icons };
                        let mut names = aerugo_sim::ui2d::Canvas::in_window(px, area);
                        for l in &g.labels {
                            f.text_shadowed_alpha(&mut names, &l.name, l.at, 0, 0.78, l.alpha);
                        }
                        let names = self.glides.show("grid names", names, glide);
                        s.ui.draw(
                            vfs,
                            renderer,
                            &mut s.phyre.programs,
                            &names,
                            lang.code(),
                            px,
                            area,
                            &mut frame,
                        );
                        s.grid.draw(vfs, renderer, &mut s.phyre.programs, g, px, 11..13, None, &mut frame);
                        // The other texts (the font's layer 0xe), after kind 6.
                        let mut texts = aerugo_sim::ui2d::Canvas::in_window(px, area);
                        for t in &g.texts {
                            let x = if t.right { t.at[0] - f.width(&t.bytes, t.scale) } else { t.at[0] };
                            if let Some(c) = t.clip {
                                texts.set_scissor(c[0], c[1], c[2] - c[0], c[3] - c[1]);
                            }
                            f.text_shadowed_alpha(
                                &mut texts,
                                &t.bytes,
                                [x, t.at[1]],
                                t.colour,
                                t.scale,
                                t.alpha,
                            );
                            if t.clip.is_some() {
                                texts.set_window_scissor();
                            }
                        }
                        let texts = self.glides.show("grid texts", texts, glide);
                        s.ui.draw(
                            vfs,
                            renderer,
                            &mut s.phyre.programs,
                            &texts,
                            lang.code(),
                            px,
                            area,
                            &mut frame,
                        );
                        s.grid.draw(vfs, renderer, &mut s.phyre.programs, g, px, 13..15, None, &mut frame);
                        // A lesson's windows over the grid (TODrawMessageWindowForMenu).
                        if layer2d.windows_over_menu {
                            let metrics = aerugo_sim::msgwin::Metrics::font_screen();
                            let mut windows = aerugo_sim::ui2d::Canvas::in_window(px, area);
                            let time = match self.turbo {
                                Some(_) => self.steps_run as f32 / 30.0,
                                None => self.started.elapsed().as_secs_f32(),
                            };
                            drawn_windows = message_windows(
                                &mut windows,
                                layer2d,
                                font,
                                &metrics,
                                lang,
                                time,
                                icons,
                                self.text_size,
                            );
                            let windows = self.glides.show("lesson windows", windows, glide);
                            s.ui.draw(
                                vfs,
                                renderer,
                                &mut s.phyre.programs,
                                &windows,
                                lang.code(),
                                px,
                                area,
                                &mut frame,
                            );
                        }
                    }
                }
            }
            part("waiting");
            crate::phyre::jobs::help();
            part("");
            // AERUGO_FRAME_DUMP=<file>: the frame is written in the oracle's capture form whenever the file does not
            // exist (delete it to take another).
            if let Ok(path) = std::env::var("AERUGO_FRAME_DUMP")
                && !std::path::Path::new(&path).exists()
                && let Err(e) = crate::phyre::dump_frame(&frame, &s.phyre.programs.hashes(), &path)
            {
                log::warn!("frame dump: {e}");
            }
            if let Some(photo) = &mut self.photo
                && std::mem::take(&mut photo.wanted)
            {
                match renderer.render_frame_offscreen(frame.clone(), px) {
                    Ok(pixels) => photo.save(&pixels, px),
                    Err(e) => log::error!("the picture: {e:#}"),
                }
            }
            // AERUGO_SHOTS=<dir>;<seconds>[;<from>]: the game frame written to <dir>/<n>.ppm every that many seconds
            // from a time on (for looking at a run with no window shown).
            let spec = std::env::var("AERUGO_SHOTS").unwrap_or_default();
            let mut fields = spec.split(';');
            if let Some(dir) = fields.next()
                && let Some(every) = fields.next().and_then(|e| e.parse::<f32>().ok())
                && fields.next().and_then(|f| f.parse().ok()).unwrap_or(0.0) <= self.steps_run as f32 / 30.0
            {
                // (Game time under AERUGO_TURBO: 30 steps a second.)
                let seconds = match self.turbo {
                    Some(_) => self.steps_run as f32 / 30.0,
                    None => self.started.elapsed().as_secs_f32(),
                };
                let due = (seconds / every) as u32;
                if self.shots <= due {
                    self.shots = due + 1;
                    match renderer.render_frame_offscreen(frame.clone(), px) {
                        Ok(pixels) => {
                            let name = format!("{dir}/{due:04}.ppm");
                            let mut data = format!("P6\n{} {}\n255\n", px.0, px.1).into_bytes();
                            data.extend(pixels.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
                            let written = std::fs::write(&name, data);
                            if let Err(e) = written {
                                log::warn!("{name}: {e}");
                            }
                        }
                        Err(e) => log::warn!("shot: {e:#}"),
                    }
                }
            }
            renderer.submit_frame(frame);
        }
        // A window the game's 2D layer did not draw is a gap on the game screen; the debug viewer shows its text.
        let rect = response.rect;
        for w in layer2d.windows.iter().filter(|w| w.text_on && !drawn_windows.contains(&w.index)) {
            let i = w.index;
            if self.game {
                log::error!(
                    "GAP: message window {i} (frame type {:?}) is not drawn by the 2D layer",
                    w.style
                );
                continue;
            }
            if w.page.is_none() {
                continue;
            }
            // Revealed so far; the last lines of a choice message are its choices.
            let shown: String = w.text.chars().take(w.shown.max(0) as usize).collect();
            let lines: Vec<&str> = shown.lines().collect();
            let total = w.text.lines().count();
            let first_choice = total.saturating_sub(usize::from(w.choice_lines));
            let text = lines
                .iter()
                .enumerate()
                .map(|(k, l)| {
                    if w.choice_lines > 0 && k >= first_choice {
                        format!("▸ {}", l.trim_end())
                    } else {
                        (*l).to_owned()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            let pos =
                rect.min + egui::vec2(w.x as f32 / 512.0 * rect.width(), w.y as f32 / 448.0 * rect.height());
            let pivot = match w.align {
                4 => egui::Align2::CENTER_CENTER,
                2 => egui::Align2::RIGHT_CENTER,
                _ => egui::Align2::LEFT_TOP,
            };
            egui::Area::new(egui::Id::new(("field-window", i))).fixed_pos(pos).pivot(pivot).show(
                ui.ctx(),
                |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_max_width(rect.width() * 0.6);
                        ui.label(text);
                        ui.weak("Enter ▸");
                    });
                },
            );
        }
        self.paint_loading(ui, vfs, renderer, loading_rect);
    }
}

impl FieldView {
    /// The game screen's pause menu: resume or leave to the launcher.
    fn pause_ui(&mut self, ui: &mut egui::Ui) {
        let screen = ui.ctx().content_rect();
        egui::Area::new(egui::Id::new("game-pause-dim"))
            .fixed_pos(screen.min)
            .order(egui::Order::Middle)
            .show(ui.ctx(), |ui| {
                ui.painter().rect_filled(screen, 0.0, egui::Color32::from_black_alpha(160));
            });
        egui::Area::new(egui::Id::new("game-pause"))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                game_frame().show(ui, |ui| {
                    ui.set_min_width(260.0);
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new("Paused").size(28.0).color(egui::Color32::WHITE));
                        ui.add_space(12.0);
                        let resume = ui.button(egui::RichText::new("Resume").size(20.0));
                        let pad = self.pad.connected && !self.pad_covered;
                        crate::app::take_focus(ui, &resume, pad);
                        let back = !self.pad_covered && ui.input(|i| i.key_pressed(egui::Key::Backspace));
                        if resume.clicked() || back {
                            self.pause_menu = false;
                        }
                        ui.add_space(6.0);
                        if ui.button(egui::RichText::new("Settings").size(20.0)).clicked() {
                            self.open_settings = true;
                        }
                        ui.add_space(6.0);
                        if ui.button(egui::RichText::new("Quit to launcher").size(20.0)).clicked() {
                            self.pause_menu = false;
                            self.quit = true;
                        }
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(
                                "Arrows / WASD or left stick move · Enter / A confirm · Backspace / B cancel",
                            )
                            .size(14.0)
                            .color(egui::Color32::from_gray(200)),
                        );
                    });
                });
            });
    }
}

/// Whether a map's layers go over its finished picture and not into the scene (65b8a0's scene flag, 650f80): one of them
/// stands nearer than 1. Those are the maps that show where a journey has got to.
fn prebg_over_scene(prebg: &[PreBgQuad]) -> bool {
    prebg.iter().any(|q| q.layer_z > 0.0 && q.layer_z < 1.0)
}

/// The layers of the pre-rendered background's current scene that are shown, farthest first.
fn shown_prebg<'a>(layer2d: &crate::snapshot::Layer2dSnapshot, prebg: &'a [PreBgQuad]) -> Vec<&'a PreBgQuad> {
    let mut layers: Vec<&PreBgQuad> = prebg
        .iter()
        .filter(|q| q.scene == layer2d.prebg_scene)
        .filter(|q| layer2d.prebg_layers.get(q.layer).is_some_and(|l| !l.hidden && l.material_visible))
        .collect();
    layers.sort_by(|a, b| b.z.total_cmp(&a.z));
    layers
}

/// `of` pixels at a scale in percent.
fn scaled(of: u32, percent: u32) -> u32 {
    ((u64::from(of) * u64::from(percent) + 50) / 100).clamp(1, 16384) as u32
}

/// Where a pre-rendered picture's clip space goes on the screen: 336 of its 448 rows over the `frame` (pixels) in the
/// middle of the `window`, moved down by `bias` of its height when it is cropped (all of them else).
fn backdrop_place(cropped: bool, bias: f32, frame: [f32; 2], window: [f32; 2]) -> Mat4 {
    let (tall, down) = if cropped { (4.0 / 3.0, 1.0 / 3.0 - 2.0 * bias) } else { (1.0, 0.0) };
    let (x, y) = (frame[0] / window[0], frame[1] / window[1]);
    Mat4::from_translation(Vec3::new(0.0, down * y, 0.0)) * Mat4::from_scale(Vec3::new(x, tall * y, 1.0))
}

/// The size of the largest 16:9 rectangle in the middle of a `px` window, in whole pixels (and with whole pixels on both
/// its sides).
fn centred_16_9(px: (u32, u32)) -> (u32, u32) {
    let even = |of: u32, all: u32| of - (all - of) % 2;
    let w = px.0.min((px.1 * 16).div_ceil(9));
    let h = px.1.min((px.0 * 9).div_ceil(16));
    (even(w, px.0).max(1), even(h, px.1).max(1))
}

/// A map change in the save image: word 0 is the event, word 2 the one before; byte 0xC the entrance, 0xD the one
/// before.
/// The room a window takes: its frame with its text (x0, y0, x1, y1 in PS2 units).
fn window_box(d: &aerugo_sim::msgwin::WindowDraw<'_>) -> [f32; 4] {
    let t = d.placement.text;
    let own = [t[0], t[1], t[0] + t[2], t[1] + t[3]];
    if !d.frame_on || d.frame_type != 0 {
        return own;
    }
    let f = d.placement.frame;
    [own[0].min(f[0]), own[1].min(f[1]), own[2].max(f[0] + f[2]), own[3].max(f[1] + f[3])]
}

/// A window made `wanted` times as large (Aerugo's own setting): how much larger it can be on the screen, around which
/// place, and how far it moves to stay on it. None when nothing is to change, or when it would then lie over another window.
fn larger(
    own: [f32; 4],
    others: impl Iterator<Item = [f32; 4]>,
    wanted: f32,
) -> Option<(f32, [f32; 2], [f32; 2])> {
    use aerugo_sim::ui2d::{PS2_H, PS2_W};
    const EDGE: f32 = 6.0;
    let size = [own[2] - own[0], own[3] - own[1]];
    let room = [PS2_W - 2.0 * EDGE, PS2_H - 2.0 * EDGE];
    let by = wanted.min(room[0] / size[0].max(1.0)).min(room[1] / size[1].max(1.0));
    if by <= 1.01 {
        return None;
    }
    let around = [(own[0] + own[2]) * 0.5, (own[1] + own[3]) * 0.5];
    let mut moved = [0.0; 2];
    let mut now = [0.0; 4];
    for k in 0..2 {
        let (low, high) = (around[k] - size[k] * 0.5 * by, around[k] + size[k] * 0.5 * by);
        moved[k] = (EDGE - low).max(0.0) - (high - (EDGE + room[k])).max(0.0);
        (now[k], now[k + 2]) = (low + moved[k], high + moved[k]);
    }
    let over = |a: &[f32; 4], b: &[f32; 4]| a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
    let mut others = others;
    // (Half of what the other could grow by is left to it.)
    let clash = others.any(|o| {
        !over(&own, &o) && {
            let grown = [(o[2] - o[0]) * 0.25, (o[3] - o[1]) * 0.25];
            over(&now, &[o[0] - grown[0], o[1] - grown[1], o[2] + grown[0], o[3] + grown[1]])
        }
    });
    (!clash).then_some((by, around, moved))
}

/// The message windows' frames and texts (TODrawMessageWindow); which windows those are.
#[allow(clippy::too_many_arguments)]
fn message_windows(
    canvas: &mut aerugo_sim::ui2d::Canvas,
    layer2d: &crate::snapshot::Layer2dSnapshot,
    font: &aerugo_formats::ftc::Ftc,
    metrics: &aerugo_sim::msgwin::Metrics,
    lang: Language,
    time: f32,
    icons: aerugo_sim::button_icons::ButtonIcons,
    text_size: u32,
) -> Vec<usize> {
    use aerugo_sim::msgwin;
    if let Some(pieces) = &layer2d.ffx2_windows {
        aerugo_sim::ffx2::window::draw::onto(canvas, pieces, icons);
        return layer2d.windows.iter().map(|w| w.index).collect();
    }
    let mut metrics = *metrics;
    metrics.past_sides = layer2d.windows_past_sides;
    metrics.texts_kept = layer2d.texts_kept;
    let mut drawn = Vec::new();
    let drawn = &mut drawn;
    let mut wanted = Vec::new();
    for w in &layer2d.windows {
        if w.text_hidden || !(w.frame_on || w.text_on) {
            continue;
        }
        // The current page with its macros as their texts.
        let Some(page) = w.page.as_deref() else { continue };
        let frame_type = usize::from(w.style.unwrap_or(0));
        if frame_type > 2 {
            continue;
        }
        drawn.push(w.index);
        let kind = msgwin::TextKind::from_flags(w.flags as u16)
            .with_full_scale(msgwin::event_text_scale(&layer2d.event_name));
        let whole = w.whole.as_deref().unwrap_or(page);
        // The size handler measures the whole message, the page handler the page (centred in it).
        let dialogue = aerugo_sim::field::msg_to::is_dialogue(w.text_type).then(|| msgwin::Dialogue {
            names: w.names,
            separator: &w.separator,
            language_type: Some(layer2d.language_type),
            event: layer2d.event,
            macro_places: msgwin::blitz_macro_places(layer2d.event, w.x, w.y).then_some(&w.page_macros[..]),
        });
        // An Al Bhed text (flags 0x4000): its letters through the known ones, in the page and in the whole text.
        let al_bhed = |macros| {
            let table = layer2d.albheddic.as_deref()?;
            w.al_bhed.then_some(msgwin::AlBhed {
                table,
                known: layer2d.al_bhed_known,
                language_type: Some(layer2d.language_type),
                macros,
            })
        };
        if w.al_bhed && layer2d.albheddic.is_none() {
            static NO_TABLE: std::sync::Once = std::sync::Once::new();
            NO_TABLE.call_once(|| {
                log::error!("GAP: an Al Bhed text without the albheddic table: drawn as written")
            });
        }
        let (page_ab, whole_ab) = (al_bhed(&w.page_macros[..]), al_bhed(&w.whole_macros[..]));
        let page_places = msgwin::Places { macros: &w.page_macros, numbers: &w.page_numbers };
        let places = msgwin::Places { macros: &w.whole_macros, numbers: &w.whole_numbers };
        let (text, page_size) = match &dialogue {
            Some(d) => (
                msgwin::measure_dialogue(
                    whole,
                    font,
                    &metrics,
                    kind,
                    frame_type,
                    d,
                    whole_ab.as_ref(),
                    places,
                ),
                msgwin::measure_dialogue_page(
                    page,
                    font,
                    &metrics,
                    kind,
                    frame_type,
                    d,
                    page_ab.as_ref(),
                    page_places,
                ),
            ),
            None => (
                msgwin::measure(whole, font, &metrics, kind, frame_type, whole_ab.as_ref(), places),
                msgwin::measure_page(page, font, &metrics, kind, frame_type, page_ab.as_ref(), page_places),
            ),
        };
        let mut placement = msgwin::place_page(&metrics, frame_type, w.align, w.x, w.y, text, page_size);
        let title_choice = msgwin::is_title_choice(layer2d.event, w.x, w.y);
        if title_choice {
            msgwin::place_title_choice(&mut placement, lang == Language::Spanish);
        }
        let records = w.layout.as_ref().map(|l| {
            let width = placement.text[2];
            msgwin::records(l, font, &metrics, kind, frame_type, width, page_ab.as_ref())
        });
        let draw = msgwin::WindowDraw {
            bytes: page,
            placement,
            frame_type,
            kind,
            shown: if w.text_on && !w.name_only { w.shown.max(0) as usize } else { 0 },
            choice: (w.choices && w.frame_state == 2).then_some(w.highlighted.max(0) as usize),
            title_choice,
            time,
            frame_on: w.frame_on,
            frame_t: if frame_type == 0 { w.frame_t } else { 0x1000 },
            dialogue,
            al_bhed: page_ab,
            number: w.number.clone(),
            records: records.unwrap_or_default(),
        };
        wanted.push((draw, metrics));
    }
    let boxes: Vec<[f32; 4]> = wanted.iter().map(|(d, _)| window_box(d)).collect();
    for (i, (draw, metrics)) in wanted.iter().enumerate() {
        let others = boxes.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, b)| *b);
        let part = canvas.part();
        msgwin::draw(canvas, font, metrics, draw, lang == Language::Japanese, icons);
        // (The title's own choice is part of its picture.)
        if !draw.title_choice
            && let Some((by, around, moved)) = larger(boxes[i], others, text_size as f32 / 100.0)
        {
            canvas.enlarge(part, by, around, moved);
        }
    }
    std::mem::take(drawn)
}

/// The frame of a game box: deep blue, half see-through, with a light edge (the look of FFX's windows).
/// The open message windows as the game's 2D layer draws them, for an HD screen of `px` pixels in a `window`, and which
/// windows those are. Frame types 0 (system windows), 1 and 2 (dialogue, no frame) are drawn; the shape-built frames of
/// the other types are not ported yet.
#[allow(clippy::too_many_arguments)]
fn message_canvas(
    layer2d: &crate::snapshot::Layer2dSnapshot,
    picture: &[&PreBgQuad],
    over_scene: bool,
    black_margins: bool,
    font: &aerugo_formats::ftc::Ftc,
    px: (u32, u32),
    window: (u32, u32),
    lang: Language,
    time: f32,
    icons: aerugo_sim::button_icons::ButtonIcons,
    text_size: u32,
    project: &dyn Fn([f32; 3]) -> Option<[f32; 2]>,
) -> (aerugo_sim::ui2d::Canvas, Vec<usize>) {
    use aerugo_sim::msgwin;
    let mut canvas = aerugo_sim::ui2d::Canvas::in_window(px, window);
    let mut drawn = Vec::new();
    // (They go under the windows; the remaster draws them first, into its prerender scene.)
    prebg_onto(&mut canvas, layer2d, picture, over_scene);
    // The film overlay (63df70, from the main loop before the frame's other 2D draws).
    canvas.film(&layer2d.film);
    if let Some(aerugo_sim::ui2d::UiCommand::Rect { a, b, image, fill }) = &layer2d.title_water {
        canvas.quad(*a, *b, image.clone(), *fill);
    }
    if black_margins {
        canvas.black_margins();
    }
    // The guide map's grid and markers (AtelDrawSemiTrans, before the message windows).
    if let Some(shown) = &layer2d.guide_map {
        crate::phyre::guide_map::onto(&mut canvas, shown);
    }
    let metrics = msgwin::Metrics::font_screen();
    // The battle's screen.
    if let Some(battle) = &layer2d.battle {
        let screen = aerugo_sim::battle::menu::draw::Screen {
            font: aerugo_sim::menu_text::MenuFont { font, metrics: &metrics, icons },
            project,
        };
        aerugo_sim::battle::menu::draw::draw(&mut canvas, battle, &screen);
    }
    // TODrawMessageWindow: each window's frame (while up), then its text (while on) — the current page. In a
    // lesson's menu the menu's windows come over it (TODrawMessageWindowForMenu); over the Sphere Grid they are
    // drawn after the grid's own layers.
    let grid_up = layer2d.main_menu.as_ref().is_some_and(|m| m.sphere_grid.is_some());
    if !layer2d.windows_over_menu {
        drawn = message_windows(&mut canvas, layer2d, font, &metrics, lang, time, icons, text_size);
    }
    if let Some(menu) = &layer2d.main_menu {
        let font = aerugo_sim::menu_text::MenuFont { font, metrics: &metrics, icons };
        aerugo_sim::main_menu::draw::draw(&mut canvas, menu, font, layer2d.language_type);
    }
    if let Some(results) = &layer2d.results {
        let font = aerugo_sim::menu_text::MenuFont { font, metrics: &metrics, icons };
        aerugo_sim::results::draw::draw(&mut canvas, results, font);
    }
    if layer2d.windows_over_menu && !grid_up {
        drawn = message_windows(&mut canvas, layer2d, font, &metrics, lang, time, icons, text_size);
    }
    if let Some(help) = &layer2d.help {
        let font = aerugo_sim::menu_text::MenuFont { font, metrics: &metrics, icons };
        help_draw(&mut canvas, help, font, layer2d.language_type);
    }
    (canvas, drawn)
}

/// The map's picture layers, each at its place and size, its texture as animated.
fn prebg_onto(
    canvas: &mut aerugo_sim::ui2d::Canvas,
    layer2d: &crate::snapshot::Layer2dSnapshot,
    picture: &[&PreBgQuad],
    over_scene: bool,
) {
    for q in picture {
        let Some(l) = layer2d.prebg_layers.get(q.layer) else { continue };
        let alpha = l.alpha.unwrap_or(0x80).clamp(0, 0xff) as u8;
        let ([sx, sy], [mx, my]) = l.node.pixels();
        let rect = [q.rect[0] * sx + mx, q.rect[1] * sy + my, q.rect[2] * sx + mx, q.rect[3] * sy + my];
        let animated = layer2d.prebg_animations.as_ref().and_then(|a| a.texture(&q.animation));
        let texture = animated.map_or_else(|| q.texture.clone(), str::to_owned);
        let bias = (!over_scene).then_some(0.0);
        canvas.prebg_layer(aerugo_sim::ui2d::Image::Asset(texture), rect, q.uv, alpha, bias);
    }
}

/// The help screens' frame (76f850's draws, in order): texts (8e52e0), the sprite sheet's cells (774cb0 through
/// 63eee0), the help pictures (774520: the file whole, less 0.002 of it at the right and bottom).
fn help_draw(
    canvas: &mut aerugo_sim::ui2d::Canvas,
    shown: &[aerugo_sim::smonitor::Shown],
    font: aerugo_sim::menu_text::MenuFont,
    language_type: u32,
) {
    use aerugo_sim::smonitor::Shown;
    use aerugo_sim::ui2d::Image;
    for s in shown {
        match s {
            Shown::Text { bytes, at, arena } => font.help_text(canvas, bytes, *at, *arena),
            Shown::ArenaNumber { value, right, y, colour, scale } => {
                font.number_shadowed(canvas, *value, *right, *y, *colour, *scale);
            }
            Shown::Sprite { corners: [x0, y0, x1, y1], uv, rgba, sheet } => {
                let Some(sheet) = aerugo_sim::smonitor::sheet_path(*sheet, language_type) else {
                    log::error!("GAP: no help sprite sheet for language type {language_type}");
                    continue;
                };
                let colour = u32::from_le_bytes(*rgba);
                canvas.image_box(Image::Asset(sheet), *x0, *y0, x1 - x0, y1 - y0, *uv, colour, colour);
            }
            Shown::Picture { rect: [x, y, w, h], path } => {
                let uv = [0.0, 0.0, 1.0 - 0.002, 1.0 - 0.002];
                canvas.image_box(Image::Asset(path.clone()), *x, *y, *w, *h, uv, 0x8080_8080, 0x8080_8080);
            }
            Shown::Number { .. } => {
                log::error!("GAP: a help text's number (TOAdpValueFontMClutRight) is not drawn")
            }
        }
    }
    canvas.finish();
}

/// The remaster's save files in a folder (`ffx_NNN`, the checksum checked), in file order.
fn steam_saves(dir: &std::path::Path) -> Vec<(String, SaveGame)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = rd
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.len() == 7 && n.starts_with("ffx_") && n[4..].bytes().all(|b| b.is_ascii_digit()))
        .collect();
    names.sort();
    names
        .into_iter()
        .filter_map(|n| {
            let d = std::fs::read(dir.join(&n)).ok()?;
            match SaveGame::import_steam(Game::Ffx, &d) {
                Ok(s) => Some((n, s)),
                Err(e) => {
                    log::warn!("{}: {e}", dir.join(&n).display());
                    None
                }
            }
        })
        .collect()
}

fn game_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(egui::Color32::from_rgba_unmultiplied(18, 32, 92, 215))
        .stroke(egui::Stroke::new(2.0, egui::Color32::from_rgb(196, 204, 230)))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(18, 12))
}

/// One layer mesh of a map's 2D model (`scene<s>layer<l>Shape`): its rectangle in the PS2's 512 × 448 frame,
/// depth, the texture coordinates at its top-left and bottom-right corners and its texture.
#[derive(Debug, Clone)]
struct PreBgQuad {
    scene: usize,
    layer: usize,
    z: f32,
    /// The mesh's `m_layerz0`.
    layer_z: f32,
    rect: [f32; 4],
    uv: [[f32; 2]; 2],
    texture: String,
    /// The name its texture animation goes by.
    animation: String,
}

/// The layer meshes of a map's 2D model.
fn read_prebg_quads(vfs: &Vfs, path: &str) -> Vec<PreBgQuad> {
    let Some(c) = vfs.read(path).ok().and_then(|d| Cluster::parse(d).ok()) else { return Vec::new() };
    let Ok(model) = aerugo_formats::mesh::read_model(&c) else { return Vec::new() };
    let mut out = Vec::new();
    for m in &model.meshes {
        let Some(rest) = m.name.strip_prefix("scene") else { continue };
        let Some((s, l)) = rest.strip_suffix("Shape").and_then(|r| r.split_once("layer")) else { continue };
        let (Ok(scene), Ok(layer)) = (s.parse::<usize>(), l.parse::<usize>()) else { continue };
        let Some(seg) = m.segments.first() else { continue };
        let (Some(ps), Some(st)) = (seg.positions(), seg.stream("ST")) else { continue };
        let pos = aerugo_formats::mesh::stream_floats(&c, ps);
        let uv = aerugo_formats::mesh::stream_floats(&c, st);
        let verts: Vec<([f32; 3], [f32; 2])> = pos
            .chunks_exact(3)
            .zip(uv.chunks_exact(2))
            .map(|(p, t)| ([p[0], p[1], p[2]], [t[0], t[1]]))
            .collect();
        let Some(material) = m.materials.get(seg.material as usize) else { continue };
        let Some(texture) =
            material.textures.first().map(|t| aerugo_formats::mesh::texture_cluster_path(path, &t.asset))
        else {
            continue;
        };
        let x0 = verts.iter().map(|v| v.0[0]).fold(f32::MAX, f32::min);
        let y0 = verts.iter().map(|v| v.0[1]).fold(f32::MAX, f32::min);
        let x1 = verts.iter().map(|v| v.0[0]).fold(f32::MIN, f32::max);
        let y1 = verts.iter().map(|v| v.0[1]).fold(f32::MIN, f32::max);
        let at = |x: f32, y: f32| verts.iter().find(|v| v.0[0] == x && v.0[1] == y).map(|v| v.1);
        let (Some(tl), Some(br)) = (at(x0, y0), at(x1, y1)) else { continue };
        let z = verts.first().map_or(0.0, |v| v.0[2]);
        out.push(PreBgQuad {
            scene,
            layer,
            z,
            layer_z: m.layer_z,
            rect: [x0, y0, x1, y1],
            uv: [tl, br],
            texture,
            animation: material.tex_anim_id.clone(),
        });
    }
    out
}

/// A plain drawing of the battle's overdrive input window: Tidus's bar with its zone and cursor, Auron's
/// buttons, Lulu's spells; the time left.
fn limit_window_ui(ui: &mut egui::Ui, w: &aerugo_sim::battle::limit_windows::Window) {
    use aerugo_sim::battle::limit_windows::Kind;
    ui.label(format!("Time left {:.2} s", w.timer.shown));
    match w.kind {
        Kind::Tidus => {
            ui.label("Swordplay: press confirm with the cursor in the zone.");
            let (rect, _) = ui.allocate_exact_size(egui::vec2(300.0, 24.0), egui::Sense::hover());
            let scale = rect.width() / f32::from(w.bar_width.max(1));
            let x = |v: i16| rect.left() + f32::from(v - w.bar_start) * scale;
            let p = ui.painter();
            p.rect_filled(rect, 0.0, egui::Color32::from_gray(40));
            let zone = egui::Rect::from_x_y_ranges(x(w.zone.0)..=x(w.zone.1), rect.y_range());
            p.rect_filled(zone, 0.0, egui::Color32::from_rgb(60, 160, 60));
            let c = x(w.cursor);
            p.line_segment(
                [egui::pos2(c, rect.top()), egui::pos2(c, rect.bottom())],
                (2.0, egui::Color32::WHITE),
            );
        }
        Kind::Auron => {
            let name = |b: u16| match b {
                0x10 => "Triangle",
                0x20 => "Circle",
                0x40 => "Cross",
                0x80 => "Square",
                0x4 => "L1",
                0x8 => "R1",
                0x1000 => "Up",
                0x2000 => "Right",
                0x4000 => "Down",
                0x8000 => "Left",
                _ => "?",
            };
            ui.label("Bushido: enter the buttons in order.");
            ui.horizontal_wrapped(|ui| {
                for (k, &b) in w.sequence.iter().enumerate() {
                    let t = egui::RichText::new(name(b));
                    ui.label(if k < w.entered { t.strong().color(egui::Color32::GREEN) } else { t });
                }
            });
        }
        Kind::Lulu => {
            ui.label("Fury: turn the right stick (or press left, then right) for more spells.");
            ui.label(format!("Spells {}", w.spells));
            ui.add(egui::ProgressBar::new(f32::from(w.gauge) / 192.0));
        }
    }
}

/// The battle menu's buttons by step from `AERUGO_BATTLE_KEYS` (for scripted runs): `<step>:<key>` separated by
/// commas, the steps counted from when the character began to wait, the keys `U` `D` `L` `R`, `E` confirm, `B`
/// cancel, `T` triangle, `Z` L1. Once the last is a while past the run fights by itself again.
#[derive(Debug, Default)]
struct BattleKeys(Vec<(u32, u32)>);

impl BattleKeys {
    fn from_env() -> Option<BattleKeys> {
        let text = std::env::var("AERUGO_BATTLE_KEYS").ok()?;
        let key = |k: &str| match k {
            "U" => 0x1000,
            "R" => 0x2000,
            "D" => 0x4000,
            "L" => 0x8000,
            "E" => 0x20,
            "B" => 0x40,
            "T" => 0x10,
            "Z" => 0x4,
            _ => 0,
        };
        let parse =
            |e: &str| e.split_once(':').and_then(|(n, k)| Some((n.trim().parse().ok()?, key(k.trim()))));
        Some(BattleKeys(text.split(',').filter_map(parse).collect()))
    }

    fn at(&self, step: u32) -> u32 {
        self.0.iter().filter(|e| e.0 == step).fold(0, |w, e| w | e.1)
    }

    fn over(&self, step: u32) -> bool {
        step > self.0.iter().map(|e| e.0).max().unwrap_or(0) + 45
    }
}

/// Buttons by step from `AERUGO_INPUT`, for runs with nobody at the keyboard: entries separated by `;`, each
/// `<first step>-<last step>:<keys>` (keys: `U` `D` `L` `R` the stick, `E` confirm, `B` cancel, `T` Triangle,
/// `^` / `V` / `<` / `>` the directional buttons, `[` / `]` L1 / R1, `S` Start; a button is
/// pressed on the first step and held to the last), `auto=<n>` (confirm pressed every n steps, not on the
/// title) or `title=<n>` / `title=<n>d` (once the title's choice has been up n steps: confirm, after a push
/// down with `d` — New Game), `menu=<mode>@<step>` (the menu of that mode, hexadecimal, asked for once the
/// player has control from that step on: shops, name entry) or `battle=<name>@<step>` (`mihn00_60`, or its label in
/// hexadecimal). Steps count from the view's start.
///
/// With `AERUGO_WALK_MAP` = `a,b` and `AERUGO_WALK` = `route a|route b`, the player walks a route while it has
/// control in an event whose path contains the map's name: waypoints `x,z` separated by `;`, or
/// `x,z,steps[,fx,fz]` to stay for that many steps once there, confirming every 40 (turned toward `fx,fz` by
/// a short push before each).
#[derive(Debug, Default)]
struct ScriptedInput {
    spans: Vec<(u32, u32, String)>,
    auto: Option<u32>,
    step: u32,
    /// `title`: the steps to wait on the title, whether to push down first, and the steps it has been up.
    title: Option<(u32, bool)>,
    title_up: u32,
    /// `menu`: the mode to ask for and the step from which; the mode once asked for (its screen then runs on the
    /// run's input instead of closing at once).
    menu: Option<(u32, u32)>,
    opened_menu: Option<u32>,
    /// `battle`: the battle to start and the step from which.
    battle: Option<(String, u32)>,
    /// The routes by map name, the event the walk is in, its next waypoint and the steps left to stay.
    routes: Vec<(String, Vec<[f32; 5]>)>,
    walking_in: String,
    waypoint: usize,
    stay: u32,
}

/// One step's scripted buttons.
#[derive(Debug, Default, Clone, Copy)]
struct ScriptedStep {
    stick: [f32; 2],
    held: u32,
    confirm: bool,
    cancel: bool,
    /// Buttons pressed this step for the pad word (Triangle: 'T'; the menus' up and down: '^', 'v').
    pad: u32,
}

impl ScriptedInput {
    fn parse(text: &str) -> ScriptedInput {
        let mut out = ScriptedInput::default();
        for entry in text.split(';').map(str::trim).filter(|e| !e.is_empty()) {
            if let Some(n) = entry.strip_prefix("auto=") {
                out.auto = n.parse().ok().filter(|&n| n > 0);
            } else if let Some(m) = entry.strip_prefix("menu=") {
                let (mode, at) = m.split_once('@').unwrap_or((m, "0"));
                out.menu = u32::from_str_radix(mode.trim_start_matches("0x"), 16).ok().zip(at.parse().ok());
            } else if let Some(b) = entry.strip_prefix("battle=") {
                let (name, at) = b.split_once('@').unwrap_or((b, "0"));
                out.battle = at.parse().ok().map(|at| (name.to_owned(), at));
            } else if let Some(n) = entry.strip_prefix("title=") {
                let down = n.ends_with('d');
                out.title = n.trim_end_matches('d').parse().ok().map(|n| (n, down));
            } else if let Some((span, keys)) = entry.split_once(':')
                && let Some((a, b)) = span.split_once('-')
                && let (Ok(a), Ok(b)) = (a.parse(), b.parse())
            {
                out.spans.push((a, b, keys.to_ascii_uppercase()));
            } else {
                log::warn!("AERUGO_INPUT: {entry:?} is not understood");
            }
        }
        let maps = std::env::var("AERUGO_WALK_MAP").unwrap_or_default();
        let routes = std::env::var("AERUGO_WALK").unwrap_or_default();
        for (map, route) in maps.split(',').zip(routes.split('|')).filter(|(m, _)| !m.is_empty()) {
            let points = route
                .split(';')
                .filter_map(|p| {
                    let v: Vec<f32> = p.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    let at = |k: usize, or: f32| v.get(k).copied().unwrap_or(or);
                    (v.len() >= 2).then(|| [v[0], v[1], at(2, 0.0), at(3, f32::NAN), at(4, f32::NAN)])
                })
                .collect();
            out.routes.push((map.to_owned(), points));
        }
        out
    }

    /// The walk's stick and confirm this step (see the type).
    fn walk(&mut self, st: &aerugo_sim::field::FieldState, path: &str, out: &mut ScriptedStep) {
        if self.walking_in != path {
            self.walking_in = path.to_owned();
            self.waypoint = 0;
            self.stay = 0;
        }
        let Some((_, points)) = self.routes.iter().find(|(m, _)| path.contains(m.as_str())) else { return };
        let Some(pos) = st.player.and_then(|p| st.workers.list.get(p)).map(|w| w.position()) else { return };
        if !st.user_control {
            return;
        }
        let toward = |x: f32, z: f32| {
            let a = st.cam.heading() - (z - pos[2]).atan2(x - pos[0]);
            [a.sin(), a.cos()]
        };
        if self.stay > 0 {
            self.stay -= 1;
            out.confirm |= self.stay % 40 == 39;
            let t = points[self.waypoint];
            if !t[3].is_nan() && (34..=35).contains(&(self.stay % 40)) {
                out.stick = toward(t[3], t[4]);
            }
            if self.stay == 0 {
                self.waypoint += 1;
            }
            return;
        }
        if let Some(t) = points.get(self.waypoint)
            && (t[0] - pos[0]).hypot(t[1] - pos[2]) < 2.5
        {
            log::info!("scripted walk: waypoint {} reached at {pos:?}", self.waypoint);
            self.stay = t[2] as u32;
            if self.stay == 0 {
                self.waypoint += 1;
            } else {
                return;
            }
        }
        if let Some(t) = points.get(self.waypoint) {
            out.stick = toward(t[0], t[1]);
        }
    }

    fn step(&mut self, st: &aerugo_sim::field::FieldState, path: &str) -> ScriptedStep {
        let now = self.step;
        self.step += 1;
        let mut out = ScriptedStep::default();
        self.walk(st, path, &mut out);
        // The title's choice is up (its window 2 shows message 0).
        let title_up = st.windows.get(2).is_some_and(|w| w.atel_state == 2 && w.message == Some(0));
        self.title_up = if title_up { self.title_up + 1 } else { 0 };
        if let Some((n, down)) = self.title
            && title_up
        {
            if down && self.title_up == n {
                out.stick = [0.0, -1.0];
            }
            if self.title_up == n + if down { 10 } else { 0 } {
                out.confirm = true;
                out.held |= 0x20;
            }
        }
        if !title_up && self.auto.is_some_and(|n| now.is_multiple_of(n)) {
            out.confirm = true;
            out.held |= 0x20;
        }
        for (first, last, keys) in &self.spans {
            if !(*first..=*last).contains(&now) {
                continue;
            }
            for k in keys.chars() {
                match k {
                    'U' => out.stick[1] += 1.0,
                    'D' => out.stick[1] -= 1.0,
                    'R' => out.stick[0] += 1.0,
                    'L' => out.stick[0] -= 1.0,
                    'E' => {
                        out.held |= 0x20;
                        out.confirm |= now == *first;
                    }
                    'B' => {
                        out.held |= 0x40;
                        out.cancel |= now == *first;
                    }
                    'T' | '^' | 'V' | '<' | '>' | '[' | ']' | 'S' => {
                        let bit = match k {
                            'T' => 0x10,
                            'S' => 0x800,
                            '^' => 0x1000,
                            '<' => 0x8000,
                            '>' => 0x2000,
                            '[' => 4,
                            ']' => 8,
                            _ => 0x4000,
                        };
                        out.held |= bit;
                        if now == *first {
                            out.pad |= bit;
                        }
                    }
                    _ => {}
                }
            }
        }
        out
    }
}

/// Bits of `pressed` that join the game's trigger word (888e80, the pad block's +6). Confirm, cancel and
/// square stay on the keyboard path. Start is the pause's, and only when the game screen takes it. A
/// direction joins on the frame it goes down. The platform repeats a direction that is still held, for the
/// app's own widgets; the game's menus repeat from the buttons held.
fn trigger_from_pad(pressed: u32, held_before: u32, pause: bool, covered: bool, takes_start: bool) -> u32 {
    let mut window = 0;
    let keys = bit::CONFIRM | bit::CANCEL | bit::SQUARE | bit::DIRECTIONS | bit::START;
    if pressed & !keys != 0 && !pause && !covered {
        window |= pressed & !bit::START;
    }
    if !pause && !covered {
        window |= pressed & bit::DIRECTIONS & !held_before;
    }
    if takes_start && !covered && pressed & bit::START != 0 {
        window |= bit::START;
    }
    window
}

/// A loaded remaster file resumes where it was saved: after the load the title event's script asks for the map
/// change to target −1 (test20: 010b(−1, 0)), whose TkSetEventJump (88ea60) takes the map and entrance from the
/// file's +0xba / +0xb8. A save of the viewer's own (with its event named) keeps its image as it is.
fn resume_place(save: &mut SaveGame) {
    if save.event.is_none() {
        aerugo_sim::field::map_change::shift_place(
            &mut save.image,
            aerugo_sim::rules::Rules::of(save.game),
            -1,
            0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_direction_press_reaches_the_trigger_word() {
        let up = bit::UP;
        assert_eq!(trigger_from_pad(up, 0, false, false, true), up);
        // Still held: the platform's repeat is not another trigger.
        assert_eq!(trigger_from_pad(up, up, false, false, true), 0);
        assert_eq!(trigger_from_pad(bit::CONFIRM, 0, false, false, true), 0);
        assert_eq!(trigger_from_pad(bit::TRIANGLE, 0, false, false, true), bit::TRIANGLE);
        assert_eq!(trigger_from_pad(bit::LEFT | bit::RIGHT, 0, false, false, true), bit::LEFT | bit::RIGHT);
        assert_eq!(trigger_from_pad(up, 0, true, false, true), 0);
        assert_eq!(trigger_from_pad(up, 0, false, true, true), 0);
    }
}
