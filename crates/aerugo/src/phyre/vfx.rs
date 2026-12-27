//! The remaster's effect (VFX) draws on its own shaders: each frame's effect geometry (built by the sim as
//! the remaster's renderer builds it) drawn with the VFX effect its shader properties pick
//! (`shaders/vfxShader_fx.txt`), the HD texture named by each segment's PS2 texture, and the effect's
//! parameters (World, WorldView, WorldViewProjection from the scene camera; the rest from the effect's own
//! material defaults). The geometry is in the PS2 space; the remaster's space flips x and y.

use std::collections::HashMap;

use aerugo_formats::dxbc::ResourceKind;
use aerugo_formats::mesh::{Material, SamplerState};
use aerugo_formats::phyre::Cluster;
use aerugo_gfx::game::{
    BufferHandle, GameDraw, GameFrame, GameOp, ImageRef, IndexBinding, SamplerDesc, Stage, TargetHandle,
    TargetRef, VertexBinding,
};
use aerugo_gfx::{Renderer, TexFormat, TextureDesc, TextureHandle};
use aerugo_sim::ppp::vfx::{Depth, Flash, FrameEvent, Mesh, SortMode, ZCorrection, draw_order};
use aerugo_vfs::Vfs;
use glam::{Mat4, Vec4};

use super::scene::SceneConstants;
use super::{ProgramKey, Programs, Value, render_state};

const SHADERS: &str = "ffx_data/gamedata/ps3data/shaders";

/// The anisotropy of the 2D shapes' texture (what the original holds at run time).
const ANISOTROPY: f32 = 4.0;

/// What the remaster sets an effect material's camera fade-out to (its switch and its distance) for an entry
/// that asks for none: the distance is 1, never the material's own 0, which the shaders divide by.
const NO_CAMERA_FADEOUT: [f32; 2] = [0.0, 1.0];

pub(super) fn push_aligned(out: &mut Vec<u8>, data: &[u8]) -> u64 {
    while !out.len().is_multiple_of(16) {
        out.push(0);
    }
    let at = out.len() as u64;
    out.extend_from_slice(data);
    at
}

fn floats<const N: usize>(v: &[[f32; N]]) -> Vec<u8> {
    v.iter().flatten().flat_map(|f| f.to_le_bytes()).collect()
}

/// The frame's effect draws.
#[derive(Debug, Default)]
pub struct EffectOps {
    /// The effects, in order.
    pub effects: Vec<GameOp>,
    /// Where among them the frame is copied for those after to show.
    pub frame_copies: Vec<(usize, FrameEvent)>,
    /// Whether one of them shows the frame as it stands before them all.
    pub shows_frame_before: bool,
    /// The distortions, drawn after them, and which frame they show (none asked this frame).
    pub distortions: Vec<GameOp>,
    pub frame_shown: Option<u8>,
}

/// The sampler an effect's texture takes: linear, repeating or held at its edges.
fn linear_sampler(wraps: bool) -> SamplerState {
    let wrap = if wraps { 1 } else { 2 };
    SamplerState {
        min_filter: 5,
        mag_filter: 1,
        wrap: [wrap; 3],
        lod_bias: 0.0,
        max_anisotropy: 1.0,
        border: [0; 4],
        flags: 0,
    }
}

/// The VFX effects, textures and effect defaults loaded so far (failures remembered).
#[derive(Debug, Default)]
pub struct VfxRenderer {
    table: Option<Vec<(u32, String)>>,
    textures: HashMap<String, Option<TextureHandle>>,
    materials: HashMap<String, Option<Material>>,
    /// A blank texture for what a shader declares and never reads.
    unread: Option<TextureHandle>,
    /// The texture video's pictures, and this frame's Y, U and V planes (none: nothing shown).
    pub video: super::texture_video::TextureVideoPlayer,
    video_planes: Option<[TextureHandle; 3]>,
}

impl VfxRenderer {
    fn effect_path(&mut self, vfs: &Vfs, properties: u32) -> Option<String> {
        let table = self.table.get_or_insert_with(|| {
            vfs.read(&format!("{SHADERS}/vfxShader_fx.txt"))
                .ok()
                .map(|d| aerugo_formats::vfx_shader::parse_table(&String::from_utf8_lossy(&d)))
                .unwrap_or_default()
        });
        let file = aerugo_formats::vfx_shader::shader_or_plain(table, properties)?;
        Some(format!("{SHADERS}/d3d11/{}", file.to_ascii_lowercase()))
    }

    fn material(&mut self, vfs: &Vfs, path: &str) -> Option<&Material> {
        self.materials
            .entry(path.to_owned())
            .or_insert_with(|| {
                vfs.read(path)
                    .ok()
                    .and_then(|d| Cluster::parse(d).ok())
                    .and_then(|c| aerugo_formats::mesh::first_material(&c))
            })
            .as_ref()
    }

    fn texture(&mut self, vfs: &Vfs, renderer: &mut Renderer, path: &str) -> Option<TextureHandle> {
        *self.textures.entry(path.to_owned()).or_insert_with(|| {
            crate::assets::load_texture(vfs, renderer, path).map_err(|e| log::debug!("vfx: {path}: {e}")).ok()
        })
    }

    /// Release the textures.
    pub fn clear(&mut self, renderer: &mut Renderer) {
        for h in std::mem::take(&mut self.textures).into_values().flatten().chain(self.unread.take()) {
            renderer.destroy_texture(h);
        }
    }

    /// The event's 2D shapes (the credits) over the finished frame (in its middle `area`), as the remaster's 2D effect pass draws them:
    /// each piece a quad (corners ÷ 15 × height ÷ 416), coloured by its bytes ÷ 256 times the slot's ÷ 128
    /// (alpha by 1/256), placed by the slot's matrix (x × width ÷ 512 − width ÷ 2, y × height ÷ 416 −
    /// height ÷ 2; at full scale from 720 lines up, kept inside 85 % of the screen), with the event's texture
    /// (`<page>_<w>_<h>`) and the VFX effect of the piece's blend. Returns what was missing.
    #[allow(clippy::too_many_arguments)]
    pub fn draws_2d(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        draws: &[aerugo_sim::field::shapes::ShapeDraw2d],
        dir: &str,
        size: (u32, u32),
        area: (u32, u32),
        frame: &mut GameFrame,
    ) -> Vec<String> {
        let (w, h) = (area.0 as f32, area.1 as f32);
        let k = h / 416.0;
        let mut set_target = true;
        let mut missing = Vec::new();
        for d in draws {
            let corners: Vec<[[f32; 3]; 4]> = d
                .pieces
                .iter()
                .map(|p| {
                    let c = |v: i16| f32::from(v) / 15.0 * k;
                    let (x0, y0, x1, y1) = (c(p.rect[0]), c(p.rect[1]), c(p.rect[2]), c(p.rect[3]));
                    [[x0, y0, 1.0], [x1, y0, 1.0], [x0, y1, 1.0], [x1, y1, 1.0]]
                })
                .collect();
            let mut m = Mat4::IDENTITY;
            m.x_axis.x = d.scale[0];
            m.y_axis.y = d.scale[1];
            m.w_axis.x = d.place[0] * (w / 512.0) - w * 0.5;
            m.w_axis.y = d.place[1] * k - h * 0.5;
            if area.1 > 0x2cf && d.scale == [1.0, 1.0] && !corners.is_empty() {
                let all = corners.iter().flatten();
                let lo_y = all.clone().map(|v| v[1]).fold(f32::MAX, f32::min) + m.w_axis.y;
                let hi_y = all.clone().map(|v| v[1]).fold(f32::MIN, f32::max) + m.w_axis.y;
                let lo_x = all.clone().map(|v| v[0]).fold(f32::MAX, f32::min) + m.w_axis.x;
                let hi_x = all.map(|v| v[0]).fold(f32::MIN, f32::max) + m.w_axis.x;
                let (ly, hy) = (-h * 0.85 * 0.5, h * 0.85 * 0.5);
                let (lx, hx) = (w / 512.0 * -w * 0.85 * 0.5, w / 512.0 * w * 0.85 * 0.5);
                if lo_y < ly {
                    m.w_axis.y += ly - lo_y;
                } else if hy < hi_y {
                    m.w_axis.y -= hi_y - hy;
                }
                if lo_x < lx {
                    m.w_axis.x += lx - lo_x;
                } else if hx < hi_x {
                    m.w_axis.x -= hi_x - hx;
                }
            }
            let projection = Mat4::from_cols_array(&[
                2.0 / size.0 as f32,
                0.0,
                0.0,
                0.0,
                0.0,
                -2.0 / size.1 as f32,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.5,
                1.0,
            ]);
            let texture = format!("{dir}/{}_{}_{}.dds.phyre", d.page, d.width, d.height);
            let Some(tex) = self.texture(vfs, renderer, &texture) else {
                missing.push(format!("event shape texture {texture}"));
                continue;
            };
            // The slot's six render entries, one per blend group (none, additive, the three subtractive ones,
            // opaque), in that order; each holds its pieces in piece order.
            for group in [0u32, 2, 0x10, 0x20, 0x100, 0x200] {
                let idx: Vec<usize> = (0..d.pieces.len())
                    .filter(|&i| aerugo_sim::ppp::vfx::blend_properties(d.pieces[i].blend) & !8 == group)
                    .collect();
                if idx.is_empty() {
                    continue;
                }
                let props = group | 8;
                let Some(path) = self.effect_path(vfs, props) else { continue };
                let key =
                    ProgramKey { cluster: path.clone(), pass: "Transparent".into(), shader: 0, index: 0 };
                let Some(p) = programs.get(vfs, renderer, &key) else { continue };
                let defaults: Vec<(String, Vec<f32>)> =
                    self.material(vfs, &path).map(|m| m.values.clone()).unwrap_or_default();
                let mut seg = aerugo_sim::ppp::vfx::Segment::default();
                for i in idx {
                    let p = &d.pieces[i];
                    let base = seg.positions.len() as u16;
                    seg.positions.extend(corners[i]);
                    seg.normals.extend([[0.0, 0.0, 1.0]; 4]);
                    let ch = |j: usize| {
                        f32::from(p.colour[j]) * 0.003_906_25 * (f32::from(d.colour[j]) * 0.0078125)
                    };
                    let a = f32::from(d.colour[3]) * 0.0078125 * (f32::from(p.colour[3]) / 256.0);
                    seg.colours.extend([[ch(0), ch(1), ch(2), a]; 4]);
                    let uv = |v: i16| f32::from(v) * 0.000_244_140_62;
                    let (u, v, uw, vh) = (uv(p.uv[0]), uv(p.uv[1]), uv(p.uv[2]), uv(p.uv[3]));
                    seg.uvs.extend([
                        [u, 1.0 - v],
                        [u + uw, 1.0 - v],
                        [u, 1.0 - v - vh],
                        [u + uw, 1.0 - v - vh],
                    ]);
                    seg.indices.extend([base, base + 2, base + 1, base + 2, base + 3, base + 1]);
                }
                let value = |name: &str| -> Option<Value> {
                    Some(match name {
                        "World" | "WorldView" => Value::Matrix(m),
                        "WorldViewProjection" => Value::Matrix(projection * m),
                        "ViewProjection" => Value::Matrix(projection),
                        "doCameraFadeout" => Value::Floats(vec![NO_CAMERA_FADEOUT[0]]),
                        "cameraFadeoutFactor" => Value::Floats(vec![NO_CAMERA_FADEOUT[1]]),
                        _ => {
                            return defaults
                                .iter()
                                .find(|(n, _)| n == name)
                                .map(|(_, v)| Value::Floats(v.clone()));
                        }
                    })
                };
                if let Some(draw) = self.segment_draw(
                    &path,
                    &p,
                    &seg,
                    Some(ImageRef::Texture(tex)),
                    super::model::d3d_sampler(&linear_sampler(false), ANISOTROPY),
                    &value,
                    [0.0, 0.0, size.0 as f32, size.1 as f32, 0.0, 1.0],
                    &mut frame.transient,
                    &mut missing,
                ) {
                    if set_target {
                        frame.ops.push(GameOp::SetTargets { colors: vec![TargetRef::Output], depth: None });
                        set_target = false;
                    }
                    frame.ops.push(GameOp::Draw(Box::new(draw)));
                }
            }
        }
        missing
    }

    /// The draws of the frame's effect geometry, seen with `scene`'s camera, in the remaster's order; vertex data
    /// goes into `transient`.
    #[allow(clippy::too_many_arguments)]
    pub fn draws(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        meshes: &[Mesh],
        sort: SortMode,
        bodies: &mut std::collections::HashMap<usize, Vec<GameOp>>,
        frame_copy: Option<TargetHandle>,
        scene: &SceneConstants,
        viewport: [f32; 6],
        anisotropy: f32,
        transient: &mut Vec<u8>,
        missing: &mut Vec<String>,
        texture_video: Option<&aerugo_sim::field::texture_video::Shown>,
        world_texture: Option<TargetHandle>,
    ) -> EffectOps {
        let mut out = EffectOps::default();
        self.video_planes = self.video.frame(vfs, renderer, texture_video);
        if self.unread.is_none() && !meshes.is_empty() {
            let blank = TextureDesc {
                format: TexFormat::Rgba8,
                width: 1,
                height: 1,
                levels: 1,
                layers: 1,
                cube: false,
                data: vec![&[0; 4]],
                name: "unread by the effects",
            };
            self.unread = renderer
                .create_texture(&blank)
                .map_err(|e| log::error!("the effects' blank texture: {e:#}"))
                .ok();
        }
        // The effect projection of the depth correction: the view projection times the engine's view space.
        let view_projection = (scene.projection * scene.view).to_cols_array();
        let effect_projection = |z: &ZCorrection| {
            let p = aerugo_sim::chr::elements::mul(&view_projection, &z.view_space);
            let inverse = aerugo_sim::chr::elements::vu0_inverse(&p);
            (p, inverse)
        };
        // The distortions of the frame's end show in the order drawn; the others are sorted.
        let keys: Vec<_> = meshes
            .iter()
            .zip(aerugo_sim::ppp::vfx::frame_parts(meshes))
            .map(|(mesh, part)| {
                let depth = match (mesh.depth, &mesh.z_correction) {
                    _ if mesh.distortion.is_some_and(|d| d.last) => None,
                    (Depth::Unsorted, _) => None,
                    (Depth::At(z), _) => Some(z),
                    (Depth::OfQuad { quad, screen }, Some(z)) => {
                        let (p, inverse) = effect_projection(z);
                        let corners = aerugo_sim::ppp::vfx::z_correct(&quad, &p, &inverse, z.hold_at_w);
                        let mut placed = [0.0f32; 16];
                        for (j, c) in corners.iter().enumerate() {
                            placed[j * 4..j * 4 + 3].copy_from_slice(c);
                            placed[j * 4 + 3] = 1.0;
                        }
                        Some(aerugo_sim::ppp::vfx::quad_depth(&screen, &placed))
                    }
                    (Depth::OfQuad { quad, screen }, None) => {
                        Some(aerugo_sim::ppp::vfx::quad_depth(&screen, &quad.drawn))
                    }
                };
                (part, depth)
            })
            .collect();
        // (668930 at 669e26: the frame before the effects kept for them, once an entry showing it was made.)
        out.shows_frame_before =
            meshes.iter().any(|m| m.properties == aerugo_formats::vfx_shader::NOISE_BLUR);
        out.frame_shown = meshes.iter().filter_map(|m| m.distortion?.mode).next_back();
        for i in draw_order(&keys, sort) {
            let mesh = &meshes[i];
            if let Some(event) = mesh.frame_event {
                if event != FrameEvent::Sync {
                    out.frame_copies.push((out.effects.len(), event));
                }
                continue;
            }
            // A specular slot's event or a body's copy: its body's draws (made with the characters' draws).
            if let Some(body) = mesh
                .specular
                .as_deref()
                .map(|s| s.body)
                .or(mesh.body_copy.map(|c| c.body))
                .or(mesh.ps2_light.as_deref().map(|p| p.body))
            {
                match bodies.remove(&i) {
                    Some(ops) => out.effects.extend(ops),
                    None => {
                        static SAID: std::sync::atomic::AtomicBool =
                            std::sync::atomic::AtomicBool::new(false);
                        if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
                            log::error!(
                                "GAP: an effect draws body {body:#x}, which the scene was never handed (its render \
                                 instance still as it was made: 666e40 shows it as that)"
                            );
                        }
                    }
                }
                continue;
            }
            // (The bodies of a draw situation: none where no body has it.)
            if mesh.situation.is_some() {
                out.effects.extend(bodies.remove(&i).unwrap_or_default());
                continue;
            }
            if let Some(flash) = mesh.flash {
                let draw =
                    self.flash_draw(vfs, renderer, programs, flash, viewport, anisotropy, transient, missing);
                out.effects.extend(draw.map(|d| GameOp::Draw(Box::new(d))));
                continue;
            }
            let Some(path) = self.effect_path(vfs, mesh.properties) else {
                missing.push(format!("vfx shader for properties {:#x}", mesh.properties));
                continue;
            };
            let passes: Vec<_> = (0..programs.pass_count(vfs, &path, "Transparent"))
                .filter_map(|index| {
                    let key =
                        ProgramKey { cluster: path.clone(), pass: "Transparent".into(), shader: 0, index };
                    programs.get(vfs, renderer, &key)
                })
                .collect();
            let defaults: Vec<(String, Vec<f32>)> =
                self.material(vfs, &path).map(|m| m.values.clone()).unwrap_or_default();
            let flip = Mat4::from_diagonal(Vec4::new(-1.0, -1.0, 1.0, 1.0));
            let world = flip * Mat4::from_cols_array(&mesh.world);
            let z_matrix = mesh.z_matrix.map(|z| flip * Mat4::from_cols_array(&z));
            let (view, projection) = (scene.view, scene.projection);
            let lights = mesh.lights.as_deref();
            let fadeout = mesh.camera_fadeout.map_or(NO_CAMERA_FADEOUT, |distance| [1.0, distance]);
            let value = |name: &str| -> Option<Value> {
                Some(match name {
                    "World" => Value::Matrix(world),
                    "WorldView" => Value::Matrix(view * world),
                    "WorldViewProjection" => Value::Matrix(projection * view * world),
                    "ViewProjection" => Value::Matrix(projection * view),
                    "zMatrix" => Value::Matrix(z_matrix?),
                    "LvMatrix" => Value::Matrix(Mat4::from_cols_array_2d(&lights?.places)),
                    "LcMatrix" => Value::Matrix(Mat4::from_cols_array_2d(&lights?.colours)),
                    "MdiLight" => Value::Floats(vec![lights?.taken]),
                    "doCameraFadeout" => Value::Floats(vec![fadeout[0]]),
                    "cameraFadeoutFactor" => Value::Floats(vec![fadeout[1]]),
                    _ => {
                        return defaults
                            .iter()
                            .find(|(n, _)| n == name)
                            .map(|(_, v)| Value::Floats(v.clone()));
                    }
                })
            };
            // The remaster's depth correction of quads drawn with a work matrix (and the fades read after it).
            let corrected = mesh.z_correction.map(|z| {
                let (p, p_inverse) = effect_projection(&z);
                mesh.segments
                    .iter()
                    .map(|seg| {
                        let mut seg = seg.clone();
                        aerugo_sim::ppp::vfx::correct_segment(&mut seg, &p, &p_inverse, z.hold_at_w);
                        seg
                    })
                    .collect::<Vec<_>>()
            });
            for seg in corrected.as_ref().unwrap_or(&mesh.segments) {
                if seg.indices.is_empty() {
                    continue;
                }
                let texture = match (&seg.file, seg.texture) {
                    _ if mesh.distortion.is_some() => frame_copy.map(ImageRef::Target),
                    (Some(file), _) if **file == *aerugo_sim::ppp::vfx::WORLD_TEXTURE => {
                        match world_texture {
                            Some(t) => Some(ImageRef::Target(t)),
                            None => {
                                missing.push("the map drawn into a texture".into());
                                continue;
                            }
                        }
                    }
                    (Some(file), _) => match self.texture(vfs, renderer, file) {
                        Some(h) => Some(ImageRef::Texture(h)),
                        None => {
                            missing.push(format!("effect texture {file}"));
                            continue;
                        }
                    },
                    (None, Some(t)) if t.is_frame_buffer() => frame_copy.map(ImageRef::Target),
                    // (A packet without one, in an entry with textures.)
                    (None, _) => self.unread.map(ImageRef::Texture),
                };
                let sampler = super::model::d3d_sampler(&linear_sampler(seg.wraps), anisotropy);
                let ops = match mesh.distortion {
                    Some(d) if d.last => &mut out.distortions,
                    _ => &mut out.effects,
                };
                for p in &passes {
                    ops.extend(
                        self.segment_draw(
                            &path, p, seg, texture, sampler, &value, viewport, transient, missing,
                        )
                        .map(|d| GameOp::Draw(Box::new(d))),
                    );
                }
            }
        }
        out
    }
    /// A screen flash over everything drawn so far.
    #[allow(clippy::too_many_arguments)]
    fn flash_draw(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        flash: Flash,
        viewport: [f32; 6],
        anisotropy: f32,
        transient: &mut Vec<u8>,
        missing: &mut Vec<String>,
    ) -> Option<GameDraw> {
        if flash.rgba[3] == 0.0 {
            return None;
        }
        let path = format!("{SHADERS}/d3d11/screenfade.fx.phyre");
        let pass = match flash.blend {
            2 => "ScreenFadeAdditive",
            0x10 => "ScreenFadeSubtract",
            _ => "ScreenFade",
        };
        let key = ProgramKey { cluster: path.clone(), pass: pass.into(), shader: 0, index: 0 };
        let p = programs.get(vfs, renderer, &key)?;
        let seg = aerugo_sim::ppp::vfx::Segment {
            positions: vec![[-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [-1.0, 1.0, 1.0], [1.0, 1.0, 1.0]],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
            indices: vec![0, 1, 2, 3, 2, 1],
            ..Default::default()
        };
        let value = |name: &str| (name == "ScreenFadeColor").then(|| Value::Floats(flash.rgba.to_vec()));
        let sampler = super::model::d3d_sampler(&linear_sampler(false), anisotropy);
        self.segment_draw(&path, &p, &seg, None, sampler, &value, viewport, transient, missing)
    }

    /// One segment's draw with `p` (the vertex streams the program takes, its constants by `value`, the
    /// texture and the effect material's samplers).
    #[allow(clippy::too_many_arguments)]
    fn segment_draw(
        &self,
        path: &str,
        p: &super::Program,
        seg: &aerugo_sim::ppp::vfx::Segment,
        texture: Option<ImageRef>,
        sampler: SamplerDesc,
        value: &dyn Fn(&str) -> Option<Value>,
        viewport: [f32; 6],
        transient: &mut Vec<u8>,
        missing: &mut Vec<String>,
    ) -> Option<GameDraw> {
        let mut vertex_buffers = Vec::new();
        for e in &p.inputs {
            if vertex_buffers.iter().any(|v: &VertexBinding| v.slot == e.slot) {
                continue;
            }
            let (data, stride) = match e.semantic.to_ascii_uppercase().as_str() {
                // (The screen fade's quad calls them VERTEX.)
                "POSITION" | "VERTEX" => (floats(&seg.positions), 12),
                "NORMAL" => (floats(&seg.normals), 12),
                "COLOR" => (floats(&seg.colours), 16),
                "TEXCOORD" => (floats(&seg.uvs), 8),
                other => {
                    missing.push(format!("the vertices' {other} ({path})"));
                    continue;
                }
            };
            let offset = push_aligned(transient, &data);
            vertex_buffers.push(VertexBinding {
                slot: e.slot,
                buffer: BufferHandle::TRANSIENT,
                offset,
                stride,
            });
        }
        let indices: Vec<u8> = seg.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let index_at = push_aligned(transient, &indices);
        let constants = p.constants(&mut |n| value(n), &mut |n| missing.push(n.to_owned()));
        let mut images = Vec::new();
        let mut samplers = Vec::new();
        for (stage, shader) in [(Stage::Vertex, &p.vs), (Stage::Pixel, &p.ps)] {
            for r in &shader.resources {
                match r.kind {
                    // The depth buffer, which no effect reads: only soft particles would, and the game never
                    // turns those on.
                    ResourceKind::Texture if r.name == "ZBufferSampler" => {
                        images.push((stage, r.bind_point, texture.or(self.unread.map(ImageRef::Texture))?));
                    }
                    // The texture video's planes (graphicDynamicGeometryUpdateTexture binds them by name).
                    ResourceKind::Texture if r.name.starts_with("TextureSampler") && r.name.len() == 15 => {
                        let plane = match &r.name[14..] {
                            "Y" => 0,
                            "U" => 1,
                            _ => 2,
                        };
                        let Some(planes) = self.video_planes else {
                            missing.push(format!("the texture video's planes ({path})"));
                            return None;
                        };
                        images.push((stage, r.bind_point, ImageRef::Texture(planes[plane])));
                    }
                    ResourceKind::Texture => {
                        let Some(texture) = texture else {
                            missing.push(format!("the texture of an effect ({path}, {:?})", seg.texture));
                            return None;
                        };
                        images.push((stage, r.bind_point, texture));
                    }
                    ResourceKind::Sampler => samplers.push((stage, r.bind_point, sampler)),
                    _ => {}
                }
            }
        }
        Some(GameDraw {
            program: p.handle,
            state: render_state(&p.state),
            topology: match (seg.points, seg.lines) {
                (true, _) => 1,
                (_, true) => 2,
                _ => 4,
            },
            vertex_buffers,
            index: Some(IndexBinding { buffer: BufferHandle::TRANSIENT, offset: index_at, wide: false }),
            count: seg.indices.len() as u32,
            first: 0,
            base_vertex: 0,
            instances: 1,
            constants: constants.into(),
            images,
            samplers,
            viewport,
            blend_factor: [1.0; 4],
            sample_mask: u32::MAX,
            stencil_ref: p.state.stencil_ref,
        })
    }
}
