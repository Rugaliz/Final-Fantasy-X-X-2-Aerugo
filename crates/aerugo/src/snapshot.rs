//! A frame snapshot: what the game screen's draw reads of the game's state, copied out after a step. The draw
//! path is being moved onto it group by group, so that the game's steps can run on a thread of their own while
//! the screen draws from the newest snapshots; a group that has moved no longer reads the state itself.
//!
//! Moved so far: the scene's settings (the camera's lens and roll, the fog and background the scripts set, the
//! lights, the screen's fade passes, the map groups hidden, the scene's identity and time), the bodies (each
//! shown character's place, pose, colours, rig, face and shadow values, and the ground they are shaded by) and
//! the step's geometry (the map objects' keyframe poses, the map's texture animations, the effects' meshes) and
//! the 2D layer (the pre-rendered background's layers, the message windows with their pages, the 2D shapes).

use std::sync::Arc;

use aerugo_sim::field::face::{CharFace, FaceLayer};
use aerugo_sim::field::{ChrRig, Event, FieldLights, FieldState};

use crate::phyre::field::CasterSource;

/// A step's snapshot: everything the groups moved so far read.
#[derive(Debug, Clone)]
pub struct FrameSnapshot {
    pub scene: SceneSnapshot,
    pub bodies: BodiesSnapshot,
    pub geometry: GeometrySnapshot,
    pub layer2d: Layer2dSnapshot,
    /// Every body's place and heading and the camera (what is blended between two steps).
    pub view: View,
    /// The models the scripts have bound to bodies (shown or not): their archive paths.
    pub bound_models: Vec<String>,
    /// Where the player's body is (the viewer's follow camera).
    pub player_pos: Option<[f32; 3]>,
}

/// The characters as the scene was last handed them, with their places.
static HANDED: std::sync::Mutex<Option<(BodiesSnapshot, Vec<([f32; 3], f32)>)>> = std::sync::Mutex::new(None);

impl FrameSnapshot {
    pub fn of(event: &Event) -> FrameSnapshot {
        // A set-up battle shows its own bodies (the field's are not drawn while it runs) and its models are
        // the ones to read.
        let battle = event.battle_state();
        let mut models = bound_models(event);
        if let Some(b) = battle {
            models.extend(
                b.bodies
                    .slots
                    .iter()
                    .flatten()
                    .filter_map(|body| aerugo_sim::field::model_path(event.game, body.model)),
            );
        }
        // The characters' hand-off to the scene (82ed50: places, poses, visibility, colours) runs only while
        // their draw switch is on (Sg_MainLoop with [12fbbb2], Sg_EnableDrawChr, native 400f): off, the scene
        // keeps drawing them as it was last handed them.
        let mut bodies = match battle {
            _ if event.state.world_undrawn() => BodiesSnapshot::default(),
            Some(b) => BodiesSnapshot::of_battle(event, b),
            None => BodiesSnapshot::of(event),
        };
        let mut view = View::of(&event.state);
        {
            let mut handed = HANDED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if event.state.chr_globals.draw_chr != 0 {
                if let Some((before, _)) = handed.as_ref() {
                    bodies.keep_hidden(before, event, battle);
                }
                *handed = Some((bodies.clone(), view.actors.clone()));
            } else if let Some((b, a)) = handed.as_ref() {
                bodies = b.clone();
                view.actors = a.clone();
            }
        }
        FrameSnapshot {
            scene: SceneSnapshot::of(event),
            bodies,
            geometry: GeometrySnapshot::of(event),
            layer2d: Layer2dSnapshot::of(event),
            view,
            bound_models: models,
            player_pos: event.state.player.and_then(|p| event.state.actors.get(p)).map(|a| a.pos),
        }
    }
}

/// A message window of a step, as the 2D layer draws it.
#[derive(Debug, Clone)]
pub struct WindowSnapshot {
    /// The window's index (0–7).
    pub index: usize,
    /// Its frame type (0066; none: 0), text flags, placement mode and place (the original's 512 × 448 frame).
    pub style: Option<u8>,
    pub flags: u32,
    pub align: i32,
    pub x: i32,
    pub y: i32,
    /// The frame: up, its state (2 shown) and its open fraction (of 0x1000).
    pub frame_on: bool,
    pub frame_state: i16,
    pub frame_t: i16,
    /// The text: on, left out of this frame's draw (a subtitle with subtitles off), the elements shown so far,
    /// whether its markers are choices and the choice highlighted.
    pub text_on: bool,
    pub text_hidden: bool,
    pub shown: i32,
    pub choices: bool,
    pub highlighted: i8,
    /// The current page with its macros as their texts (none: the window has no message), and the whole message
    /// (what the window is sized by).
    pub page: Option<Vec<u8>>,
    pub whole: Option<Vec<u8>>,
    /// Where the macros' texts lie in the page and in the whole message.
    pub page_macros: Vec<std::ops::Range<usize>>,
    pub whole_macros: Vec<std::ops::Range<usize>>,
    /// Where the number entries' digits lie in them.
    pub page_numbers: Vec<std::ops::Range<usize>>,
    pub whole_numbers: Vec<std::ops::Range<usize>>,
    /// The text type (2 and 3: the dialogue layouts) and their speaker line: the name shows, the separator after
    /// it, an Al Bhed subtitle (flags 0x4000), the page is the name alone (its text is not drawn).
    pub text_type: u16,
    pub names: bool,
    pub separator: Vec<u8>,
    pub al_bhed: bool,
    pub name_only: bool,
    /// The whole message as the debug viewer shows it, and how many of its last lines are choices.
    pub text: String,
    pub choice_lines: u8,
    /// The number entry's digit box while the entry runs (msg_to::number_cursor).
    pub number: Option<aerugo_sim::field::msg_to::NumberCursor>,
    /// The page as its layout went through it (a text with markers).
    pub layout: Option<aerugo_sim::field::msg_to::Layout>,
}

/// The 2D layer of a step: the pre-rendered background's scene and what its layers were told, the windows that
/// are up, and the event's 2D shapes (the credits).
#[derive(Debug, Clone, Default)]
pub struct Layer2dSnapshot {
    /// The event's number (the save image's word 0).
    pub event: u16,
    /// The player's place among the actors, when it has a body (what the pre-rendered picture moves after).
    pub player: Option<usize>,
    /// The pre-rendered picture: whether it shows (not behind a battle), its own camera, whether it is cropped to the
    /// screen, how it moves, and its layers' texture animations.
    pub prebg_on: bool,
    pub prebg_camera: Option<aerugo_sim::field::pre_bg::SceneCamera>,
    pub prebg_cropped: bool,
    pub prebg_bias: Option<aerugo_sim::field::pre_bg::Bias>,
    pub prebg_animations: Option<aerugo_sim::field::texture_animation::TextureAnimations>,
    pub prebg_scene: usize,
    pub prebg_layers: Vec<aerugo_sim::field::pre_bg::Layer2d>,
    pub windows: Vec<WindowSnapshot>,
    /// What FFX-2's windows draw.
    pub ffx2_windows: Option<std::sync::Arc<Vec<aerugo_sim::ffx2::window::draw::Piece>>>,
    pub shapes: Vec<aerugo_sim::field::shapes::ShapeDraw2d>,
    /// The guide map while it shows.
    pub guide_map: Option<std::sync::Arc<aerugo_sim::field::guide_map::Shown>>,
    /// The remaster's film overlay of this frame (the flashback events).
    pub film: Vec<aerugo_sim::ui2d::UiCommand>,
    /// The title's band of fire and water.
    pub title_water: Option<aerugo_sim::ui2d::UiCommand>,
    /// The running battle's screen.
    pub battle: Option<Box<aerugo_sim::battle::menu::view::MenuView>>,
    /// The main menu while it is up, and the remaster's language type (the menus move some words for some).
    pub main_menu: Option<Box<aerugo_sim::main_menu::MainMenuView>>,
    pub language_type: u32,
    /// The results screen after one.
    pub results: Option<Box<aerugo_sim::results::ResultsView>>,
    /// The help screens' frame while they are up.
    pub help: Option<Vec<aerugo_sim::smonitor::Shown>>,
    /// A lesson's menu is up: its windows are drawn over it.
    pub windows_over_menu: bool,
    /// The event's name, which sets the full-size text scale at its load ([c5d784], msgwin::event_text_scale).
    pub event_name: String,
    /// The Al Bhed letters' table and the letters known (the save's primers, +0x3d10).
    pub albheddic: Option<std::sync::Arc<[u8]>>,
    pub al_bhed_known: u32,
    /// The message windows may stand past the screen's sides ([`aerugo_sim::msgwin::Metrics::past_sides`]).
    pub windows_past_sides: bool,
    /// The dialogue texts are not fitted to the wide screen ([`aerugo_sim::msgwin::Metrics::texts_kept`]).
    pub texts_kept: bool,
}

impl Layer2dSnapshot {
    /// The pictures that are part of the scene alone, without anything of the interface (photo mode).
    pub fn scene_only(&self) -> Layer2dSnapshot {
        Layer2dSnapshot {
            event: self.event,
            player: self.player,
            prebg_on: self.prebg_on,
            prebg_camera: self.prebg_camera,
            prebg_cropped: self.prebg_cropped,
            prebg_bias: self.prebg_bias,
            prebg_animations: self.prebg_animations.clone(),
            prebg_scene: self.prebg_scene,
            prebg_layers: self.prebg_layers.clone(),
            film: self.film.clone(),
            language_type: self.language_type,
            ..Layer2dSnapshot::default()
        }
    }

    pub fn of(event: &Event) -> Layer2dSnapshot {
        let st = &event.state;
        use aerugo_sim::field::pre_bg;
        let image = &event.vm.memory.global[0];
        let windows = st
            .windows
            .iter()
            .enumerate()
            .filter(|(_, w)| w.to.frame.on || w.to.text.on)
            .map(|(i, w)| {
                let (f, t) = (&w.to.frame, &w.to.text);
                // (FFX-2's texts go through its own module.)
                let ffx2 = st.ffx2_windows.tables.is_some();
                let message = w.message.filter(|_| !ffx2).and_then(|m| st.messages.get(m));
                let page = message.map(|_| aerugo_sim::field::msg_to::page_expanded(st, image, i));
                let whole = message.map(|_| aerugo_sim::field::msg_to::text_expanded(st, image, i));
                WindowSnapshot {
                    index: i,
                    style: w.style,
                    flags: w.flags,
                    align: w.align,
                    x: w.x,
                    y: w.y,
                    frame_on: f.on,
                    frame_state: f.state,
                    frame_t: f.t,
                    text_on: t.on,
                    text_hidden: t.hidden,
                    shown: t.shown,
                    choices: t.choices && t.entry == aerugo_sim::field::msg_to::Entry::Choice,
                    highlighted: w.to.choice.highlighted,
                    number: aerugo_sim::field::msg_to::number_cursor(st, i),
                    layout: w.to.layout.clone(),
                    page: page.as_ref().map(|p| p.0.clone()),
                    whole: whole.as_ref().map(|p| p.0.clone()),
                    page_numbers: page.as_ref().map(|p| p.2.clone()).unwrap_or_default(),
                    whole_numbers: whole.as_ref().map(|p| p.2.clone()).unwrap_or_default(),
                    page_macros: page.map(|p| p.1).unwrap_or_default(),
                    whole_macros: whole.map(|p| p.1).unwrap_or_default(),
                    text_type: t.kind,
                    names: t.names,
                    separator: if aerugo_sim::field::msg_to::is_dialogue(t.kind) && message.is_some() {
                        aerugo_sim::field::msg_to::separator(st, image, i)
                    } else {
                        Vec::new()
                    },
                    al_bhed: t.forced,
                    name_only: t.name_only,
                    text: message.map(|m| m.text.clone()).unwrap_or_default(),
                    choice_lines: message.map_or(0, |m| m.choices),
                }
            })
            .collect();
        Layer2dSnapshot {
            event: image.get(..2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])),
            player: st.player.filter(|&p| st.actors.get(p).is_some_and(|a| a.model.is_some())),
            // (While a battle is still to come the field stands.)
            prebg_on: event.battle_state().is_none() && !st.map_away() && !st.world_undrawn(),
            prebg_camera: st.pre_bg.camera(),
            prebg_cropped: pre_bg::cropped(st.rules(), st.map_id, event.map_model.is_some()),
            prebg_bias: st.player.filter(|&p| st.actors.get(p).is_some_and(|a| a.model.is_some())).map(
                |_| {
                    let story = image.get(0xbec..0xbee).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
                    let number = u32::from(st.scene.unwrap_or(0));
                    pre_bg::bias(
                        st.map_id,
                        &st.pre_bg.map,
                        st.pre_bg.current,
                        number,
                        story,
                        st.sound.music_0x25,
                        st.globals.bg_alternate,
                    )
                },
            ),
            prebg_animations: st.layer_animations.clone(),
            prebg_scene: st.pre_bg.current,
            prebg_layers: st.pre_bg.remaster.clone(),
            windows,
            ffx2_windows: st.ffx2_windows.tables.is_some().then(|| st.ffx2_windows.drawn.clone()),
            shapes: st.shapes.draws(&event.vm.memory, st.scene.unwrap_or(0)),
            film: st.globals.film.quads.clone(),
            title_water: st.globals.title_water.quad.clone(),
            guide_map: st.guide_map.as_ref().and_then(|m| m.shown.clone()),
            battle: event
                .running_battle()
                .and_then(|_| event.battle_state())
                .map(|b| Box::new(aerugo_sim::battle::menu::view::view(b, image))),
            main_menu: st.main_menu.as_ref().map(|m| {
                let place = aerugo_sim::main_menu::place_name(
                    st.texts.macrodic.as_deref().unwrap_or_default(),
                    aerugo_sim::main_menu::place(image),
                    image,
                );
                Box::new(m.view(
                    st.battle_tables.as_deref(),
                    st.items.as_deref(),
                    st.menu_tables.as_deref(),
                    image,
                    place,
                ))
            }),
            language_type: st.language_type.unwrap_or(1),
            help: st.help.is_some().then(|| st.help_shown.clone()),
            windows_over_menu: st.lesson.is_some(),
            event_name: event.name.clone(),
            albheddic: st.texts.albheddic.clone(),
            windows_past_sides: st.windows_past_sides(),
            texts_kept: event.running_battle().is_some()
                || st.main_menu.is_some()
                || aerugo_sim::msgwin::event_keeps_texts(&event.name, st.scene.unwrap_or(0)),
            al_bhed_known: image
                .get(aerugo_sim::items::offset::PRIMERS..aerugo_sim::items::offset::PRIMERS + 4)
                .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            results: st.results.as_ref().and_then(|r| {
                let (tables, items) = (st.battle_tables.as_ref()?, st.items.as_ref()?);
                Some(Box::new(r.view(tables, items, image)))
            }),
        }
    }
}

/// A step's geometry: what the map's keyframes set on its display objects (by `m_objID`), the map's texture
/// animations (its materials' swap textures) and the effects' meshes, each with the folder of its textures.
#[derive(Debug, Clone, Default)]
pub struct GeometrySnapshot {
    pub map_poses: Vec<aerugo_sim::field::map_objects::ObjectPose>,
    pub texture_animations: Option<aerugo_sim::field::texture_animation::TextureAnimations>,
    pub vfx: Arc<Vec<aerugo_sim::ppp::vfx::Mesh>>,
    /// The magic file whose effects run (none: no such file).
    pub magic: Option<u32>,
    /// The texture video shown (its movie and clock).
    pub texture_video: Option<aerugo_sim::field::texture_video::Shown>,
    /// The map asked to be drawn into a texture.
    pub world_texture: Option<aerugo_sim::ppp::vfx::WorldToTexture>,
}

impl GeometrySnapshot {
    pub fn of(event: &Event) -> GeometrySnapshot {
        let st = &event.state;
        GeometrySnapshot {
            map_poses: st.keyframes.poses.clone(),
            texture_animations: st.texture_animations.clone(),
            vfx: if st.world_undrawn() { Default::default() } else { st.vfx.clone() },
            magic: aerugo_sim::field::battle_effects::running_magic(st),
            texture_video: st.texture_video_shown.clone(),
            world_texture: st.battle_state.as_ref().and_then(|b| b.world_texture),
        }
    }
}

impl GeometrySnapshot {
    /// The moving objects and the effects `t` of the way from where they were a step ago.
    pub fn blended_from(&self, prev: &GeometrySnapshot, t: f32) -> GeometrySnapshot {
        GeometrySnapshot {
            map_poses: crate::blend::objects(&prev.map_poses, &self.map_poses, t),
            texture_animations: self.texture_animations.clone(),
            vfx: Arc::new(crate::blend::effects(&prev.vfx, &self.vfx, t)),
            magic: self.magic,
            texture_video: self.texture_video.clone(),
            world_texture: self.world_texture,
        }
    }
}

impl SceneSnapshot {
    /// The camera's lens and roll and the screen's fades `t` of the way from a step ago's.
    pub fn blend_from(&mut self, prev: &SceneSnapshot, t: f32) {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        // (A lens set anew, or a roll.)
        let near = |a: f32, b: f32| (b - a).abs() <= 0.2 * a.abs().min(b.abs());
        if near(prev.screen_distance, self.screen_distance) {
            self.screen_distance = mix(prev.screen_distance, self.screen_distance);
        }
        if (self.roll - prev.roll).abs() <= CAMERA_TURN {
            self.roll = mix(prev.roll, self.roll);
        }
        if let (Some(from), Some(to)) = (&prev.second_view, &mut self.second_view) {
            to.0 = std::array::from_fn(|k| mix(from.0[k], to.0[k]));
            to.1 = std::array::from_fn(|k| mix(from.1[k], to.1[k]));
            to.2 = mix(from.2, to.2);
        }
        if let (Some(from), Some(to)) = (&prev.broken_screen, &mut self.broken_screen)
            && from.captures == to.captures
            && from.blocks.len() == to.blocks.len()
        {
            let to = Arc::make_mut(to);
            to.opacity = mix(from.opacity, to.opacity);
            for (a, b) in from.blocks.iter().flatten().zip(to.blocks.iter_mut().flatten()) {
                for (v, w) in a.vertices.iter().zip(&mut b.vertices) {
                    w.place = std::array::from_fn(|k| mix(v.place[k], w.place[k]));
                    w.colour = std::array::from_fn(|k| mix(v.colour[k], w.colour[k]));
                }
            }
        }
        if let (Some((_, from)), Some((_, to))) = (&prev.wave, &mut self.wave) {
            let to = Arc::make_mut(to);
            for (a, b) in from.iter().zip(to.iter_mut()) {
                b.colour = std::array::from_fn(|k| mix(a.colour[k], b.colour[k]));
                b.uv = std::array::from_fn(|k| mix(a.uv[k], b.uv[k]));
            }
        }
        if prev.fades.len() == self.fades.len() {
            for ((a, from), (b, to)) in prev.fades.iter().zip(&mut self.fades) {
                if from == to {
                    *b = std::array::from_fn(|k| mix(a[k], b[k]));
                }
            }
        }
    }
}

/// The scene's settings of a step.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneSnapshot {
    /// The event's steps so far (30 a second: the scene's clock).
    pub tick: u64,
    /// The camera's distance to the screen plane (its field of view; 0 until a script sets it) and its roll.
    pub screen_distance: f32,
    /// The half height the lens is built on: tan(fov_y / 2) = this / the screen distance (CamMem::lens_half_height).
    pub lens_half_height: f32,
    pub roll: f32,
    /// The characters' second view: its eye, its focus and how strongly it lies over the picture.
    pub second_view: Option<([f32; 3], [f32; 3], f32)>,
    /// The whole frame's shift (in halves of it, up positive): a scene's own offset, the screen's shakes.
    pub screen_offset: [f32; 2],
    /// The fog as the remaster's fog manager holds it, and the background colour the scripts set (none: the
    /// map's).
    pub fog: aerugo_sim::field::fog::HdFog,
    pub background: Option<[f32; 3]>,
    pub lights: FieldLights,
    /// The characters' light as the remaster's lighting state gives it to their shaders, and the scene
    /// context's glow settings as the loaded map's set-up left them.
    pub chr_light: aerugo_sim::field::chr_light::ShaderLight,
    pub scene_glow: [f32; 4],
    /// The screen's fade passes this step: colour and alpha, and the blend flags.
    pub fades: Vec<([f32; 4], u32)>,
    /// The game's own pause holds the field.
    pub game_paused: bool,
    /// The accumulation: the captures so far (a frame that has not seen this number copies itself to the
    /// history) and this step's blend of the history over the picture (its weight), while it is on.
    pub accumulation_captures: u32,
    pub accumulation_blend: Option<f32>,
    /// The broken screen (while it is drawn) and how often a frame was asked to be kept for it, the radial blur,
    /// the motion blur (its weight and whether this step only keeps its frame).
    pub broken_screen: Option<Arc<aerugo_sim::et::broken_screen::BrokenScreen>>,
    pub broken_captures: u32,
    pub radial_blur: Option<aerugo_sim::et::draw::RadialBlur>,
    /// The characters' cluster is in the scene's second world this frame (PhyreScene +0xfb44 == 0), with the
    /// battle's magic file (MagicFile_GetMagicId; −1 none), which picks the scene's order.
    pub characters_apart: Option<i32>,
    /// The depth is cleared after the post-process (PhyreScene +3).
    pub clears_depth: bool,
    pub motion_blur: Option<(f32, bool)>,
    pub radial_lines: Option<Arc<aerugo_sim::et::radial_lines::RadialLines>>,
    /// The screen wave this frame: the copy the remaster's Distortion takes of the scene (plain, or blended
    /// over its last at a weight) and its grid.
    pub wave: Option<(Option<f32>, Arc<[aerugo_sim::field::wave::GridPoint; 81]>)>,
    /// Map groups not drawn (bit per mesh instance group).
    pub hidden_map_groups: u32,
    /// The scene's map-alpha switch.
    pub map_alpha_fast: bool,
    /// The map's sky instances are not drawn (8001(0)).
    pub sky_off: bool,
    /// What the scripts set in the map's sea (805c / 806b).
    pub sea_waves: aerugo_sim::field::sea_waves::SeaWaves,
    /// The map's colour scale and clut effect.
    pub map_colour: Option<[f32; 3]>,
    pub map_yiq: ([f32; 3], [f32; 3]),
    /// The map a running battle is fought on when it is not the field's (its model and 2D layers).
    pub battle_map: Option<(String, Option<String>)>,
    /// The scene's map id and event number, and the story progress (the save image's u16 at 0xbec).
    /// The film path draws the scene over the film (653960 step 2: 76efc0 and [c40e2c]).
    pub film_scene: bool,
    pub map_id: u32,
    pub event: u32,
    pub progress: u32,
}

impl SceneSnapshot {
    pub fn of(event: &Event) -> SceneSnapshot {
        let st = &event.state;
        SceneSnapshot {
            tick: event.tick,
            screen_distance: st.camera.screen_distance,
            lens_half_height: st.cam.lens_half_height(0),
            roll: st.camera.roll,
            second_view: st.second_view.shown(),
            screen_offset: st.cam.screen_offset(),
            fog: st.globals.hd_scene.shown,
            background: if st.world_undrawn() { Some([0.0; 3]) } else { st.background },
            lights: st.lights,
            chr_light: st.globals.chr_light.shader_values(&st.lights),
            scene_glow: st.globals.chr_light.glow,
            fades: st
                .globals
                .screen
                .passes
                .iter()
                .map(|p| ([p.rgb[0], p.rgb[1], p.rgb[2], p.alpha], p.flags))
                .chain(st.et.fades.iter().copied())
                .collect(),
            game_paused: st.pause.pausing,
            broken_screen: st.et.broken_screen.active.then(|| Arc::new(st.et.broken_screen.clone())),
            broken_captures: st.et.broken_screen.captures,
            radial_blur: Some(st.et.radial_blur).filter(|b| b.on),
            characters_apart: st
                .et
                .characters_apart
                .then(|| st.battle_state.as_ref().and_then(|b| b.magic_file).unwrap_or(-1)),
            clears_depth: st.et.clears_depth,
            radial_lines: st.et.radial_lines.on.then(|| Arc::new(st.et.radial_lines.clone())),
            wave: st.distortion.shown.map(|copy| (copy, Arc::new(st.distortion.grid))),
            motion_blur: st.globals.screen.motion_blur.map(|w| (w, st.globals.screen.motion_blur_skip)),
            accumulation_captures: st.globals.screen.accumulation_captures,
            accumulation_blend: st.globals.screen.accumulation_blend,
            // The scene hides the groups its mask does not show (the mask the map's draw last applied).
            // (No map at all while the field's is out and the battle's own still to come, nor while the world
            // is left out of the picture.)
            hidden_map_groups: if st.map_away() || st.world_undrawn() { !0 } else { !st.map_groups_shown },
            map_alpha_fast: st.chr_globals.map_alpha != 0,
            sky_off: st.sky_off || st.map_away() || st.world_undrawn(),
            sea_waves: st.sea_waves,
            map_colour: st.map_colour,
            map_yiq: st.map_yiq.value(),
            battle_map: st.battle_map.clone(),
            film_scene: aerugo_sim::field::movie_takes_scene(st)
                && st.movie.as_ref().is_some_and(|m| m.scene_over),
            map_id: st.map_id,
            event: u32::from(st.scene.unwrap_or(0)),
            // (Global area 0 is the save image.)
            progress: event.vm.memory.global[0]
                .get(0xbec..0xbee)
                .map_or(0, |b| u32::from(u16::from_le_bytes([b[0], b[1]]))),
        }
    }
}

/// The models the scripts have bound to bodies (shown or not): their archive paths.
fn bound_models(event: &Event) -> Vec<String> {
    let game = event.game;
    event.state.actors.iter().filter(|a| a.model.is_some()).filter_map(|a| a.model_path(game)).collect()
}

/// A shown character of a step.
#[derive(Debug, Clone)]
pub struct BodySnapshot {
    /// Its worker (the body's index: the key of its place in the view and of its shadow).
    pub worker: usize,
    pub path: String,
    pub pos: [f32; 3],
    pub yaw: f32,
    pub draw_offset: [f32; 3],
    /// The character engine's element values (each PS2 joint's: the motion's, the talking jaw's), with the model's
    /// translation scale, and the elements its neck turned or an effect drove, with their matrices under their parents'.
    pub pose: Option<Vec<Option<[f32; 9]>>>,
    pub scale: f32,
    pub turned: Vec<(usize, [f32; 16])>,
    /// The HD model's joints kept at the model's own pose, whatever the elements do (body 0x66 in motion 0x21092:
    /// 832760's end).
    pub joints_at_rest: &'static [usize],
    /// Its shade, colour and alpha (at most 1).
    pub shade: f32,
    pub rgb: [f32; 3],
    pub alpha: f32,
    pub rig: Option<Arc<ChrRig>>,
    /// Its face sprites and its face layer stack.
    pub face: Option<Arc<CharFace>>,
    pub face_layers: Vec<FaceLayer>,
    /// What the shadow manager registers for it when it casts.
    pub caster: Option<CasterSource>,
    /// The remaster's World for it when the character engine gives it one of its own (a body hung on another:
    /// a weapon): used in place of the one from its place and facing.
    pub world: Option<[f32; 16]>,
    /// Its scale in the remaster's World when it has none of its own (the model's size and the body's scale).
    pub size: [f32; 3],
    /// The frame of its cloth (none: its model has none).
    pub cloth: Option<Arc<aerugo_sim::chr::cloth::ClothDraw>>,
    /// The model's parts hidden (Ch_ModelSetHide), by PS2 part.
    pub parts_hidden: Vec<bool>,
    /// The parts' own alphas (none set past the last).
    pub parts_alpha: Vec<f32>,
    /// The parts an effect places itself, with their matrices as [`BodySnapshot::world`]'s.
    pub parts_placed: Vec<(usize, [f32; 16])>,
    /// What it takes from the effects' point lights.
    pub point_light: aerugo_sim::field::point_lights::BodyLight,
    /// Its draw situation (+0x187).
    pub situation: u8,
    /// Its meshes drawn with their HSVPass (an effect's op_chara_hsv_make), and the hsv_scale they take (none:
    /// the materials' own).
    pub hsv_pass: bool,
    pub hsv_scale: Option<[f32; 4]>,
    /// Named mesh parameters an effect wrote this frame (0xd64).
    pub bone_params: Vec<(String, [f32; 4])>,
    /// The effect its materials are swapped for.
    pub surface: Option<aerugo_sim::ppp::Surface>,
}

/// The remaster's World of a body from the character engine's world matrix for it (chr +0x1d0), as
/// Ch_DrawMainForSituation (82fe00) makes it: that matrix times a unit matrix whose diagonal it multiplies by 1000,
/// then 66d810 negates x and y of every column before PhyreScene's setMeshInstanceWorldMatrix. (The model's size
/// over its motion unit and the body's scale are in the engine's matrix: body_world.)
fn engine_world(world: &[f32; 16]) -> [f32; 16] {
    let sized = glam::Mat4::from_cols_array(world) * glam::Mat4::from_scale(glam::Vec3::splat(1000.0));
    flipped(&sized.to_cols_array())
}

/// 66d810: x and y of every column the other way.
fn flipped(m: &[f32; 16]) -> [f32; 16] {
    let flip = glam::Mat4::from_scale(glam::Vec3::new(-1.0, -1.0, 1.0));
    (flip * glam::Mat4::from_cols_array(m)).to_cols_array()
}

/// A model's translation scale.
fn motion_scale(st: &FieldState, model: u16) -> f32 {
    st.model_motion_scales.get(&model).copied().flatten().unwrap_or(0.001)
}

/// A body's element values in the motions' units (rotations in turns, translations over 4096 × the scale).
fn element_pose(
    joints: Option<&(u16, Vec<aerugo_sim::chr::elements::Joint>)>,
    model: u16,
    scale: f32,
) -> Option<Vec<Option<[f32; 9]>>> {
    let (_, joints) = joints.filter(|(m, j)| *m == model && !j.is_empty())?;
    let turn = |r: f32| r / std::f32::consts::TAU;
    let place = |t: f32| t / (4096.0 * scale);
    let values = |j: &aerugo_sim::chr::elements::Joint| {
        let ([rx, ry, rz], [x, y, z], [sx, sy, sz]) = (j.rotation, j.translation, j.scale);
        [turn(rx), turn(ry), turn(rz), place(x), place(y), place(z), sx, sy, sz]
    };
    Some(joints.iter().map(|j| Some(values(j))).collect())
}

/// The HD joints a body holds at its model's own pose.
fn joints_at_rest(st: &FieldState, model: u16) -> &'static [usize] {
    if model == 0x66 && st.chr_globals.hd_joints_at_rest != 0 { &[0x6b, 0x6c] } else { &[] }
}

/// The elements a body's neck turned or an effect drove this frame, with their matrices under their parents'.
fn turned(
    st: &FieldState,
    model: u16,
    frame: Option<&aerugo_sim::field::ChrFrame>,
) -> Vec<(usize, [f32; 16])> {
    let (Some(frame), Some(rig)) = (frame, st.model_rigs.get(&model).and_then(Option::as_deref)) else {
        return Vec::new();
    };
    let m = |i: usize| frame.elems.get(i).map(glam::Mat4::from_cols_array);
    let one = |e: usize| {
        let own = m(e)?;
        let parent = rig.bones.get(e)?.parent.and_then(m).unwrap_or(glam::Mat4::IDENTITY);
        (parent.determinant() != 0.0).then(|| (e, (parent.inverse() * own).to_cols_array()))
    };
    frame.neck.into_iter().chain(frame.driven.iter().copied()).filter_map(one).collect()
}

/// The scale of a body the engine has no frame for yet (drawn from its place and facing): the engine's model scale
/// (size over motion unit times 0.01, as body_world makes it) times the body's scale (+0x5c / +0x60 / +0x64),
/// times 1000 (see [`engine_world`]).
fn body_size(ch: Option<&aerugo_sim::chr::Chr>, optpos: Option<&aerugo_sim::field::OptPos>) -> [f32; 3] {
    let (size, unit) = optpos.map_or((1.0, 1.0), |o| (o.size, o.motion_unit));
    let s = ((f64::from(size) / f64::from(unit)) * 0.01) as f32;
    let k = ch.map_or([1.0; 3], |c| [c.f32(0x5c), c.f32(0x60), c.f32(0x64)]);
    k.map(|v| (f64::from(s) * f64::from(v) / 0.001) as f32)
}

/// A body's vertex colours (0xcc8) by the names its shader gives them.
fn vertex_colour_params(v: aerugo_sim::ppp::party_skills::VertexColours) -> Vec<(String, [f32; 4])> {
    [
        ("VertexColorOrigin", v.origin),
        ("VertexColorModify", v.modify),
        ("VertexColorHeightNow", [v.now, 0.0, 0.0, 0.0]),
        ("VertexColorHeightGradient", [v.gradient, 0.0, 0.0, 0.0]),
    ]
    .map(|(name, value)| (name.to_string(), value))
    .to_vec()
}

/// The shown characters of a step.
#[derive(Debug, Clone, Default)]
pub struct BodiesSnapshot {
    pub actors: Vec<BodySnapshot>,
    /// The bodies in use that are hidden, as the scene was last handed them: 82ed50 gives a hidden body's render
    /// instance nothing but its hiding (63c390), so what an effect's draw event shows it with (processVFXDrawEvent
    /// 666e40, kinds 4 and 5) is its last shown pose, colours and lights.
    pub hidden: Vec<BodySnapshot>,
}

impl BodiesSnapshot {
    pub fn of(event: &Event) -> BodiesSnapshot {
        let st = &event.state;
        let mut actors: Vec<BodySnapshot> = Vec::new();
        let mut hidden = Vec::new();
        for (w, a) in st.actors.iter().enumerate() {
            let body = st.chrs.get(w).and_then(Option::as_ref);
            if body.is_some_and(|ch| !aerugo_sim::chr::drawn(ch)) {
                continue;
            }
            let value = |at| body.map_or(1.0, |ch| ch.f32(at));
            let rgb = aerugo_sim::chr::SHADE_COLOUR.map(value);
            let alpha = value(aerugo_sim::chr::TRANSPARENCY).min(1.0);
            let (Some(id), Some(path)) = (a.model, a.model_path(event.game)) else { continue };
            let caster = st.chrs.get(w).and_then(Option::as_ref).and_then(|ch| {
                let root = st.chr_frames.get(w).and_then(Option::as_ref).map(|f| &f.world);
                caster_source(ch, root, st.map_id, w, id, path.as_str(), a.shade.value)
            });
            // A body hung on another (a ball in a hand) takes the character engine's world matrix.
            let hung =
                st.chrs.get(w).and_then(Option::as_ref).is_some_and(|c| c.u32(aerugo_sim::chr::PARENT) != 0);
            let world = match (hung, st.chr_frames.get(w).and_then(Option::as_ref)) {
                (true, Some(f)) => Some(engine_world(&f.world)),
                (true, None) => continue,
                // Every other body as Ch_DrawMainForSituation draws it: from its world matrix (its place, facing,
                // tilt, model size and scale; an effect's origin matrix when Ch_SetOrgMatrix gave one).
                (false, Some(f)) => Some(engine_world(&f.world)),
                (false, None) => None,
            };
            // What the body holds (weapons): at rest on its element.
            for (k, held) in st.attachments.get(w).into_iter().flatten().enumerate() {
                let Some(held) = held.as_ref().filter(|h| !h.hidden) else { continue };
                let (Some(world), Some(path)) =
                    (st.attachment_world(w, k), aerugo_sim::field::model_path(event.game, held.model))
                else {
                    continue;
                };
                actors.push(BodySnapshot {
                    worker: HELD_BODIES + w * 2 + k,
                    pos: a.pos,
                    yaw: a.yaw,
                    draw_offset: [0.0; 3],
                    pose: None,
                    turned: Vec::new(),
                    joints_at_rest: &[],
                    scale: st.model_motion_scales.get(&held.model).copied().flatten().unwrap_or(0.001),
                    shade: a.shade.value,
                    rgb,
                    alpha: alpha * held.parts_alpha.unwrap_or(1.0),
                    rig: st.model_rigs.get(&held.model).cloned().flatten(),
                    face: None,
                    face_layers: Vec::new(),
                    caster: None,
                    world: Some(engine_world(&world)),
                    size: [1.0; 3],
                    cloth: held.cloth_draw.clone(),
                    parts_hidden: held.parts_hidden.clone(),
                    parts_alpha: Vec::new(),
                    parts_placed: Vec::new(),
                    point_light: st.point_lit.get(w).copied().unwrap_or_default(),
                    situation: 0,
                    hsv_pass: false,
                    hsv_scale: None,
                    bone_params: Vec::new(),
                    surface: None,
                    path,
                });
            }
            actors.push(BodySnapshot {
                worker: w,
                pos: a.pos,
                yaw: a.yaw,
                draw_offset: a.draw_offset,
                pose: element_pose(st.chr_joints.get(w).and_then(Option::as_ref), id, motion_scale(st, id))
                    .or_else(|| a.player.as_ref().map(|p| p.pose())),
                scale: motion_scale(st, id),
                turned: turned(st, id, st.chr_frames.get(w).and_then(Option::as_ref)),
                joints_at_rest: joints_at_rest(st, id),
                shade: a.shade.value,
                rgb,
                alpha,
                rig: st.model_rigs.get(&id).cloned().flatten(),
                face: st.model_faces.get(&id).and_then(|f| f.1.clone()),
                face_layers: a.face_layers.clone(),
                caster,
                world,
                size: body_size(
                    st.chrs.get(w).and_then(Option::as_ref),
                    st.model_optpos.get(&id).and_then(Option::as_deref),
                ),
                cloth: st.cloth_draws.get(w).cloned().flatten(),
                parts_hidden: a.parts_hidden.clone(),
                parts_alpha: a
                    .parts_alpha
                    .map_or_else(Vec::new, |part| vec![part; st.model_parts.get(&id).copied().unwrap_or(0)]),
                parts_placed: Vec::new(),
                point_light: st.point_lit.get(w).copied().unwrap_or_default(),
                situation: st.chrs.get(w).and_then(Option::as_ref).map_or(0, |ch| ch.u8(0x187)),
                hsv_pass: a.hsv_pass,
                hsv_scale: a.hsv_scale,
                bone_params: a.bone_params.clone(),
                surface: a.surface.clone(),
                path,
            });
            if a.drawn_by_effects {
                hidden.extend(actors.pop());
            }
        }
        BodiesSnapshot { actors, hidden }
    }

    /// The bodies of a running battle: its records' character objects in use with no hide bit (+0x180: the
    /// battle's, the effects'), a full record's once it is shown (+0x38). Each stands at its place and facing
    /// with its motion's pose; a body hung on another (a weapon in a hand) takes the character engine's world
    /// matrix for it. Their keys follow the field's workers. (The draw's own test of the hide bits is not
    /// traced: the bits are what Ch_SetHideBattle and Ch_SetHideEffect set.)
    pub fn of_battle(event: &Event, battle: &aerugo_sim::battle::Battle) -> BodiesSnapshot {
        use aerugo_sim::battle::records::FULL_SLOTS;
        let st = &event.state;
        let (mut actors, mut hidden) = (Vec::new(), Vec::new());
        for (slot, body) in battle.bodies.slots.iter().enumerate() {
            let Some(body) = body else { continue };
            let ch = &body.chr;
            // (The record's shown byte, +0x38: the read processes set it; the scripts' hide natives clear it. A body of
            // alpha 0 is hidden: 82ed50.)
            if ch.u8(2) == 0
                || !aerugo_sim::chr::drawn(ch)
                || (slot < FULL_SLOTS && battle.records.get(slot)[0x38] == 0)
            {
                continue;
            }
            let hung = ch.u32(aerugo_sim::chr::PARENT) != 0;
            let world = match (&body.frame, hung) {
                (Some(frame), _) => Some(engine_world(&frame.world)),
                (None, true) => continue,
                (None, false) => None,
            };
            let id = body.model;
            let Some(path) = aerugo_sim::field::model_path(event.game, id) else { continue };
            let shade = ch.f32(0x360) * ch.f32(0x36c);
            let root = body.frame.as_ref().map(|f| &f.world);
            let caster = caster_source(ch, root, st.map_id, BATTLE_BODIES + slot, id, &path, shade);
            actors.push(BodySnapshot {
                worker: BATTLE_BODIES + slot,
                pos: ch.pos(),
                yaw: ch.f32(0x158),
                draw_offset: [0.0; 3],
                pose: element_pose(body.joints.as_ref(), id, motion_scale(st, id))
                    .or_else(|| Some(body.player.pose())),
                scale: motion_scale(st, id),
                turned: turned(st, id, body.frame.as_ref()),
                joints_at_rest: joints_at_rest(st, id),
                shade,
                rgb: [(0xbc, 0x330), (0xc0, 0x33c), (0xc4, 0x348)]
                    .map(|(own, set)| ch.f32(own) * ch.f32(set)),
                alpha: ch.f32(aerugo_sim::chr::TRANSPARENCY).min(1.0),
                rig: st.model_rigs.get(&id).cloned().flatten(),
                face: st.model_faces.get(&id).and_then(|f| f.1.clone()),
                face_layers: body.face_layers.clone(),
                caster,
                world,
                size: body_size(Some(ch), body.data.optpos.as_deref()),
                cloth: body.cloth_draw.clone(),
                parts_hidden: body.part_hidden.clone(),
                parts_alpha: body.part_alpha.iter().map(|a| a.unwrap_or(1.0)).collect(),
                parts_placed: body.placed_parts.iter().map(|(k, m)| (*k, flipped(m))).collect(),
                point_light: body.point_light,
                situation: ch.u8(0x187),
                hsv_pass: body.hsv_pass,
                hsv_scale: body.hsv_scale,
                bone_params: (body.bone_params.iter().cloned())
                    .chain(body.vertex_colours.map_or_else(Vec::new, vertex_colour_params))
                    .collect(),
                surface: body.surface.clone(),
                path,
            });
            if body.by_effects {
                hidden.extend(actors.pop());
            }
        }
        BodiesSnapshot { actors, hidden }
    }

    /// The bodies handed over the step before (`before`) and not shown in this one that are still in use with the
    /// same model: kept as they were last handed.
    fn keep_hidden(
        &mut self,
        before: &BodiesSnapshot,
        event: &Event,
        battle: Option<&aerugo_sim::battle::Battle>,
    ) {
        let in_use = |a: &BodySnapshot| match battle {
            Some(b) => a
                .worker
                .checked_sub(BATTLE_BODIES)
                .and_then(|slot| b.bodies.slots.get(slot)?.as_ref())
                .filter(|body| body.chr.u8(2) != 0)
                .and_then(|body| aerugo_sim::field::model_path(event.game, body.model))
                .is_some_and(|path| path == a.path),
            // (What a worker's body holds is hidden with it, and no effect names it.)
            None => event
                .state
                .actors
                .get(a.worker)
                .filter(|actor| actor.model.is_some())
                .and_then(|actor| actor.model_path(event.game))
                .is_some_and(|path| path == a.path),
        };
        for a in before.actors.iter().chain(&before.hidden) {
            let known = self.actors.iter().chain(&self.hidden).any(|shown| shown.worker == a.worker);
            if !known && in_use(a) {
                self.hidden.push(BodySnapshot { caster: None, ..a.clone() });
            }
        }
    }
}

/// The first key of what the field's bodies hold (two a worker).
pub const HELD_BODIES: usize = 0x2_0000;

/// The first body key of a battle's records (above every field worker).
pub const BATTLE_BODIES: usize = aerugo_sim::battle::bodies::BODY_KEYS;

/// Ids that never cast a shadow.
const NO_SHADOW: [u16; 9] = [0x106a, 0x106d, 0x1077, 0x1088, 0x1083, 0x1089, 0x108c, 0x109f, 0x3016];

/// A character's shadow-manager values when it casts this frame: in use and shown, not in
/// motion modes 2 or 3, its shadow type (+0x183, after the hand-off's per-model rules for this map) 1 or 3,
/// and not one of the ids that never cast. The scale is the root's second column's length × 1000.
fn caster_source(
    ch: &aerugo_sim::chr::Chr,
    root: Option<&[f32; 16]>,
    map: u32,
    key: usize,
    id: u16,
    path: &str,
    shade: f32,
) -> Option<CasterSource> {
    // (The hand-off notes as shown each frame a body in use with no hide bit, not held back by its flags and not
    // wholly transparent.)
    let shown = aerugo_sim::chr::drawn(ch) && ch.u32(0x198) & 0x20 == 0 && ch.u32(0x194) & 0x2000 == 0;
    if ch.u8(2) == 0 || !shown || matches!(ch.u8(0x186), 2 | 3) || NO_SHADOW.contains(&id) {
        return None;
    }
    let mut kind = ch.u8(0x183);
    let model = ch.u16(0);
    if matches!(model, 0x5009 | 0x500a | 0x501d | 0x5034 | 0x5055 | 0x5056)
        || (model == 0x5033 && map != 0x200f)
        || (model == 0x4029 && map != 0xfc1 && map != 0x1c36)
    {
        kind = 1;
    }
    if kind != 1 && kind != 3 {
        return None;
    }
    let root = root?;
    let scale = (((f64::from(root[4]) * f64::from(root[4]) + f64::from(root[5]) * f64::from(root[5]))
        + f64::from(root[6]) * f64::from(root[6]))
    .sqrt()
        * 1000.0) as f32;
    let name = path.rsplit('/').next()?.split('.').next()?.to_owned();
    Some(CasterSource {
        key,
        name,
        id,
        scale,
        ground: ch.f32(0x16c),
        shade,
        facing: ch.f32(0x158),
        slope: [ch.f32(0x7c), ch.f32(0x80), ch.f32(0x84)],
        lift: ch.f32(0x17c),
        // (Flag 0x80: not carried by the walk mesh; +0x824: its triangle; the game's heights go down.)
        stands: ch.u32(0x194) & 0x80 == 0 && ch.u16(0x824) != 0xffff && ch.f32(0x16c) - ch.f32(0x10) < 2.0,
    })
}

/// What the field shows at one tick: each actor's position and heading, and the camera.
#[derive(Debug, Clone, Default)]
pub struct View {
    pub actors: Vec<([f32; 3], f32)>,
    pub eye: Option<[f32; 3]>,
    pub focus: Option<[f32; 3]>,
}

/// Moves longer than these in one tick are jumps (teleports, camera cuts) and are not blended.
const ACTOR_JUMP: f32 = 30.0;
const CAMERA_JUMP: f32 = 60.0;
/// A camera that turns more than this (radians) in one tick has cut, unless it swings: it turned nearly as much the tick
/// before (a camera close to what it goes round), and no more than the second.
const CAMERA_TURN: f32 = 0.26;
const CAMERA_SWING: f32 = 0.7;

/// A joint's values (rotation in turns, translation, scale) between two, the rotation the short way round.
fn blend_joint(a: [f32; 9], b: [f32; 9], t: f32) -> [f32; 9] {
    use glam::{EulerRot, Quat};
    use std::f32::consts::TAU;
    // (The joints turn Rz · Ry · Rx.)
    let turn = |v: [f32; 9]| Quat::from_euler(EulerRot::ZYX, v[2] * TAU, v[1] * TAU, v[0] * TAU);
    let mut out: [f32; 9] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
    if a[..3] != b[..3] {
        let (z, y, x) = turn(a).slerp(turn(b), t).to_euler(EulerRot::ZYX);
        out[..3].copy_from_slice(&[x / TAU, y / TAU, z / TAU]);
    }
    out
}

fn blend_matrix(a: &[f32; 16], b: &[f32; 16], t: f32) -> [f32; 16] {
    let m = glam::Mat4::from_cols_array;
    crate::blend::matrix(&m(a), &m(b), t, std::f32::consts::PI).to_cols_array()
}

impl BodySnapshot {
    /// This body drawn `t` of the way from where it was a step ago.
    fn blend_from(&mut self, prev: &BodySnapshot, t: f32) {
        let far = (0..3).map(|k| (self.pos[k] - prev.pos[k]).powi(2)).sum::<f32>().sqrt();
        if self.path != prev.path || far > ACTOR_JUMP {
            return;
        }
        let mix = |a: f32, b: f32| a + (b - a) * t;
        for k in 0..3 {
            self.pos[k] = mix(prev.pos[k], self.pos[k]);
            self.draw_offset[k] = mix(prev.draw_offset[k], self.draw_offset[k]);
            self.rgb[k] = mix(prev.rgb[k], self.rgb[k]);
        }
        self.yaw = prev.yaw + aerugo_script::natives::wrap_angle(self.yaw - prev.yaw) * t;
        self.shade = mix(prev.shade, self.shade);
        self.alpha = mix(prev.alpha, self.alpha);
        if let (Some(a), Some(b)) = (prev.hsv_scale, self.hsv_scale.as_mut()) {
            *b = std::array::from_fn(|k| mix(a[k], b[k]));
        }
        if let (Some(a), Some(b)) = (&prev.pose, &mut self.pose)
            && a.len() == b.len()
        {
            for (a, b) in a.iter().zip(b) {
                if let (Some(a), Some(b)) = (a, b) {
                    *b = blend_joint(*a, *b, t);
                }
            }
        }
        for (e, b) in &mut self.turned {
            if let Some((_, a)) = prev.turned.iter().find(|(p, _)| p == e) {
                *b = blend_matrix(a, b, t);
            }
        }
        if let (Some(a), Some(b)) = (&prev.world, &mut self.world) {
            *b = blend_matrix(a, b, t);
        }
        for (k, b) in &mut self.parts_placed {
            if let Some((_, a)) = prev.parts_placed.iter().find(|(p, _)| p == k) {
                *b = blend_matrix(a, b, t);
            }
        }
        if let (Some(a), Some(b)) = (&prev.cloth, &mut self.cloth)
            && a.segments.len() == b.segments.len()
        {
            let b = Arc::make_mut(b);
            for (a, b) in a.parts.iter().zip(&mut b.parts) {
                if let (Some(a), Some(b)) = (a, b) {
                    *b = blend_matrix(a, b, t);
                }
            }
            for (a, b) in a.segments.iter().zip(&mut b.segments) {
                for (a, b) in a.3.iter().zip(&mut b.3) {
                    // (A vertex at nothing is not on the cloth.)
                    if *a != [0.0; 3] && *b != [0.0; 3] {
                        *b = std::array::from_fn(|k| mix(a[k], b[k]));
                    }
                }
            }
        }
    }
}

impl BodiesSnapshot {
    /// These bodies drawn `t` of the way from where they were a step ago.
    pub fn blended_from(&self, prev: &BodiesSnapshot, t: f32) -> BodiesSnapshot {
        let before: std::collections::HashMap<usize, &BodySnapshot> =
            prev.actors.iter().map(|a| (a.worker, a)).collect();
        let mut out = self.clone();
        for a in &mut out.actors {
            if let Some(p) = before.get(&a.worker) {
                a.blend_from(p, t);
            }
        }
        out
    }
}

impl View {
    pub fn of(st: &FieldState) -> View {
        View {
            actors: st.actors.iter().map(|a| (a.pos, a.yaw)).collect(),
            eye: st.camera.position,
            focus: st.camera.focus,
        }
    }

    /// How far the camera turned from `prev` (radians), and how far it went.
    pub fn camera_from(&self, prev: &View) -> Option<(f32, f32)> {
        let v = glam::Vec3::from;
        let (e0, f0, e1, f1) = (v(prev.eye?), v(prev.focus?), v(self.eye?), v(self.focus?));
        Some(((f0 - e0).angle_between(f1 - e1), (e1 - e0).length()))
    }

    /// Whether the camera cut between the two views (it jumped, or turned faster than a pan does); `before`: how far it
    /// turned the tick before.
    pub fn cut_from(&self, prev: &View, before: f32) -> bool {
        let Some((turned, went)) = self.camera_from(prev) else { return false };
        let swings = turned <= CAMERA_SWING && turned <= before * 1.5 + 0.02;
        went > CAMERA_JUMP || turned > CAMERA_TURN && !swings
    }

    /// This view drawn `alpha` of the way from `prev` (1: as it is).
    pub fn blended_from(mut self, prev: Option<&View>, alpha: f32) -> View {
        let Some(prev) = prev.filter(|_| alpha < 1.0) else { return self };
        let mix = |a: [f32; 3], b: [f32; 3], jump: f32| {
            let d = (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f32>().sqrt();
            if d > jump { b } else { std::array::from_fn(|k| a[k] + (b[k] - a[k]) * alpha) }
        };
        for (cur, old) in self.actors.iter_mut().zip(&prev.actors) {
            let turn = aerugo_script::natives::wrap_angle(cur.1 - old.1);
            *cur = (mix(old.0, cur.0, ACTOR_JUMP), old.1 + turn * alpha);
        }
        if let (Some(a), Some(b)) = (prev.eye, self.eye) {
            self.eye = Some(mix(a, b, CAMERA_JUMP));
        }
        if let (Some(a), Some(b)) = (prev.focus, self.focus) {
            self.focus = Some(mix(a, b, CAMERA_JUMP));
        }
        self
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;

    #[test]
    fn views_blend_but_not_across_jumps() {
        let prev = View { actors: vec![([0.0; 3], 0.0), ([0.0; 3], 0.0)], eye: Some([0.0; 3]), focus: None };
        let cur = View {
            actors: vec![([2.0, 0.0, 0.0], 1.0), ([100.0, 0.0, 0.0], 0.0)],
            eye: Some([10.0, 0.0, 0.0]),
            focus: None,
        };
        let v = cur.blended_from(Some(&prev), 0.25);
        assert_eq!(v.actors[0], ([0.5, 0.0, 0.0], 0.25));
        assert_eq!(v.actors[1].0, [100.0, 0.0, 0.0]);
        assert_eq!(v.eye, Some([2.5, 0.0, 0.0]));
    }

    /// A camera close to a player it goes round turns fast, a little more each tick: that is no cut; the same turn out of
    /// nothing is one.
    #[test]
    fn a_swing_is_no_cut() {
        let at = |turn: f32| View {
            actors: Vec::new(),
            eye: Some([0.0; 3]),
            focus: Some([15.0 * turn.cos(), 0.0, 15.0 * turn.sin()]),
        };
        assert!(!at(0.287).cut_from(&at(0.0), 0.243));
        assert!(at(0.287).cut_from(&at(0.0), 0.01));
        assert!(at(0.9).cut_from(&at(0.0), 0.8));
        assert!(!at(0.2).cut_from(&at(0.0), 0.0));
    }
}

/// What the game screen's windows read of the game's state besides the draw: the menu the scripts opened, the
/// battle that runs (for the window standing in for the battle screen) and the movie the scripts want.
#[derive(Debug, Clone, Default)]
pub struct HostView {
    pub open_menu: Option<u32>,
    pub battle: Option<BattleView>,
    /// The movie the scripts play now (its archive path).
    pub movie: Option<String>,
    /// The levels of the pad's motors.
    pub vibration: [u8; 2],
}

/// A running battle as the host shows it.
#[derive(Debug, Clone)]
pub struct BattleView {
    pub battle: aerugo_sim::encounter::Battle,
    /// The battle's state is set up (the host sets it up when it is not).
    pub set_up: bool,
    pub name: String,
    pub roster: Vec<aerugo_sim::battle::Combatant>,
    /// The character waiting for a command, and its menus (the command lists; what a scripted run picks from).
    pub waiting: Option<u8>,
    pub menus: Vec<(&'static str, Vec<aerugo_sim::battle::MenuEntry>)>,
    /// The overdrive input window, when one is up.
    pub limit_window: Option<aerugo_sim::battle::limit_windows::Window>,
    pub finished: Option<u8>,
}

impl HostView {
    pub fn of(event: &Event) -> HostView {
        let battle = event.running_battle().map(|b| {
            let waiting = event.battle_awaits_command();
            BattleView {
                battle: b,
                set_up: event.battle_state().is_some()
                    || event.state.around_battle.read != aerugo_sim::field::battle_tasks::Read::Ready,
                name: event.battle_name(&b),
                roster: event.battle_roster(),
                waiting,
                menus: waiting.map(|slot| event.battle_menus(usize::from(slot))).unwrap_or_default(),
                limit_window: event.battle_limit_window().cloned(),
                finished: event.battle_finished(),
            }
        });
        HostView {
            open_menu: event.open_menu(),
            vibration: if event.state.vibration.off == 0 { event.state.vibration.levels } else { [0; 2] },
            battle,
            movie: event.state.movie.as_ref().filter(|m| m.playing).and_then(|m| m.path.clone()),
        }
    }
}

/// What the game screen's windows ask of the game between its steps. (Applied at once today; the same
/// commands go to the game's thread once it has one.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimCommand {
    /// The menu the scripts wait on is closed.
    CloseMenu,
    /// The running battle's state is set up (its files read).
    SetUpBattle,
    /// A command for the character that awaits one: the command ids, the targets (bit per slot) and the gil.
    BattleCommand { command: [u16; 2], targets: u32, gil: i32 },
    /// The battle ends (its spoils, the return to the field).
    FinishBattle,
    /// The movie that plays is skipped.
    SkipMovie,
}

impl SimCommand {
    /// Apply the command to the event (`vfs`: the archive, which a battle's set-up reads). A finished battle
    /// answers whether it asked for the game over.
    pub fn apply(self, event: &mut Event, vfs: Option<&aerugo_vfs::Vfs>) -> bool {
        match self {
            SimCommand::CloseMenu => event.close_menu(),
            SimCommand::SetUpBattle => match vfs.map(|v| event.set_up_battle(v)) {
                Some(Ok(())) => {}
                Some(Err(e)) => log::error!("GAP: battle set-up failed: {e}"),
                None => log::error!("GAP: battle set-up asked for without the archive"),
            },
            SimCommand::BattleCommand { command, targets, gil } => {
                event.battle_command_with_gil(command, targets, gil);
            }
            SimCommand::FinishBattle => {
                event.finish_battle();
                return event.take_game_over();
            }
            SimCommand::SkipMovie => event.skip_movie(),
        }
        false
    }
}
