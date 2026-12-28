//! The remaster's post-processing, on its own effects, as its post-process manager runs it after a field
//! scene: resolve, HDAO (depth resolve, buffer generation, blurs, combine), glow (glow map, three blurred levels
//! down and back up, added to the scene), the unsharp mask, SMAA or FXAA, brightness, and the copy to the screen.
//!
//! Each post material keeps its parameter buffer between passes and frames, as Phyre's materials do; a new one
//! starts zeroed. Every pass writes the values the manager's code writes (see the private notes for where each
//! comes from) and draws one of Phyre's fullscreen geometries. (The original clears a copy's target first: the copy covers it.) Between the
//! glow and the unsharp mask come the effects of the moment: the battle transition's broken screen, the motion
//! blur, the radial blur, the distortions, the accumulation.
//!
//! The manager's render (694f10) also holds a colour-correction pass (phyrecolorcorrection.fx over the map's
//! "<level>_ColorCorrection" texture), which the game never draws: its switch (+0x123b0) is set to 0 when the
//! scene is made (6656e0), and only a debug menu nothing opens sets it (698ab0).

use std::collections::HashMap;

use aerugo_formats::Game;
use aerugo_formats::dxbc::ResourceKind;
use aerugo_formats::mesh::SamplerState;
use aerugo_gfx::Renderer;
use aerugo_gfx::TextureHandle;
use aerugo_gfx::game::{
    BufferHandle, GameDraw, GameOp, ImageRef, IndexBinding, SamplerDesc, Stage, TargetDesc, TargetHandle,
    TargetRef, VertexBinding,
};
use aerugo_sim::et::broken_screen::BrokenScreen;
use aerugo_sim::et::draw::RadialBlur;
use aerugo_sim::et::radial_lines::{Layer, RadialLines};
use aerugo_sim::ppp::vfx::FrameEvent;
use aerugo_vfs::Vfs;

use super::model::d3d_sampler;
use super::scene::SceneConstants;
use super::vfx::push_aligned;
use super::{ProgramKey, Programs, Value, render_state};

/// The motion blur's frame: the kept frame blended over this one at the weight (none: not this frame), and the
/// result kept for the next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionBlur {
    pub weight: Option<f32>,
    pub keep: bool,
    /// More pictures than the game's 30 a second: the result goes on from picture to picture (each weighs the kept one
    /// by the time gone by), kept finer than the screen's colours, or the last of a faint trail would never go.
    pub smooth: bool,
}

/// The screen wave of a frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenWave {
    /// The game step it belongs to.
    pub step: u64,
    /// The weight the scene is copied at over the picture the wave holds (none: a plain copy).
    pub copy: Option<f32>,
    /// More pictures than the game's 30 a second: every one takes its copy (its weight already that of the time gone
    /// by). Else the step's first picture does, as the game's one does.
    pub smooth: bool,
    pub grid: std::sync::Arc<[aerugo_sim::field::wave::GridPoint; 81]>,
}

/// What the post chain does this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct PostSettings {
    /// HDAO level: 0 off, 1–3 (6, 12 or 20 rings).
    pub hdao: u32,
    /// Aerugo's own: the full ambient occlusion in its place, and characters' contact shadows.
    pub own_occlusion: bool,
    pub contact_shadows: bool,
    /// The direction towards the characters' strongest light (the scene's space), and the fog's depths.
    pub main_light: Option<[f32; 3]>,
    /// The scene mirrored in its water.
    pub reflections: bool,
    /// What is asked of rays, where the device can.
    pub rays: super::rays::RayChoices,
    /// The map's glow (upper and lower threshold, gain, spread), if it has one.
    pub glow: Option<[f32; 4]>,
    pub unsharp: bool,
    /// SMAA quality 1–4 (0 off).
    pub smaa: u32,
    /// A picture smaller than the window is enlarged with its edges kept (Aerugo's own; else stretched).
    pub upscale: bool,
    /// FXAA, in SMAA's place.
    pub fxaa: bool,
    /// (Brightness setting − 50) / 100.
    pub brightness: f32,
    pub anisotropy: f32,
    /// The screen fades of this frame, in order: colour and alpha, and the blend flags (2 additive, 0x10
    /// subtractive, else normal). The remaster draws them after the post-processing, before the 2D layer.
    pub fades: Vec<([f32; 4], u32)>,
    /// Some magics' fades go over the scene and its effects, before the screen effects (668930 at 66a267).
    pub fades_in_scene: bool,
    /// The accumulation (PhyreScene's frame, after the glow and before the unsharp mask): this frame copies
    /// itself to the history (Sg_AccSetCurrent's capture), and the history is blended over the picture at this
    /// weight (BlendFrame: history × weight + picture × (1 − weight)) while the accumulation is on.
    pub accumulation_capture: bool,
    pub accumulation_blend: Option<f32>,
    /// The last frame is kept for the broken screen; the broken screen while it is drawn (no HDAO, distortions
    /// and unsharp mask then).
    pub keep_last: bool,
    pub broken_screen: Option<std::sync::Arc<BrokenScreen>>,
    pub motion_blur: Option<MotionBlur>,
    /// How strongly the characters' second view lies over the picture, while there is one.
    pub second_view: Option<f32>,
    /// The radial blur, and whether this is the first frame of its run (the frame becomes its last picture
    /// first).
    pub radial_blur: Option<(RadialBlur, bool)>,
    /// PhyreScene::render's order for Scan (668930: magic 0x14 with the characters' cluster in the scene's
    /// second world): the characters are left out of the scene and drawn after the post-process, over the
    /// radial blur, which is drawn there and not at its usual place.
    pub characters_after_blur: bool,
    /// Its order for any other magic then: after the post-process the characters of draw situation 0, the others at
    /// their situations among the effects.
    pub characters_by_situation: bool,
    /// The scene's depth cleared before them and the effects (668930: PhyreScene +3).
    pub clears_depth: bool,
    /// A boss's transition blur, and whether it starts with this frame.
    pub radial_lines: Option<(std::sync::Arc<RadialLines>, bool)>,
    /// The screen wave (the remaster's Distortion, 6c2dc0): the game step it belongs to, the copy it takes of
    /// the scene (plain, or blended over its last picture at a weight), and its 9 × 9 grid's colours and
    /// picture points.
    pub wave: Option<ScreenWave>,
    /// The glow comes after the effects (one magic's), and the frame is kept for the next one's distortions
    /// whether this one has any or not (some magics).
    pub glow_over_effects: bool,
    pub keep_frame: bool,
}

/// The manager's HDAO defaults (constructor): fade-out, then kernel scale, reject radius, accept radius,
/// intensity, blur distance, accept angle (the same for characters and scenery), and edge sharpness.
const HDAO_FADE: f32 = 1.5;
const HDAO: [f32; 6] = [1.0, 0.43, 0.003_12, 0.96, 0.9, 0.98];
const HDAO_EDGE: f32 = 1.0;
const HDAO_BLUR_ITERATIONS: usize = 2;
/// The unsharp mask's defaults: blur distance (pixels of its quarter-size buffer), intensity, threshold.
const USM: [f32; 3] = [1.2, 0.45, 0.04];
/// Glow levels and the factor the up passes scale their spread term by (+0x5c).
const GLOW_LEVELS: usize = 3;
const GLOW_UP_FACTOR: f32 = 1.0;

#[derive(Debug, Clone, Copy)]
struct Targets {
    size: (u32, u32, u32),
    resolved: TargetHandle,
    normal: TargetHandle,
    depth: TargetHandle,
    a: TargetHandle,
    b: TargetHandle,
    usm: TargetHandle,
    /// The ambient occlusion's and SMAA's working pictures, 8 bits a channel as the remaster's: finer ones only cost time.
    occlusion: [TargetHandle; 2],
    edges: TargetHandle,
    weights: TargetHandle,
    /// The accumulation's history, and where a smooth motion blur makes the next one.
    history: TargetHandle,
    next_history: TargetHandle,
    /// The copy of the frame the distortions show, and the frame an effect keeps aside.
    frame_copy: TargetHandle,
    kept_frame: TargetHandle,
    /// The water's: the scene's copy it refracts (the manager's +0xa4 target), and its mask (+0x9c: drawn
    /// with the scene's depth, then resolved).
    water_copy: TargetHandle,
    water_mask: TargetHandle,
    water_mask_ms: TargetHandle,
    /// The frame kept for the broken screen, the radial blur's last picture, and the black the blocks fall before
    /// has its own depth.
    broken: TargetHandle,
    radial: TargetHandle,
    broken_depth: TargetHandle,
    /// The transition blur's: the picture it shows and the one before, the gathered one, a copy at hand.
    lines: [TargetHandle; 4],
    /// The screen wave's own picture (Distortion_colorTarget).
    wave: TargetHandle,
    glow_x: [TargetHandle; GLOW_LEVELS],
    glow_y: [TargetHandle; GLOW_LEVELS],
    smaa_depth: TargetHandle,
}

/// The characters' shadows that are laid on the ground: the picture that holds them, and each one's.
#[derive(Debug, Default)]
pub struct GroundShadows {
    pub map: Option<TargetHandle>,
    pub casts: Vec<super::shadow::GroundQuad>,
}

/// The draws of the water's two passes: pass postOpaque into the mask, pass postTransparent into the scene.
#[derive(Debug, Default)]
pub struct WaterOps {
    pub mask: Vec<GameOp>,
    pub draws: Vec<GameOp>,
}

#[derive(Debug, Clone, Copy)]
struct Geometry {
    tri_pos: BufferHandle,
    tri_uv: BufferHandle,
    quad_pos: BufferHandle,
    quad_uv: BufferHandle,
    smaa_pos: BufferHandle,
    smaa_uv: BufferHandle,
}

/// What a pass draws: its vertex streams (by the semantic they feed; an empty one feeds the rest), its indices'
/// place in the frame's own data, and its count.
#[derive(Debug)]
struct PassMesh<'a> {
    streams: &'a [(&'a str, BufferHandle, u64, u32)],
    index: Option<u64>,
    count: u32,
    topology: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// One triangle over the screen (copies, glow).
    Triangle,
    /// Two triangles (HDAO, unsharp mask, brightness).
    Quad,
    /// SMAA's two triangles, whose texture coordinates run the other way vertically.
    SmaaQuad,
}

/// The post chain's state: targets, Phyre's fullscreen geometry, the SMAA tables and the materials' values.
#[derive(Debug, Default)]
pub struct PostChain {
    targets: Option<Targets>,
    geometry: Option<Geometry>,
    smaa_tables: Option<(Option<TextureHandle>, Option<TextureHandle>)>,
    materials: HashMap<&'static str, HashMap<String, Value>>,
    /// The last frame had distortions, and the frame they show (kept until one asks for another).
    distorted: bool,
    frame_shown: u8,
    /// The transition blur shows its second picture.
    lines_flipped: bool,
    /// The game step the screen wave last took its copy of the scene for.
    wave_step: Option<u64>,
    /// The enlarged picture's targets and their size.
    upscaled: Option<((u32, u32), [TargetHandle; 2])>,
    /// Aerugo's own occlusion's targets, half the picture's size, and their size; the light it and the ground shadows make.
    occluded: Option<((u32, u32), [TargetHandle; 2])>,
    light: Option<((u32, u32), [TargetHandle; 1])>,
    /// The rays' light, half the picture's size: as asked, without grain, and where the points lie.
    ray_light: Option<((u32, u32), [TargetHandle; 3])>,
    /// The depth this picture has already in a target of its own with one value a point: from where, and where.
    plain: Option<[TargetHandle; 2]>,
    /// The water's surface: its depth as drawn, with one value a point, and the picture with what it mirrors.
    surface: Option<((u32, u32, u32), [TargetHandle; 3])>,
}

/// How far Aerugo's own occlusion and its contact shadows reach (the scene's units; a character is about 17 high), and how
/// strong they are.
const OWN_REACH: f32 = 5.0;
const OWN_STRENGTH: f32 = 0.6;
const CONTACT_REACH: f32 = 3.0;
const CONTACT_ON_CHARACTERS: f32 = 0.35;
const CONTACT_ON_SCENERY: f32 = 0.6;

/// How far away what is mirrored in water may be from the place that mirrors it (the scene's units).
const REFLECTED_REACH: f32 = 400.0;

/// A draw again, that writes its depth.
fn with_depth(op: &GameOp) -> Option<GameOp> {
    let GameOp::Draw(d) = op else { return None };
    let mut d = d.clone();
    d.state.depth.write = true;
    Some(GameOp::Draw(d))
}

/// How far below the feet a shadow falls (the scene's units): of who stands on the ground (steps, a slope going down), and of
/// who is in the air.
const FALL_STANDING: f32 = 26.0;
const FALL_IN_THE_AIR: f32 = 120.0;

/// What `cast.comp` is told of a character's shadow, and how many pixels it looks at from the first it is told; none when the
/// shadow cannot be on the screen.
fn cast_scene(
    scene: &SceneConstants,
    c: &super::shadow::GroundQuad,
    (w, h): (u32, u32),
) -> Option<(Vec<u8>, (u32, u32))> {
    use glam::Vec3;
    let half = [c.extent[1] * 0.5, c.extent[0] * 0.5];
    if half[0] <= 0.0 || half[1] <= 0.0 {
        return None;
    }
    let fall = if c.stands { FALL_STANDING } else { FALL_IN_THE_AIR };
    // The part of the screen the space under the character takes.
    let round = half[0].hypot(half[1]);
    let through = scene.projection * scene.view;
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    let mut whole = false;
    for k in 0..8 {
        let side = |bit: i32| if k & bit == 0 { -round } else { round };
        let y = if k & 2 == 0 { c.feet + c.rise } else { c.feet - fall };
        let p = through * Vec3::new(side(1) - c.place[0], y, side(4) + c.place[1]).extend(1.0);
        if p.w <= scene.near {
            whole = true;
            continue;
        }
        let at = [(p.x / p.w * 0.5 + 0.5) * w as f32, (0.5 - p.y / p.w * 0.5) * h as f32];
        (0..2).for_each(|i| (lo[i], hi[i]) = (lo[i].min(at[i]), hi[i].max(at[i])));
    }
    if whole {
        (lo, hi) = ([0.0; 2], [w as f32, h as f32]);
    }
    let first = [lo[0].floor().clamp(0.0, w as f32), lo[1].floor().clamp(0.0, h as f32)];
    let last = [hi[0].ceil().clamp(0.0, w as f32), hi[1].ceil().clamp(0.0, h as f32)];
    let area = ((last[0] - first[0]) as u32, (last[1] - first[1]) as u32);
    if area.0 == 0 || area.1 == 0 {
        return None;
    }
    let p = scene.projection;
    let back = scene.view.inverse().transpose();
    let told = aerugo_gfx::filter::told(&[
        [p.x_axis.x, p.y_axis.y, p.z_axis.x, p.z_axis.y],
        [scene.near, scene.far, first[0], first[1]],
        back.x_axis.to_array(),
        back.y_axis.to_array(),
        back.z_axis.to_array(),
        [c.place[0], c.place[1], c.facing, c.rise],
        [half[0], half[1], c.feet, fall],
        c.uv,
    ]);
    Some((told, area))
}

/// What the occlusion's shader is told of a scene.
fn occlusion_scene(scene: &SceneConstants, s: &PostSettings) -> Vec<u8> {
    let p = scene.projection;
    let seen = |d: [f32; 3], dark: f32| {
        let d = scene.view.transform_vector3(glam::Vec3::from(d)).normalize_or_zero();
        [d.x, d.y, d.z, dark]
    };
    // (A scene without fog: far enough that nothing of it fades.)
    let fog = scene.fog_far > scene.fog_near && scene.fog_far > 0.0;
    let (near, far) = if fog { (scene.fog_near, scene.fog_far) } else { (2000.0, 4000.0) };
    let contact = |dark: f32| if s.contact_shadows { dark } else { 0.0 };
    let main = s.main_light.map_or([0.0; 4], |l| seen(l, contact(CONTACT_ON_CHARACTERS)));
    // (In the order of `occlude.comp`.)
    aerugo_gfx::filter::told(&[
        [p.x_axis.x, p.y_axis.y, p.z_axis.x, p.z_axis.y],
        [scene.near, scene.far, near.max(0.0), far],
        main,
        seen([0.0, 1.0, 0.0], contact(CONTACT_ON_SCENERY)),
        [
            OWN_REACH,
            if s.own_occlusion { OWN_STRENGTH } else { 0.0 },
            CONTACT_REACH,
            std::env::var("AERUGO_SHOW_NORMALS").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0),
        ],
    ])
}

/// Vertex data as the frame's own bytes.
fn vertex_bytes<const N: usize>(v: &[[f32; N]]) -> Vec<u8> {
    v.iter().flatten().flat_map(|f| f.to_le_bytes()).collect()
}

fn floats(v: &[f32]) -> Value {
    Value::Floats(v.to_vec())
}

/// A sampler parameter nobody set: Phyre's default sampler state (wrap mode 0, i.e. clamp; its filters only
/// matter without the anisotropy override).
fn default_sampler() -> SamplerState {
    SamplerState {
        min_filter: 5,
        mag_filter: 1,
        wrap: [0; 3],
        lod_bias: 0.0,
        max_anisotropy: 1.0,
        border: [0; 4],
        flags: 0,
    }
}

impl PostChain {
    pub fn clear(&mut self, renderer: &mut Renderer) {
        self.drop_targets(renderer);
        if let Some(g) = self.geometry.take() {
            for b in [g.tri_pos, g.tri_uv, g.quad_pos, g.quad_uv, g.smaa_pos, g.smaa_uv] {
                renderer.destroy_buffer(b);
            }
        }
        if let Some((a, s)) = self.smaa_tables.take() {
            for h in [a, s].into_iter().flatten() {
                renderer.destroy_texture(h);
            }
        }
    }

    /// The targets for the enlarged picture: between its two passes, and the finished one.
    fn upscale_targets(&mut self, renderer: &mut Renderer, size: (u32, u32)) -> Option<[TargetHandle; 2]> {
        Self::made(&mut self.upscaled, renderer, size)
    }

    fn occlusion_targets(
        &mut self,
        renderer: &mut Renderer,
        (w, h): (u32, u32),
    ) -> Option<[TargetHandle; 2]> {
        Self::made(&mut self.occluded, renderer, (w.div_ceil(2), h.div_ceil(2)))
    }

    /// The light that a picture is multiplied with.
    fn light_target(&mut self, renderer: &mut Renderer, size: (u32, u32)) -> Option<TargetHandle> {
        Self::made(&mut self.light, renderer, size).map(|[t]| t)
    }

    /// Targets of half floats, made when first asked for or when the size is another.
    fn made<const N: usize>(
        kept: &mut Option<((u32, u32), [TargetHandle; N])>,
        renderer: &mut Renderer,
        (width, height): (u32, u32),
    ) -> Option<[TargetHandle; N]> {
        if let Some((size, t)) = *kept {
            if size == (width, height) {
                return Some(t);
            }
            t.into_iter().for_each(|h| renderer.destroy_target(h));
            *kept = None;
        }
        let mut make = || {
            renderer
                .create_target(&TargetDesc { width, height, dxgi_format: 10, samples: 1 })
                .map_err(|e| log::warn!("half float target: {e:#}"))
                .ok()
        };
        let mut t = Vec::with_capacity(N);
        for _ in 0..N {
            t.push(make()?);
        }
        let t: [TargetHandle; N] = t.try_into().ok()?;
        *kept = Some(((width, height), t));
        Some(t)
    }

    fn surface_targets(
        &mut self,
        renderer: &mut Renderer,
        (width, height): (u32, u32),
        msaa: u32,
    ) -> Option<[TargetHandle; 3]> {
        if let Some((size, t)) = self.surface {
            if size == (width, height, msaa) {
                return Some(t);
            }
            t.into_iter().for_each(|h| renderer.destroy_target(h));
            self.surface = None;
        }
        let mut make = |dxgi_format, samples| {
            renderer
                .create_target(&TargetDesc { width, height, dxgi_format, samples })
                .map_err(|e| log::warn!("water surface target: {e:#}"))
                .ok()
        };
        let t = [make(44, msaa)?, make(41, 1)?, make(10, 1)?];
        self.surface = Some(((width, height, msaa), t));
        Some(t)
    }

    fn drop_targets(&mut self, renderer: &mut Renderer) {
        if let Some((_, t)) = self.surface.take() {
            t.into_iter().for_each(|h| renderer.destroy_target(h));
        }
        if let Some((_, t)) = self.ray_light.take() {
            t.into_iter().for_each(|h| renderer.destroy_target(h));
        }
        if let Some((_, [light])) = self.light.take() {
            renderer.destroy_target(light);
        }
        for (_, t) in [self.upscaled.take(), self.occluded.take()].into_iter().flatten() {
            t.into_iter().for_each(|h| renderer.destroy_target(h));
        }
        let Some(t) = self.targets.take() else { return };
        let one = [
            t.resolved,
            t.normal,
            t.depth,
            t.a,
            t.b,
            t.usm,
            t.edges,
            t.weights,
            t.history,
            t.next_history,
            t.frame_copy,
            t.kept_frame,
            t.water_copy,
            t.water_mask,
            t.water_mask_ms,
            t.broken,
            t.radial,
            t.broken_depth,
            t.wave,
            t.smaa_depth,
        ];
        for h in one.into_iter().chain(t.occlusion).chain(t.lines).chain(t.glow_x).chain(t.glow_y) {
            renderer.destroy_target(h);
        }
    }

    /// The targets for a picture of this size. (Each takes memory only once a frame uses it.)
    fn targets(&mut self, renderer: &mut Renderer, w: u32, h: u32, msaa: u32) -> Option<Targets> {
        if let Some(t) = self.targets
            && t.size == (w, h, msaa)
        {
            return Some(t);
        }
        self.drop_targets(renderer);
        let picture = renderer.picture_format();
        let mut make_in = |w: u32, h: u32, f: u32, samples: u32| {
            renderer
                .create_target(&TargetDesc { width: w.max(1), height: h.max(1), dxgi_format: f, samples })
                .map_err(|e| log::warn!("post target: {e:#}"))
                .ok()
        };
        let broken_depth = make_in(w, h, 44, msaa)?;
        let water_mask_ms = make_in(w, h, 28, msaa)?;
        let mut make = |w: u32, h: u32, f: u32| make_in(w, h, f, 1);
        // Glow levels: PLegacyGlowGPUBase::initialize(w·2, h·2) >> 2 for the first, halving after.
        let level = |i: u32| (w / (2 << i), h / (2 << i));
        let mut gx = Vec::new();
        let mut gy = Vec::new();
        for i in 0..GLOW_LEVELS as u32 {
            let (lw, lh) = level(i);
            gx.push(make(lw, lh, picture)?);
            gy.push(make(lw, lh, picture)?);
        }
        let t = Targets {
            size: (w, h, msaa),
            resolved: make(w, h, picture)?,
            normal: make(w, h, 28)?,
            depth: make(w, h, 41)?,
            a: make(w, h, picture)?,
            b: make(w, h, picture)?,
            usm: make(w, h, picture)?,
            occlusion: [make(w, h, 28)?, make(w, h, 28)?],
            edges: make(w, h, 28)?,
            weights: make(w, h, 28)?,
            history: make(w, h, 10)?,
            next_history: make(w, h, 10)?,
            frame_copy: make(w, h, picture)?,
            kept_frame: make(w, h, picture)?,
            water_copy: make(w, h, picture)?,
            water_mask: make(w, h, 28)?,
            water_mask_ms,
            broken: make(w, h, picture)?,
            radial: make(w, h, picture)?,
            broken_depth,
            lines: [make(w, h, picture)?, make(w, h, picture)?, make(w, h, picture)?, make(w, h, picture)?],
            // (The remaster's has 8 bits a channel; many light copies in place of one need finer ones, or a faint
            // trail never goes.)
            wave: make(w, h, 10)?,
            glow_x: [gx[0], gx[1], gx[2]],
            glow_y: [gy[0], gy[1], gy[2]],
            smaa_depth: make(w, h, 44)?,
        };
        self.targets = Some(t);
        Some(t)
    }

    /// The copy of the frame the distortions show.
    pub fn frame_copy(
        &mut self,
        renderer: &mut Renderer,
        size: (u32, u32),
        msaa: u32,
    ) -> Option<TargetHandle> {
        self.targets(renderer, size.0, size.1, msaa).map(|t| t.frame_copy)
    }

    /// The two textures the water's refracting pass reads: the scene's copy and the mask.
    pub fn water_targets(
        &mut self,
        renderer: &mut Renderer,
        size: (u32, u32),
        msaa: u32,
    ) -> Option<(TargetHandle, TargetHandle)> {
        self.targets(renderer, size.0, size.1, msaa).map(|t| (t.water_copy, t.water_mask))
    }

    /// Phyre's fullscreen geometry, as the original's vertex and index buffers hold it.
    fn geometry(&mut self, renderer: &mut Renderer) -> Option<Geometry> {
        if let Some(g) = self.geometry {
            return Some(g);
        }
        let bytes = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
        let mut buf = |data: Vec<u8>, index: bool| renderer.create_buffer(&data, index).ok();
        let g = Geometry {
            tri_pos: buf(bytes(&[-1.0, -1.0, 1.0, 3.0, -1.0, 1.0, -1.0, 3.0, 1.0]), false)?,
            tri_uv: buf(bytes(&[0.0, 0.0, 2.0, 0.0, 0.0, 2.0]), false)?,
            quad_pos: buf(
                bytes(&[
                    -1.0, -1.0, 1.0, 1.0, -1.0, 1.0, -1.0, 1.0, 1.0, 1.0, 1.0, 1.0, -1.0, 1.0, 1.0, 1.0,
                    -1.0, 1.0,
                ]),
                false,
            )?,
            quad_uv: buf(bytes(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.0]), false)?,
            smaa_pos: buf(
                bytes(&[
                    -1.0, -1.0, 1.0, -1.0, 1.0, 1.0, 1.0, -1.0, 1.0, -1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
                    -1.0, 1.0,
                ]),
                false,
            )?,
            smaa_uv: buf(bytes(&[0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0]), false)?,
        };
        self.geometry = Some(g);
        Some(g)
    }

    fn set(&mut self, material: &'static str, name: &str, v: Value) {
        self.materials.entry(material).or_default().insert(name.to_owned(), v);
    }

    /// One pass: `material`'s values (with `textures` by parameter name) drawn with an effect pass into `target`.
    #[allow(clippy::too_many_arguments)]
    fn pass(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        effect: &str,
        pass: &str,
        material: &'static str,
        textures: &[(&str, ImageRef)],
        target: TargetRef,
        depth: Option<TargetHandle>,
        viewport: (u32, u32),
        shape: Shape,
        scene: &SceneConstants,
        anisotropy: f32,
        ops: &mut Vec<GameOp>,
    ) {
        let rect = [0.0, 0.0, viewport.0 as f32, viewport.1 as f32];
        self.pass_in(
            vfs, renderer, programs, game, effect, pass, material, textures, target, depth, rect, shape,
            scene, anisotropy, ops,
        );
    }

    /// A depth with one value a point: the multisampled one through the game's own pass into `to`, or itself.
    #[allow(clippy::too_many_arguments)]
    fn plain_depth(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        from: TargetHandle,
        to: TargetHandle,
        msaa: u32,
        full: (u32, u32),
        scene: &SceneConstants,
        an: f32,
        ops: &mut Vec<GameOp>,
    ) -> TargetHandle {
        if msaa <= 1 {
            return from;
        }
        if self.plain == Some([from, to]) {
            return to;
        }
        self.plain = Some([from, to]);
        self.set("copy", "UvScaleBias", floats(&[1.0, 1.0, 0.0, 0.0]));
        self.pass(
            vfs,
            renderer,
            programs,
            game,
            "copybuffer",
            &format!("ResolveDepthBuffer{msaa}"),
            "copy",
            &[(&format!("DepthBuffer{msaa}"), ImageRef::Target(from))],
            TargetRef::Target(to),
            None,
            full,
            Shape::Triangle,
            scene,
            an,
            ops,
        );
        to
    }

    /// The screen fades (697490, screenfade.fx) into `target` (alpha 0 draws nothing): ScreenFadeColor and the
    /// technique for the blend flags (2 ScreenFadeAdditive, 0x10 ScreenFadeSubtract, else ScreenFade, whose name in
    /// FFX-2 is ScreenFadeBlend).
    #[allow(clippy::too_many_arguments)]
    pub fn screen_fades(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        fades: &[([f32; 4], u32)],
        target: TargetRef,
        size: (u32, u32),
        scene: &SceneConstants,
        anisotropy: f32,
        ops: &mut Vec<GameOp>,
    ) {
        for &(rgba, flags) in fades {
            if rgba[3] == 0.0 {
                continue;
            }
            self.set("fade", "ScreenFadeColor", floats(&rgba));
            let technique = match flags {
                2 => "ScreenFadeAdditive",
                0x10 => "ScreenFadeSubtract",
                _ if game == Game::Ffx2 => "ScreenFadeBlend",
                _ => "ScreenFade",
            };
            self.pass(
                vfs,
                renderer,
                programs,
                game,
                "screenfade",
                technique,
                "fade",
                &[],
                target,
                None,
                size,
                Shape::Quad,
                scene,
                anisotropy,
                ops,
            );
        }
    }

    /// A material's value for later passes.
    pub fn set_value(&mut self, material: &'static str, name: &str, v: Value) {
        self.set(material, name, v);
    }

    /// One pass drawn into the viewport rectangle `rect` (x, y, width, height) of `target` (a fullscreen quad
    /// through that viewport).
    #[allow(clippy::too_many_arguments)]
    pub fn pass_in(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        effect: &str,
        pass: &str,
        material: &'static str,
        textures: &[(&str, ImageRef)],
        target: TargetRef,
        depth: Option<TargetHandle>,
        rect: [f32; 4],
        shape: Shape,
        scene: &SceneConstants,
        anisotropy: f32,
        ops: &mut Vec<GameOp>,
    ) {
        let Some(g) = self.geometry(renderer) else { return };
        let (pos, uv, count) = match shape {
            Shape::Triangle => (g.tri_pos, g.tri_uv, 3),
            Shape::Quad => (g.quad_pos, g.quad_uv, 6),
            Shape::SmaaQuad => (g.smaa_pos, g.smaa_uv, 6),
        };
        let streams = [("TEXCOORD", uv, 0, 8), ("", pos, 0, 12)];
        let mesh = PassMesh { streams: &streams, index: None, count, topology: 4 };
        self.draw_with(
            vfs, renderer, programs, game, effect, pass, material, textures, target, depth, rect, &mesh,
            scene, anisotropy, ops,
        );
    }

    /// The shadow maps' boundary-blend pass (ShadowGaussianBlurY_Adv over a ShadowDynamicMesh): its positions
    /// (WPOS), zero colours, texture coordinates and weights (NORMAL) from the frame's own data.
    #[allow(clippy::too_many_arguments)]
    pub fn blend_pass_in(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        material: &'static str,
        textures: &[(&str, ImageRef)],
        target: TargetRef,
        rect: [f32; 4],
        blend: &super::shadow::BlendMesh,
        scene: &SceneConstants,
        anisotropy: f32,
        transient: &mut Vec<u8>,
        ops: &mut Vec<GameOp>,
    ) {
        let frame = BufferHandle::TRANSIENT;
        let index: Vec<u8> = super::shadow::BlendMesh::INDICES.iter().flat_map(|i| i.to_le_bytes()).collect();
        let streams = [
            ("WPOS", frame, push_aligned(transient, &vertex_bytes(&blend.positions())), 12),
            ("COLOR", frame, push_aligned(transient, &vertex_bytes(&[[0.0f32; 4]; 8])), 16),
            ("TEXCOORD", frame, push_aligned(transient, &vertex_bytes(&blend.uvs())), 8),
            ("NORMAL", frame, push_aligned(transient, &vertex_bytes(&blend.normals())), 12),
        ];
        let mesh = PassMesh {
            streams: &streams,
            index: Some(push_aligned(transient, &index)),
            count: super::shadow::BlendMesh::INDICES.len() as u32,
            topology: 4,
        };
        self.draw_with(
            vfs,
            renderer,
            programs,
            game,
            "shadowblur",
            "ShadowGaussianBlurY_Adv",
            material,
            textures,
            target,
            None,
            rect,
            &mesh,
            scene,
            anisotropy,
            ops,
        );
    }

    /// One pass over a mesh of its own, its sampler parameters Phyre's default sampler state.
    #[allow(clippy::too_many_arguments)]
    fn draw_with(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        effect: &str,
        pass: &str,
        material: &'static str,
        textures: &[(&str, ImageRef)],
        target: TargetRef,
        depth: Option<TargetHandle>,
        rect: [f32; 4],
        mesh: &PassMesh,
        scene: &SceneConstants,
        anisotropy: f32,
        ops: &mut Vec<GameOp>,
    ) {
        let sampler = d3d_sampler(&default_sampler(), anisotropy);
        self.draw_sampled(
            vfs, renderer, programs, game, effect, pass, material, textures, target, depth, rect, mesh,
            scene, sampler, ops,
        );
    }

    /// One pass over a mesh of its own, every sampler parameter bound to `sampler`.
    #[allow(clippy::too_many_arguments)]
    fn draw_sampled(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        effect: &str,
        pass: &str,
        material: &'static str,
        textures: &[(&str, ImageRef)],
        target: TargetRef,
        depth: Option<TargetHandle>,
        rect: [f32; 4],
        mesh: &PassMesh,
        scene: &SceneConstants,
        sampler: SamplerDesc,
        ops: &mut Vec<GameOp>,
    ) {
        let root = match game {
            Game::Ffx => "ffx_data",
            Game::Ffx2 => "ffx-2_data",
        };
        let key = ProgramKey {
            cluster: format!("{root}/gamedata/ps3data/shaders/d3d11/{effect}.fx.phyre"),
            pass: pass.to_owned(),
            shader: 0,
            index: 0,
        };
        let Some(p) = programs.get(vfs, renderer, &key) else { return };
        let values = self.materials.entry(material).or_default().clone();
        let constants = p.constants(&mut |n| values.get(n).cloned().or_else(|| scene.value(n)), &mut |_| ());
        let mut images = Vec::new();
        let mut samplers = Vec::new();
        for (stage, shader) in [(Stage::Vertex, &p.vs), (Stage::Pixel, &p.ps)] {
            for r in &shader.resources {
                match r.kind {
                    ResourceKind::Texture => {
                        if let Some((_, img)) = textures.iter().find(|(n, _)| *n == r.name) {
                            images.push((stage, r.bind_point, *img));
                        }
                    }
                    ResourceKind::Sampler => {
                        samplers.push((stage, r.bind_point, sampler));
                    }
                    _ => {}
                }
            }
        }
        let mut vertex_buffers = Vec::new();
        for e in &p.inputs {
            let found = mesh.streams.iter().find(|s| s.0.is_empty() || e.semantic.eq_ignore_ascii_case(s.0));
            let Some(&(_, buffer, offset, stride)) = found else { continue };
            if !vertex_buffers.iter().any(|v: &VertexBinding| v.slot == e.slot) {
                vertex_buffers.push(VertexBinding { slot: e.slot, buffer, offset, stride });
            }
        }
        ops.push(GameOp::SetTargets { colors: vec![target], depth });
        ops.push(GameOp::Draw(Box::new(GameDraw {
            program: p.handle,
            state: render_state(&p.state),
            topology: mesh.topology,
            vertex_buffers,
            // Phyre's fullscreen draws are not indexed.
            index: mesh.index.map(|offset| IndexBinding {
                buffer: BufferHandle::TRANSIENT,
                offset,
                wide: false,
            }),
            count: mesh.count,
            first: 0,
            base_vertex: 0,
            instances: 1,
            constants: constants.into(),
            images,
            samplers,
            viewport: [rect[0], rect[1], rect[2], rect[3], 0.0, 1.0],
            blend_factor: [1.0; 4],
            sample_mask: u32::MAX,
            stencil_ref: p.state.stencil_ref,
        })));
    }

    /// A pass over a mesh of the caller's: its vertex streams by semantic (an empty one feeds the rest) and
    /// its 16-bit indices, all in the frame's own data.
    #[allow(clippy::too_many_arguments)]
    pub fn mesh_pass_in(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        effect: &str,
        pass: &str,
        material: &'static str,
        textures: &[(&str, ImageRef)],
        target: TargetRef,
        depth: Option<TargetHandle>,
        rect: [f32; 4],
        streams: &[(&str, BufferHandle, u64, u32)],
        index: u64,
        count: u32,
        scene: &SceneConstants,
        anisotropy: f32,
        ops: &mut Vec<GameOp>,
    ) {
        let mesh = PassMesh { streams, index: Some(index), count, topology: 4 };
        self.draw_with(
            vfs, renderer, programs, game, effect, pass, material, textures, target, depth, rect, &mesh,
            scene, anisotropy, ops,
        );
    }

    /// The manager's copy: ColorBuffer and UvScaleBias set, the target cleared, CopyBuffer drawn.
    #[allow(clippy::too_many_arguments)]
    fn copy(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        src: ImageRef,
        dst: TargetRef,
        size: (u32, u32),
        scene: &SceneConstants,
        anisotropy: f32,
        ops: &mut Vec<GameOp>,
    ) {
        self.set("copy", "UvScaleBias", floats(&[1.0, 1.0, 0.0, 0.0]));
        self.pass(
            vfs,
            renderer,
            programs,
            game,
            "copybuffer",
            "CopyBuffer",
            "copy",
            &[("ColorBuffer", src)],
            dst,
            None,
            size,
            Shape::Triangle,
            scene,
            anisotropy,
            ops,
        );
    }

    /// BlendFrame into `m`: the history as its base texture, the frame as its target texture (the original draws over
    /// the frame itself and copies it aside first).
    #[allow(clippy::too_many_arguments)]
    fn blend_history(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        m: TargetRef,
        t: &Targets,
        full: (u32, u32),
        weight: f32,
        scene: &SceneConstants,
        an: f32,
        ops: &mut Vec<GameOp>,
    ) {
        let tex = ImageRef::Target;
        self.set("blendframe", "UvScaleBias", floats(&[1.0, 1.0, 0.0, 0.0]));
        self.set("blendframe", "BlendWeight", floats(&[weight]));
        self.pass(
            vfs,
            renderer,
            programs,
            game,
            "blendframe",
            "BlendFrame",
            "blendframe",
            &[("BaseTexture", tex(t.history)), ("TargetTexture", tex(t.resolved))],
            m,
            None,
            full,
            Shape::Triangle,
            scene,
            an,
            ops,
        );
    }

    /// The broken screen over the frame `m`: the black behind it, every block's front with the kept picture, then
    /// every block's shine.
    #[allow(clippy::too_many_arguments)]
    fn broken_screen(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        m: TargetRef,
        t: &Targets,
        full: (u32, u32),
        b: &BrokenScreen,
        scene: &SceneConstants,
        an: f32,
        transient: &mut Vec<u8>,
        ops: &mut Vec<GameOp>,
    ) {
        let depth = Some(t.broken_depth);
        ops.push(GameOp::ClearDepth(t.broken_depth, 1.0, 0, 1));
        self.set("broken", "OutputScale", floats(&[0.0, 0.0, 0.0, b.opacity]));
        self.pass(
            vfs,
            renderer,
            programs,
            game,
            "phyrebrokenscreen",
            "PaintColor",
            "broken",
            &[],
            m,
            depth,
            full,
            Shape::Triangle,
            scene,
            an,
            ops,
        );
        // A block's alpha by the opacity; the shine's colour is its corners' alone.
        let left = 1.0 - b.opacity;
        let alpha = (1.25 - left * left).min(1.0);
        self.set("broken", "OutputScale", floats(&[1.0, 1.0, 1.0, alpha]));
        self.set("broken", "UvScaleBias", floats(&[1.0, 1.0, 0.0, 0.0]));
        let rect = [0.0, 0.0, full.0 as f32, full.1 as f32];
        for (face, pass) in [(0, "ApplyTextureWithColor"), (1, "AdditiveColor")] {
            for p in b.blocks.iter().map(|b| &b[face]) {
                let indices = p.indices();
                if indices.is_empty() {
                    log::error!("GAP: a block of the broken screen with {} corners", p.vertices.len());
                    continue;
                }
                let place: Vec<[f32; 3]> = p.vertices.iter().map(|v| v.place).collect();
                let colour: Vec<[f32; 4]> = p.vertices.iter().map(|v| v.colour).collect();
                let uv: Vec<[f32; 2]> = p.vertices.iter().map(|v| v.uv).collect();
                let index: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
                let frame = BufferHandle::TRANSIENT;
                let streams = [
                    ("COLOR", frame, push_aligned(transient, vertex_bytes(&colour).as_slice()), 16),
                    ("TEXCOORD", frame, push_aligned(transient, vertex_bytes(&uv).as_slice()), 8),
                    ("", frame, push_aligned(transient, vertex_bytes(&place).as_slice()), 12),
                ];
                let mesh = PassMesh {
                    streams: &streams,
                    index: Some(push_aligned(transient, &index)),
                    count: indices.len() as u32,
                    topology: 4,
                };
                self.draw_with(
                    vfs,
                    renderer,
                    programs,
                    game,
                    "phyrebrokenscreen",
                    pass,
                    "broken",
                    &[("ColorBuffer", ImageRef::Target(t.broken))],
                    m,
                    depth,
                    rect,
                    &mesh,
                    scene,
                    an,
                    ops,
                );
            }
        }
    }

    /// A layer of the transition blur: `src` grown about the middle, laid over `dst`.
    #[allow(clippy::too_many_arguments)]
    fn blur_layer(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        src: ImageRef,
        dst: TargetRef,
        full: (u32, u32),
        layer: &Layer,
        scene: &SceneConstants,
        an: f32,
        ops: &mut Vec<GameOp>,
    ) {
        let grown = layer.scale.map(|s| 1.0 / s);
        let bias = [grown[0], grown[1], (1.0 - grown[0]) * 0.5, (1.0 - grown[1]) * 0.5];
        self.set("lines", "OutputScale", floats(&layer.colour));
        self.set("lines", "UvScaleBias", floats(&bias));
        self.pass(
            vfs,
            renderer,
            programs,
            game,
            "phyreblur",
            "ApplyBuffer",
            "lines",
            &[("ColorBuffer", src)],
            dst,
            None,
            full,
            Shape::Triangle,
            scene,
            an,
            ops,
        );
    }

    /// A boss's transition blur over the frame `m`: the frame gathered (growing) into its own picture, that with
    /// the lines added and the last picture over it, then shown.
    #[allow(clippy::too_many_arguments)]
    fn radial_lines(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        m: TargetRef,
        t: &Targets,
        full: (u32, u32),
        b: &RadialLines,
        fresh: bool,
        scene: &SceneConstants,
        an: f32,
        transient: &mut Vec<u8>,
        ops: &mut Vec<GameOp>,
    ) {
        let tex = ImageRef::Target;
        self.lines_flipped = !self.lines_flipped;
        let flip = usize::from(self.lines_flipped);
        let (front, back, gathered, copy) = (t.lines[flip], t.lines[1 - flip], t.lines[2], t.lines[3]);
        if fresh {
            for dst in [gathered, back, front] {
                let dst = TargetRef::Target(dst);
                self.copy(vfs, renderer, programs, game, tex(t.resolved), dst, full, scene, an, ops);
            }
        }
        // The layers' sources are copied aside first, as the original draws them.
        let copied = TargetRef::Target(copy);
        self.copy(vfs, renderer, programs, game, tex(t.resolved), copied, full, scene, an, ops);
        let into = TargetRef::Target(gathered);
        self.blur_layer(vfs, renderer, programs, game, tex(copy), into, full, &b.layers[0], scene, an, ops);
        self.copy(vfs, renderer, programs, game, tex(gathered), copied, full, scene, an, ops);
        let mut place = Vec::new();
        let mut colour = Vec::new();
        let mut uv = Vec::new();
        for (p, c, u) in b.corners() {
            place.extend(p);
            colour.extend(c);
            uv.extend(u);
        }
        let frame = BufferHandle::TRANSIENT;
        let streams = [
            ("COLOR", frame, push_aligned(transient, &vertex_bytes(&colour)), 16),
            ("TEXCOORD", frame, push_aligned(transient, &vertex_bytes(&uv)), 8),
            ("", frame, push_aligned(transient, &vertex_bytes(&place)), 12),
        ];
        let mesh = PassMesh { streams: &streams, index: None, count: place.len() as u32, topology: 2 };
        let grown = b.layers[1].scale.map(|s| 1.0 / s);
        let bias = [grown[0], grown[1], (1.0 - grown[0]) * 0.5, (1.0 - grown[1]) * 0.5];
        self.set("lines", "OutputScale", floats(&b.layers[1].colour));
        self.set("lines", "UvScaleBias", floats(&bias));
        let shown = TargetRef::Target(front);
        self.draw_with(
            vfs,
            renderer,
            programs,
            game,
            "phyreblur",
            "ApplyBufferWithColor",
            "lines",
            &[("ColorBuffer", tex(copy))],
            shown,
            None,
            [0.0, 0.0, full.0 as f32, full.1 as f32],
            &mesh,
            scene,
            an,
            ops,
        );
        self.copy(vfs, renderer, programs, game, tex(back), copied, full, scene, an, ops);
        self.blur_layer(vfs, renderer, programs, game, tex(copy), shown, full, &b.layers[2], scene, an, ops);
        let alpha = if b.time > 5.0 { 1.0 - (b.time - 5.0) * 0.25 } else { 1.0 };
        let show = Layer { colour: [1.0, 1.0, 1.0, alpha], scale: [1.0; 2] };
        self.blur_layer(vfs, renderer, programs, game, tex(front), m, full, &show, scene, an, ops);
    }

    /// The screen wave over the frame `m` (Distortion::renderDistortion 6c2dc0; the game draws one picture a
    /// step, each taking its copy: [`ScreenWave::smooth`] has every picture between the steps take one too): the scene
    /// is copied into the wave's own picture — plainly, or (PostProcessManager::copyBuffer 692e90) with
    /// copybuffer's CopyRGBBufferWithAlphaBlend at the weight as its ColorScale's alpha, over what the picture
    /// held — then the frame is cleared and the grid drawn from that picture with phyredistortionshader's
    /// DistortionCopyBuffer. The grid: 81 points at (row / 4 − 1, column / 4 − 1, 1), 64 squares (6c2ca0,
    /// 6c2990).
    #[allow(clippy::too_many_arguments)]
    fn wave(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        m: TargetRef,
        t: &Targets,
        full: (u32, u32),
        wave: &ScreenWave,
        scene: &SceneConstants,
        an: f32,
        transient: &mut Vec<u8>,
        ops: &mut Vec<GameOp>,
    ) {
        let tex = ImageRef::Target;
        let own = TargetRef::Target(t.wave);
        let grid = &wave.grid;
        let new_step = self.wave_step.replace(wave.step) != Some(wave.step);
        if new_step || wave.smooth {
            match wave.copy {
                None => self.copy(vfs, renderer, programs, game, tex(t.resolved), own, full, scene, an, ops),
                Some(weight) => {
                    self.set("copy", "ColorScale", floats(&[1.0, 1.0, 1.0, weight]));
                    self.set("copy", "UvScaleBias", floats(&[1.0, 1.0, 0.0, 0.0]));
                    self.pass(
                        vfs,
                        renderer,
                        programs,
                        game,
                        "copybuffer",
                        "CopyRGBBufferWithAlphaBlend",
                        "copy",
                        &[("ColorBuffer", tex(t.resolved))],
                        own,
                        None,
                        full,
                        Shape::Triangle,
                        scene,
                        an,
                        ops,
                    );
                }
            }
        }
        const SIDE: usize = 9;
        let place: Vec<[f32; 3]> = (0..SIDE * SIDE)
            .map(|k| [(k / SIDE) as f32 * 0.25 - 1.0, (k % SIDE) as f32 * 0.25 - 1.0, 1.0])
            .collect();
        let colour: Vec<[f32; 4]> = grid.iter().map(|p| p.colour).collect();
        let uv: Vec<[f32; 2]> = grid.iter().map(|p| p.uv).collect();
        // 6c2990: each square (its lower corner k = row × 9 + column) as k, k + 10, k + 1 and k, k + 9, k + 10.
        let mut index = Vec::with_capacity(0x180 * 2);
        for k in (0..SIDE - 1).flat_map(|row| (0..SIDE - 1).map(move |column| (row * SIDE + column) as u16)) {
            for i in [k, k + 10, k + 1, k, k + 9, k + 10] {
                index.extend(i.to_le_bytes());
            }
        }
        let frame = BufferHandle::TRANSIENT;
        let streams = [
            ("COLOR", frame, push_aligned(transient, &vertex_bytes(&colour)), 16),
            ("TEXCOORD", frame, push_aligned(transient, &vertex_bytes(&uv)), 8),
            ("", frame, push_aligned(transient, &vertex_bytes(&place)), 12),
        ];
        let mesh = PassMesh {
            streams: &streams,
            index: Some(push_aligned(transient, &index)),
            count: 0x180,
            topology: 4,
        };
        self.set("wave", "UvScaleBias", floats(&[1.0, 1.0, 0.0, 0.0]));
        ops.push(GameOp::ClearColor(m, [0.0; 4]));
        // The material is made new (4e6a40: its parameter buffer zeroed) and only ColorBuffer is set (type 0x42
        // with the Distortion's own sampler state +0x44, min / mag 1, wrap 1 — which Direct3D 11's texture
        // apply 59b3d0 does not bind); ColorBufferState stays unset, so the program binding's sampler slot keeps
        // its null (583f20) and Direct3D's default state samples (no anisotropy override).
        self.draw_sampled(
            vfs,
            renderer,
            programs,
            game,
            "phyredistortionshader",
            "DistortionCopyBuffer",
            "wave",
            &[("ColorBuffer", tex(t.wave))],
            m,
            None,
            [0.0, 0.0, full.0 as f32, full.1 as f32],
            &mesh,
            scene,
            SamplerDesc::default(),
            ops,
        );
    }

    /// The radial blur over the frame `m`: its last picture, scaled about the centre, laid over it.
    #[allow(clippy::too_many_arguments)]
    fn radial_blur(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        m: TargetRef,
        t: &Targets,
        full: (u32, u32),
        b: &RadialBlur,
        scene: &SceneConstants,
        an: f32,
        ops: &mut Vec<GameOp>,
    ) {
        self.set("radial", "OutputScale", floats(&b.colour));
        let [x, y] = b.scale;
        let bias = [(1.0 - 1.0 / x) * b.centre[0], (1.0 - 1.0 / y) * b.centre[1]];
        self.set("radial", "UvScaleBias", floats(&[1.0 / x, 1.0 / y, bias[0], bias[1]]));
        self.pass(
            vfs,
            renderer,
            programs,
            game,
            "phyreblur",
            if b.blend == 2 { "ApplyScratch" } else { "ApplyBuffer" },
            "radial",
            &[("ColorBuffer", ImageRef::Target(t.radial))],
            m,
            None,
            full,
            Shape::Triangle,
            scene,
            an,
            ops,
        );
    }

    /// The glow: the glow map, then the blur loops, added to the scene.
    #[allow(clippy::too_many_arguments)]
    fn glow(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        // The multisampled scene, when the picture is still there.
        color: Option<TargetHandle>,
        t: &Targets,
        scene: &SceneConstants,
        s: &PostSettings,
        msaa: u32,
        ops: &mut Vec<GameOp>,
    ) {
        let (w, h, _) = t.size;
        let full = (w, h);
        let an = s.anisotropy;
        let m = TargetRef::Target(color.unwrap_or(t.resolved));
        let tex = ImageRef::Target;
        if let Some([upper, lower, gain, spread]) = s.glow {
            self.set("glowmap", "UvScaleBias", floats(&[1.0, 1.0, 0.0, 0.0]));
            self.set("glowmap", "FullGlowThreshold", floats(&[upper]));
            self.set("glowmap", "NoGlowThreshold", floats(&[lower]));
            self.pass(
                vfs,
                renderer,
                programs,
                game,
                "phyreglow",
                "GenerateGlowMap",
                "glowmap",
                &[("ColorBuffer", tex(t.resolved))],
                TargetRef::Target(t.b),
                None,
                full,
                Shape::Triangle,
                scene,
                an,
                ops,
            );
            let level = |i: usize| (w / (2 << i), h / (2 << i));
            self.set("glow", "GlowGain", floats(&[gain]));
            // The loops write the level buffer's UvScaleBias (1, 1, 0, 0) with each blur's texture.
            self.set("glow", "UvScaleBias", floats(&[1.0, 1.0, 0.0, 0.0]));
            for i in 0..GLOW_LEVELS {
                let (lw, lh) = level(i);
                let src = if i == 0 { t.b } else { t.glow_y[i - 1] };
                let k = (i + 1) as f32 * spread + 1.0;
                self.set("glow", "GaussianBlurBufferSize", floats(&[lw as f32, lh as f32, 0.0, 0.0]));
                self.set("glow", "GaussianOutputScale", floats(&[k, k, k, 1.0]));
                for (pass, src, dst) in [
                    ("RenderGaussianBlurX", src, t.glow_x[i]),
                    ("RenderGaussianBlurY", t.glow_x[i], t.glow_y[i]),
                ] {
                    self.pass(
                        vfs,
                        renderer,
                        programs,
                        game,
                        "phyreglow",
                        pass,
                        "glow",
                        &[("GlowBuffer", tex(src))],
                        TargetRef::Target(dst),
                        None,
                        (lw, lh),
                        Shape::Triangle,
                        scene,
                        an,
                        ops,
                    );
                }
            }
            for i in (0..GLOW_LEVELS).rev() {
                let (lw, lh) = level(i);
                self.set("glow", "GaussianBlurBufferSize", floats(&[lw as f32, lh as f32, 0.0, 0.0]));
                if i == 0 {
                    self.set("glow", "GaussianOutputScale", floats(&[1.0; 4]));
                }
                self.pass(
                    vfs,
                    renderer,
                    programs,
                    game,
                    "phyreglow",
                    "RenderGaussianBlurX",
                    "glow",
                    &[("GlowBuffer", tex(t.glow_y[i]))],
                    TargetRef::Target(t.glow_x[i]),
                    None,
                    (lw, lh),
                    Shape::Triangle,
                    scene,
                    an,
                    ops,
                );
                let k = if i == 0 { 1.0 } else { GLOW_UP_FACTOR / (2.0 * spread + 1.0) };
                self.set("glow", "GaussianOutputScale", floats(&[k, k, k, 1.0]));
                let (dst, vp) = if i == 0 { (m, full) } else { (TargetRef::Target(t.glow_y[i]), (lw, lh)) };
                self.pass(
                    vfs,
                    renderer,
                    programs,
                    game,
                    "phyreglow",
                    "RenderGaussianBlurYAdditive",
                    "glow",
                    &[("GlowBuffer", tex(t.glow_x[i]))],
                    dst,
                    None,
                    vp,
                    Shape::Triangle,
                    scene,
                    an,
                    ops,
                );
            }
            ops.extend(color.map(|src| match msaa {
                0 | 1 => GameOp::Copy { src, dst: TargetRef::Target(t.resolved) },
                _ => GameOp::Resolve { src, dst: TargetRef::Target(t.resolved) },
            }));
        }
    }

    /// The chain after the scene: `color`, `normal` and `depth` are the scene's multisampled targets.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        game: Game,
        scene_targets: (TargetHandle, TargetHandle, TargetHandle),
        size: (u32, u32),
        msaa: u32,
        output: (u32, u32),
        scene: &SceneConstants,
        s: &PostSettings,
        mut effects: super::vfx::EffectOps,
        mut characters: Vec<GameOp>,
        mut second_view: Vec<GameOp>,
        mut water: WaterOps,
        ground: GroundShadows,
        transient: &mut Vec<u8>,
        ops: &mut Vec<GameOp>,
    ) {
        let (w, h) = size;
        let Some(mut t) = self.targets(renderer, w, h, msaa) else { return };
        let (color, normal_ms, depth_ms) = scene_targets;
        let full = (w, h);
        let an = s.anisotropy;
        let m = TargetRef::Target(color);
        let tex = ImageRef::Target;
        // Without multisampling the scene targets are copied instead of resolved.
        let resolve = |src: TargetHandle, dst: TargetHandle| {
            if msaa > 1 {
                GameOp::Resolve { src, dst: TargetRef::Target(dst) }
            } else {
                GameOp::Copy { src, dst: TargetRef::Target(dst) }
            }
        };
        // Whether the picture is in `t.resolved` alone. The original draws every whole-screen step's result back over the
        // multisampled scene and resolves that, which gives the same picture (all samples of a point are equal):
        // here the step's own target becomes the resolved one, and the scene's gets the picture only when something
        // is to be drawn over it.
        let mut apart = false;
        macro_rules! over_scene {
            () => {
                if std::mem::take(&mut apart) {
                    self.copy(vfs, renderer, programs, game, tex(t.resolved), m, full, scene, an, ops);
                }
            };
        }
        macro_rules! now_in {
            ($target:ident) => {
                std::mem::swap(&mut t.resolved, &mut t.$target);
                apart = true;
            };
        }
        // The broken screen's frame: the last one as it was shown.
        if s.keep_last {
            let kept = TargetRef::Target(t.broken);
            self.set("broken", "OutputScale", floats(&[1.0; 4]));
            self.set("broken", "UvScaleBias", floats(&[1.0, 1.0, 0.0, 0.0]));
            self.pass(
                vfs,
                renderer,
                programs,
                game,
                "phyrebrokenscreen",
                "CopyTexture",
                "broken",
                &[("ColorBuffer", tex(t.resolved))],
                kept,
                None,
                full,
                Shape::Triangle,
                scene,
                an,
                ops,
            );
        }
        ops.push(GameOp::Mark("resolve"));
        self.plain = None;
        ops.push(resolve(color, t.resolved));
        ops.push(resolve(normal_ms, t.normal));
        // Aerugo's own: the characters' shadows on what is drawn beneath them.
        if let Some(map) = ground.map
            && let Some(light) = self.light_target(renderer, full)
        {
            let casts: Vec<_> = ground.casts.iter().filter_map(|c| cast_scene(scene, c, full)).collect();
            if !casts.is_empty() {
                ops.push(GameOp::Mark("ground shadows"));
                let depth = self.plain_depth(
                    vfs, renderer, programs, game, depth_ms, t.depth, msaa, full, scene, an, ops,
                );
                ops.push(GameOp::ClearColor(TargetRef::Target(light), [1.0; 4]));
                for (told, area) in casts {
                    ops.push(GameOp::Filter {
                        filter: aerugo_gfx::filter::Filter::Cast,
                        reads: vec![depth, t.normal, map],
                        dst: light,
                        told,
                        area: Some(area),
                    });
                }
                self.pass(
                    vfs,
                    renderer,
                    programs,
                    game,
                    "hdao",
                    "HDAO_Combine",
                    "hdao",
                    &[("g_aoTex", tex(light)), ("g_mainTex", tex(t.resolved))],
                    TargetRef::Target(t.b),
                    None,
                    full,
                    Shape::Quad,
                    scene,
                    an,
                    ops,
                );
                now_in!(b);
            }
        }
        ops.push(GameOp::Mark("ambient occlusion"));
        // HDAO, after the depth resolve (only with 2, 4 or 8 samples).
        if s.hdao > 0 && s.broken_screen.is_none() && matches!(msaa, 2 | 4 | 8) {
            self.plain_depth(vfs, renderer, programs, game, depth_ms, t.depth, msaa, full, scene, an, ops);
            let rings = match s.hdao {
                1 => 6,
                2 => 12,
                _ => 20,
            };
            self.set("hdao", "g_numRing", Value::Words(vec![rings]));
            for suffix in ["Chr", "Sce"] {
                for (name, value) in [
                    ("g_kernelScale", HDAO[0]),
                    ("g_rejectRadius", HDAO[1]),
                    ("g_acceptRadius", HDAO[2]),
                    ("g_intensity", HDAO[3]),
                    ("g_blurDistance", HDAO[4]),
                    ("g_acceptAngle", HDAO[5]),
                ] {
                    self.set("hdao", &format!("{name}{suffix}"), floats(&[value]));
                }
            }
            self.set("hdao", "g_fadeoutScale", floats(&[HDAO_FADE]));
            self.set("hdao", "g_widthSize", floats(&[w as f32]));
            self.set("hdao", "g_heightSize", floats(&[h as f32]));
            let p = scene.projection;
            let (p00, p11, p02, p12) = (p.col(0).x, p.col(1).y, p.col(2).x, p.col(2).y);
            self.set(
                "hdao",
                "g_ssao_projInfo",
                floats(&[
                    -2.0 / (w as f32 * p00),
                    -2.0 / (h as f32 * p11),
                    (1.0 - p02) / p00,
                    (1.0 + p12) / p11,
                ]),
            );
            self.set("hdao", "g_ssao_edgeSharpness", floats(&[HDAO_EDGE]));
            let quad = Shape::Quad;
            let [ao, other] = t.occlusion;
            self.pass(
                vfs,
                renderer,
                programs,
                game,
                "hdao",
                "HDAO_BufferGen",
                "hdao",
                &[("g_depthTex", tex(t.depth)), ("g_normalTex", tex(t.normal))],
                TargetRef::Target(ao),
                None,
                full,
                quad,
                scene,
                an,
                ops,
            );
            ops.push(GameOp::Mark("occlusion's blur"));
            for _ in 0..HDAO_BLUR_ITERATIONS {
                for (axis, src, dst) in [([1.0, 0.0], ao, other), ([0.0, 1.0], other, ao)] {
                    self.set(
                        "hdao",
                        "g_ssao_mainTex_TexelSize",
                        floats(&[1.0 / w as f32, 1.0 / h as f32, w as f32, h as f32]),
                    );
                    self.set("hdao", "g_ssao_axis", floats(&axis));
                    self.pass(
                        vfs,
                        renderer,
                        programs,
                        game,
                        "hdao",
                        "HDAO_Blur",
                        "hdao",
                        &[("g_mainTex", tex(src)), ("g_normalTex", tex(t.normal))],
                        TargetRef::Target(dst),
                        None,
                        full,
                        quad,
                        scene,
                        an,
                        ops,
                    );
                }
            }
            self.pass(
                vfs,
                renderer,
                programs,
                game,
                "hdao",
                "HDAO_Combine",
                "hdao",
                &[("g_aoTex", tex(ao)), ("g_mainTex", tex(t.resolved))],
                TargetRef::Target(t.b),
                None,
                full,
                quad,
                scene,
                an,
                ops,
            );
            now_in!(b);
        }
        // What the rays bring: the light each point takes.
        if s.rays.light()
            && s.broken_screen.is_none()
            && let (Some([made, softened, places]), Some(lit)) = (
                Self::made(&mut self.ray_light, renderer, (w.div_ceil(2), h.div_ceil(2))),
                self.light_target(renderer, full),
            )
        {
            use aerugo_gfx::rays::RayPass;
            ops.push(GameOp::Mark("rays"));
            let depth = self
                .plain_depth(vfs, renderer, programs, game, depth_ms, t.depth, msaa, full, scene, an, ops);
            let step = |pass, reads: Vec<TargetHandle>, writes, apart| GameOp::Rays {
                pass,
                reads: reads.into_iter().map(ImageRef::Target).collect(),
                writes,
                round: [apart, 0.0, 0.0, 0.0],
            };
            ops.push(step(RayPass::Light, vec![depth, t.normal], vec![made, places], 0.0));
            ops.push(GameOp::Mark("rays' grain"));
            ops.push(step(RayPass::Smooth, vec![made, places], vec![softened], 1.0));
            ops.push(step(RayPass::Smooth, vec![softened, places], vec![made], 2.0));
            ops.push(step(RayPass::Smooth, vec![made, places], vec![softened], 4.0));
            let reads = vec![t.resolved, softened, places, depth, t.normal];
            ops.push(step(RayPass::Apply, reads, vec![lit], 0.0));
            self.copy(vfs, renderer, programs, game, tex(lit), TargetRef::Target(t.b), full, scene, an, ops);
            now_in!(b);
        }
        if (s.own_occlusion || s.contact_shadows)
            && s.broken_screen.is_none()
            && let (Some([made, softened]), Some(light)) =
                (self.occlusion_targets(renderer, full), self.light_target(renderer, full))
        {
            ops.push(GameOp::Mark("own occlusion"));
            let depth = self
                .plain_depth(vfs, renderer, programs, game, depth_ms, t.depth, msaa, full, scene, an, ops);
            use aerugo_gfx::filter::Filter;
            let told = occlusion_scene(scene, s);
            let half = |(filter, reads, dst, told)| GameOp::Filter { filter, reads, dst, told, area: None };
            ops.push(half((Filter::Occlude, vec![depth, t.normal], made, told)));
            ops.push(half((Filter::Soften, vec![made, t.normal], softened, Vec::new())));
            let told = aerugo_gfx::filter::told(&[[scene.near, scene.far, 0.0, 0.0]]);
            ops.push(half((Filter::Spread, vec![softened, t.normal, depth, t.resolved], light, told)));
            // (The game's own last step: the picture times the light.)
            self.pass(
                vfs,
                renderer,
                programs,
                game,
                "hdao",
                "HDAO_Combine",
                "hdao",
                &[("g_aoTex", tex(light)), ("g_mainTex", tex(t.resolved))],
                TargetRef::Target(t.b),
                None,
                full,
                Shape::Quad,
                scene,
                an,
                ops,
            );
            now_in!(b);
        }
        ops.push(GameOp::Mark("water"));
        // The water's own passes (668930 after the ambient occlusion). The delegation of that stage (the map's
        // set-up registers it when a material takes the buffers: 6f54f0 → 6f5420) copies the scene so far
        // into the target the water refracts; the mask target is cleared to 0 and takes pass postOpaque (alpha
        // only) with the scene's depth; pass postTransparent then draws into the scene.
        if !water.mask.is_empty() || !water.draws.is_empty() {
            let copy = TargetRef::Target(t.water_copy);
            self.copy(vfs, renderer, programs, game, tex(t.resolved), copy, full, scene, an, ops);
            ops.push(GameOp::ClearColor(TargetRef::Target(t.water_mask_ms), [0.0; 4]));
            ops.push(GameOp::SetTargets {
                colors: vec![TargetRef::Target(t.water_mask_ms)],
                depth: Some(depth_ms),
            });
            // (Aerugo's own: the same draws once more tell where the water's surface lies.)
            let surface: Vec<GameOp> = match s.reflections && s.broken_screen.is_none() {
                true => water.mask.iter().filter_map(with_depth).collect(),
                false => Vec::new(),
            };
            ops.append(&mut water.mask);
            ops.push(resolve(t.water_mask_ms, t.water_mask));
            over_scene!();
            ops.push(GameOp::SetTargets { colors: vec![m], depth: Some(depth_ms) });
            ops.append(&mut water.draws);
            ops.push(resolve(color, t.resolved));
            if !surface.is_empty()
                && let Some(kept) = self.surface_targets(renderer, full, msaa)
            {
                ops.push(GameOp::Mark("reflections"));
                let [surface_ms, surface_depth, mirrored] = kept;
                ops.push(GameOp::ClearDepth(surface_ms, 1.0, 0, 3));
                ops.push(GameOp::SetTargets {
                    colors: vec![TargetRef::Target(t.water_mask_ms)],
                    depth: Some(surface_ms),
                });
                ops.extend(surface);
                let mut plain = |from, to, chain: &mut PostChain, ops: &mut Vec<GameOp>| {
                    chain.plain_depth(vfs, renderer, programs, game, from, to, msaa, full, scene, an, ops)
                };
                let depth = plain(depth_ms, t.depth, self, ops);
                let water_depth = plain(surface_ms, surface_depth, self, ops);
                let p = scene.projection;
                let up = scene.view.transform_vector3(glam::Vec3::Y).normalize_or_zero();
                let reads = vec![depth, water_depth, t.water_mask, t.water_copy, t.resolved];
                let by_rays = GameOp::Rays {
                    pass: aerugo_gfx::rays::RayPass::Water,
                    reads: reads.iter().copied().map(ImageRef::Target).collect(),
                    writes: vec![mirrored],
                    round: [REFLECTED_REACH, 1.0, 0.0, 0.0],
                };
                let by_screen = GameOp::Filter {
                    filter: aerugo_gfx::filter::Filter::Reflect,
                    reads,
                    dst: mirrored,
                    told: aerugo_gfx::filter::told(&[
                        [p.x_axis.x, p.y_axis.y, p.z_axis.x, p.z_axis.y],
                        [scene.near, scene.far, REFLECTED_REACH, 1.0],
                        up.extend(0.0).to_array(),
                    ]),
                    area: None,
                };
                ops.push(if s.rays.mirrors { by_rays } else { by_screen });
                let to = TargetRef::Target(t.b);
                self.copy(vfs, renderer, programs, game, tex(mirrored), to, full, scene, an, ops);
                now_in!(b);
            }
        }
        ops.push(GameOp::Mark("glow"));
        // The glow, then the effects over it (one magic's the other way round).
        if !s.glow_over_effects {
            self.glow(vfs, renderer, programs, game, (!apart).then_some(color), &t, scene, s, msaa, ops);
        }
        ops.push(GameOp::Mark("characters, effects"));
        if s.clears_depth {
            ops.push(GameOp::ClearDepth(depth_ms, 1.0, 0, 3));
        }
        // Scan's order: BlurEffectEx::render over the scene, then the second world's Opaque and Transparent
        // passes (the characters, with the scene's depth), before the effects' draws.
        if s.characters_after_blur {
            over_scene!();
            if let Some((b, first)) = &s.radial_blur {
                if *first {
                    ops.push(resolve(color, t.resolved));
                    let kept = TargetRef::Target(t.radial);
                    self.copy(vfs, renderer, programs, game, tex(t.resolved), kept, full, scene, an, ops);
                }
                self.radial_blur(vfs, renderer, programs, game, m, &t, full, b, scene, an, ops);
                ops.push(resolve(color, t.resolved));
                let kept = TargetRef::Target(t.radial);
                self.copy(vfs, renderer, programs, game, tex(t.resolved), kept, full, scene, an, ops);
            }
        }
        if !characters.is_empty() {
            over_scene!();
            ops.push(GameOp::SetTargets {
                colors: vec![m, TargetRef::Target(normal_ms)],
                depth: Some(depth_ms),
            });
            ops.append(&mut characters);
            ops.push(resolve(color, t.resolved));
        }
        if !effects.effects.is_empty() {
            over_scene!();
            ops.push(GameOp::SetTargets { colors: vec![m], depth: Some(depth_ms) });
            // (A copy among them: 666e40's kind 1, left out while the accumulation is on or past the distortions' mode 4.)
            let shown = effects.frame_shown.unwrap_or(self.frame_shown);
            let copies = shown <= 4 && s.accumulation_blend.is_none();
            let mut done = 0;
            let before = effects.shows_frame_before.then_some((0, FrameEvent::Copy, true));
            // (A frame is kept aside in any case.)
            let among = std::mem::take(&mut effects.frame_copies)
                .into_iter()
                .map(|(at, event)| (at, event, copies || event == FrameEvent::Keep));
            for (at, event, copies) in before.into_iter().chain(among) {
                ops.extend(effects.effects.drain(..at - done));
                done = at;
                if copies {
                    let (from, to) = match event {
                        FrameEvent::Keep => (t.resolved, t.kept_frame),
                        FrameEvent::ShowKept => (t.kept_frame, t.frame_copy),
                        FrameEvent::Copy | FrameEvent::Sync => (t.resolved, t.frame_copy),
                    };
                    if event != FrameEvent::ShowKept {
                        ops.push(resolve(color, t.resolved));
                    }
                    // (Its colours alone: opaque whatever was drawn.)
                    self.set("copy", "UvScaleBias", floats(&[1.0, 1.0, 0.0, 0.0]));
                    self.set("copy", "ColorScale", floats(&[1.0; 4]));
                    self.pass(
                        vfs,
                        renderer,
                        programs,
                        game,
                        "copybuffer",
                        "CopyRGBBufferWithAlphaBlend",
                        "copy",
                        &[("ColorBuffer", tex(from))],
                        TargetRef::Target(to),
                        None,
                        full,
                        Shape::Triangle,
                        scene,
                        an,
                        ops,
                    );
                    ops.push(GameOp::SetTargets { colors: vec![m], depth: Some(depth_ms) });
                }
            }
            ops.append(&mut effects.effects);
            ops.push(resolve(color, t.resolved));
        }
        if s.glow_over_effects {
            self.glow(vfs, renderer, programs, game, (!apart).then_some(color), &t, scene, s, msaa, ops);
        }
        ops.push(GameOp::Mark("fades, blurs"));
        if s.fades_in_scene && !s.fades.is_empty() {
            over_scene!();
            self.screen_fades(vfs, renderer, programs, game, &s.fades, m, full, scene, an, ops);
            ops.push(resolve(color, t.resolved));
        }
        if let Some(b) = &s.broken_screen {
            over_scene!();
            self.broken_screen(vfs, renderer, programs, game, m, &t, full, b, scene, an, transient, ops);
            ops.push(resolve(color, t.resolved));
        }
        if let Some(MotionBlur { weight: Some(weight), smooth, .. }) = s.motion_blur {
            if smooth {
                let next = TargetRef::Target(t.next_history);
                self.blend_history(vfs, renderer, programs, game, next, &t, full, weight, scene, an, ops);
                std::mem::swap(&mut t.history, &mut t.next_history);
                let shown = TargetRef::Target(t.b);
                self.copy(vfs, renderer, programs, game, tex(t.history), shown, full, scene, an, ops);
            } else {
                let shown = TargetRef::Target(t.b);
                self.blend_history(vfs, renderer, programs, game, shown, &t, full, weight, scene, an, ops);
            }
            now_in!(b);
        }
        if let Some((b, fresh)) = &s.radial_lines {
            over_scene!();
            self.radial_lines(
                vfs, renderer, programs, game, m, &t, full, b, *fresh, scene, an, transient, ops,
            );
            ops.push(resolve(color, t.resolved));
            let kept = TargetRef::Target(t.lines[usize::from(self.lines_flipped)]);
            self.copy(vfs, renderer, programs, game, tex(t.resolved), kept, full, scene, an, ops);
        }
        // (668930: not here for magic 0x14 with the characters apart: drawn above.)
        if let Some((b, first)) = s.radial_blur.as_ref().filter(|_| !s.characters_after_blur) {
            over_scene!();
            if *first {
                ops.push(resolve(color, t.resolved));
                let kept = TargetRef::Target(t.radial);
                self.copy(vfs, renderer, programs, game, tex(t.resolved), kept, full, scene, an, ops);
            }
            self.radial_blur(vfs, renderer, programs, game, m, &t, full, b, scene, an, ops);
            ops.push(resolve(color, t.resolved));
            let kept = TargetRef::Target(t.radial);
            self.copy(vfs, renderer, programs, game, tex(t.resolved), kept, full, scene, an, ops);
        }
        // (668930: Distortion::renderDistortion, not while the broken screen is drawn.)
        if let Some(wave) = s.wave.as_ref().filter(|_| s.broken_screen.is_none()) {
            over_scene!();
            self.wave(vfs, renderer, programs, game, m, &t, full, wave, scene, an, transient, ops);
            ops.push(resolve(color, t.resolved));
        }
        if s.broken_screen.is_some() {
            effects.distortions.clear();
        }
        ops.push(GameOp::Mark("distortions, history"));
        // The distortions, over a copy of the frame: taken anew for the first frame of a run of them and, in
        // mode 0, for every one; with the accumulation on or past mode 4 the copy stays what it is.
        self.frame_shown = effects.frame_shown.unwrap_or(self.frame_shown);
        let distorted = !effects.distortions.is_empty();
        let copies = self.frame_shown <= 4 && s.accumulation_blend.is_none();
        if distorted {
            if copies && (!self.distorted || self.frame_shown == 0) {
                let copy = TargetRef::Target(t.frame_copy);
                self.copy(vfs, renderer, programs, game, tex(t.resolved), copy, full, scene, an, ops);
            }
            over_scene!();
            ops.push(GameOp::SetTargets { colors: vec![m], depth: Some(depth_ms) });
            ops.append(&mut effects.distortions);
            ops.push(resolve(color, t.resolved));
        }
        let keep = copies && (s.keep_frame || distorted && self.frame_shown == 1 && self.distorted);
        self.distorted = distorted;
        // The accumulation. The capture: the frame copied to the history. The blend, while on (the motion blur's
        // render with its history kept): the frame copied aside, then BlendFrame over the frame with the history
        // as its base texture and the copy as its target texture.
        if s.accumulation_capture {
            self.copy(
                vfs,
                renderer,
                programs,
                game,
                tex(t.resolved),
                TargetRef::Target(t.history),
                full,
                scene,
                an,
                ops,
            );
        }
        if let Some(weight) = s.accumulation_blend {
            log::trace!("post: accumulation blend {weight} (capture {})", s.accumulation_capture);
            let blended = TargetRef::Target(t.b);
            self.blend_history(vfs, renderer, programs, game, blended, &t, full, weight, scene, an, ops);
            std::mem::swap(&mut t.resolved, &mut t.b);
        }
        if s.motion_blur.is_some_and(|b| b.keep && !(b.smooth && b.weight.is_some())) {
            let kept = TargetRef::Target(t.history);
            self.copy(vfs, renderer, programs, game, tex(t.resolved), kept, full, scene, an, ops);
        }
        // The frame kept for the next one's distortions (mode 1).
        if keep {
            let copy = TargetRef::Target(t.frame_copy);
            self.copy(vfs, renderer, programs, game, tex(t.resolved), copy, full, scene, an, ops);
        }
        // PhyreScene::RenderMF152Related: the characters alone from the second view, before black but with the scene's depth, and that
        // blended over the frame as a history is.
        if let Some(weight) = s.second_view {
            ops.push(GameOp::ClearColor(m, [0.0; 4]));
            ops.push(GameOp::SetTargets {
                colors: vec![m, TargetRef::Target(normal_ms)],
                depth: Some(depth_ms),
            });
            ops.append(&mut second_view);
            ops.push(resolve(color, t.a));
            let over = Targets { history: t.a, ..t };
            let blended = TargetRef::Target(t.b);
            self.blend_history(vfs, renderer, programs, game, blended, &over, full, weight, scene, an, ops);
            std::mem::swap(&mut t.resolved, &mut t.b);
        }
        ops.push(GameOp::Mark("sharpening"));
        // Unsharp mask: the picture copied down to a quarter, blurred both ways, applied.
        if s.unsharp && s.broken_screen.is_none() {
            let (q1, q2) = ((w / 2, h / 2), (w / 4, h / 4));
            self.copy(
                vfs,
                renderer,
                programs,
                game,
                tex(t.resolved),
                TargetRef::Target(t.glow_x[0]),
                q1,
                scene,
                an,
                ops,
            );
            self.copy(
                vfs,
                renderer,
                programs,
                game,
                tex(t.glow_x[0]),
                TargetRef::Target(t.glow_x[1]),
                q2,
                scene,
                an,
                ops,
            );
            self.set("usm", "intensity", floats(&[USM[1]]));
            self.set("usm", "threshhold", floats(&[USM[2]]));
            for (offsets, src, dst) in [
                ([0.0, USM[0] / q2.1 as f32, 0.0, 0.0], t.glow_x[1], t.glow_y[1]),
                ([USM[0] / q2.0 as f32, 0.0, 0.0, 0.0], t.glow_y[1], t.glow_x[1]),
            ] {
                self.set("usm", "offsets", floats(&offsets));
                self.pass(
                    vfs,
                    renderer,
                    programs,
                    game,
                    "unsharpmask",
                    "USM_Blur",
                    "usm",
                    &[("blur_MainTex", tex(src))],
                    TargetRef::Target(dst),
                    None,
                    q2,
                    Shape::Quad,
                    scene,
                    an,
                    ops,
                );
            }
            self.pass(
                vfs,
                renderer,
                programs,
                game,
                "unsharpmask",
                "USM_Apply",
                "usm",
                &[("apply_MainTex", tex(t.resolved)), ("apply_MainTexBlurred", tex(t.glow_x[1]))],
                TargetRef::Target(t.usm),
                None,
                full,
                Shape::Quad,
                scene,
                an,
                ops,
            );
            std::mem::swap(&mut t.resolved, &mut t.usm);
        }
        ops.push(GameOp::Mark("SMAA"));
        // SMAA (the depth copy pass, with the quality setting).
        if s.smaa > 0 {
            if self.smaa_tables.is_none() {
                let mut load = |p: &str| {
                    crate::assets::load_texture(vfs, renderer, p).map_err(|e| log::warn!("{p}: {e}")).ok()
                };
                let area = load("ffx_data/gamedata/ps3data/shaders/tex/d3d11/areatexdx10.dds.phyre");
                let search = load("ffx_data/gamedata/ps3data/shaders/tex/d3d11/searchtex.dds.phyre");
                self.smaa_tables = Some((area, search));
            }
            let (threshold, steps, diag, corner) = match s.smaa {
                1 => (0.15, 4, 0, 0),
                2 => (0.1, 8, 0, 0),
                3 => (0.1, 16, 8, 25),
                _ => (0.05, 32, 16, 25),
            };
            self.set(
                "smaa",
                "SMAA_RT_METRICS",
                floats(&[1.0 / w as f32, 1.0 / h as f32, w as f32, h as f32]),
            );
            self.set("smaa", "SMAA_THRESHOLD", floats(&[threshold]));
            self.set("smaa", "SMAA_MAX_SEARCH_STEPS", Value::Words(vec![steps]));
            self.set("smaa", "SMAA_MAX_SEARCH_STEPS_DIAG", Value::Words(vec![diag]));
            self.set("smaa", "SMAA_CORNER_ROUNDING", Value::Words(vec![corner]));
            let (area, search) = self.smaa_tables.unwrap_or_default();
            let tables: Vec<(&str, ImageRef)> = [("areaTex", area), ("searchTex", search)]
                .into_iter()
                .filter_map(|(n, h)| Some((n, ImageRef::Texture(h?))))
                .collect();
            ops.push(GameOp::ClearColor(TargetRef::Target(t.edges), [0.0; 4]));
            ops.push(GameOp::ClearDepth(t.smaa_depth, 1.0, 0, 3));
            let with = |base: &[(&'static str, ImageRef)]| -> Vec<(&'static str, ImageRef)> {
                base.iter().copied().chain(tables.iter().copied()).collect()
            };
            let edge = with(&[("colorTex", tex(t.resolved))]);
            self.pass(
                vfs,
                renderer,
                programs,
                game,
                "smaa",
                "ColorEdgeDetection",
                "smaa",
                &edge,
                TargetRef::Target(t.edges),
                Some(t.smaa_depth),
                full,
                Shape::SmaaQuad,
                scene,
                an,
                ops,
            );
            ops.push(GameOp::ClearColor(TargetRef::Target(t.weights), [0.0; 4]));
            let weights = with(&[("edgesTex", tex(t.edges))]);
            self.pass(
                vfs,
                renderer,
                programs,
                game,
                "smaa",
                "BlendingWeightCalculation",
                "smaa",
                &weights,
                TargetRef::Target(t.weights),
                Some(t.smaa_depth),
                full,
                Shape::SmaaQuad,
                scene,
                an,
                ops,
            );
            let blend = with(&[("colorTex", tex(t.resolved)), ("blendTex", tex(t.weights))]);
            self.pass(
                vfs,
                renderer,
                programs,
                game,
                "smaa",
                "NeighborhoodBlending",
                "smaa",
                &blend,
                TargetRef::Target(t.b),
                None,
                full,
                Shape::SmaaQuad,
                scene,
                an,
                ops,
            );
            std::mem::swap(&mut t.resolved, &mut t.b);
        }
        ops.push(GameOp::Mark("FXAA"));
        // FXAA (PPostProcessing::PFXAA::render a20360): the picture with its luminance as alpha (RenderRGBL) into
        // the effect's own target, then RenderFXAA from that over the picture (which shows through); nothing is cleared. Only
        // LinearClampSampler is set (its state +0x38: min 1, mag 1, clamped); RenderRGBL's ColorBufferState
        // is not, so Direct3D's default state samples there.
        if s.fxaa {
            self.set("fxaa", "InvColorBufferSize", floats(&[1.0 / w as f32, 1.0 / h as f32, 0.0, 0.0]));
            let linear_clamp =
                d3d_sampler(&SamplerState { min_filter: 1, wrap: [2; 3], ..default_sampler() }, an);
            let Some(g) = self.geometry(renderer) else { return };
            let streams = [("TEXCOORD", g.tri_uv, 0, 8), ("", g.tri_pos, 0, 12)];
            let mesh = PassMesh { streams: &streams, index: None, count: 3, topology: 4 };
            let rect = [0.0, 0.0, w as f32, h as f32];
            for (pass, src, dst, sampler) in [
                ("RenderRGBL", t.resolved, TargetRef::Target(t.b), SamplerDesc::default()),
                ("RenderFXAA", t.b, TargetRef::Target(t.resolved), linear_clamp),
            ] {
                self.draw_sampled(
                    vfs,
                    renderer,
                    programs,
                    game,
                    "phyrefxaa",
                    pass,
                    "fxaa",
                    &[("ColorBuffer", tex(src))],
                    dst,
                    None,
                    rect,
                    &mesh,
                    scene,
                    sampler,
                    ops,
                );
            }
        }
        ops.push(GameOp::Mark("brightness, to the screen"));
        // Brightness (at the setting's 50 it adds nothing).
        if s.brightness != 0.0 {
            self.set("bright", "g_brightPara", floats(&[s.brightness]));
            self.pass(
                vfs,
                renderer,
                programs,
                game,
                "brightnessshader",
                "BrightBlend",
                "bright",
                &[("g_BrightTex", tex(t.resolved))],
                TargetRef::Target(t.b),
                None,
                full,
                Shape::Quad,
                scene,
                an,
                ops,
            );
            std::mem::swap(&mut t.resolved, &mut t.b);
        }
        self.targets = Some(t);
        if !s.fades_in_scene {
            let m = TargetRef::Target(t.resolved);
            self.screen_fades(vfs, renderer, programs, game, &s.fades, m, full, scene, an, ops);
        }
        // Aerugo's own: a picture smaller than the window is enlarged with its edges kept, not only stretched.
        let mut shown = t.resolved;
        if s.upscale
            && (w < output.0 || h < output.1)
            && let Some([between, dst]) = self.upscale_targets(renderer, output)
        {
            ops.push(GameOp::Mark("upscaling"));
            ops.push(GameOp::Upscale { src: t.resolved, between, dst });
            shown = dst;
        }
        // To the screen.
        self.set("copy", "UvScaleBias", floats(&[1.0, 1.0, 0.0, 0.0]));
        self.pass(
            vfs,
            renderer,
            programs,
            game,
            "copybuffer",
            "CopyBuffer",
            "copy",
            &[("ColorBuffer", tex(shown))],
            TargetRef::Output,
            None,
            output,
            Shape::Triangle,
            scene,
            an,
            ops,
        );
    }
}
