//! Movie player: every `*.webm` of both games, VP8 pictures shown by presentation time, Vorbis audio
//! streamed to the mixer (which also serves as the clock), fit or crop to the view.
//!
//! The pictures are drawn as the remaster's PhyFMVPlayerManager draws them (Render 6d7570): each picture's
//! Y, U and V planes in three single-channel textures (the upload a284a0, Y full size, U / V half), the target
//! cleared to black, then Phyre's fullscreen triangle (CreateFullscreenMeshInstance_oldversion a06120) through
//! video.fx's VideoScreen pass, which converts with full-range BT.601.

use super::exports::Wanted;
use std::sync::Arc;
use std::time::Instant;

use aerugo_audio::{AudioOutput, SharedStream, VoiceId};
use aerugo_debug_ui::egui;
use aerugo_formats::dxbc::ResourceKind;
use aerugo_formats::mesh::SamplerState;
use aerugo_gfx::aspect::{AspectMode, clip_transform};
use aerugo_gfx::game::{
    BufferHandle, GameDraw, GameFrame, GameOp, ImageRef, Stage, TargetRef, VertexBinding,
};
use aerugo_gfx::{Renderer, TexFormat, TextureDesc, TextureHandle};
use aerugo_vfs::Vfs;
use aerugo_video::{Chunked, Demuxer, Movie};

use crate::phyre::model::d3d_sampler;
use crate::phyre::{ProgramKey, Programs, render_state};

use super::filelist::FileList;

type VfsSource = Chunked<Box<dyn FnMut(u64, usize) -> Result<Vec<u8>, String>>>;

/// A movie file read through the archives in 4 MiB chunks.
fn source(vfs: &Arc<Vfs>, path: &str) -> Result<VfsSource, String> {
    let len = vfs.size(path).ok_or("missing")?;
    let (v, p) = (vfs.clone(), path.to_owned());
    let read: Box<dyn FnMut(u64, usize) -> Result<Vec<u8>, String>> =
        Box::new(move |at, n| v.read_range(&p, at, n as u64).map_err(|e| e.to_string()));
    Ok(Chunked::new(len, 4 << 20, read))
}

/// A movie's length in field ticks (30 a second), from its header.
pub fn movie_ticks(vfs: &Vfs, path: &str) -> Option<u32> {
    let len = vfs.size(path)?;
    let read = |at, n: usize| vfs.read_range(path, at, n as u64).map_err(|e| e.to_string());
    let demux = Demuxer::open(Chunked::new(len, 1 << 20, read)).ok()?;
    Some((demux.duration_s * 30.0).round() as u32)
}

struct Playing {
    path: String,
    movie: Movie<VfsSource>,
    /// The Y, U and V textures and the picture's size (none until the first picture is in: 6e4 unset, Render
    /// draws nothing).
    planes: Option<([TextureHandle; 3], (u32, u32))>,
    stream: Option<(SharedStream, VoiceId)>,
    started: Instant,
    paused_at: Option<f64>,
    shown: usize,
}

pub struct MoviePlayer {
    files: Option<FileList>,
    playing: Option<Playing>,
    error: Option<String>,
    mode: AspectMode,
    volume: f32,
    /// The video.fx program (the movie's own: the debug viewer has no scene).
    programs: Programs,
}

impl std::fmt::Debug for MoviePlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MoviePlayer").finish_non_exhaustive()
    }
}

impl MoviePlayer {
    /// What can be exported of what is shown.
    pub fn exports(&self) -> Vec<(&'static str, Wanted)> {
        self.playing.iter().map(|p| ("Export movie (WebM)", Wanted::File(p.path.clone()))).collect()
    }

    pub fn new() -> MoviePlayer {
        MoviePlayer {
            files: None,
            playing: None,
            error: None,
            mode: AspectMode::Fit,
            volume: 0.8,
            programs: Programs::default(),
        }
    }

    pub fn close(&mut self, renderer: &mut Renderer, audio: Option<&AudioOutput>) {
        if let Some(p) = self.playing.take() {
            if let (Some((_, id)), Some(a)) = (&p.stream, audio) {
                a.stop(*id);
            }
            for t in p.planes.into_iter().flat_map(|(t, _)| t) {
                renderer.destroy_texture(t);
            }
        }
    }

    /// The file playing, if any.
    /// Movies as loud as they are (the game's; the player of the viewer has its own slider).
    pub fn full_volume(&mut self) {
        self.volume = 1.0;
    }

    pub fn playing_path(&self) -> Option<&str> {
        self.playing.as_ref().map(|p| p.path.as_str())
    }

    pub fn open(
        &mut self,
        vfs: &Arc<Vfs>,
        renderer: &mut Renderer,
        audio: Option<&AudioOutput>,
        path: String,
    ) {
        self.close(renderer, audio);
        self.error = None;
        let result = (|| -> Result<Playing, String> {
            let movie = Movie::open(source(vfs, &path)?).map_err(|e| e.to_string())?;
            let stream = match (movie.has_audio(), audio) {
                (true, Some(a)) => {
                    let s: SharedStream = Default::default();
                    let id = a.play_stream(s.clone(), movie.audio_channels, movie.audio_rate, self.volume);
                    Some((s, id))
                }
                _ => None,
            };
            Ok(Playing {
                path,
                movie,
                planes: None,
                stream,
                started: Instant::now(),
                paused_at: None,
                shown: 0,
            })
        })();
        match result {
            Ok(p) => self.playing = Some(p),
            Err(e) => self.error = Some(e),
        }
    }

    /// Pause or go on (graphicVideoPause): the clock held, the sound held where it is.
    pub fn set_paused(&mut self, on: bool, audio: Option<&AudioOutput>) {
        let Some(p) = &mut self.playing else { return };
        if on == p.paused_at.is_some() {
            return;
        }
        if on {
            p.paused_at = Some(Self::clock(p));
        } else if let Some(t) = p.paused_at.take() {
            p.started = Instant::now() - std::time::Duration::from_secs_f64(t);
        }
        if let (Some(a), Some((_, id))) = (audio, &p.stream) {
            let params = aerugo_audio::VoiceParams { gain: self.volume, paused: on, ..Default::default() };
            a.set_params(*id, params);
        }
    }

    /// Whether a movie plays and is not paused.
    pub fn is_playing(&self) -> bool {
        self.playing.as_ref().is_some_and(|p| p.paused_at.is_none())
    }

    /// Playback position in seconds: the audio clock when there is audio, else wall time.
    fn clock(p: &Playing) -> f64 {
        if let Some(t) = p.paused_at {
            return t;
        }
        match &p.stream {
            Some((s, _)) if p.movie.audio_rate > 0 => {
                s.lock().map_or(0.0, |s| s.played_frames as f64 / f64::from(p.movie.audio_rate))
            }
            _ => p.started.elapsed().as_secs_f64(),
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        vfs: &Arc<Vfs>,
        renderer: &mut Renderer,
        audio: Option<&AudioOutput>,
    ) {
        let files = self.files.get_or_insert_with(|| FileList::new(vfs, |p| p.ends_with(".webm")));
        let mut picked = None;
        egui::Panel::left("movie-files").resizable(true).default_size(300.0).show(ui, |ui| {
            picked = files.ui(ui);
        });
        if let Some(path) = picked {
            self.open(vfs, renderer, audio, path);
        }
        egui::CentralPanel::default_margins().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.mode, AspectMode::Fit, "Fit");
                ui.radio_value(&mut self.mode, AspectMode::Crop, "Crop");
                ui.add(egui::Slider::new(&mut self.volume, 0.0..=1.0).text("volume"));
                if ui.button("Stop").clicked() {
                    self.close(renderer, audio);
                }
            });
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().warn_fg_color, e);
            }
            let Some(p) = &mut self.playing else {
                ui.label(
                    "Pick a movie on the left. Story movies have Vorbis audio; libvpx decodes the pictures.",
                );
                return;
            };
            let (t, error) = Self::advance(p, renderer);
            if let Some(e) = error {
                self.error = Some(e);
            }
            ui.label(format!(
                "{} · {}×{} · {:.1} / {:.1} s · {} pictures shown{}",
                p.path,
                p.movie.width,
                p.movie.height,
                t,
                p.movie.duration_s,
                p.shown,
                if p.movie.has_audio() {
                    format!(" · audio {} Hz", p.movie.audio_rate)
                } else {
                    String::new()
                }
            ));
            let avail = ui.available_size();
            let (rect, _) = ui.allocate_exact_size(avail, egui::Sense::hover());
            Self::paint(p, &mut self.programs, ui, vfs, renderer, rect, self.mode);
            ui.ctx().request_repaint();
        });
    }

    /// Decode up to the clock, feed the audio and upload the current picture; the clock and any error.
    fn advance(p: &mut Playing, renderer: &mut Renderer) -> (f64, Option<String>) {
        let mut error = None;
        let t = Self::clock(p);
        let t_ns = (t * 1e9) as i64;
        // Decode ahead so audio never runs dry.
        if let Err(e) = p.movie.fill(t_ns + 300_000_000) {
            error = Some(e.to_string());
        }
        let pcm = p.movie.take_audio();
        if let Some((s, _)) = &p.stream
            && let Ok(mut s) = s.lock()
        {
            s.samples.extend(pcm);
            s.finished = p.movie.ended();
        }
        if let Some(picture) = p.movie.picture_at(t_ns) {
            // The upload (a284a0): the textures take the picture's size (Y full, U / V half), then its planes.
            let size = (picture.width, picture.height);
            if p.planes.as_ref().is_none_or(|(_, s)| *s != size) {
                for t in p.planes.take().into_iter().flat_map(|(t, _)| t) {
                    renderer.destroy_texture(t);
                }
                let half = (picture.width.div_ceil(2), picture.height.div_ceil(2));
                let mut make = |(w, h): (u32, u32), data: &[u8], name: &str| {
                    renderer
                        .create_texture(&TextureDesc {
                            format: TexFormat::R8,
                            width: w,
                            height: h,
                            levels: 1,
                            layers: 1,
                            cube: false,
                            data: vec![data],
                            name,
                        })
                        .map_err(|e| error = Some(format!("the movie's {name}: {e:#}")))
                        .ok()
                };
                let y = make(size, &picture.y, "movie Y");
                let u = make(half, &picture.u, "movie U");
                let v = make(half, &picture.v, "movie V");
                if let (Some(y), Some(u), Some(v)) = (y, u, v) {
                    p.planes = Some(([y, u, v], size));
                }
            } else if let Some(([y, u, v], _)) = p.planes {
                for (handle, data) in [(y, &picture.y), (u, &picture.u), (v, &picture.v)] {
                    if let Err(e) = renderer.update_texture(handle, data) {
                        error = Some(format!("the movie's planes: {e:#}"));
                    }
                }
            }
            p.shown += 1;
        }
        (t, error)
    }

    /// The movie's frame at `px` (Render 6d7570): the target cleared to black (setClearColor 0, 0, 0, 1), then
    /// the fullscreen triangle through video.fx's VideoScreen with the planes as YChannel / UChannel /
    /// VChannel. The original's viewport is its whole target (16:9); a window of another shape gets the
    /// picture fit or cropped to it, no stretch.
    fn frame(
        p: &Playing,
        programs: &mut Programs,
        vfs: &Vfs,
        renderer: &mut Renderer,
        px: (u32, u32),
        mode: AspectMode,
    ) -> GameFrame {
        let mut frame = GameFrame::default();
        frame.ops.push(GameOp::ClearColor(TargetRef::Output, [0.0, 0.0, 0.0, 1.0]));
        let Some(([y, u, v], (w, h))) = p.planes else { return frame };
        let root = if p.path.starts_with("ffx-2_data") { "ffx-2_data" } else { "ffx_data" };
        let key = ProgramKey {
            cluster: format!("{root}/gamedata/ps3data/shaders/d3d11/video.fx.phyre"),
            pass: "VideoScreen".to_owned(),
            shader: 0,
            index: 0,
        };
        let Some(program) = programs.get(vfs, renderer, &key) else {
            log::error!("GAP: the movie's shader {} did not build; the movie is not drawn", key.cluster);
            return frame;
        };
        // The channels' sampler (initialize 6d9c80 on PSamplerState's defaults, 4be870): linear minification and
        // magnification, wrap mode 2 (clamp) on all three axes; the sampler's creation (595bf0) applies the
        // anisotropy setting as on every sampler.
        let channel_sampler = SamplerState {
            min_filter: 1,
            mag_filter: 1,
            wrap: [2; 3],
            lod_bias: 0.0,
            max_anisotropy: 1.0,
            border: [0; 4],
            flags: 0,
        };
        let anisotropy = renderer.picture().anisotropy as f32;
        let planes = [("YChannel", y), ("UChannel", u), ("VChannel", v)];
        let constants = program.constants(&mut |_| None, &mut |_| ());
        let mut images = Vec::new();
        let mut samplers = Vec::new();
        for (stage, shader) in [(Stage::Vertex, &program.vs), (Stage::Pixel, &program.ps)] {
            for r in &shader.resources {
                match r.kind {
                    ResourceKind::Texture => match planes.iter().find(|(n, _)| *n == r.name) {
                        Some((_, t)) => images.push((stage, r.bind_point, ImageRef::Texture(*t))),
                        None => log::error!("GAP: the movie's shader samples {} (not a plane)", r.name),
                    },
                    ResourceKind::Sampler => {
                        samplers.push((stage, r.bind_point, d3d_sampler(&channel_sampler, anisotropy)));
                    }
                    _ => {}
                }
            }
        }
        // Phyre's fullscreen triangle: positions (−1, −1, 1), (3, −1, 1), (−1, 3, 1), uvs (0, 0), (2, 0), (0, 2).
        let floats = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
        let positions = floats(&[-1.0, -1.0, 1.0, 3.0, -1.0, 1.0, -1.0, 3.0, 1.0]);
        let uvs = floats(&[0.0, 0.0, 2.0, 0.0, 0.0, 2.0]);
        let mut vertex_buffers = Vec::new();
        for e in &program.inputs {
            let (data, stride) = match e.semantic.to_ascii_uppercase().as_str() {
                "POSITION" => (&positions, 12),
                "TEXCOORD" => (&uvs, 8),
                other => {
                    log::error!("GAP: the movie's shader reads {other}, which the fullscreen mesh has not");
                    continue;
                }
            };
            if vertex_buffers.iter().any(|b: &VertexBinding| b.slot == e.slot) {
                continue;
            }
            while !frame.transient.len().is_multiple_of(16) {
                frame.transient.push(0);
            }
            let offset = frame.transient.len() as u64;
            frame.transient.extend_from_slice(data);
            vertex_buffers.push(VertexBinding {
                slot: e.slot,
                buffer: BufferHandle::TRANSIENT,
                offset,
                stride,
            });
        }
        // The picture's place in the window: all of it at 16:9.
        let c =
            clip_transform(w as f32 / h.max(1) as f32, px.0 as f32 / px.1.max(1) as f32, mode, [0.0, 0.0]);
        let (vw, vh) = (px.0 as f32 * c.sx, px.1 as f32 * c.sy);
        let vx = (c.tx - c.sx + 1.0) / 2.0 * px.0 as f32;
        let vy = (1.0 - (c.ty + c.sy)) / 2.0 * px.1 as f32;
        frame.ops.push(GameOp::SetTargets { colors: vec![TargetRef::Output], depth: None });
        frame.ops.push(GameOp::Draw(Box::new(GameDraw {
            program: program.handle,
            state: render_state(&program.state),
            topology: 4,
            vertex_buffers,
            index: None,
            count: 3,
            first: 0,
            base_vertex: 0,
            instances: 1,
            constants: constants.into(),
            images,
            samplers,
            viewport: [vx, vy, vw, vh, 0.0, 1.0],
            blend_factor: [1.0; 4],
            sample_mask: u32::MAX,
            stencil_ref: program.state.stencil_ref,
        })));
        frame
    }

    /// AERUGO_MOVIE_SHOT=<file>;<n>: the frame written to <file> (PPM) once n pictures were shown, whenever the
    /// file does not exist.
    fn shot(p: &Playing, renderer: &mut Renderer, frame: &GameFrame, px: (u32, u32)) {
        if let Ok(spec) = std::env::var("AERUGO_MOVIE_SHOT")
            && let Some((path, n)) = spec.split_once(';')
            && n.parse::<usize>().is_ok_and(|n| p.shown >= n)
            && !std::path::Path::new(path).exists()
        {
            match renderer.render_frame_offscreen(frame.clone(), px) {
                Ok(pixels) => {
                    let mut data = format!("P6\n{} {}\n255\n", px.0, px.1).into_bytes();
                    data.extend(pixels.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
                    if let Err(e) = std::fs::write(path, data) {
                        log::warn!("{path}: {e}");
                    }
                }
                Err(e) => log::warn!("movie shot: {e:#}"),
            }
        }
    }

    /// Draw the current picture into `rect` through the game's renderer.
    #[allow(clippy::too_many_arguments)]
    fn paint(
        p: &Playing,
        programs: &mut Programs,
        ui: &mut egui::Ui,
        vfs: &Vfs,
        renderer: &mut Renderer,
        rect: egui::Rect,
        mode: AspectMode,
    ) {
        let ppp = ui.ctx().pixels_per_point();
        let px =
            ((rect.width() * ppp).round().max(1.0) as u32, (rect.height() * ppp).round().max(1.0) as u32);
        let id = match renderer.viewport_texture(px) {
            Ok(id) => id,
            Err(e) => {
                log::error!("the movie's picture: {e:#}");
                return;
            }
        };
        let frame = Self::frame(p, programs, vfs, renderer, px, mode);
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        ui.painter().image(id, rect, uv, egui::Color32::WHITE);
        Self::shot(p, renderer, &frame, px);
        renderer.submit_frame(frame);
    }

    /// The field's frame while a movie plays, at `px` (for the field runner; none when nothing plays): the
    /// frame's movie path (PhyreScene::render 668930 with [112a008] → RenderVideoAndItsUI 653960) clears the
    /// main target to black and draws the movie into it (Render 6d7570; nothing before the first picture is in),
    /// and the scene is not drawn; the caller draws the 2D layer and the rest over this base.
    pub fn base_frame(&mut self, vfs: &Vfs, renderer: &mut Renderer, px: (u32, u32)) -> Option<GameFrame> {
        self.base_frame_into(vfs, renderer, px, TargetRef::Output)
    }

    /// [`Self::base_frame`] drawn into `target` (the scene's colour, when the film path draws the scene over it).
    pub fn base_frame_into(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        px: (u32, u32),
        target: TargetRef,
    ) -> Option<GameFrame> {
        let p = self.playing.as_mut()?;
        let (_, error) = Self::advance(p, renderer);
        if error.is_some() {
            self.error = error;
        }
        let mut frame = Self::frame(p, &mut self.programs, vfs, renderer, px, AspectMode::Fit);
        Self::shot(p, renderer, &frame, px);
        if target != TargetRef::Output {
            retarget(&mut frame.ops, target);
        }
        Some(frame)
    }
}

/// The film's ops drawn into `target` in place of the window's picture.
fn retarget(ops: &mut [GameOp], target: TargetRef) {
    for op in ops {
        match op {
            GameOp::ClearColor(t, _) if *t == TargetRef::Output => *t = target,
            GameOp::SetTargets { colors, .. } => {
                for c in colors.iter_mut().filter(|c| **c == TargetRef::Output) {
                    *c = target;
                }
            }
            _ => {}
        }
    }
}
