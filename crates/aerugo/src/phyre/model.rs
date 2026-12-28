//! Models as the remaster's renderer draws them: every vertex stream uploaded as it is stored (the effects'
//! input layouts name the stream each input reads), indices as stored, textures by asset, and per segment the
//! draws of its material's effect pass.

use std::collections::HashMap;
use std::sync::Arc;

use aerugo_formats::effect::effect_cluster_path;
use aerugo_formats::mesh::{self, Material, Model, SamplerState, Segment};
use aerugo_formats::phyre::Cluster;
use aerugo_gfx::Renderer;
use aerugo_gfx::TextureHandle;
use aerugo_gfx::game::{
    BufferHandle, Constants, GameDraw, ImageRef, IndexBinding, SamplerDesc, Stage, VertexBinding,
};
use aerugo_vfs::Vfs;
use glam::Mat4;

use super::{Program, ProgramKey, Programs, Value, by_effect, jobs, render_state, unsupplied};

/// A vertex stream on the GPU.
#[derive(Debug, Clone)]
pub struct GpuStream {
    pub semantic: String,
    pub set: u8,
    pub buffer: BufferHandle,
    pub stride: u32,
}

#[derive(Debug, Clone)]
pub struct GpuSegment {
    pub source: usize,
    pub streams: Vec<GpuStream>,
    pub index: BufferHandle,
    pub wide: bool,
    pub count: u32,
}

#[derive(Debug, Clone)]
pub struct GpuMesh {
    pub source: usize,
    pub segments: Vec<GpuSegment>,
    /// The mesh's skeleton (skinned meshes).
    pub skeleton: Option<aerugo_formats::skeleton::Skeleton>,
}

/// A model cluster uploaded for drawing with the games' shaders.
#[derive(Debug)]
pub struct GameModel {
    pub path: String,
    pub game: aerugo_formats::Game,
    pub model: Model,
    pub meshes: Vec<GpuMesh>,
    pub textures: HashMap<String, Option<TextureHandle>>,
    buffers: Vec<BufferHandle>,
    pub rays: std::sync::Mutex<ForRays>,
}

/// What a model has for the rays: made when a frame first asks for it, from its file, which is kept until then when it was
/// read with the rays on.
#[derive(Debug, Default)]
pub struct ForRays {
    pub cluster: Option<Cluster>,
    pub made: Option<Arc<super::rays::ModelRays>>,
}

/// A texture cluster read and parsed, ready to upload.
#[derive(Debug)]
pub struct PreparedTexture {
    path: String,
    data: crate::assets::TextureData,
    texture: aerugo_formats::texture::Texture,
}

impl PreparedTexture {
    /// Read and parse a texture cluster (any thread).
    pub fn read(vfs: &Vfs, path: &str) -> Result<PreparedTexture, String> {
        let (data, texture) = crate::assets::read_texture(vfs, path)?;
        Ok(PreparedTexture { path: path.to_owned(), data, texture })
    }

    /// Upload it (the render thread).
    pub fn upload(&self, renderer: &mut Renderer) -> Result<TextureHandle, String> {
        crate::assets::upload_texture(renderer, &self.path, &self.data, &self.texture)
    }
}

/// A model cluster read and parsed with its textures, ready to upload: everything [`GameModel::load`] does
/// short of the GPU, so that a worker thread can do it.
#[derive(Debug)]
pub struct PreparedModel {
    path: String,
    game: aerugo_formats::Game,
    cluster: Cluster,
    model: Model,
    /// The materials' textures by asset, in the order they are met.
    textures: Vec<(String, Result<PreparedTexture, String>)>,
    skeletons: Vec<Option<aerugo_formats::skeleton::Skeleton>>,
    /// The textures the model's asset header lists, by archive path (see [`PreparedModel::asset_textures`]).
    asset_textures: Vec<(String, Result<PreparedTexture, String>)>,
    /// The materials' textures made already ([`PreparedModel::upload_one`]).
    made: HashMap<String, Option<TextureHandle>>,
}

impl PreparedModel {
    /// Read and parse a model cluster and its textures (any thread).
    pub fn read(vfs: &Vfs, path: &str) -> Result<PreparedModel, String> {
        let cluster =
            Cluster::parse(vfs.read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let model = mesh::read_model(&cluster).map_err(|e| e.to_string())?;
        let game = crate::assets::game_of_path(path);
        // The asset loads every effect variant the cluster imports, also those of materials nothing draws
        // with (the clusters keep such materials); read them as the asset does.
        for u in 0..cluster.user_fixups.len() {
            if let Some((id, class)) = cluster.import(u)
                && class == "PEffectVariant"
                && let Some(p) = aerugo_formats::effect::effect_cluster_path(game, &id)
            {
                match crate::assets::effect_at(vfs, &p) {
                    Some(e) => super::translations::ahead(&e),
                    None => log::error!("GAP: {path} imports {id}, which does not load"),
                }
            }
        }
        let mut textures: Vec<(String, Result<PreparedTexture, String>)> = Vec::new();
        let mut skeletons = Vec::new();
        for m in &model.meshes {
            for mat in &m.materials {
                for t in &mat.textures {
                    if textures.iter().any(|(a, _)| a == &t.asset) {
                        continue;
                    }
                    let p = mesh::texture_cluster_path(path, &t.asset);
                    let read = PreparedTexture::read(vfs, &p).map_err(|e| format!("{p}: {e}"));
                    textures.push((t.asset.clone(), read));
                }
            }
            skeletons.push(
                aerugo_formats::skeleton::read_skeleton(&cluster, m.mesh)
                    .filter(|_| m.segments.iter().any(|s| s.stream("SkinIndices").is_some())),
            );
        }
        let asset_textures = asset_files(vfs, path);
        Ok(PreparedModel {
            path: path.to_owned(),
            game,
            cluster,
            model,
            textures,
            skeletons,
            asset_textures,
            made: HashMap::new(),
        })
    }

    /// The textures the model's asset header lists, read and parsed (to upload into the run-time texture cache).
    pub fn asset_textures(&mut self) -> Vec<(String, Result<PreparedTexture, String>)> {
        std::mem::take(&mut self.asset_textures)
    }

    /// Upload one more of the materials' textures ahead of the rest; false when all are.
    pub fn upload_one(&mut self, renderer: &mut Renderer) -> bool {
        let Some((asset, read)) = self.textures.pop() else { return false };
        let h = read.and_then(|t| t.upload(renderer)).map_err(|e| log::warn!("{e}")).ok();
        self.made.insert(asset, h);
        true
    }

    /// Give back the asset header's textures that are still to upload.
    pub fn return_asset_textures(&mut self, left: Vec<(String, Result<PreparedTexture, String>)>) {
        self.asset_textures.extend(left);
    }

    /// The effects of its materials.
    pub fn effects(&self) -> impl Iterator<Item = &str> {
        self.model.meshes.iter().flat_map(|m| &m.materials).map(|m| m.effect.as_str())
    }

    pub fn game(&self) -> aerugo_formats::Game {
        self.game
    }

    /// Let go of the textures made, when it is not to be drawn after all.
    pub fn discard(self, renderer: &mut Renderer) {
        for h in self.made.into_values().flatten() {
            renderer.destroy_texture(h);
        }
    }

    /// Upload the vertex streams, the indices and the textures (the render thread).
    pub fn upload(self, renderer: &mut Renderer) -> Result<GameModel, String> {
        let PreparedModel { path, game, cluster, model, textures: prepared, skeletons, made, .. } = self;
        let vb = cluster.vertex_buffer();
        let ib = cluster.index_buffer();
        let mut buffers = Vec::new();
        let mut meshes = Vec::new();
        for ((mi, m), skeleton) in model.meshes.iter().enumerate().zip(skeletons) {
            let mut segments = Vec::new();
            for (si, seg) in m.segments.iter().enumerate() {
                let mut streams = Vec::new();
                for s in &seg.streams {
                    let Some(data) = vb.get(s.data.clone()) else { continue };
                    let b = renderer.create_buffer(data, false).map_err(|e| format!("{e:#}"))?;
                    buffers.push(b);
                    streams.push(GpuStream {
                        semantic: s.semantic.clone(),
                        set: s.set,
                        buffer: b,
                        stride: s.stride,
                    });
                }
                let Some(idx) = ib.get(seg.indices.clone()) else { continue };
                let index = renderer.create_buffer(idx, true).map_err(|e| format!("{e:#}"))?;
                buffers.push(index);
                segments.push(GpuSegment {
                    source: si,
                    streams,
                    index,
                    wide: seg.wide_indices,
                    count: seg.index_count,
                });
            }
            // (Drawn in four rounds: 5b9a90.)
            segments.retain(|s: &GpuSegment| m.segments[s.source].render_order < 4);
            segments.sort_by_key(|s| m.segments[s.source].render_order);
            meshes.push(GpuMesh { source: mi, segments, skeleton });
        }
        let mut textures = made;
        for (asset, read) in prepared {
            let h = read.and_then(|t| t.upload(renderer)).map_err(|e| log::warn!("{e}")).ok();
            textures.insert(asset, h);
        }
        let cluster = super::rays::wanted().then_some(cluster);
        let rays = std::sync::Mutex::new(ForRays { cluster, made: None });
        Ok(GameModel { path, game, model, meshes, textures, buffers, rays })
    }
}

/// The files the model's asset header lists (`<dir>/<name>.ahwin32` beside its `mdl` folder: the textures,
/// texture swaps, effect textures, shaders), read with the asset as the remaster's loader does: the textures
/// parsed for the run-time texture cache, the rest looked for (one that is not there is a gap).
fn asset_files(vfs: &Vfs, model: &str) -> Vec<(String, Result<PreparedTexture, String>)> {
    let Some((dir, _)) = model.rsplit_once("/mdl/") else { return Vec::new() };
    let Some(name) = dir.rsplit('/').next() else { return Vec::new() };
    let header = format!("{dir}/{name}.ahwin32");
    let Ok(text) = vfs.read(&header) else { return Vec::new() };
    let (files, _) = aerugo_sim::field::texture_animation::asset_header(&String::from_utf8_lossy(&text), "");
    let mut textures = Vec::new();
    for f in files {
        if f.ends_with(".dds.phyre") {
            let read = PreparedTexture::read(vfs, &f).map_err(|e| format!("{header} lists {f}: {e}"));
            textures.push((f, read));
        } else if f != model && !vfs.exists(&f) {
            log::error!("GAP: {header} lists {f}, which is not there");
        }
    }
    textures
}

impl GameModel {
    pub fn load(vfs: &Vfs, renderer: &mut Renderer, path: &str) -> Result<GameModel, String> {
        PreparedModel::read(vfs, path)?.upload(renderer)
    }

    pub fn destroy(&self, renderer: &mut Renderer) {
        if let Some(r) = self.rays.lock().ok().and_then(|mut r| r.made.take()) {
            r.destroy(renderer);
        }
        for &b in &self.buffers {
            renderer.destroy_buffer(b);
        }
        for &h in self.textures.values().flatten() {
            renderer.destroy_texture(h);
        }
    }
}

/// The Direct3D 11 sampler the remaster makes from a Phyre sampler state: filter from the minification and
/// magnification filters (anisotropic whenever the anisotropy setting is over 1; comparison with flag bit 6),
/// address modes 1 wrap, 3 border, 4 mirror and otherwise clamp, the LOD bias, the anisotropy (the setting's,
/// rounded, when it is over 1), comparison less-or-equal or never, the border colour from its bytes, and
/// Direct3D's default LOD range.
pub fn d3d_sampler(s: &SamplerState, anisotropy: f32) -> SamplerDesc {
    let mag = u32::from(s.mag_filter != 0) * 4;
    let mut filter = match s.min_filter {
        0 | 2 => mag,
        1 | 3 => mag + 0x10,
        4 => mag + 0x1,
        5 => mag + 0x11,
        _ => 0,
    };
    if anisotropy > 1.0 {
        filter = 0x55;
    }
    let compare = s.flags >> 6 & 1 != 0;
    if compare {
        filter |= 0x80;
    }
    let address = |w: u8| match w {
        1 => 1,
        3 => 4,
        4 => 2,
        _ => 3,
    };
    let max_aniso = if anisotropy > 1.0 { anisotropy.round() } else { s.max_anisotropy };
    SamplerDesc {
        filter,
        address: s.wrap.map(address),
        mip_lod_bias: s.lod_bias.to_bits(),
        max_anisotropy: max_aniso.round() as u32,
        comparison: if compare { 4 } else { 1 },
        border: s.border.map(|b| (f32::from(b) / 255.0).to_bits()),
        ..SamplerDesc::default()
    }
}

/// Per-draw values besides the material's: `name → value` (scene constants, world matrices, lights…). They are asked
/// for on other threads, after the draw is made.
pub type Values = dyn Fn(&str) -> Option<Value> + Send + Sync;

/// The material's values: numbers by name.
fn material_value(m: &Material, name: &str) -> Option<Value> {
    m.value(name).map(|v| Value::Floats(v.to_vec()))
}

/// Material parameters the engine writes at run time (the texture animation managers, the shadow manager):
/// texture parameters by name (`None`: the engine's empty texture; a render target for the shadow maps) and
/// sampler parameters by name.
#[derive(Debug, Default, Clone)]
pub struct Overrides {
    pub textures: Vec<(&'static str, Option<ImageRef>)>,
    pub samplers: Vec<(&'static str, SamplerState)>,
    /// Vertex streams the engine writes each frame (a cloth segment's): the stream's semantic, its data's
    /// offset in the frame's transient bytes and its stride.
    pub streams: Vec<(&'static str, u64, u32)>,
    /// The effect the material is swapped for ([`aerugo_sim::ppp::Surface`]).
    pub effect: Option<&'static str>,
}

/// The draws of one segment in one scene pass of its material's effect (`shader` picks the light count).
#[allow(clippy::too_many_arguments)]
pub fn segment_draws(
    vfs: &Vfs,
    renderer: &mut Renderer,
    programs: &mut Programs,
    model: &Arc<GameModel>,
    mesh: &GpuMesh,
    seg: &GpuSegment,
    pass: &str,
    shader: usize,
    values: &Arc<Values>,
    anisotropy: f32,
    viewport: [f32; 6],
    overrides: &Overrides,
) -> Vec<GameDraw> {
    let source = &model.model.meshes[mesh.source];
    let fseg: &Segment = &source.segments[seg.source];
    let Some(material) = source.materials.get(fseg.material as usize) else { return Vec::new() };
    let effect = overrides.effect.unwrap_or(&material.effect);
    let Some(cluster) = programs.cluster(model.game, effect) else { return Vec::new() };
    let passes = programs.pass(vfs, renderer, &cluster, pass, shader);
    let empty = programs.empty_textures(renderer);
    let place = (mesh.source, fseg.material as usize);
    passes
        .iter()
        .map(|p| draw(p, model, material, place, fseg, seg, values, anisotropy, viewport, empty, overrides))
        .collect()
}

/// The texture animation manager's parameters (AnimSampler, AnimSampler2 … AnimSampler6).
fn animation_slot(name: &str) -> bool {
    name.strip_prefix("AnimSampler").is_some_and(|n| matches!(n, "" | "2" | "3" | "4" | "5" | "6"))
}

/// `D3D_SRV_DIMENSION_TEXTURECUBE`.
const CUBE: u32 = 9;

#[allow(clippy::too_many_arguments)]
fn draw(
    p: &Arc<Program>,
    model: &Arc<GameModel>,
    material: &Material,
    (mesh, material_at): (usize, usize),
    fseg: &Segment,
    seg: &GpuSegment,
    values: &Arc<Values>,
    anisotropy: f32,
    viewport: [f32; 6],
    empty: [Option<aerugo_gfx::TextureHandle>; 2],
    overrides: &Overrides,
) -> GameDraw {
    let (constants, to_come) = Constants::later();
    let (program, of, values) = (p.clone(), model.clone(), values.clone());
    jobs::push(Box::new(move || {
        let material = &of.model.meshes[mesh].materials[material_at];
        let mut value = |name: &str| values(name).or_else(|| material_value(material, name));
        to_come.set(program.constants(&mut value, &mut |name| unsupplied(&[name])));
    }));
    let mut images = Vec::new();
    let mut samplers = Vec::new();
    for (stage, shader) in [(Stage::Vertex, &p.vs), (Stage::Pixel, &p.ps)] {
        for r in &shader.resources {
            match r.kind {
                aerugo_formats::dxbc::ResourceKind::Texture => {
                    let empty = empty[usize::from(r.dimension == CUBE)];
                    if let Some((_, h)) = overrides.textures.iter().find(|(n, _)| *n == r.name) {
                        match h.or(empty.map(ImageRef::Texture)) {
                            Some(h) => images.push((stage, r.bind_point, h)),
                            None => unsupplied(&["texture ", &r.name, " (run-time)"]),
                        }
                        continue;
                    }
                    let binding = material.textures.iter().find(|t| t.parameter == r.name);
                    match binding.map(|t| (t, model.textures.get(&t.asset).copied().flatten())) {
                        Some((_, Some(h))) => images.push((stage, r.bind_point, ImageRef::Texture(h))),
                        Some((t, None)) => {
                            unsupplied(&["texture ", &r.name, " (", &t.asset, " not loaded)"]);
                            images.extend(empty.map(|h| (stage, r.bind_point, ImageRef::Texture(h))));
                        }
                        // An empty parameter reads zeros, and the object is drawn (see `Programs::empty_textures`). One
                        // that is no animation slot is said once: the material names none (the Al Bhed ship's
                        // EnvironmentMapSampler), or the engine writes it and the port does not yet.
                        None => {
                            if !animation_slot(&r.name) {
                                unsupplied(&["texture ", &r.name, " in ", &model.path]);
                            }
                            images.extend(empty.map(|h| (stage, r.bind_point, ImageRef::Texture(h))));
                        }
                    }
                }
                aerugo_formats::dxbc::ResourceKind::Sampler => {
                    let state = overrides
                        .samplers
                        .iter()
                        .find(|(n, _)| *n == r.name)
                        .map(|(_, s)| *s)
                        .or_else(|| material.samplers.iter().find(|(n, _)| *n == r.name).map(|(_, s)| *s))
                        .or_else(|| {
                            material
                                .textures
                                .iter()
                                .find(|t| r.name.strip_suffix("State") == Some(t.parameter.as_str()))
                                .and_then(|t| t.sampler)
                        });
                    match state {
                        Some(s) => samplers.push((stage, r.bind_point, d3d_sampler(&s, anisotropy))),
                        // A swapped material's own sampler parameter nobody set: Direct3D's default state.
                        None if overrides.effect.is_some() => {
                            samplers.push((stage, r.bind_point, SamplerDesc::default()));
                        }
                        None => unsupplied(&["sampler ", &r.name]),
                    }
                }
                _ => {}
            }
        }
    }
    // Vertex streams: each input slot reads the stream its layout element names, in the set the instance binds
    // to that semantic index.
    let mut vertex_buffers = Vec::new();
    for e in &p.inputs {
        if vertex_buffers.iter().any(|v: &VertexBinding| v.slot == e.slot) {
            continue;
        }
        if let Some(&(_, offset, stride)) = overrides.streams.iter().find(|o| o.0 == e.stream) {
            vertex_buffers.push(VertexBinding {
                slot: e.slot,
                buffer: BufferHandle::TRANSIENT,
                offset,
                stride,
            });
            continue;
        }
        let set = fseg.input_set(&e.stream, e.index as u8);
        let stream = seg.streams.iter().find(|s| s.semantic == e.stream && s.set == set).or_else(|| {
            let mut all = seg.streams.iter().filter(|s| s.semantic == e.stream);
            let first = all.next();
            if all.next().is_none() { first } else { None }
        });
        match stream {
            Some(s) => vertex_buffers.push(VertexBinding {
                slot: e.slot,
                buffer: s.buffer,
                offset: 0,
                stride: s.stride,
            }),
            // A stream the segment does not have reads as zeros (Direct3D's unbound buffer): the frame's first bytes,
            // for every vertex.
            None => {
                vertex_buffers.push(VertexBinding {
                    slot: e.slot,
                    buffer: BufferHandle::TRANSIENT,
                    offset: 0,
                    stride: 0,
                });
                unsupplied(&["stream ", &e.stream]);
            }
        }
    }
    GameDraw {
        program: p.handle,
        state: render_state(&p.state),
        topology: 4,
        vertex_buffers,
        index: Some(IndexBinding { buffer: seg.index, offset: 0, wide: seg.wide }),
        count: seg.count,
        first: 0,
        base_vertex: 0,
        instances: 1,
        constants,
        images,
        samplers,
        viewport,
        blend_factor: [1.0; 4],
        sample_mask: u32::MAX,
        stencil_ref: p.state.stencil_ref,
    }
}

/// The zero bytes a frame's own data starts with, for the streams a segment does not have.
pub const NO_STREAM_BYTES: usize = 16;

/// The scene pass a material draws in: its effect's `Opaque` or `Transparent` pass (whichever it has first).
pub fn main_pass(vfs: &Vfs, game: aerugo_formats::Game, material: &Material) -> Option<(String, bool)> {
    let e = crate::assets::load_effect(vfs, game, &material.effect)?;
    let p = e.main_pass()?;
    Some((p.kind.clone(), e.is_transparent()))
}

/// World-space values every draw of an object takes: its world matrix and the products with the camera.
pub fn object_values(world: Mat4, view: Mat4, projection: Mat4) -> impl Fn(&str) -> Option<Value> {
    move |name: &str| {
        Some(Value::Matrix(match name {
            "World" => world,
            "WorldView" => view * world,
            "WorldInverse" => world.inverse(),
            "WorldViewProjection" => projection * view * world,
            "WorldViewInverse" => (view * world).inverse(),
            _ => return None,
        }))
    }
}

/// The effect variants a cluster path has, cached (for `has_pass`), and the materials' main passes.
impl Programs {
    /// [`main_pass`], read once per effect (a frame's draws ask it for every segment).
    pub fn main_pass(
        &mut self,
        vfs: &Vfs,
        game: aerugo_formats::Game,
        material: &Material,
    ) -> Option<(Arc<str>, bool)> {
        let known = by_effect(&mut self.main_passes, game);
        if let Some(p) = known.get(&material.effect) {
            return p.clone();
        }
        let p = main_pass(vfs, game, material).map(|(pass, transparent)| (Arc::from(pass), transparent));
        known.insert(material.effect.clone(), p.clone());
        p
    }

    /// The path of an effect's cluster ([`effect_cluster_path`]), made once.
    pub fn cluster(&mut self, game: aerugo_formats::Game, effect: &str) -> Option<Arc<str>> {
        let known = by_effect(&mut self.clusters, game);
        if let Some(c) = known.get(effect) {
            return c.clone();
        }
        let c: Option<Arc<str>> = effect_cluster_path(game, effect).map(Arc::from);
        known.insert(effect.to_owned(), c.clone());
        c
    }

    /// The programs of an effect's scene pass, one for each of its shader passes. (Effects without one shader per
    /// light count take their only one.)
    pub fn pass(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        cluster: &Arc<str>,
        pass: &str,
        shader: usize,
    ) -> Arc<[Arc<Program>]> {
        let known =
            self.passes.get(cluster).and_then(|l| l.iter().find(|(k, s, _)| k == pass && *s == shader));
        if let Some((_, _, programs)) = known {
            return programs.clone();
        }
        let of = if self.has_pass(vfs, cluster, pass, shader, 0) { shader } else { 0 };
        let mut programs = Vec::new();
        for index in 0.. {
            let key = ProgramKey { cluster: cluster.to_string(), pass: pass.to_owned(), shader: of, index };
            let Some(p) = self.get(vfs, renderer, &key) else { break };
            programs.push(p);
            if !self.has_pass(vfs, cluster, pass, of, index + 1) {
                break;
            }
        }
        let programs: Arc<[Arc<Program>]> = programs.into();
        self.passes.entry(cluster.clone()).or_default().push((pass.to_owned(), shader, programs.clone()));
        programs
    }

    /// Whether a material's effect sets the switches ADDITIONAL_ZPREPASS and BUILT_IN_ZPREPASS (to anything
    /// but an empty value), read once per effect: what the scene's Z pre-pass goes by (651070).
    pub fn z_pre_switches(
        &mut self,
        vfs: &Vfs,
        game: aerugo_formats::Game,
        material: &Material,
    ) -> (bool, bool) {
        let known = by_effect(&mut self.z_pre_switches, game);
        if let Some(&switches) = known.get(&material.effect) {
            return switches;
        }
        let switches = {
            let e = crate::assets::load_effect(vfs, game, &material.effect);
            let set = |name: &str| {
                e.as_ref().is_some_and(|e| e.switches.iter().any(|(n, v)| n == name && !v.is_empty()))
            };
            (set("ADDITIONAL_ZPREPASS"), set("BUILT_IN_ZPREPASS"))
        };
        known.insert(material.effect.clone(), switches);
        switches
    }

    /// The pass of a material while its character fades: the remaster's override, `FakeTransparent`, where the
    /// effect has it (none: it keeps its main pass).
    pub fn fading_pass(
        &mut self,
        vfs: &Vfs,
        game: aerugo_formats::Game,
        material: &Material,
        shader: usize,
    ) -> Option<&'static str> {
        const FADING: &str = "FakeTransparent";
        let cluster = self.cluster(game, &material.effect)?;
        (self.has_pass(vfs, &cluster, FADING, shader, 0) || self.has_pass(vfs, &cluster, FADING, 0, 0))
            .then_some(FADING)
    }

    /// The pass of a material whose character an effect draws with its HSV shift (64faa0): `HSVPass`, where
    /// the effect has it (none: it keeps its main pass).
    pub fn hsv_pass(
        &mut self,
        vfs: &Vfs,
        game: aerugo_formats::Game,
        material: &Material,
        shader: usize,
    ) -> Option<&'static str> {
        const HSV: &str = "HSVPass";
        let cluster = self.cluster(game, &material.effect)?;
        (self.has_pass(vfs, &cluster, HSV, shader, 0) || self.has_pass(vfs, &cluster, HSV, 0, 0))
            .then_some(HSV)
    }

    pub fn has_pass(&mut self, vfs: &Vfs, cluster: &str, pass: &str, shader: usize, index: usize) -> bool {
        if !self.shapes.contains_key(cluster) {
            let shape = crate::assets::effect_at(vfs, cluster)
                .map(|e| {
                    e.scene_passes
                        .iter()
                        .map(|sp| (sp.kind.clone(), sp.shaders.iter().map(Vec::len).collect()))
                        .collect()
                })
                .unwrap_or_default();
            self.shapes.insert(cluster.to_owned(), shape);
        }
        let shape = &self.shapes[cluster];
        shape.iter().any(|(k, counts): &(String, Vec<usize>)| {
            k == pass && counts.get(shader).is_some_and(|&n| index < n)
        })
    }
}
