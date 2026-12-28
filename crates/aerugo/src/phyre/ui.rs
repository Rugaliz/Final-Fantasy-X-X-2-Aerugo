//! The 2D layer on the remaster's menu effects: each [`Draw`] of a [`Canvas`] becomes one draw of
//! `menudefaultshader` (textured), `menudefaultshadernt` (plain) or `optimizedfontshader` (glyphs), drawn over
//! the finished picture with the effects' own state and an orthographic projection of the 1920 × 1080 HD space.

use std::collections::HashMap;

use aerugo_formats::Game;
use aerugo_formats::dxbc::ResourceKind;
use aerugo_gfx::game::{
    BufferHandle, GameDraw, GameFrame, GameOp, ImageRef, IndexBinding, SamplerDesc, Stage, TargetRef,
    VertexBinding,
};
use aerugo_gfx::{Renderer, TextureHandle};
use aerugo_sim::rules::Rules;
use aerugo_sim::ui2d::{Canvas, Draw, HD_H, HD_W, Shading};
use aerugo_vfs::Vfs;
use glam::Mat4;

use super::{ProgramKey, Programs, Value, render_state};

const SHADERS: &str = "gamedata/ps3data/shaders/d3d11";

/// The 2D layer's sampler, anisotropic: the menu manager's geometry repeats its textures (the scene's own
/// sampler, wrap mode 1 on every axis); the pre-rendered pictures and the Flash pieces are clamped.
fn sampler(repeat: bool) -> SamplerDesc {
    let address = if repeat { 1 } else { 3 };
    SamplerDesc {
        filter: 0x55,
        address: [address; 3],
        mip_lod_bias: 0,
        max_anisotropy: 4,
        comparison: 1,
        border: [0; 4],
        min_lod: (-f32::MAX).to_bits(),
        max_lod: f32::MAX.to_bits(),
    }
}

/// Textures the 2D layer has loaded (failures remembered), and the Flash movies their bitmaps come from.
#[derive(Debug, Default)]
pub struct UiRenderer {
    textures: HashMap<String, Option<TextureHandle>>,
    movies: HashMap<String, Option<aerugo_formats::swf::Swf>>,
}

fn push_aligned(out: &mut Vec<u8>, data: &[u8]) -> u64 {
    while !out.len().is_multiple_of(16) {
        out.push(0);
    }
    let at = out.len() as u64;
    out.extend_from_slice(data);
    at
}

/// `N` floats of each vertex as bytes.
fn floats<const N: usize>(d: &Draw, of: impl Fn(&aerugo_sim::ui2d::Vertex) -> [f32; N]) -> Vec<u8> {
    let mut out = Vec::with_capacity(d.quads.len() * 4 * N * 4);
    for v in d.quads.iter().flatten() {
        for f in of(v) {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
    out
}

impl UiRenderer {
    fn texture(&mut self, vfs: &Vfs, renderer: &mut Renderer, path: &str) -> Option<TextureHandle> {
        if let Some(t) = self.textures.get(path) {
            return *t;
        }
        if path.starts_with(aerugo_sim::ui2d::PIXELS_PREFIX) {
            log::error!("GAP: the 2D layer was not given the pixels {path}");
            return None;
        }
        let loaded = match path.strip_prefix(aerugo_sim::ui2d::MOVIE_PREFIX) {
            Some(rest) => self.movie_bitmap(vfs, renderer, rest),
            None => crate::assets::load_texture(vfs, renderer, path),
        };
        let t = match loaded {
            Ok(t) => Some(t),
            Err(e) => {
                log::warn!("2D layer: {path}: {e}");
                None
            }
        };
        self.textures.insert(path.to_owned(), t);
        t
    }

    /// A Flash movie's bitmap (`<movie path>#<id>`) as an RGBA texture.
    fn movie_bitmap(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        key: &str,
    ) -> Result<TextureHandle, String> {
        let (path, id) = key.rsplit_once('#').ok_or("no bitmap id")?;
        let id: u16 = id.parse().map_err(|_| "bad bitmap id")?;
        let movie = self.movies.entry(path.to_owned()).or_insert_with(|| {
            let parsed = vfs
                .read(path)
                .map_err(|e| e.to_string())
                .and_then(|d| aerugo_formats::swf::Swf::parse(&d).map_err(|e| e.to_string()));
            parsed.map_err(|e| log::error!("GAP: the movie {path} did not read: {e}")).ok()
        });
        let px = movie.as_ref().ok_or("the movie did not read")?.decode_bitmap(id).ok_or("not a bitmap")?;
        let desc = aerugo_gfx::TextureDesc {
            format: aerugo_gfx::TexFormat::Rgba8,
            width: px.width,
            height: px.height,
            levels: 1,
            layers: 1,
            cube: false,
            data: vec![&px.rgba],
            name: key,
        };
        renderer.create_texture(&desc).map_err(|e| format!("{e:#}"))
    }

    /// Append the canvas's draws to `frame`, its HD screen over the middle of the output (`size` in pixels) at `area`
    /// pixels. `lang` is the menu language folder suffix.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        canvas: &Canvas,
        lang: &str,
        size: (u32, u32),
        area: (u32, u32),
        frame: &mut GameFrame,
    ) {
        // The pixels the screens made this frame (Flash filters' pictures), once each.
        for (key, px) in &canvas.pixels {
            let path = format!("{}{key}", aerugo_sim::ui2d::PIXELS_PREFIX);
            if self.textures.contains_key(&path) {
                continue;
            }
            let desc = aerugo_gfx::TextureDesc {
                format: aerugo_gfx::TexFormat::Rgba8,
                width: px.width,
                height: px.height,
                levels: 1,
                layers: 1,
                cube: false,
                data: vec![&px.rgba],
                name: &path,
            };
            let t = renderer.create_texture(&desc).map_err(|e| log::warn!("2D layer: {path}: {e:#}")).ok();
            self.textures.insert(path, t);
        }
        let data = Rules::of(canvas.shaders.unwrap_or(Game::Ffx)).remaster;
        let mut set_target = true;
        for d in canvas.draws.iter().filter(|d| !d.quads.is_empty()) {
            if let Some(draw) = self.one(vfs, renderer, programs, d, data, lang, size, area, frame) {
                if set_target {
                    frame.ops.push(GameOp::SetTargets { colors: vec![TargetRef::Output], depth: None });
                    set_target = false;
                }
                if let Some(corner) = d.guide_corner {
                    frame.ops.push(GameOp::SetScissor(Some(super::guide_map::scissor(corner, size, area))));
                }
                frame.ops.push(GameOp::Draw(Box::new(draw)));
                if d.guide_corner.is_some() {
                    frame.ops.push(GameOp::SetScissor(None));
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn one(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        d: &Draw,
        data: &str,
        lang: &str,
        size: (u32, u32),
        area: (u32, u32),
        frame: &mut GameFrame,
    ) -> Option<GameDraw> {
        let effect = match d.shading {
            Shading::Plain => "menudefaultshadernt",
            Shading::Textured => "menudefaultshader",
            Shading::Font => "optimizedfontshader",
        };
        let key = ProgramKey {
            cluster: format!("{data}/{SHADERS}/{effect}.fx.phyre"),
            // (The guide map's list: PhyreScene DrawNormalUI 650cb0.)
            pass: if d.guide_corner.is_some() { "ScissorPass" } else { "Transparent" }.into(),
            shader: 0,
            index: 0,
        };
        let p = programs.get(vfs, renderer, &key)?;
        let texture = match &d.image {
            Some(img) => Some(self.texture(vfs, renderer, &img.path(lang))?),
            None => None,
        };
        let mut vertex_buffers = Vec::new();
        for e in &p.inputs {
            if vertex_buffers.iter().any(|v: &VertexBinding| v.slot == e.slot) {
                continue;
            }
            let (data, stride) = match e.semantic.to_ascii_uppercase().as_str() {
                "POSITION" => (floats(d, |v| [v.pos[0], v.pos[1], 1.0]), 12),
                "NORMAL" => (floats(d, |_| [0.0, 0.0, 1.0]), 12),
                "COLOR" => (floats(d, |v| v.color), 16),
                "TEXCOORD" => (floats(d, |v| v.uv), 8),
                _ => continue,
            };
            let offset = push_aligned(&mut frame.transient, &data);
            vertex_buffers.push(VertexBinding {
                slot: e.slot,
                buffer: BufferHandle::TRANSIENT,
                offset,
                stride,
            });
        }
        let mut indices = Vec::with_capacity(d.quads.len() * 12);
        for q in 0..d.quads.len() as u16 {
            for k in [0, 1, 3, 3, 1, 2] {
                indices.extend_from_slice(&(q * 4 + k).to_le_bytes());
            }
        }
        let index_at = push_aligned(&mut frame.transient, &indices);
        // World flips x and y; the projection maps the HD space (y down) to clip space.
        let world = Mat4::from_diagonal(glam::vec4(-1.0, -1.0, 1.0, 1.0));
        let (sx, sy) = (area.0 as f32 / size.0 as f32, area.1 as f32 / size.1 as f32);
        let wvp = Mat4::from_diagonal(glam::vec4(2.0 / HD_W * sx, -2.0 / HD_H * sy, 1.0 / 65536.0, 1.0));
        let value = |name: &str| match name {
            "World" => Some(Value::Matrix(world)),
            "WorldView" => Some(Value::Matrix(Mat4::IDENTITY)),
            "WorldViewProjection" => Some(Value::Matrix(wvp)),
            "ColorScale" | "globalColorMask" | "globalColorMaskN" => Some(Value::Floats(vec![0.0; 4])),
            _ => None,
        };
        let constants = p.constants(&mut |n| value(n), &mut |_| ());
        let mut images = Vec::new();
        let mut samplers = Vec::new();
        for (stage, shader) in [(Stage::Vertex, &p.vs), (Stage::Pixel, &p.ps)] {
            for r in &shader.resources {
                match r.kind {
                    ResourceKind::Texture => images.push((stage, r.bind_point, ImageRef::Texture(texture?))),
                    ResourceKind::Sampler => samplers.push((stage, r.bind_point, sampler(d.repeat))),
                    _ => {}
                }
            }
        }
        Some(GameDraw {
            program: p.handle,
            state: render_state(&p.state),
            topology: 4,
            vertex_buffers,
            index: Some(IndexBinding { buffer: BufferHandle::TRANSIENT, offset: index_at, wide: false }),
            count: d.quads.len() as u32 * 6,
            first: 0,
            base_vertex: 0,
            instances: 1,
            constants: constants.into(),
            images,
            samplers,
            viewport: [0.0, 0.0, size.0 as f32, size.1 as f32, 0.0, 1.0],
            blend_factor: [1.0; 4],
            sample_mask: u32::MAX,
            stencil_ref: p.state.stencil_ref,
        })
    }
}
