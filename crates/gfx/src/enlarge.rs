//! Textures enlarged as they are loaded: new levels on top of a texture's own, each twice the size of the one under it
//! and made from it by a compute shader that follows the edges (`shaders/enlarge.comp`). The texture's own levels stay
//! as they are beneath, so what is drawn small is as it was; only what is drawn larger than its texels changes.

use anyhow::{Context as _, Result};
use ash::vk;

use crate::context::Context;
use crate::texture::{TexFormat, Texture};

static ENLARGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/enlarge.comp.spv"));
static SAME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/same.comp.spv"));

/// The largest side a texture is enlarged to, and the smallest one that is enlarged (a few texels hold a ramp or a
/// table more often than a picture).
const LARGEST: u32 = 4096;
const SMALLEST: u32 = 32;

/// How many times a texture is doubled when `asked` is the setting's number.
pub fn doublings(asked: u32, format: TexFormat, size: (u32, u32), layers: u32) -> u32 {
    let (low, high) = (size.0.min(size.1), size.0.max(size.1));
    if layers != 1 || format == TexFormat::R8 || low < SMALLEST {
        return 0;
    }
    (0..=asked).rev().find(|&n| high << n <= LARGEST).unwrap_or(0)
}

/// What an enlargement used, kept until its commands have run.
#[derive(Debug)]
pub(crate) struct Used {
    pool: vk::DescriptorPool,
    views: Vec<vk::ImageView>,
    source: Texture,
}

impl Used {
    /// # Safety
    /// The commands that use them have run.
    pub(crate) unsafe fn destroy(mut self, ctx: &Context) {
        // SAFETY: by the caller.
        unsafe {
            ctx.device.destroy_descriptor_pool(self.pool, None);
            for v in self.views {
                ctx.device.destroy_image_view(v, None);
            }
            self.source.destroy(ctx);
        }
    }
}

#[derive(Debug)]
pub struct Enlarger {
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    sampler: vk::Sampler,
    enlarge: vk::Pipeline,
    same: vk::Pipeline,
}

impl Enlarger {
    pub fn new(ctx: &Context) -> Result<Enlarger> {
        let device = &ctx.device;
        let mut e = Enlarger {
            set_layout: vk::DescriptorSetLayout::null(),
            layout: vk::PipelineLayout::null(),
            sampler: vk::Sampler::null(),
            enlarge: vk::Pipeline::null(),
            same: vk::Pipeline::null(),
        };
        let made = (|| -> Result<()> {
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
            // SAFETY: valid device and create infos, here and below; what was made is destroyed in `destroy`.
            unsafe {
                e.set_layout = device.create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                    None,
                )?;
                e.layout = device.create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default().set_layouts(&[e.set_layout]),
                    None,
                )?;
                e.sampler = device.create_sampler(&vk::SamplerCreateInfo::default(), None)?;
            }
            e.enlarge = pipeline(device, e.layout, ENLARGE)?;
            e.same = pipeline(device, e.layout, SAME)?;
            Ok(())
        })();
        if let Err(error) = made {
            // SAFETY: nothing was submitted with them.
            unsafe { e.destroy(ctx) };
            return Err(error);
        }
        Ok(e)
    }

    /// `source` with `n` larger levels on top of its own, as 8-bit RGBA. With uploads being gathered the work goes
    /// after the source's own copy, in their submission; else it is waited for here.
    pub fn enlarged(&self, ctx: &Context, source: Texture, n: u32, name: &str) -> Result<Texture> {
        let device = &ctx.device;
        let levels = source.levels + n;
        let (w, h) = (source.width << n, source.height << n);
        let mut out = match Texture::empty(ctx, (w, h), levels, name) {
            Ok(t) => t,
            Err(e) => {
                ctx.after_uploads(source);
                return Err(e);
            }
        };
        let mut used = Used { pool: vk::DescriptorPool::null(), views: Vec::new(), source };
        let prepared = (|| -> Result<Vec<(vk::Pipeline, vk::DescriptorSet, (u32, u32), u32)>> {
            let sizes = [
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(levels),
                vk::DescriptorPoolSize::default().ty(vk::DescriptorType::SAMPLER).descriptor_count(levels),
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::STORAGE_IMAGE)
                    .descriptor_count(levels),
            ];
            let info = vk::DescriptorPoolCreateInfo::default().max_sets(levels).pool_sizes(&sizes);
            // SAFETY: valid device and create info.
            used.pool = unsafe { device.create_descriptor_pool(&info, None) }?;
            let layouts = vec![self.set_layout; levels as usize];
            let info =
                vk::DescriptorSetAllocateInfo::default().descriptor_pool(used.pool).set_layouts(&layouts);
            // SAFETY: the pool holds that many sets.
            let sets = unsafe { device.allocate_descriptor_sets(&info) }?;
            for level in 0..levels {
                used.views.push(out.create_view(ctx, Some(0), Some(level))?);
            }
            let own = used.views.clone();
            // The source's own levels as they are; then each larger one from the one under it.
            let mut steps = Vec::new();
            for (k, level) in (n..levels).chain((0..n).rev()).enumerate() {
                let (pipeline, from, from_layout) = if level >= n {
                    let v = used.source.create_view(ctx, Some(0), Some(level - n))?;
                    used.views.push(v);
                    (self.same, v, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                } else {
                    (self.enlarge, own[level as usize + 1], vk::ImageLayout::GENERAL)
                };
                let set = sets[k];
                let from = [vk::DescriptorImageInfo::default().image_view(from).image_layout(from_layout)];
                let sampler = [vk::DescriptorImageInfo::default().sampler(self.sampler)];
                let to = [vk::DescriptorImageInfo::default()
                    .image_view(own[level as usize])
                    .image_layout(vk::ImageLayout::GENERAL)];
                let write = |binding, kind, info| {
                    vk::WriteDescriptorSet::default()
                        .dst_set(set)
                        .dst_binding(binding)
                        .descriptor_type(kind)
                        .image_info(info)
                };
                let writes = [
                    write(0, vk::DescriptorType::SAMPLED_IMAGE, &from[..]),
                    write(1, vk::DescriptorType::SAMPLER, &sampler[..]),
                    write(2, vk::DescriptorType::STORAGE_IMAGE, &to[..]),
                ];
                // SAFETY: the set is not in use.
                unsafe { device.update_descriptor_sets(&writes, &[]) };
                steps.push((pipeline, set, ((w >> level).max(1), (h >> level).max(1)), level));
            }
            Ok(steps)
        })();
        let steps = match prepared {
            Ok(s) => s,
            Err(e) => {
                // SAFETY: nothing was recorded with them; the source's own copy may still wait to run.
                unsafe { out.destroy(ctx) };
                ctx.after_uploads_used(used);
                return Err(e);
            }
        };
        let images = (used.source.image, used.source.levels, out.image);
        let record = |cmd: vk::CommandBuffer| self.record(device, cmd, images, levels, &steps);
        if ctx.record_in_uploads(record) {
            ctx.after_uploads_used(used);
            let texels = steps.iter().map(|&(_, _, (w, h), _)| u64::from(w) * u64::from(h)).sum();
            if let Err(e) = ctx.made_in_uploads(texels) {
                ctx.after_uploads(out);
                return Err(e);
            }
            return Ok(out);
        }
        let run = crate::scene::one_time_submit(ctx, |cmd| self.record(device, cmd, images, levels, &steps));
        // SAFETY: the commands have run, or never will.
        unsafe { used.destroy(ctx) };
        if let Err(e) = run {
            // SAFETY: as above.
            unsafe { out.destroy(ctx) };
            return Err(e);
        }
        Ok(out)
    }

    fn record(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        (source, source_levels, out): (vk::Image, u32, vk::Image),
        levels: u32,
        steps: &[(vk::Pipeline, vk::DescriptorSet, (u32, u32), u32)],
    ) {
        use vk::{AccessFlags2 as A, ImageLayout as L, PipelineStageFlags2 as S};
        let barrier = |image, base, count, src: (S, A, L), dst: (S, A, L)| {
            vk::ImageMemoryBarrier2::default()
                .src_stage_mask(src.0)
                .src_access_mask(src.1)
                .old_layout(src.2)
                .dst_stage_mask(dst.0)
                .dst_access_mask(dst.1)
                .new_layout(dst.2)
                .image(image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: base,
                    level_count: count,
                    base_array_layer: 0,
                    layer_count: 1,
                })
        };
        let read = (S::COMPUTE_SHADER, A::SHADER_SAMPLED_READ, L::SHADER_READ_ONLY_OPTIMAL);
        let written = (S::COMPUTE_SHADER, A::SHADER_STORAGE_WRITE, L::GENERAL);
        let wait = |b: &[vk::ImageMemoryBarrier2<'_>]| {
            // SAFETY: a recording command buffer; the images belong to this device.
            unsafe {
                device.cmd_pipeline_barrier2(cmd, &vk::DependencyInfo::default().image_memory_barriers(b));
            }
        };
        wait(&[
            barrier(
                source,
                0,
                source_levels,
                (S::ALL_COMMANDS, A::TRANSFER_WRITE, L::SHADER_READ_ONLY_OPTIMAL),
                read,
            ),
            barrier(out, 0, levels, (S::NONE, A::NONE, L::UNDEFINED), written),
        ]);
        for &(pipeline, set, (w, h), level) in steps {
            // SAFETY: a recording command buffer; the pipeline, its layout and the set belong together.
            unsafe {
                device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, pipeline);
                device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::COMPUTE,
                    self.layout,
                    0,
                    &[set],
                    &[],
                );
                device.cmd_dispatch(cmd, w.div_ceil(8), h.div_ceil(8), 1);
            }
            // The next larger one reads it.
            wait(&[barrier(out, level, 1, written, (S::COMPUTE_SHADER, A::SHADER_SAMPLED_READ, L::GENERAL))]);
        }
        wait(&[barrier(
            out,
            0,
            levels,
            written,
            (
                S::FRAGMENT_SHADER | S::VERTEX_SHADER | S::COMPUTE_SHADER | S::COPY,
                A::SHADER_SAMPLED_READ | A::TRANSFER_READ,
                L::SHADER_READ_ONLY_OPTIMAL,
            ),
        )]);
    }

    /// # Safety
    /// Nothing submitted uses it any more.
    pub unsafe fn destroy(&mut self, ctx: &Context) {
        let device = &ctx.device;
        // SAFETY: by the caller; null handles are ignored.
        unsafe {
            device.destroy_pipeline(self.enlarge, None);
            device.destroy_pipeline(self.same, None);
            device.destroy_sampler(self.sampler, None);
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
        }
    }
}

pub(crate) fn pipeline(
    device: &ash::Device,
    layout: vk::PipelineLayout,
    code: &[u8],
) -> Result<vk::Pipeline> {
    let module = crate::quad::shader_module(device, code)?;
    let stage = vk::PipelineShaderStageCreateInfo::default()
        .stage(vk::ShaderStageFlags::COMPUTE)
        .module(module)
        .name(c"main");
    let info = vk::ComputePipelineCreateInfo::default().stage(stage).layout(layout);
    // SAFETY: valid device, module and layout; the module is not needed once the pipeline is made.
    unsafe {
        let made = device.create_compute_pipelines(vk::PipelineCache::null(), &[info], None);
        device.destroy_shader_module(module, None);
        made.map_err(|(_, e)| e)?.pop().context("no pipeline")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_enlarged() {
        use TexFormat::{Bc3, R8};
        assert_eq!(doublings(2, Bc3, (512, 512), 1), 2);
        assert_eq!(doublings(2, Bc3, (2048, 512), 1), 1);
        assert_eq!(doublings(1, Bc3, (4096, 4096), 1), 0);
        assert_eq!(doublings(0, Bc3, (512, 512), 1), 0);
        // A ramp, a cube map, a single channel.
        assert_eq!(doublings(2, Bc3, (256, 4), 1), 0);
        assert_eq!(doublings(2, Bc3, (512, 512), 6), 0);
        assert_eq!(doublings(2, R8, (512, 512), 1), 0);
    }
}
