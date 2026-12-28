//! How much light reaches each point of the scene, from its depth and normals: the ambient occlusion that is Aerugo's own,
//! and the shadows characters throw where they touch things (`shaders/occlude.comp`, `shaders/soften.comp`).

use anyhow::{Context as _, Result};
use ash::vk;

use crate::context::Context;

static OCCLUDE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/occlude.comp.spv"));
static SOFTEN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/soften.comp.spv"));

const KINDS: [vk::DescriptorType; 4] = [
    vk::DescriptorType::SAMPLED_IMAGE,
    vk::DescriptorType::SAMPLED_IMAGE,
    vk::DescriptorType::SAMPLER,
    vk::DescriptorType::STORAGE_IMAGE,
];

/// What the shader is told, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[repr(C)]
pub struct OccludeScene {
    /// The projection: x and y scale, x and y shift.
    pub lens: [f32; 4],
    /// Near and far plane, and the depths between which all of it fades out.
    pub range: [f32; 4],
    /// Directions to the light in the camera's space and how dark its shadow is: on characters, on the scenery.
    pub on_characters: [f32; 4],
    pub on_scenery: [f32; 4],
    /// How far the occlusion reaches, how strong it is, how far a shadow reaches; 1: the normals shown (to look at them).
    pub reach: [f32; 4],
}

impl OccludeScene {
    fn bytes(&self) -> Vec<u8> {
        [self.lens, self.range, self.on_characters, self.on_scenery, self.reach]
            .iter()
            .flatten()
            .flat_map(|f| f.to_le_bytes())
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pass {
    Occlude,
    Soften,
}

#[derive(Debug, Default)]
pub(crate) struct Occluder {
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    sampler: vk::Sampler,
    occlude: vk::Pipeline,
    soften: vk::Pipeline,
}

impl Occluder {
    pub fn new(ctx: &Context) -> Result<Occluder> {
        let mut o = Occluder::default();
        if let Err(e) = o.make(ctx) {
            // SAFETY: nothing was submitted with it.
            unsafe { o.destroy(ctx) };
            return Err(e);
        }
        Ok(o)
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
        let told = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .size(std::mem::size_of::<OccludeScene>() as u32)];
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
            self.sampler = device.create_sampler(&vk::SamplerCreateInfo::default(), None)?;
        }
        self.occlude = crate::enlarge::pipeline(device, self.layout, OCCLUDE)?;
        self.soften = crate::enlarge::pipeline(device, self.layout, SOFTEN)?;
        Ok(())
    }

    /// Record a pass from two pictures (left to be sampled) into another (in the general layout) of the size `extent`; its
    /// descriptors are taken from `pool`, which is the frame's.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &self,
        ctx: &Context,
        cmd: vk::CommandBuffer,
        pool: vk::DescriptorPool,
        pass: Pass,
        scene: &OccludeScene,
        (from, normal, to): (vk::ImageView, vk::ImageView, vk::ImageView),
        extent: vk::Extent2D,
    ) -> Result<()> {
        let device = &ctx.device;
        let layouts = [self.set_layout];
        let info = vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&layouts);
        // SAFETY: the pool is this frame's.
        let set = unsafe { device.allocate_descriptor_sets(&info) }?.pop().context("no descriptor set")?;
        let read = |view| {
            [vk::DescriptorImageInfo::default()
                .image_view(view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)]
        };
        let (from, normal) = (read(from), read(normal));
        let sampler = [vk::DescriptorImageInfo::default().sampler(self.sampler)];
        let to = [vk::DescriptorImageInfo::default().image_view(to).image_layout(vk::ImageLayout::GENERAL)];
        let writes: Vec<_> = (0..)
            .zip(KINDS)
            .zip([&from, &normal, &sampler, &to])
            .map(|((i, k), info)| {
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(i)
                    .descriptor_type(k)
                    .image_info(info)
            })
            .collect();
        let pipeline = if pass == Pass::Occlude { self.occlude } else { self.soften };
        // SAFETY: the set is new, its views and sampler are alive; recording outside rendering.
        unsafe {
            device.update_descriptor_sets(&writes, &[]);
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, pipeline);
            device.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::COMPUTE, self.layout, 0, &[set], &[]);
            device.cmd_push_constants(cmd, self.layout, vk::ShaderStageFlags::COMPUTE, 0, &scene.bytes());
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
            device.destroy_pipeline(self.occlude, None);
            device.destroy_pipeline(self.soften, None);
            device.destroy_sampler(self.sampler, None);
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
        }
    }
}
