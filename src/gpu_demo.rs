//! GPU-only scene presentation for the interactive demo.
//!
//! The demo deliberately does not use the offscreen/readback renderers. Those
//! APIs are retained for correctness tests and fixtures. This module uploads
//! Slug's curve and directional-band contract once, evaluates coverage in a
//! compute shader for every swapchain pixel, and presents through native GPU
//! swapchains.

#![expect(
    clippy::borrow_as_ptr,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::if_not_else,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::multiple_unsafe_ops_per_block,
    clippy::semicolon_outside_block,
    clippy::too_many_lines,
    clippy::undocumented_unsafe_blocks,
    clippy::wildcard_imports,
    reason = "The demo owns compact graphics API adapters and converts bounded window dimensions."
)]

use crate::slug::DEFAULT_BAND_SIZE_FONT_UNITS;
use crate::slug::SlugFont;
use crate::slug::SlugFontMetrics;
use crate::slug::build_directional_bands;
use crate::slug::build_gpu_glyph_metadata;
use eyre::Context;
use eyre::Result;
use raw_window_handle::HasWindowHandle;
use raw_window_handle::RawWindowHandle;
use std::ffi::c_void;
use std::fs;
use std::mem::ManuallyDrop;
use std::path::Path;
use std::path::PathBuf;
use std::ptr;
use std::slice;
use winit::window::Window;

mod gpu_demo_shader {
    include!(concat!(env!("OUT_DIR"), "/demo_slug_shader.rs"));
}

/// Canonical RGBA8 pixels read back from one demo backend's GPU output image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DemoGpuFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl DemoGpuFrame {
    fn from_bgra(width: u32, height: u32, row_pitch: usize, bytes: &[u8]) -> Result<Self> {
        let visible_row_bytes = usize::try_from(width)
            .ok()
            .and_then(|width| width.checked_mul(4))
            .ok_or_else(|| eyre::eyre!("demo frame row length overflows"))?;
        let height_usize =
            usize::try_from(height).wrap_err("demo frame height does not fit in memory")?;
        let required_bytes = row_pitch
            .checked_mul(height_usize)
            .ok_or_else(|| eyre::eyre!("demo frame readback length overflows"))?;
        if row_pitch < visible_row_bytes || bytes.len() < required_bytes {
            return Err(eyre::eyre!(
                "demo frame readback is malformed: row pitch {row_pitch}, visible row {visible_row_bytes}, bytes {}, required {required_bytes}",
                bytes.len()
            ));
        }
        let mut rgba = vec![0_u8; visible_row_bytes * height_usize];
        for row in 0..height_usize {
            let source = &bytes[row * row_pitch..row * row_pitch + visible_row_bytes];
            let destination = &mut rgba[row * visible_row_bytes..(row + 1) * visible_row_bytes];
            destination.copy_from_slice(source);
            for pixel in destination.chunks_exact_mut(4) {
                pixel.swap(0, 2);
            }
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    fn save_png(&self, path: &Path) -> Result<()> {
        let row_bytes = usize::try_from(self.width)
            .ok()
            .and_then(|width| width.checked_mul(4))
            .ok_or_else(|| eyre::eyre!("PNG row length overflows"))?;
        let expected = row_bytes
            .checked_mul(usize::try_from(self.height).unwrap_or_default())
            .ok_or_else(|| eyre::eyre!("PNG pixel length overflows"))?;
        if self.rgba.len() != expected {
            return Err(eyre::eyre!(
                "cannot write malformed demo frame: {} bytes for {expected} pixels",
                self.rgba.len()
            ));
        }
        let mut scanlines = Vec::with_capacity((row_bytes + 1) * self.height as usize);
        for row in self.rgba.chunks_exact(row_bytes) {
            scanlines.push(0);
            scanlines.extend_from_slice(row);
        }
        let mut compressed = vec![0x78, 0x01];
        for (index, block) in scanlines.chunks(65_535).enumerate() {
            let final_block = index + 1 == scanlines.len().div_ceil(65_535);
            compressed.push(u8::from(final_block));
            let length = u16::try_from(block.len()).unwrap_or(u16::MAX);
            compressed.extend_from_slice(&length.to_le_bytes());
            compressed.extend_from_slice(&(!length).to_le_bytes());
            compressed.extend_from_slice(block);
        }
        let mut adler_first = 1_u32;
        let mut adler_second = 0_u32;
        for byte in &scanlines {
            adler_first = (adler_first + u32::from(*byte)) % 65_521;
            adler_second = (adler_second + adler_first) % 65_521;
        }
        compressed.extend_from_slice(&((adler_second << 16) | adler_first).to_be_bytes());

        let mut png = Vec::new();
        png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        png_chunk(
            &mut png,
            *b"IHDR",
            &[
                self.width.to_be_bytes().as_slice(),
                self.height.to_be_bytes().as_slice(),
                &[8, 6, 0, 0, 0],
            ]
            .concat(),
        );
        png_chunk(&mut png, *b"IDAT", &compressed);
        png_chunk(&mut png, *b"IEND", &[]);
        fs::write(path, png).wrap_err_with(|| format!("failed to write PNG {}", path.display()))?;
        Ok(())
    }

    fn diff(&self, other: &Self) -> Result<(Self, DemoFrameComparison)> {
        if (self.width, self.height) != (other.width, other.height) {
            return Err(eyre::eyre!(
                "demo backend frames have different dimensions: {}x{} vs {}x{}",
                self.width,
                self.height,
                other.width,
                other.height
            ));
        }
        let mut pixels = Vec::with_capacity(self.rgba.len());
        let mut max_delta = 0_u8;
        let mut total_delta = 0_u64;
        let mut mismatched_pixels = 0_u64;
        for (left, right) in self.rgba.chunks_exact(4).zip(other.rgba.chunks_exact(4)) {
            let mut pixel_mismatch = false;
            for channel in 0..4 {
                let delta = left[channel].abs_diff(right[channel]);
                max_delta = max_delta.max(delta);
                total_delta += u64::from(delta);
                pixel_mismatch |= delta != 0;
                pixels.push(delta.saturating_mul(8));
            }
            if pixel_mismatch {
                mismatched_pixels += 1;
            }
        }
        let pixels_count = u64::from(self.width) * u64::from(self.height);
        let channel_count = pixels_count * 4;
        for pixel in pixels.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        Ok((
            Self {
                width: self.width,
                height: self.height,
                rgba: pixels,
            },
            DemoFrameComparison {
                width: self.width,
                height: self.height,
                max_channel_delta: max_delta,
                mean_channel_delta: if channel_count == 0 {
                    0.0
                } else {
                    total_delta as f32 / channel_count as f32 / 255.0
                },
                mismatched_pixels,
                pixels: pixels_count,
            },
        ))
    }
}

/// Pixel comparison summary for one synchronized Vulkan/DirectX demo frame.
#[derive(Clone, Copy, Debug)]
pub struct DemoFrameComparison {
    pub width: u32,
    pub height: u32,
    pub max_channel_delta: u8,
    pub mean_channel_delta: f32,
    pub mismatched_pixels: u64,
    pub pixels: u64,
}

/// Files produced by one two-backend demo capture.
#[derive(Clone, Debug)]
pub struct DemoCaptureResult {
    pub frame_index: u32,
    pub comparison: DemoFrameComparison,
    pub vulkan_png: PathBuf,
    pub directx_png: PathBuf,
    pub diff_png: PathBuf,
    pub side_by_side_png: PathBuf,
    pub report_json: PathBuf,
}

pub fn save_demo_capture(
    directory: &Path,
    frame_index: u32,
    vulkan: &DemoGpuFrame,
    directx: &DemoGpuFrame,
) -> Result<DemoCaptureResult> {
    fs::create_dir_all(directory)
        .wrap_err_with(|| format!("failed to create capture directory {}", directory.display()))?;
    let stem = format!("{frame_index:03}");
    let vulkan_png = directory.join(format!("vulkan-{stem}.png"));
    let directx_png = directory.join(format!("directx-{stem}.png"));
    let diff_png = directory.join(format!("diff-{stem}.png"));
    let side_by_side_png = directory.join(format!("side-by-side-{stem}.png"));
    let report_json = directory.join(format!("comparison-{stem}.json"));
    vulkan.save_png(&vulkan_png)?;
    directx.save_png(&directx_png)?;
    let (diff, comparison) = vulkan.diff(directx)?;
    diff.save_png(&diff_png)?;
    let side_by_side = side_by_side(vulkan, directx)?;
    side_by_side.save_png(&side_by_side_png)?;
    let report = format!(
        "{{\n  \"frame\": {frame_index},\n  \"width\": {},\n  \"height\": {},\n  \"max_channel_delta\": {},\n  \"mean_channel_delta\": {:.9},\n  \"mismatched_pixels\": {},\n  \"pixels\": {},\n  \"vulkan_png\": \"{}\",\n  \"directx_png\": \"{}\",\n  \"diff_png\": \"{}\",\n  \"side_by_side_png\": \"{}\"\n}}\n",
        comparison.width,
        comparison.height,
        comparison.max_channel_delta,
        comparison.mean_channel_delta,
        comparison.mismatched_pixels,
        comparison.pixels,
        vulkan_png.file_name().unwrap_or_default().to_string_lossy(),
        directx_png
            .file_name()
            .unwrap_or_default()
            .to_string_lossy(),
        diff_png.file_name().unwrap_or_default().to_string_lossy(),
        side_by_side_png
            .file_name()
            .unwrap_or_default()
            .to_string_lossy(),
    );
    fs::write(&report_json, report).wrap_err_with(|| {
        format!(
            "failed to write comparison report {}",
            report_json.display()
        )
    })?;
    Ok(DemoCaptureResult {
        frame_index,
        comparison,
        vulkan_png,
        directx_png,
        diff_png,
        side_by_side_png,
        report_json,
    })
}

fn side_by_side(left: &DemoGpuFrame, right: &DemoGpuFrame) -> Result<DemoGpuFrame> {
    if (left.width, left.height) != (right.width, right.height) {
        return Err(eyre::eyre!(
            "cannot combine demo frames with different dimensions"
        ));
    }
    let row_bytes = usize::try_from(left.width)
        .ok()
        .and_then(|width| width.checked_mul(4))
        .ok_or_else(|| eyre::eyre!("side-by-side row length overflows"))?;
    let mut rgba = Vec::with_capacity(left.rgba.len() * 2);
    for (left_row, right_row) in left
        .rgba
        .chunks_exact(row_bytes)
        .zip(right.rgba.chunks_exact(row_bytes))
    {
        rgba.extend_from_slice(left_row);
        rgba.extend_from_slice(right_row);
    }
    Ok(DemoGpuFrame {
        width: left.width * 2,
        height: left.height,
        rgba,
    })
}

fn png_chunk(png: &mut Vec<u8>, chunk_type: [u8; 4], data: &[u8]) {
    png.extend_from_slice(&(data.len() as u32).to_be_bytes());
    png.extend_from_slice(&chunk_type);
    png.extend_from_slice(data);
    let mut crc = 0xffff_ffff_u32;
    for byte in chunk_type.iter().chain(data.iter()) {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    png.extend_from_slice(&(!crc).to_be_bytes());
}

#[derive(Clone, Debug)]
pub struct DemoGlyphData {
    pub metadata: Vec<u32>,
    pub curves: Vec<[f32; 4]>,
    pub bands: Vec<u32>,
    pub metrics: SlugFontMetrics,
}

impl DemoGlyphData {
    pub fn new() -> Result<Self> {
        let font = SlugFont::embedded().wrap_err("failed to load the embedded Slug font")?;
        let metrics = font.metrics();
        let mut metadata = Vec::with_capacity(4 * 16);
        let mut curves = Vec::new();
        let mut bands = Vec::new();
        let mut curve_count_total = 0_usize;
        for character in "SLUG".chars() {
            let geometry = font.glyph_geometry(character).map_err(|error| {
                eyre::eyre!("failed to extract Slug glyph {character:?}: {error}")
            })?;
            let directional = build_directional_bands(
                &geometry.curves,
                geometry.bounds,
                DEFAULT_BAND_SIZE_FONT_UNITS,
            )?;
            let curve_start =
                u32::try_from(curve_count_total).wrap_err("demo curve buffer is too large")?;
            let band_start =
                u32::try_from(bands.len()).wrap_err("demo band buffer is too large")?;
            let metadata_words = build_gpu_glyph_metadata(
                &geometry,
                &directional,
                metrics,
                curve_start,
                band_start,
            )?;
            metadata.extend_from_slice(metadata_words.words());
            let curve_count = geometry.curves.len();
            curve_count_total = curve_count_total
                .checked_add(curve_count)
                .ok_or_else(|| eyre::eyre!("demo curve count overflows"))?;
            curves.extend(
                geometry
                    .curves
                    .into_iter()
                    .flat_map(crate::slug::QuadraticCurve::gpu_vec4s),
            );
            let mut packed_bands = directional.packed_words(curve_count)?;
            let header_words = (directional.horizontal.len() + directional.vertical.len()) * 4;
            for header in packed_bands[..header_words].chunks_exact_mut(4) {
                header[1] = header[1]
                    .checked_add(band_start)
                    .ok_or_else(|| eyre::eyre!("demo band list offset overflows"))?;
                header[2] = header[2]
                    .checked_add(band_start)
                    .ok_or_else(|| eyre::eyre!("demo band list offset overflows"))?;
            }
            bands.extend(packed_bands);
        }
        Ok(Self {
            metadata,
            curves,
            bands,
            metrics,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::DemoGlyphData;

    #[test]
    fn demo_metadata_uses_quadratic_curve_indices_not_vec4_record_indices() {
        let glyphs = DemoGlyphData::new().expect("embedded demo glyphs should pack");
        let metadata = glyphs.metadata.chunks_exact(16).collect::<Vec<_>>();
        let mut curve_start = 0_u32;
        for (glyph_index, words) in metadata.iter().enumerate() {
            assert_eq!(words[0], curve_start);
            curve_start += words[1];

            let band_start = words[2] as usize;
            let header_count = (words[3] + words[4]) as usize;
            let next_band_start = metadata
                .get(glyph_index + 1)
                .map_or(glyphs.bands.len(), |next| next[2] as usize);
            for header in glyphs.bands[band_start..band_start + header_count * 4].chunks_exact(4) {
                let count = header[0] as usize;
                assert!(header[1] as usize >= band_start + header_count * 4);
                assert!(header[2] as usize >= band_start + header_count * 4);
                assert!((header[1] as usize).saturating_add(count) <= next_band_start);
                assert!((header[2] as usize).saturating_add(count) <= next_band_start);
                for list_start in [header[1], header[2]] {
                    for curve_index in
                        &glyphs.bands[list_start as usize..list_start as usize + count]
                    {
                        assert!(*curve_index < words[1]);
                    }
                }
            }
        }
        assert_eq!(curve_start as usize, glyphs.curves.len() / 2);
        assert_eq!(glyphs.curves.len() % 2, 0);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GpuCamera {
    pub position: [f32; 3],
    pub forward: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
}

fn demo_params(
    camera: GpuCamera,
    width: u32,
    height: u32,
    metrics: SlugFontMetrics,
) -> [[f32; 4]; 8] {
    let aspect = width as f32 / height.max(1) as f32;
    let tan_half_fov = (60.0_f32.to_radians() * 0.5).tan();
    let text_width = 11.0;
    let cell_width = text_width / 4.0;
    let text_height = 3.45;
    let scale = text_height / (metrics.ascender - metrics.descender).max(1.0);
    [
        [width as f32, height as f32, aspect, tan_half_fov],
        [
            camera.position[0],
            camera.position[1],
            camera.position[2],
            0.0,
        ],
        [camera.forward[0], camera.forward[1], camera.forward[2], 0.0],
        [camera.right[0], camera.right[1], camera.right[2], 0.0],
        [camera.up[0], camera.up[1], camera.up[2], 0.0],
        [14.0, 7.2, 0.0, -2.55],
        [
            -text_width * 0.5,
            cell_width,
            scale,
            (metrics.ascender + metrics.descender) * 0.5,
        ],
        [metrics.ascender, metrics.descender, 0.0, 0.0],
    ]
}

fn bytes_of_slice<T>(values: &[T]) -> &[u8] {
    unsafe { slice::from_raw_parts(values.as_ptr().cast::<u8>(), size_of_val(values)) }
}

fn hwnd_for_window(window: &Window) -> Result<windows::Win32::Foundation::HWND> {
    let handle = window
        .window_handle()
        .wrap_err("winit did not provide a native window handle")?
        .as_raw();
    let RawWindowHandle::Win32(handle) = handle else {
        return Err(eyre::eyre!("the demo requires a Win32 window handle"));
    };
    Ok(windows::Win32::Foundation::HWND(
        handle.hwnd.get() as *mut c_void
    ))
}

// -------------------------------------------------------------------------
// Direct3D 12 GPU presentation

#[cfg(windows)]
mod directx {
    use super::*;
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

    const FRAME_COUNT: usize = 2;
    const COMPILED_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/demo_slug_cs.cso"));

    pub struct Renderer {
        device: ID3D12Device,
        queue: ID3D12CommandQueue,
        swap_chain: IDXGISwapChain3,
        back_buffers: Vec<ID3D12Resource>,
        _glyph_buffer: ID3D12Resource,
        _curve_buffer: ID3D12Resource,
        _band_buffer: ID3D12Resource,
        offscreen: ID3D12Resource,
        readback: ID3D12Resource,
        readback_row_pitch: u32,
        params: ID3D12Resource,
        descriptor_heap: ID3D12DescriptorHeap,
        root_signature: ID3D12RootSignature,
        pipeline: ID3D12PipelineState,
        allocator: ID3D12CommandAllocator,
        command_list: ID3D12GraphicsCommandList,
        fence: ID3D12Fence,
        fence_event: Owned<windows::Win32::Foundation::HANDLE>,
        fence_value: u64,
        extent: (u32, u32),
        startup_resize_pending: bool,
    }

    impl std::fmt::Debug for Renderer {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("DirectXDemoRenderer")
                .field("extent", &self.extent)
                .finish_non_exhaustive()
        }
    }

    impl Renderer {
        pub fn new(window: &Window, glyphs: &DemoGlyphData) -> Result<Self> {
            let factory: IDXGIFactory4 =
                unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }
                    .wrap_err("failed to create the DXGI factory")?;
            let (adapter, _) = select_adapter(&factory)?;
            let mut device = None;
            unsafe { D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device) }
                .wrap_err("failed to create the D3D12 device")?;
            let device: ID3D12Device =
                device.ok_or_else(|| eyre::eyre!("D3D12 returned no device"))?;
            let queue = unsafe {
                device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                    Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                    ..Default::default()
                })
            }
            .wrap_err("failed to create the D3D12 command queue")?;
            let hwnd = hwnd_for_window(window)?;
            let extent = window.inner_size();
            let swap_chain =
                create_swap_chain(&factory, &queue, hwnd, extent.width, extent.height)?;
            let back_buffers = get_back_buffers(&swap_chain)?;
            let root_signature = create_root_signature(&device)?;
            let pipeline = create_pipeline(&device, &root_signature)?;
            let allocator =
                unsafe { device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT) }
                    .wrap_err("failed to create the D3D12 command allocator")?;
            let command_list: ID3D12GraphicsCommandList = unsafe {
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, &pipeline)
            }
            .wrap_err("failed to create the D3D12 command list")?;
            unsafe { command_list.Close() }
                .wrap_err("failed to close the initial D3D12 command list")?;
            let params = create_upload_buffer(&device, 256, None)?;
            let offscreen = create_offscreen(&device, extent.width, extent.height)?;
            let (readback, readback_row_pitch) =
                create_readback(&device, extent.width, extent.height)?;
            let (descriptor_heap, glyph_buffer, curve_buffer, band_buffer) =
                create_descriptors(&device, glyphs, &offscreen)?;
            let fence = unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }
                .wrap_err("failed to create the D3D12 fence")?;
            let event = unsafe { CreateEventW(None, false, false, None) }
                .wrap_err("failed to create the D3D12 fence event")?;
            let fence_event = unsafe { Owned::new(event) };
            Ok(Self {
                device,
                queue,
                swap_chain,
                back_buffers,
                _glyph_buffer: glyph_buffer,
                _curve_buffer: curve_buffer,
                _band_buffer: band_buffer,
                offscreen,
                readback,
                readback_row_pitch,
                params,
                descriptor_heap,
                root_signature,
                pipeline,
                allocator,
                command_list,
                fence,
                fence_event,
                fence_value: 0,
                extent: (extent.width, extent.height),
                startup_resize_pending: true,
            })
        }

        pub fn render(
            &mut self,
            window: &Window,
            camera: GpuCamera,
            metrics: SlugFontMetrics,
        ) -> Result<()> {
            let window_size = window.inner_size();
            if window_size.width == 0 || window_size.height == 0 {
                return Ok(());
            }
            if self.startup_resize_pending {
                if self.extent == (window_size.width, window_size.height) {
                    self.startup_resize_pending = false;
                }
            } else if self.extent != (window_size.width, window_size.height) {
                self.resize(window_size.width, window_size.height)?;
            }
            self.wait_for_gpu()?;
            let (width, height) = self.extent;
            let parameter_words = demo_params(camera, width, height, metrics);
            unsafe {
                let mut mapped = ptr::null_mut();
                self.params
                    .Map(0, None, Some(&mut mapped))
                    .wrap_err("failed to map D3D12 demo parameters")?;
                ptr::copy_nonoverlapping(
                    parameter_words.as_ptr().cast::<u8>(),
                    mapped.cast::<u8>(),
                    size_of_val(&parameter_words),
                );
                self.params.Unmap(0, None);
                self.allocator
                    .Reset()
                    .wrap_err("failed to reset D3D12 demo allocator")?;
                self.command_list
                    .Reset(&self.allocator, Some(&self.pipeline))
                    .wrap_err("failed to reset D3D12 demo command list")?;
                self.command_list
                    .SetDescriptorHeaps(&[Some(self.descriptor_heap.clone())]);
                self.command_list
                    .SetComputeRootSignature(&self.root_signature);
                self.command_list
                    .SetComputeRootConstantBufferView(0, self.params.GetGPUVirtualAddress());
                let start = self.descriptor_heap.GetGPUDescriptorHandleForHeapStart();
                self.command_list.SetComputeRootDescriptorTable(1, start);
                let increment = self
                    .device
                    .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
                let mut uav = start;
                uav.ptr += u64::from(increment) * 3;
                self.command_list.SetComputeRootDescriptorTable(2, uav);
                self.command_list.SetPipelineState(&self.pipeline);
                self.command_list
                    .Dispatch(width.div_ceil(8), height.div_ceil(8), 1);
                let back_index = self.swap_chain.GetCurrentBackBufferIndex() as usize;
                let mut to_copy = [
                    transition(
                        &self.offscreen,
                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                        D3D12_RESOURCE_STATE_COPY_SOURCE,
                    ),
                    transition(
                        &self.back_buffers[back_index],
                        D3D12_RESOURCE_STATE_PRESENT,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                    ),
                ];
                self.command_list.ResourceBarrier(&to_copy);
                release_transition_barriers(&mut to_copy);
                self.command_list
                    .CopyResource(&self.back_buffers[back_index], &self.offscreen);
                let mut to_present = [
                    transition(
                        &self.back_buffers[back_index],
                        D3D12_RESOURCE_STATE_COPY_DEST,
                        D3D12_RESOURCE_STATE_PRESENT,
                    ),
                    transition(
                        &self.offscreen,
                        D3D12_RESOURCE_STATE_COPY_SOURCE,
                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    ),
                ];
                self.command_list.ResourceBarrier(&to_present);
                release_transition_barriers(&mut to_present);
                self.command_list
                    .Close()
                    .wrap_err("failed to close D3D12 demo command list")?;
                let lists = [Some(
                    self.command_list
                        .cast::<ID3D12CommandList>()
                        .wrap_err("failed to cast D3D12 demo command list")?,
                )];
                self.queue.ExecuteCommandLists(&lists);
                self.swap_chain
                    .Present(0, DXGI_PRESENT(0))
                    .ok()
                    .wrap_err("failed to present the D3D12 demo frame")?;
                self.fence_value = self.fence_value.saturating_add(1);
                self.queue
                    .Signal(&self.fence, self.fence_value)
                    .wrap_err("failed to signal D3D12 demo fence")?;
            }
            Ok(())
        }

        pub fn render_and_capture(
            &mut self,
            window: &Window,
            camera: GpuCamera,
            metrics: SlugFontMetrics,
        ) -> Result<DemoGpuFrame> {
            self.render(window, camera, metrics)?;
            let (width, height) = self.extent;
            if width == 0 || height == 0 {
                return Err(eyre::eyre!("cannot capture a zero-sized D3D12 demo frame"));
            }
            self.wait_for_gpu()?;
            unsafe {
                self.allocator
                    .Reset()
                    .wrap_err("failed to reset D3D12 capture allocator")?;
                self.command_list
                    .Reset(&self.allocator, Some(&self.pipeline))
                    .wrap_err("failed to reset D3D12 capture command list")?;
                let mut to_copy_source = [transition(
                    &self.offscreen,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                )];
                self.command_list.ResourceBarrier(&to_copy_source);
                release_transition_barriers(&mut to_copy_source);
                let mut destination = texture_copy_location_for_buffer(
                    &self.readback,
                    width,
                    height,
                    self.readback_row_pitch,
                );
                let mut source = texture_copy_location_for_subresource(&self.offscreen, 0);
                self.command_list
                    .CopyTextureRegion(&destination, 0, 0, 0, &source, None);
                release_texture_copy_location(&mut destination);
                release_texture_copy_location(&mut source);
                let mut back_to_uav = [transition(
                    &self.offscreen,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                )];
                self.command_list.ResourceBarrier(&back_to_uav);
                release_transition_barriers(&mut back_to_uav);
                self.command_list
                    .Close()
                    .wrap_err("failed to close D3D12 capture command list")?;
                let lists = [Some(
                    self.command_list
                        .cast::<ID3D12CommandList>()
                        .wrap_err("failed to cast D3D12 capture command list")?,
                )];
                self.queue.ExecuteCommandLists(&lists);
                self.fence_value = self.fence_value.saturating_add(1);
                self.queue
                    .Signal(&self.fence, self.fence_value)
                    .wrap_err("failed to signal D3D12 capture fence")?;
            }
            self.wait_for_gpu()?;
            let byte_count =
                usize::try_from(u64::from(self.readback_row_pitch) * u64::from(height))
                    .wrap_err("D3D12 capture readback is too large")?;
            unsafe {
                let mut mapped = ptr::null_mut();
                self.readback
                    .Map(0, None, Some(&mut mapped))
                    .wrap_err("failed to map D3D12 demo capture readback")?;
                let bytes = slice::from_raw_parts(mapped.cast::<u8>(), byte_count);
                let frame =
                    DemoGpuFrame::from_bgra(width, height, self.readback_row_pitch as usize, bytes);
                self.readback.Unmap(0, None);
                frame
            }
        }

        fn wait_for_gpu(&self) -> Result<()> {
            if unsafe { self.fence.GetCompletedValue() } < self.fence_value {
                unsafe {
                    self.fence
                        .SetEventOnCompletion(self.fence_value, *self.fence_event)
                }
                .wrap_err("failed to arm D3D12 demo fence event")?;
                unsafe { WaitForSingleObjectEx(*self.fence_event, INFINITE, false) };
            }
            Ok(())
        }

        fn resize(&mut self, width: u32, height: u32) -> Result<()> {
            self.wait_for_gpu()?;
            let next_offscreen = create_offscreen(&self.device, width, height)?;
            let (next_readback, next_readback_row_pitch) =
                create_readback(&self.device, width, height)?;
            // The demo windows are stable; resize the existing swapchain and
            // reacquire its buffers. The old resources are retained by the
            // local array until ResizeBuffers has completed.
            unsafe {
                // Reset and close the list before releasing the Rust-side
                // back-buffer handles. D3D12 retains resource references from
                // recorded CopyResource commands until the command list is
                // reset; ResizeBuffers rejects the swapchain otherwise.
                self.allocator
                    .Reset()
                    .wrap_err("failed to reset D3D12 resize allocator")?;
                self.command_list
                    .Reset(&self.allocator, None)
                    .wrap_err("failed to reset D3D12 resize command list")?;
                self.command_list.ClearState(None);
                self.command_list
                    .Close()
                    .wrap_err("failed to close D3D12 resize command list")?;
                // Resetting a command list is not sufficient on every driver:
                // the list/allocator pair may continue to retain references to
                // resources recorded by earlier CopyResource calls. Replace
                // both COM objects, then explicitly drop the old pair and all
                // swapchain buffers before asking DXGI to resize.
                let next_allocator = self
                    .device
                    .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                    .wrap_err("failed to create the replacement D3D12 allocator")?;
                let next_command_list: ID3D12GraphicsCommandList = self
                    .device
                    .CreateCommandList(
                        0,
                        D3D12_COMMAND_LIST_TYPE_DIRECT,
                        &next_allocator,
                        &self.pipeline,
                    )
                    .wrap_err("failed to create the replacement D3D12 command list")?;
                next_command_list
                    .Close()
                    .wrap_err("failed to close the replacement D3D12 command list")?;
                let old_command_list = std::mem::replace(&mut self.command_list, next_command_list);
                let old_allocator = std::mem::replace(&mut self.allocator, next_allocator);
                drop(old_command_list);
                drop(old_allocator);
                let old_back_buffers = std::mem::take(&mut self.back_buffers);
                drop(old_back_buffers);
                if let Err(error) = self.swap_chain.ResizeBuffers(
                    FRAME_COUNT as u32,
                    width,
                    height,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_SWAP_CHAIN_FLAG(0),
                ) {
                    return Err(eyre::eyre!(
                        "failed to resize the D3D12 swapchain from {}x{} to {}x{} (HRESULT 0x{:08X}: {})",
                        self.extent.0,
                        self.extent.1,
                        width,
                        height,
                        error.code().0.cast_unsigned(),
                        error.message()
                    ));
                }
                self.back_buffers = get_back_buffers(&self.swap_chain)?;
                self.offscreen = next_offscreen;
                self.readback = next_readback;
                self.readback_row_pitch = next_readback_row_pitch;
                self.extent = (width, height);
                update_output_uav(&self.device, &self.descriptor_heap, &self.offscreen);
            }
            Ok(())
        }
    }

    impl Drop for Renderer {
        fn drop(&mut self) {
            let _ = self.wait_for_gpu();
        }
    }

    fn select_adapter(factory: &IDXGIFactory4) -> Result<(IDXGIAdapter1, DXGI_ADAPTER_DESC1)> {
        for index in 0.. {
            let adapter = match unsafe { factory.EnumAdapters1(index) } {
                Ok(adapter) => adapter,
                Err(error) if error.code() == DXGI_ERROR_NOT_FOUND => break,
                Err(error) => return Err(error).wrap_err("failed to enumerate DXGI adapters"),
            };
            let description =
                unsafe { adapter.GetDesc1() }.wrap_err("failed to query DXGI adapter")?;
            if (description.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                continue;
            }
            let mut test: Option<ID3D12Device> = None;
            if unsafe { D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut test) }.is_ok() {
                return Ok((adapter, description));
            }
        }
        Err(windows::core::Error::from(E_FAIL)).wrap_err("no hardware D3D12 adapter is available")
    }

    fn create_swap_chain(
        factory: &IDXGIFactory4,
        queue: &ID3D12CommandQueue,
        hwnd: windows::Win32::Foundation::HWND,
        width: u32,
        height: u32,
    ) -> Result<IDXGISwapChain3> {
        let factory: IDXGIFactory2 = factory.cast().wrap_err("failed to query IDXGIFactory2")?;
        let description = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: FRAME_COUNT as u32,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: 0,
        };
        let chain: IDXGISwapChain1 =
            unsafe { factory.CreateSwapChainForHwnd(queue, hwnd, &description, None, None) }
                .wrap_err("failed to create the D3D12 demo swapchain")?;
        chain.cast().wrap_err("failed to query IDXGISwapChain3")
    }

    fn create_root_signature(device: &ID3D12Device) -> Result<ID3D12RootSignature> {
        let srv_range = D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: 3,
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
        let mut blob = None;
        let mut error = None;
        unsafe {
            D3D12SerializeRootSignature(
                &description,
                D3D_ROOT_SIGNATURE_VERSION_1,
                &mut blob,
                Some(&mut error),
            )
        }
        .wrap_err("failed to serialize the D3D12 demo root signature")?;
        let blob =
            blob.ok_or_else(|| eyre::eyre!("D3D12 returned no serialized root signature"))?;
        let bytes = unsafe {
            slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())
        };
        unsafe { device.CreateRootSignature(0, bytes) }
            .wrap_err("failed to create the D3D12 demo root signature")
    }

    fn create_pipeline(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
    ) -> Result<ID3D12PipelineState> {
        let description = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: ManuallyDrop::new(Some(root.clone())),
            CS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: COMPILED_SHADER.as_ptr().cast::<c_void>(),
                BytecodeLength: COMPILED_SHADER.len(),
            },
            ..Default::default()
        };
        unsafe { device.CreateComputePipelineState(&description) }
            .wrap_err("failed to create the D3D12 demo compute pipeline")
    }

    fn create_upload_buffer(
        device: &ID3D12Device,
        size: u64,
        bytes: Option<&[u8]>,
    ) -> Result<ID3D12Resource> {
        let description = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: size.max(4),
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut resource = None;
        unsafe {
            device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_UPLOAD,
                    ..Default::default()
                },
                D3D12_HEAP_FLAG_NONE,
                &description,
                D3D12_RESOURCE_STATE_GENERIC_READ,
                None,
                &mut resource,
            )
        }
        .wrap_err("failed to create D3D12 upload buffer")?;
        let resource: ID3D12Resource =
            resource.ok_or_else(|| eyre::eyre!("D3D12 returned no upload buffer"))?;
        if let Some(bytes) = bytes {
            unsafe {
                let mut mapped = ptr::null_mut();
                resource
                    .Map(0, None, Some(&mut mapped))
                    .wrap_err("failed to map D3D12 upload buffer")?;
                ptr::copy_nonoverlapping(bytes.as_ptr(), mapped.cast::<u8>(), bytes.len());
                resource.Unmap(0, None);
            }
        }
        Ok(resource)
    }

    fn create_offscreen(device: &ID3D12Device, width: u32, height: u32) -> Result<ID3D12Resource> {
        let description = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(width),
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let mut resource = None;
        unsafe {
            device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_DEFAULT,
                    ..Default::default()
                },
                D3D12_HEAP_FLAG_NONE,
                &description,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                None,
                &mut resource,
            )
        }
        .wrap_err("failed to create D3D12 demo render image")?;
        resource.ok_or_else(|| eyre::eyre!("D3D12 returned no demo render image"))
    }

    fn create_readback(
        device: &ID3D12Device,
        width: u32,
        height: u32,
    ) -> Result<(ID3D12Resource, u32)> {
        let row_pitch = width
            .checked_mul(4)
            .ok_or_else(|| eyre::eyre!("D3D12 demo readback row overflows"))?
            .div_ceil(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT)
            * D3D12_TEXTURE_DATA_PITCH_ALIGNMENT;
        let size = u64::from(row_pitch)
            .checked_mul(u64::from(height.max(1)))
            .ok_or_else(|| eyre::eyre!("D3D12 demo readback buffer overflows"))?;
        let mut resource = None;
        unsafe {
            device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_READBACK,
                    ..Default::default()
                },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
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
                    ..Default::default()
                },
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut resource,
            )
        }
        .wrap_err("failed to create D3D12 demo capture readback")?;
        Ok((
            resource.ok_or_else(|| eyre::eyre!("D3D12 returned no demo capture readback"))?,
            row_pitch,
        ))
    }

    fn texture_copy_location_for_subresource(
        resource: &ID3D12Resource,
        subresource_index: u32,
    ) -> D3D12_TEXTURE_COPY_LOCATION {
        D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(resource.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: subresource_index,
            },
        }
    }

    fn texture_copy_location_for_buffer(
        resource: &ID3D12Resource,
        width: u32,
        height: u32,
        row_pitch: u32,
    ) -> D3D12_TEXTURE_COPY_LOCATION {
        D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(resource.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        Width: width,
                        Height: height,
                        Depth: 1,
                        RowPitch: row_pitch,
                    },
                },
            },
        }
    }

    fn release_texture_copy_location(location: &mut D3D12_TEXTURE_COPY_LOCATION) {
        unsafe {
            drop(ManuallyDrop::take(&mut location.pResource));
        }
    }

    fn create_descriptors(
        device: &ID3D12Device,
        glyphs: &DemoGlyphData,
        output: &ID3D12Resource,
    ) -> Result<(
        ID3D12DescriptorHeap,
        ID3D12Resource,
        ID3D12Resource,
        ID3D12Resource,
    )> {
        let heap: ID3D12DescriptorHeap = unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 4,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                ..Default::default()
            })
        }
        .wrap_err("failed to create D3D12 demo descriptor heap")?;
        let size = u64::from(unsafe {
            device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
        });
        let mut handle = unsafe { heap.GetCPUDescriptorHandleForHeapStart() };
        let glyph_buffer = create_upload_buffer(
            device,
            u64::try_from(bytes_of_slice(&glyphs.metadata).len()).unwrap_or(u64::MAX),
            Some(bytes_of_slice(&glyphs.metadata)),
        )?;
        let curve_buffer = create_upload_buffer(
            device,
            u64::try_from(bytes_of_slice(&glyphs.curves).len()).unwrap_or(u64::MAX),
            Some(bytes_of_slice(&glyphs.curves)),
        )?;
        let band_buffer = create_upload_buffer(
            device,
            u64::try_from(bytes_of_slice(&glyphs.bands).len()).unwrap_or(u64::MAX),
            Some(bytes_of_slice(&glyphs.bands)),
        )?;
        unsafe {
            let glyph_desc = shader_resource_view(DXGI_FORMAT_R32_UINT, glyphs.metadata.len());
            device.CreateShaderResourceView(&glyph_buffer, Some(&glyph_desc), handle);
            handle.ptr += size as usize;
            let curve_desc =
                shader_resource_view(DXGI_FORMAT_R32G32B32A32_FLOAT, glyphs.curves.len());
            device.CreateShaderResourceView(&curve_buffer, Some(&curve_desc), handle);
            handle.ptr += size as usize;
            let band_desc = shader_resource_view(DXGI_FORMAT_R32_UINT, glyphs.bands.len());
            device.CreateShaderResourceView(&band_buffer, Some(&band_desc), handle);
        }
        update_output_uav(device, &heap, output);
        Ok((heap, glyph_buffer, curve_buffer, band_buffer))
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

    fn update_output_uav(
        device: &ID3D12Device,
        heap: &ID3D12DescriptorHeap,
        output: &ID3D12Resource,
    ) {
        let mut handle = unsafe { heap.GetCPUDescriptorHandleForHeapStart() };
        let increment = unsafe {
            device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
        };
        handle.ptr += usize::try_from(increment).expect("descriptor increment fits") * 3;
        let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_UAV {
                    MipSlice: 0,
                    PlaneSlice: 0,
                },
            },
        };
        unsafe {
            device.CreateUnorderedAccessView(output, None, Some(&desc), handle);
        }
    }

    fn get_back_buffers(swap_chain: &IDXGISwapChain3) -> Result<Vec<ID3D12Resource>> {
        (0..FRAME_COUNT)
            .map(|index| {
                unsafe { swap_chain.GetBuffer(index as u32) }
                    .wrap_err("failed to obtain D3D12 swapchain buffer")
            })
            .collect()
    }

    fn transition(
        resource: &ID3D12Resource,
        before: D3D12_RESOURCE_STATES,
        after: D3D12_RESOURCE_STATES,
    ) -> D3D12_RESOURCE_BARRIER {
        D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: ManuallyDrop::new(Some(resource.clone())),
                    StateBefore: before,
                    StateAfter: after,
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                }),
            },
        }
    }

    fn release_transition_barriers(barriers: &mut [D3D12_RESOURCE_BARRIER]) {
        for barrier in barriers {
            unsafe {
                let transition = &mut *barrier.Anonymous.Transition;
                drop(ManuallyDrop::take(&mut transition.pResource));
            }
        }
    }
}

pub use directx::Renderer as DirectXRenderer;

// -------------------------------------------------------------------------
// Ash/Vulkan GPU presentation

mod vulkan {
    use super::*;
    use ash::Entry;
    use ash::Instance;
    use ash::vk;
    use raw_window_handle::HasDisplayHandle;
    use std::ffi::CString;

    const OUTPUT_FORMAT: vk::Format = vk::Format::B8G8R8A8_UNORM;

    struct Buffer {
        buffer: vk::Buffer,
        memory: vk::DeviceMemory,
    }

    struct Swapchain {
        handle: vk::SwapchainKHR,
        extent: vk::Extent2D,
        images: Vec<vk::Image>,
    }

    pub struct Renderer {
        _entry: Entry,
        instance: Instance,
        surface_loader: ash::khr::surface::Instance,
        surface: vk::SurfaceKHR,
        physical_device: vk::PhysicalDevice,
        device: ash::Device,
        swapchain_loader: ash::khr::swapchain::Device,
        queue_family_index: u32,
        queue: vk::Queue,
        swapchain: Swapchain,
        output_image: vk::Image,
        output_memory: vk::DeviceMemory,
        output_view: vk::ImageView,
        readback: Buffer,
        glyphs: Buffer,
        curves: Buffer,
        bands: Buffer,
        params: Buffer,
        descriptor_set_layout: vk::DescriptorSetLayout,
        descriptor_pool: vk::DescriptorPool,
        descriptor_set: vk::DescriptorSet,
        pipeline_layout: vk::PipelineLayout,
        pipeline: vk::Pipeline,
        shader_module: vk::ShaderModule,
        command_pool: vk::CommandPool,
        command_buffer: vk::CommandBuffer,
        image_available: vk::Semaphore,
        render_finished: vk::Semaphore,
        fence: vk::Fence,
        output_layout: vk::ImageLayout,
        startup_resize_pending: bool,
    }

    impl std::fmt::Debug for Renderer {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("VulkanDemoRenderer")
                .field("extent", &self.swapchain.extent)
                .field("queue_family_index", &self.queue_family_index)
                .finish_non_exhaustive()
        }
    }

    impl Renderer {
        pub fn new(window: &Window, glyphs: &DemoGlyphData) -> Result<Self> {
            let entry = unsafe { Entry::load() }.wrap_err("failed to load the Vulkan loader")?;
            let display = window
                .display_handle()
                .wrap_err("winit did not provide a Vulkan display handle")?
                .as_raw();
            let extensions = ash_window::enumerate_required_extensions(display)
                .wrap_err("failed to enumerate Vulkan window extensions")?;
            let app_name = CString::new("teamy-slug-demo").expect("static application name");
            let app_info = vk::ApplicationInfo::default()
                .application_name(&app_name)
                .application_version(1)
                .engine_name(&app_name)
                .engine_version(1)
                .api_version(vk::API_VERSION_1_0);
            let instance = unsafe {
                entry.create_instance(
                    &vk::InstanceCreateInfo::default()
                        .application_info(&app_info)
                        .enabled_extension_names(extensions),
                    None,
                )
            }
            .wrap_err("failed to create the Vulkan demo instance")?;
            let window_handle = window
                .window_handle()
                .wrap_err("winit did not provide a Vulkan window handle")?
                .as_raw();
            let surface = unsafe {
                ash_window::create_surface(&entry, &instance, display, window_handle, None)
            }
            .wrap_err("failed to create the Vulkan demo surface")?;
            let surface_loader = ash::khr::surface::Instance::new(&entry, &instance);
            let (physical_device, queue_family_index) =
                pick_device(&instance, &surface_loader, surface)?;
            let priorities = [1.0_f32];
            let queues = [vk::DeviceQueueCreateInfo::default()
                .queue_family_index(queue_family_index)
                .queue_priorities(&priorities)];
            let device = unsafe {
                instance.create_device(
                    physical_device,
                    &vk::DeviceCreateInfo::default()
                        .queue_create_infos(&queues)
                        .enabled_extension_names(&[ash::khr::swapchain::NAME.as_ptr()]),
                    None,
                )
            }
            .wrap_err("failed to create the Vulkan demo device")?;
            let queue = unsafe { device.get_device_queue(queue_family_index, 0) };
            let swapchain_loader = ash::khr::swapchain::Device::new(&instance, &device);
            let swapchain = create_swapchain(
                window,
                physical_device,
                &surface_loader,
                surface,
                &swapchain_loader,
                vk::SwapchainKHR::null(),
            )?;
            let (output_image, output_memory, output_view) =
                create_output_image(&instance, &device, physical_device, swapchain.extent)?;
            let readback = create_readback(&instance, &device, physical_device, swapchain.extent)?;
            let glyphs_buffer = create_host_buffer(
                &instance,
                &device,
                physical_device,
                bytes_of_slice(&glyphs.metadata),
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?;
            let curves_buffer = create_host_buffer(
                &instance,
                &device,
                physical_device,
                bytes_of_slice(&glyphs.curves),
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?;
            let bands_buffer = create_host_buffer(
                &instance,
                &device,
                physical_device,
                bytes_of_slice(&glyphs.bands),
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?;
            let params_buffer = create_host_buffer(
                &instance,
                &device,
                physical_device,
                &[0_u8; 128],
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?;
            let descriptor_set_layout = create_descriptor_set_layout(&device)?;
            let descriptor_pool = unsafe {
                device.create_descriptor_pool(
                    &vk::DescriptorPoolCreateInfo::default()
                        .max_sets(1)
                        .pool_sizes(&[
                            vk::DescriptorPoolSize {
                                ty: vk::DescriptorType::STORAGE_IMAGE,
                                descriptor_count: 1,
                            },
                            vk::DescriptorPoolSize {
                                ty: vk::DescriptorType::STORAGE_BUFFER,
                                descriptor_count: 3,
                            },
                            vk::DescriptorPoolSize {
                                ty: vk::DescriptorType::UNIFORM_BUFFER,
                                descriptor_count: 1,
                            },
                        ]),
                    None,
                )
            }
            .wrap_err("failed to create the Vulkan demo descriptor pool")?;
            let descriptor_set = unsafe {
                device.allocate_descriptor_sets(
                    &vk::DescriptorSetAllocateInfo::default()
                        .descriptor_pool(descriptor_pool)
                        .set_layouts(&[descriptor_set_layout]),
                )
            }
            .wrap_err("failed to allocate the Vulkan demo descriptor set")?
            .into_iter()
            .next()
            .ok_or_else(|| eyre::eyre!("Vulkan returned no demo descriptor set"))?;
            update_descriptors(
                &device,
                descriptor_set,
                output_view,
                &glyphs_buffer,
                &curves_buffer,
                &bands_buffer,
                &params_buffer,
            );
            let pipeline_layout = unsafe {
                device.create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default().set_layouts(&[descriptor_set_layout]),
                    None,
                )
            }
            .wrap_err("failed to create the Vulkan demo pipeline layout")?;
            let shader_module = unsafe {
                device.create_shader_module(
                    &vk::ShaderModuleCreateInfo::default()
                        .code(super::gpu_demo_shader::DEMO_SLUG_SHADER_WORDS),
                    None,
                )
            }
            .wrap_err("failed to create the Vulkan demo shader module")?;
            let entry_name = c"demo_slug_main";
            let pipeline = unsafe {
                device.create_compute_pipelines(
                    vk::PipelineCache::null(),
                    &[vk::ComputePipelineCreateInfo::default()
                        .stage(
                            vk::PipelineShaderStageCreateInfo::default()
                                .stage(vk::ShaderStageFlags::COMPUTE)
                                .module(shader_module)
                                .name(entry_name),
                        )
                        .layout(pipeline_layout)],
                    None,
                )
            }
            .map_err(|(_, error)| error)
            .wrap_err("failed to create the Vulkan demo compute pipeline")?
            .into_iter()
            .next()
            .ok_or_else(|| eyre::eyre!("Vulkan returned no demo compute pipeline"))?;
            let command_pool = unsafe {
                device.create_command_pool(
                    &vk::CommandPoolCreateInfo::default()
                        .queue_family_index(queue_family_index)
                        .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                    None,
                )
            }
            .wrap_err("failed to create the Vulkan demo command pool")?;
            let command_buffer = unsafe {
                device.allocate_command_buffers(
                    &vk::CommandBufferAllocateInfo::default()
                        .command_pool(command_pool)
                        .level(vk::CommandBufferLevel::PRIMARY)
                        .command_buffer_count(1),
                )
            }
            .wrap_err("failed to allocate the Vulkan demo command buffer")?
            .into_iter()
            .next()
            .ok_or_else(|| eyre::eyre!("Vulkan returned no demo command buffer"))?;
            let semaphore_info = vk::SemaphoreCreateInfo::default();
            let image_available = unsafe { device.create_semaphore(&semaphore_info, None) }
                .wrap_err("failed to create the Vulkan demo acquire semaphore")?;
            let render_finished = unsafe { device.create_semaphore(&semaphore_info, None) }
                .wrap_err("failed to create the Vulkan demo present semaphore")?;
            let fence = unsafe {
                device.create_fence(
                    &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                    None,
                )
            }
            .wrap_err("failed to create the Vulkan demo fence")?;
            Ok(Self {
                _entry: entry,
                instance,
                surface_loader,
                surface,
                physical_device,
                device,
                swapchain_loader,
                queue_family_index,
                queue,
                swapchain,
                output_image,
                output_memory,
                output_view,
                readback,
                glyphs: glyphs_buffer,
                curves: curves_buffer,
                bands: bands_buffer,
                params: params_buffer,
                descriptor_set_layout,
                descriptor_pool,
                descriptor_set,
                pipeline_layout,
                pipeline,
                shader_module,
                command_pool,
                command_buffer,
                image_available,
                render_finished,
                fence,
                output_layout: vk::ImageLayout::UNDEFINED,
                startup_resize_pending: true,
            })
        }

        pub fn render(
            &mut self,
            window: &Window,
            camera: GpuCamera,
            metrics: SlugFontMetrics,
        ) -> Result<()> {
            let size = window.inner_size();
            if size.width == 0 || size.height == 0 {
                return Ok(());
            }
            if self.startup_resize_pending {
                if self.swapchain.extent.width == size.width
                    && self.swapchain.extent.height == size.height
                {
                    self.startup_resize_pending = false;
                }
            } else if self.swapchain.extent.width != size.width
                || self.swapchain.extent.height != size.height
            {
                self.resize(window)?;
            }
            let parameter_words = demo_params(
                camera,
                self.swapchain.extent.width,
                self.swapchain.extent.height,
                metrics,
            );
            unsafe {
                let mapped = self
                    .device
                    .map_memory(self.params.memory, 0, 128, vk::MemoryMapFlags::empty())
                    .wrap_err("failed to map Vulkan demo parameters")?;
                ptr::copy_nonoverlapping(
                    parameter_words.as_ptr().cast::<u8>(),
                    mapped.cast::<u8>(),
                    size_of_val(&parameter_words),
                );
                self.device.unmap_memory(self.params.memory);
                self.device
                    .wait_for_fences(&[self.fence], true, u64::MAX)
                    .wrap_err("failed to wait for Vulkan demo frame")?;
                self.device
                    .reset_fences(&[self.fence])
                    .wrap_err("failed to reset Vulkan demo frame fence")?;
                let (image_index, suboptimal) = match self.swapchain_loader.acquire_next_image(
                    self.swapchain.handle,
                    u64::MAX,
                    self.image_available,
                    vk::Fence::null(),
                ) {
                    Ok(value) => value,
                    Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                        self.resize(window)?;
                        return Ok(());
                    }
                    Err(error) => {
                        return Err(eyre::eyre!(
                            "failed to acquire Vulkan demo image: {error:?}"
                        ));
                    }
                };
                self.device
                    .reset_command_buffer(self.command_buffer, vk::CommandBufferResetFlags::empty())
                    .wrap_err("failed to reset Vulkan demo command buffer")?;
                self.device
                    .begin_command_buffer(
                        self.command_buffer,
                        &vk::CommandBufferBeginInfo::default(),
                    )
                    .wrap_err("failed to begin Vulkan demo command buffer")?;
                let output_to_general = vk::ImageMemoryBarrier::default()
                    .image(self.output_image)
                    .old_layout(self.output_layout)
                    .new_layout(vk::ImageLayout::GENERAL)
                    .src_access_mask(vk::AccessFlags::TRANSFER_READ)
                    .dst_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .subresource_range(color_range());
                self.device.cmd_pipeline_barrier(
                    self.command_buffer,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[output_to_general],
                );
                self.device.cmd_bind_pipeline(
                    self.command_buffer,
                    vk::PipelineBindPoint::COMPUTE,
                    self.pipeline,
                );
                self.device.cmd_bind_descriptor_sets(
                    self.command_buffer,
                    vk::PipelineBindPoint::COMPUTE,
                    self.pipeline_layout,
                    0,
                    &[self.descriptor_set],
                    &[],
                );
                self.device.cmd_dispatch(
                    self.command_buffer,
                    self.swapchain.extent.width.div_ceil(8),
                    self.swapchain.extent.height.div_ceil(8),
                    1,
                );
                let output_to_copy = vk::ImageMemoryBarrier::default()
                    .image(self.output_image)
                    .old_layout(vk::ImageLayout::GENERAL)
                    .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
                    .subresource_range(color_range());
                let swap_to_copy = vk::ImageMemoryBarrier::default()
                    .image(self.swapchain.images[image_index as usize])
                    .old_layout(vk::ImageLayout::UNDEFINED)
                    .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .subresource_range(color_range());
                self.device.cmd_pipeline_barrier(
                    self.command_buffer,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[output_to_copy, swap_to_copy],
                );
                let region = vk::ImageCopy::default()
                    .src_subresource(vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: 0,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .dst_subresource(vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: 0,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .extent(vk::Extent3D {
                        width: self.swapchain.extent.width,
                        height: self.swapchain.extent.height,
                        depth: 1,
                    });
                self.device.cmd_copy_image(
                    self.command_buffer,
                    self.output_image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    self.swapchain.images[image_index as usize],
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[region],
                );
                let swap_present = vk::ImageMemoryBarrier::default()
                    .image(self.swapchain.images[image_index as usize])
                    .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                    .new_layout(vk::ImageLayout::PRESENT_SRC_KHR)
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .subresource_range(color_range());
                let output_general = vk::ImageMemoryBarrier::default()
                    .image(self.output_image)
                    .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                    .new_layout(vk::ImageLayout::GENERAL)
                    .src_access_mask(vk::AccessFlags::TRANSFER_READ)
                    .dst_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .subresource_range(color_range());
                self.device.cmd_pipeline_barrier(
                    self.command_buffer,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[swap_present, output_general],
                );
                self.device
                    .end_command_buffer(self.command_buffer)
                    .wrap_err("failed to end Vulkan demo command buffer")?;
                let wait_stages = [vk::PipelineStageFlags::COMPUTE_SHADER];
                self.device
                    .queue_submit(
                        self.queue,
                        &[vk::SubmitInfo::default()
                            .wait_semaphores(&[self.image_available])
                            .wait_dst_stage_mask(&wait_stages)
                            .command_buffers(&[self.command_buffer])
                            .signal_semaphores(&[self.render_finished])],
                        self.fence,
                    )
                    .wrap_err("failed to submit Vulkan demo command buffer")?;
                let present = self.swapchain_loader.queue_present(
                    self.queue,
                    &vk::PresentInfoKHR::default()
                        .wait_semaphores(&[self.render_finished])
                        .swapchains(&[self.swapchain.handle])
                        .image_indices(&[image_index]),
                );
                self.output_layout = vk::ImageLayout::GENERAL;
                match present {
                    Ok(present_suboptimal) if !suboptimal && !present_suboptimal => {}
                    Ok(_) | Err(vk::Result::ERROR_OUT_OF_DATE_KHR)
                        if !self.startup_resize_pending =>
                    {
                        self.resize(window)?;
                    }
                    Ok(_) | Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {}
                    Err(error) => {
                        return Err(eyre::eyre!(
                            "failed to present Vulkan demo image: {error:?}"
                        ));
                    }
                }
            }
            Ok(())
        }

        pub fn render_and_capture(
            &mut self,
            window: &Window,
            camera: GpuCamera,
            metrics: SlugFontMetrics,
        ) -> Result<DemoGpuFrame> {
            self.render(window, camera, metrics)?;
            let extent = self.swapchain.extent;
            if extent.width == 0 || extent.height == 0 {
                return Err(eyre::eyre!("cannot capture a zero-sized Vulkan demo frame"));
            }
            unsafe {
                self.device
                    .wait_for_fences(&[self.fence], true, u64::MAX)
                    .wrap_err("failed to wait for Vulkan demo capture source")?;
                self.device
                    .reset_fences(&[self.fence])
                    .wrap_err("failed to reset Vulkan demo capture fence")?;
                self.device
                    .reset_command_buffer(self.command_buffer, vk::CommandBufferResetFlags::empty())
                    .wrap_err("failed to reset Vulkan demo capture command buffer")?;
                self.device
                    .begin_command_buffer(
                        self.command_buffer,
                        &vk::CommandBufferBeginInfo::default(),
                    )
                    .wrap_err("failed to begin Vulkan demo capture command buffer")?;
                let output_to_copy = vk::ImageMemoryBarrier::default()
                    .image(self.output_image)
                    .old_layout(vk::ImageLayout::GENERAL)
                    .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE | vk::AccessFlags::TRANSFER_READ)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
                    .subresource_range(color_range());
                self.device.cmd_pipeline_barrier(
                    self.command_buffer,
                    vk::PipelineStageFlags::COMPUTE_SHADER | vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[output_to_copy],
                );
                self.device.cmd_copy_image_to_buffer(
                    self.command_buffer,
                    self.output_image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    self.readback.buffer,
                    &[vk::BufferImageCopy::default()
                        .buffer_offset(0)
                        .buffer_row_length(0)
                        .buffer_image_height(0)
                        .image_subresource(vk::ImageSubresourceLayers {
                            aspect_mask: vk::ImageAspectFlags::COLOR,
                            mip_level: 0,
                            base_array_layer: 0,
                            layer_count: 1,
                        })
                        .image_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
                        .image_extent(vk::Extent3D {
                            width: extent.width,
                            height: extent.height,
                            depth: 1,
                        })],
                );
                let output_general = vk::ImageMemoryBarrier::default()
                    .image(self.output_image)
                    .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                    .new_layout(vk::ImageLayout::GENERAL)
                    .src_access_mask(vk::AccessFlags::TRANSFER_READ)
                    .dst_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .subresource_range(color_range());
                self.device.cmd_pipeline_barrier(
                    self.command_buffer,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[output_general],
                );
                self.device
                    .end_command_buffer(self.command_buffer)
                    .wrap_err("failed to end Vulkan demo capture command buffer")?;
                self.device
                    .queue_submit(
                        self.queue,
                        &[vk::SubmitInfo::default().command_buffers(&[self.command_buffer])],
                        self.fence,
                    )
                    .wrap_err("failed to submit Vulkan demo capture command buffer")?;
                self.device
                    .wait_for_fences(&[self.fence], true, u64::MAX)
                    .wrap_err("failed to wait for Vulkan demo capture readback")?;
                let byte_count =
                    usize::try_from(u64::from(extent.width) * u64::from(extent.height) * 4)
                        .wrap_err("Vulkan demo capture readback is too large")?;
                let mapped = self
                    .device
                    .map_memory(
                        self.readback.memory,
                        0,
                        u64::try_from(byte_count).unwrap_or(u64::MAX),
                        vk::MemoryMapFlags::empty(),
                    )
                    .wrap_err("failed to map Vulkan demo capture readback")?;
                let bytes = slice::from_raw_parts(mapped.cast::<u8>(), byte_count);
                let frame = DemoGpuFrame::from_bgra(
                    extent.width,
                    extent.height,
                    usize::try_from(extent.width)
                        .ok()
                        .and_then(|width| width.checked_mul(4))
                        .unwrap_or_default(),
                    bytes,
                );
                self.device.unmap_memory(self.readback.memory);
                frame
            }
        }

        fn resize(&mut self, window: &Window) -> Result<()> {
            unsafe { self.device.device_wait_idle() }
                .wrap_err("failed to idle Vulkan demo device for resize")?;
            unsafe {
                self.device.destroy_image_view(self.output_view, None);
                self.device.destroy_image(self.output_image, None);
                self.device.free_memory(self.output_memory, None);
                self.device.destroy_buffer(self.readback.buffer, None);
                self.device.free_memory(self.readback.memory, None);
                self.swapchain_loader
                    .destroy_swapchain(self.swapchain.handle, None);
            }
            self.swapchain = create_swapchain(
                window,
                self.physical_device,
                &self.surface_loader,
                self.surface,
                &self.swapchain_loader,
                vk::SwapchainKHR::null(),
            )?;
            let (image, memory, view) = create_output_image(
                &self.instance,
                &self.device,
                self.physical_device,
                self.swapchain.extent,
            )?;
            self.output_image = image;
            self.output_memory = memory;
            self.output_view = view;
            self.readback = create_readback(
                &self.instance,
                &self.device,
                self.physical_device,
                self.swapchain.extent,
            )?;
            self.output_layout = vk::ImageLayout::UNDEFINED;
            update_image_descriptor(&self.device, self.descriptor_set, self.output_view);
            Ok(())
        }
    }

    impl Drop for Renderer {
        fn drop(&mut self) {
            unsafe {
                let _ = self.device.device_wait_idle();
                self.device.destroy_fence(self.fence, None);
                self.device.destroy_semaphore(self.render_finished, None);
                self.device.destroy_semaphore(self.image_available, None);
                self.device.destroy_command_pool(self.command_pool, None);
                self.device.destroy_pipeline(self.pipeline, None);
                self.device
                    .destroy_pipeline_layout(self.pipeline_layout, None);
                self.device.destroy_shader_module(self.shader_module, None);
                self.device
                    .destroy_descriptor_pool(self.descriptor_pool, None);
                self.device
                    .destroy_descriptor_set_layout(self.descriptor_set_layout, None);
                self.device.destroy_buffer(self.params.buffer, None);
                self.device.free_memory(self.params.memory, None);
                self.device.destroy_buffer(self.bands.buffer, None);
                self.device.free_memory(self.bands.memory, None);
                self.device.destroy_buffer(self.curves.buffer, None);
                self.device.free_memory(self.curves.memory, None);
                self.device.destroy_buffer(self.glyphs.buffer, None);
                self.device.free_memory(self.glyphs.memory, None);
                self.device.destroy_image_view(self.output_view, None);
                self.device.destroy_image(self.output_image, None);
                self.device.free_memory(self.output_memory, None);
                self.device.destroy_buffer(self.readback.buffer, None);
                self.device.free_memory(self.readback.memory, None);
                self.swapchain_loader
                    .destroy_swapchain(self.swapchain.handle, None);
                self.surface_loader.destroy_surface(self.surface, None);
                self.device.destroy_device(None);
                self.instance.destroy_instance(None);
            }
        }
    }

    fn pick_device(
        instance: &Instance,
        surfaces: &ash::khr::surface::Instance,
        surface: vk::SurfaceKHR,
    ) -> Result<(vk::PhysicalDevice, u32)> {
        for physical_device in unsafe { instance.enumerate_physical_devices() }
            .wrap_err("failed to enumerate Vulkan demo devices")?
        {
            let extension_properties =
                unsafe { instance.enumerate_device_extension_properties(physical_device) }
                    .wrap_err("failed to enumerate Vulkan device extensions")?;
            if !extension_properties.iter().any(|extension| unsafe { std::ffi::CStr::from_ptr(extension.extension_name.as_ptr()) } == ash::khr::swapchain::NAME) { continue; }
            let format_properties = unsafe {
                instance.get_physical_device_format_properties(physical_device, OUTPUT_FORMAT)
            };
            if !format_properties
                .optimal_tiling_features
                .contains(vk::FormatFeatureFlags::STORAGE_IMAGE)
            {
                continue;
            }
            for (index, family) in
                unsafe { instance.get_physical_device_queue_family_properties(physical_device) }
                    .iter()
                    .enumerate()
            {
                let present = unsafe {
                    surfaces.get_physical_device_surface_support(
                        physical_device,
                        index as u32,
                        surface,
                    )
                }
                .unwrap_or(false);
                if family
                    .queue_flags
                    .contains(vk::QueueFlags::COMPUTE | vk::QueueFlags::TRANSFER)
                    && present
                {
                    return Ok((physical_device, index as u32));
                }
            }
        }
        Err(eyre::eyre!(
            "no Vulkan device supports compute, storage images, transfer, and presentation"
        ))
    }

    fn create_swapchain(
        window: &Window,
        physical_device: vk::PhysicalDevice,
        surfaces: &ash::khr::surface::Instance,
        surface: vk::SurfaceKHR,
        loader: &ash::khr::swapchain::Device,
        old: vk::SwapchainKHR,
    ) -> Result<Swapchain> {
        let capabilities =
            unsafe { surfaces.get_physical_device_surface_capabilities(physical_device, surface) }
                .wrap_err("failed to query Vulkan surface capabilities")?;
        if !capabilities
            .supported_usage_flags
            .contains(vk::ImageUsageFlags::TRANSFER_DST)
        {
            return Err(eyre::eyre!(
                "Vulkan surface does not support transfer-destination swapchain images"
            ));
        }
        let formats =
            unsafe { surfaces.get_physical_device_surface_formats(physical_device, surface) }
                .wrap_err("failed to query Vulkan surface formats")?;
        let format = formats
            .iter()
            .find(|format| format.format == OUTPUT_FORMAT)
            .copied()
            .ok_or_else(|| eyre::eyre!("Vulkan surface does not expose B8G8R8A8_UNORM"))?;
        let size = window.inner_size();
        let extent = if capabilities.current_extent.width != u32::MAX {
            capabilities.current_extent
        } else {
            vk::Extent2D {
                width: size.width.clamp(
                    capabilities.min_image_extent.width,
                    capabilities.max_image_extent.width,
                ),
                height: size.height.clamp(
                    capabilities.min_image_extent.height,
                    capabilities.max_image_extent.height,
                ),
            }
        };
        let image_count = if capabilities.max_image_count == 0 {
            capabilities.min_image_count + 1
        } else {
            (capabilities.min_image_count + 1).min(capabilities.max_image_count)
        };
        let composite_alpha = [
            vk::CompositeAlphaFlagsKHR::OPAQUE,
            vk::CompositeAlphaFlagsKHR::INHERIT,
            vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED,
            vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED,
        ]
        .into_iter()
        .find(|alpha| capabilities.supported_composite_alpha.contains(*alpha))
        .unwrap_or(vk::CompositeAlphaFlagsKHR::OPAQUE);
        let handle = unsafe {
            loader.create_swapchain(
                &vk::SwapchainCreateInfoKHR::default()
                    .surface(surface)
                    .min_image_count(image_count)
                    .image_format(format.format)
                    .image_color_space(format.color_space)
                    .image_extent(extent)
                    .image_array_layers(1)
                    .image_usage(vk::ImageUsageFlags::TRANSFER_DST)
                    .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                    .pre_transform(capabilities.current_transform)
                    .composite_alpha(composite_alpha)
                    .present_mode(vk::PresentModeKHR::FIFO)
                    .clipped(true)
                    .old_swapchain(old),
                None,
            )
        }
        .wrap_err("failed to create the Vulkan demo swapchain")?;
        let images = unsafe { loader.get_swapchain_images(handle) }
            .wrap_err("failed to obtain Vulkan demo swapchain images")?;
        Ok(Swapchain {
            handle,
            extent,
            images,
        })
    }

    fn create_output_image(
        instance: &Instance,
        device: &ash::Device,
        physical_device: vk::PhysicalDevice,
        extent: vk::Extent2D,
    ) -> Result<(vk::Image, vk::DeviceMemory, vk::ImageView)> {
        let image = unsafe {
            device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(OUTPUT_FORMAT)
                    .extent(vk::Extent3D {
                        width: extent.width,
                        height: extent.height,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_SRC),
                None,
            )
        }
        .wrap_err("failed to create Vulkan demo output image")?;
        let requirements = unsafe { device.get_image_memory_requirements(image) };
        let memory_type = find_memory_type(
            instance,
            physical_device,
            requirements.memory_type_bits,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        )?;
        let memory = unsafe {
            device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(memory_type),
                None,
            )
        }
        .wrap_err("failed to allocate Vulkan demo output image memory")?;
        unsafe { device.bind_image_memory(image, memory, 0) }
            .wrap_err("failed to bind Vulkan demo output image memory")?;
        let view = unsafe {
            device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(OUTPUT_FORMAT)
                    .subresource_range(color_range()),
                None,
            )
        }
        .wrap_err("failed to create Vulkan demo output view")?;
        Ok((image, memory, view))
    }

    fn create_readback(
        instance: &Instance,
        device: &ash::Device,
        physical_device: vk::PhysicalDevice,
        extent: vk::Extent2D,
    ) -> Result<Buffer> {
        let byte_count = usize::try_from(u64::from(extent.width) * u64::from(extent.height) * 4)
            .wrap_err("Vulkan demo readback buffer is too large")?;
        let bytes = vec![0_u8; byte_count.max(4)];
        create_host_buffer(
            instance,
            device,
            physical_device,
            &bytes,
            vk::BufferUsageFlags::TRANSFER_DST,
        )
    }

    fn create_host_buffer(
        instance: &Instance,
        device: &ash::Device,
        physical_device: vk::PhysicalDevice,
        bytes: &[u8],
        usage: vk::BufferUsageFlags,
    ) -> Result<Buffer> {
        let buffer = unsafe {
            device.create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(u64::try_from(bytes.len().max(4)).unwrap_or(u64::MAX))
                    .usage(usage)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE),
                None,
            )
        }
        .wrap_err("failed to create Vulkan demo buffer")?;
        let requirements = unsafe { device.get_buffer_memory_requirements(buffer) };
        let memory_type = find_memory_type(
            instance,
            physical_device,
            requirements.memory_type_bits,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        )?;
        let memory = unsafe {
            device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(memory_type),
                None,
            )
        }
        .wrap_err("failed to allocate Vulkan demo buffer memory")?;
        unsafe { device.bind_buffer_memory(buffer, memory, 0) }
            .wrap_err("failed to bind Vulkan demo buffer memory")?;
        unsafe {
            let mapped = device
                .map_memory(
                    memory,
                    0,
                    u64::try_from(bytes.len()).unwrap_or(u64::MAX),
                    vk::MemoryMapFlags::empty(),
                )
                .wrap_err("failed to map Vulkan demo buffer")?;
            ptr::copy_nonoverlapping(bytes.as_ptr(), mapped.cast::<u8>(), bytes.len());
            device.unmap_memory(memory);
        }
        Ok(Buffer { buffer, memory })
    }

    fn find_memory_type(
        instance: &Instance,
        physical_device: vk::PhysicalDevice,
        bits: u32,
        properties: vk::MemoryPropertyFlags,
    ) -> Result<u32> {
        let memory = unsafe { instance.get_physical_device_memory_properties(physical_device) };
        for index in 0..memory.memory_type_count {
            if (bits & (1 << index)) != 0
                && memory.memory_types[index as usize]
                    .property_flags
                    .contains(properties)
            {
                return Ok(index);
            }
        }
        Err(eyre::eyre!(
            "Vulkan demo device has no compatible memory type"
        ))
    }

    fn create_descriptor_set_layout(device: &ash::Device) -> Result<vk::DescriptorSetLayout> {
        let bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(4)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
        ];
        unsafe {
            device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )
        }
        .wrap_err("failed to create Vulkan demo descriptor set layout")
    }

    fn update_descriptors(
        device: &ash::Device,
        set: vk::DescriptorSet,
        image_view: vk::ImageView,
        glyphs: &Buffer,
        curves: &Buffer,
        bands: &Buffer,
        params: &Buffer,
    ) {
        update_image_descriptor(device, set, image_view);
        let infos = [
            vk::DescriptorBufferInfo::default()
                .buffer(glyphs.buffer)
                .offset(0)
                .range(vk::WHOLE_SIZE),
            vk::DescriptorBufferInfo::default()
                .buffer(curves.buffer)
                .offset(0)
                .range(vk::WHOLE_SIZE),
            vk::DescriptorBufferInfo::default()
                .buffer(bands.buffer)
                .offset(0)
                .range(vk::WHOLE_SIZE),
            vk::DescriptorBufferInfo::default()
                .buffer(params.buffer)
                .offset(0)
                .range(128),
        ];
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(std::slice::from_ref(&infos[0])),
            vk::WriteDescriptorSet::default()
                .dst_set(set)
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(std::slice::from_ref(&infos[1])),
            vk::WriteDescriptorSet::default()
                .dst_set(set)
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(std::slice::from_ref(&infos[2])),
            vk::WriteDescriptorSet::default()
                .dst_set(set)
                .dst_binding(4)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(std::slice::from_ref(&infos[3])),
        ];
        unsafe {
            device.update_descriptor_sets(&writes, &[]);
        }
    }

    fn update_image_descriptor(
        device: &ash::Device,
        set: vk::DescriptorSet,
        image_view: vk::ImageView,
    ) {
        let info = [vk::DescriptorImageInfo::default()
            .image_view(image_view)
            .image_layout(vk::ImageLayout::GENERAL)];
        unsafe {
            device.update_descriptor_sets(
                &[vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .image_info(&info)],
                &[],
            );
        }
    }

    const fn color_range() -> vk::ImageSubresourceRange {
        vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        }
    }
}

pub use vulkan::Renderer as VulkanRenderer;
