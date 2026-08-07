//! Single-glyph Slug rendering through the retained ash/Vulkan target.
//!
//! The renderer deliberately uses the same 16-word glyph metadata, two-record
//! quadratic curve format, four-word directional headers, and packed absolute
//! band offsets exposed by [`crate::slug`]. The WGSL shader is compiled to
//! SPIR-V by `build.rs`; no CPU raster fallback is hidden in this path.
#![expect(
    clippy::multiple_unsafe_ops_per_block,
    clippy::semicolon_outside_block,
    reason = "the compact Vulkan FFI adapter groups related operations around one retained device"
)]
#![expect(
    clippy::undocumented_unsafe_blocks,
    reason = "Vulkan FFI safety is documented at the resource-boundary operations"
)]

use crate::EMBEDDED_FONT_ID;
use crate::slug::DEFAULT_BAND_SIZE_FONT_UNITS;
use crate::slug::SlugError;
use crate::slug::SlugFont;
use crate::slug::build_directional_bands;
use crate::slug::build_gpu_glyph_metadata;
use crate::vulkan_offscreen::VulkanDeviceFacts;
use crate::vulkan_offscreen::VulkanOffscreenAvailability;
use crate::vulkan_offscreen::VulkanOffscreenContext;
use crate::vulkan_offscreen::VulkanOffscreenError;
use crate::vulkan_offscreen::VulkanOffscreenReadback;
use crate::vulkan_offscreen::VulkanOffscreenSession;
use ash::vk;
use std::ffi::CString;
use std::fmt;
use std::ptr;
use std::slice;
use std::time::Duration;

include!(concat!(env!("OUT_DIR"), "/gpu_slug_shader.rs"));

const CELL_WORDS: usize = 12;
const GLYPH_WORDS: usize = 16;
const REGION_WORDS: usize = 4;
const FRAME_WORDS: usize = 16;
const STORAGE_BUFFER_USAGE: vk::BufferUsageFlags = vk::BufferUsageFlags::STORAGE_BUFFER;
const COMPUTE_TIMEOUT: Duration = Duration::from_secs(5);
const _: [(); CELL_WORDS] = [(); GPU_SLUG_SHADER_CELL_WORDS];
const _: [(); 4] = [(); GPU_SLUG_SHADER_MAX_COMBINING_GLYPHS];
const _: [(); REGION_WORDS] = [(); 4];
const _: [(); FRAME_WORDS] = [(); 16];

/// Input for one deterministic offscreen glyph render.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VulkanSlugRenderRequest {
    /// Unicode scalar resolved through the embedded face and `?` fallback.
    pub character: char,
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Font em size in physical pixels.
    pub font_size_pixels: f32,
}

impl Default for VulkanSlugRenderRequest {
    fn default() -> Self {
        Self {
            character: 'g',
            width: 256,
            height: 256,
            font_size_pixels: 256.0,
        }
    }
}

/// Result of a true Vulkan compute/readback render.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VulkanSlugRenderResult {
    /// Embedded font identity used for the render.
    pub font_id: &'static str,
    /// Rendered character after fallback resolution.
    pub resolved_character: char,
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Tightly packed top-left RGBA8 readback.
    pub rgba: Vec<u8>,
    /// Vulkan device facts for reproducibility diagnostics.
    pub device: VulkanDeviceFacts,
}

/// Typed failure from the Vulkan Slug demonstration.
#[derive(Debug)]
pub enum VulkanSlugError {
    /// The retained Vulkan target/runtime failed.
    Runtime(VulkanOffscreenError),
    /// The renderer-neutral geometry contract rejected the glyph.
    Slug(SlugError),
    /// The requested extent or scale cannot be represented by this demo.
    InvalidRequest(&'static str),
    /// A Vulkan object or operation failed while preparing the compute pass.
    Vulkan {
        operation: &'static str,
        source: vk::Result,
    },
}

impl fmt::Display for VulkanSlugError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Runtime(error) => write!(f, "Vulkan offscreen runtime: {error}"),
            Self::Slug(error) => write!(f, "Slug contract: {error}"),
            Self::InvalidRequest(reason) => write!(f, "invalid Vulkan Slug request: {reason}"),
            Self::Vulkan { operation, source } => {
                write!(f, "Vulkan {operation} failed: {source:?}")
            }
        }
    }
}

impl std::error::Error for VulkanSlugError {}

impl From<VulkanOffscreenError> for VulkanSlugError {
    fn from(error: VulkanOffscreenError) -> Self {
        Self::Runtime(error)
    }
}

impl From<SlugError> for VulkanSlugError {
    fn from(error: SlugError) -> Self {
        Self::Slug(error)
    }
}

/// Retained Vulkan context and per-session target namespace for the demo.
#[derive(Clone, Debug)]
pub struct VulkanSlugRenderer {
    context: VulkanOffscreenContext,
    session: VulkanOffscreenSession,
}

impl VulkanSlugRenderer {
    /// Probe the loader and no-window compute/readback device path.
    #[must_use]
    pub fn probe() -> VulkanOffscreenAvailability {
        VulkanOffscreenContext::probe()
    }

    /// Construct a retained no-window Vulkan renderer.
    ///
    /// # Errors
    ///
    /// Returns a typed error when the Vulkan loader, device, or retained target
    /// initialization is unavailable.
    pub fn new() -> Result<Self, VulkanSlugError> {
        let context = VulkanOffscreenContext::new()?;
        let session = context.create_session();
        Ok(Self { context, session })
    }

    /// Render one glyph through the WGSL-to-SPIR-V Slug compute shader.
    ///
    /// # Errors
    ///
    /// Returns a typed error when the request, outline contract, Vulkan target,
    /// pipeline, descriptor set, submission, or readback fails.
    pub fn render(
        &self,
        request: VulkanSlugRenderRequest,
    ) -> Result<VulkanSlugRenderResult, VulkanSlugError> {
        validate_request(request)?;
        let font = SlugFont::embedded()?;
        let geometry = font.glyph_geometry(request.character)?;
        let metrics = font.metrics();
        let bands = build_directional_bands(
            &geometry.curves,
            geometry.bounds,
            DEFAULT_BAND_SIZE_FONT_UNITS,
        )?;
        let packed_bands = bands.packed_words(geometry.curves.len())?;
        let metadata = build_gpu_glyph_metadata(&geometry, &bands, metrics, 0, 0)?;

        let target = self.session.target(request.width, request.height)?;
        let device_access = self.context.device_access();
        let resources = PassResources::new(
            &device_access,
            &geometry,
            metadata.into_words(),
            &packed_bands,
            request,
            metrics.ascender,
        )?;
        let readback = target.record_compute_and_readback(COMPUTE_TIMEOUT, None, |recording| {
            resources.record(recording, request.width, request.height)
        })?;

        Ok(VulkanSlugRenderResult {
            font_id: EMBEDDED_FONT_ID,
            resolved_character: geometry.resolved_character,
            width: readback.width,
            height: readback.height,
            rgba: readback.rgba,
            device: self.context.device_facts().clone(),
        })
    }
}

fn validate_request(request: VulkanSlugRenderRequest) -> Result<(), VulkanSlugError> {
    if request.width == 0 || request.height == 0 {
        return Err(VulkanSlugError::InvalidRequest("extent must be non-zero"));
    }
    if !request.font_size_pixels.is_finite() || request.font_size_pixels <= 0.0 {
        return Err(VulkanSlugError::InvalidRequest(
            "font size must be finite and positive",
        ));
    }
    Ok(())
}

struct PassResources<'a> {
    device: &'a ash::Device,
    shader_module: vk::ShaderModule,
    descriptor_set_layout: vk::DescriptorSetLayout,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    descriptor_pool: vk::DescriptorPool,
    cells: StorageBuffer<'a>,
    glyphs: StorageBuffer<'a>,
    curves: StorageBuffer<'a>,
    bands: StorageBuffer<'a>,
    regions: StorageBuffer<'a>,
    frame: StorageBuffer<'a>,
}

impl<'a> PassResources<'a> {
    #[expect(
        clippy::too_many_lines,
        reason = "pipeline/resource setup stays together so the descriptor ABI is auditable"
    )]
    fn new(
        access: &'a crate::vulkan_offscreen::VulkanOffscreenDeviceAccess<'a>,
        geometry: &crate::slug::GlyphGeometry,
        metadata: [u32; GLYPH_WORDS],
        packed_bands: &[u32],
        request: VulkanSlugRenderRequest,
        ascender: f32,
    ) -> Result<Self, VulkanSlugError> {
        let device = access.device();
        let curve_words: Vec<f32> = geometry
            .curves
            .iter()
            .flat_map(|curve| curve.gpu_vec4s().into_iter().flatten())
            .collect();
        let curve_bytes = bytes_of_slice(&curve_words);
        let cells = [0, u32::MAX, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        let glyphs = metadata;
        let regions = [0, 0, request.width, request.height];
        let frame = [
            request.width,
            request.height,
            1,
            1,
            request.width,
            request.height,
            0,
            0,
            0,
            0,
            1,
            0,
            ascender.to_bits(),
            0,
            request.font_size_pixels.to_bits(),
            0,
        ];

        let cells_buffer = StorageBuffer::new(access, bytes_of_slice(&cells))?;
        let glyphs_buffer = StorageBuffer::new(access, bytes_of_slice(&glyphs))?;
        let curves_buffer = StorageBuffer::new(access, curve_bytes)?;
        let bands_buffer = StorageBuffer::new(access, bytes_of_slice(packed_bands))?;
        let regions_buffer = StorageBuffer::new(access, bytes_of_slice(&regions))?;
        let frame_buffer = StorageBuffer::new(access, bytes_of_slice(&frame))?;

        let bindings = (0..7)
            .map(|binding| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(binding)
                    .descriptor_type(if binding == 0 {
                        vk::DescriptorType::STORAGE_IMAGE
                    } else {
                        vk::DescriptorType::STORAGE_BUFFER
                    })
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
            })
            .collect::<Vec<_>>();
        let layout_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
        let descriptor_set_layout = unsafe {
            device
                .create_descriptor_set_layout(&layout_info, None)
                .map_err(|source| VulkanSlugError::Vulkan {
                    operation: "create descriptor-set layout",
                    source,
                })?
        };

        let pipeline_layout_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(slice::from_ref(&descriptor_set_layout));
        let pipeline_layout = unsafe {
            device
                .create_pipeline_layout(&pipeline_layout_info, None)
                .map_err(|source| VulkanSlugError::Vulkan {
                    operation: "create pipeline layout",
                    source,
                })?
        };
        let shader_info = vk::ShaderModuleCreateInfo::default().code(GPU_SLUG_SHADER_WORDS);
        let shader_module = unsafe {
            device
                .create_shader_module(&shader_info, None)
                .map_err(|source| VulkanSlugError::Vulkan {
                    operation: "create shader module",
                    source,
                })?
        };
        let entry_point = CString::new(GPU_SLUG_SHADER_ENTRY)
            .expect("generated compute entry point should not contain NUL");
        let stage = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader_module)
            .name(entry_point.as_c_str());
        let pipeline_info = vk::ComputePipelineCreateInfo::default()
            .stage(stage)
            .layout(pipeline_layout);
        let pipeline = unsafe {
            device
                .create_compute_pipelines(
                    vk::PipelineCache::null(),
                    slice::from_ref(&pipeline_info),
                    None,
                )
                .map_err(|(_, source)| VulkanSlugError::Vulkan {
                    operation: "create compute pipeline",
                    source,
                })?[0]
        };
        let pool_sizes = [
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(6),
        ];
        let pool_info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(1)
            .pool_sizes(&pool_sizes);
        let descriptor_pool = unsafe {
            device
                .create_descriptor_pool(&pool_info, None)
                .map_err(|source| VulkanSlugError::Vulkan {
                    operation: "create descriptor pool",
                    source,
                })?
        };

        Ok(Self {
            device,
            shader_module,
            descriptor_set_layout,
            pipeline_layout,
            pipeline,
            descriptor_pool,
            cells: cells_buffer,
            glyphs: glyphs_buffer,
            curves: curves_buffer,
            bands: bands_buffer,
            regions: regions_buffer,
            frame: frame_buffer,
        })
    }

    fn record(
        &self,
        recording: &crate::vulkan_offscreen::VulkanOffscreenRecording<'_>,
        width: u32,
        height: u32,
    ) -> Result<(), VulkanOffscreenError> {
        let allocate_info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(self.descriptor_pool)
            .set_layouts(slice::from_ref(&self.descriptor_set_layout));
        let descriptor_set = unsafe {
            self.device
                .allocate_descriptor_sets(&allocate_info)
                .map_err(|source| VulkanOffscreenError::Operation {
                    operation: "allocate Slug descriptor set",
                    source,
                })?[0]
        };
        let image_info = vk::DescriptorImageInfo::default()
            .image_view(recording.image_view())
            .image_layout(vk::ImageLayout::GENERAL);
        let buffer_infos = [
            self.cells.descriptor(),
            self.glyphs.descriptor(),
            self.curves.descriptor(),
            self.bands.descriptor(),
            self.regions.descriptor(),
            self.frame.descriptor(),
        ];
        let mut writes = Vec::with_capacity(7);
        writes.push(
            vk::WriteDescriptorSet::default()
                .dst_set(descriptor_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .image_info(slice::from_ref(&image_info)),
        );
        for (index, buffer_info) in buffer_infos.iter().enumerate() {
            writes.push(
                vk::WriteDescriptorSet::default()
                    .dst_set(descriptor_set)
                    .dst_binding(u32::try_from(index + 1).expect("six storage buffers fit u32"))
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(slice::from_ref(buffer_info)),
            );
        }
        unsafe {
            self.device.update_descriptor_sets(&writes, &[]);
            self.device.cmd_bind_pipeline(
                recording.command_buffer(),
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline,
            );
            self.device.cmd_bind_descriptor_sets(
                recording.command_buffer(),
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline_layout,
                0,
                slice::from_ref(&descriptor_set),
                &[],
            );
            self.device.cmd_dispatch(
                recording.command_buffer(),
                width.div_ceil(8),
                height.div_ceil(8),
                1,
            );
        }
        Ok(())
    }
}

impl Drop for PassResources<'_> {
    fn drop(&mut self) {
        // The target callback does not return until the readback fence has
        // completed, so all pass-local resources are safe to retire here.
        unsafe {
            self.device
                .destroy_descriptor_pool(self.descriptor_pool, None);
            self.device.destroy_pipeline(self.pipeline, None);
            self.device.destroy_shader_module(self.shader_module, None);
            self.device
                .destroy_pipeline_layout(self.pipeline_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.descriptor_set_layout, None);
        }
    }
}

struct StorageBuffer<'a> {
    device: &'a ash::Device,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    size: vk::DeviceSize,
}

impl<'a> StorageBuffer<'a> {
    fn new(
        access: &'a crate::vulkan_offscreen::VulkanOffscreenDeviceAccess<'a>,
        bytes: &[u8],
    ) -> Result<Self, VulkanSlugError> {
        let device = access.device();
        let size = u64::try_from(bytes.len().max(4)).expect("buffer byte length fits u64");
        let buffer_info = vk::BufferCreateInfo::default()
            .size(size)
            .usage(STORAGE_BUFFER_USAGE)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let buffer = unsafe {
            device
                .create_buffer(&buffer_info, None)
                .map_err(|source| VulkanSlugError::Vulkan {
                    operation: "create storage buffer",
                    source,
                })?
        };
        let requirements = unsafe { device.get_buffer_memory_requirements(buffer) };
        let memory_properties = unsafe {
            access
                .instance()
                .get_physical_device_memory_properties(access.physical_device())
        };
        let memory_type_index = find_memory_type(
            requirements.memory_type_bits,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            &memory_properties,
        )
        .ok_or(VulkanSlugError::InvalidRequest(
            "Vulkan device has no host-visible coherent storage-buffer memory",
        ))?;
        let allocation_info = vk::MemoryAllocateInfo::default()
            .allocation_size(requirements.size.max(size))
            .memory_type_index(memory_type_index);
        let memory = unsafe {
            device
                .allocate_memory(&allocation_info, None)
                .map_err(|source| VulkanSlugError::Vulkan {
                    operation: "allocate storage-buffer memory",
                    source,
                })?
        };
        unsafe {
            device
                .bind_buffer_memory(buffer, memory, 0)
                .map_err(|source| VulkanSlugError::Vulkan {
                    operation: "bind storage-buffer memory",
                    source,
                })?;
            let mapped = device
                .map_memory(memory, 0, size, vk::MemoryMapFlags::empty())
                .map_err(|source| VulkanSlugError::Vulkan {
                    operation: "map storage-buffer memory",
                    source,
                })?;
            // SAFETY: `mapped` is a live mapping of at least `size` bytes and
            // `bytes` is copied into its non-overlapping host-visible range.
            ptr::copy_nonoverlapping(bytes.as_ptr(), mapped.cast::<u8>(), bytes.len());
            device.unmap_memory(memory);
        }
        Ok(Self {
            device,
            buffer,
            memory,
            size,
        })
    }

    fn descriptor(&self) -> vk::DescriptorBufferInfo {
        vk::DescriptorBufferInfo::default()
            .buffer(self.buffer)
            .offset(0)
            .range(self.size)
    }
}

impl Drop for StorageBuffer<'_> {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_buffer(self.buffer, None);
            self.device.free_memory(self.memory, None);
        }
    }
}

fn bytes_of_slice<T>(values: &[T]) -> &[u8] {
    let length = values
        .len()
        .checked_mul(core::mem::size_of::<T>())
        .expect("GPU buffer byte length fits usize");
    // SAFETY: `values` is a valid contiguous slice, and the byte slice has the
    // same allocation, alignment, and lifetime.
    unsafe { slice::from_raw_parts(values.as_ptr().cast::<u8>(), length) }
}

fn find_memory_type(
    type_bits: u32,
    required: vk::MemoryPropertyFlags,
    properties: &vk::PhysicalDeviceMemoryProperties,
) -> Option<u32> {
    (0..properties.memory_type_count).find(|index| {
        let supported = type_bits & (1_u32 << index) != 0;
        let flags = properties.memory_types[usize::try_from(*index).expect("memory type index")]
            .property_flags;
        supported && flags.contains(required)
    })
}

/// Expose the shader identity for backend diagnostics.
#[must_use]
pub const fn shader_source_identity() -> u64 {
    GPU_SLUG_SHADER_SOURCE_FNV1A64
}

/// Return a readback as a convenient owned RGBA result.
#[must_use]
pub fn readback_pixels(readback: VulkanOffscreenReadback) -> Vec<u8> {
    readback.rgba
}
