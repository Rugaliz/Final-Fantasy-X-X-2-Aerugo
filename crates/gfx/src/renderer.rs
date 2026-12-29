//! Windowed renderer: swapchain, frames in flight, the quad pipeline and egui drawing.

use std::collections::HashMap;

use anyhow::{Context as _, Result, bail};
use ash::vk;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

use crate::context::{Context, ContextOptions};
use crate::quad::{Quad, QuadPipeline};
use crate::scene::{SceneState, Target, VIEWPORT_FORMAT, Viewport};
use crate::swapchain::{PresentMode, Swapchain, color_range};
use crate::texture::{Texture, TextureDesc};

const FRAMES_IN_FLIGHT: usize = 2;
/// Descriptor sets available for textures shown in the UI.
const UI_TEXTURE_SETS: u32 = 4096;

/// A texture owned by the renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextureHandle(u64);

/// One UI view of a texture: layer, level, nearest filtering.
type ViewKey = (u32, u32, bool);

#[derive(Debug)]
struct TextureEntry {
    texture: Texture,
    /// The archive file it was read from, for one the texture quality changes.
    source: Option<String>,
    views: HashMap<ViewKey, (vk::ImageView, vk::DescriptorSet, egui::TextureId)>,
}

/// Descriptor objects for showing our textures through egui (its layout: one combined image sampler).
#[derive(Debug)]
struct UiTextures {
    layout: vk::DescriptorSetLayout,
    pool: vk::DescriptorPool,
    linear: vk::Sampler,
    nearest: vk::Sampler,
}

impl UiTextures {
    fn new(device: &ash::Device) -> Result<UiTextures> {
        let bindings = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)];
        let sizes = [vk::DescriptorPoolSize {
            ty: vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
            descriptor_count: UI_TEXTURE_SETS,
        }];
        let sampler = |filter: vk::Filter| {
            vk::SamplerCreateInfo::default()
                .mag_filter(filter)
                .min_filter(filter)
                .mipmap_mode(vk::SamplerMipmapMode::NEAREST)
                .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .max_lod(vk::LOD_CLAMP_NONE)
        };
        // SAFETY: valid device and create infos.
        unsafe {
            Ok(UiTextures {
                layout: device.create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                    None,
                )?,
                pool: device.create_descriptor_pool(
                    &vk::DescriptorPoolCreateInfo::default()
                        .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
                        .max_sets(UI_TEXTURE_SETS)
                        .pool_sizes(&sizes),
                    None,
                )?,
                linear: device.create_sampler(&sampler(vk::Filter::LINEAR), None)?,
                nearest: device.create_sampler(&sampler(vk::Filter::NEAREST), None)?,
            })
        }
    }

    /// # Safety
    /// No set from the pool may still be in use.
    unsafe fn destroy(&self, device: &ash::Device) {
        // SAFETY: guaranteed by the caller.
        unsafe {
            device.destroy_sampler(self.linear, None);
            device.destroy_sampler(self.nearest, None);
            device.destroy_descriptor_pool(self.pool, None);
            device.destroy_descriptor_set_layout(self.layout, None);
        }
    }
}

/// Egui output for one frame.
#[derive(Debug)]
pub struct EguiFrame<'a> {
    pub textures: &'a egui::TexturesDelta,
    pub primitives: &'a [egui::ClippedPrimitive],
    pub pixels_per_point: f32,
}

/// What to draw in one frame.
#[derive(Debug)]
pub struct FrameInput<'a> {
    pub clear_color: [f32; 4],
    pub quads: &'a [Quad],
    pub egui: Option<EguiFrame<'a>>,
}

struct FrameSlot {
    pool: vk::CommandPool,
    cmd: vk::CommandBuffer,
    image_available: vk::Semaphore,
    in_flight: vk::Fence,
    /// Egui textures to free once this slot's previous submission has finished.
    pending_frees: Vec<egui::TextureId>,
}

/// How the game's 3D picture is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PictureSettings {
    /// Anisotropic filtering of the scene's textures, in samples (1: what each texture asks for).
    pub anisotropy: u32,
    /// The remaster's SMAA quality (0 off, 1–4).
    pub smaa: u32,
    /// The remaster's FXAA, in SMAA's place.
    pub fxaa: bool,
    /// The remaster's texture quality: 0 high, 1 medium, 2 low.
    pub texture_quality: u32,
    /// How many times the textures are doubled as they are loaded (0: as they are).
    pub texture_enlarge: u32,
    pub glow: bool,
    pub motion_blur: bool,
    /// Bodies and the camera blended between the game's 30 steps a second.
    pub smooth_motion: bool,
    /// The 3D picture's size, in percent of the window's.
    pub render_scale: u32,
    /// A smaller 3D picture is enlarged with its edges kept.
    pub upscale: bool,
    /// Characters throw a shadow where they touch things.
    pub contact_shadows: bool,
    /// The scene mirrored in its water.
    pub reflections: bool,
    /// What is asked of rays: characters' shadows, the surroundings' colours, magic's light, mirrors.
    pub rays: [bool; 4],
    /// The whole picture kept 16:9 in windows of another shape.
    pub wide_bars: bool,
}

impl Default for PictureSettings {
    /// As the remaster's high preset.
    fn default() -> Self {
        Self {
            anisotropy: 4,
            smaa: 4,
            fxaa: false,
            texture_quality: 0,
            texture_enlarge: 0,
            glow: true,
            motion_blur: true,
            smooth_motion: true,
            render_scale: 100,
            upscale: false,
            contact_shadows: false,
            reflections: false,
            rays: [false; 4],
            wide_bars: false,
        }
    }
}

/// Owns everything needed to draw to the window. Drop order matters: the egui renderer and the pipelines
/// are destroyed before the context (see `Drop`).
pub struct Renderer {
    swapchain: Option<Swapchain>,
    frames: Vec<FrameSlot>,
    frame_index: usize,
    upload_pool: vk::CommandPool,
    quad: QuadPipeline,
    egui: Option<egui_ash_renderer::Renderer<egui_ash_renderer::allocator::GpuAllocator>>,
    ui_textures: UiTextures,
    scene: SceneState,
    /// What enlarges the textures (made when the first one is).
    enlarger: Option<crate::enlarge::Enlarger>,
    /// Drawing with the games' own (translated) shaders.
    game: crate::game::GameState,
    /// Samples per pixel of the 3D viewport (1 = no multisampling).
    samples: vk::SampleCountFlags,
    /// Sharpen the 3D viewport with the remaster's unsharp mask.
    sharpen: bool,
    /// The remaster's shadow setting (0 none, 1–3 the map size).
    shadow: u32,
    picture: PictureSettings,
    /// A full-screen menu is up: the sides beside its 16:9 frame take its picture (see `finish.comp`).
    side_fill: bool,
    textures: HashMap<u64, TextureEntry>,
    next_texture: u64,
    wanted_size: (u32, u32),
    wanted_mode: PresentMode,
    /// How the driver is asked whether a picture was shown; the number of the last one handed in, and of the last before
    /// this swapchain.
    present_wait: Option<ash::khr::present_wait::Device>,
    /// How often in a row the driver has not told that a picture was shown.
    untold: u32,
    presented: u64,
    first_presented: u64,
    needs_recreate: bool,
    rays_failed: bool,
    /// Every picture handed in, small, to a file.
    watch: Option<crate::watch::Watch>,
    ctx: Context,
}

impl std::fmt::Debug for Renderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Renderer")
            .field("ctx", &self.ctx)
            .field("swapchain", &self.swapchain)
            .finish_non_exhaustive()
    }
}

impl Renderer {
    pub fn new(
        window: &(impl HasWindowHandle + HasDisplayHandle),
        instance_extensions: &[String],
        size: (u32, u32),
        present_mode: PresentMode,
        options: &ContextOptions,
    ) -> Result<Self> {
        let ctx = Context::new_windowed(window, instance_extensions, options)?;
        let swapchain = Swapchain::new(&ctx, size, present_mode, None)?;
        Self::with_context(ctx, Some(swapchain), size, present_mode)
    }

    /// A renderer without a window, for offscreen rendering ([`Renderer::render_offscreen`]) in tests and tools.
    pub fn new_headless(options: &ContextOptions) -> Result<Self> {
        let ctx = Context::new_headless(options)?;
        Self::with_context(ctx, None, (1, 1), PresentMode::Fifo)
    }

    fn with_context(
        ctx: Context,
        swapchain: Option<Swapchain>,
        size: (u32, u32),
        present_mode: PresentMode,
    ) -> Result<Self> {
        let device = &ctx.device;
        let color_format = swapchain.as_ref().map_or(crate::offscreen::OFFSCREEN_FORMAT, |s| s.format);

        let mut frames = Vec::with_capacity(FRAMES_IN_FLIGHT);
        for _ in 0..FRAMES_IN_FLIGHT {
            let pool_info = vk::CommandPoolCreateInfo::default()
                .queue_family_index(ctx.queue_family)
                .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
            // SAFETY: valid device and create infos for all objects below.
            let (pool, cmd, image_available, in_flight) = unsafe {
                let pool = device.create_command_pool(&pool_info, None)?;
                let alloc = vk::CommandBufferAllocateInfo::default()
                    .command_pool(pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1);
                let cmd = device.allocate_command_buffers(&alloc)?[0];
                let sem = device.create_semaphore(&vk::SemaphoreCreateInfo::default(), None)?;
                let fence = device.create_fence(
                    &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                    None,
                )?;
                (pool, cmd, sem, fence)
            };
            frames.push(FrameSlot { pool, cmd, image_available, in_flight, pending_frees: Vec::new() });
        }
        let upload_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(ctx.queue_family)
            .flags(vk::CommandPoolCreateFlags::TRANSIENT | vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        // SAFETY: valid device.
        let upload_pool = unsafe { device.create_command_pool(&upload_info, None) }?;

        let quad = QuadPipeline::new(device, color_format)?;
        let egui = egui_ash_renderer::Renderer::with_gpu_allocator(
            ctx.allocator().clone(),
            device.clone(),
            egui_ash_renderer::RenderMode::DynamicRendering(egui_ash_renderer::DynamicRendering {
                color_attachment_format: color_format,
                depth_attachment_format: None,
                stencil_attachment_format: None,
            }),
            egui_ash_renderer::Options {
                in_flight_frames: FRAMES_IN_FLIGHT,
                enable_depth_test: false,
                enable_depth_write: false,
                srgb_framebuffer: false,
            },
        )
        .context("creating the egui renderer")?;

        let ui_textures = UiTextures::new(device)?;
        let present_wait =
            ctx.present_wait.then(|| ash::khr::present_wait::Device::new(&ctx.instance, &ctx.device));
        let scene = SceneState::default();
        let watch = crate::watch::Watch::asked(&ctx, FRAMES_IN_FLIGHT).filter(|_| swapchain.is_some());

        let renderer = Self {
            swapchain,
            frames,
            frame_index: 0,
            upload_pool,
            quad,
            egui: Some(egui),
            ui_textures,
            scene,
            enlarger: None,
            game: Default::default(),
            samples: vk::SampleCountFlags::TYPE_1,
            sharpen: false,
            picture: PictureSettings::default(),
            side_fill: false,
            shadow: 1,
            textures: HashMap::new(),
            next_texture: 1,
            wanted_size: size,
            wanted_mode: present_mode,
            needs_recreate: false,
            rays_failed: false,
            present_wait,
            untold: 0,
            presented: 0,
            first_presented: 0,
            watch,
            ctx,
        };
        Ok(renderer)
    }

    /// Run `f` with its buffer and texture uploads gathered into one submission, which runs while the program goes on
    /// (each upload otherwise submits and waits by itself). Nothing uploaded inside may be drawn with inside.
    pub fn batch_uploads<T>(&mut self, f: impl FnOnce(&mut Renderer) -> T) -> T {
        let started =
            self.ctx.begin_uploads().map_err(|e| log::warn!("upload batch: {e:#}")).unwrap_or(false);
        let out = f(self);
        if started && let Err(e) = self.ctx.end_uploads() {
            log::error!("upload batch: {e:#}");
        }
        out
    }

    /// Upload a texture (all levels and layers).
    pub fn create_texture(&mut self, desc: &TextureDesc<'_>) -> Result<TextureHandle> {
        let texture = self.batch_uploads(|r| Texture::create(&r.ctx, desc))?;
        let id = self.next_texture;
        self.next_texture += 1;
        self.textures.insert(id, TextureEntry { texture, source: None, views: HashMap::new() });
        Ok(TextureHandle(id))
    }

    /// Upload a picture that egui alone draws ([`Texture::create_for_interface`]).
    pub fn create_interface_texture(&mut self, desc: &TextureDesc<'_>) -> Result<TextureHandle> {
        let texture = self.batch_uploads(|r| Texture::create_for_interface(&r.ctx, desc))?;
        let id = self.next_texture;
        self.next_texture += 1;
        self.textures.insert(id, TextureEntry { texture, source: None, views: HashMap::new() });
        Ok(TextureHandle(id))
    }

    /// Upload a texture, enlarged as the picture's setting says ([`crate::enlarge`]).
    pub fn create_enlarged_texture(&mut self, desc: &TextureDesc<'_>) -> Result<TextureHandle> {
        let texture = self.batch_uploads(|r| r.made_enlarged(desc))?;
        let id = self.next_texture;
        self.next_texture += 1;
        self.textures.insert(id, TextureEntry { texture, source: None, views: HashMap::new() });
        Ok(TextureHandle(id))
    }

    fn made_enlarged(&mut self, desc: &TextureDesc<'_>) -> Result<Texture> {
        let texture = Texture::create(&self.ctx, desc)?;
        let n = crate::enlarge::doublings(
            self.picture.texture_enlarge,
            desc.format,
            (desc.width, desc.height),
            desc.layers,
        );
        if n == 0 {
            return Ok(texture);
        }
        if self.enlarger.is_none() {
            match crate::enlarge::Enlarger::new(&self.ctx) {
                Ok(e) => self.enlarger = Some(e),
                Err(e) => {
                    log::error!("textures stay as they are: {e:#}");
                    return Ok(texture);
                }
            }
        }
        let enlarger = self.enlarger.as_ref().expect("made above");
        // (No memory for the larger one: the texture as it is.)
        enlarger.enlarged(&self.ctx, texture, n, desc.name).or_else(|e| {
            log::warn!("{} is not enlarged: {e:#}", desc.name);
            Texture::create(&self.ctx, desc)
        })
    }

    /// Remember the archive file a texture came from, so that it can be read again when the texture quality
    /// changes ([`Renderer::sourced_textures`], [`Renderer::replace_texture`]).
    pub fn set_texture_source(&mut self, handle: TextureHandle, path: &str) {
        if let Some(e) = self.textures.get_mut(&handle.0) {
            e.source = Some(path.to_owned());
        }
    }

    /// The textures whose file is known.
    pub fn sourced_textures(&self) -> Vec<(TextureHandle, String)> {
        let sourced = |(&id, e): (&u64, &TextureEntry)| Some((TextureHandle(id), e.source.clone()?));
        self.textures.iter().filter_map(sourced).collect()
    }

    /// Make a texture anew under its handle (another size or number of levels). Waits for the GPU.
    pub fn replace_texture(&mut self, handle: TextureHandle, desc: &TextureDesc<'_>) -> Result<()> {
        let texture = self.made_enlarged(desc)?;
        let Some(old) = self.textures.get_mut(&handle.0) else {
            // SAFETY: the new texture was never used, and its upload is done.
            unsafe { { texture }.destroy(&self.ctx) };
            bail!("unknown texture");
        };
        let source = old.source.take();
        let mut old = std::mem::replace(old, TextureEntry { texture, source, views: HashMap::new() });
        self.free_texture(&mut old);
        Ok(())
    }

    /// Replace a texture's first level (same format and size).
    pub fn update_texture(&mut self, handle: TextureHandle, data: &[u8]) -> Result<()> {
        let entry = self.textures.get_mut(&handle.0).context("unknown texture")?;
        entry.texture.update(&self.ctx, data)
    }

    pub fn texture(&self, handle: TextureHandle) -> Option<&Texture> {
        self.textures.get(&handle.0).map(|e| &e.texture)
    }

    /// An egui texture id showing one layer and level (created on first use).
    pub fn ui_texture(
        &mut self,
        handle: TextureHandle,
        layer: u32,
        level: u32,
        nearest: bool,
    ) -> Result<egui::TextureId> {
        let entry = self.textures.get_mut(&handle.0).context("unknown texture")?;
        let key = (layer.min(entry.texture.layers - 1), level.min(entry.texture.levels - 1), nearest);
        if let Some(&(_, _, id)) = entry.views.get(&key) {
            return Ok(id);
        }
        let device = &self.ctx.device;
        let view = entry.texture.create_view(&self.ctx, Some(key.0), Some(key.1))?;
        let layouts = [self.ui_textures.layout];
        let alloc = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(self.ui_textures.pool)
            .set_layouts(&layouts);
        // SAFETY: valid pool and layout.
        let set = match unsafe { device.allocate_descriptor_sets(&alloc) } {
            Ok(s) => s[0],
            Err(e) => {
                // SAFETY: the view was never used.
                unsafe { device.destroy_image_view(view, None) };
                return Err(e).context("too many textures shown at once");
            }
        };
        let image_info = [vk::DescriptorImageInfo::default()
            .sampler(if nearest { self.ui_textures.nearest } else { self.ui_textures.linear })
            .image_view(view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let write = [vk::WriteDescriptorSet::default()
            .dst_set(set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .image_info(&image_info)];
        // SAFETY: the set is new and not in use.
        unsafe { device.update_descriptor_sets(&write, &[]) };
        let id = self.egui.as_mut().expect("egui renderer lives until drop").add_user_texture(set);
        entry.views.insert(key, (view, set, id));
        Ok(id)
    }

    /// Destroy a texture and its UI views. Waits for the GPU, so call it rarely (e.g. when a viewer closes
    /// an asset).
    pub fn destroy_texture(&mut self, handle: TextureHandle) {
        if let Some(mut entry) = self.textures.remove(&handle.0) {
            self.free_texture(&mut entry);
        }
    }

    /// Destroy what a texture entry holds, once the GPU is done.
    fn free_texture(&mut self, entry: &mut TextureEntry) {
        self.ctx.wait_idle();
        let device = &self.ctx.device;
        for (_, (view, set, id)) in entry.views.drain() {
            if let Some(egui) = self.egui.as_mut() {
                egui.remove_user_texture(id);
            }
            // SAFETY: the device is idle; the set and view are no longer referenced.
            unsafe {
                device.free_descriptor_sets(self.ui_textures.pool, &[set]).ok();
                device.destroy_image_view(view, None);
            }
        }
        // SAFETY: the device is idle.
        unsafe { entry.texture.destroy(&self.ctx) };
    }

    /// Multisample the 3D viewport with up to `samples` per pixel (1 turns it off; the remaster's high setting is
    /// 8). Takes the largest count the device supports up to that; returns the count in use.
    /// Samples per pixel of the 3D viewport.
    pub fn msaa(&self) -> u32 {
        self.samples.as_raw()
    }

    pub fn set_msaa(&mut self, samples: u32) -> Result<u32> {
        let wanted = samples.clamp(1, 64).next_power_of_two();
        let mut flags = vk::SampleCountFlags::from_raw(wanted);
        while flags != vk::SampleCountFlags::TYPE_1 && !self.ctx.msaa_counts.contains(flags) {
            flags = vk::SampleCountFlags::from_raw(flags.as_raw() >> 1);
        }
        self.samples = flags;
        Ok(flags.as_raw())
    }

    /// The remaster's unsharp mask setting.
    pub fn set_sharpen(&mut self, on: bool) {
        self.sharpen = on;
    }

    /// The remaster's brightness setting (0–100, 50 neutral): (setting − 50) / 100 is added to the finished
    /// picture.
    pub fn set_brightness(&mut self, setting: u32) {
        self.scene.brightness = (setting.min(100) as f32 - 50.0) / 100.0;
    }

    /// The remaster's ambient occlusion (its HDAO setting): 0 off, 1 low, 2 medium, 3 high.
    pub fn set_hdao(&mut self, level: u32) {
        self.scene.hdao_level = level.min(4);
    }

    /// The remaster's shadow setting (0 none, 1–3 the map size).
    pub fn set_shadow(&mut self, setting: u32) {
        self.shadow = setting;
    }

    pub fn set_picture(&mut self, p: PictureSettings) {
        self.picture = p;
    }

    /// A full-screen menu is up (its sides are filled from its own picture in wide windows).
    pub fn set_side_fill(&mut self, on: bool) {
        self.side_fill = on;
    }

    pub fn picture(&self) -> PictureSettings {
        self.picture
    }

    /// The shadow setting.
    pub fn shadow(&self) -> u32 {
        self.shadow
    }

    /// The DXGI format of the targets that hold the picture: 16 bits a colour where it is kept so, else the games' 8.
    pub fn picture_format(&self) -> u32 {
        if self.ctx.deep_colour { 11 } else { 28 }
    }

    /// With v-sync, wait until the picture before the last one handed in is on the screen: at most one waits its turn, so
    /// what is drawn next answers the buttons as they are now. (Not where the driver cannot tell.)
    pub fn wait_shown(&mut self) {
        let (Some(wait), Some(sc)) = (&self.present_wait, &self.swapchain) else { return };
        let queued = matches!(sc.present_mode, PresentMode::Fifo | PresentMode::FifoRelaxed);
        if !queued || self.presented <= self.first_presented + 1 {
            return;
        }
        // (A driver that says it tells and does not, or a window out of sight: no longer waited for, until an older picture,
        // which must be on the screen by now, is told of.)
        let (picture, long) = match self.untold {
            0..3 => (self.presented - 1, 50_000_000),
            _ => (self.presented.saturating_sub(4).max(self.first_presented + 1), 0),
        };
        // SAFETY: the picture of that number was handed to this swapchain.
        let told = unsafe { wait.wait_for_present(sc.handle, picture, long) }.is_ok();
        self.untold = if told { 0 } else { self.untold.saturating_add(1) };
    }

    /// The post-processing settings: HDAO level (0 off, 1–3), the unsharp mask, and the brightness offset
    /// ((setting − 50) / 100).
    pub fn post_settings(&self) -> (u32, bool, f32) {
        (self.scene.hdao_level, self.sharpen, self.scene.brightness)
    }

    /// The UI texture showing the 3D viewport, (re)created at `size` pixels.
    pub fn viewport_texture(&mut self, size: (u32, u32)) -> Result<egui::TextureId> {
        let extent = vk::Extent2D { width: size.0.clamp(1, 16384), height: size.1.clamp(1, 16384) };
        if let Some(vp) = &self.scene.viewport
            && vp.extent == extent
        {
            return Ok(vp.ui_id);
        }
        self.ctx.wait_idle();
        self.drop_viewport();
        let ctx = &self.ctx;
        // The scene writes display-ready values; the UI renderer takes texture samples as linear and encodes
        // its output for a non-sRGB swapchain, so it samples the viewport through an sRGB view (which decodes
        // them) to show the scene unchanged.
        // (A picture of more than 8 bits goes through its last pass, which gives the decoded values: `finish`.)
        let deep = ctx.deep_colour;
        let color = Target::new(
            ctx,
            if deep { crate::finish::PICTURE_FORMAT } else { VIEWPORT_FORMAT },
            extent,
            vk::ImageUsageFlags::COLOR_ATTACHMENT
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_SRC
                | vk::ImageUsageFlags::TRANSFER_DST
                | if self.ctx.storage_rgba8 && !deep {
                    vk::ImageUsageFlags::STORAGE
                } else {
                    vk::ImageUsageFlags::empty()
                },
            vk::ImageAspectFlags::COLOR,
            (!deep).then_some(vk::Format::R8G8B8A8_SRGB),
            vk::SampleCountFlags::TYPE_1,
        )?;
        let finish = match deep {
            true => Some(crate::finish::Finish::new(ctx, color.view, extent)?),
            false => None,
        };
        // Start in the layout the UI samples from.
        crate::scene::one_time_submit(ctx, |cmd| {
            for image in [Some(color.image), finish.as_ref().map(|f| f.shown.image)].into_iter().flatten() {
                // SAFETY: recording; the image is ours.
                unsafe {
                    image_barrier(
                        &ctx.device,
                        cmd,
                        image,
                        (vk::ImageLayout::UNDEFINED, vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE),
                        (
                            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                            vk::PipelineStageFlags2::FRAGMENT_SHADER,
                            vk::AccessFlags2::SHADER_SAMPLED_READ,
                        ),
                    )
                };
            }
        })?;
        let layouts = [self.ui_textures.layout];
        // SAFETY: valid pool and layout.
        let set = unsafe {
            ctx.device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(self.ui_textures.pool)
                    .set_layouts(&layouts),
            )
        }?[0];
        let info = [vk::DescriptorImageInfo::default()
            .sampler(self.ui_textures.linear)
            .image_view(finish.as_ref().map_or(color.alt_view, |f| f.shown.view))
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let write = [vk::WriteDescriptorSet::default()
            .dst_set(set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .image_info(&info)];
        // SAFETY: the set is new.
        unsafe { ctx.device.update_descriptor_sets(&write, &[]) };
        // Scratch images of the post-processing passes (failures leave the view without that pass).
        let ui_id = self.egui.as_mut().expect("egui renderer lives until drop").add_user_texture(set);
        self.scene.viewport = Some(Viewport {
            color,
            extent,
            finish,
            ui_set: set,
            ui_id,
            color_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        });
        Ok(ui_id)
    }

    /// Release the viewport (waits for the GPU).
    pub fn release_viewport(&mut self) {
        if self.scene.viewport.is_some() {
            self.ctx.wait_idle();
            self.drop_viewport();
        }
    }

    fn drop_viewport(&mut self) {
        if let Some(mut vp) = self.scene.viewport.take() {
            if let Some(egui) = self.egui.as_mut() {
                egui.remove_user_texture(vp.ui_id);
            }
            // SAFETY: callers waited for the device.
            unsafe {
                self.ctx.device.free_descriptor_sets(self.ui_textures.pool, &[vp.ui_set]).ok();
                if let Some(mut f) = vp.finish.take() {
                    f.destroy(&self.ctx);
                }
                vp.color.destroy(&self.ctx);
            }
        }
    }

    /// Translate-ready program (the games' shaders as SPIR-V, with their bindings and vertex layout).
    pub fn create_program(&mut self, desc: &crate::game::ProgramDesc) -> Result<crate::game::ProgramHandle> {
        self.game.create_program(&self.ctx, desc)
    }

    /// A device-local vertex or index buffer with `data`.
    pub fn create_buffer(&mut self, data: &[u8], index: bool) -> Result<crate::game::BufferHandle> {
        self.game.create_buffer(&self.ctx, data, index)
    }

    pub fn destroy_buffer(&mut self, buffer: crate::game::BufferHandle) {
        self.ctx.wait_idle();
        self.game.destroy_buffer(&self.ctx, buffer);
    }

    /// Whether the device can ask rays.
    pub fn can_ask_rays(&self) -> bool {
        self.ctx.rays.is_some() && !self.rays_failed
    }

    /// A model for the frames' rays to meet; none where there are no rays, or no room for it.
    pub fn create_ray_mesh(&mut self, desc: &crate::rays::RayMeshDesc) -> Option<crate::rays::RayMeshHandle> {
        if !self.can_ask_rays() {
            return None;
        }
        if self.game.rays.is_none() {
            match crate::rays::Rays::new(&self.ctx, FRAMES_IN_FLIGHT) {
                Ok(r) => self.game.rays = Some(r),
                Err(e) => {
                    log::error!("ray tracing: {e:#}");
                    self.rays_failed = true;
                    return None;
                }
            }
        }
        self.game.rays.as_mut()?.add(desc)
    }

    pub fn destroy_ray_mesh(&mut self, mesh: crate::rays::RayMeshHandle) {
        if let Some(r) = &mut self.game.rays {
            r.remove(mesh);
        }
    }

    /// Whether a texture is a plain picture, which rays can look into (not a cube, not many in one).
    pub fn is_plain_texture(&self, h: TextureHandle) -> bool {
        self.textures.get(&h.0).is_some_and(|t| t.texture.layers == 1 && !t.texture.cube)
    }

    pub fn create_target(&mut self, desc: &crate::game::TargetDesc) -> Result<crate::game::TargetHandle> {
        self.game.create_target(&self.ctx, desc)
    }

    pub fn destroy_target(&mut self, target: crate::game::TargetHandle) {
        self.ctx.wait_idle();
        self.game.destroy_target(&self.ctx, target);
    }

    /// The device's 32-bit float controls (for translating shaders).
    pub fn float_controls(&self) -> crate::context::FloatControls {
        self.ctx.float_controls
    }

    /// Draw `frame` (the games' shaders) into the viewport this frame, instead of a scene view.
    pub fn submit_frame(&mut self, frame: crate::game::GameFrame) {
        self.game.pending = Some(frame);
    }

    /// Draw a game frame at `size` right away and return the RGBA8 pixels (rows top to bottom).
    pub fn render_frame_offscreen(
        &mut self,
        frame: crate::game::GameFrame,
        size: (u32, u32),
    ) -> Result<Vec<u8>> {
        self.viewport_texture(size)?;
        self.ctx.wait_idle();
        let extent = self.scene.viewport.as_ref().expect("viewport was just created").extent;
        let deep = self.ctx.deep_colour;
        // With a full-screen menu's sides filled, the finished picture (the fill is the finishing pass's), with a dither too
        // small to change an 8-bit value.
        let finished = self.side_fill && self.scene.viewport.as_ref().is_some_and(|vp| vp.finish.is_some());
        let bytes = u64::from(extent.width) * u64::from(extent.height) * if deep { 8 } else { 4 };
        let mut buffer = crate::scene::Buffer::new(
            &self.ctx,
            bytes,
            vk::BufferUsageFlags::TRANSFER_DST,
            gpu_allocator::MemoryLocation::GpuToCpu,
        )?;
        self.game.pending = Some(frame);
        let mut recorded = Ok(false);
        let (game, scene, textures, ctx) = (&mut self.game, &mut self.scene, &self.textures, &self.ctx);
        let submitted = crate::scene::one_time_submit(ctx, |cmd| {
            let steps = finished.then_some(65535.0);
            recorded = record_game(game, scene, textures, ctx, cmd, 0, steps, finished);
            let vp = scene.viewport.as_ref().expect("viewport exists");
            let image = match (&vp.finish, finished) {
                (Some(f), true) => f.shown.image,
                _ => vp.color.image,
            };
            let device = &ctx.device;
            // SAFETY: recording outside rendering; the image and buffer belong to this device.
            unsafe {
                image_barrier(
                    device,
                    cmd,
                    image,
                    (
                        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                        vk::PipelineStageFlags2::ALL_COMMANDS,
                        vk::AccessFlags2::MEMORY_WRITE,
                    ),
                    (
                        vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                        vk::PipelineStageFlags2::COPY,
                        vk::AccessFlags2::TRANSFER_READ,
                    ),
                );
                let region = vk::BufferImageCopy::default()
                    .image_subresource(vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: 0,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .image_extent(vk::Extent3D { width: extent.width, height: extent.height, depth: 1 });
                device.cmd_copy_image_to_buffer(
                    cmd,
                    image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    buffer.buffer,
                    &[region],
                );
                image_barrier(
                    device,
                    cmd,
                    image,
                    (
                        vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                        vk::PipelineStageFlags2::COPY,
                        vk::AccessFlags2::TRANSFER_READ,
                    ),
                    (
                        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                        vk::PipelineStageFlags2::FRAGMENT_SHADER,
                        vk::AccessFlags2::SHADER_SAMPLED_READ,
                    ),
                );
            }
        });
        let pixels = buffer.mapped().map(|m| match deep {
            true if finished => crate::finish::shown_to_8_bits(&m[..bytes as usize]),
            true => crate::finish::to_8_bits(&m[..bytes as usize], extent.width),
            false => m[..bytes as usize].to_vec(),
        });
        // SAFETY: the submission has completed (one_time_submit waits).
        unsafe { buffer.destroy(&self.ctx) };
        submitted?;
        recorded?;
        pixels.context("readback buffer is not host visible")
    }

    pub fn context(&self) -> &Context {
        &self.ctx
    }

    /// Time each frame on the card ([`Renderer::take_card_ms`]).
    pub fn time_frames(&mut self, on: bool) {
        self.game.timed = on;
    }

    /// The card's time for the newest frame that has finished, once (ms).
    pub fn take_card_ms(&mut self) -> Option<f32> {
        self.game.take_card_ms()
    }

    /// What kind of card it is: one of its own (not a part of the processor), and its memory in bytes.
    pub fn card(&self) -> (bool, u64) {
        // SAFETY: a valid physical device of this instance.
        let (props, memory) = unsafe {
            let (i, pd) = (&self.ctx.instance, self.ctx.physical_device);
            (i.get_physical_device_properties(pd), i.get_physical_device_memory_properties(pd))
        };
        let own = props.device_type == vk::PhysicalDeviceType::DISCRETE_GPU;
        let heaps = &memory.memory_heaps[..memory.memory_heap_count as usize];
        let local = heaps.iter().filter(|h| h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL));
        (own, local.map(|h| h.size).max().unwrap_or(0))
    }

    pub fn device_name(&self) -> &str {
        &self.ctx.device_name
    }

    pub fn swapchain(&self) -> &Swapchain {
        self.swapchain.as_ref().expect("swapchain exists between frames")
    }

    pub fn present_mode(&self) -> PresentMode {
        self.swapchain().present_mode
    }

    pub fn available_present_modes(&self) -> &[PresentMode] {
        &self.swapchain().available_modes
    }

    /// Window drawable size changed.
    pub fn resize(&mut self, size: (u32, u32)) {
        if size != self.wanted_size {
            self.wanted_size = size;
            self.needs_recreate = true;
        }
    }

    pub fn set_present_mode(&mut self, mode: PresentMode) {
        if mode != self.wanted_mode {
            self.wanted_mode = mode;
            self.needs_recreate = true;
        }
    }

    fn recreate_swapchain(&mut self) -> Result<()> {
        self.ctx.wait_idle();
        let old = self.swapchain.take();
        let new = Swapchain::new(&self.ctx, self.wanted_size, self.wanted_mode, old.as_ref());
        if let Some(old) = old {
            // SAFETY: the device is idle.
            unsafe { old.destroy(&self.ctx.device) };
        }
        self.swapchain = Some(new?);
        self.first_presented = self.presented;
        self.needs_recreate = false;
        Ok(())
    }

    /// Draw one frame. Returns `false` when nothing was presented (minimized window, swapchain rebuilt).
    /// egui texture changes are always applied, even when the frame is skipped.
    pub fn render(&mut self, input: &FrameInput<'_>) -> Result<bool> {
        self.render_frame(input).inspect_err(|e| {
            if e.downcast_ref::<vk::Result>() == Some(&vk::Result::ERROR_DEVICE_LOST) {
                self.ctx.log_lost_device();
            }
        })
    }

    fn render_frame(&mut self, input: &FrameInput<'_>) -> Result<bool> {
        self.ctx.collect_uploads();
        if self.swapchain.is_none() {
            anyhow::bail!("a headless renderer has no window to draw to");
        }
        let minimized = self.wanted_size.0 == 0 || self.wanted_size.1 == 0;
        if self.needs_recreate && !minimized {
            self.recreate_swapchain()?;
        }
        let device = self.ctx.device.clone();
        let slot = &mut self.frames[self.frame_index];
        // SAFETY: the fence belongs to this device; waiting has no other preconditions.
        unsafe { device.wait_for_fences(&[slot.in_flight], true, u64::MAX) }?;

        if let Some(w) = &mut self.watch {
            w.arrived(self.frame_index);
        }
        // The previous submission of this slot is finished, so textures it used can be freed now.
        let egui = self.egui.as_mut().expect("egui renderer lives until drop");
        for id in slot.pending_frees.drain(..) {
            egui.free_texture(id)?;
        }
        if let Some(frame) = &input.egui {
            for (id, deltas) in &frame.textures.set {
                for delta in deltas {
                    egui.set_texture(self.ctx.queue, self.upload_pool, *id, delta)?;
                }
            }
            slot.pending_frees.extend(frame.textures.free.iter().copied());
        }
        if minimized {
            return Ok(false);
        }

        let swapchain = self.swapchain.as_ref().expect("swapchain exists");
        // SAFETY: valid swapchain and an unsignalled semaphore owned by this slot.
        let acquired = unsafe {
            swapchain.loader.acquire_next_image(
                swapchain.handle,
                u64::MAX,
                slot.image_available,
                vk::Fence::null(),
            )
        };
        let image_index = match acquired {
            Ok((index, suboptimal)) => {
                if suboptimal {
                    self.needs_recreate = true;
                }
                index
            }
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                self.needs_recreate = true;
                return Ok(false);
            }
            Err(e) => return Err(e.into()),
        };

        let image = swapchain.images[image_index as usize];
        let view = swapchain.views[image_index as usize];
        let extent = swapchain.extent;
        let cmd = slot.cmd;
        // SAFETY: the slot's previous work is complete (fence waited), so its command buffer can be reset and
        // recorded; all handles belong to this device.
        unsafe {
            device.reset_fences(&[slot.in_flight])?;
            device.reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())?;
            device.begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            record_game(
                &mut self.game,
                &mut self.scene,
                &self.textures,
                &self.ctx,
                cmd,
                self.frame_index,
                Some(swapchain.steps()),
                self.side_fill,
            )?;
            image_barrier(
                &device,
                cmd,
                image,
                (
                    vk::ImageLayout::UNDEFINED,
                    vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
                    vk::AccessFlags2::NONE,
                ),
                (
                    vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                    vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
                    vk::AccessFlags2::COLOR_ATTACHMENT_WRITE,
                ),
            );
            let color = [vk::RenderingAttachmentInfo::default()
                .image_view(view)
                .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)
                .clear_value(vk::ClearValue { color: vk::ClearColorValue { float32: input.clear_color } })];
            let rendering = vk::RenderingInfo::default()
                .render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent })
                .layer_count(1)
                .color_attachments(&color);
            device.cmd_begin_rendering(cmd, &rendering);
            self.quad.draw(&device, cmd, extent, input.quads);
            if let Some(frame) = &input.egui {
                egui.cmd_draw(cmd, extent, frame.pixels_per_point, frame.primitives)?;
            }
            device.cmd_end_rendering(cmd);
            if let Some(w) = &mut self.watch {
                w.record(&self.ctx, cmd, self.frame_index, image, extent);
            }
            image_barrier(
                &device,
                cmd,
                image,
                (
                    vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                    vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
                    vk::AccessFlags2::COLOR_ATTACHMENT_WRITE,
                ),
                (vk::ImageLayout::PRESENT_SRC_KHR, vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE),
            );
            device.end_command_buffer(cmd)?;

            let wait = [vk::SemaphoreSubmitInfo::default()
                .semaphore(slot.image_available)
                .stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)];
            let render_finished = swapchain.render_finished[image_index as usize];
            let signal = [vk::SemaphoreSubmitInfo::default()
                .semaphore(render_finished)
                .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)];
            let cmds = [vk::CommandBufferSubmitInfo::default().command_buffer(cmd)];
            let submit = vk::SubmitInfo2::default()
                .wait_semaphore_infos(&wait)
                .command_buffer_infos(&cmds)
                .signal_semaphore_infos(&signal);
            device.queue_submit2(self.ctx.queue, &[submit], slot.in_flight)?;

            let wait_present = [render_finished];
            let swapchains = [swapchain.handle];
            let indices = [image_index];
            let mut present = vk::PresentInfoKHR::default()
                .wait_semaphores(&wait_present)
                .swapchains(&swapchains)
                .image_indices(&indices);
            self.presented += 1;
            let ids = [self.presented];
            let mut id = vk::PresentIdKHR::default().present_ids(&ids);
            if self.present_wait.is_some() {
                present = present.push_next(&mut id);
            }
            match swapchain.loader.queue_present(self.ctx.queue, &present) {
                Ok(false) => {}
                Ok(true) | Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => self.needs_recreate = true,
                Err(e) => return Err(e.into()),
            }
        }
        self.frame_index = (self.frame_index + 1) % FRAMES_IN_FLIGHT;
        Ok(true)
    }
}

/// Record the pending game frame into the viewport (if both exist); true when it was recorded.
fn record_game(
    game: &mut crate::game::GameState,
    scene: &mut SceneState,
    textures: &HashMap<u64, TextureEntry>,
    ctx: &Context,
    cmd: vk::CommandBuffer,
    frame: usize,
    steps: Option<f32>,
    side_fill: bool,
) -> Result<bool> {
    if game.pending.is_none() {
        return Ok(false);
    }
    let Some(vp) = scene.viewport.as_mut() else {
        game.pending = None;
        return Ok(false);
    };
    let lookup = |h: TextureHandle| textures.get(&h.0).map(|e| (e.texture.image, e.texture.raw_view));
    let out = crate::game::Output {
        image: vp.color.image,
        view: vp.color.view,
        format: if vp.finish.is_some() { crate::finish::PICTURE_FORMAT } else { VIEWPORT_FORMAT },
        extent: vp.extent,
        layout: vp.color_layout,
        textures: &lookup,
    };
    let recorded = game.record(ctx, cmd, frame, &out)?;
    if recorded {
        vp.color_layout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
        if let (Some(f), Some(steps)) = (&vp.finish, steps) {
            // The 2D frame: 16:9 of the picture's height, in the middle.
            let (w, h) = (vp.extent.width as i32, vp.extent.height as i32);
            let frame = h * 16 / 9;
            let fill = (side_fill && w > frame + 1).then(|| ((w - frame) / 2, (w - frame) / 2 + frame));
            f.record(ctx, cmd, vp.color.image, vp.extent, steps, fill);
        }
    }
    Ok(recorded)
}

impl Drop for Renderer {
    fn drop(&mut self) {
        self.ctx.wait_idle();
        // Egui's renderer frees its GPU memory through the shared allocator; drop it before the context.
        self.egui = None;
        self.drop_viewport();
        // Textures free their scene descriptor sets, so they go before the scene's pool.
        for handle in self.textures.keys().copied().collect::<Vec<_>>() {
            self.destroy_texture(TextureHandle(handle));
        }
        // SAFETY: the device is idle.
        unsafe { self.game.destroy(&self.ctx) };
        if let Some(mut e) = self.enlarger.take() {
            // SAFETY: the device is idle.
            unsafe { e.destroy(&self.ctx) };
        }
        if let Some(w) = self.watch.take() {
            w.destroy(&self.ctx);
        }
        let device = &self.ctx.device;
        // SAFETY: the device is idle; every object below was created from it and is destroyed once.
        unsafe {
            self.ui_textures.destroy(device);
            self.quad.destroy(device);
            for f in &self.frames {
                device.destroy_fence(f.in_flight, None);
                device.destroy_semaphore(f.image_available, None);
                device.destroy_command_pool(f.pool, None);
            }
            device.destroy_command_pool(self.upload_pool, None);
            if let Some(s) = self.swapchain.take() {
                s.destroy(device);
            }
        }
        // `ctx` drops last (field order), destroying the device, surface and instance.
    }
}

/// Record a single-image layout transition (synchronization2).
///
/// # Safety
/// `cmd` must be recording and `image` a color image owned by the device.
pub(crate) unsafe fn image_barrier(
    device: &ash::Device,
    cmd: vk::CommandBuffer,
    image: vk::Image,
    from: (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2),
    to: (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2),
) {
    let barrier = [vk::ImageMemoryBarrier2::default()
        .src_stage_mask(from.1)
        .src_access_mask(from.2)
        .old_layout(from.0)
        .dst_stage_mask(to.1)
        .dst_access_mask(to.2)
        .new_layout(to.0)
        .image(image)
        .subresource_range(color_range())];
    let dep = vk::DependencyInfo::default().image_memory_barriers(&barrier);
    // SAFETY: guaranteed by the caller.
    unsafe { device.cmd_pipeline_barrier2(cmd, &dep) };
}
