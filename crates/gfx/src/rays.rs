//! What rays meet in a scene, for the card to be asked from a compute shader (Aerugo's own; the remaster has nothing of the
//! kind): every model's triangles, in a tree the card searches. The scenery's are made once; a character's are bent by its
//! bones on the card and made anew for every picture. A hit names its triangle, whose place in its texture and whose texture
//! any shader can look up, so that it knows the colour painted there.

use std::collections::HashMap;

use anyhow::{Context as _, Result, anyhow};
use ash::vk;
use gpu_allocator::MemoryLocation;

use crate::context::Context;
use crate::renderer::TextureHandle;
use crate::scene::Buffer;

/// The textures hits can look into (the shaders' `TEXTURES`).
const TEXTURES: usize = 1024;
/// The pictures a pass reads at most, and those it writes (the shaders' set 1).
const READS: usize = 6;
const WRITES: usize = 2;
/// The words (u32) all models' triangles have room for.
const ROOM: u32 = 24 << 20;
/// What one round of tree making may use of the card's memory meanwhile.
const SCRATCH: u64 = 32 << 20;
/// The bytes a shader is told of a scene (`Scene` in `common.wgsl`).
pub const TOLD: usize = 1024;
const NO_TEXTURE: u32 = u32::MAX;

/// Who a thing is to the rays (a ray may ask for some only).
pub const CHARACTER: u8 = 1;
pub const SCENERY: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RayMeshHandle(u32);

/// A vertex with the bones that hold it (by the segment's own list) and how much each does (of 255).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayVertex {
    pub place: [f32; 3],
    pub bones: [u8; 4],
    pub weights: [u8; 4],
}

/// A part of a model with one texture. Its indices count from its first vertex.
#[derive(Debug, Clone)]
pub struct RaySegment {
    pub vertices: std::ops::Range<u32>,
    pub indices: std::ops::Range<u32>,
    pub texture: Option<TextureHandle>,
    pub colour: [f32; 4],
    /// Its texture has holes: a ray goes through where it is clear.
    pub cutout: bool,
}

#[derive(Debug, Clone, Default)]
pub struct RayMeshDesc {
    pub vertices: Vec<RayVertex>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub segments: Vec<RaySegment>,
    /// It is bent anew for every picture.
    pub posed: bool,
}

/// A segment of a bent model in this picture.
#[derive(Debug, Clone, Default)]
pub struct Posed {
    /// Its bones' matrices, straight into the world.
    pub bones: Vec<[f32; 16]>,
    pub hidden: bool,
    /// Its vertices' places on the cloth (none at nothing) and the cloth's matrix into the world.
    pub cloth: Option<(Vec<[f32; 3]>, [f32; 16])>,
}

#[derive(Debug, Clone)]
pub struct RayInstance {
    pub mesh: RayMeshHandle,
    /// From the model into the world (a bent one is there already).
    pub world: [f32; 16],
    pub who: u8,
    pub posed: Vec<Posed>,
}

/// What a picture's rays can meet, and what the shaders are told of the scene.
#[derive(Debug, Clone, Default)]
pub struct RayFrame {
    pub instances: Vec<RayInstance>,
    pub told: Vec<u8>,
}

/// The steps that ask rays, or work on what those brought.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RayPass {
    /// Reads the depth and the normals: the light each point takes, and where the points lie (at half the size).
    Light,
    /// Reads those two: the first without its grain.
    Smooth,
    /// Reads the picture, those two, the depth and the normals: the picture in that light.
    Apply,
    /// Reads the scene's depth, the water's, the water's mask, and the picture without the water and with it: the scene
    /// mirrored in the water. Told how far off things are mirrored and how strong it is.
    Water,
    /// Reads the picture that a map's shiny things look into: another of what is about the place it is told.
    Shine,
}

const PASSES: [(RayPass, &[u8]); 5] = [
    (RayPass::Light, include_bytes!(concat!(env!("OUT_DIR"), "/ray_light.spv"))),
    (RayPass::Smooth, include_bytes!(concat!(env!("OUT_DIR"), "/ray_smooth.spv"))),
    (RayPass::Apply, include_bytes!(concat!(env!("OUT_DIR"), "/ray_apply.spv"))),
    (RayPass::Water, include_bytes!(concat!(env!("OUT_DIR"), "/ray_water.spv"))),
    (RayPass::Shine, include_bytes!(concat!(env!("OUT_DIR"), "/ray_shine.spv"))),
];

/// A tree with the memory it is in.
#[derive(Debug)]
struct Tree {
    handle: vk::AccelerationStructureKHR,
    memory: Buffer,
    address: u64,
}

#[derive(Debug)]
struct Model {
    /// Where its words are, and how many.
    words: std::ops::Range<u32>,
    uvs_at: u32,
    indices_at: u32,
    segments: Vec<RaySegment>,
    slots: Vec<u32>,
    posed: bool,
    vertices: u32,
    /// The bytes its tree takes, and takes in the making (asked once).
    sizes: Option<(u64, u64)>,
    /// The scenery's one tree; a bent model has one for each of its bodies.
    trees: Vec<Tree>,
    used: usize,
}

/// One tree to make: its triangles and their numbers.
struct Making {
    geometries: Vec<vk::AccelerationStructureGeometryKHR<'static>>,
    ranges: Vec<vk::AccelerationStructureBuildRangeInfoKHR>,
    ty: vk::AccelerationStructureTypeKHR,
    flags: vk::BuildAccelerationStructureFlagsKHR,
    into: vk::AccelerationStructureKHR,
    scratch: u64,
}

#[derive(Default)]
struct Slot {
    /// What the program hands over for the picture: numbers, matrices, new models.
    host: Option<Buffer>,
    set: vk::DescriptorSet,
    /// The texture views written in the set.
    views: Vec<vk::ImageView>,
}

/// Kept for asking rays; made when a frame first has some.
pub(crate) struct Rays {
    api: ash::khr::acceleration_structure::Device,
    align: u64,
    room: Buffer,
    room_address: u64,
    free: Vec<std::ops::Range<u32>>,
    models: HashMap<u32, Model>,
    next: u32,
    /// Words on their way into the room.
    pending: Vec<(u32, Vec<u32>)>,
    slots_of: HashMap<TextureHandle, (u32, u32)>,
    textures: Vec<Option<TextureHandle>>,
    bent: Option<Buffer>,
    scratch: Option<Buffer>,
    /// The trees over all: everything, and the characters alone (a ray that asks only for them passes nothing else by).
    all: [Option<Tree>; 2],
    all_room: [u32; 2],
    frames: Vec<Slot>,
    picture: u64,
    trash: Vec<(u64, Gone)>,
    pool: vk::DescriptorPool,
    layouts: [vk::DescriptorSetLayout; 3],
    layout: vk::PipelineLayout,
    bend_layout: vk::PipelineLayout,
    sampler: vk::Sampler,
    bend: vk::Pipeline,
    passes: [vk::Pipeline; PASSES.len()],
    bend_sets: Vec<vk::DescriptorSet>,
    ready: bool,
}

enum Gone {
    Tree(Tree),
    Buffer(Buffer),
}

impl std::fmt::Debug for Rays {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rays").field("models", &self.models.len()).finish_non_exhaustive()
    }
}

fn address(ctx: &Context, b: &Buffer) -> u64 {
    // SAFETY: the buffer was made with SHADER_DEVICE_ADDRESS.
    unsafe { ctx.device.get_buffer_device_address(&vk::BufferDeviceAddressInfo::default().buffer(b.buffer)) }
}

/// Everything before is done and seen by everything after.
fn settle(ctx: &Context, cmd: vk::CommandBuffer) {
    let all = [vk::MemoryBarrier2::default()
        .src_stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
        .src_access_mask(vk::AccessFlags2::MEMORY_WRITE)
        .dst_stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
        .dst_access_mask(vk::AccessFlags2::MEMORY_READ | vk::AccessFlags2::MEMORY_WRITE)];
    // SAFETY: recording outside of a rendering.
    unsafe { ctx.device.cmd_pipeline_barrier2(cmd, &vk::DependencyInfo::default().memory_barriers(&all)) };
}

fn bytes(words: &[u32]) -> impl Iterator<Item = u8> + '_ {
    words.iter().flat_map(|w| w.to_le_bytes())
}

/// Bytes put after what is there, on a multiple of 256 (what every card takes for a part of a buffer).
fn put(host: &mut Vec<u8>, data: impl IntoIterator<Item = u8>) -> u64 {
    host.resize(host.len().next_multiple_of(256), 0);
    let at = host.len() as u64;
    host.extend(data);
    at
}

impl Rays {
    pub fn new(ctx: &Context, frames: usize) -> Result<Rays> {
        use vk::BufferUsageFlags as U;
        let api = ctx.rays.clone().ok_or_else(|| anyhow!("the device cannot ask rays"))?;
        let mut props = vk::PhysicalDeviceAccelerationStructurePropertiesKHR::default();
        let mut p2 = vk::PhysicalDeviceProperties2::default().push_next(&mut props);
        // SAFETY: valid physical device; the chain lives on the stack.
        unsafe { ctx.instance.get_physical_device_properties2(ctx.physical_device, &mut p2) };
        let align = u64::from(props.min_acceleration_structure_scratch_offset_alignment.max(1));
        let room = Buffer::new(
            ctx,
            u64::from(ROOM) * 4,
            U::STORAGE_BUFFER
                | U::TRANSFER_DST
                | U::SHADER_DEVICE_ADDRESS
                | U::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR,
            MemoryLocation::GpuOnly,
        )?;
        let room_address = address(ctx, &room);
        let mut rays = Rays {
            api,
            align,
            room,
            room_address,
            free: std::iter::once(0..ROOM).collect(),
            models: HashMap::new(),
            next: 1,
            pending: Vec::new(),
            slots_of: HashMap::new(),
            textures: Vec::new(),
            bent: None,
            scratch: None,
            all: [None, None],
            all_room: [0; 2],
            frames: (0..frames).map(|_| Slot::default()).collect(),
            picture: 0,
            trash: Vec::new(),
            pool: vk::DescriptorPool::null(),
            layouts: Default::default(),
            layout: vk::PipelineLayout::null(),
            bend_layout: vk::PipelineLayout::null(),
            sampler: vk::Sampler::null(),
            bend: vk::Pipeline::null(),
            passes: Default::default(),
            bend_sets: Vec::new(),
            ready: false,
        };
        if let Err(e) = rays.make(ctx) {
            // SAFETY: nothing was submitted with it.
            unsafe { rays.destroy(ctx) };
            return Err(e);
        }
        Ok(rays)
    }

    fn make(&mut self, ctx: &Context) -> Result<()> {
        use vk::DescriptorType as T;
        let device = &ctx.device;
        let one = |binding: u32, ty, count: usize| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(binding)
                .descriptor_type(ty)
                .descriptor_count(count as u32)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
        };
        let scene = [
            one(0, T::ACCELERATION_STRUCTURE_KHR, 1),
            one(1, T::STORAGE_BUFFER, 1),
            one(2, T::STORAGE_BUFFER, 1),
            one(3, T::STORAGE_BUFFER, 1),
            one(4, T::SAMPLER, 1),
            one(5, T::SAMPLED_IMAGE, TEXTURES),
            one(6, T::ACCELERATION_STRUCTURE_KHR, 1),
        ];
        let partly = vk::DescriptorBindingFlags::PARTIALLY_BOUND;
        let none = vk::DescriptorBindingFlags::empty();
        let flags = [none, none, none, none, none, partly, none];
        let mut flags = vk::DescriptorSetLayoutBindingFlagsCreateInfo::default().binding_flags(&flags);
        let mut pictures: Vec<_> = (0..READS).map(|i| one(i as u32, T::SAMPLED_IMAGE, 1)).collect();
        pictures.extend((0..WRITES).map(|i| one((READS + i) as u32, T::STORAGE_IMAGE, 1)));
        let bend: Vec<_> = (0..3).map(|i| one(i, T::STORAGE_BUFFER, 1)).collect();
        let n = self.frames.len() as u32;
        let sizes = [
            (T::ACCELERATION_STRUCTURE_KHR, n * 2),
            (T::STORAGE_BUFFER, n * 6),
            (T::SAMPLER, n),
            (T::SAMPLED_IMAGE, n * TEXTURES as u32),
        ]
        .map(|(ty, descriptor_count)| vk::DescriptorPoolSize { ty, descriptor_count });
        let round =
            |size| [vk::PushConstantRange::default().stage_flags(vk::ShaderStageFlags::COMPUTE).size(size)];
        let info = vk::DescriptorSetLayoutCreateInfo::default();
        // SAFETY: valid device and create infos; what was made is destroyed in `destroy`.
        unsafe {
            self.layouts[0] =
                device.create_descriptor_set_layout(&info.bindings(&scene).push_next(&mut flags), None)?;
            self.layouts[1] = device.create_descriptor_set_layout(&info.bindings(&pictures), None)?;
            self.layouts[2] = device.create_descriptor_set_layout(&info.bindings(&bend), None)?;
            let (told, job) = (round(16), round(32));
            self.layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&self.layouts[..2])
                    .push_constant_ranges(&told),
                None,
            )?;
            self.bend_layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&self.layouts[2..])
                    .push_constant_ranges(&job),
                None,
            )?;
            self.sampler = device.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                    .max_lod(vk::LOD_CLAMP_NONE),
                None,
            )?;
            self.pool = device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default().max_sets(n * 2).pool_sizes(&sizes),
                None,
            )?;
            for slot in &mut self.frames {
                let layouts = [self.layouts[0]];
                let info =
                    vk::DescriptorSetAllocateInfo::default().descriptor_pool(self.pool).set_layouts(&layouts);
                slot.set = device.allocate_descriptor_sets(&info)?.pop().context("no descriptor set")?;
            }
        }
        self.bend = crate::enlarge::pipeline(
            device,
            self.bend_layout,
            include_bytes!(concat!(env!("OUT_DIR"), "/ray_bend.spv")),
        )?;
        for (to, (_, code)) in self.passes.iter_mut().zip(PASSES) {
            *to = crate::enlarge::pipeline(device, self.layout, code)?;
        }
        Ok(())
    }

    fn texture_slot(&mut self, texture: Option<TextureHandle>) -> u32 {
        let Some(t) = texture else { return NO_TEXTURE };
        if let Some((slot, used)) = self.slots_of.get_mut(&t) {
            *used += 1;
            return *slot;
        }
        let slot = match self.textures.iter().position(Option::is_none) {
            Some(k) => k,
            None if self.textures.len() < TEXTURES => {
                self.textures.push(None);
                self.textures.len() - 1
            }
            None => return NO_TEXTURE,
        };
        self.textures[slot] = Some(t);
        self.slots_of.insert(t, (slot as u32, 1));
        slot as u32
    }

    /// A model for rays to meet; none when there is no room for it.
    pub fn add(&mut self, d: &RayMeshDesc) -> Option<RayMeshHandle> {
        if d.segments.is_empty() || d.uvs.len() != d.vertices.len() {
            return None;
        }
        let mut words: Vec<u32> = Vec::with_capacity(d.vertices.len() * 7 + d.indices.len());
        for v in &d.vertices {
            words.extend(v.place.map(f32::to_bits));
            if d.posed {
                words.extend([u32::from_le_bytes(v.bones), u32::from_le_bytes(v.weights)]);
            }
        }
        let uvs_at = words.len() as u32;
        words.extend(d.uvs.iter().flatten().map(|v| v.to_bits()));
        let indices_at = words.len() as u32;
        words.extend(&d.indices);
        let n = words.len() as u32;
        let Some(k) = self.free.iter().position(|r| r.len() as u32 >= n) else {
            log::warn!("no room for a model of {n} words among those rays meet");
            return None;
        };
        let at = self.free[k].start;
        self.free[k].start += n;
        if self.free[k].is_empty() {
            self.free.remove(k);
        }
        let slots = d.segments.iter().map(|s| self.texture_slot(s.texture)).collect();
        self.pending.push((at, words));
        let id = self.next;
        self.next += 1;
        self.models.insert(
            id,
            Model {
                words: at..at + n,
                uvs_at: at + uvs_at,
                indices_at: at + indices_at,
                segments: d.segments.clone(),
                slots,
                posed: d.posed,
                vertices: d.vertices.len() as u32,
                sizes: None,
                trees: Vec::new(),
                used: 0,
            },
        );
        Some(RayMeshHandle(id))
    }

    pub fn remove(&mut self, h: RayMeshHandle) {
        let Some(m) = self.models.remove(&h.0) else { return };
        self.pending.retain(|(at, _)| !m.words.contains(at));
        for s in &m.segments {
            let Some(t) = s.texture else { continue };
            let Some((slot, used)) = self.slots_of.get_mut(&t) else { continue };
            *used -= 1;
            if *used == 0 {
                self.textures[*slot as usize] = None;
                self.slots_of.remove(&t);
            }
        }
        self.trash.extend(m.trees.into_iter().map(|t| (self.picture, Gone::Tree(t))));
        // (Its words are given back at once: what is written there next is written after the pictures on their way.)
        let i = self.free.partition_point(|r| r.start < m.words.start);
        self.free.insert(i, m.words);
        self.free.dedup_by(|b, a| {
            let joined = a.end == b.start;
            if joined {
                a.end = b.end;
            }
            joined
        });
    }

    fn tree(&self, ctx: &Context, ty: vk::AccelerationStructureTypeKHR, size: u64) -> Result<Tree> {
        use vk::BufferUsageFlags as U;
        let mut memory = Buffer::new(
            ctx,
            size,
            U::ACCELERATION_STRUCTURE_STORAGE_KHR | U::SHADER_DEVICE_ADDRESS,
            MemoryLocation::GpuOnly,
        )?;
        let info = vk::AccelerationStructureCreateInfoKHR::default().buffer(memory.buffer).size(size).ty(ty);
        // SAFETY: the buffer is large enough and made for it.
        match unsafe { self.api.create_acceleration_structure(&info, None) } {
            Ok(handle) => {
                let info =
                    vk::AccelerationStructureDeviceAddressInfoKHR::default().acceleration_structure(handle);
                // SAFETY: just made.
                let address = unsafe { self.api.get_acceleration_structure_device_address(&info) };
                Ok(Tree { handle, memory, address })
            }
            Err(e) => {
                // SAFETY: never used.
                unsafe { memory.destroy(ctx) };
                Err(e.into())
            }
        }
    }

    fn sizes_of(&self, m: &Making) -> (u64, u64) {
        let info = vk::AccelerationStructureBuildGeometryInfoKHR::default()
            .ty(m.ty)
            .flags(m.flags)
            .geometries(&m.geometries);
        let counts: Vec<u32> = m.ranges.iter().map(|r| r.primitive_count).collect();
        let mut sizes = vk::AccelerationStructureBuildSizesInfoKHR::default();
        // SAFETY: as many counts as geometries.
        unsafe {
            self.api.get_acceleration_structure_build_sizes(
                vk::AccelerationStructureBuildTypeKHR::DEVICE,
                &info,
                &counts,
                &mut sizes,
            );
        }
        (sizes.acceleration_structure_size, sizes.build_scratch_size)
    }

    /// The trees made, as many at once as there is room for meanwhile.
    fn build(&mut self, ctx: &Context, cmd: vk::CommandBuffer, list: &[Making]) -> Result<()> {
        use vk::BufferUsageFlags as U;
        if list.is_empty() {
            return Ok(());
        }
        let most = list.iter().map(|m| m.scratch + self.align).max().unwrap_or(0).max(SCRATCH);
        if self.scratch.as_ref().is_none_or(|b| b.size < most) {
            let new = Buffer::new(
                ctx,
                most,
                U::STORAGE_BUFFER | U::SHADER_DEVICE_ADDRESS,
                MemoryLocation::GpuOnly,
            )?;
            if let Some(old) = self.scratch.replace(new) {
                self.trash.push((self.picture, Gone::Buffer(old)));
            }
        }
        let scratch = self.scratch.as_ref().context("no memory to make trees in")?;
        let start = address(ctx, scratch).next_multiple_of(self.align);
        let end = address(ctx, scratch) + scratch.size;
        let mut k = 0;
        while k < list.len() {
            let mut at = start;
            let mut infos = Vec::new();
            let mut ranges = Vec::new();
            while let Some(m) = list.get(k).filter(|m| at + m.scratch <= end) {
                infos.push(
                    vk::AccelerationStructureBuildGeometryInfoKHR::default()
                        .ty(m.ty)
                        .flags(m.flags)
                        .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
                        .dst_acceleration_structure(m.into)
                        .geometries(&m.geometries)
                        .scratch_data(vk::DeviceOrHostAddressKHR { device_address: at }),
                );
                ranges.push(m.ranges.as_slice());
                at = (at + m.scratch).next_multiple_of(self.align);
                k += 1;
            }
            // SAFETY: the inputs were written and settled; each has its own part of the scratch memory.
            unsafe { self.api.cmd_build_acceleration_structures(cmd, &infos, &ranges) };
            settle(ctx, cmd);
        }
        Ok(())
    }

    /// The triangles of a model whose vertices are from `places` on.
    fn triangles(
        &self,
        m: &Model,
        places: u64,
    ) -> (Vec<vk::AccelerationStructureGeometryKHR<'static>>, Vec<vk::AccelerationStructureBuildRangeInfoKHR>)
    {
        m.segments
            .iter()
            .map(|s| {
                let device_address = |device_address| vk::DeviceOrHostAddressConstKHR { device_address };
                let triangles = vk::AccelerationStructureGeometryTrianglesDataKHR::default()
                    .vertex_format(vk::Format::R32G32B32_SFLOAT)
                    .vertex_data(device_address(places + u64::from(s.vertices.start) * 12))
                    .vertex_stride(12)
                    .max_vertex((s.vertices.len() as u32).saturating_sub(1))
                    .index_type(vk::IndexType::UINT32)
                    .index_data(device_address(
                        self.room_address + u64::from(m.indices_at + s.indices.start) * 4,
                    ));
                let flags = match s.cutout {
                    true => vk::GeometryFlagsKHR::NO_DUPLICATE_ANY_HIT_INVOCATION,
                    false => vk::GeometryFlagsKHR::OPAQUE,
                };
                let geometry = vk::AccelerationStructureGeometryKHR::default()
                    .geometry_type(vk::GeometryTypeKHR::TRIANGLES)
                    .geometry(vk::AccelerationStructureGeometryDataKHR { triangles })
                    .flags(flags);
                let range = vk::AccelerationStructureBuildRangeInfoKHR::default()
                    .primitive_count(s.indices.len() as u32 / 3);
                (geometry, range)
            })
            .unzip()
    }

    /// Everything the picture's rays can meet made ready, before its first draw.
    pub fn prepare(
        &mut self,
        ctx: &Context,
        cmd: vk::CommandBuffer,
        frame: usize,
        scene: &RayFrame,
        textures: &dyn Fn(TextureHandle) -> Option<(vk::Image, vk::ImageView)>,
    ) -> Result<()> {
        use vk::BufferUsageFlags as U;
        self.ready = false;
        self.picture += 1;
        let done = self.picture.saturating_sub(self.frames.len() as u64);
        for (_, gone) in self.trash.extract_if(.., |(p, _)| *p < done).collect::<Vec<_>>() {
            // SAFETY: the pictures that used it are done.
            unsafe { self.bury(ctx, gone) };
        }

        // What the program hands over, all in one buffer.
        let mut host: Vec<u8> = Vec::with_capacity(1 << 20);
        put(&mut host, scene.told.iter().copied());
        host.resize(TOLD, 0);
        let new: Vec<(u32, u64, u64)> = std::mem::take(&mut self.pending)
            .into_iter()
            .map(|(at, words)| (at, put(&mut host, bytes(&words)), words.len() as u64 * 4))
            .collect();
        let mut geometries: Vec<u32> = Vec::new();
        let mut matrices: Vec<f32> = vec![0.0; 16];
        let mut cloths: Vec<f32> = Vec::new();
        let mut jobs: Vec<[u32; 8]> = Vec::new();
        let mut bent = 0u32;
        // (Per thing: its model, its first geometry's number, where its bent vertices begin.)
        let mut things: Vec<(u32, u32, Option<u32>, usize)> = Vec::new();
        for m in self.models.values_mut() {
            m.used = 0;
        }
        for (k, i) in scene.instances.iter().enumerate() {
            let Some(m) = self.models.get(&i.mesh.0) else { continue };
            let first = (geometries.len() / 8) as u32;
            for (s, slot) in m.segments.iter().zip(&m.slots) {
                geometries.extend([
                    m.indices_at + s.indices.start,
                    m.uvs_at + s.vertices.start * 2,
                    *slot,
                    u32::from(i.who),
                ]);
                geometries.extend(s.colour.map(f32::to_bits));
            }
            let mut places = None;
            if m.posed {
                places = Some(bent);
                for (s, p) in m.segments.iter().zip(&i.posed) {
                    let bones = (matrices.len() / 16) as u32;
                    p.bones.iter().for_each(|b| matrices.extend(b));
                    let mut cloth = [u32::MAX, 0];
                    if let Some((at, matrix)) = p.cloth.as_ref().filter(|c| c.0.len() >= s.vertices.len()) {
                        cloth = [(cloths.len() / 3) as u32, (matrices.len() / 16) as u32];
                        matrices.extend(matrix);
                        cloths.extend(at.iter().flatten());
                    }
                    jobs.push([
                        m.words.start + s.vertices.start * 5,
                        (bent + s.vertices.start) * 3,
                        s.vertices.len() as u32,
                        bones,
                        u32::from(p.hidden || p.bones.is_empty()),
                        cloth[0],
                        cloth[1],
                        p.bones.len() as u32,
                    ]);
                }
                bent += m.vertices;
            }
            things.push((i.mesh.0, first, places, k));
        }
        // (The characters first: their own tree is over the first ones.)
        things.sort_by_key(|t| scene.instances[t.3].who != CHARACTER);
        let bodies = things.iter().filter(|t| scene.instances[t.3].who == CHARACTER).count() as u32;
        cloths.resize(cloths.len().max(4), 0.0);
        geometries.resize(geometries.len().max(8), 0);
        let numbers = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
        let geometries_at = put(&mut host, bytes(&geometries));
        let matrices_at = put(&mut host, numbers(&matrices));
        let cloths_at = put(&mut host, numbers(&cloths));
        host.resize(host.len().next_multiple_of(256), 0);
        let instances_at = host.len() as u64;
        host.resize(host.len() + things.len().max(1) * 64, 0);

        let size = host.len() as u64;
        if self.frames[frame].host.as_ref().is_none_or(|b| b.size < size) {
            if let Some(mut old) = self.frames[frame].host.take() {
                // SAFETY: this frame slot's last use is done.
                unsafe { old.destroy(ctx) };
            }
            self.frames[frame].host = Some(Buffer::new(
                ctx,
                size.next_power_of_two().max(1 << 20),
                U::STORAGE_BUFFER
                    | U::TRANSFER_SRC
                    | U::SHADER_DEVICE_ADDRESS
                    | U::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR,
                MemoryLocation::CpuToGpu,
            )?);
        }
        let need = u64::from(bent.max(1)) * 12;
        if self.bent.as_ref().is_none_or(|b| b.size < need) {
            let new = Buffer::new(
                ctx,
                need.next_power_of_two().max(1 << 20),
                U::STORAGE_BUFFER
                    | U::SHADER_DEVICE_ADDRESS
                    | U::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR,
                MemoryLocation::GpuOnly,
            )?;
            if let Some(old) = self.bent.replace(new) {
                self.trash.push((self.picture, Gone::Buffer(old)));
            }
        }
        let bent_address = address(ctx, self.bent.as_ref().context("no room for bent models")?);

        // The trees that are missing, or made anew.
        let fast = vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_BUILD;
        let kept = vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE;
        let below = vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL;
        let mut making = Vec::new();
        let mut addresses = Vec::with_capacity(things.len());
        for &(id, _, places, _) in &things {
            let m = &self.models[&id];
            let nth = if m.posed { m.used } else { 0 };
            let missing = m.trees.len() <= nth;
            if missing || m.posed {
                let at = match places {
                    Some(p) => bent_address + u64::from(p) * 12,
                    None => self.room_address + u64::from(m.words.start) * 4,
                };
                let (geometries, ranges) = self.triangles(m, at);
                let flags = if m.posed { fast } else { kept };
                let mut one =
                    Making { geometries, ranges, ty: below, flags, into: Default::default(), scratch: 0 };
                let sizes = m.sizes.unwrap_or_else(|| self.sizes_of(&one));
                let tree = if missing { Some(self.tree(ctx, below, sizes.0)?) } else { None };
                let m = self.models.get_mut(&id).context("a model")?;
                m.sizes = Some(sizes);
                m.trees.extend(tree);
                (one.into, one.scratch) = (m.trees[nth].handle, sizes.1);
                making.push(one);
            }
            let m = self.models.get_mut(&id).context("a model")?;
            m.used += 1;
            addresses.push(m.trees[nth].address);
        }
        for (k, (&(_, first, places, at), tree)) in things.iter().zip(&addresses).enumerate() {
            let i = &scene.instances[at];
            let w = match places {
                Some(_) => [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
                None => i.world,
            };
            let to = &mut host[instances_at as usize + k * 64..][..64];
            for (n, b) in to[..48].chunks_exact_mut(4).enumerate() {
                b.copy_from_slice(&w[n % 4 * 4 + n / 4].to_le_bytes());
            }
            to[48..52].copy_from_slice(&(first & 0xff_ffff | u32::from(i.who) << 24).to_le_bytes());
            let both = vk::GeometryInstanceFlagsKHR::TRIANGLE_FACING_CULL_DISABLE.as_raw();
            to[52..56].copy_from_slice(&(both << 24).to_le_bytes());
            to[56..64].copy_from_slice(&tree.to_le_bytes());
        }
        let own = self.frames[frame].host.as_mut().context("no host memory")?;
        own.mapped().context("the rays' numbers are not host-visible")?[..host.len()].copy_from_slice(&host);
        let (own, own_address) = (own.buffer, address(ctx, self.frames[frame].host.as_ref().unwrap()));

        // New models into the room, bodies bent, trees made, then the one over all.
        settle(ctx, cmd);
        for (to, from, size) in new {
            let region =
                [vk::BufferCopy::default().src_offset(from).dst_offset(u64::from(to) * 4).size(size)];
            // SAFETY: both ranges are inside their buffers.
            unsafe { ctx.device.cmd_copy_buffer(cmd, own, self.room.buffer, &region) };
        }
        settle(ctx, cmd);
        self.bend_bodies(ctx, cmd, frame, &jobs, own, (matrices_at, cloths_at - matrices_at))?;
        self.build(ctx, cmd, &making)?;
        let count = things.len() as u32;
        let instances = vk::AccelerationStructureGeometryInstancesDataKHR::default()
            .data(vk::DeviceOrHostAddressConstKHR { device_address: own_address + instances_at });
        let geometry = vk::AccelerationStructureGeometryKHR::default()
            .geometry_type(vk::GeometryTypeKHR::INSTANCES)
            .geometry(vk::AccelerationStructureGeometryDataKHR { instances });
        let over = vk::AccelerationStructureTypeKHR::TOP_LEVEL;
        let range = vk::AccelerationStructureBuildRangeInfoKHR::default();
        let mut making = Vec::new();
        let mut all = [vk::AccelerationStructureKHR::null(); 2];
        for (k, count) in [count, bodies].into_iter().enumerate() {
            let mut one = Making {
                geometries: vec![geometry],
                ranges: vec![range.primitive_count(count.max(self.all_room[k]).max(64))],
                ty: over,
                flags: fast,
                into: Default::default(),
                scratch: 0,
            };
            let sizes = self.sizes_of(&one);
            if self.all[k].is_none() || self.all_room[k] < count {
                self.all_room[k] = one.ranges[0].primitive_count;
                let new = self.tree(ctx, over, sizes.0)?;
                if let Some(old) = self.all[k].replace(new) {
                    self.trash.push((self.picture, Gone::Tree(old)));
                }
            }
            one.ranges = vec![range.primitive_count(count)];
            all[k] = self.all[k].as_ref().context("no tree")?.handle;
            (one.into, one.scratch) = (all[k], sizes.1);
            making.push(one);
        }
        self.build(ctx, cmd, &making)?;

        self.write_set(ctx, frame, own, all, (geometries_at, geometries.len() as u64 * 4), textures);
        self.ready = true;
        Ok(())
    }

    /// The frame's set 0: the tree, the numbers, the textures (those that changed since the slot's last picture).
    fn write_set(
        &mut self,
        ctx: &Context,
        frame: usize,
        own: vk::Buffer,
        all: [vk::AccelerationStructureKHR; 2],
        geometries: (u64, u64),
        textures: &dyn Fn(TextureHandle) -> Option<(vk::Image, vk::ImageView)>,
    ) {
        use vk::DescriptorType as T;
        let part = |buffer, offset, range| {
            [vk::DescriptorBufferInfo::default().buffer(buffer).offset(offset).range(range)]
        };
        let told = part(own, 0, TOLD as u64);
        let geometries = part(own, geometries.0, geometries.1);
        let room = part(self.room.buffer, 0, vk::WHOLE_SIZE);
        let sampler = [vk::DescriptorImageInfo::default().sampler(self.sampler)];
        let trees = |k: usize| {
            vk::WriteDescriptorSetAccelerationStructureKHR::default()
                .acceleration_structures(std::slice::from_ref(&all[k]))
        };
        let (mut tree, mut characters) = (trees(0), trees(1));
        let slot = &mut self.frames[frame];
        let set = slot.set;
        let write = |binding, ty| {
            vk::WriteDescriptorSet::default().dst_set(set).dst_binding(binding).descriptor_type(ty)
        };
        slot.views.resize(TEXTURES, vk::ImageView::null());
        let mut changed = Vec::new();
        for (k, t) in self.textures.iter().enumerate() {
            let Some((_, view)) = t.and_then(textures) else { continue };
            if slot.views[k] != view {
                slot.views[k] = view;
                changed.push((
                    k as u32,
                    [vk::DescriptorImageInfo::default()
                        .image_view(view)
                        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)],
                ));
            }
        }
        let mut writes = vec![
            write(0, T::ACCELERATION_STRUCTURE_KHR).descriptor_count(1).push_next(&mut tree),
            write(6, T::ACCELERATION_STRUCTURE_KHR).descriptor_count(1).push_next(&mut characters),
            write(1, T::STORAGE_BUFFER).buffer_info(&told),
            write(2, T::STORAGE_BUFFER).buffer_info(&geometries),
            write(3, T::STORAGE_BUFFER).buffer_info(&room),
            write(4, T::SAMPLER).image_info(&sampler),
        ];
        writes.extend(
            changed.iter().map(|(k, info)| write(5, T::SAMPLED_IMAGE).dst_array_element(*k).image_info(info)),
        );
        // SAFETY: the slot's last picture is done; everything named lives on.
        unsafe { ctx.device.update_descriptor_sets(&writes, &[]) };
    }

    #[allow(clippy::too_many_arguments)]
    fn bend_bodies(
        &mut self,
        ctx: &Context,
        cmd: vk::CommandBuffer,
        frame: usize,
        jobs: &[[u32; 8]],
        own: vk::Buffer,
        (matrices_at, matrices): (u64, u64),
    ) -> Result<()> {
        let set = self.bend_set(ctx, frame)?;
        let Some(bent) = self.bent.as_ref().filter(|_| !jobs.is_empty()) else { return Ok(()) };
        let device = &ctx.device;
        // (The matrices and the cloths' places lie one after the other: one part, the places' first word told by the length.)
        let info = |buffer, offset| {
            [vk::DescriptorBufferInfo::default().buffer(buffer).offset(offset).range(vk::WHOLE_SIZE)]
        };
        let infos = [info(self.room.buffer, 0), info(own, matrices_at), info(bent.buffer, 0)];
        let writes: Vec<_> = infos
            .iter()
            .enumerate()
            .map(|(k, i)| {
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(k as u32)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(i)
            })
            .collect();
        let compute = vk::PipelineBindPoint::COMPUTE;
        // SAFETY: the set is not in use; its buffers live on; recording outside of a rendering.
        unsafe {
            device.update_descriptor_sets(&writes, &[]);
            device.cmd_bind_pipeline(cmd, compute, self.bend);
            device.cmd_bind_descriptor_sets(cmd, compute, self.bend_layout, 0, &[set], &[]);
            for job in jobs {
                let mut job = *job;
                if job[5] != u32::MAX {
                    job[5] = (matrices / 4) as u32 + job[5] * 3;
                }
                let told: Vec<u8> = bytes(&job).collect();
                device.cmd_push_constants(cmd, self.bend_layout, vk::ShaderStageFlags::COMPUTE, 0, &told);
                device.cmd_dispatch(cmd, job[2].div_ceil(64), 1, 1);
            }
        }
        settle(ctx, cmd);
        Ok(())
    }

    /// The set the bending reads through, one for each frame slot.
    fn bend_set(&mut self, ctx: &Context, frame: usize) -> Result<vk::DescriptorSet> {
        while self.bend_sets.len() <= frame {
            let layouts = [self.layouts[2]];
            let info =
                vk::DescriptorSetAllocateInfo::default().descriptor_pool(self.pool).set_layouts(&layouts);
            // SAFETY: the pool has room for one a slot.
            let set = unsafe { ctx.device.allocate_descriptor_sets(&info) }?;
            self.bend_sets.extend(set);
        }
        Ok(self.bend_sets[frame])
    }

    /// Record a pass over `extent` points, from pictures left to be sampled into others in the general layout; its set of
    /// pictures comes from `pool`, which is the frame's.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &self,
        ctx: &Context,
        cmd: vk::CommandBuffer,
        frame: usize,
        pool: vk::DescriptorPool,
        pass: RayPass,
        round: [f32; 4],
        reads: &[vk::ImageView],
        writes: &[vk::ImageView],
        extent: vk::Extent2D,
    ) -> Result<()> {
        if !self.ready {
            return Ok(());
        }
        let device = &ctx.device;
        let layouts = [self.layouts[1]];
        let info = vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&layouts);
        // SAFETY: the pool is this frame's.
        let set = unsafe { device.allocate_descriptor_sets(&info) }?.pop().context("no descriptor set")?;
        // (A place the shader does not use is given the first.)
        let of = |views: &[vk::ImageView], i: usize, layout| -> Result<[vk::DescriptorImageInfo; 1]> {
            let view = views.get(i).or(views.first()).copied().context("a pass without pictures")?;
            Ok([vk::DescriptorImageInfo::default().image_view(view).image_layout(layout)])
        };
        let mut infos = Vec::new();
        for i in 0..READS {
            infos.push((
                of(reads, i, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)?,
                vk::DescriptorType::SAMPLED_IMAGE,
            ));
        }
        for i in 0..WRITES {
            infos.push((of(writes, i, vk::ImageLayout::GENERAL)?, vk::DescriptorType::STORAGE_IMAGE));
        }
        let writes: Vec<_> = infos
            .iter()
            .enumerate()
            .map(|(k, (info, ty))| {
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(k as u32)
                    .descriptor_type(*ty)
                    .image_info(info)
            })
            .collect();
        let pipeline = PASSES.iter().position(|(p, _)| *p == pass).map(|i| self.passes[i]);
        let told: Vec<u8> = round.iter().flat_map(|v| v.to_le_bytes()).collect();
        let compute = vk::PipelineBindPoint::COMPUTE;
        let sets = [self.frames[frame].set, set];
        // SAFETY: the sets are complete, what they name lives on; recording outside of a rendering.
        unsafe {
            device.update_descriptor_sets(&writes, &[]);
            device.cmd_bind_pipeline(cmd, compute, pipeline.context("no such pass")?);
            device.cmd_bind_descriptor_sets(cmd, compute, self.layout, 0, &sets, &[]);
            device.cmd_push_constants(cmd, self.layout, vk::ShaderStageFlags::COMPUTE, 0, &told);
            device.cmd_dispatch(cmd, extent.width.div_ceil(8), extent.height.div_ceil(8), 1);
        }
        Ok(())
    }

    /// # Safety
    /// The card no longer uses it.
    unsafe fn bury(&self, ctx: &Context, gone: Gone) {
        // SAFETY: by the caller.
        unsafe {
            match gone {
                Gone::Tree(mut t) => {
                    self.api.destroy_acceleration_structure(t.handle, None);
                    t.memory.destroy(ctx);
                }
                Gone::Buffer(mut b) => b.destroy(ctx),
            }
        }
    }

    /// # Safety
    /// The device is idle.
    pub unsafe fn destroy(&mut self, ctx: &Context) {
        let mut gone: Vec<Gone> = std::mem::take(&mut self.trash).into_iter().map(|t| t.1).collect();
        gone.extend(self.models.drain().flat_map(|(_, m)| m.trees).map(Gone::Tree));
        gone.extend(self.all.iter_mut().filter_map(Option::take).map(Gone::Tree));
        gone.extend([self.bent.take(), self.scratch.take()].into_iter().flatten().map(Gone::Buffer));
        gone.extend(self.frames.iter_mut().filter_map(|f| f.host.take()).map(Gone::Buffer));
        let device = &ctx.device;
        // SAFETY: by the caller; null handles are ignored.
        unsafe {
            for g in gone {
                self.bury(ctx, g);
            }
            self.room.destroy(ctx);
            for p in self.passes.into_iter().chain([self.bend]) {
                device.destroy_pipeline(p, None);
            }
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_pipeline_layout(self.bend_layout, None);
            for l in self.layouts {
                device.destroy_descriptor_set_layout(l, None);
            }
            device.destroy_descriptor_pool(self.pool, None);
            device.destroy_sampler(self.sampler, None);
        }
    }
}
