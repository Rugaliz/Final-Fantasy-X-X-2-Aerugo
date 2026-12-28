//! A small copy of every picture as it is handed to the screen (`AERUGO_WATCH=<file>`), for faults that last one picture:
//! screenshots every so often do not catch them. The file: `WATCH`, width and height (u32), then for each picture its time
//! in seconds (f64), four numbers the program says of it ([`say`], u32) and its points (RGBA, 8 bits each).

use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use anyhow::{Context as _, Result};
use ash::vk;
use gpu_allocator::MemoryLocation;
use gpu_allocator::vulkan::{Allocation, AllocationCreateDesc, AllocationScheme};

use crate::context::Context;
use crate::renderer::image_barrier;

const WIDTH: u32 = 172;
const HEIGHT: u32 = 72;
const BYTES: usize = (WIDTH * HEIGHT * 4) as usize;
const NONE: AtomicU32 = AtomicU32::new(0);
static SAID: [AtomicU32; 4] = [NONE; 4];

/// What the program knows of the picture it draws next.
pub fn say(at: usize, value: u32) {
    SAID[at].store(value, Relaxed);
}

struct Slot {
    image: vk::Image,
    buffer: vk::Buffer,
    memory: [Allocation; 2],
    /// The picture whose copy is on its way: when it was drawn and what was said of it.
    told: Option<(f64, [u32; 4])>,
}

pub struct Watch {
    file: Mutex<std::io::BufWriter<std::fs::File>>,
    start: std::time::Instant,
    slots: Vec<Slot>,
}

impl std::fmt::Debug for Watch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watch").finish_non_exhaustive()
    }
}

impl Watch {
    /// The watch asked for, for `frames` pictures on their way at once.
    pub fn asked(ctx: &Context, frames: usize) -> Option<Watch> {
        let path = std::env::var_os("AERUGO_WATCH")?;
        let made = std::fs::File::create(&path).context("the file").and_then(|f| {
            let mut file = std::io::BufWriter::with_capacity(1 << 20, f);
            file.write_all(b"WATCH")?;
            file.write_all(&[WIDTH.to_le_bytes(), HEIGHT.to_le_bytes()].concat())?;
            let slots = (0..frames).map(|_| Slot::new(ctx)).collect::<Result<Vec<_>>>()?;
            Ok(Watch { file: Mutex::new(file), start: std::time::Instant::now(), slots })
        });
        made.map_err(|e| log::error!("AERUGO_WATCH: {e:#}")).ok()
    }

    /// The frame slot's last copy is there (its fence was waited for): it is written down.
    pub fn arrived(&mut self, slot: usize) {
        let s = &mut self.slots[slot];
        let Some((time, said)) = s.told.take() else { return };
        let Some(bytes) = s.memory[1].mapped_slice() else { return };
        let mut file = self.file.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let head: Vec<u8> =
            time.to_le_bytes().into_iter().chain(said.into_iter().flat_map(u32::to_le_bytes)).collect();
        if let Err(e) = file.write_all(&head).and_then(|()| file.write_all(&bytes[..BYTES])) {
            log::error!("AERUGO_WATCH: {e}");
        }
    }

    /// The copy recorded: `image` is drawn (a colour attachment) and stays one.
    ///
    /// # Safety
    /// `cmd` is being recorded, outside of a rendering, for the frame slot `slot`; `image` allows being copied from.
    pub unsafe fn record(
        &mut self,
        ctx: &Context,
        cmd: vk::CommandBuffer,
        slot: usize,
        image: vk::Image,
        extent: vk::Extent2D,
    ) {
        use vk::{AccessFlags2 as A, ImageLayout as L, PipelineStageFlags2 as P};
        let s = &mut self.slots[slot];
        s.told = Some((self.start.elapsed().as_secs_f64(), std::array::from_fn(|k| SAID[k].load(Relaxed))));
        let device = &ctx.device;
        let drawn = (L::COLOR_ATTACHMENT_OPTIMAL, P::COLOR_ATTACHMENT_OUTPUT, A::COLOR_ATTACHMENT_WRITE);
        let read = (L::TRANSFER_SRC_OPTIMAL, P::ALL_TRANSFER, A::TRANSFER_READ);
        let written = (L::TRANSFER_DST_OPTIMAL, P::ALL_TRANSFER, A::TRANSFER_WRITE);
        let layers =
            vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1);
        let corner =
            |w: u32, h: u32| [vk::Offset3D::default(), vk::Offset3D { x: w as i32, y: h as i32, z: 1 }];
        let region = [vk::ImageBlit::default()
            .src_subresource(layers)
            .src_offsets(corner(extent.width, extent.height))
            .dst_subresource(layers)
            .dst_offsets(corner(WIDTH, HEIGHT))];
        let whole = [vk::BufferImageCopy::default().image_subresource(layers).image_extent(vk::Extent3D {
            width: WIDTH,
            height: HEIGHT,
            depth: 1,
        })];
        // SAFETY: as this function's; the slot's image and buffer are its own and hold the copy.
        unsafe {
            image_barrier(device, cmd, image, drawn, read);
            image_barrier(device, cmd, s.image, (L::UNDEFINED, P::ALL_TRANSFER, A::NONE), written);
            device.cmd_blit_image(cmd, image, read.0, s.image, written.0, &region, vk::Filter::LINEAR);
            image_barrier(device, cmd, s.image, written, read);
            device.cmd_copy_image_to_buffer(cmd, s.image, read.0, s.buffer, &whole);
            image_barrier(device, cmd, image, read, drawn);
        }
    }

    pub fn destroy(self, ctx: &Context) {
        for s in self.slots {
            // SAFETY: the device is idle; the handles are the slot's own.
            unsafe {
                ctx.device.destroy_image(s.image, None);
                ctx.device.destroy_buffer(s.buffer, None);
            }
            for m in s.memory {
                let _ = ctx.allocator().lock().expect("allocator lock").free(m);
            }
        }
    }
}

impl Slot {
    fn new(ctx: &Context) -> Result<Slot> {
        let device = &ctx.device;
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::R8G8B8A8_UNORM)
            .extent(vk::Extent3D { width: WIDTH, height: HEIGHT, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::TRANSFER_SRC);
        let own = |name, requirements, location, linear| {
            ctx.allocator().lock().expect("allocator lock").allocate(&AllocationCreateDesc {
                name,
                requirements,
                location,
                linear,
                allocation_scheme: AllocationScheme::GpuAllocatorManaged,
            })
        };
        // SAFETY: valid device and create infos; each resource is bound once to memory made for it.
        unsafe {
            let image = device.create_image(&info, None)?;
            let small = own(
                "watch picture",
                device.get_image_memory_requirements(image),
                MemoryLocation::GpuOnly,
                false,
            )?;
            device.bind_image_memory(image, small.memory(), small.offset())?;
            let info =
                vk::BufferCreateInfo::default().size(BYTES as u64).usage(vk::BufferUsageFlags::TRANSFER_DST);
            let buffer = device.create_buffer(&info, None)?;
            let back = own(
                "watch copy",
                device.get_buffer_memory_requirements(buffer),
                MemoryLocation::GpuToCpu,
                true,
            )?;
            device.bind_buffer_memory(buffer, back.memory(), back.offset())?;
            Ok(Slot { image, buffer, memory: [small, back], told: None })
        }
    }
}
