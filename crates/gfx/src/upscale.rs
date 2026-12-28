//! A smaller 3D picture made as large as the window with its edges kept, then sharpened a little (`shaders/upscale.comp`,
//! `shaders/crispen.comp`). Aerugo's own, for a 3D resolution below the window's.

use anyhow::{Context as _, Result};
use ash::vk;

use crate::context::Context;

static UPSCALE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/upscale.comp.spv"));
static CRISPEN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/crispen.comp.spv"));

const KINDS: [vk::DescriptorType; 3] =
    [vk::DescriptorType::SAMPLED_IMAGE, vk::DescriptorType::SAMPLER, vk::DescriptorType::STORAGE_IMAGE];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pass {
    Upscale,
    Crispen,
}

#[derive(Debug, Default)]
pub(crate) struct Upscaler {
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    sampler: vk::Sampler,
    upscale: vk::Pipeline,
    crispen: vk::Pipeline,
}

impl Upscaler {
    pub fn new(ctx: &Context) -> Result<Upscaler> {
        let mut u = Upscaler::default();
        if let Err(e) = u.make(ctx) {
            // SAFETY: nothing was submitted with it.
            unsafe { u.destroy(ctx) };
            return Err(e);
        }
        Ok(u)
    }

    fn make(&mut self, ctx: &Context) -> Result<()> {
        let device = &ctx.device;
        let bindings: Vec<_> = (0..)
            .zip(KINDS)
            .map(|(i, k)| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(i)
                    .descriptor_type(k)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
            })
            .collect();
        // SAFETY: valid device and create infos; what was made is destroyed in `destroy`.
        unsafe {
            self.set_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )?;
            self.layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&[self.set_layout]),
                None,
            )?;
            self.sampler = device.create_sampler(&vk::SamplerCreateInfo::default(), None)?;
        }
        self.upscale = crate::enlarge::pipeline(device, self.layout, UPSCALE)?;
        self.crispen = crate::enlarge::pipeline(device, self.layout, CRISPEN)?;
        Ok(())
    }

    /// Record a pass from one picture (left to be sampled) into another (in the general layout) of the size `extent`; its
    /// descriptors are taken from `pool`, which is the frame's.
    pub fn record(
        &self,
        ctx: &Context,
        cmd: vk::CommandBuffer,
        pool: vk::DescriptorPool,
        pass: Pass,
        (from, to): (vk::ImageView, vk::ImageView),
        extent: vk::Extent2D,
    ) -> Result<()> {
        let device = &ctx.device;
        let layouts = [self.set_layout];
        let info = vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&layouts);
        // SAFETY: the pool is this frame's.
        let set = unsafe { device.allocate_descriptor_sets(&info) }?.pop().context("no descriptor set")?;
        let from = [vk::DescriptorImageInfo::default()
            .image_view(from)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let sampler = [vk::DescriptorImageInfo::default().sampler(self.sampler)];
        let to = [vk::DescriptorImageInfo::default().image_view(to).image_layout(vk::ImageLayout::GENERAL)];
        let writes: Vec<_> = (0..)
            .zip(KINDS)
            .zip([&from, &sampler, &to])
            .map(|((i, k), info)| {
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(i)
                    .descriptor_type(k)
                    .image_info(info)
            })
            .collect();
        let pipeline = if pass == Pass::Upscale { self.upscale } else { self.crispen };
        // SAFETY: the set is new, its views and sampler are alive; recording outside rendering.
        unsafe {
            device.update_descriptor_sets(&writes, &[]);
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, pipeline);
            device.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::COMPUTE, self.layout, 0, &[set], &[]);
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
            device.destroy_pipeline(self.upscale, None);
            device.destroy_pipeline(self.crispen, None);
            device.destroy_sampler(self.sampler, None);
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
        }
    }
}
