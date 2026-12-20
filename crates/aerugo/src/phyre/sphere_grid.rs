//! The Sphere Grid's 3D pass (PhyreScene::DrawMiniMap 652a10's second half): the layer manager's render objects
//! 0–9 under the grid's perspective camera (menu manager +0xbdc), each through its effect's Opaque then
//! Transparent pass (those of the two it has).
//!
//! Camera (66ca60 → 451c30): eye (−x · 3.75, sin · 1329.23 / zoom − y · 2.8125, 1 − cos · 1329.23 / zoom), target
//! (−x · 3.75, −y · 2.8125, 1), up (0, cos, sin); its world matrix's axes are s = f × up, u = s × f, −f, the eye
//! its place, and the view its inverse. Projection 456b80: vertical fov 2 · atan(0.40625), aspect 2.3703704
//! (widened with a wider output, so the sides show more), near 1, far 65536 (the main camera's), GL-style.
//! The meshes' World flips x and y, as the 2D layer's.

use std::collections::HashMap;

use aerugo_formats::dxbc::ResourceKind;
use aerugo_gfx::game::{
    BufferHandle, GameDraw, GameFrame, GameOp, ImageRef, IndexBinding, SamplerDesc, Stage, TargetDesc,
    TargetHandle, TargetRef, VertexBinding,
};
use aerugo_gfx::{Renderer, TextureHandle};
use aerugo_sim::main_menu::sphere_grid::GridView;
use aerugo_sim::main_menu::sphere_grid::hd::{Mesh, OBJECTS};
use aerugo_vfs::Vfs;
use glam::{Mat4, Vec3, Vec4};

use super::{ProgramKey, Programs, Value, fill, render_state};

const SHADERS: &str = "ffx_data/gamedata/ps3data/shaders/d3d11";

fn sampler() -> SamplerDesc {
    SamplerDesc {
        filter: 0x55,
        address: [1, 1, 1],
        mip_lod_bias: 0,
        max_anisotropy: 4,
        comparison: 1,
        border: [0; 4],
        min_lod: (-f32::MAX).to_bits(),
        max_lod: f32::MAX.to_bits(),
    }
}

fn push_aligned(out: &mut Vec<u8>, data: &[u8]) -> u64 {
    while !out.len().is_multiple_of(16) {
        out.push(0);
    }
    let at = out.len() as u64;
    out.extend_from_slice(data);
    at
}

fn floats(v: impl IntoIterator<Item = f32>) -> Vec<u8> {
    v.into_iter().flat_map(f32::to_le_bytes).collect()
}

/// 451c30: the camera's world matrix from its eye, target and up.
fn look(eye: Vec3, target: Vec3, up: Vec3) -> Mat4 {
    let up = up.normalize();
    let f = (target - eye).normalize();
    let s = f.cross(up).normalize();
    let u = s.cross(f).normalize();
    Mat4::from_cols(s.extend(0.0), u.extend(0.0), (-f).extend(0.0), eye.extend(1.0))
}

/// 456b80: Phyre's perspective (GL-style clip z).
fn perspective(fov: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let f = (std::f32::consts::FRAC_PI_2 - fov * 0.5).tan();
    let r = 1.0 / (near - far);
    Mat4::from_cols(
        Vec4::new(f / aspect, 0.0, 0.0, 0.0),
        Vec4::new(0.0, f, 0.0, 0.0),
        Vec4::new(0.0, 0.0, (near + far) * r, -1.0),
        Vec4::new(0.0, 0.0, 2.0 * near * far * r, 0.0),
    )
}

/// The grid's own targets (DrawMiniMap's): colour (RGBA8) and depth-stencil (D24S8) with the anti-aliasing's
/// samples, and the colour resolved; at the output's size.
#[derive(Debug, Clone, Copy)]
struct Targets {
    size: (u32, u32, u32),
    color: TargetHandle,
    depth: TargetHandle,
    resolved: TargetHandle,
    /// The copy of the picture the effects' distortions show.
    frame_copy: TargetHandle,
}

#[derive(Debug, Default)]
pub struct GridRenderer {
    textures: HashMap<String, Option<TextureHandle>>,
    targets: Option<Targets>,
    /// The grid's particle effects' renderer (dna.pdt's draws).
    vfx: super::vfx::VfxRenderer,
    /// What the effects could not draw, said once.
    effects_missing: Vec<String>,
}

/// The camera the grid's particle effects are drawn through: the scene's main camera (the field's), and the
/// effects' texture filtering.
pub struct EffectCamera<'a> {
    pub scene: &'a super::scene::SceneConstants,
    pub anisotropy: f32,
}

impl GridRenderer {
    fn targets(&mut self, renderer: &mut Renderer, size: (u32, u32), samples: u32) -> Option<Targets> {
        let key = (size.0.max(1), size.1.max(1), samples);
        if let Some(t) = self.targets
            && t.size == key
        {
            return Some(t);
        }
        if let Some(t) = self.targets.take() {
            for h in [t.color, t.depth, t.resolved, t.frame_copy] {
                renderer.destroy_target(h);
            }
        }
        let picture = renderer.picture_format();
        let mut make = |f: u32, n: u32| {
            renderer
                .create_target(&TargetDesc { width: key.0, height: key.1, dxgi_format: f, samples: n })
                .map_err(|e| log::error!("GAP: the sphere grid's targets: {e:#}"))
        };
        let t = Targets {
            size: key,
            color: make(picture, samples).ok()?,
            depth: make(44, samples).ok()?,
            resolved: make(picture, 1).ok()?,
            frame_copy: make(picture, 1).ok()?,
        };
        self.targets = Some(t);
        Some(t)
    }

    /// A copy of the grid's picture onto `dst` (copybuffer's CopyBuffer over a triangle covering it): onto the
    /// output, or into the frame copy the distortions show.
    #[allow(clippy::too_many_arguments)]
    fn copy_out(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        src: TargetHandle,
        dst: TargetRef,
        size: (u32, u32),
        frame: &mut GameFrame,
    ) {
        let key = ProgramKey {
            cluster: format!("{SHADERS}/copybuffer.fx.phyre"),
            pass: "CopyBuffer".into(),
            shader: 0,
            index: 0,
        };
        let Some(p) = programs.get(vfs, renderer, &key) else {
            log::error!("GAP: the sphere grid's copy (copybuffer.fx) did not load");
            return;
        };
        let pos =
            push_aligned(&mut frame.transient, &floats([-1.0, -1.0, 1.0, 3.0, -1.0, 1.0, -1.0, 3.0, 1.0]));
        let uv = push_aligned(&mut frame.transient, &floats([0.0, 0.0, 2.0, 0.0, 0.0, 2.0]));
        let mut vertex_buffers = Vec::new();
        for e in &p.inputs {
            let (offset, stride) = match e.semantic.to_ascii_uppercase().as_str() {
                "POSITION" => (pos, 12),
                "TEXCOORD" => (uv, 8),
                _ => continue,
            };
            if !vertex_buffers.iter().any(|b: &VertexBinding| b.slot == e.slot) {
                vertex_buffers.push(VertexBinding {
                    slot: e.slot,
                    buffer: BufferHandle::TRANSIENT,
                    offset,
                    stride,
                });
            }
        }
        let value = |name: &str| match name {
            "UvScaleBias" => Some(Value::Floats(vec![1.0, 1.0, 0.0, 0.0])),
            _ => None,
        };
        let mut constants = Vec::new();
        let mut missing = Vec::new();
        let mut images = Vec::new();
        let mut samplers = Vec::new();
        for (stage, shader) in [(Stage::Vertex, &p.vs), (Stage::Pixel, &p.ps)] {
            for cb in &shader.constant_buffers {
                let Some(r) = shader.resource(&cb.name) else { continue };
                let mut lookup = |n: &str| value(n);
                constants.push((stage, r.bind_point, fill(cb, &mut lookup, &mut missing)));
            }
            for r in &shader.resources {
                match r.kind {
                    ResourceKind::Texture => images.push((stage, r.bind_point, ImageRef::Target(src))),
                    ResourceKind::Sampler => samplers.push((stage, r.bind_point, sampler())),
                    _ => {}
                }
            }
        }
        frame.ops.push(GameOp::SetTargets { colors: vec![dst], depth: None });
        frame.ops.push(GameOp::Draw(Box::new(GameDraw {
            program: p.handle,
            state: render_state(&p.state),
            topology: 4,
            vertex_buffers,
            index: None,
            count: 3,
            first: 0,
            base_vertex: 0,
            instances: 1,
            constants,
            images,
            samplers,
            viewport: [0.0, 0.0, size.0 as f32, size.1 as f32, 0.0, 1.0],
            blend_factor: [1.0; 4],
            sample_mask: u32::MAX,
            stencil_ref: p.state.stencil_ref,
        })));
    }

    fn texture(&mut self, vfs: &Vfs, renderer: &mut Renderer, path: &str) -> Option<TextureHandle> {
        if let Some(t) = self.textures.get(path) {
            return *t;
        }
        let t = match crate::assets::load_texture(vfs, renderer, path) {
            Ok(t) => Some(t),
            Err(e) => {
                log::error!("GAP: the sphere grid's texture {path}: {e}");
                None
            }
        };
        self.textures.insert(path.to_owned(), t);
        t
    }

    /// The render objects `objects` (of [`OBJECTS`]) into `frame` (`size` the output in pixels): from 0 the grid's
    /// own targets set up, at 10 the particle effects drawn into its picture (through `effects`' camera), then
    /// the picture copied onto the output.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        g: &GridView,
        size: (u32, u32),
        objects: std::ops::Range<usize>,
        effects: Option<EffectCamera>,
        frame: &mut GameFrame,
    ) {
        let k = 1080.0 * 1.230_769_3;
        let y = g.camera[1] * 1080.0 * 4.0 / 1536.0;
        let x = -(g.camera[0] * 1920.0 * 0.001_953_125);
        let eye = Vec3::new(x, (g.sin * k) / g.zoom - y, 1.0 - (g.cos * k) / g.zoom);
        let target = Vec3::new(x, -y, 1.0);
        let view = look(eye, target, Vec3::new(0.0, g.cos, g.sin)).inverse();
        let wide = (size.0 as f32 / size.1 as f32) / (16.0 / 9.0);
        let fov = 2.0 * (0.40625f64).atan() as f32;
        let projection = perspective(fov, 2.370_370_4 * wide.max(1.0), 1.0, 65536.0);
        let world = Mat4::from_diagonal(Vec4::new(-1.0, -1.0, 1.0, 1.0));
        // Objects 10–14 under the menu's 2D camera (+0xa84): the UI space 1080 tall, as wide as the output, its
        // centre the screen's (World flips x and y, WorldView y and z; WVP scales by 2 / width, −2 / 1080,
        // 1.5e-5).
        let width = 1080.0 * size.0 as f32 / size.1 as f32;
        let flat = (
            Mat4::from_diagonal(Vec4::new(-1.0, -1.0, 1.0, 1.0)),
            Mat4::from_diagonal(Vec4::new(1.0, -1.0, -1.0, 1.0)),
            Mat4::from_diagonal(Vec4::new(-2.0 / width, -2.0 / 1080.0, -1.5e-5, 1.0)),
        );
        // Objects 0–9 into the grid's own targets (cleared black, depth 1, stencil 0: the links' cone layer marks
        // the stencil, the wave shows only where it is marked), resolved and copied onto the output; 10–14 onto
        // the output.
        let samples = renderer.msaa().max(1);
        let Some(t) = self.targets(renderer, size, samples) else { return };
        if objects.start == 0 {
            frame.ops.push(GameOp::ClearColor(TargetRef::Target(t.color), [0.0, 0.0, 0.0, 1.0]));
            frame.ops.push(GameOp::ClearDepth(t.depth, 1.0, 0, 3));
            frame
                .ops
                .push(GameOp::SetTargets { colors: vec![TargetRef::Target(t.color)], depth: Some(t.depth) });
        } else {
            frame.ops.push(GameOp::SetTargets { colors: vec![TargetRef::Output], depth: None });
        }
        for (i, &(kind, effect)) in OBJECTS.iter().enumerate().filter(|(i, _)| objects.contains(i)) {
            if i == 10 {
                // The effects (pppPartLoop's draws) into the grid's targets, after its 3D objects; then, when
                // there are distortions, the picture resolved and copied (cleared first) for them to show, and
                // they drawn over it (capture fx3: draws 41–49).
                if let Some(c) = effects.as_ref().filter(|_| !g.effects.is_empty()) {
                    let (plain, haze): (Vec<_>, Vec<_>) =
                        g.effects.iter().cloned().partition(|m| m.distortion.is_none());
                    self.effects(vfs, renderer, programs, &plain, g.effect_sort, None, c, size, frame);
                    if !haze.is_empty() {
                        let src = if samples > 1 {
                            frame
                                .ops
                                .push(GameOp::Resolve { src: t.color, dst: TargetRef::Target(t.resolved) });
                            t.resolved
                        } else {
                            t.color
                        };
                        frame
                            .ops
                            .push(GameOp::ClearColor(TargetRef::Target(t.frame_copy), [0.0, 0.0, 0.0, 1.0]));
                        self.copy_out(
                            vfs,
                            renderer,
                            programs,
                            src,
                            TargetRef::Target(t.frame_copy),
                            size,
                            frame,
                        );
                        frame.ops.push(GameOp::SetTargets {
                            colors: vec![TargetRef::Target(t.color)],
                            depth: Some(t.depth),
                        });
                        let copy = Some(t.frame_copy);
                        self.effects(vfs, renderer, programs, &haze, g.effect_sort, copy, c, size, frame);
                    }
                }
                let shown = if samples > 1 {
                    frame.ops.push(GameOp::Resolve { src: t.color, dst: TargetRef::Target(t.resolved) });
                    t.resolved
                } else {
                    t.color
                };
                self.copy_out(vfs, renderer, programs, shown, TargetRef::Output, size, frame);
            }
            let matrices = if i < 10 { (world, view, projection) } else { flat };
            for mesh in g.hd.kinds[usize::from(kind)].iter().filter(|m| !m.indices.is_empty()) {
                for pass in ["Opaque", "Transparent"] {
                    let cluster = format!("{SHADERS}/{effect}.fx.phyre");
                    // (An effect without the pass is not drawn in it: the menu and ability-map shaders have one.)
                    if programs.pass_count(vfs, &cluster, pass) == 0 {
                        continue;
                    }
                    let key = ProgramKey { cluster, pass: pass.into(), shader: 0, index: 0 };
                    if let Some(d) = self.one(vfs, renderer, programs, &key, mesh, matrices, size, frame) {
                        frame.ops.push(GameOp::Draw(Box::new(d)));
                    }
                }
            }
        }
    }

    /// Effect meshes into the targets set (`frame_copy` the picture their distortions show).
    #[allow(clippy::too_many_arguments)]
    fn effects(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        meshes: &[aerugo_sim::ppp::vfx::Mesh],
        sort: aerugo_sim::ppp::vfx::SortMode,
        frame_copy: Option<TargetHandle>,
        c: &EffectCamera,
        size: (u32, u32),
        frame: &mut GameFrame,
    ) {
        if meshes.is_empty() {
            return;
        }
        let mut missing = Vec::new();
        let viewport = [0.0, 0.0, size.0 as f32, size.1 as f32, 0.0, 1.0];
        let ops = self.vfx.draws(
            vfs,
            renderer,
            programs,
            meshes,
            sort,
            &mut std::collections::HashMap::new(),
            frame_copy,
            c.scene,
            viewport,
            c.anisotropy,
            &mut frame.transient,
            &mut missing,
            None,
            None,
        );
        frame.ops.extend(ops.effects);
        frame.ops.extend(ops.distortions);
        for m in missing {
            if !self.effects_missing.contains(&m) {
                log::error!("GAP: the sphere grid's effects: {m}");
                self.effects_missing.push(m);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn one(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        key: &ProgramKey,
        mesh: &Mesh,
        (world, view, projection): (Mat4, Mat4, Mat4),
        size: (u32, u32),
        frame: &mut GameFrame,
    ) -> Option<GameDraw> {
        let p = programs.get(vfs, renderer, key)?;
        let texture = match &mesh.texture {
            Some(path) => Some(self.texture(vfs, renderer, path)?),
            None => None,
        };
        let mut vertex_buffers = Vec::new();
        let v = &mesh.verts;
        for e in &p.inputs {
            if vertex_buffers.iter().any(|b: &VertexBinding| b.slot == e.slot) {
                continue;
            }
            let (data, stride) = match e.semantic.to_ascii_uppercase().as_str() {
                "POSITION" => (floats(v.iter().flat_map(|v| v.pos)), 12),
                "NORMAL" => (floats(v.iter().flat_map(|_| [0.0, 0.0, 1.0])), 12),
                "COLOR" => (floats(v.iter().flat_map(|v| v.color)), 16),
                "TEXCOORD" => (floats(v.iter().flat_map(|v| v.uv)), 8),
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
        let indices: Vec<u8> = mesh.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let index_at = push_aligned(&mut frame.transient, &indices);
        let world_view = view * world;
        let wvp = projection * world_view;
        let value = |name: &str| match name {
            "World" => Some(Value::Matrix(world)),
            "WorldView" => Some(Value::Matrix(world_view)),
            "WorldViewProjection" => Some(Value::Matrix(wvp)),
            "ColorScale" | "globalColorMask" | "globalColorMaskN" => Some(Value::Floats(vec![0.0; 4])),
            _ => None,
        };
        let mut constants = Vec::new();
        let mut missing = Vec::new();
        let mut images = Vec::new();
        let mut samplers = Vec::new();
        for (stage, shader) in [(Stage::Vertex, &p.vs), (Stage::Pixel, &p.ps)] {
            for cb in &shader.constant_buffers {
                let Some(r) = shader.resource(&cb.name) else { continue };
                let mut lookup = |n: &str| value(n);
                constants.push((stage, r.bind_point, fill(cb, &mut lookup, &mut missing)));
            }
            for r in &shader.resources {
                match r.kind {
                    ResourceKind::Texture => images.push((stage, r.bind_point, ImageRef::Texture(texture?))),
                    ResourceKind::Sampler => samplers.push((stage, r.bind_point, sampler())),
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
            count: mesh.indices.len() as u32,
            first: 0,
            base_vertex: 0,
            instances: 1,
            constants,
            images,
            samplers,
            viewport: [0.0, 0.0, size.0 as f32, size.1 as f32, 0.0, 1.0],
            blend_factor: [1.0; 4],
            sample_mask: u32::MAX,
            stencil_ref: p.state.stencil_ref,
        })
    }
}
