//! Android hardware buffer imports. A texture retains the external memory
//! while a *picture* retains the decoder's lease until GPU reads finish.
use super::Gpu;
use crate::surface::Picture;
use anyhow::{ensure, Context, Result};
use ash::vk;
use std::{rc::Rc, sync::Arc};

// One descriptor and command recording for each (XR image, imported image)
// pair. Weak keys prevent stale recordings from keeping decoder buffers alive.
// The PICO emulator cycles through 22 distinct buffers at 4K. Leave room
// for decoder variation while bounding retained imports on movie changes.
pub const SLOTS: usize = 32;
const FOREIGN: u32 = vk::QUEUE_FAMILY_FOREIGN_EXT;
const READ: vk::ImageLayout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
fn range() -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .level_count(1)
        .layer_count(1)
}
pub struct Texture<'a> {
    gpu: &'a Gpu,
    key: usize,
    image: vk::Image,
    view: vk::ImageView,
    memory: vk::DeviceMemory,
    pub(super) extent: [u32; 2],
}
impl Drop for Texture<'_> {
    fn drop(&mut self) {
        unsafe {
            let d = &self.gpu.device;
            d.destroy_image_view(self.view, None);
            d.destroy_image(self.image, None);
            d.free_memory(self.memory, None);
        }
    }
}
impl Texture<'_> {
    // The synchronous ImageReader acquisition has already waited for the
    // producer. External ownership makes UNDEFINED preserve producer contents.
    pub unsafe fn transfer(&self, cmd: vk::CommandBuffer, acquire: bool) {
        let base = vk::ImageMemoryBarrier::default()
            .image(self.image)
            .subresource_range(range());
        // The vertex shader reads the film too, for the light it casts.
        let shader =
            vk::PipelineStageFlags::VERTEX_SHADER | vk::PipelineStageFlags::FRAGMENT_SHADER;
        let (barrier, src, dst) = if acquire {
            (
                base.src_queue_family_index(FOREIGN)
                    .dst_queue_family_index(self.gpu.family)
                    .new_layout(READ)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ),
                vk::PipelineStageFlags::TOP_OF_PIPE,
                shader,
            )
        } else {
            (
                base.src_queue_family_index(self.gpu.family)
                    .dst_queue_family_index(FOREIGN)
                    .old_layout(READ)
                    .new_layout(vk::ImageLayout::GENERAL)
                    .src_access_mask(vk::AccessFlags::SHADER_READ),
                shader,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
            )
        };
        self.gpu.device.cmd_pipeline_barrier(
            cmd,
            src,
            dst,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[barrier],
        );
    }
}

pub struct Surface<'a> {
    gpu: &'a Gpu,
    conversion: vk::SamplerYcbcrConversion,
    sampler: vk::Sampler,
    pub layout: vk::DescriptorSetLayout,
    pool: vk::DescriptorPool,
    sets: Vec<vk::DescriptorSet>,
    bound: Vec<std::rc::Weak<Texture<'a>>>,
    pub pipeline: vk::Pipeline,
    pub pipeline_layout: vk::PipelineLayout,
    format: vk::Format,
    external: u64,
    pub color: [bool; 2],
    textures: Vec<Rc<Texture<'a>>>,
    pub current: Option<Rc<Texture<'a>>>,
    pub leases: Vec<Option<(Rc<Texture<'a>>, Arc<Picture>)>>,
}
impl Drop for Surface<'_> {
    fn drop(&mut self) {
        unsafe {
            let d = &self.gpu.device;
            d.destroy_pipeline(self.pipeline, None);
            d.destroy_pipeline_layout(self.pipeline_layout, None);
            d.destroy_descriptor_pool(self.pool, None);
            d.destroy_descriptor_set_layout(self.layout, None);
            self.current = None;
            self.leases.clear();
            self.textures.clear();
            d.destroy_sampler(self.sampler, None);
            d.destroy_sampler_ycbcr_conversion(self.conversion, None);
        }
    }
}

pub struct Properties {
    format: vk::AndroidHardwareBufferFormatPropertiesANDROID<'static>,
    size: u64,
    types: u32,
    extent: [u32; 2],
}
impl Properties {
    pub unsafe fn get(g: &Gpu, p: &Picture) -> Result<Self> {
        let mut f = vk::AndroidHardwareBufferFormatPropertiesANDROID::default();
        let mut props = vk::AndroidHardwareBufferPropertiesANDROID::default().push_next(&mut f);
        g.external
            .as_ref()
            .context("No AHB extension")?
            .get_android_hardware_buffer_properties(p.buffer.cast(), &mut props)?;
        let mut desc = std::mem::zeroed();
        ndk_sys::AHardwareBuffer_describe(p.buffer, &mut desc);
        let (size, types) = (props.allocation_size, props.memory_type_bits);
        ensure!(
            types != 0
                && size > 0
                && desc.layers == 1
                && f.format_features
                    .contains(vk::FormatFeatureFlags::SAMPLED_IMAGE),
            "incompatible AHB {f:?}"
        );
        Ok(Self {
            format: f,
            size,
            types,
            extent: [desc.width, desc.height],
        })
    }
    fn external(&self) -> u64 {
        if self.format.format == vk::Format::UNDEFINED {
            self.format.external_format
        } else {
            0
        }
    }
}
impl<'a> Surface<'a> {
    pub fn compatible(&self, p: &Properties) -> bool {
        self.format == p.format.format && self.external == p.external()
    }
    pub unsafe fn new(
        gpu: &'a Gpu,
        count: usize,
        p: &Properties,
        color: [bool; 2],
    ) -> Result<Self> {
        let mut f = p.format;
        // Android color-aspect metadata takes precedence over the allocator defaults.
        if f.suggested_ycbcr_model != vk::SamplerYcbcrModelConversion::RGB_IDENTITY {
            f.suggested_ycbcr_model = if color[0] {
                vk::SamplerYcbcrModelConversion::YCBCR_709
            } else {
                vk::SamplerYcbcrModelConversion::YCBCR_601
            };
            f.suggested_ycbcr_range = if color[1] {
                vk::SamplerYcbcrRange::ITU_FULL
            } else {
                vk::SamplerYcbcrRange::ITU_NARROW
            };
        }
        let d = &gpu.device;
        let mut a = Self {
            gpu,
            conversion: vk::SamplerYcbcrConversion::null(),
            sampler: vk::Sampler::null(),
            layout: vk::DescriptorSetLayout::null(),
            pool: vk::DescriptorPool::null(),
            sets: Vec::new(),
            bound: (0..count * SLOTS).map(|_| std::rc::Weak::new()).collect(),
            pipeline: vk::Pipeline::null(),
            pipeline_layout: vk::PipelineLayout::null(),
            format: f.format,
            external: p.external(),
            color,
            textures: Vec::new(),
            leases: vec![None; count],
            current: None,
        };
        log::info!(
            "AHB {:?} {:?} external={} model={:?} range={:?} features={:?}",
            p.extent,
            f.format,
            a.external,
            f.suggested_ycbcr_model,
            f.suggested_ycbcr_range,
            f.format_features
        );
        let rgb = matches!(
            f.format,
            vk::Format::R8G8B8A8_UNORM
                | vk::Format::R8G8B8_UNORM
                | vk::Format::B8G8R8A8_UNORM
                | vk::Format::R8G8B8A8_SRGB
                | vk::Format::A2B10G10R10_UNORM_PACK32
        );
        let linear = f
            .format_features
            .contains(vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR)
            && (rgb
                || f.format_features.contains(
                    vk::FormatFeatureFlags::SAMPLED_IMAGE_YCBCR_CONVERSION_LINEAR_FILTER,
                ));
        let filter = if linear {
            vk::Filter::LINEAR
        } else {
            vk::Filter::NEAREST
        };
        let clamp = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let mut sampler = vk::SamplerCreateInfo::default()
            .min_filter(filter)
            .mag_filter(filter)
            .address_mode_u(clamp)
            .address_mode_v(clamp)
            .address_mode_w(clamp);
        let mut conversion = vk::SamplerYcbcrConversionInfo::default();
        if !rgb {
            let mut external = vk::ExternalFormatANDROID::default().external_format(a.external);
            let mut ci = vk::SamplerYcbcrConversionCreateInfo::default()
                .format(f.format)
                .ycbcr_model(f.suggested_ycbcr_model)
                .ycbcr_range(f.suggested_ycbcr_range)
                .components(f.sampler_ycbcr_conversion_components)
                .x_chroma_offset(f.suggested_x_chroma_offset)
                .y_chroma_offset(f.suggested_y_chroma_offset)
                .chroma_filter(filter);
            if a.external != 0 {
                ci = ci.push_next(&mut external)
            }
            a.conversion = d.create_sampler_ycbcr_conversion(&ci, None)?;
            conversion.conversion = a.conversion;
            sampler = sampler.push_next(&mut conversion);
        }
        a.sampler = d.create_sampler(&sampler, None)?;
        let ty = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let samplers = [a.sampler];
        let binding = vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(ty)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
            .immutable_samplers(&samplers);
        a.layout = d.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&[binding]),
            None,
        )?;
        let count = count * SLOTS;
        let size = vk::DescriptorPoolSize {
            ty,
            descriptor_count: count as u32 * 3,
        };
        a.pool = d.create_descriptor_pool(
            &vk::DescriptorPoolCreateInfo::default()
                .max_sets(count as u32)
                .pool_sizes(&[size]),
            None,
        )?;
        a.sets = d.allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(a.pool)
                .set_layouts(&vec![a.layout; count]),
        )?;
        Ok(a)
    }
    pub fn cached(&mut self, p: &Picture) -> bool {
        if let Some(t) = self.textures.iter().find(|t| t.key == p.buffer as usize) {
            self.current = Some(t.clone());
            true
        } else {
            false
        }
    }
    pub unsafe fn import(&mut self, p: &Picture, props: &Properties) -> Result<()> {
        let d = &self.gpu.device;
        let mut t = Texture {
            gpu: self.gpu,
            key: p.buffer as usize,
            image: vk::Image::null(),
            view: vk::ImageView::null(),
            memory: vk::DeviceMemory::null(),
            extent: props.extent,
        };
        let mut ext = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::ANDROID_HARDWARE_BUFFER_ANDROID);
        let mut format = vk::ExternalFormatANDROID::default().external_format(self.external);
        let mut ci = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(self.format)
            .extent(vk::Extent3D {
                width: props.extent[0],
                height: props.extent[1],
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .usage(vk::ImageUsageFlags::SAMPLED)
            .tiling(vk::ImageTiling::OPTIMAL)
            .push_next(&mut ext);
        if self.external != 0 {
            ci = ci.push_next(&mut format);
        }
        t.image = d.create_image(&ci, None)?;
        let mut import =
            vk::ImportAndroidHardwareBufferInfoANDROID::default().buffer(p.buffer.cast());
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(t.image);
        t.memory = d.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(props.size)
                .memory_type_index(props.types.trailing_zeros())
                .push_next(&mut import)
                .push_next(&mut dedicated),
            None,
        )?;
        d.bind_image_memory(t.image, t.memory, 0)?;
        let mut conv = vk::SamplerYcbcrConversionInfo::default().conversion(self.conversion);
        let mut view = vk::ImageViewCreateInfo::default()
            .image(t.image)
            .format(self.format)
            .view_type(vk::ImageViewType::TYPE_2D)
            .subresource_range(range());
        if self.conversion != vk::SamplerYcbcrConversion::null() {
            view = view.push_next(&mut conv)
        }
        t.view = d.create_image_view(&view, None)?;
        // Imported VkDeviceMemory counts as a reference to the AHB. Limit
        // stale allocations when switching between differently sized titles.
        self.textures.retain(|old| old.extent == t.extent);
        if self.textures.len() >= SLOTS {
            self.textures.remove(0);
        }
        let texture = Rc::new(t);
        self.current = Some(texture.clone());
        self.textures.push(texture);
        Ok(())
    }
    pub unsafe fn bind(&mut self, i: usize, p: &Arc<Picture>) -> (usize, vk::DescriptorSet, bool) {
        let t = self.current.as_ref().unwrap().clone();
        self.leases[i] = Some((t.clone(), p.clone()));
        let start = i * SLOTS;
        let slots = &mut self.bound[start..start + SLOTS];
        let key = Rc::downgrade(&t);
        if let Some(slot) = slots.iter().position(|old| old.ptr_eq(&key)) {
            return (start + slot, self.sets[start + slot], false);
        }
        // All commands using this swapchain image have retired at its fence.
        let slot = slots
            .iter()
            .position(|old| old.strong_count() == 0)
            .unwrap_or(0);
        slots[slot] = key;
        let set = self.sets[start + slot];
        let image = [vk::DescriptorImageInfo::default()
            .image_view(t.view)
            .image_layout(READ)];
        self.gpu.device.update_descriptor_sets(
            &[vk::WriteDescriptorSet::default()
                .dst_set(set)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(&image)],
            &[],
        );
        (start + slot, set, true)
    }
}
