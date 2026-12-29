//! Vulkan instance, device, queue and memory allocator.

use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::{Arc, Mutex};

use anyhow::{Context as _, Result, anyhow, bail};
use ash::vk;
use gpu_allocator::vulkan::{Allocator, AllocatorCreateDesc};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

const VALIDATION_LAYER: &CStr = c"VK_LAYER_KHRONOS_validation";

/// Options for creating a [`Context`].
#[derive(Debug, Clone, Default)]
pub struct ContextOptions {
    /// Enable the Khronos validation layer if it is installed.
    pub validation: bool,
    /// Prefer the first GPU whose name contains this text (case-insensitive).
    pub preferred_gpu: Option<String>,
    /// Keep the picture with more than 8 bits a colour, and ask the window for 10.
    pub deep_colour: bool,
}

/// Vulkan objects that live for the whole run.
pub struct Context {
    pub entry: ash::Entry,
    pub instance: ash::Instance,
    debug: Option<(ash::ext::debug_utils::Instance, vk::DebugUtilsMessengerEXT)>,
    pub surface_fn: Option<ash::khr::surface::Instance>,
    pub surface: vk::SurfaceKHR,
    pub physical_device: vk::PhysicalDevice,
    pub device_name: String,
    pub device: ash::Device,
    pub queue_family: u32,
    pub queue: vk::Queue,
    pub allocator: Option<Arc<Mutex<Allocator>>>,
    /// Largest sampler anisotropy the device allows (1 without anisotropic filtering).
    pub max_anisotropy: f32,
    /// RGBA8 images can be written from compute shaders (post-processing in place).
    pub storage_rgba8: bool,
    /// The picture is kept with 16 bits a colour (asked for, and the device can).
    pub deep_colour: bool,
    /// The device can say what a ray meets (none: it cannot).
    pub rays: Option<ash::khr::acceleration_structure::Device>,
    /// The device tells when a picture was shown (VK_KHR_present_wait).
    pub present_wait: bool,
    /// Sample counts usable for multisampled colour and depth targets together.
    pub msaa_counts: vk::SampleCountFlags,
    /// 32-bit float controls the device offers (for translating the games' shaders as DXVK does).
    pub float_controls: FloatControls,
    /// Uploads being gathered into one submission (see [`Context::begin_uploads`]).
    pub(crate) uploads: Mutex<Option<UploadBatch>>,
    /// The submitted ones that the card may still be at, each with the fence that says when it is done.
    in_flight: Mutex<Vec<(vk::Fence, UploadBatch)>>,
    /// Asks the driver why the device was lost (none: it cannot tell).
    fault: Option<ash::ext::device_fault::Device>,
}

/// Uploads gathered into one submission: the command buffer the copies are recorded into, and the staging
/// buffers to free once it has run.
pub(crate) struct UploadBatch {
    pool: vk::CommandPool,
    pub cmd: vk::CommandBuffer,
    pub staging: Vec<(vk::Buffer, Option<gpu_allocator::vulkan::Allocation>)>,
    /// What the enlargements among them read and were made with, and textures no longer wanted.
    used: Vec<crate::enlarge::Used>,
    textures: Vec<crate::texture::Texture>,
    /// How many texels compute shaders make in it.
    made: u64,
}

/// So many texels made by compute shaders end a submission ([`Context::made_in_uploads`]).
const MADE_AT_ONCE: u64 = 4 << 20;

/// 32-bit float behaviour a device can set per shader (`VkPhysicalDeviceFloatControlsProperties`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FloatControls {
    pub independent_denorm: bool,
    pub rte32: bool,
    pub rtz32: bool,
    pub flush_denorm32: bool,
    pub preserve_denorm32: bool,
    pub preserve_inf_nan32: bool,
}

impl std::fmt::Debug for Context {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Context").field("device_name", &self.device_name).finish_non_exhaustive()
    }
}

impl Context {
    /// Context that presents to `window`. `instance_extensions` are the ones the windowing library asks for.
    pub fn new_windowed(
        window: &(impl HasWindowHandle + HasDisplayHandle),
        instance_extensions: &[String],
        options: &ContextOptions,
    ) -> Result<Self> {
        Self::create(Some((window, instance_extensions)), options)
    }

    /// Context without a surface, for offscreen rendering and tests.
    pub fn new_headless(options: &ContextOptions) -> Result<Self> {
        Self::create::<NoWindow>(None, options)
    }

    fn create<W: HasWindowHandle + HasDisplayHandle>(
        window: Option<(&W, &[String])>,
        options: &ContextOptions,
    ) -> Result<Self> {
        // SAFETY: loads the system Vulkan loader; no other Vulkan calls are in flight.
        let entry = unsafe { ash::Entry::load() }.context("loading the Vulkan library")?;

        let mut extensions: Vec<CString> = Vec::new();
        if let Some((_, exts)) = window {
            for e in exts {
                extensions.push(CString::new(e.as_str())?);
            }
        }
        // SAFETY: plain enumeration on a valid entry.
        let layer_props = unsafe { entry.enumerate_instance_layer_properties() }.unwrap_or_default();
        let validation = options.validation
            && layer_props.iter().any(|l| l.layer_name_as_c_str().is_ok_and(|n| n == VALIDATION_LAYER));
        if options.validation && !validation {
            log::warn!("Vulkan validation requested but {VALIDATION_LAYER:?} is not installed");
        }
        if validation {
            extensions.push(ash::ext::debug_utils::NAME.to_owned());
        }
        let ext_ptrs: Vec<*const c_char> = extensions.iter().map(|e| e.as_ptr()).collect();
        let layers: Vec<*const c_char> = if validation { vec![VALIDATION_LAYER.as_ptr()] } else { vec![] };

        let app_info = vk::ApplicationInfo::default()
            .application_name(c"Aerugo")
            .engine_name(c"Aerugo")
            .api_version(vk::API_VERSION_1_3);
        let create_info = vk::InstanceCreateInfo::default()
            .application_info(&app_info)
            .enabled_extension_names(&ext_ptrs)
            .enabled_layer_names(&layers);
        // SAFETY: create info and the strings it points to outlive the call.
        let instance =
            unsafe { entry.create_instance(&create_info, None) }.context("creating the Vulkan instance")?;

        let debug = if validation {
            let loader = ash::ext::debug_utils::Instance::new(&entry, &instance);
            let info = vk::DebugUtilsMessengerCreateInfoEXT::default()
                .message_severity(
                    vk::DebugUtilsMessageSeverityFlagsEXT::WARNING
                        | vk::DebugUtilsMessageSeverityFlagsEXT::ERROR,
                )
                .message_type(
                    vk::DebugUtilsMessageTypeFlagsEXT::GENERAL
                        | vk::DebugUtilsMessageTypeFlagsEXT::VALIDATION
                        | vk::DebugUtilsMessageTypeFlagsEXT::PERFORMANCE,
                )
                .pfn_user_callback(Some(debug_callback));
            // SAFETY: valid instance with the debug-utils extension enabled.
            let messenger = unsafe { loader.create_debug_utils_messenger(&info, None) }?;
            Some((loader, messenger))
        } else {
            None
        };

        let (surface_fn, surface) = match window {
            // Measuring on the GPU with no window shown (SDL_VIDEO_DRIVER=offscreen, whose instance extensions
            // are the surface and the headless surface ones): a headless surface, presented nowhere.
            Some(_) if std::env::var_os("AERUGO_HEADLESS_SURFACE").is_some() => {
                let surface_fn = ash::khr::surface::Instance::new(&entry, &instance);
                let headless = ash::ext::headless_surface::Instance::new(&entry, &instance);
                // SAFETY: valid instance with the headless-surface extension (SDL's offscreen driver asks for it).
                let surface = unsafe {
                    headless.create_headless_surface(&vk::HeadlessSurfaceCreateInfoEXT::default(), None)
                }
                .context("creating the headless surface")?;
                (Some(surface_fn), surface)
            }
            Some((w, _)) => {
                let surface_fn = ash::khr::surface::Instance::new(&entry, &instance);
                let display = w.display_handle().map_err(|e| anyhow!("display handle: {e}"))?.as_raw();
                let handle = w.window_handle().map_err(|e| anyhow!("window handle: {e}"))?.as_raw();
                // SAFETY: the handles come from a live window that outlives the surface (owned by the caller).
                let surface = unsafe { ash_window::create_surface(&entry, &instance, display, handle, None) }
                    .context("creating the window surface")?;
                (Some(surface_fn), surface)
            }
            None => (None, vk::SurfaceKHR::null()),
        };

        let (physical_device, queue_family, device_name) =
            pick_device(&instance, surface_fn.as_ref(), surface, options.preferred_gpu.as_deref())?;
        log::info!("GPU: {device_name}");

        let priorities = [1.0];
        let queue_info = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(queue_family)
            .queue_priorities(&priorities)];
        let mut device_exts: Vec<*const c_char> =
            if surface_fn.is_some() { vec![ash::khr::swapchain::NAME.as_ptr()] } else { vec![] };
        let present_wait = surface_fn.is_some()
            && std::env::var_os("AERUGO_HEADLESS_SURFACE").is_none()
            && has_present_wait(&instance, physical_device);
        if present_wait {
            device_exts.extend([ash::khr::present_id::NAME.as_ptr(), ash::khr::present_wait::NAME.as_ptr()]);
        }
        let rays = can_ask_rays(&instance, physical_device);
        if rays {
            device_exts.extend([
                ash::khr::acceleration_structure::NAME.as_ptr(),
                ash::khr::ray_query::NAME.as_ptr(),
                ash::khr::deferred_host_operations::NAME.as_ptr(),
            ]);
        }
        let fault = can_tell_faults(&instance, physical_device);
        if fault {
            device_exts.push(ash::ext::device_fault::NAME.as_ptr());
        }
        // The games' translated shaders (SPIR-V 1.6 from dxbc-spirv) use the Vulkan memory model, physical
        // storage buffer addressing, demote-to-helper and draw parameters; Direct3D's depth clip off is depth clamp.
        let mut features11 = vk::PhysicalDeviceVulkan11Features::default().shader_draw_parameters(true);
        let mut features12 = vk::PhysicalDeviceVulkan12Features::default()
            .vulkan_memory_model(true)
            .buffer_device_address(true)
            .shader_sampled_image_array_non_uniform_indexing(rays)
            .descriptor_binding_partially_bound(rays);
        let mut features13 = vk::PhysicalDeviceVulkan13Features::default()
            .dynamic_rendering(true)
            .synchronization2(true)
            .shader_demote_to_helper_invocation(true)
            // Direct3D lets a pixel shader read fewer components than the vertex shader writes.
            .maintenance4(true);
        let mut fc = vk::PhysicalDeviceFloatControlsProperties::default();
        let mut props2 = vk::PhysicalDeviceProperties2::default().push_next(&mut fc);
        // SAFETY: valid physical device; the chain lives on the stack for the call.
        unsafe { instance.get_physical_device_properties2(physical_device, &mut props2) };
        let float_controls = FloatControls {
            independent_denorm: fc.denorm_behavior_independence != vk::ShaderFloatControlsIndependence::NONE,
            rte32: fc.shader_rounding_mode_rte_float32 == vk::TRUE,
            rtz32: fc.shader_rounding_mode_rtz_float32 == vk::TRUE,
            flush_denorm32: fc.shader_denorm_flush_to_zero_float32 == vk::TRUE,
            preserve_denorm32: fc.shader_denorm_preserve_float32 == vk::TRUE,
            preserve_inf_nan32: fc.shader_signed_zero_inf_nan_preserve_float32 == vk::TRUE,
        };
        // The games' textures are BC1–BC3; every desktop GPU supports them. Anisotropic filtering where available
        // (the remaster's high setting is 16×).
        // SAFETY: valid physical device.
        let supported = unsafe { instance.get_physical_device_features(physical_device) };
        // SAFETY: as above.
        let limits = unsafe { instance.get_physical_device_properties(physical_device) }.limits;
        let anisotropy = supported.sampler_anisotropy == vk::TRUE;
        let max_anisotropy = if anisotropy { limits.max_sampler_anisotropy.max(1.0) } else { 1.0 };
        // SAFETY: as above.
        let rgba8 = unsafe {
            instance.get_physical_device_format_properties(physical_device, vk::Format::R8G8B8A8_UNORM)
        };
        let deep_colour = options.deep_colour && keeps_deep_colour(&instance, physical_device);
        log::info!(
            "the picture is kept with {} bits a colour{}",
            if deep_colour { 16 } else { 8 },
            if options.deep_colour && !deep_colour { " (the device cannot do more)" } else { "" }
        );
        let storage_rgba8 = rgba8.optimal_tiling_features.contains(vk::FormatFeatureFlags::STORAGE_IMAGE);
        let msaa_counts = limits.framebuffer_color_sample_counts & limits.framebuffer_depth_sample_counts;
        let core = vk::PhysicalDeviceFeatures::default()
            .texture_compression_bc(true)
            .sampler_anisotropy(anisotropy)
            // The normal target is never blended while the colour target is.
            .independent_blend(true)
            // Direct3D gives zeros where a shader reads past the end of a buffer, and the games' shaders are written for
            // that; without it some cards are lost there. (Every device has it.)
            .robust_buffer_access(true)
            .depth_clamp(supported.depth_clamp == vk::TRUE);
        let mut features2 = vk::PhysicalDeviceFeatures2::default().features(core);
        let mut present_id = vk::PhysicalDevicePresentIdFeaturesKHR::default().present_id(true);
        let mut wait = vk::PhysicalDevicePresentWaitFeaturesKHR::default().present_wait(true);
        let mut device_info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queue_info)
            .enabled_extension_names(&device_exts)
            .push_next(&mut features2)
            .push_next(&mut features11)
            .push_next(&mut features12)
            .push_next(&mut features13);
        if present_wait {
            device_info = device_info.push_next(&mut present_id).push_next(&mut wait);
        }
        let mut structures =
            vk::PhysicalDeviceAccelerationStructureFeaturesKHR::default().acceleration_structure(true);
        let mut queries = vk::PhysicalDeviceRayQueryFeaturesKHR::default().ray_query(true);
        if rays {
            device_info = device_info.push_next(&mut structures).push_next(&mut queries);
        }
        let mut faults = vk::PhysicalDeviceFaultFeaturesEXT::default().device_fault(true);
        if fault {
            device_info = device_info.push_next(&mut faults);
        }
        // SAFETY: physical device and queue family were validated by pick_device.
        let device = unsafe { instance.create_device(physical_device, &device_info, None) }
            .context("creating the Vulkan device")?;
        // SAFETY: queue 0 of a family we requested.
        let queue = unsafe { device.get_device_queue(queue_family, 0) };

        let allocator = Allocator::new(&AllocatorCreateDesc {
            instance: instance.clone(),
            device: device.clone(),
            physical_device,
            debug_settings: Default::default(),
            buffer_device_address: rays,
            allocation_sizes: Default::default(),
        })
        .context("creating the GPU memory allocator")?;

        let rays = rays.then(|| ash::khr::acceleration_structure::Device::new(&instance, &device));
        let fault = fault.then(|| ash::ext::device_fault::Device::new(&instance, &device));
        log::info!("ray tracing: {}", if rays.is_some() { "the device can" } else { "the device cannot" });
        Ok(Self {
            entry,
            instance,
            debug,
            surface_fn,
            surface,
            physical_device,
            device_name,
            device,
            queue_family,
            queue,
            allocator: Some(Arc::new(Mutex::new(allocator))),
            max_anisotropy,
            storage_rgba8,
            deep_colour,
            rays,
            present_wait,
            msaa_counts,
            float_controls,
            uploads: Mutex::new(None),
            in_flight: Mutex::new(Vec::new()),
            fault,
        })
    }

    pub fn allocator(&self) -> &Arc<Mutex<Allocator>> {
        self.allocator.as_ref().expect("allocator lives until drop")
    }

    /// Start gathering uploads: until [`Context::end_uploads`], buffer and texture uploads record their copies
    /// into one command buffer instead of each submitting and waiting. What is uploaded must not be drawn with
    /// before the end. Returns whether this call started the gathering (false: one was already going).
    pub(crate) fn begin_uploads(&self) -> Result<bool> {
        let mut slot = self.uploads.lock().expect("uploads lock");
        if slot.is_some() {
            return Ok(false);
        }
        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(self.queue_family)
            .flags(vk::CommandPoolCreateFlags::TRANSIENT);
        // SAFETY: valid device; the pool is destroyed in `end_uploads`.
        let pool = unsafe { self.device.create_command_pool(&pool_info, None) }?;
        let alloc = vk::CommandBufferAllocateInfo::default()
            .command_pool(pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        // SAFETY: valid pool; the command buffer is fresh.
        let begun = unsafe {
            self.device.allocate_command_buffers(&alloc).and_then(|c| {
                self.device
                    .begin_command_buffer(
                        c[0],
                        &vk::CommandBufferBeginInfo::default()
                            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                    )
                    .map(|()| c[0])
            })
        };
        match begun {
            Ok(cmd) => {
                *slot = Some(UploadBatch {
                    pool,
                    cmd,
                    staging: Vec::new(),
                    used: Vec::new(),
                    textures: Vec::new(),
                    made: 0,
                });
                Ok(true)
            }
            Err(e) => {
                // SAFETY: nothing from the pool is pending.
                unsafe { self.device.destroy_command_pool(pool, None) };
                Err(e.into())
            }
        }
    }

    /// Submit the gathered uploads. Nothing waits for them here: what is submitted after them on the queue comes after
    /// them (their barriers), and what they used is let go once they have run ([`Context::collect_uploads`]).
    pub(crate) fn end_uploads(&self) -> Result<()> {
        let Some(batch) = self.uploads.lock().expect("uploads lock").take() else { return Ok(()) };
        let device = &self.device;
        // SAFETY: the command buffer is recording; the queue is used from this thread only; the fence and the batch are
        // kept until the submission has completed (or never happened).
        let submitted = unsafe {
            (|| -> Result<vk::Fence> {
                crate::scene::copies_before_use(device, batch.cmd);
                device.end_command_buffer(batch.cmd)?;
                let fence = device.create_fence(&vk::FenceCreateInfo::default(), None)?;
                let cmds = [vk::CommandBufferSubmitInfo::default().command_buffer(batch.cmd)];
                let info = [vk::SubmitInfo2::default().command_buffer_infos(&cmds)];
                if let Err(e) = device.queue_submit2(self.queue, &info, fence) {
                    device.destroy_fence(fence, None);
                    return Err(e.into());
                }
                Ok(fence)
            })()
        };
        match submitted {
            Ok(fence) => {
                self.in_flight.lock().expect("uploads lock").push((fence, batch));
                self.collect_uploads();
                Ok(())
            }
            Err(e) => {
                self.wait_idle();
                self.free_uploads(batch);
                Err(e)
            }
        }
    }

    /// The uploads being gathered hold the making of `texels` more by a compute shader. Past a measure they are submitted
    /// and the gathering goes on in a new submission: a map's textures are hundreds of millions of texels, and Windows
    /// takes the device away from a program whose one submission keeps the card busy for two seconds.
    pub(crate) fn made_in_uploads(&self, texels: u64) -> Result<()> {
        let full = self.uploads.lock().expect("uploads lock").as_mut().is_some_and(|batch| {
            batch.made += texels;
            batch.made >= MADE_AT_ONCE
        });
        if full {
            self.end_uploads()?;
            self.begin_uploads()?;
        }
        Ok(())
    }

    /// Log what is known of a lost device: what it was at, and what the driver tells.
    pub(crate) fn log_lost_device(&self) {
        let uploads = self.in_flight.lock().expect("uploads lock").len();
        log::error!("the graphics card stopped ({}); uploads not finished: {uploads}", self.device_name);
        let Some(fault) = &self.fault else {
            log::error!("the driver cannot tell why (it has no VK_EXT_device_fault)");
            return;
        };
        let ask = fault.fp().get_device_fault_info_ext;
        let mut counts = vk::DeviceFaultCountsEXT::default();
        // SAFETY: the device was made with the extension and is lost; without a second structure only counts are written.
        let counted = unsafe { ask(fault.device(), &mut counts, std::ptr::null_mut()) };
        if counted != vk::Result::SUCCESS {
            log::error!("the driver does not tell why: {counted}");
            return;
        }
        // (The vendor's own dump is not asked for.)
        counts.vendor_binary_size = 0;
        let mut addresses =
            vec![vk::DeviceFaultAddressInfoEXT::default(); counts.address_info_count as usize];
        let mut vendor = vec![vk::DeviceFaultVendorInfoEXT::default(); counts.vendor_info_count as usize];
        let mut info = vk::DeviceFaultInfoEXT {
            p_address_infos: addresses.as_mut_ptr(),
            p_vendor_infos: vendor.as_mut_ptr(),
            ..Default::default()
        };
        // SAFETY: the lists are as long as the counts say.
        let told = unsafe { ask(fault.device(), &mut counts, &mut info) };
        if told != vk::Result::SUCCESS && told != vk::Result::INCOMPLETE {
            log::error!("the driver does not tell why: {told}");
            return;
        }
        let text = |t: Result<&CStr, _>| t.map(|t| t.to_string_lossy().into_owned()).unwrap_or_default();
        log::error!("the driver says: {}", text(info.description_as_c_str()));
        for a in addresses.iter().take(counts.address_info_count as usize) {
            log::error!(
                "  {:?} at {:#x} (to {:#x})",
                a.address_type,
                a.reported_address,
                a.address_precision
            );
        }
        for v in vendor.iter().take(counts.vendor_info_count as usize) {
            log::error!(
                "  {} (code {:#x}, data {:#x})",
                text(v.description_as_c_str()),
                v.vendor_fault_code,
                v.vendor_fault_data
            );
        }
    }

    /// Let go of what the uploads that have run used.
    pub(crate) fn collect_uploads(&self) {
        let mut done = Vec::new();
        {
            let mut all = self.in_flight.lock().expect("uploads lock");
            let mut k = 0;
            while k < all.len() {
                // SAFETY: a fence of this device, submitted.
                if unsafe { self.device.get_fence_status(all[k].0) } == Ok(true) {
                    done.push(all.swap_remove(k));
                } else {
                    k += 1;
                }
            }
        }
        for (fence, batch) in done {
            // SAFETY: the submission has completed.
            unsafe { self.device.destroy_fence(fence, None) };
            self.free_uploads(batch);
        }
    }

    /// Free a batch whose commands have run (or never will).
    fn free_uploads(&self, batch: UploadBatch) {
        let device = &self.device;
        for (buffer, allocation) in batch.staging {
            // SAFETY: the copies that read the buffer have completed.
            unsafe { device.destroy_buffer(buffer, None) };
            if let Some(a) = allocation {
                self.allocator().lock().expect("allocator lock").free(a).ok();
            }
        }
        for u in batch.used {
            // SAFETY: the commands that use them have completed.
            unsafe { u.destroy(self) };
        }
        for mut t in batch.textures {
            // SAFETY: as above.
            unsafe { t.destroy(self) };
        }
        // SAFETY: no command buffer from the pool is pending.
        unsafe { device.destroy_command_pool(batch.pool, None) };
    }

    /// Record into the uploads being gathered, after those so far; false when none are.
    pub(crate) fn record_in_uploads(&self, f: impl FnOnce(vk::CommandBuffer)) -> bool {
        let slot = self.uploads.lock().expect("uploads lock");
        if let Some(batch) = slot.as_ref() {
            f(batch.cmd);
        }
        slot.is_some()
    }

    /// Free what an enlargement used once the uploads being gathered have run (at once when none are).
    pub(crate) fn after_uploads_used(&self, used: crate::enlarge::Used) {
        let now = match self.uploads.lock().expect("uploads lock").as_mut() {
            Some(batch) => {
                batch.used.push(used);
                None
            }
            None => Some(used),
        };
        if let Some(used) = now {
            // SAFETY: what was not gathered has been waited for.
            unsafe { used.destroy(self) };
        }
    }

    /// The same for a texture.
    pub(crate) fn after_uploads(&self, texture: crate::texture::Texture) {
        let now = match self.uploads.lock().expect("uploads lock").as_mut() {
            Some(batch) => {
                batch.textures.push(texture);
                None
            }
            None => Some(texture),
        };
        if let Some(mut texture) = now {
            // SAFETY: what was not gathered has been waited for.
            unsafe { texture.destroy(self) };
        }
    }

    pub fn wait_idle(&self) {
        // SAFETY: valid device; waiting has no other preconditions.
        unsafe { self.device.device_wait_idle() }.ok();
        self.collect_uploads();
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        self.wait_idle();
        // The allocator must release its memory before the device goes away. Other holders of the
        // allocator (renderers) must have been dropped first.
        if let Some(a) = self.allocator.take()
            && Arc::strong_count(&a) > 1
        {
            log::error!("GPU allocator still shared at shutdown; leaking it");
            std::mem::forget(a);
        }
        // SAFETY: all child objects are destroyed; destruction order is device, surface, messenger, instance.
        unsafe {
            self.device.destroy_device(None);
            if let Some(s) = &self.surface_fn {
                s.destroy_surface(self.surface, None);
            }
            if let Some((loader, messenger)) = &self.debug {
                loader.destroy_debug_utils_messenger(*messenger, None);
            }
            self.instance.destroy_instance(None);
        }
    }
}

/// Whether the device says what rays meet, from a compute shader that reaches every texture ([`crate::rays`]).
fn can_ask_rays(instance: &ash::Instance, device: vk::PhysicalDevice) -> bool {
    if std::env::var_os("AERUGO_NO_RAYS").is_some() {
        return false;
    }
    // SAFETY: valid physical device.
    let exts = unsafe { instance.enumerate_device_extension_properties(device) }.unwrap_or_default();
    let has = |name| exts.iter().any(|e| e.extension_name_as_c_str().is_ok_and(|n| n == name));
    let wanted = [
        ash::khr::acceleration_structure::NAME,
        ash::khr::ray_query::NAME,
        ash::khr::deferred_host_operations::NAME,
    ];
    if !wanted.into_iter().all(has) {
        return false;
    }
    let mut f12 = vk::PhysicalDeviceVulkan12Features::default();
    let mut structures = vk::PhysicalDeviceAccelerationStructureFeaturesKHR::default();
    let mut queries = vk::PhysicalDeviceRayQueryFeaturesKHR::default();
    let mut features = vk::PhysicalDeviceFeatures2::default()
        .push_next(&mut f12)
        .push_next(&mut structures)
        .push_next(&mut queries);
    // SAFETY: valid physical device; the chain lives on the stack for the call.
    unsafe { instance.get_physical_device_features2(device, &mut features) };
    [
        f12.buffer_device_address,
        f12.shader_sampled_image_array_non_uniform_indexing,
        f12.descriptor_binding_partially_bound,
        structures.acceleration_structure,
        queries.ray_query,
    ]
    .into_iter()
    .all(|f| f == vk::TRUE)
}

/// The device tells what was wrong when it is lost.
fn can_tell_faults(instance: &ash::Instance, device: vk::PhysicalDevice) -> bool {
    // SAFETY: valid physical device.
    let exts = unsafe { instance.enumerate_device_extension_properties(device) }.unwrap_or_default();
    if !exts.iter().any(|e| e.extension_name_as_c_str().is_ok_and(|n| n == ash::ext::device_fault::NAME)) {
        return false;
    }
    let mut fault = vk::PhysicalDeviceFaultFeaturesEXT::default();
    let mut features = vk::PhysicalDeviceFeatures2::default().push_next(&mut fault);
    // SAFETY: valid physical device; the chain lives on the stack for the call.
    unsafe { instance.get_physical_device_features2(device, &mut features) };
    fault.device_fault == vk::TRUE
}

/// Whether the device takes picture numbers and waits for a picture to be shown.
fn has_present_wait(instance: &ash::Instance, device: vk::PhysicalDevice) -> bool {
    // SAFETY: valid physical device.
    let exts = unsafe { instance.enumerate_device_extension_properties(device) }.unwrap_or_default();
    let has = |name| exts.iter().any(|e| e.extension_name_as_c_str().is_ok_and(|n| n == name));
    if !has(ash::khr::present_id::NAME) || !has(ash::khr::present_wait::NAME) {
        return false;
    }
    let mut id = vk::PhysicalDevicePresentIdFeaturesKHR::default();
    let mut wait = vk::PhysicalDevicePresentWaitFeaturesKHR::default();
    let mut features = vk::PhysicalDeviceFeatures2::default().push_next(&mut id).push_next(&mut wait);
    // SAFETY: as above; the chain lives for the call.
    unsafe { instance.get_physical_device_features2(device, &mut features) };
    id.present_id == vk::TRUE && wait.present_wait == vk::TRUE
}

/// Whether the device draws, blends and filters 16 bits a colour with as many samples as 8 bits.
fn keeps_deep_colour(instance: &ash::Instance, device: vk::PhysicalDevice) -> bool {
    use vk::{FormatFeatureFlags as F, ImageUsageFlags as U};
    let format = crate::finish::PICTURE_FORMAT;
    let needed = F::COLOR_ATTACHMENT_BLEND | F::SAMPLED_IMAGE_FILTER_LINEAR;
    let samples = |format| {
        // SAFETY: valid physical device.
        unsafe {
            instance.get_physical_device_image_format_properties(
                device,
                format,
                vk::ImageType::TYPE_2D,
                vk::ImageTiling::OPTIMAL,
                U::COLOR_ATTACHMENT | U::SAMPLED | U::TRANSFER_SRC | U::TRANSFER_DST,
                vk::ImageCreateFlags::empty(),
            )
        }
        .map(|p| p.sample_counts)
    };
    // SAFETY: as above.
    let features = unsafe { instance.get_physical_device_format_properties(device, format) };
    features.optimal_tiling_features.contains(needed)
        && samples(format)
            .is_ok_and(|s| samples(vk::Format::R8G8B8A8_UNORM).is_ok_and(|of_8| s.contains(of_8)))
}

fn pick_device(
    instance: &ash::Instance,
    surface_fn: Option<&ash::khr::surface::Instance>,
    surface: vk::SurfaceKHR,
    preferred: Option<&str>,
) -> Result<(vk::PhysicalDevice, u32, String)> {
    // SAFETY: plain queries on a valid instance.
    let devices = unsafe { instance.enumerate_physical_devices() }?;
    let mut candidates = Vec::new();
    for pd in devices {
        // SAFETY: `pd` comes from the enumeration above.
        let props = unsafe { instance.get_physical_device_properties(pd) };
        let name = props.device_name_as_c_str().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if props.api_version < vk::API_VERSION_1_3 {
            log::info!("skipping {name}: Vulkan 1.3 required");
            continue;
        }
        let mut f11 = vk::PhysicalDeviceVulkan11Features::default();
        let mut f12 = vk::PhysicalDeviceVulkan12Features::default();
        let mut f13 = vk::PhysicalDeviceVulkan13Features::default();
        let mut f2 = vk::PhysicalDeviceFeatures2::default()
            .push_next(&mut f11)
            .push_next(&mut f12)
            .push_next(&mut f13);
        // SAFETY: valid physical device; the chain lives on the stack for the call.
        unsafe { instance.get_physical_device_features2(pd, &mut f2) };
        let bc = f2.features.texture_compression_bc;
        let independent_blend = f2.features.independent_blend;
        if f13.dynamic_rendering == vk::FALSE || f13.synchronization2 == vk::FALSE {
            continue;
        }
        if f12.vulkan_memory_model == vk::FALSE
            || f12.buffer_device_address == vk::FALSE
            || f13.shader_demote_to_helper_invocation == vk::FALSE
            || f13.maintenance4 == vk::FALSE
            || f11.shader_draw_parameters == vk::FALSE
        {
            log::info!("skipping {name}: the features the games' translated shaders need are missing");
            continue;
        }
        if bc == vk::FALSE {
            log::info!("skipping {name}: BC texture compression required");
            continue;
        }
        if independent_blend == vk::FALSE {
            log::info!("skipping {name}: independent blending required");
            continue;
        }
        if surface_fn.is_some() {
            // SAFETY: valid physical device.
            let exts = unsafe { instance.enumerate_device_extension_properties(pd) }.unwrap_or_default();
            if !exts.iter().any(|e| e.extension_name_as_c_str().is_ok_and(|n| n == ash::khr::swapchain::NAME))
            {
                continue;
            }
        }
        // SAFETY: valid physical device.
        let families = unsafe { instance.get_physical_device_queue_family_properties(pd) };
        let family = families.iter().enumerate().find_map(|(i, f)| {
            let graphics = f.queue_flags.contains(vk::QueueFlags::GRAPHICS);
            let present = surface_fn.is_none_or(|s| {
                // SAFETY: valid physical device, family index in range, valid surface.
                unsafe { s.get_physical_device_surface_support(pd, i as u32, surface) }.unwrap_or(false)
            });
            (graphics && present).then_some(i as u32)
        });
        let Some(family) = family else { continue };
        let rank = match props.device_type {
            vk::PhysicalDeviceType::DISCRETE_GPU => 0,
            vk::PhysicalDeviceType::INTEGRATED_GPU => 1,
            vk::PhysicalDeviceType::VIRTUAL_GPU => 2,
            vk::PhysicalDeviceType::CPU => 4,
            _ => 3,
        };
        let preferred_match =
            preferred.is_some_and(|p| name.to_ascii_lowercase().contains(&p.to_ascii_lowercase()));
        candidates.push(((!preferred_match, rank), pd, family, name));
    }
    candidates.sort_by_key(|c| c.0);
    match candidates.into_iter().next() {
        Some((_, pd, family, name)) => Ok((pd, family, name)),
        None => bail!("no Vulkan 1.3 device with dynamic rendering and synchronization2 found"),
    }
}

static VALIDATION_ERRORS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Validation-layer errors reported so far in this process (for tests).
pub fn validation_error_count() -> u64 {
    VALIDATION_ERRORS.load(std::sync::atomic::Ordering::Relaxed)
}

unsafe extern "system" fn debug_callback(
    severity: vk::DebugUtilsMessageSeverityFlagsEXT,
    _types: vk::DebugUtilsMessageTypeFlagsEXT,
    data: *const vk::DebugUtilsMessengerCallbackDataEXT<'_>,
    _user: *mut c_void,
) -> vk::Bool32 {
    // SAFETY: the loader passes a valid callback data pointer whose message is a NUL-terminated string.
    let message = unsafe { data.as_ref().and_then(|d| d.message_as_c_str()) }
        .map(|m| m.to_string_lossy().into_owned())
        .unwrap_or_default();
    if severity.contains(vk::DebugUtilsMessageSeverityFlagsEXT::ERROR) {
        VALIDATION_ERRORS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        eprintln!("Vulkan validation: {message}");
        log::error!("Vulkan: {message}");
    } else {
        log::warn!("Vulkan: {message}");
    }
    vk::FALSE
}

/// Placeholder window type for headless contexts.
struct NoWindow;

impl HasWindowHandle for NoWindow {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::NotSupported)
    }
}

impl HasDisplayHandle for NoWindow {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::NotSupported)
    }
}
