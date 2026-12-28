//! Aerugo's own steps on a finished or half finished picture, each a compute shader that reads some targets and writes one
//! of half floats: the ambient occlusion with the contact shadows, its softening, and the water's reflections.

use anyhow::{Context as _, Result};
use ash::vk;

use crate::context::Context;

/// The most targets one reads, and what it is told at most (bytes).
pub const READS: usize = 6;
const TOLD: u32 = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// Reads the depth and the normals.
    Occlude,
    /// Reads what [`Filter::Occlude`] made and the normals.
    Soften,
    /// Reads that, the normals and the depth: from half the size to the whole.
    Spread,
    /// Reads the scene's depth, the water's, the water's mask, and the picture without the water and with it.
    Reflect,
    /// Reads the depth, the normals and a shadow picture; adds to what is there.
    Cast,
}

const ALL: [(Filter, &[u8]); 5] = [
    (Filter::Occlude, include_bytes!(concat!(env!("OUT_DIR"), "/occlude.comp.spv"))),
    (Filter::Soften, include_bytes!(concat!(env!("OUT_DIR"), "/soften.comp.spv"))),
    (Filter::Spread, include_bytes!(concat!(env!("OUT_DIR"), "/spread.comp.spv"))),
    (Filter::Reflect, include_bytes!(concat!(env!("OUT_DIR"), "/reflect.comp.spv"))),
    (Filter::Cast, include_bytes!(concat!(env!("OUT_DIR"), "/cast.comp.spv"))),
];

/// Numbers as a shader is told them.
pub fn told(numbers: &[[f32; 4]]) -> Vec<u8> {
    numbers.iter().flatten().flat_map(|f| f.to_le_bytes()).collect()
}

#[derive(Debug, Default)]
pub(crate) struct Filters {
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    sampler: vk::Sampler,
    pipelines: [vk::Pipeline; ALL.len()],
}

impl Filters {
    pub fn new(ctx: &Context) -> Result<Filters> {
        let mut f = Filters::default();
        if let Err(e) = f.make(ctx) {
            // SAFETY: nothing was submitted with it.
            unsafe { f.destroy(ctx) };
            return Err(e);
        }
        Ok(f)
    }

    fn make(&mut self, ctx: &Context) -> Result<()> {
        let device = &ctx.device;
        let binding = |i: usize, kind| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(i as u32)
                .descriptor_type(kind)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
        };
        let mut bindings: Vec<_> =
            (0..READS).map(|i| binding(i, vk::DescriptorType::SAMPLED_IMAGE)).collect();
        bindings.push(binding(READS, vk::DescriptorType::SAMPLER));
        bindings.push(binding(READS + 1, vk::DescriptorType::STORAGE_IMAGE));
        let told = [vk::PushConstantRange::default().stage_flags(vk::ShaderStageFlags::COMPUTE).size(TOLD)];
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let sampler = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(edge)
            .address_mode_v(edge)
            .address_mode_w(edge);
        // SAFETY: valid device and create infos; what was made is destroyed in `destroy`.
        unsafe {
            self.set_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )?;
            self.layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&[self.set_layout])
                    .push_constant_ranges(&told),
                None,
            )?;
            self.sampler = device.create_sampler(&sampler, None)?;
        }
        for (to, (_, code)) in self.pipelines.iter_mut().zip(ALL) {
            *to = crate::enlarge::pipeline(device, self.layout, code)?;
        }
        Ok(())
    }

    /// Record one from some pictures (left to be sampled) into another (in the general layout), of which `extent` pixels are
    /// looked at; its descriptors are taken from `pool`, which is the frame's.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &self,
        ctx: &Context,
        cmd: vk::CommandBuffer,
        pool: vk::DescriptorPool,
        filter: Filter,
        told: &[u8],
        reads: &[vk::ImageView],
        to: vk::ImageView,
        extent: vk::Extent2D,
    ) -> Result<()> {
        let device = &ctx.device;
        let layouts = [self.set_layout];
        let info = vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&layouts);
        // SAFETY: the pool is this frame's.
        let set = unsafe { device.allocate_descriptor_sets(&info) }?.pop().context("no descriptor set")?;
        let first = *reads.first().context("a filter reads something")?;
        // (A place the shader does not read is given the first picture.)
        let views: [vk::ImageView; READS] = std::array::from_fn(|i| reads.get(i).copied().unwrap_or(first));
        let read = views.map(|view| {
            [vk::DescriptorImageInfo::default()
                .image_view(view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)]
        });
        let sampler = [vk::DescriptorImageInfo::default().sampler(self.sampler)];
        let to = [vk::DescriptorImageInfo::default().image_view(to).image_layout(vk::ImageLayout::GENERAL)];
        let write = |i: usize, kind| {
            vk::WriteDescriptorSet::default().dst_set(set).dst_binding(i as u32).descriptor_type(kind)
        };
        let mut writes: Vec<_> = read
            .iter()
            .enumerate()
            .map(|(i, info)| write(i, vk::DescriptorType::SAMPLED_IMAGE).image_info(info))
            .collect();
        writes.push(write(READS, vk::DescriptorType::SAMPLER).image_info(&sampler));
        writes.push(write(READS + 1, vk::DescriptorType::STORAGE_IMAGE).image_info(&to));
        let pipeline = ALL.iter().position(|(f, _)| *f == filter).map(|i| self.pipelines[i]);
        let compute = vk::PipelineBindPoint::COMPUTE;
        // SAFETY: the set is new, its views and sampler are alive; recording outside rendering.
        unsafe {
            device.update_descriptor_sets(&writes, &[]);
            device.cmd_bind_pipeline(cmd, compute, pipeline.context("no such filter")?);
            device.cmd_bind_descriptor_sets(cmd, compute, self.layout, 0, &[set], &[]);
            if !told.is_empty() {
                device.cmd_push_constants(cmd, self.layout, vk::ShaderStageFlags::COMPUTE, 0, told);
            }
            device.cmd_dispatch(cmd, extent.width.div_ceil(8), extent.height.div_ceil(8), 1);
        }
        Ok(())
    }

    /// # Safety
    /// The GPU must no longer use it.
    pub unsafe fn destroy(&mut self, ctx: &Context) {
        let device = &ctx.device;
        // SAFETY: by the caller; null handles are ignored.
        unsafe {
            for p in self.pipelines {
                device.destroy_pipeline(p, None);
            }
            device.destroy_sampler(self.sampler, None);
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
        }
    }
}
