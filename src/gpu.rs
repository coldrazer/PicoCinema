//! Vulkan objects are scoped to a single OpenXR session. Renderer must drop
//! before the swapchain, and the session before Gpu. Only android_main submits.
use anyhow::{ensure, Context, Result};
use ash::{vk, vk::Handle};
use log::info;
use openxr as xr;
use std::io::Cursor;
#[path = "import.rs"]
mod import;
use ash::android::external_memory_android_hardware_buffer as ahb;
use import::{Properties, Surface};

struct Instance {
    _entry: ash::Entry,
    vk: ash::Instance,
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            self.vk.destroy_instance(None);
        }
    }
}

pub struct Gpu {
    instance: Instance,
    phys: vk::PhysicalDevice,
    device: ash::Device,
    pub external: Option<ahb::Device>,
    family: u32,
    queue: vk::Queue,
    stamp_bits: u32,
    stamp_ns: f32,
}
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_device(None);
        }
    }
}

impl Gpu {
    pub fn new(x: &xr::Instance, system: xr::SystemId) -> Result<Self> {
        let limits = x.graphics_requirements::<xr::Vulkan>(system)?;
        info!("XR graphics requirements {limits:?}");
        ensure!(
            limits.min_api_version_supported <= xr::Version::new(1, 1, 0)
                && limits.max_api_version_supported.major() >= 1,
            "Unsupported Vulkan requirements"
        );
        // The Khronos loader and ash use ABI-compatible opaque instance handles.
        unsafe {
            let entry = ash::Entry::load()?;
            let get_proc = std::mem::transmute::<
                vk::PFN_vkGetInstanceProcAddr,
                xr::sys::platform::VkGetInstanceProcAddr,
            >(entry.static_fn().get_instance_proc_addr);
            let app = vk::ApplicationInfo::default()
                .application_name(c"PicoCinema")
                .api_version(vk::API_VERSION_1_1);
            let ci = vk::InstanceCreateInfo::default().application_info(&app);
            let raw = x
                .create_vulkan_instance(system, get_proc, std::ptr::from_ref(&ci).cast())?
                .map_err(vk::Result::from_raw)?;
            let instance = Instance {
                vk: ash::Instance::load(entry.static_fn(), vk::Instance::from_raw(raw as _)),
                _entry: entry,
            };
            let phys = vk::PhysicalDevice::from_raw(
                x.vulkan_graphics_device(system, instance.vk.handle().as_raw() as _)? as _,
            );
            let props = instance.vk.get_physical_device_properties(phys);
            ensure!(
                props.api_version >= vk::API_VERSION_1_1,
                "Vulkan 1.1 required"
            );
            let families = instance
                .vk
                .get_physical_device_queue_family_properties(phys);
            let family = families
                .iter()
                .position(|p| p.queue_flags.contains(vk::QueueFlags::GRAPHICS))
                .context("No graphics queue")? as u32;
            let stamp_bits = families[family as usize].timestamp_valid_bits;
            let stamp_ns = props.limits.timestamp_period;
            info!(
                "GPU {:?} Vulkan {}.{} timestamp_bits={stamp_bits} ns_per_tick={stamp_ns}",
                props.device_name_as_c_str()?,
                vk::api_version_major(props.api_version),
                vk::api_version_minor(props.api_version)
            );
            let queues = [vk::DeviceQueueCreateInfo::default()
                .queue_family_index(family)
                .queue_priorities(&[1.])];
            let extensions = instance.vk.enumerate_device_extension_properties(phys)?;
            let names = [ahb::NAME, ash::ext::queue_family_foreign::NAME];
            let mut ycbcr = vk::PhysicalDeviceSamplerYcbcrConversionFeatures::default();
            instance.vk.get_physical_device_features2(
                phys,
                &mut vk::PhysicalDeviceFeatures2::default().push_next(&mut ycbcr),
            );
            let enabled = ycbcr.sampler_ycbcr_conversion == vk::TRUE
                && names.iter().all(|n| {
                    extensions
                        .iter()
                        .any(|e| e.extension_name_as_c_str().ok() == Some(*n))
                });
            info!("Hardware buffer import available={enabled}");
            let ptrs = names.map(|n| n.as_ptr());
            let mut ci = vk::DeviceCreateInfo::default().queue_create_infos(&queues);
            if enabled {
                ci = ci.enabled_extension_names(&ptrs).push_next(&mut ycbcr);
            }
            let raw = x
                .create_vulkan_device(
                    system,
                    get_proc,
                    phys.as_raw() as _,
                    std::ptr::from_ref(&ci).cast(),
                )?
                .map_err(vk::Result::from_raw)?;
            let device = ash::Device::load(instance.vk.fp_v1_0(), vk::Device::from_raw(raw as _));
            let queue = device.get_device_queue(family, 0);
            Ok(Self {
                external: enabled.then(|| ahb::Device::new(&instance.vk, &device)),
                instance,
                phys,
                device,
                family,
                queue,
                stamp_bits,
                stamp_ns,
            })
        }
    }

    pub fn binding(&self) -> xr::vulkan::SessionCreateInfo {
        xr::vulkan::SessionCreateInfo {
            instance: self.instance.vk.handle().as_raw() as _,
            physical_device: self.phys.as_raw() as _,
            device: self.device.handle().as_raw() as _,
            queue_family_index: self.family,
            queue_index: 0,
        }
    }
}

#[path = "resources.rs"]
mod resources;
use crate::{playback::Frame, theater::Vertex};
use resources::{Atlas, Buffer, Image};

fn bytes(vertices: &[Vertex]) -> &[u8] {
    // Vertex is repr(C) and contains only 10 adjacent f32 values.
    unsafe { std::slice::from_raw_parts(vertices.as_ptr().cast(), std::mem::size_of_val(vertices)) }
}

// One camera block per eye and swapchain image.
const EYE_STRIDE: usize = 256;
const FRAME_BYTES: usize = 2 * EYE_STRIDE;
pub struct Renderer<'a> {
    gpu: &'a Gpu,
    area: vk::Rect2D,
    pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    pipelines: Vec<vk::Pipeline>,
    atlas: Atlas<'a>,
    depth: Image<'a>,
    overlays: Vec<Buffer<'a>>,
    surface: Option<Surface<'a>>,
    models: Buffer<'a>,
    indices: Buffer<'a>,
    count: u32,
    solid: u32,
    film: Vec<Buffer<'a>>,
    shaders: Vec<vk::ShaderModule>,
    views: Vec<vk::ImageView>,
    targets: Vec<vk::Framebuffer>,
    pool: vk::CommandPool,
    commands: Vec<vk::CommandBuffer>,
    fences: Vec<vk::Fence>,
    timestamps: vk::QueryPool,
    pending: Vec<bool>,
    previous: Option<usize>,
    completed: Vec<Option<f64>>,
    recorded: Vec<bool>,
    pub last_recorded: bool,
    frames: Vec<Buffer<'a>>,
    uploaded: Vec<Option<u64>>,
    encode: bool,
}
impl Drop for Renderer<'_> {
    fn drop(&mut self) {
        let d = &self.gpu.device;
        // Null handles are valid for vkDestroy*. This also unwinds partial setup.
        unsafe {
            let _ = d.device_wait_idle();
            d.destroy_command_pool(self.pool, None);
            for &f in &self.fences {
                d.destroy_fence(f, None);
            }
            d.destroy_query_pool(self.timestamps, None);
            for &fb in &self.targets {
                d.destroy_framebuffer(fb, None);
            }
            for &v in &self.views {
                d.destroy_image_view(v, None);
            }
            for &p in &self.pipelines {
                d.destroy_pipeline(p, None);
            }
            for &s in &self.shaders {
                d.destroy_shader_module(s, None);
            }
            d.destroy_pipeline_layout(self.layout, None);
            d.destroy_render_pass(self.pass, None);
        }
    }
}

impl<'a> Renderer<'a> {
    pub fn new(
        gpu: &'a Gpu,
        extent: vk::Extent2D,
        format: vk::Format,
        images: &[u64],
    ) -> Result<Self> {
        let room = crate::theater::auditorium();
        let film: Vec<_> = images
            .iter()
            .map(|_| Buffer::new(gpu, 4, vk::BufferUsageFlags::STORAGE_BUFFER))
            .collect::<Result<_>>()?;
        let mut models = Buffer::new(
            gpu,
            bytes(&room.vertices).len(),
            vk::BufferUsageFlags::VERTEX_BUFFER,
        )?;
        models.write(bytes(&room.vertices))?;
        // Four bytes each, with no padding.
        let raw = unsafe {
            std::slice::from_raw_parts(
                room.indices.as_ptr().cast::<u8>(),
                std::mem::size_of_val(&room.indices[..]),
            )
        };
        let mut indices = Buffer::new(gpu, raw.len(), vk::BufferUsageFlags::INDEX_BUFFER)?;
        indices.write(raw)?;
        let mut frames = Vec::with_capacity(images.len());
        for _ in images {
            frames.push(Buffer::new(
                gpu,
                FRAME_BYTES,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?);
        }
        let mut r = Self {
            gpu,
            area: vk::Rect2D::default().extent(extent),
            pass: vk::RenderPass::null(),
            layout: vk::PipelineLayout::null(),
            pipelines: vec![],

            overlays: images
                .iter()
                .map(|_| {
                    Buffer::new(
                        gpu,
                        16 + 4096 * std::mem::size_of::<Vertex>(),
                        vk::BufferUsageFlags::VERTEX_BUFFER | vk::BufferUsageFlags::INDIRECT_BUFFER,
                    )
                })
                .collect::<Result<_>>()?,
            surface: None,
            models,
            indices,
            count: room.indices.len() as u32,
            solid: room.solid as u32,
            atlas: Atlas::new(gpu, &frames, &film)?,
            film,
            frames,
            depth: Image::new(gpu, extent, true)?,
            shaders: vec![],
            views: vec![],
            targets: vec![],
            pool: vk::CommandPool::null(),
            commands: vec![],
            fences: vec![],
            timestamps: vk::QueryPool::null(),
            pending: vec![false; images.len()],
            previous: None,
            completed: vec![None; images.len()],
            last_recorded: false,
            recorded: vec![false; images.len()],
            uploaded: vec![None; images.len()],
            encode: matches!(
                format,
                vk::Format::R8G8B8A8_UNORM | vk::Format::B8G8R8A8_UNORM
            ),
        };
        // Each runtime-owned array image has one layer for each eye. Framebuffers
        // reference only a single layer, so we don't require Vulkan multiview.
        unsafe {
            let d = &gpu.device;
            let attachment = [
                vk::AttachmentDescription::default()
                    .format(format)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .load_op(vk::AttachmentLoadOp::CLEAR)
                    .store_op(vk::AttachmentStoreOp::STORE)
                    .initial_layout(vk::ImageLayout::UNDEFINED)
                    .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL),
                vk::AttachmentDescription::default()
                    .format(vk::Format::D16_UNORM)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .load_op(vk::AttachmentLoadOp::CLEAR)
                    .store_op(vk::AttachmentStoreOp::DONT_CARE)
                    .initial_layout(vk::ImageLayout::UNDEFINED)
                    .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL),
            ];
            let depth = vk::AttachmentReference {
                attachment: 1,
                layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
            };
            // The transient depth attachment is shared across both eyes and all frames.
            let stages = vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
                | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS
                | vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT;
            let deps = [vk::SubpassDependency::default()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(stages)
                .dst_stage_mask(stages)
                .src_access_mask(
                    vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE
                        | vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
                )
                .dst_access_mask(
                    vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ
                        | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE
                        | vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
                )];
            let colors = [vk::AttachmentReference {
                attachment: 0,
                layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            }];
            let subpass = [vk::SubpassDescription::default()
                .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
                .color_attachments(&colors)
                .depth_stencil_attachment(&depth)];
            r.pass = d.create_render_pass(
                &vk::RenderPassCreateInfo::default()
                    .attachments(&attachment)
                    .subpasses(&subpass)
                    .dependencies(&deps),
                None,
            )?;
            r.layout = d.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&[r.atlas.layout]),
                None,
            )?;
            for room in [true, false] {
                let pipe = r.create_pipeline(r.layout, false, room)?;
                r.pipelines.push(pipe);
            }
            r.pool = d.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(gpu.family)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )?;
            r.commands = d.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(r.pool)
                    .command_buffer_count((images.len() * (1 + import::SLOTS)) as u32)
                    .level(vk::CommandBufferLevel::PRIMARY),
            )?;
            ensure!(!r.commands.is_empty(), "Empty swapchain");
            r.atlas.upload(r.commands[0])?;
            if gpu.stamp_bits > 0 && gpu.stamp_ns > 0. {
                r.timestamps = d.create_query_pool(
                    &vk::QueryPoolCreateInfo::default()
                        .query_type(vk::QueryType::TIMESTAMP)
                        .query_count(2 * images.len() as u32),
                    None,
                )?;
            }
            for &image in images {
                r.fences
                    .push(d.create_fence(&vk::FenceCreateInfo::default(), None)?);
                for layer in 0..2 {
                    let range = vk::ImageSubresourceRange::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .level_count(1)
                        .base_array_layer(layer)
                        .layer_count(1);
                    let view = d.create_image_view(
                        &vk::ImageViewCreateInfo::default()
                            .image(vk::Image::from_raw(image))
                            .view_type(vk::ImageViewType::TYPE_2D)
                            .format(format)
                            .subresource_range(range),
                        None,
                    )?;
                    r.views.push(view);
                    r.targets.push(
                        d.create_framebuffer(
                            &vk::FramebufferCreateInfo::default()
                                .render_pass(r.pass)
                                .attachments(&[view, r.depth.view])
                                .width(extent.width)
                                .height(extent.height)
                                .layers(1),
                            None,
                        )?,
                    );
                }
            }
        }
        Ok(r)
    }

    pub fn prepare(&mut self, movie: &Frame) -> Result<()> {
        let Some(picture) = movie.picture.as_ref() else {
            return Ok(());
        };
        let color = [movie.layout.hd, movie.layout.full];
        if self
            .surface
            .as_mut()
            .is_some_and(|s| s.color == color && s.cached(picture))
        {
            return Ok(());
        }
        unsafe {
            let props = Properties::get(self.gpu, picture)?;
            if self
                .surface
                .as_ref()
                .is_none_or(|s| s.color != color || !s.compatible(&props))
            {
                let mut surface = Surface::new(self.gpu, self.fences.len(), &props, color)?;
                // The cutout pipeline never reads the film. Its layout matches set 0
                // here, so the two can share bound descriptors.
                surface.pipeline_layout = self.gpu.device.create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default()
                        .set_layouts(&[self.atlas.layout, surface.layout]),
                    None,
                )?;
                surface.pipeline = self.create_pipeline(surface.pipeline_layout, true, true)?;
                if self.surface.is_some() {
                    self.gpu.device.device_wait_idle()?;
                }
                self.surface = Some(surface);
                self.recorded.fill(false);
            }
            self.surface.as_mut().unwrap().import(picture, &props)?;
        }
        Ok(())
    }
    unsafe fn create_pipeline(
        &mut self,
        layout: vk::PipelineLayout,
        external: bool,
        room: bool,
    ) -> Result<vk::Pipeline> {
        let d = &self.gpu.device;
        let start = self.shaders.len();
        for bytes in [
            if external {
                include_bytes!(concat!(env!("OUT_DIR"), "/surface.vert.spv")).as_slice()
            } else {
                include_bytes!(concat!(env!("OUT_DIR"), "/cinema.vert.spv")).as_slice()
            },
            if !room {
                include_bytes!(concat!(env!("OUT_DIR"), "/cutout.frag.spv")).as_slice()
            } else if external {
                include_bytes!(concat!(env!("OUT_DIR"), "/surface.frag.spv")).as_slice()
            } else {
                include_bytes!(concat!(env!("OUT_DIR"), "/cinema.frag.spv")).as_slice()
            },
        ] {
            let words = ash::util::read_spv(&mut Cursor::new(bytes))?;
            self.shaders.push(
                d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None)?,
            );
        }
        let stages = [vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT]
            .into_iter()
            .zip(&self.shaders[start..])
            .map(|(stage, &shader)| {
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(stage)
                    .module(shader)
                    .name(c"main")
            })
            .collect::<Vec<_>>();
        let bindings = [vk::VertexInputBindingDescription::default()
            .binding(0)
            .stride(40)
            .input_rate(vk::VertexInputRate::VERTEX)];
        let attrs = [
            (0, 0, vk::Format::R32G32B32_SFLOAT),
            (1, 12, vk::Format::R32G32B32_SFLOAT),
            (2, 24, vk::Format::R32G32B32A32_SFLOAT),
        ]
        .map(
            |(location, offset, format)| vk::VertexInputAttributeDescription {
                binding: 0,
                location,
                format,
                offset,
            },
        );
        let vertex = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&bindings)
            .vertex_attribute_descriptions(&attrs);
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let size = self.area.extent;
        let views = [vk::Viewport::default()
            .width(size.width as f32)
            .height(size.height as f32)
            .max_depth(1.)];
        let scissors = [self.area];
        let viewport = vk::PipelineViewportStateCreateInfo::default()
            .viewports(&views)
            .scissors(&scissors);
        {
            let cull = vk::CullModeFlags::NONE;
            let depth = vk::PipelineDepthStencilStateCreateInfo::default()
                .depth_test_enable(true)
                .depth_write_enable(true)
                .depth_compare_op(vk::CompareOp::LESS);
            let raster = vk::PipelineRasterizationStateCreateInfo::default()
                .line_width(1.)
                .cull_mode(cull)
                .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
                .polygon_mode(vk::PolygonMode::FILL);
            let samples = vk::PipelineMultisampleStateCreateInfo::default()
                .rasterization_samples(vk::SampleCountFlags::TYPE_1);
            let channels = [vk::PipelineColorBlendAttachmentState::default()
                .blend_enable(false)
                .color_write_mask(vk::ColorComponentFlags::RGBA)];
            let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&channels);
            let ci = vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&vertex)
                .input_assembly_state(&assembly)
                .viewport_state(&viewport)
                .rasterization_state(&raster)
                .multisample_state(&samples)
                .depth_stencil_state(&depth)
                .color_blend_state(&blend)
                .layout(layout)
                .render_pass(self.pass);
            match d.create_graphics_pipelines(vk::PipelineCache::null(), &[ci], None) {
                Ok(p) => Ok(p[0]),
                Err((_, e)) => Err(e.into()),
            }
        }
    }

    // Retire the preceding submission in the slack after xrEndFrame. Never
    // wait for the just-submitted frame here. A busy fence falls back to draw
    // on actual image reuse, including on a single-image runtime.
    pub fn retire_previous(&mut self, current: usize) -> Result<()> {
        if let Some(old) = self.previous.replace(current) {
            if old != current && self.pending[old] {
                self.collect(old, false)?;
            }
        }
        Ok(())
    }

    fn collect(&mut self, index: usize, blocking: bool) -> Result<()> {
        let d = &self.gpu.device;
        let fence = self.fences[index];
        let q = (index * 2) as u32;
        let timed = self.timestamps != vk::QueryPool::null();
        let mut gpu_ms = None;
        unsafe {
            if blocking {
                d.wait_for_fences(&[fence], true, u64::MAX)?;
            } else if !d.get_fence_status(fence)? {
                return Ok(());
            }
            if timed {
                // The emulator's transfer path returned corrupt timestamps.
                // Read completed queries directly once the image fence signals.
                let mut ticks = [0_u64; 2];
                d.get_query_pool_results(
                    self.timestamps,
                    q,
                    &mut ticks,
                    vk::QueryResultFlags::TYPE_64,
                )?;
                let mask = u64::MAX >> (64 - self.gpu.stamp_bits);
                let elapsed = ticks[1].wrapping_sub(ticks[0]) & mask;
                if elapsed > 0 {
                    gpu_ms = Some(elapsed as f64 * self.gpu.stamp_ns as f64 / 1e6);
                }
            }
            d.reset_fences(&[fence])?;
        }
        self.completed[index] = gpu_ms;
        self.pending[index] = false;
        Ok(())
    }

    pub fn draw(
        &mut self,
        index: usize,
        eyes: &[xr::View],
        movie: &Frame,
        status: u32,
        overlay: &[Vertex],
    ) -> Result<Option<f64>> {
        let d = &self.gpu.device;
        let mut cmd = self.commands[index];
        let mut record = !self.recorded[index];
        let fence = self.fences[index];
        let q = (index * 2) as u32;
        let timed = self.timestamps != vk::QueryPool::null();
        if self.pending[index] {
            self.collect(index, true)?;
        }
        let gpu_ms = self.completed[index].take();
        let mut layout = self.layout;
        let mut pipeline = self.pipelines[0];
        let mut extent = [1, 1];
        let mut texture = None;
        let mut set = None;
        if let Some(s) = &mut self.surface {
            s.leases[index] = None;
            if let Some(picture) = movie.picture.as_ref() {
                let (slot, descriptor, changed) = unsafe { s.bind(index, picture) };
                extent = s.current.as_ref().unwrap().extent;
                cmd = self.commands[self.fences.len() + slot];
                record = changed;
                layout = s.pipeline_layout;
                pipeline = s.pipeline;
                texture = s.current.clone();
                set = Some(descriptor);
            }
        }
        unsafe {
            // DrawIndirect keeps the recorded eye passes reusable as the UI changes.
            // The first 16 bytes are VkDrawIndirectCommand, then vertex data.
            let ui = &mut self.overlays[index];
            ui.write_at(16, bytes(overlay))?;
            let args = [overlay.len() as u32, 1, 0, 0];
            ui.write(std::slice::from_raw_parts(args.as_ptr().cast(), 16))?;
            let frame = &mut self.frames[index];
            if self.uploaded[index] != Some(movie.serial) && !movie.bytes.is_empty() {
                // Grow the fallback storage only after this slot's fence has signalled.
                if self.film[index].size < movie.bytes.len() {
                    let buffer = Buffer::new(
                        self.gpu,
                        movie.bytes.len().next_multiple_of(4),
                        vk::BufferUsageFlags::STORAGE_BUFFER,
                    )?;
                    let info = [vk::DescriptorBufferInfo::default()
                        .buffer(buffer.handle)
                        .range(vk::WHOLE_SIZE)];
                    for eye in 0..2 {
                        d.update_descriptor_sets(
                            &[vk::WriteDescriptorSet::default()
                                .dst_set(self.atlas.sets[2 * index + eye])
                                .dst_binding(2)
                                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                                .buffer_info(&info)],
                            &[],
                        );
                    }
                    record = true;
                    self.film[index] = buffer;
                }
                self.film[index].write(&movie.bytes)?;
                self.uploaded[index] = Some(movie.serial);
            }
            ensure!(eyes.len() == 2, "Stereo views required");
            for (eye, view) in eyes.iter().enumerate() {
                let mut data = crate::view::constants(view, movie, status, self.encode);
                data[28] = data[20] / extent[0] as f32;
                data[29] = data[21] / extent[1] as f32;
                frame.write_at(
                    eye * EYE_STRIDE,
                    std::slice::from_raw_parts(data.as_ptr().cast(), std::mem::size_of_val(&data)),
                )?;
            }
            self.last_recorded = record;
            if record {
                d.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default())?;
                if timed {
                    d.cmd_reset_query_pool(cmd, self.timestamps, q, 2);
                    d.cmd_write_timestamp(
                        cmd,
                        vk::PipelineStageFlags::TOP_OF_PIPE,
                        self.timestamps,
                        q,
                    );
                }
                if let Some(t) = &texture {
                    t.transfer(cmd, true);
                }
                for eye in 0..2 {
                    let clear = [
                        vk::ClearValue {
                            color: vk::ClearColorValue {
                                float32: [0., 0., 0., 0.],
                            },
                        },
                        vk::ClearValue {
                            depth_stencil: vk::ClearDepthStencilValue {
                                depth: 1.,
                                stencil: 0,
                            },
                        },
                    ];
                    let pass = vk::RenderPassBeginInfo::default()
                        .render_pass(self.pass)
                        .framebuffer(self.targets[2 * index + eye])
                        .render_area(self.area)
                        .clear_values(&clear);
                    d.cmd_begin_render_pass(cmd, &pass, vk::SubpassContents::INLINE);
                    let bind = vk::PipelineBindPoint::GRAPHICS;
                    d.cmd_bind_descriptor_sets(
                        cmd,
                        bind,
                        layout,
                        0,
                        &[self.atlas.sets[2 * index + eye]],
                        &[],
                    );
                    if let Some(s) = set {
                        d.cmd_bind_descriptor_sets(cmd, bind, layout, 1, &[s], &[]);
                    }
                    d.cmd_bind_pipeline(cmd, bind, pipeline);
                    d.cmd_bind_vertex_buffers(cmd, 0, &[self.models.handle], &[0]);
                    d.cmd_bind_index_buffer(cmd, self.indices.handle, 0, vk::IndexType::UINT32);
                    d.cmd_draw_indexed(cmd, self.solid, 1, 0, 0, 0);
                    d.cmd_bind_pipeline(cmd, bind, self.pipelines[1]);
                    d.cmd_draw_indexed(cmd, self.count - self.solid, 1, self.solid, 0, 0);
                    d.cmd_bind_vertex_buffers(cmd, 0, &[ui.handle], &[16]);
                    d.cmd_draw_indirect(cmd, ui.handle, 0, 1, 16);
                    d.cmd_end_render_pass(cmd);
                }
                if let Some(t) = &texture {
                    t.transfer(cmd, false);
                }
                if timed {
                    d.cmd_write_timestamp(
                        cmd,
                        vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                        self.timestamps,
                        q + 1,
                    );
                }
                d.end_command_buffer(cmd)?;
                if texture.is_none() {
                    self.recorded[index] = true;
                }
            }
            d.queue_submit(
                self.gpu.queue,
                &[vk::SubmitInfo::default().command_buffers(&[cmd])],
                fence,
            )?;
        }
        self.pending[index] = true;
        Ok(gpu_ms)
    }
}
