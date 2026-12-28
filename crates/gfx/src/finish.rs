//! The last step of a picture kept with 16 bits a colour: dithered to the window's 10 or 8 and decoded for the interface's
//! renderer (`shaders/finish.comp`). Aerugo's own: the remaster works in 8 bits throughout, and its dark fades show bands.

use anyhow::{Context as _, Result};
use ash::vk;

use crate::context::Context;
use crate::scene::Target;

static FINISH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/finish.comp.spv"));

/// The format of the picture as it is drawn, and of the one the interface samples.
pub const PICTURE_FORMAT: vk::Format = vk::Format::R16G16B16A16_UNORM;
const SHOWN_FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;

/// The pass for one viewport: the picture it makes, and what it is made with.
#[derive(Debug)]
pub(crate) struct Finish {
    pub shown: Target,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    sampler: vk::Sampler,
    pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
}

impl Finish {
    /// The pass from the picture `from`, of the size `extent`.
    pub fn new(ctx: &Context, from: vk::ImageView, extent: vk::Extent2D) -> Result<Finish> {
        let usage =
            vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_SRC;
        let colour = vk::ImageAspectFlags::COLOR;
        let one = vk::SampleCountFlags::TYPE_1;
        let shown = Target::new(ctx, SHOWN_FORMAT, extent, usage, colour, None, one)?;
        let mut f = Finish {
            shown,
            set_layout: vk::DescriptorSetLayout::null(),
            layout: vk::PipelineLayout::null(),
            pipeline: vk::Pipeline::null(),
            sampler: vk::Sampler::null(),
            pool: vk::DescriptorPool::null(),
            set: vk::DescriptorSet::null(),
        };
        if let Err(e) = f.make(ctx, from) {
            // SAFETY: nothing was submitted with it.
            unsafe { f.destroy(ctx) };
            return Err(e);
        }
        Ok(f)
    }

    fn make(&mut self, ctx: &Context, from: vk::ImageView) -> Result<()> {
        let device = &ctx.device;
        let kinds = [
            vk::DescriptorType::SAMPLED_IMAGE,
            vk::DescriptorType::SAMPLER,
            vk::DescriptorType::STORAGE_IMAGE,
        ];
        let bindings: Vec<_> = (0..)
            .zip(kinds)
            .map(|(i, k)| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(i)
                    .descriptor_type(k)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
            })
            .collect();
        let sizes = kinds.map(|k| vk::DescriptorPoolSize::default().ty(k).descriptor_count(1));
        let steps =
            [vk::PushConstantRange::default().stage_flags(vk::ShaderStageFlags::COMPUTE).offset(0).size(12)];
        // SAFETY: valid device and create infos; what was made is destroyed in `destroy`.
        unsafe {
            self.set_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )?;
            let layouts = [self.set_layout];
            self.layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts).push_constant_ranges(&steps),
                None,
            )?;
            self.sampler = device.create_sampler(&vk::SamplerCreateInfo::default(), None)?;
            let info = vk::DescriptorPoolCreateInfo::default().max_sets(1).pool_sizes(&sizes);
            self.pool = device.create_descriptor_pool(&info, None)?;
            let info =
                vk::DescriptorSetAllocateInfo::default().descriptor_pool(self.pool).set_layouts(&layouts);
            self.set = device.allocate_descriptor_sets(&info)?.pop().context("no descriptor set")?;
        }
        self.pipeline = crate::enlarge::pipeline(device, self.layout, FINISH)?;
        let from = [vk::DescriptorImageInfo::default()
            .image_view(from)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let sampler = [vk::DescriptorImageInfo::default().sampler(self.sampler)];
        let to = [vk::DescriptorImageInfo::default()
            .image_view(self.shown.view)
            .image_layout(vk::ImageLayout::GENERAL)];
        let infos = [&from, &sampler, &to];
        let writes: Vec<_> = (0..)
            .zip(kinds)
            .zip(infos)
            .map(|((i, k), info)| {
                vk::WriteDescriptorSet::default()
                    .dst_set(self.set)
                    .dst_binding(i)
                    .descriptor_type(k)
                    .image_info(info)
            })
            .collect();
        // SAFETY: the set is new, its views and sampler are alive.
        unsafe { device.update_descriptor_sets(&writes, &[]) };
        Ok(())
    }

    /// The picture (`from`, left to be sampled by fragment shaders) finished for a window of `steps` steps a colour;
    /// `fill`: the columns of the 16:9 frame whose sides take its picture (a full-screen menu).
    pub fn record(
        &self,
        ctx: &Context,
        cmd: vk::CommandBuffer,
        from: vk::Image,
        extent: vk::Extent2D,
        steps: f32,
        fill: Option<(i32, i32)>,
    ) {
        use vk::{AccessFlags2 as A, ImageLayout as L, PipelineStageFlags2 as S};
        let device = &ctx.device;
        let read = L::SHADER_READ_ONLY_OPTIMAL;
        // SAFETY: recording outside rendering; the images, the set and the pipeline are alive.
        unsafe {
            crate::renderer::image_barrier(
                device,
                cmd,
                from,
                (read, S::ALL_COMMANDS, A::MEMORY_WRITE),
                (read, S::COMPUTE_SHADER, A::SHADER_SAMPLED_READ),
            );
            crate::renderer::image_barrier(
                device,
                cmd,
                self.shown.image,
                (L::UNDEFINED, S::FRAGMENT_SHADER, A::NONE),
                (L::GENERAL, S::COMPUTE_SHADER, A::SHADER_STORAGE_WRITE),
            );
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.pipeline);
            let sets = [self.set];
            device.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::COMPUTE, self.layout, 0, &sets, &[]);
            let stage = vk::ShaderStageFlags::COMPUTE;
            let (from_x, to_x) = fill.unwrap_or((0, 0));
            let mut push = steps.to_le_bytes().to_vec();
            push.extend(from_x.to_le_bytes());
            push.extend(to_x.to_le_bytes());
            device.cmd_push_constants(cmd, self.layout, stage, 0, &push);
            device.cmd_dispatch(cmd, extent.width.div_ceil(8), extent.height.div_ceil(8), 1);
            crate::renderer::image_barrier(
                device,
                cmd,
                self.shown.image,
                (L::GENERAL, S::COMPUTE_SHADER, A::SHADER_STORAGE_WRITE),
                (read, S::FRAGMENT_SHADER, A::SHADER_SAMPLED_READ),
            );
        }
    }

    /// # Safety
    /// The GPU must no longer use it.
    pub unsafe fn destroy(&mut self, ctx: &Context) {
        let device = &ctx.device;
        // SAFETY: by the caller; null handles are ignored.
        unsafe {
            device.destroy_pipeline(self.pipeline, None);
            device.destroy_descriptor_pool(self.pool, None);
            device.destroy_sampler(self.sampler, None);
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
            self.shown.destroy(ctx);
        }
    }
}

/// A picture's 16-bit pixels as 8-bit ones, dithered as the shader does it.
pub(crate) fn to_8_bits(pixels: &[u8], width: u32) -> Vec<u8> {
    let noise = |x: f32, y: f32| (52.982_918 * (x * 0.067_110_56 + y * 0.005_837_15).fract()).fract();
    let mut out = Vec::with_capacity(pixels.len() / 2);
    for (i, p) in pixels.chunks_exact(8).enumerate() {
        let (x, y) = ((i as u32 % width) as f32, (i as u32 / width) as f32);
        let n = [noise(x, y), noise(x + 47.0, y + 17.0), noise(x + 13.0, y + 71.0), 0.5];
        for c in 0..4 {
            let v = f32::from(u16::from_le_bytes([p[2 * c], p[2 * c + 1]])) / 257.0;
            out.push((v + (n[c] - 0.5) * 0.98).round().clamp(0.0, 255.0) as u8);
        }
    }
    out
}

/// The finished picture (half floats, decoded) as 8-bit RGBA, encoded again.
pub(crate) fn shown_to_8_bits(pixels: &[u8]) -> Vec<u8> {
    let half = |h: u16| {
        let (sign, exp, man) = (h >> 15, i32::from(h >> 10 & 0x1f), f32::from(h & 0x3ff));
        let v = match exp {
            0 => man * 2f32.powi(-24),
            31 => f32::INFINITY,
            e => (1.0 + man / 1024.0) * 2f32.powi(e - 15),
        };
        if sign == 1 { -v } else { v }
    };
    let encoded = |v: f32| match v {
        v if v <= 0.003_130_8 => v * 12.92,
        v => 1.055 * v.powf(1.0 / 2.4) - 0.055,
    };
    pixels
        .chunks_exact(2)
        .enumerate()
        .map(|(i, b)| {
            let v = half(u16::from_le_bytes([b[0], b[1]])).clamp(0.0, 1.0);
            let v = if i % 4 == 3 { v } else { encoded(v) };
            (v * 255.0).round() as u8
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::to_8_bits;

    #[test]
    fn a_colour_of_8_bits_stays_and_one_between_is_spread() {
        let picture = |v: u16| v.to_le_bytes().repeat(4 * 64 * 64);
        assert!(to_8_bits(&picture(257 * 13), 64).iter().all(|&b| b == 13));
        // A quarter of the way from 13 to 14: as many of each as that.
        let out = to_8_bits(&picture(257 * 13 + 64), 64);
        let up = out.chunks_exact(4).filter(|p| p[0] == 14).count() as f32 / (64.0 * 64.0);
        assert!((up - 0.25).abs() < 0.04, "{up}");
    }
}
