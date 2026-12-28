//! What a scene hands the rays (Aerugo's own, see `aerugo_gfx::rays`): its models' triangles, where its characters' bones are, the
//! lights its magic makes, and how each of the ray settings is to look.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use aerugo_formats::mesh::{Material, Mesh, Segment, VertexFormat, VertexStream};
use aerugo_formats::phyre::Cluster;
use aerugo_formats::vfx_shader::{ALPHA_ADDITIVE, SCREEN_FILTER};
use aerugo_gfx::Renderer;
use aerugo_gfx::rays::{RayMeshDesc, RayMeshHandle, RaySegment, RayVertex, TOLD};
use aerugo_vfs::Vfs;
use glam::{Mat4, Vec3, Vec4Swizzles};

use super::Programs;
use super::model::GameModel;
use super::scene::SceneConstants;

/// The sky: only what mirrors sees it.
pub const SKY: u8 = 4;

/// Which of the ray settings are on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RayChoices {
    /// Characters' shadows and what is close about a point, in place of the ones guessed from the screen.
    pub shadows: bool,
    /// The painted scenery's colours on the characters.
    pub colours: bool,
    /// The magic's light.
    pub magic: bool,
    /// What water and shiny things mirror.
    pub mirrors: bool,
}

impl RayChoices {
    /// The light on the scene's points is asked for.
    pub fn light(self) -> bool {
        self.shadows || self.colours || self.magic
    }

    pub fn any(self) -> bool {
        self.light() || self.mirrors
    }
}

/// Whether models read from now on keep what the rays need of their files.
static WANTED: AtomicBool = AtomicBool::new(false);

pub fn want(on: bool) {
    WANTED.store(on, Relaxed);
}

pub fn wanted() -> bool {
    WANTED.load(Relaxed)
}

/// A model as the rays meet it.
#[derive(Debug, Default)]
pub struct ModelRays {
    /// The scenery's, one for each of its instances (none: nothing of it is to be met).
    pub meshes: Vec<Option<RayMeshHandle>>,
    /// A character's, all in one, and which of its instances' segments are in it, in order.
    pub body: Option<RayMeshHandle>,
    pub places: Vec<(usize, usize)>,
}

impl ModelRays {
    pub fn destroy(&self, renderer: &mut Renderer) {
        for h in self.meshes.iter().flatten().chain(&self.body) {
            renderer.destroy_ray_mesh(*h);
        }
    }
}

/// Up to four numbers of each of a stream's vertices.
fn numbers(vb: &[u8], s: &VertexStream) -> Option<Vec<[f32; 4]>> {
    let data = vb.get(s.data.clone())?;
    let float = |c: &[u8]| f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
    (0..s.count as usize)
        .map(|i| {
            let at = i * s.stride as usize;
            let b = data.get(at..at + s.format.size())?;
            let mut v = [0.0; 4];
            match s.format {
                VertexFormat::U8x4 => v = std::array::from_fn(|k| f32::from(b[k])),
                _ => v.iter_mut().zip(b.chunks_exact(4)).for_each(|(v, c)| *v = float(c)),
            }
            Some(v)
        })
        .collect()
}

fn indices(ib: &[u8], s: &Segment) -> Option<Vec<u32>> {
    let b = ib.get(s.indices.clone())?;
    Some(match s.wide_indices {
        true => b.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(),
        false => b.chunks_exact(2).map(|c| u32::from(u16::from_le_bytes([c[0], c[1]]))).collect(),
    })
}

/// A segment put after what a model has already; false when it has nothing a ray could meet.
fn put(
    d: &mut RayMeshDesc,
    (vb, ib): (&[u8], &[u8]),
    seg: &Segment,
    texture: Option<aerugo_gfx::TextureHandle>,
    material: &Material,
    cutout: bool,
) -> bool {
    let (Some(places), Some(own)) = (seg.positions().and_then(|s| numbers(vb, s)), indices(ib, seg)) else {
        return false;
    };
    let n = places.len();
    if n == 0 || own.len() < 3 || own.iter().any(|&i| i as usize >= n) {
        return false;
    }
    let read = |semantic: &str| {
        seg.stream_in_set(semantic, 0)
            .and_then(|s| Some((s.format, numbers(vb, s)?)))
            .filter(|(_, v)| v.len() == n)
    };
    let uvs = read("ST").map(|(_, v)| v);
    let bones = read("SkinIndices").map(|(_, v)| v);
    let weights = read("SkinWeights");
    // (The scenery's light is painted into its textures and its corners' colours: of these the mean.)
    let painted = read("Color").filter(|_| seg.cloth.is_none()).map_or([1.0; 3], |(f, v)| {
        let whole = if f == VertexFormat::U8x4 { 255.0 } else { 1.0 };
        std::array::from_fn(|k| (v.iter().map(|c| c[k]).sum::<f32>() / n as f32 / whole).clamp(0.0, 2.0))
    });
    let start = d.vertices.len() as u32;
    let first = d.indices.len() as u32;
    for i in 0..n {
        let p = places[i];
        let (mut b, mut w) = ([0u8; 4], [255u8, 0, 0, 0]);
        if let (Some(bones), Some((format, weights))) = (&bones, &weights) {
            let whole = if *format == VertexFormat::U8x4 { 255.0 } else { 1.0 };
            b = std::array::from_fn(|k| bones[i][k].clamp(0.0, 255.0) as u8);
            w = std::array::from_fn(|k| (weights[i][k] / whole * 255.0).round().clamp(0.0, 255.0) as u8);
        }
        d.vertices.push(RayVertex { place: [p[0], p[1], p[2]], bones: b, weights: w });
        d.uvs.push(uvs.as_ref().map_or([0.0; 2], |u| [u[i][0], u[i][1]]));
    }
    d.indices.extend(own);
    let of = |k: usize| material.value("MaterialColour").and_then(|c| c.get(k).copied()).unwrap_or(1.0);
    d.segments.push(RaySegment {
        vertices: start..start + n as u32,
        indices: first..d.indices.len() as u32,
        texture,
        colour: [painted[0] * of(0), painted[1] * of(1), painted[2] * of(2), 1.0],
        cutout,
    });
    true
}

/// How a segment is met: not at all, whole, or through its texture's holes.
fn met(
    vfs: &Vfs,
    renderer: &mut Renderer,
    programs: &mut Programs,
    model: &GameModel,
    material: &Material,
) -> Option<bool> {
    let (pass, transparent) = programs.main_pass(vfs, model.game, material)?;
    if pass.starts_with("post") {
        return None;
    }
    if !transparent {
        return Some(material.value("AlphaThreshold").is_some_and(|v| v.first().is_some_and(|&t| t > 0.0)));
    }
    // (What is laid over the picture as light, or as a shade, is no thing.)
    let cluster = programs.cluster(model.game, &material.effect)?;
    let state =
        programs.pass(vfs, renderer, &cluster, &pass, 0).first().map(|p| super::render_state(&p.state))?;
    let b = state.blend.targets[0];
    (!b.enable || (b.src, b.dst, b.op) == (5, 6, 1)).then_some(true)
}

/// A model made ready for the rays, from its file.
pub fn read(
    vfs: &Vfs,
    renderer: &mut Renderer,
    programs: &mut Programs,
    model: &GameModel,
    cluster: Option<Cluster>,
    character: bool,
) -> ModelRays {
    let mut out = ModelRays::default();
    let cluster = cluster.or_else(|| Cluster::parse(vfs.read(&model.path).ok()?).ok());
    let Some(cluster) = cluster else { return out };
    let buffers = (cluster.vertex_buffer(), cluster.index_buffer());
    let mut body = RayMeshDesc { posed: true, ..RayMeshDesc::default() };
    for (at, mesh) in model.meshes.iter().enumerate() {
        let source: &Mesh = &model.model.meshes[mesh.source];
        let mut own = RayMeshDesc::default();
        for seg in &mesh.segments {
            let fseg = &source.segments[seg.source];
            let Some(material) = source.materials.get(fseg.material as usize) else { continue };
            let Some(cutout) = met(vfs, renderer, programs, model, material) else { continue };
            let texture = material
                .base_texture()
                .and_then(|a| model.textures.get(a).copied().flatten())
                .filter(|&h| renderer.is_plain_texture(h));
            let to = if character { &mut body } else { &mut own };
            if put(to, buffers, fseg, texture, material, cutout) && character {
                out.places.push((at, seg.source));
            }
        }
        if !character {
            out.meshes.push(renderer.create_ray_mesh(&own));
        }
    }
    if character {
        out.body = renderer.create_ray_mesh(&body);
    }
    out
}

/// A light that magic makes: its place in the scene, how far it goes, its colour, how strong it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glow {
    pub place: Vec3,
    pub far: f32,
    pub colour: Vec3,
    pub strong: f32,
}

const GLOWS: usize = 16;
/// Lights nearer to each other than this are one (the scene's units; a character is about 17 high).
const ONE_LIGHT: f32 = 9.0;
/// What is larger than this is no source of light but lies over the scene.
const LARGE: f32 = 160.0;

/// The lights of a frame's effects: what they add to the picture, gathered into a few places.
pub fn glows(effects: &[aerugo_sim::ppp::vfx::Mesh]) -> Vec<Glow> {
    // (The effects' space has x and y the other way round.)
    let flip = Mat4::from_scale(Vec3::new(-1.0, -1.0, 1.0));
    // Per light: the weighted sums of place and colour, the weight.
    let mut found: Vec<(Vec3, Vec3, f32)> = Vec::new();
    let mut add = |place: Vec3, colour: Vec3, weight: f32| {
        let near = found.iter().position(|(p, _, w)| (*p / *w).distance(place) < ONE_LIGHT);
        match near {
            Some(k) => {
                let f = &mut found[k];
                *f = (f.0 + place * weight, f.1 + colour * weight, f.2 + weight);
            }
            None if found.len() < 256 => found.push((place * weight, colour * weight, weight)),
            None => {}
        }
    };
    for m in effects.iter().filter(|m| {
        m.properties & ALPHA_ADDITIVE != 0
            && m.properties & SCREEN_FILTER == 0
            && m.distortion.is_none()
            && m.flash.is_none()
            && m.frame_event.is_none()
    }) {
        let world = flip * Mat4::from_cols_array(&m.world);
        for s in m.segments.iter().filter(|s| !s.lines && !s.points && s.colours.len() == s.positions.len()) {
            let places: Vec<Vec3> =
                s.positions.iter().map(|p| (world * Vec3::from(*p).extend(1.0)).xyz()).collect();
            // (A model of many triangles is looked at in some of them.)
            let step = (s.indices.len() / 3).div_ceil(64).max(1);
            for t in s.indices.chunks_exact(3).step_by(step) {
                let Some([a, b, c]) = corners(&places, t) else { continue };
                let size = (b - a).cross(c - a).length() * 0.5;
                if !size.is_finite() || a.distance(b).max(a.distance(c)) > LARGE {
                    continue;
                }
                let colour = t
                    .iter()
                    .map(|&i| {
                        let c = s.colours[usize::from(i)];
                        Vec3::new(c[0], c[1], c[2]).max(Vec3::ZERO) * c[3].clamp(0.0, 1.0)
                    })
                    .sum::<Vec3>()
                    / 3.0;
                let weight = size * colour.max_element() * step as f32;
                if weight > 0.05 {
                    add((a + b + c) / 3.0, colour, weight);
                }
            }
        }
    }
    found.sort_by(|a, b| b.2.total_cmp(&a.2));
    found.truncate(GLOWS);
    found
        .into_iter()
        .map(|(place, colour, weight)| {
            let colour = colour / weight;
            // As much light as it shows on the screen: how large and how bright it is, but no glare.
            let strong = (weight / 90.0).sqrt().min(1.3);
            Glow {
                place: place / weight,
                far: 14.0 + 46.0 * strong,
                colour: colour / colour.max_element().max(0.01),
                strong,
            }
        })
        .filter(|g| g.strong > 0.06)
        .collect()
}

fn corners(places: &[Vec3], t: &[u16]) -> Option<[Vec3; 3]> {
    let at = |k: usize| places.get(usize::from(*t.get(k)?)).copied();
    Some([at(0)?, at(1)?, at(2)?])
}

/// How it all looks: how dark a character's shadow is on characters and on the scenery, how far it falls, how far and how
/// strong occlusion is, how far off colours come from and how strong, how strong magic shines.
const SHADOW_ON_CHARACTERS: f32 = 0.42;
const SHADOW_ON_SCENERY: f32 = 0.6;
const SHADOW_RIGHT_UNDER: f32 = 0.65;
const SHADOW_REACH: f32 = 60.0;
/// How steep the light on the ground is at least (the tangent).
const LOWEST_LIGHT: f32 = 0.9;
const OCCLUSION_REACH: f32 = 16.0;
const OCCLUSION: f32 = 0.4;
const COLOUR_REACH: f32 = 45.0;
const COLOUR: f32 = 0.85;
const MAGIC: f32 = 0.9;

/// What the shaders are told of a frame (`Scene` in `common.wgsl`).
pub fn told(
    scene: &SceneConstants,
    rays: RayChoices,
    main_light: Option<[f32; 3]>,
    (ground, scenery_light): (bool, Option<Vec3>),
    glows: &[Glow],
) -> Vec<u8> {
    let p = scene.projection;
    let world = scene.view.inverse();
    let fog = scene.fog_far > scene.fog_near && scene.fog_far > 0.0;
    let (near, far) = if fog { (scene.fog_near.max(0.0), scene.fog_far) } else { (2000.0, 4000.0) };
    let dark = |d: f32| if rays.shadows { d } else { 0.0 };
    // (A painted map is a picture: nothing is thrown on it.)
    let on_it = |d: f32| if ground { dark(d) } else { 0.0 };
    let main = main_light.map_or([0.0; 4], |l| {
        Vec3::from(l).normalize_or(Vec3::Y).extend(dark(SHADOW_ON_CHARACTERS)).to_array()
    });
    // On the ground the shadow falls away from the light the characters stand in, as the painted ones do; a low light is
    // raised, so that no shadow is much longer than the body.
    // (Many maps' own light only says "straight down", which is no light but the game's way to put a patch under the feet.)
    let own = scenery_light.filter(|l| l.x.hypot(l.z) > 0.05 * l.y.abs());
    let on_ground = own.unwrap_or_else(|| {
        let l = main_light.map_or(Vec3::Y, |l| Vec3::from(l).normalize_or(Vec3::Y));
        let across = Vec3::new(l.x, 0.0, l.z);
        let least = across.length() * LOWEST_LIGHT;
        Vec3::new(l.x, l.y.max(least), l.z)
    });
    let show = std::env::var_os("AERUGO_SHOW_RAYS").is_some();
    let magic = if rays.magic { glows.len().min(GLOWS) } else { 0 };
    let mut v: Vec<[f32; 4]> = world.to_cols_array_2d().to_vec();
    v.extend([
        [p.x_axis.x, p.y_axis.y, p.z_axis.x, p.z_axis.y],
        [scene.near, scene.far, near, far],
        main,
        on_ground.normalize_or(Vec3::Y).extend(on_it(SHADOW_ON_SCENERY)).to_array(),
        [OCCLUSION_REACH, dark(OCCLUSION), COLOUR_REACH, if rays.colours { COLOUR } else { 0.0 }],
        [SHADOW_REACH, magic as f32, MAGIC, f32::from(u8::from(show))],
        [0.0, 1.0, 0.0, on_it(SHADOW_RIGHT_UNDER)],
    ]);
    for g in glows.iter().take(magic) {
        v.push(g.place.extend(g.far).to_array());
        v.push(g.colour.extend(g.strong).to_array());
    }
    let bytes: Vec<u8> = v.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
    debug_assert!(bytes.len() <= TOLD);
    bytes
}

/// The rays of a model, made when a frame first needs them.
pub fn of_model(
    vfs: &Vfs,
    renderer: &mut Renderer,
    programs: &mut Programs,
    model: &GameModel,
    character: bool,
) -> Arc<ModelRays> {
    let mut kept = model.rays.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(r) = &kept.made {
        return r.clone();
    }
    let cluster = kept.cluster.take();
    let made = Arc::new(read(vfs, renderer, programs, model, cluster, character));
    kept.made = Some(made.clone());
    made
}
