//! Bridges between the format readers and the renderer.

use aerugo_formats::texture::{PixelFormat, Texture};
use aerugo_gfx::{TexFormat, TextureDesc};

pub fn tex_format(f: PixelFormat) -> Option<TexFormat> {
    Some(match f {
        PixelFormat::Bc1 => TexFormat::Bc1,
        PixelFormat::Bc2 => TexFormat::Bc2,
        PixelFormat::Bc3 => TexFormat::Bc3,
        PixelFormat::Bc7 => TexFormat::Bc7,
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

/// The levels at the top of a texture that the texture quality leaves out (`quality`: 0 high, 1 medium, 2 low),
/// as its cluster is loaded (465ab0): none of a texture with fewer levels under the first; of a 2D texture one
/// less for as long as a side would be under 4.
pub fn levels_left_out(quality: u32, t: &Texture) -> u32 {
    let mut q = levels_left_out_again(quality, t);
    if t.faces == 1 {
        let (mut w, mut h) = (t.width >> q, t.height >> q);
        while q != 0 && (w < 4 || h < 4) {
            (w, h) = (w * 2, h * 2);
            q -= 1;
        }
    }
    q
}

/// The same when the quality changes and the loaded textures are read again (58e000, 466da0): the sides do not
/// count.
pub fn levels_left_out_again(quality: u32, t: &Texture) -> u32 {
    let under_first = (t.levels.len() as u32 / t.faces.max(1)).saturating_sub(1);
    if quality <= under_first { quality } else { 0 }
}

/// A texture's upload description without its first `left_out` levels.
fn without_levels<'a>(mut d: TextureDesc<'a>, left_out: u32) -> TextureDesc<'a> {
    let levels = d.levels as usize;
    d.data = d.data.chunks(levels.max(1)).flat_map(|face| face[left_out as usize..].to_vec()).collect();
    d.levels -= left_out;
    d.width = (d.width >> left_out).max(1);
    d.height = (d.height >> left_out).max(1);
    d
}

/// Upload a texture of the archive at the texture quality set, and remember its file for a change of it.
pub fn upload_texture(
    renderer: &mut Renderer,
    path: &str,
    data: &TextureData,
    t: &Texture,
) -> Result<TextureHandle, String> {
    let desc = texture_desc(t, data.bytes()).ok_or("unsupported format")?;
    let desc = without_levels(desc, levels_left_out(renderer.picture().texture_quality, t));
    let handle = renderer.create_enlarged_texture(&desc).map_err(|e| format!("{e:#}"))?;
    renderer.set_texture_source(handle, path);
    Ok(handle)
}

/// Read every loaded texture again for the texture quality (58e000) and the enlargement now set.
pub fn reload_textures(vfs: &Vfs, renderer: &mut Renderer) {
    let quality = renderer.picture().texture_quality;
    let loaded = renderer.sourced_textures();
    let started = std::time::Instant::now();
    let count = loaded.len();
    renderer.batch_uploads(|renderer| {
        for (handle, path) in loaded {
            let read = read_texture(vfs, &path).and_then(|(data, t)| {
                let desc = texture_desc(&t, data.bytes()).ok_or("unsupported format")?;
                let desc = without_levels(desc, levels_left_out_again(quality, &t));
                renderer.replace_texture(handle, &desc).map_err(|e| format!("{e:#}"))
            });
            if let Err(e) = read {
                log::error!("{path} did not read again: {e}");
            }
        }
    });
    log::info!("texture quality {quality}: {count} textures read again in {:.1?}", started.elapsed());
}

/// Where a texture's levels lie: in its cluster, or made from it as it was read.
#[derive(Debug)]
pub enum TextureData {
    Cluster(Cluster),
    Made(Vec<u8>),
}

impl TextureData {
    pub fn bytes(&self) -> &[u8] {
        match self {
            TextureData::Cluster(c) => c.texture_data(),
            TextureData::Made(d) => d,
        }
    }
}

/// Read and parse a texture cluster: its data and its first texture. The title's ground comes with its ramps even
/// ([`crate::smooth_ramps`]).
pub fn read_texture(vfs: &Vfs, path: &str) -> Result<(TextureData, Texture), String> {
    if let Some(path) = path.strip_prefix(aerugo_sim::ui2d::PLAYSTATION_PREFIX) {
        let (data, t) = read_texture(vfs, path)?;
        let (format, level) = t.format.zip(t.levels.first()).ok_or("the pad sheet's format")?;
        let level = data.bytes().get(level.clone()).ok_or("the pad sheet's pixels")?;
        let px =
            aerugo_formats::texture::decode_rgba8(format, t.width, t.height, level).ok_or("not decoded")?;
        let (px, w, h) = crate::button_sheet::playstation(&px, t.width as usize, t.height as usize);
        let whole = std::iter::once(0..px.len()).collect();
        let t = Texture {
            format: Some(PixelFormat::Rgba8),
            levels: whole,
            width: w as u32,
            height: h as u32,
            ..t
        };
        return Ok((TextureData::Made(px), t));
    }
    let cluster = Cluster::parse(vfs.read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let t = aerugo_formats::texture::read_textures(&cluster)
        .into_iter()
        .next()
        .ok_or("no texture")?
        .map_err(|e| e.to_string())?;
    if crate::smooth_ramps::wanted(path)
        && t.format == Some(PixelFormat::Bc1)
        && let [level] = &t.levels[..]
        && (t.width % 4, t.height % 4) == (0, 0)
        && let Some(data) = cluster.texture_data().get(level.clone())
        && let Some(mut pixels) =
            aerugo_formats::texture::decode_rgba8(PixelFormat::Bc1, t.width, t.height, data)
    {
        crate::smooth_ramps::even(&mut pixels, t.width as usize);
        let whole = std::iter::once(0..pixels.len()).collect();
        let t = Texture { format: Some(PixelFormat::Rgba8), levels: whole, ..t };
        return Ok((TextureData::Made(pixels), t));
    }
    Ok((TextureData::Cluster(cluster), t))
}

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

use aerugo_formats::Game;
use aerugo_formats::effect::{self, Effect};
use aerugo_formats::mesh::{self, Model};
use aerugo_formats::phyre::Cluster;
use aerugo_gfx::{Renderer, TextureHandle};
use aerugo_vfs::Vfs;
use glam::{Mat4, Vec3};

/// The game a data path belongs to.
pub fn game_of_path(path: &str) -> Game {
    if path.to_ascii_lowercase().starts_with("ffx-2_data") { Game::Ffx2 } else { Game::Ffx }
}

/// The game one of the PS2 data's paths belongs to.
pub fn game_of_tables(path: &str) -> Game {
    if path.starts_with("ffx_ps2/ffx2/") { Game::Ffx2 } else { Game::Ffx }
}

/// An effect cluster by its asset id.
pub fn load_effect(vfs: &Vfs, game: Game, id: &str) -> Option<Arc<Effect>> {
    effect_at(vfs, &effect::effect_cluster_path(game, id)?)
}

/// The effect cluster at a path: read once and shared from then on, by the models' readers and the draws, each of which
/// asks for it again and again.
pub fn effect_at(vfs: &Vfs, path: &str) -> Option<Arc<Effect>> {
    type Cell = Arc<OnceLock<Option<Arc<Effect>>>>;
    static READ: LazyLock<Mutex<HashMap<String, Cell>>> = LazyLock::new(Default::default);
    let cell = {
        let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
        read.entry(path.to_owned()).or_default().clone()
    };
    // (Not under the map's lock: several are read side by side, each by one.)
    cell.get_or_init(|| {
        let cluster = Cluster::parse(vfs.read(path).ok()?).ok()?;
        effect::read_effect(&cluster).map(Arc::new)
    })
    .clone()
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

/// A texture of the archive as a picture that egui draws.
pub fn load_picture(vfs: &Vfs, renderer: &mut Renderer, path: &str) -> Result<TextureHandle, String> {
    let (data, t) = read_texture(vfs, path)?;
    let desc = texture_desc(&t, data.bytes()).ok_or("unsupported format")?;
    renderer.create_interface_texture(&desc).map_err(|e| format!("{e:#}"))
}

pub fn load_texture(vfs: &Vfs, renderer: &mut Renderer, path: &str) -> Result<TextureHandle, String> {
    let (data, t) = read_texture(vfs, path)?;
    upload_texture(renderer, path, &data, &t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texture(width: u32, height: u32, levels: usize, faces: u32) -> Texture {
        Texture {
            name: String::new(),
            format_name: "DXT5".into(),
            format: Some(PixelFormat::Bc3),
            width,
            height,
            faces,
            levels: vec![0..16; levels * faces as usize],
        }
    }

    #[test]
    fn texture_quality_levels() {
        let left = |q, w, h, levels, faces| {
            let t = texture(w, h, levels, faces);
            (levels_left_out(q, &t), levels_left_out_again(q, &t))
        };
        assert_eq!(left(0, 1024, 512, 11, 1), (0, 0));
        assert_eq!(left(1, 1024, 512, 11, 1), (1, 1));
        assert_eq!(left(2, 1024, 512, 11, 1), (2, 2));
        // One level, or fewer than the quality asks for: all of it.
        assert_eq!(left(2, 1024, 512, 1, 1), (0, 0));
        assert_eq!(left(2, 1024, 512, 2, 1), (0, 0));
        assert_eq!(left(1, 1024, 512, 2, 1), (1, 1));
        // A side under 4: one level less at the load only, and not for a cube map.
        assert_eq!(left(2, 64, 8, 7, 1), (1, 2));
        assert_eq!(left(2, 64, 4, 7, 1), (0, 2));
        assert_eq!(left(2, 8, 8, 4, 6), (2, 2));
    }

    #[test]
    fn without_the_first_levels_of_each_face() {
        let mut t = texture(16, 16, 3, 6);
        t.levels = (0..18).map(|i| i..i + 1).collect();
        let data: Vec<u8> = (0..18).collect();
        let d = without_levels(texture_desc(&t, &data).expect("a format"), 1);
        assert_eq!((d.width, d.height, d.levels, d.data.len()), (8, 8, 2, 12));
        assert_eq!((d.data[0], d.data[1], d.data[2]), (&[1u8][..], &[2u8][..], &[4u8][..]));
    }
}
