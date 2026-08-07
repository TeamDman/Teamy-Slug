//! Single-glyph Slug rendering through an offscreen Direct3D 12 compute pass.
//!
//! This is intentionally Windows-only and headless. It uses the same packed
//! curve and directional-band buffers as the Vulkan backend, compiles the
//! repository-owned HLSL with the Windows SDK's FXC, and reads back a packed
//! RGBA8 buffer after a fence-completed GPU dispatch.
#![expect(
    clippy::multiple_unsafe_ops_per_block,
    clippy::semicolon_outside_block,
    clippy::too_many_lines,
    clippy::borrow_as_ptr,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::too_many_arguments,
    clippy::undocumented_unsafe_blocks,
    clippy::wildcard_imports,
    reason = "the compact Direct3D 12 FFI adapter groups related device operations and Windows SDK types"
)]

use crate::EMBEDDED_FONT_ID;
use crate::slug::DEFAULT_BAND_SIZE_FONT_UNITS;
use crate::slug::SlugFont;
use crate::slug::build_directional_bands;
use crate::slug::build_gpu_glyph_metadata;
use std::ffi::c_void;
use std::fmt;
use std::mem::ManuallyDrop;
use std::ptr;
use std::slice;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Threading::CreateEventW;
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::System::Threading::WaitForSingleObjectEx;
use windows::core::Interface;
use windows::core::Owned;
use windows::core::Result as WindowsResult;

const COMPILED_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/directx_slug_cs.cso"));
const SHADER_RESOURCE_DESCRIPTOR_COUNT: u32 = 3;
const UAV_DESCRIPTOR_INDEX: usize = 3;
const FENCE_VALUE: u64 = 1;

/// Input for one deterministic offscreen DirectX glyph render.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectXSlugRenderRequest {
    /// Unicode scalar resolved through the embedded face and `?` fallback.
    pub character: char,
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Font em size in physical pixels.
    pub font_size_pixels: f32,
}

impl Default for DirectXSlugRenderRequest {
    fn default() -> Self {
        Self {
            character: 'g',
            width: 256,
            height: 256,
            font_size_pixels: 256.0,
        }
    }
}

/// Facts describing the adapter used for a DirectX render.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirectXDeviceFacts {
    /// Human-readable DXGI adapter description.
    pub adapter_name: String,
    /// Adapter vendor identifier.
    pub vendor_id: u32,
    /// Adapter device identifier.
    pub device_id: u32,
    /// Adapter-local dedicated video memory in bytes.
    pub dedicated_video_memory: u64,
    /// Whether the adapter is software-rendered.
    pub software: bool,
}

/// Result of a true Direct3D 12 compute/readback render.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirectXSlugRenderResult {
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
    /// DirectX adapter facts for reproducibility diagnostics.
    pub device: DirectXDeviceFacts,
}

/// Typed availability result for the Windows-only DirectX demonstration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DirectXAvailability {
    /// A hardware D3D12 adapter and queue are available.
    Available(DirectXDeviceFacts),
    /// The host cannot run the requested backend.
    Unavailable(String),
}

/// Typed failure from the Direct3D 12 Slug demonstration.
#[derive(Debug)]
pub enum DirectXSlugError {
    /// A Windows/DXGI/D3D12 API call failed.
    Api {
        operation: &'static str,
        source: windows::core::Error,
    },
    /// The requested extent or scale is invalid.
    InvalidRequest(&'static str),
    /// The renderer-neutral geometry contract rejected the glyph.
    Slug(crate::slug::SlugError),
}

impl fmt::Display for DirectXSlugError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Api { operation, source } => {
                write!(f, "Direct3D 12 {operation} failed: {source}")
            }
            Self::InvalidRequest(reason) => write!(f, "invalid Direct3D 12 Slug request: {reason}"),
            Self::Slug(error) => write!(f, "Slug contract: {error}"),
        }
    }
}

impl std::error::Error for DirectXSlugError {}

impl From<crate::slug::SlugError> for DirectXSlugError {
    fn from(error: crate::slug::SlugError) -> Self {
        Self::Slug(error)
    }
}

/// Retained D3D12 device and direct queue used by the headless demo.
#[derive(Debug)]
pub struct DirectXSlugRenderer {
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    facts: DirectXDeviceFacts,
}

impl DirectXSlugRenderer {
    /// Probe for a hardware Direct3D 12 adapter without opening a window.
    #[must_use]
    pub fn probe() -> DirectXAvailability {
        match create_device_bundle() {
            Ok((_, _, facts)) => DirectXAvailability::Available(facts),
            Err(error) => DirectXAvailability::Unavailable(error.to_string()),
        }
    }

    /// Create the retained hardware D3D12 renderer.
    ///
    /// # Errors
    ///
    /// Returns a typed API error when DXGI or D3D12 cannot create a hardware
    /// adapter, device, or direct command queue.
    pub fn new() -> Result<Self, DirectXSlugError> {
        let (device, queue, facts) = create_device_bundle()?;
        Ok(Self {
            device,
            queue,
            facts,
        })
    }

    /// Render one glyph through the compiled HLSL compute shader.
    ///
    /// # Errors
    ///
    /// Returns a typed error when the request, outline contract, D3D12 resource
    /// setup, command submission, fence wait, or readback fails.
    pub fn render(
        &self,
        request: DirectXSlugRenderRequest,
    ) -> Result<DirectXSlugRenderResult, DirectXSlugError> {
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
        let curve_words: Vec<f32> = geometry
            .curves
            .iter()
            .flat_map(|curve| curve.gpu_vec4s().into_iter().flatten())
            .collect();
        let curve_bytes = bytes_of_slice(&curve_words);
        let glyph_words = metadata.into_words();
        let glyph_bytes = bytes_of_slice(&glyph_words);
        let band_bytes = bytes_of_slice(&packed_bands);
        let scale = request.font_size_pixels / f32::from(metrics.units_per_em);
        let centered_offset = ((request.width as f32 - geometry.advance * scale) * 0.5).max(0.0);
        let params = [
            request.width,
            request.height,
            scale.to_bits(),
            metrics.ascender.to_bits(),
            centered_offset.to_bits(),
            0,
            0,
            0,
        ];
        let params_bytes = bytes_of_slice(&params);
        let pixel_count = u64::from(request.width)
            .checked_mul(u64::from(request.height))
            .ok_or(DirectXSlugError::InvalidRequest(
                "pixel count overflows u64",
            ))?;
        let output_bytes = pixel_count
            .checked_mul(4)
            .ok_or(DirectXSlugError::InvalidRequest(
                "output size overflows u64",
            ))?;

        let allocator: ID3D12CommandAllocator = api("create command allocator", unsafe {
            self.device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
        })?;
        let command_list: ID3D12GraphicsCommandList = api("create command list", unsafe {
            self.device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
        })?;
        let root_signature = create_root_signature(&self.device)?;
        let pipeline = create_pipeline(&self.device, &root_signature)?;
        let glyph_buffer = create_upload_buffer(&self.device, glyph_bytes)?;
        let curve_buffer = create_upload_buffer(&self.device, curve_bytes)?;
        let band_buffer = create_upload_buffer(&self.device, band_bytes)?;
        let params_buffer = create_upload_buffer(&self.device, params_bytes)?;
        let output_buffer = create_default_buffer(
            &self.device,
            output_bytes,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        )?;
        let readback_buffer = create_readback_buffer(&self.device, output_bytes)?;
        let descriptor_heap = create_descriptors(
            &self.device,
            &glyph_buffer,
            &curve_buffer,
            &band_buffer,
            &output_buffer,
            geometry.curves.len() * 2,
            packed_bands.len(),
            output_bytes / 4,
        )?;

        unsafe {
            command_list.SetDescriptorHeaps(&[Some(descriptor_heap.clone())]);
            command_list.SetComputeRootSignature(&root_signature);
            command_list.SetComputeRootConstantBufferView(0, params_buffer.GetGPUVirtualAddress());
            command_list.SetComputeRootDescriptorTable(
                1,
                descriptor_heap.GetGPUDescriptorHandleForHeapStart(),
            );
            let mut uav_handle = descriptor_heap.GetGPUDescriptorHandleForHeapStart();
            let descriptor_size = self
                .device
                .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            uav_handle.ptr += u64::from(descriptor_size) * UAV_DESCRIPTOR_INDEX as u64;
            command_list.SetComputeRootDescriptorTable(2, uav_handle);
            command_list.SetPipelineState(&pipeline);
            command_list.Dispatch(request.width.div_ceil(8), request.height.div_ceil(8), 1);
            let barrier = D3D12_RESOURCE_BARRIER {
                Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
                Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
                Anonymous: D3D12_RESOURCE_BARRIER_0 {
                    Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                        pResource: ManuallyDrop::new(Some(output_buffer.clone())),
                        StateBefore: D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                        StateAfter: D3D12_RESOURCE_STATE_COPY_SOURCE,
                        Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    }),
                },
            };
            command_list.ResourceBarrier(&[barrier]);
            command_list.CopyBufferRegion(&readback_buffer, 0, &output_buffer, 0, output_bytes);
            api("close command list", command_list.Close())?;
        }

        let command_lists = [Some(command_list.cast::<ID3D12CommandList>().map_err(
            |source| DirectXSlugError::Api {
                operation: "cast command list",
                source,
            },
        )?)];
        unsafe {
            self.queue.ExecuteCommandLists(&command_lists);
        }
        let fence: ID3D12Fence = api("create fence", unsafe {
            self.device.CreateFence(0, D3D12_FENCE_FLAG_NONE)
        })?;
        let event = api("create fence event", unsafe {
            CreateEventW(None, false, false, None)
        })?;
        let event = unsafe { Owned::new(event) };
        api("signal fence", unsafe {
            self.queue.Signal(&fence, FENCE_VALUE)
        })?;
        api("arm fence event", unsafe {
            fence.SetEventOnCompletion(FENCE_VALUE, *event)
        })?;
        unsafe {
            WaitForSingleObjectEx(*event, INFINITE, false);
        }

        let mut mapped = ptr::null_mut();
        unsafe {
            api(
                "map DirectX readback",
                readback_buffer.Map(0, None, Some(&mut mapped)),
            )?;
            let bytes = slice::from_raw_parts(mapped.cast::<u8>(), output_bytes as usize);
            let rgba = bytes.to_vec();
            readback_buffer.Unmap(0, None);
            Ok(DirectXSlugRenderResult {
                font_id: EMBEDDED_FONT_ID,
                resolved_character: geometry.resolved_character,
                width: request.width,
                height: request.height,
                rgba,
                device: self.facts.clone(),
            })
        }
    }
}

fn validate_request(request: DirectXSlugRenderRequest) -> Result<(), DirectXSlugError> {
    if request.width == 0 || request.height == 0 {
        return Err(DirectXSlugError::InvalidRequest("extent must be non-zero"));
    }
    if !request.font_size_pixels.is_finite() || request.font_size_pixels <= 0.0 {
        return Err(DirectXSlugError::InvalidRequest(
            "font size must be finite and positive",
        ));
    }
    Ok(())
}

fn create_device_bundle()
-> Result<(ID3D12Device, ID3D12CommandQueue, DirectXDeviceFacts), DirectXSlugError> {
    let factory: IDXGIFactory4 = api("create DXGI factory", unsafe {
        CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))
    })?;
    let mut selected = None;
    for index in 0.. {
        let adapter = match unsafe { factory.EnumAdapters1(index) } {
            Ok(adapter) => adapter,
            Err(error) if error.code() == DXGI_ERROR_NOT_FOUND => break,
            Err(source) => {
                return Err(DirectXSlugError::Api {
                    operation: "enumerate DXGI adapters",
                    source,
                });
            }
        };
        let description = api("query DXGI adapter", unsafe { adapter.GetDesc1() })?;
        let software = (description.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0;
        if software {
            continue;
        }
        let mut test_device: Option<ID3D12Device> = None;
        if unsafe { D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut test_device) }.is_ok()
        {
            selected = Some((adapter, description));
            break;
        }
    }
    let (adapter, description) = selected.ok_or_else(|| DirectXSlugError::Api {
        operation: "select hardware D3D12 adapter",
        source: windows::core::Error::from(E_FAIL),
    })?;
    let mut device = None;
    api("create D3D12 device", unsafe {
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device)
    })?;
    let device: ID3D12Device = device.ok_or_else(|| DirectXSlugError::Api {
        operation: "obtain D3D12 device",
        source: windows::core::Error::from(E_FAIL),
    })?;
    let queue = api("create D3D12 command queue", unsafe {
        device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
            Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
            ..Default::default()
        })
    })?;
    let adapter_name = String::from_utf16_lossy(&description.Description)
        .trim_end_matches('\0')
        .to_owned();
    let facts = DirectXDeviceFacts {
        adapter_name,
        vendor_id: description.VendorId,
        device_id: description.DeviceId,
        dedicated_video_memory: u64::try_from(description.DedicatedVideoMemory).unwrap_or(u64::MAX),
        software: false,
    };
    Ok((device, queue, facts))
}

fn create_root_signature(device: &ID3D12Device) -> Result<ID3D12RootSignature, DirectXSlugError> {
    let srv_range = D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: SHADER_RESOURCE_DESCRIPTOR_COUNT,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND,
    };
    let uav_range = D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
        NumDescriptors: 1,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND,
    };
    let parameters = [
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_CBV,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR {
                    ShaderRegister: 0,
                    RegisterSpace: 0,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: &srv_range,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: &uav_range,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
    ];
    let description = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: parameters.len() as u32,
        pParameters: parameters.as_ptr(),
        Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        ..Default::default()
    };
    let mut signature = None;
    let mut error = None;
    api("serialize root signature", unsafe {
        D3D12SerializeRootSignature(
            &description,
            D3D_ROOT_SIGNATURE_VERSION_1,
            &mut signature,
            Some(&mut error),
        )
    })?;
    let signature = signature.ok_or_else(|| DirectXSlugError::Api {
        operation: "obtain serialized root signature",
        source: windows::core::Error::from(E_FAIL),
    })?;
    let bytes = unsafe {
        slice::from_raw_parts(
            signature.GetBufferPointer().cast::<u8>(),
            signature.GetBufferSize(),
        )
    };
    api("create root signature", unsafe {
        device.CreateRootSignature(0, bytes)
    })
}

fn create_pipeline(
    device: &ID3D12Device,
    root_signature: &ID3D12RootSignature,
) -> Result<ID3D12PipelineState, DirectXSlugError> {
    let description = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        pRootSignature: ManuallyDrop::new(Some(root_signature.clone())),
        CS: D3D12_SHADER_BYTECODE {
            pShaderBytecode: COMPILED_SHADER.as_ptr().cast::<c_void>(),
            BytecodeLength: COMPILED_SHADER.len(),
        },
        ..Default::default()
    };
    api("create compute pipeline", unsafe {
        device.CreateComputePipelineState(&description)
    })
}

fn create_upload_buffer(
    device: &ID3D12Device,
    bytes: &[u8],
) -> Result<ID3D12Resource, DirectXSlugError> {
    let buffer = create_buffer(
        device,
        u64::try_from(bytes.len().max(4)).expect("buffer length fits u64"),
        D3D12_HEAP_TYPE_UPLOAD,
        D3D12_RESOURCE_STATE_GENERIC_READ,
    )?;
    unsafe {
        let mut mapped = ptr::null_mut();
        api("map upload buffer", buffer.Map(0, None, Some(&mut mapped)))?;
        ptr::copy_nonoverlapping(bytes.as_ptr(), mapped.cast::<u8>(), bytes.len());
        buffer.Unmap(0, None);
    }
    Ok(buffer)
}

fn create_default_buffer(
    device: &ID3D12Device,
    size: u64,
    flags: D3D12_RESOURCE_FLAGS,
    state: D3D12_RESOURCE_STATES,
) -> Result<ID3D12Resource, DirectXSlugError> {
    create_buffer_with_flags(device, size, D3D12_HEAP_TYPE_DEFAULT, state, flags)
}

fn create_readback_buffer(
    device: &ID3D12Device,
    size: u64,
) -> Result<ID3D12Resource, DirectXSlugError> {
    create_buffer(
        device,
        size,
        D3D12_HEAP_TYPE_READBACK,
        D3D12_RESOURCE_STATE_COPY_DEST,
    )
}

fn create_buffer(
    device: &ID3D12Device,
    size: u64,
    heap_type: D3D12_HEAP_TYPE,
    state: D3D12_RESOURCE_STATES,
) -> Result<ID3D12Resource, DirectXSlugError> {
    create_buffer_with_flags(device, size, heap_type, state, D3D12_RESOURCE_FLAG_NONE)
}

fn create_buffer_with_flags(
    device: &ID3D12Device,
    size: u64,
    heap_type: D3D12_HEAP_TYPE,
    state: D3D12_RESOURCE_STATES,
    flags: D3D12_RESOURCE_FLAGS,
) -> Result<ID3D12Resource, DirectXSlugError> {
    let description = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        ..Default::default()
    };
    let mut resource = None;
    api("create committed buffer", unsafe {
        device.CreateCommittedResource(
            &D3D12_HEAP_PROPERTIES {
                Type: heap_type,
                ..Default::default()
            },
            D3D12_HEAP_FLAG_NONE,
            &description,
            state,
            None,
            &mut resource,
        )
    })?;
    resource.ok_or_else(|| DirectXSlugError::Api {
        operation: "obtain committed buffer",
        source: windows::core::Error::from(E_FAIL),
    })
}

fn create_descriptors(
    device: &ID3D12Device,
    glyphs: &ID3D12Resource,
    curves: &ID3D12Resource,
    bands: &ID3D12Resource,
    output: &ID3D12Resource,
    curve_count: usize,
    band_count: usize,
    output_count: u64,
) -> Result<ID3D12DescriptorHeap, DirectXSlugError> {
    let heap: ID3D12DescriptorHeap = api("create shader-visible descriptor heap", unsafe {
        device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 4,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            ..Default::default()
        })
    })?;
    let descriptor_size =
        unsafe { device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) }
            as usize;
    let mut handle = unsafe { heap.GetCPUDescriptorHandleForHeapStart() };
    let glyph_desc = shader_resource_view(DXGI_FORMAT_R32_UINT, 16);
    let curve_desc = shader_resource_view(DXGI_FORMAT_R32G32B32A32_FLOAT, curve_count);
    let band_desc = shader_resource_view(DXGI_FORMAT_R32_UINT, band_count);
    unsafe {
        device.CreateShaderResourceView(glyphs, Some(&glyph_desc), handle);
        handle.ptr += descriptor_size;
        device.CreateShaderResourceView(curves, Some(&curve_desc), handle);
        handle.ptr += descriptor_size;
        device.CreateShaderResourceView(bands, Some(&band_desc), handle);
        handle.ptr += descriptor_size;
        let uav_desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R32_UINT,
            ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_UAV {
                    FirstElement: 0,
                    NumElements: u32::try_from(output_count).unwrap_or(u32::MAX),
                    StructureByteStride: 0,
                    CounterOffsetInBytes: 0,
                    Flags: D3D12_BUFFER_UAV_FLAG_NONE,
                },
            },
        };
        device.CreateUnorderedAccessView(output, None, Some(&uav_desc), handle);
    }
    Ok(heap)
}

fn shader_resource_view(
    format: DXGI_FORMAT,
    element_count: usize,
) -> D3D12_SHADER_RESOURCE_VIEW_DESC {
    D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Buffer: D3D12_BUFFER_SRV {
                FirstElement: 0,
                NumElements: u32::try_from(element_count).unwrap_or(u32::MAX),
                StructureByteStride: 0,
                Flags: D3D12_BUFFER_SRV_FLAG_NONE,
            },
        },
    }
}

fn bytes_of_slice<T>(values: &[T]) -> &[u8] {
    let length = values
        .len()
        .checked_mul(core::mem::size_of::<T>())
        .expect("DirectX buffer byte length fits usize");
    // SAFETY: the byte slice aliases the same contiguous allocation and does
    // not outlive the source slice.
    unsafe { slice::from_raw_parts(values.as_ptr().cast::<u8>(), length) }
}

fn api<T>(operation: &'static str, result: WindowsResult<T>) -> Result<T, DirectXSlugError> {
    result.map_err(|source| DirectXSlugError::Api { operation, source })
}
