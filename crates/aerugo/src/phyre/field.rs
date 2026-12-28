//! A field frame as the remaster draws it with its own shaders: the map and the characters into an
//! multisampled colour target and a second target (the normals the ambient occlusion reads), then resolved.
//!
//! Map instances: World = 10 × the instance's node world (graphicObjectSetRotation 66db00, the float at b92318). Characters:
//! World = translation to the position (in the remaster's space) × a turn of yaw − 90° about Y × diag(1, −1, −1)
//! (traced), the lit character effect's shader with three lights, `BoneTransforms` = World × the skin palette,
//! the field light set's three lights (directions towards the light, in the remaster's space) and the character
//! light constants. The scene's worlds draw in the original's order (PhyreScene's 64fbb0: the map's opaque
//! pass, the main world's, then their see-through passes), each world's instances by the files' draw order
//! key and their depth ([`super::order`]).

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use aerugo_formats::skeleton::Skeleton;
use aerugo_gfx::Renderer;
use aerugo_gfx::game::{BufferHandle, GameFrame, GameOp, ImageRef, TargetDesc, TargetHandle, TargetRef};
use aerugo_vfs::Vfs;
use glam::{Mat4, Vec3};

use super::Programs;
use super::Value;
use super::model::{GameModel, Overrides, Values, object_values, segment_draws};
use super::scene::{SceneConstants, to_hd};
use aerugo_formats::mesh::SamplerState;
use aerugo_sim::field::face::{self, CharFace, FaceLayer};

/// The remaster's World for a character standing at `pos` (game space) facing `yaw`.
pub fn character_world(pos: [f32; 3], yaw: f32) -> Mat4 {
    Mat4::from_translation(to_hd(Vec3::from(pos)))
        * Mat4::from_rotation_y(yaw - std::f32::consts::FRAC_PI_2)
        * Mat4::from_scale(Vec3::new(1.0, -1.0, -1.0))
}

/// Each mesh instance's World from the model's part matrices, as the character engine hands them to the
/// remaster every frame: all instances take World when every part is skinned; otherwise each part's matrix
/// goes to the instances with a segment of that part, or to the instance numbered like the part when none has
/// one (later parts win). None: the instance is not placed by a part.
pub fn instance_worlds(
    meshes: &[aerugo_formats::mesh::Mesh],
    parts: &[Mat4],
    all_skinned: bool,
    world: Mat4,
) -> Vec<Option<Mat4>> {
    if parts.is_empty() {
        return vec![None; meshes.len()];
    }
    if all_skinned {
        return vec![Some(world); meshes.len()];
    }
    let mut out = vec![None; meshes.len()];
    for (k, m) in parts.iter().enumerate() {
        let mut hit = false;
        for (i, mesh) in meshes.iter().enumerate() {
            if mesh.segments.iter().any(|s| s.part == k as i32) {
                out[i] = Some(*m);
                hit = true;
            }
        }
        if !hit && let Some(slot) = out.get_mut(k) {
            *slot = Some(*m);
        }
    }
    out
}

/// One character to draw.
pub struct ActorDraw<'a> {
    pub path: &'a str,
    pub world: Mat4,
    /// The model's part matrices (World for a skinned part, World × its bone for a rigid one), and whether every
    /// part is skinned; empty when the model's PS2 parts are not known (each instance then takes World × its own
    /// node matrix).
    pub parts: Vec<Mat4>,
    pub all_skinned: bool,
    /// Local joint matrices for a mesh's skeleton (mesh index, skeleton) this frame.
    pub pose: &'a dyn Fn(usize, &Skeleton) -> Vec<[f32; 16]>,
    /// MaterialColour (colour × shade factor, alpha).
    pub material: [f32; 4],
    /// CharacterShadeColor.
    pub shade: [f32; 3],
    /// The character's face sprites and its face layer stack.
    pub face: Option<&'a CharFace>,
    pub face_layers: &'a [FaceLayer],
    /// What the shadow manager registers for this character when it casts this frame.
    pub caster: Option<CasterSource>,
    /// The frame of the character's cloth (none: its model has none).
    pub cloth: Option<&'a aerugo_sim::chr::cloth::ClothDraw>,
    /// What the character takes from the effects' point lights.
    pub point_light: aerugo_sim::field::point_lights::BodyLight,
    /// The model's parts hidden (Ch_ModelSetHide), by PS2 part: their segments are not drawn.
    pub parts_hidden: &'a [bool],
    /// The parts' own alphas, where below 1.
    pub parts_alpha: &'a [f32],
    /// Its meshes drawn with their HSVPass in the transparent stage (64faa0: UseVFXOptimizedTrans(mesh,
    /// "Transparent", "HSVPass"); a fade's FakeTransparent does not replace it, 651400), and their hsv_scale
    /// (none: the materials' own).
    pub hsv_pass: bool,
    pub hsv_scale: Option<[f32; 4]>,
    /// Named mesh parameters an effect wrote (0xd64).
    pub bone_params: &'a [(String, [f32; 4])],
    /// The effect its materials are swapped for (0xd5c).
    pub surface: Option<&'a aerugo_sim::ppp::Surface>,
    /// Its key among the frame's bodies (what an effect's specular slot or copy names; none: none can name it).
    pub body: Option<usize>,
    /// A hidden body, here for the effects' draws that name it: nothing else of it is drawn.
    pub only_effects: bool,
    /// Its draw situation (its render instance's +0x15).
    pub situation: u8,
}

/// The ops of one copy of a body (VFX draw event 5), by pass: processVFXDrawEvent_DrawChr 6673b0 draws all the
/// body's instances in pass Opaque, then all in Transparent, then all in postTransparent.
#[derive(Default)]
struct CopyOps([Vec<GameOp>; 3]);

/// A casting character's values for the shadow manager: its body (the grid key), model name and id, the
/// length of its root's second column × 1000, its ground height and its shade.
#[derive(Debug, Clone)]
pub struct CasterSource {
    pub key: usize,
    pub name: String,
    pub id: u16,
    pub scale: f32,
    pub ground: f32,
    pub shade: f32,
    /// For its ground quad (82e3e0): its facing (chr +0x158), the ground's slope vector under it (+0x7c) and
    /// how far over the ground the quad lies (+0x17c).
    pub facing: f32,
    pub slope: [f32; 3],
    pub lift: f32,
    /// It is on the ground: the walk mesh carries it, and it is no higher than that.
    pub stands: bool,
}

/// What a scene world's two passes take: per mesh instance, in the order the instances come, its place in the
/// pass's list ([`super::order::Entry`]) with its draws.
#[derive(Default)]
struct WorldLists {
    opaque: Vec<super::order::Entry<Vec<GameOp>>>,
    see_through: Vec<super::order::Entry<Vec<GameOp>>>,
    /// The water's passes: postOpaque (into its mask) and postTransparent.
    post_opaque: Vec<super::order::Entry<Vec<GameOp>>>,
    post_see_through: Vec<super::order::Entry<Vec<GameOp>>>,
}

impl WorldLists {
    /// An instance's draws of the opaque pass and of the see-through pass. A world's draw goes by the bounds
    /// objects: an instance no bounds names is never drawn (reported).
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        view: Mat4,
        world: Mat4,
        source: &aerugo_formats::mesh::Mesh,
        bounds: ([f32; 3], [f32; 3]),
        first: bool,
        opaque: Vec<GameOp>,
        see_through: Vec<GameOp>,
        reported: &mut std::collections::HashSet<String>,
        path: &str,
    ) {
        if source.bounds.is_none() {
            if reported.insert(format!("no bounds {path} {}", source.name)) {
                log::error!(
                    "render: instance {:?} of {path} has no bounds object: the scene never draws it",
                    source.name
                );
            }
            return;
        }
        let entry = |see_through: bool, item: Vec<GameOp>| super::order::Entry {
            first,
            order: source.render_order,
            depth: super::order::depth(view, world, bounds.0, bounds.1, see_through),
            item,
        };
        if !opaque.is_empty() {
            self.opaque.push(entry(false, opaque));
        }
        if !see_through.is_empty() {
            self.see_through.push(entry(true, see_through));
        }
    }

    /// An instance's draws of the passes postOpaque and postTransparent (an instance with bounds).
    fn add_post(
        &mut self,
        view: Mat4,
        world: Mat4,
        source: &aerugo_formats::mesh::Mesh,
        bounds: ([f32; 3], [f32; 3]),
        first: bool,
        opaque: Vec<GameOp>,
        see_through: Vec<GameOp>,
    ) {
        if source.bounds.is_none() {
            return;
        }
        let entry = |see_through: bool, item: Vec<GameOp>| super::order::Entry {
            first,
            order: source.render_order,
            depth: super::order::depth(view, world, bounds.0, bounds.1, see_through),
            item,
        };
        if !opaque.is_empty() {
            self.post_opaque.push(entry(false, opaque));
        }
        if !see_through.is_empty() {
            self.post_see_through.push(entry(true, see_through));
        }
    }
}

impl WorldLists {
    fn lists(&mut self) -> [&mut Vec<super::order::Entry<Vec<GameOp>>>; 4] {
        [&mut self.opaque, &mut self.see_through, &mut self.post_opaque, &mut self.post_see_through]
    }

    fn lengths(&mut self) -> [usize; 4] {
        self.lists().map(|l| l.len())
    }

    /// The depths of what came after `from` as the depth bias table has them (9f2250): × the scale, + the offset.
    fn bias(&mut self, from: [usize; 4], (scale, offset): (f32, f32)) {
        for (list, from) in self.lists().into_iter().zip(from) {
            for e in &mut list[from..] {
                e.depth = e.depth * scale + offset;
            }
        }
    }
}

/// DepthBiasHooks::onCharacterInstantiated (6e4100): how a character's mesh instance `n` is sorted: all of them on map
/// 0x189, and the first four of m121 and m281 (Spherimorph's and the other's see-through shells).
fn depth_bias(map: u32, path: &str, n: usize) -> Option<(f32, f32)> {
    let is = |name: &str| path.contains(&format!("/{name}/"));
    match map {
        0x189 => Some((1.0, 800.0)),
        0x278 => is("m121").then(|| [800.0, 804.0, 808.0, 812.0].get(n).map(|&o| (0.0, o))).flatten(),
        _ => (is("m121") || is("m281")).then(|| [0.0, 2.0, 4.0, 20.0].get(n).map(|&o| (1.0, o))).flatten(),
    }
}

/// The sampler states of the water's two buffers (the delegation's own states, set up at 6f5470): the scene's
/// copy linear, the mask nearest, both with wrap mode 2 on S and T.
const WATER_COPY_SAMPLER: aerugo_formats::mesh::SamplerState = aerugo_formats::mesh::SamplerState {
    min_filter: 1,
    mag_filter: 1,
    wrap: [2, 2, 0],
    lod_bias: 0.0,
    max_anisotropy: 0.0,
    border: [0; 4],
    flags: 0,
};
const WATER_MASK_SAMPLER: aerugo_formats::mesh::SamplerState =
    aerugo_formats::mesh::SamplerState { min_filter: 0, mag_filter: 0, ..WATER_COPY_SAMPLER };

/// A material of the passes postOpaque / postTransparent where they are not drawn at their stage: a frame without the
/// post chain. Reported per model.
fn post_pass_gap(reported: &mut std::collections::HashSet<String>, pass: &str, path: &str) {
    if pass.starts_with("post") && reported.insert(format!("post pass {path}")) {
        log::error!(
            "GAP: {path} has materials of the passes postOpaque / postTransparent, not drawn at their stage here"
        );
    }
}

/// The pass the pre-rendered layers draw with.
const PREBG_PASS: &str = "preTransparentATC";

/// The face materials' texture parameters, layer by layer.
const ANIM_SAMPLERS: [&str; 6] =
    ["AnimSampler", "AnimSampler2", "AnimSampler3", "AnimSampler4", "AnimSampler5", "AnimSampler6"];

/// The texture animation manager's second sampler (constructor defaults with minFilter 5, magFilter 1 and wrap 2
/// on all three axes, which Direct3D 11 makes clamp; the border colour is not read when clamping).
const ANIMATION_SAMPLER: SamplerState = SamplerState {
    min_filter: 5,
    mag_filter: 1,
    wrap: [2, 2, 2],
    lod_bias: 0.0,
    max_anisotropy: 1.0,
    border: [0; 4],
    flags: 0,
};

/// The scene's linear sampler (getLinearSampler(1), 65e050: PhyreScene +0xfaa8, made by 657a50 with minFilter 5,
/// magFilter 1 and wrap 1 on all three axes: repeat).
const LINEAR_SAMPLER: SamplerState = SamplerState { wrap: [1, 1, 1], ..ANIMATION_SAMPLER };

/// What the layers of a face material's stack give it (6b3660): `layer1` … `layer6`, 1 for the layers filled, else 0, and
/// each filled one's place on the model, `AnimTranslate_GAME` … `6` (its sprite's end) and `AnimScale_GAME` … `6` (its
/// start); an empty one's place stays the file's.
struct LayerPlaces(Vec<Option<LayerPlace>>);

/// A layer's `AnimScale_GAME` and `AnimTranslate_GAME`.
type LayerPlace = [[f32; 2]; 2];

impl LayerPlaces {
    fn new(shown: &[FaceLayer], face: Option<&CharFace>) -> LayerPlaces {
        let place = |layer: &FaceLayer| {
            if let Some(place) = layer.scroll {
                return Some([[1.02; 2], place]);
            }
            let [u_start, v_start, u_end, v_end] = face?.sprites.get(layer.sprite)?.uv;
            Some([[u_start, v_start], [u_end, v_end]])
        };
        LayerPlaces(shown.iter().map(place).collect())
    }

    fn value(&self, name: &str) -> Option<Value> {
        let LayerPlaces(shown) = self;
        if let Some(k) = name.strip_prefix("layer") {
            let k: usize = k.parse().ok()?;
            return (1..=6)
                .contains(&k)
                .then(|| Value::Floats(vec![if k <= shown.len() { 1.0 } else { 0.0 }]));
        }
        let (which, k) = match name.strip_prefix("AnimScale_GAME") {
            Some(k) => (0, k),
            None => (1, name.strip_prefix("AnimTranslate_GAME")?),
        };
        let k: usize = if k.is_empty() { 1 } else { k.parse().ok()? };
        let place = shown.get(k.checked_sub(1)?)?.as_ref()?;
        Some(Value::Floats(place[which].to_vec()))
    }
}

/// A texture the engine shows at run time (a texture animation's frame), loaded on first use.
fn runtime_texture(
    cache: &mut HashMap<String, Option<aerugo_gfx::TextureHandle>>,
    vfs: &Vfs,
    renderer: &mut Renderer,
    path: &str,
) -> Option<aerugo_gfx::TextureHandle> {
    *cache.entry(path.to_owned()).or_insert_with(|| {
        crate::assets::load_texture(vfs, renderer, path).map_err(|e| log::warn!("{path}: {e}")).ok()
    })
}

/// The layers of a pre-rendered background: their model, the scene shown, what each was told, their texture
/// animations, and the projection of their 512 × 448 frame.
#[derive(Clone, Copy)]
pub struct PreBgDraw<'a> {
    pub model: &'a str,
    pub scene: usize,
    pub layers: &'a [aerugo_sim::field::pre_bg::Layer2d],
    pub animations: Option<&'a aerugo_sim::field::texture_animation::TextureAnimations>,
    pub projection: Mat4,
}

/// The scene and layer numbers in the name of a layer's mesh (`scene<s>layer<l>Shape`).
pub fn layer_of_mesh(name: &str) -> Option<(usize, usize)> {
    let (s, l) = name.strip_prefix("scene")?.strip_suffix("Shape")?.split_once("layer")?;
    Some((s.parse().ok()?, l.parse().ok()?))
}

/// What a frame draws: the map (drawn ten times its file size), plain models with their own placement (in the
/// remaster's space) and characters.
#[derive(Default)]
pub struct Objects<'a> {
    pub map: Option<&'a str>,
    /// What the map's keyframes set on its display objects (by `m_objID`).
    pub map_poses: &'a [aerugo_sim::field::map_objects::ObjectPose],
    /// The map's texture animations (its materials' swap textures).
    pub texture_animations: Option<&'a aerugo_sim::field::texture_animation::TextureAnimations>,
    pub models: &'a [(&'a str, Mat4)],
    /// The pre-rendered background's layers.
    pub prebg: Option<PreBgDraw<'a>>,
    pub actors: &'a [ActorDraw<'a>],
    /// Map groups not drawn (bit per mesh instance group).
    pub hidden_map_groups: u32,
    /// The scene's map-alpha switch (Sg_SetMapAlphaFast, native 4034): the map's see-through pass and the
    /// pre-rendered layers draw before the main world's see-through pass.
    pub map_alpha_fast: bool,
    /// The map's sky instances (m_DObjKind 1) are unlinked from their bounds and not drawn (8001(0)).
    pub sky_off: bool,
    /// What the scripts set in the map's sea (graphicWaveStrength: display object 0x1e's second instance's
    /// first material).
    pub sea_waves: aerugo_sim::field::sea_waves::SeaWaves,
    /// The map's colour scale and clut effect (YIQ scale and shift), where the effects set them.
    pub map_colour: Option<[f32; 3]>,
    pub map_yiq: ([f32; 3], [f32; 3]),
    /// The frame's effect geometry.
    pub vfx: &'a [aerugo_sim::ppp::vfx::Mesh],
    /// How the sorted ones are ordered.
    pub vfx_sort: aerugo_sim::ppp::vfx::SortMode,
    /// The texture video shown (its movie and clock).
    pub texture_video: Option<&'a aerugo_sim::field::texture_video::Shown>,
    /// The map asked to be drawn into a texture.
    pub world_texture: Option<aerugo_sim::ppp::vfx::WorldToTexture>,
    /// The characters' second view (PhyreScene::RenderMF152Related): what it sees them with.
    pub second_view: Option<SceneConstants>,
    /// What the shadow manager needs for a field map (none for the viewers' bare maps and models).
    pub shadow: Option<ShadowSetup>,
}

/// How the map's own world is looked at: the main scene's view, or the one from above into a texture.
#[derive(Clone, Copy)]
struct MapView<'a> {
    viewport: [f32; 6],
    anisotropy: f32,
    /// Passes Opaque and Transparent as they are; else their no-MSAA twins.
    plain_passes: bool,
    water: Option<(TargetHandle, TargetHandle)>,
    receivers: Option<&'a super::shadow::Receivers>,
    /// The picture its shiny materials look into, in place of their own.
    shine: Option<TargetHandle>,
    /// The main scene's: the water's passes too, and the effects' colour scale on the materials.
    main: bool,
}

/// The parameter of a material that names the picture it mirrors, and the side of the one that rays make.
const SHINY: &str = "EnvironmentMapSampler";
const SHINE_SIDE: u32 = 256;

/// The side of the texture the map is drawn into (659c30).
const WORLD_TEXTURE_SIDE: u32 = 512;

/// The maps whose view from above takes another of the asked place's parts for each (66b560's tests of the map id).
const PLACE_SHIFTED: [u32; 2] = [0xc04, 0xb48];

/// The view renderWorldToTexture (66b560) draws with: straight down from 40 over the place the asked matrix gives (its
/// place · 10, z negated), turned as the matrix is and a quarter on, orthographic between the corners · 10, from 1 to
/// 100000 away.
fn from_above(
    ask: &aerugo_sim::ppp::vfx::WorldToTexture,
    map_id: u32,
    scene: &SceneConstants,
) -> SceneConstants {
    let mut asked = Mat4::from_cols_array(&ask.matrix);
    let mut place = asked.w_axis.truncate();
    if PLACE_SHIFTED.contains(&map_id) {
        place = Vec3::new(place.y, place.y, place.x);
    }
    asked.w_axis = glam::Vec4::W;
    let down = Mat4::from_cols(
        glam::Vec4::new(0.0, 0.0, -1.0, 0.0),
        glam::Vec4::new(-1.0, 0.0, 0.0, 0.0),
        glam::Vec4::new(0.0, 1.0, 0.0, 0.0),
        glam::Vec4::W,
    );
    let mut camera = Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2) * (asked * down);
    let eye = Vec3::new(place.x * 10.0, 40.0, -place.z * 10.0);
    camera.w_axis = eye.extend(1.0);
    let (near, far) = (1.0, 100_000.0);
    let (left, right) = (ask.from[0] * 10.0, ask.to[0] * 10.0);
    let (bottom, top) = (ask.from[2] * 10.0, ask.to[2] * 10.0);
    SceneConstants {
        eye,
        view: camera.inverse(),
        projection: Mat4::orthographic_rh(left, right, bottom, top, near, far),
        projection_gl: Mat4::orthographic_rh_gl(left, right, bottom, top, near, far),
        near,
        far,
        viewport: [WORLD_TEXTURE_SIDE as f32; 2],
        ..*scene
    }
}

/// The shadow manager's inputs: the scene's map id, the event number, the story progress (the map table's
/// conditions) and the shadow quality setting.
#[derive(Debug, Clone, Copy)]
pub struct ShadowSetup {
    pub map_id: u32,
    pub event: u32,
    pub progress: u32,
    pub quality: u32,
}

/// The character light constants.
#[derive(Debug, Clone, Copy, Default)]
pub struct Lighting {
    /// Directions towards each light (game space) and colours.
    pub lights: [([f32; 3], [f32; 3]); 3],
    pub ambient: [f32; 3],
    pub shade_coeff: f32,
}

/// Field drawing state: programs, uploaded models and the frame's targets.
#[derive(Debug, Default)]
pub struct FieldRenderer {
    pub programs: Programs,
    post: super::post::PostChain,
    models: HashMap<String, Option<Arc<GameModel>>>,
    /// Models being read on worker threads (see [`FieldRenderer::prefetch`]).
    reading: HashMap<String, std::sync::mpsc::Receiver<Result<super::model::PreparedModel, String>>>,
    /// Models made ready in small pieces before anything shows them (see [`FieldRenderer::work_ahead`]).
    ahead: Ahead,
    targets: Option<((u32, u32, u32), [TargetHandle; 4])>,
    /// Values the shaders read that nothing supplied (logged once each).
    reported: std::collections::HashSet<String>,
    /// Texture animation frames (map swap textures, character face sprites) by archive path, as they are first
    /// shown.
    swaps: HashMap<String, Option<aerugo_gfx::TextureHandle>>,
    /// Whether an effect (by asset id) sets the `CHR_TEXTURE_ANIMATION_UV` switch.
    uv_effects: HashMap<String, bool>,
    /// The effect draws' state.
    vfx: super::vfx::VfxRenderer,
    /// The shadow manager's maps.
    shadow: super::shadow::ShadowMaps,
    /// The texture the map is drawn into, and what it was last drawn for.
    world_texture: Option<TargetHandle>,
    /// What shiny things mirror, as rays find it.
    shine: Option<TargetHandle>,
    world_texture_asked: Option<aerugo_sim::ppp::vfx::WorldToTexture>,
}

type AssetTexture = (String, Result<super::model::PreparedTexture, String>);

/// What is made ready ahead: the models wanted in order, the one being uploaded with its asset files' textures, the
/// programs it will be drawn with.
#[derive(Debug, Default)]
struct Ahead {
    wanted: std::collections::VecDeque<String>,
    making: Option<(String, super::model::PreparedModel, Vec<AssetTexture>)>,
    programs: Vec<super::ProgramKey>,
}

/// The textures uploaded ahead with one picture at most (each may be enlarged by the card, whose time the picture shares).
const AHEAD_TEXTURES: usize = 6;

/// Whether a material's effect variant sets the switch `CHR_TEXTURE_ANIMATION_UV` (to anything but ""), as
/// the remaster's texture animation manager checks it; cached by effect.
fn uv_animation(
    cache: &mut HashMap<String, bool>,
    vfs: &Vfs,
    game: aerugo_formats::Game,
    effect: &str,
) -> bool {
    *cache.entry(effect.to_owned()).or_insert_with(|| {
        crate::assets::load_effect(vfs, game, effect)
            .is_some_and(|e| e.switches.iter().any(|(n, v)| n == "CHR_TEXTURE_ANIMATION_UV" && !v.is_empty()))
    })
}

impl FieldRenderer {
    /// Start reading models that will be drawn (each on a worker thread: the read, the inflate, the parse, its
    /// textures'), so that the draw only has the uploads left; several are read side by side.
    pub fn prefetch<'a>(&mut self, vfs: &std::sync::Arc<Vfs>, paths: impl IntoIterator<Item = &'a str>) {
        for path in paths {
            if self.models.contains_key(path) || self.reading.contains_key(path) {
                continue;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            let (vfs, owned) = (vfs.clone(), path.to_owned());
            std::thread::spawn(move || {
                let _ = tx.send(super::model::PreparedModel::read(&vfs, &owned));
            });
            self.reading.insert(path.to_owned(), rx);
        }
    }

    /// Have these models ready before they are shown: [`FieldRenderer::work_ahead`] does it bit by bit.
    pub fn want_ahead(&mut self, paths: Vec<String>) {
        self.ahead.wanted = paths.into();
    }

    /// A little of the work on the models wanted ahead, for about `time` of this picture.
    pub fn work_ahead(
        &mut self,
        vfs: &std::sync::Arc<Vfs>,
        renderer: &mut Renderer,
        time: std::time::Duration,
    ) {
        if self.ahead.wanted.is_empty() && self.ahead.making.is_none() && self.ahead.programs.is_empty() {
            return;
        }
        let started = std::time::Instant::now();
        renderer.batch_uploads(|renderer| {
            let mut textures = 0;
            while started.elapsed() < time && textures < AHEAD_TEXTURES {
                if let Some(key) = self.ahead.programs.pop() {
                    self.programs.get(vfs, renderer, &key);
                    continue;
                }
                if let Some((path, mut model, mut files)) = self.ahead.making.take() {
                    if self.models.contains_key(&path) {
                        model.discard(renderer);
                    } else if let Some((file, texture)) = files.pop() {
                        self.asset_texture(renderer, file, texture);
                        textures += 1;
                        self.ahead.making = Some((path, model, files));
                    } else if model.upload_one(renderer) {
                        textures += 1;
                        self.ahead.making = Some((path, model, files));
                    } else {
                        let game = model.game();
                        let effects: std::collections::BTreeSet<String> =
                            model.effects().map(str::to_owned).collect();
                        for e in effects {
                            if let Some(cluster) = self.programs.cluster(game, &e) {
                                self.ahead.programs.extend(self.programs.likely(vfs, &cluster));
                            }
                        }
                        let made = model.upload(renderer).map_err(|e| log::warn!("{path}: {e}")).ok();
                        self.models.insert(path, made.map(Arc::new));
                    }
                    continue;
                }
                let Some(path) = self.ahead.wanted.front().cloned() else { break };
                if self.models.contains_key(&path) {
                    self.ahead.wanted.pop_front();
                    continue;
                }
                // (One read at a time, and the next one meanwhile.)
                let next: Vec<String> = self.ahead.wanted.iter().take(2).cloned().collect();
                self.prefetch(vfs, next.iter().map(String::as_str));
                match self.reading.get(&path).map(|rx| rx.try_recv()) {
                    Some(Ok(Ok(mut model))) => {
                        self.reading.remove(&path);
                        let files = model.asset_textures();
                        self.ahead.making = Some((path, model, files));
                        self.ahead.wanted.pop_front();
                    }
                    // (Reported when it is drawn.)
                    Some(Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                        self.reading.remove(&path);
                        self.ahead.wanted.pop_front();
                    }
                    _ => break,
                }
            }
        });
    }

    /// A texture of a model's asset header into the run-time texture cache.
    fn asset_texture(
        &mut self,
        renderer: &mut Renderer,
        file: String,
        texture: Result<super::model::PreparedTexture, String>,
    ) {
        self.swaps.entry(file).or_insert_with(|| {
            texture
                .and_then(|t| t.upload(renderer))
                .map_err(|e| log::error!("GAP: {e}, which does not load"))
                .ok()
        });
    }

    fn model(&mut self, vfs: &Vfs, renderer: &mut Renderer, path: &str) -> bool {
        if !self.models.contains_key(path) {
            // One being made ahead goes on from where it is.
            let making = self.ahead.making.take_if(|m| m.0 == path).map(|(_, mut m, files)| {
                m.return_asset_textures(files);
                m
            });
            // A model a worker thread reads is waited for (the draw never leaves one out); one nobody asked
            // for ahead is read here.
            let started = std::time::Instant::now();
            let read = match (making, self.reading.remove(path)) {
                (Some(m), _) => Ok(m),
                (None, Some(rx)) => rx.recv().unwrap_or_else(|_| Err("its reader thread ended".into())),
                (None, None) => super::model::PreparedModel::read(vfs, path),
            };
            super::slow("a model's read waited for", path, started);
            // The model's uploads and its asset files' go to the GPU as one submission.
            let started = std::time::Instant::now();
            renderer.batch_uploads(|renderer| {
                let m = read
                    .and_then(|mut p| {
                        // The asset header's textures go into the run-time texture cache with the model.
                        for (file, texture) in p.asset_textures() {
                            self.asset_texture(renderer, file, texture);
                        }
                        p.upload(renderer)
                    })
                    .map_err(|e| log::warn!("{path}: {e}"))
                    .ok();
                self.models.insert(path.to_owned(), m.map(Arc::new));
            });
            super::slow("a model's upload and asset files", path, started);
        }
        self.models.get(path).is_some_and(Option::is_some)
    }

    /// The main colour target of the last frame built.
    pub fn main_color(&self) -> Option<TargetHandle> {
        self.targets.map(|(_, t)| t[0])
    }

    fn targets(&mut self, renderer: &mut Renderer, size: (u32, u32), msaa: u32) -> Option<[TargetHandle; 4]> {
        let key = (size.0, size.1, msaa);
        if let Some((k, t)) = self.targets
            && k == key
        {
            return Some(t);
        }
        if let Some((_, old)) = self.targets.take() {
            for t in old {
                renderer.destroy_target(t);
            }
        }
        let picture = renderer.picture_format();
        let mut make = |format, samples| {
            renderer
                .create_target(&TargetDesc { width: size.0, height: size.1, dxgi_format: format, samples })
                .map_err(|e| log::warn!("field target: {e:#}"))
                .ok()
        };
        let t = [make(picture, msaa)?, make(28, msaa)?, make(44, msaa)?, make(picture, 1)?];
        self.targets = Some((key, t));
        Some(t)
    }

    /// The map's own world as the two passes take it, seen by `scene`.
    #[allow(clippy::too_many_arguments)]
    fn map_lists(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        objects: &Objects<'_>,
        path: &str,
        scene: &SceneConstants,
        view: &MapView<'_>,
    ) -> WorldLists {
        let mut map_world = WorldLists::default();
        let MapView { viewport, anisotropy, plain_passes, water: water_targets, receivers, main, shine } =
            *view;
        let shadow_textures = |o: &mut Overrides| {
            if let Some(r) = receivers {
                o.textures.push(("MySMSampler", Some(ImageRef::Target(r.map))));
                o.textures.push(("MySMSampler2", Some(ImageRef::Target(r.map2))));
            }
        };
        let receiving = receivers.copied();
        let told = MapColours { colour: objects.map_colour, yiq: objects.map_yiq };
        let seen = Arc::new(*scene);
        let model = self.models[path].clone().expect("loaded above");
        // graphicWaveStrength's sea: the first material of display object 0x1e's second instance's set.
        let sea_material = model
            .model
            .meshes
            .iter()
            .filter(|m| m.object == aerugo_sim::field::sea_waves::SEA_OBJECT)
            .nth(aerugo_sim::field::sea_waves::SEA_INSTANCE)
            .and_then(|m| m.materials.first())
            .and_then(|m| m.object);
        for mesh in &model.meshes {
            let source = &model.model.meshes[mesh.source];
            if objects.hidden_map_groups >> (source.group as u32 & 31) & 1 != 0 {
                continue;
            }
            // (8001(0): the sky's bounds no longer name it, 66e7b0.)
            if objects.sky_off && source.kind == 1 {
                continue;
            }
            let world =
                Mat4::from_scale(Vec3::splat(MAP_OBJECT_SCALE)) * Mat4::from_cols_array(&source.world);
            let world = usize::try_from(source.object)
                .ok()
                .and_then(|o| objects.map_poses.get(o))
                .map_or(world, |p| posed_world(world, p));
            let object = object_values(world, scene.view, scene.projection);
            let seen = seen.clone();
            let values: Arc<Values> = Arc::new(move |name: &str| {
                // (66b560: the map's materials' colour scale is 1 while they draw into the texture.)
                (!main && name == "clrScaleFactor")
                    .then(|| Value::Floats(vec![1.0; 4]))
                    .or_else(|| {
                        (shine.is_some() && name == "EnvironmentMapRotation")
                            .then(|| Value::Floats(vec![0.0]))
                    })
                    .or_else(|| told.value(name))
                    .or_else(|| seen.value(name))
                    .or_else(|| object(name))
                    .or_else(|| receiving.and_then(|r| r.value(name)))
            });
            let (mut solid, mut later) = (Vec::new(), Vec::new());
            let (mut post_solid, mut post_later) = (Vec::new(), Vec::new());
            for seg in &mesh.segments {
                let fseg = &source.segments[seg.source];
                let Some(material) = source.materials.get(fseg.material as usize) else { continue };
                let Some((pass, transparent)) = self.programs.main_pass(vfs, model.game, material) else {
                    continue;
                };
                let values = if sea_material.is_some() && material.object == sea_material {
                    let (sea, of, values) = (objects.sea_waves, model.clone(), values.clone());
                    let (mesh, at) = (mesh.source, fseg.material as usize);
                    let of_sea = move |name: &str| {
                        let material = &of.model.meshes[mesh].materials[at];
                        sea.value(name, |n| material.value(n).is_some())
                            .map(|v| Value::Floats(vec![v]))
                            .or_else(|| values(name))
                    };
                    Arc::new(of_sea) as Arc<Values>
                } else {
                    values.clone()
                };
                // The map's world draws with the no-MSAA twins of its two passes when the scene is not
                // multisampled (64fbb0); a material without the twin is not drawn then.
                let pass = match (plain_passes, &*pass) {
                    (false, "Opaque" | "Transparent") => {
                        let twin = format!("{pass}NoMSAA");
                        let cluster = self.programs.cluster(model.game, &material.effect);
                        let has = cluster.is_some_and(|c| self.programs.has_pass(vfs, &c, &twin, 0, 0));
                        if !has {
                            continue;
                        }
                        Arc::from(twin)
                    }
                    _ => pass,
                };
                // A material naming a texture animation shows the animation's current swap texture.
                let id = &material.tex_anim_id;
                let swap = (!id.is_empty() && !id.contains("Mat_CTA"))
                    .then(|| objects.texture_animations.and_then(|t| t.texture(id)))
                    .flatten()
                    .and_then(|p| runtime_texture(&mut self.swaps, vfs, renderer, p));
                let mut overrides = Overrides {
                    textures: swap
                        .map(|h| ("TextureSampler", Some(ImageRef::Texture(h))))
                        .into_iter()
                        .collect(),
                    ..Overrides::default()
                };
                shadow_textures(&mut overrides);
                // (What rays found about the place, for what the material mirrors.)
                if let Some(shine) = shine.filter(|_| material.textures.iter().any(|t| t.parameter == SHINY))
                {
                    overrides.textures.push((SHINY, Some(ImageRef::Target(shine))));
                }
                // The water's passes: postOpaque for its mask, postTransparent with the scene's copy and
                // the mask the delegation gives every material that takes them (6f54f0).
                if pass.starts_with("post") {
                    if !main {
                        continue;
                    }
                    let Some((copy, mask)) = water_targets else {
                        post_pass_gap(&mut self.reported, &pass, path);
                        continue;
                    };
                    let cluster = self.programs.cluster(model.game, &material.effect);
                    for kind in ["postOpaque", "postTransparent"] {
                        if !cluster.as_ref().is_some_and(|c| self.programs.has_pass(vfs, c, kind, 0, 0)) {
                            continue;
                        }
                        let mut o =
                            Overrides { textures: overrides.textures.clone(), ..Overrides::default() };
                        if kind == "postTransparent" {
                            o.textures.push(("ColorBuffer", Some(ImageRef::Target(copy))));
                            o.textures.push(("DepthStencilBuffer", Some(ImageRef::Target(mask))));
                            o.samplers.push(("ColorBufferState", WATER_COPY_SAMPLER));
                            o.samplers.push(("DepthStencilBufferState", WATER_MASK_SAMPLER));
                        }
                        let draws = segment_draws(
                            vfs,
                            renderer,
                            &mut self.programs,
                            &model,
                            mesh,
                            seg,
                            kind,
                            0,
                            &values,
                            anisotropy,
                            viewport,
                            &o,
                        );
                        let draws = draws.into_iter().map(|d| GameOp::Draw(Box::new(d)));
                        if kind == "postOpaque" { post_solid.extend(draws) } else { post_later.extend(draws) }
                    }
                    continue;
                }
                let draws = segment_draws(
                    vfs,
                    renderer,
                    &mut self.programs,
                    &model,
                    mesh,
                    seg,
                    &pass,
                    0,
                    &values,
                    anisotropy,
                    viewport,
                    &overrides,
                );
                let draws = draws.into_iter().map(|d| GameOp::Draw(Box::new(d)));
                if transparent { later.extend(draws) } else { solid.extend(draws) }
            }
            // The map set-up marks the instances of draw object kind 1 (the sky) to draw first.
            map_world.add(
                scene.view,
                world,
                source,
                (source.bounds_min, source.bounds_size),
                source.kind == 1,
                solid,
                later,
                &mut self.reported,
                path,
            );
            let bounds = (source.bounds_min, source.bounds_size);
            map_world.add_post(scene.view, world, source, bounds, source.kind == 1, post_solid, post_later);
        }
        map_world
    }

    /// The picture for the map's shiny things and the step that makes it, when it has such: seen from the first character.
    fn shine(
        &mut self,
        renderer: &mut Renderer,
        path: &str,
        actors: &[ActorDraw<'_>],
        scene: &SceneConstants,
    ) -> Option<(TargetHandle, GameOp)> {
        let model = self.models.get(path).cloned().flatten()?;
        let materials = || model.model.meshes.iter().flat_map(|m| &m.materials).flat_map(|m| &m.textures);
        let own = materials()
            .filter(|t| t.parameter == SHINY)
            .find_map(|t| model.textures.get(&t.asset).copied().flatten())
            .filter(|&h| renderer.is_plain_texture(h))?;
        if self.shine.is_none() {
            let side = SHINE_SIDE;
            self.shine = renderer
                .create_target(&TargetDesc { width: side, height: side, dxgi_format: 10, samples: 1 })
                .map_err(|e| log::warn!("the picture shiny things mirror: {e:#}"))
                .ok();
        }
        let to = self.shine?;
        let place = actors.first().map_or(scene.eye, |a| a.world.w_axis.truncate() + Vec3::Y * 9.0);
        let op = GameOp::Rays {
            pass: aerugo_gfx::rays::RayPass::Shine,
            reads: vec![ImageRef::Texture(own)],
            writes: vec![to],
            round: place.extend(0.0).to_array(),
        };
        Some((to, op))
    }

    /// The map's things as the rays meet them, where they are now.
    fn map_rays(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        objects: &Objects<'_>,
        path: &str,
    ) -> Vec<aerugo_gfx::rays::RayInstance> {
        use aerugo_gfx::rays::{RayInstance, SCENERY};
        let Some(model) = self.models.get(path).cloned().flatten() else { return Vec::new() };
        let made = super::rays::of_model(vfs, renderer, &mut self.programs, &model, false);
        let things = model.meshes.iter().zip(&made.meshes).filter_map(|(mesh, h)| {
            let source = &model.model.meshes[mesh.source];
            // (A map's sky is not always marked as one: nothing else is as high.)
            let sky = source.kind == 1 || source.bounds_size[1] * MAP_OBJECT_SCALE > 1500.0;
            if objects.hidden_map_groups >> (source.group as u32 & 31) & 1 != 0
                || objects.sky_off && source.kind == 1
            {
                return None;
            }
            let world =
                Mat4::from_scale(Vec3::splat(MAP_OBJECT_SCALE)) * Mat4::from_cols_array(&source.world);
            let pose = usize::try_from(source.object).ok().and_then(|o| objects.map_poses.get(o));
            let world = pose.map_or(world, |p| posed_world(world, p)).to_cols_array();
            let who = if sky { super::rays::SKY } else { SCENERY };
            Some(RayInstance { mesh: (*h)?, world, who, posed: Vec::new() })
        });
        things.collect()
    }

    /// The texture the map is drawn into (PhyreScene::createRWTTTarget 659c30: 512 × 512).
    fn world_target(&mut self, renderer: &mut Renderer) -> Option<TargetHandle> {
        if self.world_texture.is_none() {
            let side = WORLD_TEXTURE_SIDE;
            self.world_texture = renderer
                .create_target(&TargetDesc { width: side, height: side, dxgi_format: 28, samples: 1 })
                .map_err(|e| log::error!("GAP: the target the map is drawn into: {e:#}"))
                .ok();
        }
        self.world_texture
    }

    /// The casting characters' registration in the shadow manager's grid this frame: each one's instances
    /// (their worlds as drawn and their local boxes).
    fn register_casters(&mut self, vfs: &Vfs, renderer: &mut Renderer, actors: &[ActorDraw<'_>], size: u32) {
        self.shadow.casters.begin_frame();
        self.shadow.quads.clear();
        for a in actors {
            let Some(c) = &a.caster else { continue };
            if !self.model(vfs, renderer, a.path) {
                continue;
            }
            let model = self.models[a.path].clone().expect("loaded above");
            let placed = instance_worlds(&model.model.meshes, &a.parts, a.all_skinned, a.world);
            let instances = model
                .meshes
                .iter()
                .map(|mesh| {
                    let source = &model.model.meshes[mesh.source];
                    // (The hand-off's PMeshInstance::updateBoundsFromSkeleton: the bounds follow the pose.)
                    let (min, size) = mesh
                        .skeleton
                        .as_ref()
                        .and_then(|sk| sk.bounds_of(&sk.world(&(a.pose)(mesh.source, sk))))
                        .unwrap_or((source.bounds_min, source.bounds_size));
                    super::shadow::CasterInstance {
                        world: placed[mesh.source]
                            .unwrap_or_else(|| a.world * Mat4::from_cols_array(&source.world)),
                        min,
                        size,
                    }
                })
                .collect();
            let input = super::shadow::CasterInput {
                key: c.key,
                name: c.name.clone(),
                id: c.id,
                instances,
                scale: c.scale,
                ground: c.ground,
                shade: c.shade,
            };
            let uv = self.shadow.casters.register(&input, size);
            // 82e3e0: the character's ground quad, at the place and with the extents its registration hands
            // back, showing its cell of the faraway map.
            if let Some(cell) = self.shadow.casters.cell_of(c.key) {
                log::trace!(
                    "ground quad: {} at {:?} extents {:?} cell rect {uv:?} ground {} facing {}; {} instances, the \
                     first: min {:?} size {:?} world {:?}; scale {}",
                    c.name,
                    cell.place,
                    cell.extent,
                    c.ground,
                    c.facing,
                    cell.instances.len(),
                    cell.instances[0].min,
                    cell.instances[0].size,
                    cell.instances[0].world.to_cols_array(),
                    c.scale
                );
            }
            match self.shadow.casters.cell_of(c.key) {
                Some(cell) => {
                    // (The original takes the ground's normal for its slope: a steep one would lie too flat.)
                    let steep = 1.0 / (-c.slope[1]).max(0.35);
                    let slope = [c.slope[0] * steep, c.slope[1], c.slope[2] * steep];
                    let low = |i: &super::shadow::CasterInstance| {
                        super::shadow::box_through(&i.world, i.min, i.size).0[1]
                    };
                    let feet = cell.instances.iter().map(low).fold(f32::MAX, f32::min);
                    if !c.stands {
                        log::trace!("shadow: {} is in the air: feet {feet}, ground {}", c.name, -c.ground);
                    }
                    self.shadow.quads.push(super::shadow::GroundQuad {
                        corners: super::shadow::ground_quad(
                            cell.place,
                            c.ground,
                            c.facing,
                            slope,
                            c.lift,
                            cell.extent,
                        ),
                        uv,
                        place: cell.place,
                        facing: c.facing,
                        extent: cell.extent,
                        // (Of who stands, the ground: a lifted foot is no jump.)
                        feet: if c.stands || feet > 1.0e6 { -c.ground } else { feet.max(-c.ground) },
                        stands: c.stands,
                        // (A step, and what the ground's slope makes over the sheet.)
                        rise: 2.2
                            + slope[0].hypot(slope[2]).min(1.5) * cell.extent[0].hypot(cell.extent[1]) * 0.5,
                    });
                }
                None => {
                    if self.reported.insert("ground quad without a cell".to_owned()) {
                        log::error!(
                            "GAP: a casting character found no cell in the shadow grid: its ground quad (whose \
                             extents the original then leaves unset) is not drawn"
                        );
                    }
                }
            }
        }
    }

    /// The ground quads' draw (the dynamic geometry cluster's instance, ChrY0Shadow's pass Transparent): the
    /// quads' corners through a world that negates x and y, each showing its cell of the faraway map (the
    /// second advanced map), black at the map's alpha, with the scene's depth.
    #[allow(clippy::too_many_arguments)]
    fn ground_quad_ops(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        game: aerugo_formats::Game,
        faraway: TargetHandle,
        scene: &SceneConstants,
        targets: [TargetHandle; 3],
        size: (u32, u32),
        anisotropy: f32,
        transient: &mut Vec<u8>,
    ) -> Vec<GameOp> {
        let quads = &self.shadow.quads;
        if quads.is_empty() {
            return Vec::new();
        }
        let [color, normal, depth] = targets;
        let (mut place, mut uv, mut index) = (Vec::new(), Vec::new(), Vec::new());
        for (k, q) in quads.iter().enumerate() {
            place.extend(q.corners);
            let [u0, v0, u1, v1] = q.uv;
            uv.extend([[u0, v0], [u0, v1], [u1, v1], [u1, v0]]);
            let k = (k * 4) as u16;
            for i in [k, k + 2, k + 1, k, k + 3, k + 2] {
                index.extend(i.to_le_bytes());
            }
        }
        let bytes = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        let n = place.len();
        let frame = BufferHandle::TRANSIENT;
        let push = super::vfx::push_aligned;
        let streams = [
            ("COLOR", frame, push(transient, &bytes(&[0.0, 0.0, 0.0, 1.0].repeat(n))), 16),
            ("TEXCOORD", frame, push(transient, &bytes(uv.as_flattened())), 8),
            ("NORMAL", frame, push(transient, &bytes(&vec![0.0; n * 3])), 12),
            ("", frame, push(transient, &bytes(place.as_flattened())), 12),
        ];
        let index = push(transient, &index);
        let world = Mat4::from_scale(Vec3::new(-1.0, -1.0, 1.0));
        let placed = object_values(world, scene.view, scene.projection);
        for name in ["World", "WorldView", "WorldViewProjection"] {
            if let Some(v) = placed(name) {
                self.post.set_value("groundquad", name, v);
            }
        }
        let mut ops = Vec::new();
        self.post.mesh_pass_in(
            vfs,
            renderer,
            &mut self.programs,
            game,
            "chry0shadow",
            "Transparent",
            "groundquad",
            &[("TextureSampler", ImageRef::Target(faraway))],
            TargetRef::Target(color),
            Some(depth),
            [0.0, 0.0, size.0 as f32, size.1 as f32],
            &streams,
            index,
            (quads.len() * 6) as u32,
            scene,
            anisotropy,
            &mut ops,
        );
        log::trace!(
            "ground quads: {} quads, {} ops, world {:?}",
            quads.len(),
            ops.len(),
            self.shadow.ground_world
        );
        // (The scene's draws go on into both of its colour targets.)
        ops.push(GameOp::SetTargets {
            colors: vec![TargetRef::Target(color), TargetRef::Target(normal)],
            depth: Some(depth),
        });
        ops
    }

    /// The event's 2D shapes (the credits) over a finished frame of `size` pixels, in its middle `area`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_2d_shapes(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        draws: &[aerugo_sim::field::shapes::ShapeDraw2d],
        dir: &str,
        size: (u32, u32),
        area: (u32, u32),
        frame: &mut GameFrame,
    ) {
        for m in self.vfx.draws_2d(vfs, renderer, &mut self.programs, draws, dir, size, area, frame) {
            if self.reported.insert(m.clone()) {
                log::info!("game shaders: nothing supplies {m}");
            }
        }
    }

    /// Release everything (the models, the targets).
    /// Let go of what belongs to a scene (its models, texture animation frames, effect textures, shadow maps
    /// and the reads still running): the programs, the post chain and the targets stay for the next scene.
    pub fn clear_scene(&mut self, renderer: &mut Renderer) {
        self.reading.clear();
        self.drop_ahead(renderer);
        for m in std::mem::take(&mut self.models).into_values().flatten() {
            m.destroy(renderer);
        }
        for h in std::mem::take(&mut self.swaps).into_values().flatten() {
            renderer.destroy_texture(h);
        }
        if let Some(t) = self.shine.take() {
            renderer.destroy_target(t);
        }
        self.vfx.clear(renderer);
        self.shadow.clear(renderer);
    }

    fn drop_ahead(&mut self, renderer: &mut Renderer) {
        if let Some((_, model, _)) = std::mem::take(&mut self.ahead).making {
            model.discard(renderer);
        }
    }

    pub fn clear(&mut self, renderer: &mut Renderer) {
        self.drop_ahead(renderer);
        self.post.clear(renderer);
        for m in std::mem::take(&mut self.models).into_values().flatten() {
            m.destroy(renderer);
        }
        if let Some((_, t)) = self.targets.take() {
            for t in t {
                renderer.destroy_target(t);
            }
        }
        for h in std::mem::take(&mut self.swaps).into_values().flatten() {
            renderer.destroy_texture(h);
        }
        self.vfx.clear(renderer);
        self.shadow.clear(renderer);
    }

    /// The screen fades over a movie (RenderVideoAndItsUI 653960: after the 2D layer, 6ae450's fade delegations,
    /// else 697490 with the kept fade) into the frame's output, at `size`.
    #[allow(clippy::too_many_arguments)]
    pub fn movie_fades(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        game: aerugo_formats::Game,
        fades: &[([f32; 4], u32)],
        size: (u32, u32),
        scene: &SceneConstants,
        anisotropy: f32,
        frame: &mut GameFrame,
    ) {
        self.post.screen_fades(
            vfs,
            renderer,
            &mut self.programs,
            game,
            fades,
            TargetRef::Output,
            size,
            scene,
            anisotropy,
            &mut frame.ops,
        );
    }

    /// A frame of `objects` seen with `scene`'s camera: through the post chain when `post` is given, else
    /// resolved and copied to the screen. `both_sides` draws every face (a viewer option).
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        objects: &Objects<'_>,
        scene: &SceneConstants,
        light: &Lighting,
        size: (u32, u32),
        output: (u32, u32),
        msaa: u32,
        post: Option<&super::post::PostSettings>,
        anisotropy: f32,
        both_sides: bool,
    ) -> Option<GameFrame> {
        let map = objects.map;
        let actors = objects.actors;
        let [color, normal, depth, resolved] = self.targets(renderer, size, msaa)?;
        let bg = scene.background;
        let mut ops = vec![
            GameOp::Mark("scene"),
            GameOp::ClearColor(TargetRef::Target(color), [bg[0], bg[1], bg[2], 1.0]),
            GameOp::ClearDepth(depth, 1.0, 0, 3),
            GameOp::ClearColor(TargetRef::Target(normal), [1.0; 4]),
            GameOp::SetTargets {
                colors: vec![TargetRef::Target(color), TargetRef::Target(normal)],
                depth: Some(depth),
            },
        ];
        // The shadow maps (cleared when a map loads) and what the receiving materials are given this frame: in
        // modes 2 and 3 the casting characters register in the manager's grid, the seen ones whose instances
        // lie in the cascade's view cast into the advanced map; the light matrices follow this frame's fit only
        // when that set of casters changed, else last frame's stay.
        super::parts::part("shadow plan");
        let mut shadow_plan: Option<ShadowPlan> = None;
        // The faraway map's cells this frame (modes 0 to 3), and the map the ground quads show.
        let mut far_plan: Option<FarPlan> = None;
        let mut ground_mode: Option<(u32, TargetHandle)> = None;
        let ray_shadows = objects.prebg.is_none()
            && map.is_some()
            && post.is_some_and(|p| p.rays.shadows && p.broken_screen.is_none());
        // Towards what throws the characters' shadows on the scenery, where the map says so itself.
        let mut scenery_light = None;
        let receivers = match (objects.shadow, map) {
            (Some(setup), Some(path)) => {
                let mode = super::shadow::map_shadow(setup.map_id, false, setup.event, setup.progress);
                if mode.mode == 4 {
                    let l = Vec3::new(mode.light[0], mode.light[1], mode.light[2]);
                    scenery_light = Some(if l.y < 0.0 { -l } else { l });
                }
                let size = super::shadow::map_size(setup.quality);
                let mut clears = Vec::new();
                let maps = self.shadow.frame(renderer, size, path, setup.map_id, &mut clears);
                ops.splice(0..0, std::iter::once(GameOp::Mark("shadow maps")).chain(clears));
                match maps {
                    Some(t) => {
                        let mut second_lvp = Mat4::ZERO;
                        // A map's set-up puts the ground quads' cluster in its world by the mode.
                        if self.shadow.fresh {
                            self.shadow.ground_world = match mode.mode {
                                4 => super::shadow::GroundWorld::None,
                                1 | 3 => super::shadow::GroundWorld::Own,
                                _ => super::shadow::GroundWorld::Characters,
                            };
                        }
                        if setup.quality != 0 {
                            ground_mode = Some((mode.mode, t[1]));
                        }
                        let (lvp, chr_y) = match mode.mode {
                            0 | 1 => {
                                // (No visibility test, no light fit: only the registration and the faraway map.)
                                self.register_casters(vfs, renderer, actors, size);
                                if setup.quality != 0 {
                                    let cells = self.shadow.casters.far_cells(&[]);
                                    far_plan = Some(FarPlan { map: t[1], temp: t[3], size, cells });
                                }
                                (Mat4::ZERO, 0.0)
                            }
                            2 | 3 => {
                                self.register_casters(vfs, renderer, actors, size);
                                let casters = &mut self.shadow.casters;
                                casters.visibility(scene.projection * scene.view, mode.visibility_test);
                                let fit = super::shadow::light_fit(
                                    scene.view,
                                    scene.projection,
                                    scene.near,
                                    mode.near[0],
                                    mode.far[0],
                                );
                                let mut now = casters.cascade(fit.raw());
                                now.sort_unstable();
                                let chosen = match self.shadow.kept.take() {
                                    Some((kept, _)) => {
                                        let mut before = casters.cascade(kept.raw());
                                        before.sort_unstable();
                                        if before != now { fit } else { kept }
                                    }
                                    None => fit,
                                };
                                self.shadow.kept = Some((chosen, now.clone()));
                                let rects = casters.atlas(&now, chosen.light_view_projection, size);
                                let keys: Vec<usize> = now
                                    .iter()
                                    .filter_map(|&i| {
                                        casters.cells.get(i).and_then(Option::as_ref).map(|c| c.key)
                                    })
                                    .collect();
                                if setup.quality != 0 && !self.shadow.fresh {
                                    let [map, _, temp, _, _] = t;
                                    let blends = vec![None; rects.len()];
                                    let cascade =
                                        ShadowCascade { map, temp, light: chosen, rects, keys, blends };
                                    shadow_plan = Some(ShadowPlan { size, cascades: vec![cascade] });
                                }
                                if setup.quality != 0 {
                                    // (The cells the advanced map has are left out of the faraway map.)
                                    let cells = casters.far_cells(&now);
                                    far_plan = Some(FarPlan { map: t[1], temp: t[3], size, cells });
                                }
                                (chosen.light_view_projection, casters.main_chr_y())
                            }
                            4 => {
                                // The two cascades' light matrices (6cebd0 mode 4; the fixed box's centre is the
                                // manager's +0x4058 / +0x405c, 0 from the map's set-up), each cascade's casters
                                // (any instance meeting its view: 6c8090), atlas and boundary blends (6d12f0 with
                                // [cdec2c] for cascade 0, 0.95 then 6d1530 with [cdec34] for cascade 1).
                                self.register_casters(vfs, renderer, actors, size);
                                let casters = &mut self.shadow.casters;
                                casters.visibility(scene.projection * scene.view, mode.visibility_test);
                                let fits = super::shadow::light_fit_two(
                                    scene.view,
                                    scene.projection,
                                    scene.near,
                                    mode.light,
                                    mode.near,
                                    mode.far,
                                    mode.fixed_box.then_some((0, 0)),
                                );
                                // Whether last frame's matrices stay (6c9e50): the first frame, or any caster of
                                // either cascade reaching a blend line (6c8f50: the new matrices, then the kept
                                // ones with the map's edges), saves and uses this frame's; else 6c9780 keeps the
                                // old ones unless a cascade's casters changed.
                                let inner = (size - 64) as f32;
                                let mut sets: Vec<Vec<usize>> = fits
                                    .iter()
                                    .map(|f| {
                                        let mut c = casters.cascade_any(f.raw());
                                        c.sort_unstable();
                                        c
                                    })
                                    .collect();
                                let mut either: Vec<usize> = sets.concat();
                                either.sort_unstable();
                                either.dedup();
                                let lines = [mode.blend[0], 0.95];
                                let fits = match self.shadow.kept_two {
                                    Some(kept) => {
                                        let fresh = (0..2).any(|i| {
                                            casters.reaches(
                                                &either,
                                                fits[i].light_view_projection,
                                                lines[i],
                                                inner,
                                                false,
                                            )
                                        }) || (0..2).any(|i| {
                                            casters.reaches(
                                                &either,
                                                kept[i].light_view_projection,
                                                lines[i],
                                                inner,
                                                true,
                                            )
                                        });
                                        let same = (0..2).all(|i| {
                                            let mut old = casters.cascade_any(kept[i].raw());
                                            old.sort_unstable();
                                            old == sets[i]
                                        });
                                        if fresh || !same {
                                            self.shadow.kept_two = Some(fits);
                                            fits
                                        } else {
                                            kept
                                        }
                                    }
                                    None => {
                                        self.shadow.kept_two = Some(fits);
                                        fits
                                    }
                                };
                                second_lvp = fits[1].light_view_projection;
                                let mut cascades = Vec::new();
                                for (i, fit) in fits.iter().enumerate() {
                                    let cells = std::mem::take(&mut sets[i]);
                                    let rects = casters.atlas(&cells, fit.light_view_projection, size);
                                    let keys: Vec<usize> = cells
                                        .iter()
                                        .filter_map(|&c| {
                                            casters.cells.get(c).and_then(Option::as_ref).map(|c| c.key)
                                        })
                                        .collect();
                                    let mut blends = super::shadow::far_blends(
                                        &rects,
                                        if i == 0 { mode.blend[0] } else { 0.95 },
                                        inner,
                                    );
                                    if i == 1 {
                                        super::shadow::near_blends(&rects, mode.blend[1], inner, &mut blends);
                                    }
                                    let (map, temp) = (t[i], t[2 + i]);
                                    cascades.push(ShadowCascade {
                                        map,
                                        temp,
                                        light: *fit,
                                        rects,
                                        keys,
                                        blends,
                                    });
                                }
                                if setup.quality != 0 && !self.shadow.fresh {
                                    shadow_plan = Some(ShadowPlan { size, cascades });
                                }
                                (fits[0].light_view_projection, casters.main_chr_y())
                            }
                            _ => (Mat4::ZERO, 0.0),
                        };
                        let mut r =
                            super::shadow::Receivers::new(t, mode.mode, size, [lvp, second_lvp], chr_y);
                        if ray_shadows {
                            // (The materials get the empty map: rays tell these shadows.)
                            (r.map, r.map2) = (t[4], t[4]);
                            (shadow_plan, far_plan) = (None, None);
                        }
                        Some(r)
                    }
                    None => None,
                }
            }
            _ => None,
        };
        let mut shadow_draws: Vec<Vec<GameOp>> = vec![Vec::new(); 2];
        let mut far_draws: Vec<Vec<GameOp>> =
            vec![Vec::new(); far_plan.as_ref().map_or(0, |p| p.cells.len())];
        let shadow_textures = |o: &mut Overrides| {
            if let Some(r) = receivers {
                o.textures.push(("MySMSampler", Some(ImageRef::Target(r.map))));
                o.textures.push(("MySMSampler2", Some(ImageRef::Target(r.map2))));
            }
        };
        // What the draws' values are taken from on other threads.
        let seen = Arc::new(*scene);
        let light = *light;
        let viewport = [0.0, 0.0, size.0 as f32, size.1 as f32, 0.0, 1.0];
        let mut missing = Vec::new();
        // The worlds' draw lists: the map's world, the main world (the placed models and the characters) and
        // the world of the characters drawn apart, each with what its opaque and its see-through pass take.
        let water_targets = post.and_then(|_| self.post.water_targets(renderer, size, msaa));
        super::parts::part("map");
        let mut map_world = WorldLists::default();
        let mut world_texture_ops: Vec<GameOp> = Vec::new();
        let mut main_world = WorldLists::default();
        let mut apart_world = WorldLists::default();
        // The characters again, seen from the second view.
        let second = objects.second_view.map(|s| (Arc::new(s), s));
        let mut second_world = WorldLists::default();
        if let Some(path) = map
            && self.model(vfs, renderer, path)
        {
            let shine = post
                .filter(|p| p.rays.mirrors && p.broken_screen.is_none())
                .and_then(|_| self.shine(renderer, path, actors, scene))
                .map(|(to, op)| {
                    ops.insert(0, op);
                    to
                });
            map_world = self.map_lists(
                vfs,
                renderer,
                objects,
                path,
                scene,
                &MapView {
                    viewport,
                    anisotropy,
                    plain_passes: msaa > 1,
                    water: water_targets,
                    receivers: receivers.as_ref(),
                    shine,
                    main: true,
                },
            );
            // PhyreScene::renderWorldToTexture (66b560): once for each time it is asked for.
            if let Some(ask) = objects.world_texture
                && self.world_texture_asked != Some(ask)
                && let Some(target) = self.world_target(renderer)
            {
                let seen = from_above(&ask, objects.shadow.map_or(0, |s| s.map_id), scene);
                let side = WORLD_TEXTURE_SIDE as f32;
                let lists = self.map_lists(
                    vfs,
                    renderer,
                    objects,
                    path,
                    &seen,
                    &MapView {
                        viewport: [0.0, 0.0, side, side, 0.0, 1.0],
                        anisotropy,
                        plain_passes: true,
                        water: None,
                        receivers: receivers.as_ref(),
                        shine: None,
                        main: false,
                    },
                );
                // (No depth target: the later draw over the earlier.)
                world_texture_ops.extend([
                    GameOp::SetTargets { colors: vec![TargetRef::Target(target)], depth: None },
                    GameOp::ClearColor(TargetRef::Target(target), [0.0, 0.0, 0.0, 1.0]),
                ]);
                world_texture_ops.extend(super::order::world(vec![lists.opaque]).into_iter().flatten());
                world_texture_ops.extend(super::order::world(vec![lists.see_through]).into_iter().flatten());
                self.world_texture_asked = Some(ask);
            }
        }
        if objects.world_texture.is_none() {
            self.world_texture_asked = None;
        }
        for &(path, place) in objects.models {
            if !self.model(vfs, renderer, path) {
                continue;
            }
            let model = self.models[path].clone().expect("loaded above");
            for mesh in &model.meshes {
                let source = &model.model.meshes[mesh.source];
                let world = place * Mat4::from_cols_array(&source.world);
                let object = object_values(world, scene.view, scene.projection);
                let seen = seen.clone();
                let values: Arc<Values> =
                    Arc::new(move |name: &str| seen.value(name).or_else(|| object(name)));
                let (mut solid, mut later) = (Vec::new(), Vec::new());
                for seg in &mesh.segments {
                    let fseg = &source.segments[seg.source];
                    let Some(material) = source.materials.get(fseg.material as usize) else { continue };
                    let Some((pass, transparent)) = self.programs.main_pass(vfs, model.game, material) else {
                        continue;
                    };
                    post_pass_gap(&mut self.reported, &pass, path);
                    let overrides = Overrides::default();
                    let draws = segment_draws(
                        vfs,
                        renderer,
                        &mut self.programs,
                        &model,
                        mesh,
                        seg,
                        &pass,
                        0,
                        &values,
                        anisotropy,
                        viewport,
                        &overrides,
                    );
                    let draws = draws.into_iter().map(|d| GameOp::Draw(Box::new(d)));
                    if transparent { later.extend(draws) } else { solid.extend(draws) }
                }
                let bounds = (source.bounds_min, source.bounds_size);
                main_world.add(
                    scene.view,
                    world,
                    source,
                    bounds,
                    false,
                    solid,
                    later,
                    &mut self.reported,
                    path,
                );
            }
        }
        // The frame's own vertex bytes (the cloth segments' streams, then the effects' meshes).
        super::parts::part("characters");
        let mut transient: Vec<u8> = vec![0; super::model::NO_STREAM_BYTES];
        // The characters drawn apart from the scene (their cluster in the scene's second world): their opaque
        // and see-through draws are kept for the post chain, which places them.
        let apart = post.is_some_and(|p| p.characters_after_blur || p.characters_by_situation);
        let by_situation = post.is_some_and(|p| p.characters_by_situation);
        // The characters of other draw situations than 0 then: body by body, what they draw in the two passes
        // (processVFXDrawEvent 666e40's case 0 → 6673b0: each body's instances in pass Opaque, then in Transparent).
        let mut situations: Vec<(u8, [Vec<GameOp>; 2])> = Vec::new();
        // The Z pre-pass's draws (651070), in the characters' order.
        let mut z_pre_ops: Vec<GameOp> = Vec::new();
        // The effects' copies of bodies (VFX draw event 5), by the place of each one's event among the effects.
        let body_copies: Vec<(usize, aerugo_sim::ppp::vfx::BodyCopy, Mat4)> = objects
            .vfx
            .iter()
            .enumerate()
            .filter_map(|(i, m)| {
                // 63c3e0 → 66d810 on every mesh instance, whatever part it is of: x and y of each column negated.
                let flip = Mat4::from_scale(Vec3::new(-1.0, -1.0, 1.0));
                Some((i, m.body_copy?, flip * Mat4::from_cols_array(&m.world)))
            })
            .collect();
        let mut copy_ops: HashMap<usize, CopyOps> = HashMap::new();
        // The effects' specular slots (VFX draw event 4, renderCorrespondSpecular 6c59c0): their bodies' draws in
        // the slots' passes, by the place of each slot's event among the effects.
        let specular_slots: Vec<(usize, &aerugo_sim::ppp::vfx::Specular)> =
            objects.vfx.iter().enumerate().filter_map(|(i, m)| Some((i, m.specular.as_deref()?))).collect();
        // The effects' PS2Lighting slots (VFX draw event 3, hasDrawWithPS2Lighting 6e5a40): their bodies' meshes in
        // PS2Lighting with the slot's eight values, by the place of each slot's event; the body hidden from the
        // scene's own draw (6e5c90: graphicCharacterInstanceSetVisible 0).
        let ps2_slots: Vec<(usize, &aerugo_sim::ppp::Ps2LightDraw)> =
            objects.vfx.iter().enumerate().filter_map(|(i, m)| Some((i, m.ps2_light.as_deref()?))).collect();
        let mut body_ops: HashMap<usize, Vec<GameOp>> = HashMap::new();
        // What the rays meet: the map's things, then each body with its bones.
        let rays =
            post.map(|p| p.rays).filter(|r| r.any() && post.is_some_and(|p| p.broken_screen.is_none()));
        let mut ray_instances = match (rays, map) {
            (Some(_), Some(path)) => self.map_rays(vfs, renderer, objects, path),
            _ => Vec::new(),
        };
        let mut ray_bodies: Vec<RayBody> = Vec::new();
        for a in actors {
            let ps2_lit = ps2_slots.iter().any(|(_, d)| Some(d.body) == a.body);
            let mut body_situation: [Vec<GameOp>; 2] = Default::default();
            if !self.model(vfs, renderer, a.path) {
                continue;
            }
            let model = self.models[a.path].clone().expect("loaded above");
            let placed = instance_worlds(&model.model.meshes, &a.parts, a.all_skinned, a.world);
            let body = Arc::new(BodyValues {
                material: a.material,
                shade: a.shade,
                point_light: a.point_light,
                hsv_scale: a.hsv_scale,
                bone_params: a.bone_params.to_vec(),
                light,
            });
            let mut ray_body = rays.filter(|_| !a.only_effects && a.material[3] > 0.5).and_then(|_| {
                let made = super::rays::of_model(vfs, renderer, &mut self.programs, &model, true);
                let mesh = made.body?;
                Some(RayBody { mesh, bones: vec![None; made.places.len()], made })
            });
            for (mesh_at, mesh) in model.meshes.iter().enumerate() {
                let source = &model.model.meshes[mesh.source];
                let world =
                    placed[mesh.source].unwrap_or_else(|| a.world * Mat4::from_cols_array(&source.world));
                let object = Arc::new(object_values(world, scene.view, scene.projection));
                let joints = mesh.skeleton.as_ref().map(|sk| Arc::new(sk.world(&(a.pose)(mesh.source, sk))));
                // The Z pre-pass (651070, over every visible character whatever its world): the instance draws
                // its pass ZPrePass before the main world's see-through pass when one of its materials, in
                // order, has the switch ADDITIONAL_ZPREPASS and is swapped to FakeTransparent (a fading one's:
                // 651400), no material up to it has BUILT_IN_ZPREPASS, and the event is not 0x180.
                let mut z_pre = false;
                // (An effect's swapped materials: the model's with that effect.)
                let swapped = a.surface.and_then(|s| s.effect).map(|effect| {
                    let mut list = source.materials.clone();
                    list.iter_mut().for_each(|m| effect.clone_into(&mut m.effect));
                    list
                });
                let materials = swapped.as_deref().unwrap_or(&source.materials);
                if objects.shadow.map(|s| s.event) != Some(0x180) {
                    for (m, material) in materials.iter().enumerate() {
                        let (additional, built_in) = self.programs.z_pre_switches(vfs, model.game, material);
                        if built_in {
                            break;
                        }
                        let fades = |s: &aerugo_formats::mesh::Segment| {
                            let own =
                                usize::try_from(s.part).ok().and_then(|p| a.parts_alpha.get(p).copied());
                            s.material as usize == m && (a.material[3] < 1.0 || own.is_some_and(|v| v < 1.0))
                        };
                        let tinted =
                            a.hsv_pass && self.programs.hsv_pass(vfs, model.game, material, 3).is_some();
                        if additional
                            && !tinted
                            && source.segments.iter().any(fades)
                            && self.programs.fading_pass(vfs, model.game, material, 3).is_some()
                        {
                            z_pre = true;
                            break;
                        }
                    }
                }
                let (mut solid, mut later) = (Vec::new(), Vec::new());
                let (mut second_solid, mut second_later) = (Vec::new(), Vec::new());
                let (mut post_solid, mut post_later) = (Vec::new(), Vec::new());
                let second_object =
                    second.as_ref().map(|(_, s)| Arc::new(object_values(world, s.view, s.projection)));
                for seg in &mesh.segments {
                    let fseg = &source.segments[seg.source];
                    let hidden = usize::try_from(fseg.part).ok().and_then(|p| a.parts_hidden.get(p).copied());
                    if hidden == Some(true) {
                        continue;
                    }
                    // A part whose alpha was set to 0 (the part alpha setter 82ae30 → 63bc80 with its mark
                    // argument): its segments are marked hidden, and no pass draws them until it is set above 0.
                    if usize::try_from(fseg.part)
                        .ok()
                        .and_then(|p| a.parts_alpha.get(p))
                        .is_some_and(|&v| v == 0.0)
                    {
                        continue;
                    }
                    let Some(material) = materials.get(fseg.material as usize) else { continue };
                    let Some((pass, transparent)) = self.programs.main_pass(vfs, model.game, material) else {
                        continue;
                    };
                    if post.is_none() {
                        post_pass_gap(&mut self.reported, &pass, a.path);
                    }
                    let own = usize::try_from(fseg.part).ok().and_then(|p| a.parts_alpha.get(p).copied());
                    let own = own.filter(|&v| v < 1.0).map(|v| {
                        let [r, g, b, alpha] = a.material;
                        [r, g, b, v * alpha]
                    });
                    let fading = a.material[3] < 1.0 || own.is_some();
                    let hsv =
                        if a.hsv_pass { self.programs.hsv_pass(vfs, model.game, material, 3) } else { None };
                    let main = pass;
                    let pass: &str = match hsv {
                        Some(p) => p,
                        None if fading => {
                            self.programs.fading_pass(vfs, model.game, material, 3).unwrap_or(&main)
                        }
                        None => &main,
                    };
                    let bones_at = |world: Mat4| {
                        Arc::new(Bones {
                            model: model.clone(),
                            place: (mesh_at, seg.source),
                            joints: joints.clone(),
                            world,
                            made: OnceLock::new(),
                        })
                    };
                    let bones = bones_at(world);
                    // A face material (`m_texAnimID` "Mat_CTA…" with its groups) shows the newest six entries of its
                    // groups' layers, oldest first (only the newest when its effect sets CHR_TEXTURE_ANIMATION_UV):
                    // AnimSampler k takes entry k's texture and layer k = 1; the slots past them show the empty
                    // texture with layer k = 0. Its AnimSamplerState is the manager's clamping sampler.
                    let shown = material.tex_anim_id.contains("Mat_CTA").then(|| {
                        let uv = uv_animation(&mut self.uv_effects, vfs, model.game, &material.effect);
                        face::shown_layers(a.face_layers, &material.tex_anim_id, uv)
                    });
                    let mut overrides =
                        Overrides { effect: a.surface.and_then(|s| s.effect), ..Overrides::default() };
                    shadow_textures(&mut overrides);
                    for (name, file) in a.surface.iter().flat_map(|s| &s.textures) {
                        let texture = runtime_texture(&mut self.swaps, vfs, renderer, file);
                        overrides.textures.push((name, texture.map(ImageRef::Texture)));
                    }
                    // A cloth segment: its cloth stream (the shaders' COLOR1) is the frame's cloth places, and
                    // ClothWorld takes them to the world: the body's World × its part's cloth matrix.
                    let mut cloth_stream = None;
                    let mut cloth_world = None;
                    if let Some((part, _)) = fseg.cloth {
                        let data = a.cloth.and_then(|c| {
                            let places =
                                c.segments.iter().find(|s| s.0 == mesh.source && s.1 == seg.source)?;
                            let matrix = c.parts.get(usize::from(part)).copied().flatten()?;
                            Some((&places.3, matrix))
                        });
                        match data {
                            Some((places, matrix)) => {
                                let bytes: Vec<u8> = places
                                    .iter()
                                    .flat_map(|p| [p[0], p[1], p[2], 1.0])
                                    .flat_map(f32::to_le_bytes)
                                    .collect();
                                while !transient.len().is_multiple_of(16) {
                                    transient.push(0);
                                }
                                let at = transient.len() as u64;
                                transient.extend_from_slice(&bytes);
                                cloth_stream = Some(("Color", at, 16));
                                cloth_world = Some(a.world * Mat4::from_cols_array(&matrix));
                            }
                            // No frame of the cloth (a body's first draw, or a part without cloth data): the stream
                            // is all zero, which leaves every vertex skinned (the original clears the buffers
                            // before the cloth's first frame, 8314c0, and a stream it does not bind reads as zeros).
                            // A model whose cloth could not be read was reported then.
                            None => {
                                cloth_stream = Some(("Color", 0, 0));
                            }
                        }
                    }
                    if let Some(b) = &mut ray_body
                        && let Some(k) = b.made.places.iter().position(|p| *p == (mesh_at, seg.source))
                    {
                        let places = fseg.cloth.zip(a.cloth).and_then(|(_, c)| {
                            c.segments.iter().find(|s| s.0 == mesh.source && s.1 == seg.source)
                        });
                        b.bones[k] = Some((bones.clone(), places.map(|s| s.3.clone()).zip(cloth_world)));
                    }
                    overrides.streams.extend(cloth_stream);
                    if let Some(shown) = &shown {
                        for (k, slot) in ANIM_SAMPLERS.into_iter().enumerate() {
                            let path =
                                shown.get(k).zip(a.face).and_then(|(l, f)| f.texture(l.sprite, l.frame));
                            let texture =
                                path.and_then(|p| runtime_texture(&mut self.swaps, vfs, renderer, p));
                            overrides.textures.push((slot, texture.map(ImageRef::Texture)));
                        }
                        overrides.samplers.push(("AnimSamplerState", ANIMATION_SAMPLER));
                    }
                    let shown = shown.map(|l| LayerPlaces::new(&l, a.face));
                    let values: Arc<Values> = {
                        let (seen, object, body) = (seen.clone(), object.clone(), body.clone());
                        let bones = bones.clone();
                        Arc::new(move |name: &str| {
                            own.filter(|_| name == "MaterialColour")
                                .map(|c| Value::Floats(c.to_vec()))
                                .or_else(|| seen.value(name))
                                .or_else(|| object(name))
                                .or_else(|| shown.as_ref().and_then(|l| l.value(name)))
                                .or_else(|| body.value(name, &bones))
                                .or_else(|| receivers.and_then(|r| r.value(name)))
                                .or_else(|| {
                                    (name == "ClothWorld").then_some(cloth_world).flatten().map(Value::Matrix)
                                })
                        })
                    };
                    for &(at, copy, copy_world) in
                        body_copies.iter().filter(|(_, c, _)| Some(c.body) == a.body)
                    {
                        let copy_world = match placed[mesh.source] {
                            Some(part) if copy.parts => copy_world * a.world.inverse() * part,
                            _ => copy_world,
                        };
                        let object = object_values(copy_world, scene.view, scene.projection);
                        let copy_bones = bones_at(copy_world);
                        let values = values.clone();
                        let copy_values: Arc<Values> = Arc::new(move |name: &str| match name {
                            "MaterialColour" => Some(Value::Floats(vec![1.0, 1.0, 1.0, copy.alpha])),
                            "BoneTransforms" => copy_bones.value(),
                            "clipPlane" if copy.cut.is_some() => copy.cut.map(|c| Value::Floats(c.to_vec())),
                            _ => object(name).or_else(|| values(name)),
                        });
                        // (63b810 → 651400: an alpha below 1 swaps the Transparent pass for FakeTransparent, as a
                        // fading body's, and 1 puts it back.)
                        let faded = (copy.alpha < 1.0 && hsv.is_none())
                            .then(|| self.programs.fading_pass(vfs, model.game, material, 3))
                            .flatten();
                        let first = hsv.or(faded).unwrap_or(&main).to_owned();
                        let late = transparent || copy.alpha < 1.0 || hsv.is_some();
                        let post = self.programs.cluster(model.game, &material.effect).is_some_and(|c| {
                            self.programs.has_pass(vfs, &c, "postTransparent", 3, 0)
                                || self.programs.has_pass(vfs, &c, "postTransparent", 0, 0)
                        });
                        let CopyOps(lists) = copy_ops.entry(at).or_default();
                        let passes = (!first.starts_with("post")).then_some((usize::from(late), first));
                        let passes: Vec<_> = if copy.depth_only {
                            let has = self
                                .programs
                                .cluster(model.game, &material.effect)
                                .is_some_and(|c| self.programs.has_pass(vfs, &c, "ZPrePass", 3, 0));
                            has.then(|| (0, "ZPrePass".to_owned())).into_iter().collect()
                        } else if copy.cut.is_some() {
                            // All its instances in TransparentClipY, then all again. (The culling asked for before
                            // each, 5bb2e0, is the renderer's own state for its plain draws: a shader's pass binds the
                            // state it brings, 59ad20.)
                            const CUT: &str = "TransparentClipY";
                            let has = self.programs.cluster(model.game, &material.effect).is_some_and(|c| {
                                self.programs.has_pass(vfs, &c, CUT, 3, 0)
                                    || self.programs.has_pass(vfs, &c, CUT, 0, 0)
                            });
                            if has { vec![(0, CUT.to_owned()), (1, CUT.to_owned())] } else { Vec::new() }
                        } else {
                            passes
                                .into_iter()
                                .chain(post.then(|| (2, "postTransparent".to_owned())))
                                .collect()
                        };
                        for (list, pass) in passes {
                            let drawn = segment_draws(
                                vfs,
                                renderer,
                                &mut self.programs,
                                &model,
                                mesh,
                                seg,
                                &pass,
                                3,
                                &copy_values,
                                anisotropy,
                                viewport,
                                &overrides,
                            );
                            lists[list].extend(drawn.into_iter().map(|d| GameOp::Draw(Box::new(d))));
                        }
                    }
                    for &(at, slot) in specular_slots.iter().filter(|(_, s)| Some(s.body) == a.body) {
                        let pass = slot.pass();
                        let has = self.programs.cluster(model.game, &material.effect).is_some_and(|c| {
                            self.programs.has_pass(vfs, &c, pass, 3, 0)
                                || self.programs.has_pass(vfs, &c, pass, 0, 0)
                        });
                        body_ops.entry(at).or_default();
                        if !has {
                            continue;
                        }
                        // The slot's parameters (modes 3 to 5 set them here, 6c5ec0; 0 and 1 as the effect asked,
                        // 6c6390 / 6c6c30): its texture on SpecularMapSampler and SpecularMapSamplerState, both
                        // with the scene's linear sampler (getLinearSampler(1) 65e050: +0xfaa8),
                        // SpecularUvOffset, Specular_SpecialMat1, Specular_SpecialVector1 / 2 and
                        // Specular_SpecialFloat1.
                        let mut slot_overrides = overrides.clone();
                        let parameters = matches!(slot.mode, 0 | 1 | 3..=5);
                        let given = &slot.parameters;
                        if parameters {
                            let texture = runtime_texture(&mut self.swaps, vfs, renderer, &slot.file);
                            slot_overrides
                                .textures
                                .push(("SpecularMapSampler", texture.map(ImageRef::Texture)));
                            slot_overrides.samplers.push(("SpecularMapSamplerState", LINEAR_SAMPLER));
                        }
                        let (given, values) = (*given, values.clone());
                        let slot_values: Arc<Values> = Arc::new(move |name: &str| {
                            parameters
                                .then(|| match name {
                                    "SpecularUvOffset" => Some(Value::Floats(given.uv_offset.to_vec())),
                                    "Specular_SpecialMat1" => {
                                        Some(Value::Matrix(Mat4::from_cols_array(&given.matrix)))
                                    }
                                    "Specular_SpecialVector1" => {
                                        given.vector1.map(|v| Value::Floats(v.to_vec()))
                                    }
                                    "Specular_SpecialVector2" => Some(Value::Floats(given.vector2.to_vec())),
                                    "Specular_SpecialFloat1" => Some(Value::Floats(vec![given.float1])),
                                    "ffxLvMatrix" => {
                                        given.lit.map(|l| Value::Matrix(Mat4::from_cols_array(&l.directions)))
                                    }
                                    "ffxLcMatrix" => {
                                        given.lit.map(|l| Value::Matrix(Mat4::from_cols_array(&l.colours)))
                                    }
                                    "MaterialColour" => {
                                        given.lit.map(|l| Value::Floats(vec![1.0, 1.0, 1.0, l.alpha]))
                                    }
                                    _ => None,
                                })
                                .flatten()
                                .or_else(|| values(name))
                        });
                        let slot_draws = segment_draws(
                            vfs,
                            renderer,
                            &mut self.programs,
                            &model,
                            mesh,
                            seg,
                            pass,
                            3,
                            &slot_values,
                            anisotropy,
                            viewport,
                            &slot_overrides,
                        );
                        body_ops
                            .entry(at)
                            .or_default()
                            .extend(slot_draws.into_iter().map(|d| GameOp::Draw(Box::new(d))));
                    }
                    for &(at, d) in ps2_slots.iter().filter(|(_, d)| Some(d.body) == a.body) {
                        const PASS: &str = "PS2Lighting";
                        body_ops.entry(at).or_default();
                        let has = self.programs.cluster(model.game, &material.effect).is_some_and(|c| {
                            self.programs.has_pass(vfs, &c, PASS, 3, 0)
                                || self.programs.has_pass(vfs, &c, PASS, 0, 0)
                        });
                        if !has {
                            continue;
                        }
                        let floats = |v: &[f32]| Some(Value::Floats(v.to_vec()));
                        let (d, values) = (d.clone(), values.clone());
                        let slot_values: Arc<Values> = Arc::new(move |name: &str| {
                            match name {
                                "LvMatrix" => Some(Value::Matrix(Mat4::from_cols_array(&d.lv))),
                                "LcMatrix" => Some(Value::Matrix(Mat4::from_cols_array(&d.lc))),
                                "charlight" => floats(&[d.charlight]),
                                "ffxLvMatrix" => Some(Value::Matrix(Mat4::from_cols_array(&d.ffx_lv))),
                                "ffxLcMatrix" => Some(Value::Matrix(Mat4::from_cols_array(&d.ffx_lc))),
                                "ffxcharlight" => floats(&[d.ffx_charlight]),
                                "ffxshade" => floats(&d.shade),
                                "ambientlt" => floats(&d.ambient),
                                // (63b810: the instance's MaterialColour alpha.)
                                "MaterialColour" => floats(&[1.0, 1.0, 1.0, d.alpha]),
                                _ => None,
                            }
                            .or_else(|| values(name))
                        });
                        let slot_draws = segment_draws(
                            vfs,
                            renderer,
                            &mut self.programs,
                            &model,
                            mesh,
                            seg,
                            PASS,
                            3,
                            &slot_values,
                            anisotropy,
                            viewport,
                            &overrides,
                        );
                        body_ops
                            .entry(at)
                            .or_default()
                            .extend(slot_draws.into_iter().map(|d| GameOp::Draw(Box::new(d))));
                    }
                    if a.only_effects || ps2_lit {
                        continue;
                    }
                    let draws = segment_draws(
                        vfs,
                        renderer,
                        &mut self.programs,
                        &model,
                        mesh,
                        seg,
                        pass,
                        3,
                        &values,
                        anisotropy,
                        viewport,
                        &overrides,
                    );
                    let draws = draws.into_iter().map(|d| GameOp::Draw(Box::new(d)));
                    if z_pre
                        && self
                            .programs
                            .cluster(model.game, &material.effect)
                            .is_some_and(|c| self.programs.has_pass(vfs, &c, "ZPrePass", 3, 0))
                    {
                        let depth_only = segment_draws(
                            vfs,
                            renderer,
                            &mut self.programs,
                            &model,
                            mesh,
                            seg,
                            "ZPrePass",
                            3,
                            &values,
                            anisotropy,
                            viewport,
                            &overrides,
                        );
                        z_pre_ops.extend(depth_only.into_iter().map(|d| GameOp::Draw(Box::new(d))));
                    }
                    // (A fading or tinted material swaps its Transparent pass and is skipped in pass Opaque.)
                    let late = transparent || fading || hsv.is_some();
                    if post.is_some() && pass.starts_with("post") {
                        if pass == "postOpaque" { post_solid.extend(draws) } else { post_later.extend(draws) }
                    } else if late {
                        later.extend(draws)
                    } else {
                        solid.extend(draws)
                    }
                    if let (Some((seen, _)), Some(object)) = (&second, &second_object) {
                        let (seen, object, values) = (seen.clone(), object.clone(), values.clone());
                        let own_colour = own.is_some();
                        let values: Arc<Values> = Arc::new(move |name: &str| {
                            (!(own_colour && name == "MaterialColour"))
                                .then(|| seen.value(name).or_else(|| object(name)))
                                .flatten()
                                .or_else(|| values(name))
                        });
                        let draws = segment_draws(
                            vfs,
                            renderer,
                            &mut self.programs,
                            &model,
                            mesh,
                            seg,
                            pass,
                            3,
                            &values,
                            anisotropy,
                            viewport,
                            &overrides,
                        );
                        let list = if late { &mut second_later } else { &mut second_solid };
                        list.extend(draws.into_iter().map(|d| GameOp::Draw(Box::new(d))));
                    }
                    // A caster of the cascade: its instances' "Shadow" pass from the light, into the advanced map's
                    // inner square.
                    if let (Some(plan), Some(c)) = (&shadow_plan, &a.caster) {
                        for (ci, cascade) in plan.cascades.iter().enumerate() {
                            if !cascade.keys.contains(&c.key) {
                                continue;
                            }
                            let lf = cascade.light;
                            let lit = object_values(world, lf.view, super::shadow::d3d_depth(lf.projection));
                            let camera = super::shadow::camera_values(lf.view, lf.projection);
                            let (seen, body, bones) = (seen.clone(), body.clone(), bones.clone());
                            let values: Arc<Values> = Arc::new(move |name: &str| {
                                lit(name)
                                    .or_else(|| camera(name))
                                    .or_else(|| seen.value(name))
                                    .or_else(|| body.shadow_value(name, &bones))
                                    .or_else(|| {
                                        (name == "ClothWorld")
                                            .then_some(cloth_world)
                                            .flatten()
                                            .map(Value::Matrix)
                                    })
                            });
                            let shadow_overrides = Overrides {
                                streams: cloth_stream.into_iter().collect(),
                                effect: overrides.effect,
                                ..Overrides::default()
                            };
                            let inner = (plan.size - 64) as f32;
                            let draws = segment_draws(
                                vfs,
                                renderer,
                                &mut self.programs,
                                &model,
                                mesh,
                                seg,
                                "Shadow",
                                0,
                                &values,
                                anisotropy,
                                [32.0, 32.0, inner, inner, 0.0, 1.0],
                                &shadow_overrides,
                            );
                            shadow_draws[ci].extend(draws.into_iter().map(|d| GameOp::Draw(Box::new(d))));
                        }
                    }
                    // A caster of the faraway map: its instances' "Shadow" pass from its cell's camera, into
                    // its cell (two texels in), as large as the registration sized it.
                    if let (Some(plan), Some(c)) = (&far_plan, &a.caster) {
                        for (fi, cell) in plan.cells.iter().enumerate().filter(|(_, x)| x.key == c.key) {
                            let lit =
                                object_values(world, cell.view, super::shadow::d3d_depth(cell.projection));
                            let camera = super::shadow::camera_values(cell.view, cell.projection);
                            let (seen, body, bones) = (seen.clone(), body.clone(), bones.clone());
                            let values: Arc<Values> = Arc::new(move |name: &str| {
                                lit(name)
                                    .or_else(|| camera(name))
                                    .or_else(|| seen.value(name))
                                    .or_else(|| body.shadow_value(name, &bones))
                                    .or_else(|| {
                                        (name == "ClothWorld")
                                            .then_some(cloth_world)
                                            .flatten()
                                            .map(Value::Matrix)
                                    })
                            });
                            let shadow_overrides = Overrides {
                                streams: cloth_stream.into_iter().collect(),
                                effect: overrides.effect,
                                ..Overrides::default()
                            };
                            let eighth = (plan.size / 8) as f32;
                            let draws = segment_draws(
                                vfs,
                                renderer,
                                &mut self.programs,
                                &model,
                                mesh,
                                seg,
                                "Shadow",
                                0,
                                &values,
                                anisotropy,
                                [
                                    eighth * cell.column as f32 + 2.0,
                                    // (From the map's bottom, as the engine's viewports count: 58c790.)
                                    plan.size as f32
                                        - (eighth * cell.row as f32 + 2.0)
                                        - cell.texels[1] as f32,
                                    cell.texels[0] as f32,
                                    cell.texels[1] as f32,
                                    0.0,
                                    1.0,
                                ],
                                &shadow_overrides,
                            );
                            far_draws[fi].extend(draws.into_iter().map(|d| GameOp::Draw(Box::new(d))));
                        }
                    }
                }
                // (A character's bounds follow its pose: the hand-off's updateBoundsFromSkeleton.)
                let bounds = mesh
                    .skeleton
                    .as_ref()
                    .zip(joints.as_ref())
                    .and_then(|(sk, j)| sk.bounds_of(j))
                    .unwrap_or((source.bounds_min, source.bounds_size));
                if let Some((_, s)) = &second {
                    let lists = (second_solid, second_later);
                    second_world.add(
                        s.view,
                        world,
                        source,
                        bounds,
                        false,
                        lists.0,
                        lists.1,
                        &mut self.reported,
                        a.path,
                    );
                }
                if by_situation && a.situation != 0 {
                    body_situation[0].append(&mut solid);
                    body_situation[1].append(&mut later);
                    body_situation[1].append(&mut post_later);
                    continue;
                }
                let lists = if apart { &mut apart_world } else { &mut main_world };
                let from = lists.lengths();
                lists.add(scene.view, world, source, bounds, false, solid, later, &mut self.reported, a.path);
                lists.add_post(scene.view, world, source, bounds, false, post_solid, post_later);
                let map_id = objects.shadow.map_or(0, |s| s.map_id);
                if let Some(bias) = depth_bias(map_id, a.path, mesh.source) {
                    lists.bias(from, bias);
                }
            }
            if body_situation.iter().any(|l| !l.is_empty()) {
                situations.push((a.situation, body_situation));
            }
            ray_bodies.extend(ray_body);
        }
        // The pre-rendered layers (6507d0: their own world, pass preTransparentATC, farthest first), with the
        // scene's depth (a layer stands where its z is in the scene's view). 668930 draws them after the main
        // scene draw, or before it under the map-alpha switch.
        let mut layer_ops: Vec<GameOp> = Vec::new();
        if let Some(bg) = &objects.prebg
            && self.model(vfs, renderer, bg.model)
        {
            let model = self.models[bg.model].clone().expect("loaded above");
            let mut shown: Vec<(f32, usize, usize)> = Vec::new();
            for (k, mesh) in model.meshes.iter().enumerate() {
                let source = &model.model.meshes[mesh.source];
                let Some((scene, layer)) = layer_of_mesh(&source.name) else { continue };
                let on = bg.layers.get(layer).is_some_and(|l| !l.hidden && l.material_visible);
                if scene == bg.scene && on {
                    shown.push((source.bounds_min[2], layer, k));
                }
            }
            shown.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (_, layer, k) in shown {
                let mesh = &model.meshes[k];
                let source = &model.model.meshes[mesh.source];
                let told = &bg.layers[layer];
                let ([sx, sy], [mx, my]) = told.node.pixels();
                let world = Mat4::from_translation(Vec3::new(mx, my, 0.0))
                    * Mat4::from_scale(Vec3::new(sx, sy, 1.0))
                    * Mat4::from_cols_array(&source.world);
                let object = Arc::new(object_values(world, Mat4::IDENTITY, bg.projection));
                for seg in &mesh.segments {
                    let fseg = &source.segments[seg.source];
                    let Some(material) = source.materials.get(fseg.material as usize) else { continue };
                    let Some(cluster) = self.programs.cluster(model.game, &material.effect) else {
                        continue;
                    };
                    let pass = match self.programs.has_pass(vfs, &cluster, PREBG_PASS, 0, 0) {
                        true => Arc::from(PREBG_PASS),
                        false => match self.programs.main_pass(vfs, model.game, material) {
                            Some((pass, _)) => pass,
                            None => continue,
                        },
                    };
                    let colour = told.alpha.map(|a| {
                        let c = material.value("MaterialColour").map(<[f32]>::to_vec).unwrap_or_default();
                        let at = |k: usize| c.get(k).copied().unwrap_or(1.0);
                        vec![at(0), at(1), at(2), a as f32 / 128.0]
                    });
                    let (seen, object) = (seen.clone(), object.clone());
                    let values: Arc<Values> = Arc::new(move |name: &str| {
                        colour
                            .clone()
                            .filter(|_| name == "MaterialColour")
                            .map(Value::Floats)
                            .or_else(|| seen.value(name))
                            .or_else(|| object(name))
                    });
                    let swap = bg
                        .animations
                        .and_then(|t| t.texture(&material.tex_anim_id))
                        .and_then(|p| runtime_texture(&mut self.swaps, vfs, renderer, p));
                    let overrides = Overrides {
                        textures: swap
                            .map(|h| ("TextureSampler", Some(ImageRef::Texture(h))))
                            .into_iter()
                            .collect(),
                        ..Overrides::default()
                    };
                    let draws = segment_draws(
                        vfs,
                        renderer,
                        &mut self.programs,
                        &model,
                        mesh,
                        seg,
                        &pass,
                        0,
                        &values,
                        anisotropy,
                        viewport,
                        &overrides,
                    );
                    layer_ops.extend(draws.into_iter().map(|d| GameOp::Draw(Box::new(d))));
                }
            }
        }
        // The main scene draw (64fbb0) and the layers around it (668930). Not drawn here: the scene's extra
        // instance list (66b360) and the dynamic geometry's ground quads (the world they stand in by the
        // map's shadow mode).
        let map_alpha_fast = objects.map_alpha_fast;
        if map_alpha_fast {
            ops.append(&mut layer_ops);
        }
        super::parts::part("effects, order");
        let WorldLists { opaque, see_through: map_see_through, post_opaque, post_see_through } = map_world;
        ops.extend(super::order::world(vec![opaque]).into_iter().flatten());
        // The water's passes, for the post chain to place after the ambient occlusion: pass postOpaque of the map's
        // world, then of the characters' (two monsters'), and pass postTransparent of both, in the order of the
        // see-through passes.
        let main_post = [&mut main_world.post_opaque, &mut main_world.post_see_through].map(std::mem::take);
        let [solid, later] = main_post.map(|l| super::order::world(vec![l]).into_iter().flatten());
        let map_later = super::order::world(vec![post_see_through]).into_iter().flatten();
        let water = super::post::WaterOps {
            mask: super::order::world(vec![post_opaque]).into_iter().flatten().chain(solid).collect(),
            draws: match map_alpha_fast {
                true => map_later.chain(later).collect(),
                false => later.chain(map_later).collect(),
            },
        };
        // The ground quads (the scene's dynamic geometry cluster): with the characters' see-through draws
        // while the cluster is in their world; in its own world they draw after the map's see-through pass in
        // shadow modes 1 and 3 (64fbb0), and, on a mode 0 map with layers while the map-alpha switch is off,
        // after the layers (668930, which moves the cluster there for good).
        let mut ground_own: Vec<GameOp> = Vec::new();
        let mut ground_after_layers = false;
        let mut ground_shadows = super::post::GroundShadows::default();
        // (Not where rays tell the characters' shadows; a painted map has nothing there for them to fall on.)
        if ray_shadows {
            self.shadow.quads.clear();
            ground_mode = None;
        }
        if let Some((mode, faraway)) = ground_mode {
            use super::shadow::GroundWorld;
            let layers = objects.prebg.is_some();
            if mode == 0 && !map_alpha_fast && layers && self.shadow.ground_world == GroundWorld::Characters {
                self.shadow.ground_world = GroundWorld::Own;
            }
            let game = map.map_or(aerugo_formats::Game::Ffx, crate::assets::game_of_path);
            // (Where the ground is drawn, the shadows are laid on it later; a painted map has only the sheets.)
            let drawn = objects.prebg.is_none() && post.is_some_and(|p| p.broken_screen.is_none());
            if drawn && self.shadow.ground_world != GroundWorld::None {
                ground_shadows.map = Some(faraway);
                ground_shadows.casts = std::mem::take(&mut self.shadow.quads);
            }
            let quad_ops = match self.shadow.ground_world {
                GroundWorld::None => Vec::new(),
                _ => self.ground_quad_ops(
                    vfs,
                    renderer,
                    game,
                    faraway,
                    scene,
                    [color, normal, depth],
                    size,
                    anisotropy,
                    &mut transient,
                ),
            };
            match self.shadow.ground_world {
                GroundWorld::Characters if !quad_ops.is_empty() => {
                    let (min, bounds) = super::shadow::GROUND_BOUNDS;
                    let world = Mat4::from_scale(Vec3::new(-1.0, -1.0, 1.0));
                    main_world.see_through.push(super::order::Entry {
                        first: false,
                        order: super::shadow::GROUND_ORDER,
                        depth: super::order::depth(scene.view, world, min, bounds, true),
                        item: quad_ops,
                    });
                }
                GroundWorld::Own if matches!(mode, 1 | 3) => ground_own = quad_ops,
                GroundWorld::Own if mode == 0 && !map_alpha_fast && layers => {
                    ground_own = quad_ops;
                    ground_after_layers = true;
                }
                _ => {}
            }
        }
        let WorldLists { opaque, see_through: main_see_through, .. } = main_world;
        ops.extend(super::order::world(vec![opaque]).into_iter().flatten());
        let map_see_through = super::order::world(vec![map_see_through]).into_iter().flatten();
        let main_see_through = super::order::world(vec![main_see_through]).into_iter().flatten();
        if map_alpha_fast {
            ops.extend(map_see_through);
            ops.append(&mut ground_own);
            ops.append(&mut z_pre_ops);
            ops.extend(main_see_through);
        } else {
            ops.append(&mut z_pre_ops);
            ops.extend(main_see_through);
            ops.extend(map_see_through);
            if !ground_after_layers {
                ops.append(&mut ground_own);
            }
            ops.append(&mut layer_ops);
            ops.append(&mut ground_own);
        }
        // The characters drawn apart: their world's opaque pass, then its see-through pass, then postTransparent.
        let WorldLists { opaque, see_through, post_see_through, .. } = apart_world;
        let mut apart_ops: Vec<GameOp> = super::order::world(vec![opaque]).into_iter().flatten().collect();
        apart_ops.extend(super::order::world(vec![see_through]).into_iter().flatten());
        apart_ops.extend(super::order::world(vec![post_see_through]).into_iter().flatten());
        let WorldLists { opaque, see_through, .. } = second_world;
        let mut second_ops: Vec<GameOp> = super::order::world(vec![opaque]).into_iter().flatten().collect();
        second_ops.extend(super::order::world(vec![see_through]).into_iter().flatten());
        // The advanced map: cleared, the casters drawn, then blurred across (into the temporary map) and back,
        // rectangle by rectangle of the atlas (each in the inner square, 32 texels in).
        if let Some(plan) = &shadow_plan {
            let s = plan.size as f32;
            let mut pre = Vec::new();
            for (ci, cascade) in plan.cascades.iter().enumerate() {
                let (adv, temp) = (cascade.map, cascade.temp);
                pre.extend([
                    GameOp::ClearColor(TargetRef::Target(adv), [0.0; 4]),
                    GameOp::ClearColor(TargetRef::Target(temp), [0.0; 4]),
                    GameOp::SetTargets { colors: vec![TargetRef::Target(adv)], depth: None },
                ]);
                pre.append(&mut shadow_draws[ci]);
                let game = map.map_or(aerugo_formats::Game::Ffx, crate::assets::game_of_path);
                self.post.set_value(
                    "shadowblur",
                    "GaussianBlurBufferSize",
                    Value::Floats(vec![s, s, 0.0, 0.0]),
                );
                self.post.set_value("shadowblur", "OutputScale", Value::Floats(vec![1.0; 4]));
                for (from, to, y) in [(adv, temp, false), (temp, adv, true)] {
                    for (r, blend) in cascade.rects.iter().zip(&cascade.blends) {
                        // (The engine's viewports count from the target's bottom, 58c790, as the rectangles'
                        // texture coordinates do: the drawn rectangle is `s - yy - h` from the top.)
                        let (x, yy, w, h) = (
                            (r[0] + 32) as f32,
                            (r[1] + 32) as f32,
                            (r[2] - r[0]) as f32,
                            (r[3] - r[1]) as f32,
                        );
                        self.post.set_value(
                            "shadowblur",
                            "UvScaleBias",
                            Value::Floats(vec![w / s, h / s, x / s, yy / s]),
                        );
                        let textures = [("ColorBuffer", ImageRef::Target(from))];
                        match (y, blend) {
                            // Mode 4's rectangles at a cascade's edge: the boundary blend (cdec58).
                            (true, Some(b)) => self.post.blend_pass_in(
                                vfs,
                                renderer,
                                &mut self.programs,
                                game,
                                "shadowblur",
                                &textures,
                                TargetRef::Target(to),
                                [x, s - yy - h, w, h],
                                b,
                                scene,
                                anisotropy,
                                &mut transient,
                                &mut pre,
                            ),
                            _ => self.post.pass_in(
                                vfs,
                                renderer,
                                &mut self.programs,
                                game,
                                "shadowblur",
                                if y { "ShadowGaussianBlurY" } else { "ShadowGaussianBlurX" },
                                "shadowblur",
                                &textures,
                                TargetRef::Target(to),
                                None,
                                [x, s - yy - h, w, h],
                                super::post::Shape::Quad,
                                scene,
                                anisotropy,
                                &mut pre,
                            ),
                        }
                    }
                }
            }
            let at = ops
                .iter()
                .position(|o| matches!(o, GameOp::ClearDepth(..)))
                .map_or(0, |i| i.saturating_sub(1));
            ops.splice(at..at, pre);
        }
        // The faraway map (6caee0): its cells cleared, each caster drawn from its cell's camera, then every drawn
        // cell blurred across into the second temporary map and back down into its half-size corner.
        if let Some(plan) = &far_plan {
            let mut pre = vec![
                GameOp::ClearColor(TargetRef::Target(plan.map), [0.0; 4]),
                GameOp::SetTargets { colors: vec![TargetRef::Target(plan.map)], depth: None },
            ];
            log::trace!(
                "faraway map: {} cells, draws {:?}",
                plan.cells.len(),
                far_draws.iter().map(Vec::len).collect::<Vec<_>>()
            );
            for draws in &mut far_draws {
                pre.append(draws);
            }
            let game = map.map_or(aerugo_formats::Game::Ffx, crate::assets::game_of_path);
            let eighth = (plan.size / 8) as f32;
            let whole = (plan.size & !7) as f32;
            self.post.set_value(
                "shadowblur",
                "GaussianBlurBufferSize",
                Value::Floats(vec![whole, whole, 0.0, 0.0]),
            );
            self.post.set_value("shadowblur", "OutputScale", Value::Floats(vec![1.0; 4]));
            for (from, to, y) in [(plan.map, plan.temp, false), (plan.temp, plan.map, true)] {
                for cell in &plan.cells {
                    let (span, x, yy) =
                        (cell.span as f32, eighth * cell.column as f32, eighth * cell.row as f32);
                    self.post.set_value(
                        "shadowblur",
                        "UvScaleBias",
                        Value::Floats(vec![
                            span * eighth / whole,
                            span * eighth / whole,
                            x / whole,
                            yy / whole,
                        ]),
                    );
                    // (Back down: half the cell's side.)
                    let side = if y { (plan.size / 8 / 2 * cell.span) as f32 } else { span * eighth };
                    self.post.pass_in(
                        vfs,
                        renderer,
                        &mut self.programs,
                        game,
                        "shadowblur",
                        if y { "ShadowGaussianBlurY" } else { "ShadowGaussianBlurX" },
                        "shadowblur",
                        &[("ColorBuffer", ImageRef::Target(from))],
                        TargetRef::Target(to),
                        None,
                        [x, plan.size as f32 - yy - side, side, side],
                        super::post::Shape::Quad,
                        scene,
                        anisotropy,
                        &mut pre,
                    );
                }
            }
            let at = ops
                .iter()
                .position(|o| matches!(o, GameOp::ClearDepth(..)))
                .map_or(0, |i| i.saturating_sub(1));
            ops.splice(at..at, pre);
        }
        for (at, n) in objects.vfx.iter().enumerate().filter_map(|(i, m)| Some((i, m.situation?))) {
            let of = situations.iter().filter(|(s, _)| *s == n).flat_map(|(_, lists)| lists.iter().flatten());
            body_ops.entry(at).or_default().extend(of.cloned());
        }
        if !world_texture_ops.is_empty() {
            let at = ops
                .iter()
                .position(|o| matches!(o, GameOp::ClearDepth(..)))
                .map_or(0, |i| i.saturating_sub(1));
            ops.splice(at..at, world_texture_ops);
        }
        for (at, CopyOps(lists)) in copy_ops {
            body_ops.entry(at).or_default().extend(lists.into_iter().flatten());
        }
        // The effects after the scene's transparent draws.
        let frame_copy = self.post.frame_copy(renderer, size, msaa);
        let mut effects = self.vfx.draws(
            vfs,
            renderer,
            &mut self.programs,
            objects.vfx,
            objects.vfx_sort,
            &mut body_ops,
            frame_copy,
            scene,
            viewport,
            anisotropy,
            &mut transient,
            &mut missing,
            objects.texture_video,
            self.world_texture.filter(|_| self.world_texture_asked.is_some()),
        );
        if both_sides {
            for op in ops
                .iter_mut()
                .chain(&mut effects.effects)
                .chain(&mut effects.distortions)
                .chain(&mut apart_ops)
                .chain(&mut second_ops)
            {
                if let GameOp::Draw(d) = op {
                    d.state.raster.cull = 1;
                }
            }
        }
        let game = map.or(objects.models.first().map(|m| m.0)).or(actors.first().map(|a| a.path));
        let game = game.map_or(aerugo_formats::Game::Ffx, crate::assets::game_of_path);
        super::parts::part("post chain");
        match post {
            Some(post) => self.post.run(
                vfs,
                renderer,
                &mut self.programs,
                game,
                (color, normal, depth),
                size,
                msaa,
                output,
                scene,
                post,
                effects,
                apart_ops,
                second_ops,
                water,
                ground_shadows,
                &mut transient,
                &mut ops,
            ),
            None => {
                ops.append(&mut effects.effects);
                if msaa > 1 {
                    ops.push(GameOp::Resolve { src: color, dst: TargetRef::Target(resolved) });
                    ops.push(GameOp::Copy { src: resolved, dst: TargetRef::Output });
                } else {
                    ops.push(GameOp::Copy { src: color, dst: TargetRef::Output });
                }
            }
        }
        for m in missing {
            if self.reported.insert(m.clone()) {
                log::info!("game shaders: nothing supplies {m}");
            }
        }
        let rays = rays.map(|choices| {
            super::parts::part("rays");
            ray_instances.extend(ray_bodies.into_iter().map(RayBody::instance));
            let glows = match choices.magic {
                true => super::rays::glows(objects.vfx),
                false => Vec::new(),
            };
            let main = post.and_then(|p| p.main_light);
            let told = super::rays::told(scene, choices, main, (ray_shadows, scenery_light), &glows);
            Box::new(aerugo_gfx::rays::RayFrame { instances: ray_instances, told })
        });
        super::jobs::flush();
        Some(GameFrame { ops, transient, rays })
    }
}

/// What the faraway map's draw needs (6caee0): the second advanced map, the blur's second temporary, the
/// maps' size and the cells drawn.
struct FarPlan {
    map: TargetHandle,
    temp: TargetHandle,
    size: u32,
    cells: Vec<super::shadow::FarCell>,
}

/// What the advanced map's draw needs: the maps, their size, the light matrices in use, the atlas and the
/// casting bodies.
struct ShadowPlan {
    size: u32,
    cascades: Vec<ShadowCascade>,
}

/// One cascade's draw: its advanced map and blur temporary, its light matrices, its atlas rectangles with
/// their boundary blends (mode 4), and the casting bodies.
struct ShadowCascade {
    map: TargetHandle,
    temp: TargetHandle,
    light: super::shadow::LightFit,
    rects: Vec<[i32; 4]>,
    keys: Vec<usize>,
    blends: Vec<Option<super::shadow::BlendMesh>>,
}

/// A character as the rays meet it: of each of its segments the bones and the cloth (none: it is not to be seen).
struct RayBody {
    mesh: aerugo_gfx::rays::RayMeshHandle,
    made: Arc<super::rays::ModelRays>,
    bones: Vec<Option<(Arc<Bones>, Option<(Vec<[f32; 3]>, Mat4)>)>>,
}

impl RayBody {
    fn instance(self) -> aerugo_gfx::rays::RayInstance {
        use aerugo_gfx::rays::{CHARACTER, Posed, RayInstance};
        let posed = self.bones.into_iter().map(|s| {
            let Some((bones, cloth)) = s else { return Posed { hidden: true, ..Posed::default() } };
            let made = match bones.value() {
                Some(Value::Matrices(m)) => m.iter().map(Mat4::to_cols_array).collect(),
                _ => vec![bones.world.to_cols_array()],
            };
            Posed { bones: made, hidden: false, cloth: cloth.map(|(at, m)| (at, m.to_cols_array())) }
        });
        let world = Mat4::IDENTITY.to_cols_array();
        RayInstance { mesh: self.mesh, world, who: CHARACTER, posed: posed.collect() }
    }
}

/// A segment's bones in the world, made when a draw first asks for them.
struct Bones {
    model: Arc<GameModel>,
    /// The mesh and its segment.
    place: (usize, usize),
    joints: Option<Arc<Vec<[f32; 16]>>>,
    world: Mat4,
    made: OnceLock<Option<Arc<Vec<Mat4>>>>,
}

impl Bones {
    fn value(&self) -> Option<Value> {
        let made = self.made.get_or_init(|| {
            let mesh = &self.model.meshes[self.place.0];
            let segment = &self.model.model.meshes[mesh.source].segments[self.place.1];
            let (skeleton, joints) = mesh.skeleton.as_ref().zip(self.joints.as_ref())?;
            let palette = skeleton.palette(joints, segment);
            Some(Arc::new(palette.iter().map(|m| self.world * Mat4::from_cols_array(m)).collect()))
        });
        made.clone().map(Value::Matrices)
    }
}

/// Values only characters take: their lights, colours and bones.
struct BodyValues {
    material: [f32; 4],
    shade: [f32; 3],
    point_light: aerugo_sim::field::point_lights::BodyLight,
    hsv_scale: Option<[f32; 4]>,
    bone_params: Vec<(String, [f32; 4])>,
    light: Lighting,
}

impl BodyValues {
    /// What the body's own draws take.
    fn value(&self, name: &str, bones: &Bones) -> Option<Value> {
        (name == "hsv_scale")
            .then_some(self.hsv_scale)
            .flatten()
            .map(|v| Value::Floats(v.to_vec()))
            .or_else(|| self.shadow_value(name, bones))
    }

    /// What its draws into the shadow maps take.
    fn shadow_value(&self, name: &str, bones: &Bones) -> Option<Value> {
        let f = |v: &[f32]| Some(Value::Floats(v.to_vec()));
        if let Some((_, v)) = self.bone_params.iter().find(|(n, _)| n == name) {
            return f(v);
        }
        let light = &self.light;
        if let Some(rest) = name.strip_prefix("Light")
            && let Some((i, member)) = rest.split_once('.')
            && let Ok(i) = i.parse::<usize>()
        {
            let (dir, color) = light.lights.get(i)?;
            return match member {
                "m_direction" => f(&to_hd(Vec3::from(*dir)).to_array()),
                "m_colorIntensity" => f(color),
                _ => None,
            };
        }
        match name {
            "BoneTransforms" => bones.value(),
            "MaterialColour" => f(&self.material),
            "CharacterShadeColor" => f(&self.shade),
            "CharacterAmbientLight" => f(&light.ambient),
            "CharacterShadeCoeff" => f(&[light.shade_coeff]),
            "LgtMatVec" => f(&self.point_light.matrices().0),
            "LgtMatClr" => f(&self.point_light.matrices().1),
            _ => None,
        }
    }
}

/// The scale the remaster puts on every map display object's matrix: graphicObjectSetRotation (66db00) builds
/// diag(s, s, s) from the float at b92318 (10.0) and multiplies the part's node matrix by it; the PS2 map load
/// (yiArc_readmem 90f900 → 6426c0 → 66db00) does so for every display object, keyframes (yiKeyFrame_main) and
/// binds (AtelSetBindObject) again whenever they turn one. The map files' nodes carry no scale (all identity).
pub const MAP_OBJECT_SCALE: f32 = 10.0;

/// A map part's world matrix as its display object's keyframes leave it. A rotation replaces the 3×3 part with ten
/// times the three axis rotations in the object's order (X = Rx(−a0), Y = Ry(−a1), Z = Rz(a2); order 0 ZYX, 1 ZXY,
/// 2 YXZ, 3 YZX, 4 XZY, 5 XYZ, each multiplied on the right); a position replaces the translation with
/// (−x, −y, z). Whatever was not set stays.
pub fn posed_world(world: Mat4, pose: &aerugo_sim::field::map_objects::ObjectPose) -> Mat4 {
    let mut w = world;
    if let Some((a, order)) = pose.rotation {
        let (x, y, z) =
            (Mat4::from_rotation_x(-a[0]), Mat4::from_rotation_y(-a[1]), Mat4::from_rotation_z(a[2]));
        let r = match order {
            0 => z * y * x,
            1 => z * x * y,
            2 => y * x * z,
            3 => y * z * x,
            4 => x * z * y,
            5 => x * y * z,
            _ => Mat4::IDENTITY,
        };
        let m = Mat4::from_scale(Vec3::splat(MAP_OBJECT_SCALE)) * r;
        w = Mat4::from_cols(m.x_axis, m.y_axis, m.z_axis, w.w_axis);
    }
    if let Some(p) = pose.position {
        w.w_axis = glam::Vec4::new(-p[0], -p[1], p[2], 1.0);
    }
    w
}

/// What the effects give every material of the map (none while they leave it as it is).
#[derive(Debug, Clone, Copy)]
struct MapColours {
    colour: Option<[f32; 3]>,
    yiq: ([f32; 3], [f32; 3]),
}

impl MapColours {
    fn value(&self, name: &str) -> Option<Value> {
        let four = |v: [f32; 3], w: f32| Some(Value::Floats(vec![v[0], v[1], v[2], w]));
        match name {
            "clrScaleFactor" => self.colour.and_then(|c| four(c, 1.0)),
            "YIQscale" if self.yiq != ([1.0; 3], [0.0; 3]) => four(self.yiq.0, 1.0),
            "YIQshift" if self.yiq != ([1.0; 3], [0.0; 3]) => four(self.yiq.1, 0.0),
            _ => None,
        }
    }
}
