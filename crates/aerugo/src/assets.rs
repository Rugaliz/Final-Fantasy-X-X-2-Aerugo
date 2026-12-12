//! Bridges between the format readers and the renderer.

use aerugo_formats::texture::{PixelFormat, Texture};
use aerugo_gfx::{TexFormat, TextureDesc};

pub fn tex_format(f: PixelFormat) -> Option<TexFormat> {
    Some(match f {
        PixelFormat::Bc1 => TexFormat::Bc1,
        PixelFormat::Bc2 => TexFormat::Bc2,
        PixelFormat::Bc3 => TexFormat::Bc3,
        PixelFormat::Rgba8 => TexFormat::Rgba8,
        PixelFormat::Bgra8 => TexFormat::Bgra8,
        PixelFormat::R8 => TexFormat::R8,
        PixelFormat::Rg8 | PixelFormat::Rgba16F | PixelFormat::Rgba32F | PixelFormat::R32F => return None,
    })
}

/// Upload description for a texture read from a cluster (`data` is the cluster's texture data).
pub fn texture_desc<'a>(t: &'a Texture, data: &'a [u8]) -> Option<TextureDesc<'a>> {
    let format = tex_format(t.format?)?;
    let levels = t.levels.len() as u32 / t.faces.max(1);
    Some(TextureDesc {
        format,
        width: t.width,
        height: t.height,
        levels,
        layers: t.faces,
        cube: t.faces == 6,
        data: t.levels.iter().map(|r| data.get(r.clone()).unwrap_or(&[])).collect(),
        name: &t.name,
    })
}

use aerugo_formats::Game;
use aerugo_formats::effect::{self, Effect};
use aerugo_formats::mesh::{self, Model};
use aerugo_formats::phyre::Cluster;
use aerugo_gfx::{Renderer, TextureHandle};
use aerugo_vfs::Vfs;
use glam::{Mat4, Vec3};

/// A map's fog: colour, distances (game units), curve and the largest share of fog colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fog {
    pub color: [f32; 3],
    pub near: f32,
    pub far: f32,
    pub curve: f32,
    pub limit: f32,
}

/// The game a data path belongs to.
pub fn game_of_path(path: &str) -> Game {
    if path.to_ascii_lowercase().starts_with("ffx-2_data") { Game::Ffx2 } else { Game::Ffx }
}

/// Read an effect cluster by its asset id.
pub fn load_effect(vfs: &Vfs, game: Game, id: &str) -> Option<Effect> {
    let path = effect::effect_cluster_path(game, id)?;
    let cluster = Cluster::parse(vfs.read(&path).ok()?).ok()?;
    effect::read_effect(&cluster)
}

/// The fog of a map's scene settings: its colour, distances (game units) and curve, with the stored 0–255 limit
/// as a share of fog colour. The remaster's shaders do not use that limit: theirs is 0 (no fog) until a script
/// sets one (natives 8038, 803A, 803C), so callers replace it.
pub fn scene_fog(s: &mesh::SceneSettings) -> Fog {
    Fog {
        color: s.fog_color,
        near: s.fog_near,
        far: s.fog_far,
        curve: s.fog_curve,
        limit: (s.fog_limit / 255.0).clamp(0.0, 1.0),
    }
}

/// A model's data for viewers and game logic (no GPU work): the parsed model, its bounds after each instance's
/// node transform, its scene settings, counts, and each mesh's skeleton.
#[derive(Debug)]
pub struct ModelInfo {
    pub model: Model,
    pub min: Vec3,
    pub max: Vec3,
    pub scene: Option<mesh::SceneSettings>,
    pub vertices: usize,
    pub triangles: usize,
    pub textures: usize,
    pub skeletons: Vec<Option<aerugo_formats::skeleton::Skeleton>>,
}

pub fn read_model_info(vfs: &Vfs, path: &str) -> Result<ModelInfo, String> {
    let cluster = Cluster::parse(vfs.read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let model = mesh::read_model(&cluster).map_err(|e| e.to_string())?;
    let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let (mut vertices, mut triangles) = (0, 0);
    let mut textures = std::collections::HashSet::new();
    for m in &model.meshes {
        let world = Mat4::from_cols_array(&m.world);
        for seg in &m.segments {
            triangles += seg.index_count as usize / 3;
            if let Some(pos) = seg.positions() {
                vertices += pos.count as usize;
                for p in mesh::stream_floats(&cluster, pos).chunks_exact(3) {
                    let w = world.transform_point3(Vec3::new(p[0], p[1], p[2]));
                    min = min.min(w);
                    max = max.max(w);
                }
            }
        }
        for mat in &m.materials {
            textures.extend(mat.textures.iter().map(|t| t.asset.clone()));
        }
    }
    if min.x > max.x {
        (min, max) = (Vec3::ZERO, Vec3::ZERO);
    }
    let skeletons =
        model.meshes.iter().map(|m| aerugo_formats::skeleton::read_skeleton(&cluster, m.mesh)).collect();
    Ok(ModelInfo {
        scene: mesh::scene_settings(&cluster),
        model,
        min,
        max,
        vertices,
        triangles,
        textures: textures.len(),
        skeletons,
    })
}

pub fn load_texture(vfs: &Vfs, renderer: &mut Renderer, path: &str) -> Result<TextureHandle, String> {
    let cluster = Cluster::parse(vfs.read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let t = aerugo_formats::texture::read_textures(&cluster)
        .into_iter()
        .next()
        .ok_or("no texture")?
        .map_err(|e| e.to_string())?;
    let desc = texture_desc(&t, cluster.texture_data()).ok_or("unsupported format")?;
    renderer.create_texture(&desc).map_err(|e| format!("{e:#}"))
}
