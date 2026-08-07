use crate::cli::output::CliOutput;
use crate::demo::DemoFrame;
use crate::demo::frame_hash;
use crate::demo::render_cpu;
use arbitrary::Arbitrary;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use figue::{self as args};

/// Backend selected for a demonstration render.
#[derive(Arbitrary, Clone, Copy, Debug, Default, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum Backend {
    /// Independent CPU all-curves oracle.
    #[default]
    Cpu,
    /// No-window ash/Vulkan compute backend.
    Vulkan,
    /// No-window Direct3D 12 compute backend.
    Directx,
}

impl Backend {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Vulkan => "vulkan",
            Self::Directx => "directx",
        }
    }
}

/// Render one glyph through the selected backend.
#[derive(Arbitrary, Debug, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
pub struct RenderArgs {
    /// One Unicode scalar to render, such as `g` or `/`.
    #[facet(args::named, default = "g".to_owned())]
    #[arbitrary(default)]
    pub character: String,
    /// Output width in pixels.
    #[facet(args::named, default = 256)]
    #[arbitrary(default)]
    pub width: u32,
    /// Output height in pixels.
    #[facet(args::named, default = 256)]
    #[arbitrary(default)]
    pub height: u32,
    /// Font em size in physical pixels.
    #[facet(args::named, default = 256.0)]
    #[arbitrary(default)]
    pub font_size_pixels: f32,
    /// Rendering backend.
    #[facet(args::named, default)]
    #[arbitrary(default)]
    pub backend: Backend,
}

#[derive(Facet, Debug)]
struct RenderReport {
    backend: &'static str,
    requested_character: String,
    resolved_character: String,
    width: u32,
    height: u32,
    frame_hash_fnv1a64: String,
    nonzero_coverage_pixels: u64,
    device: Option<String>,
}

impl RenderArgs {
    /// # Errors
    ///
    /// Returns an error when the character or selected backend cannot render.
    #[expect(
        clippy::unused_async,
        reason = "command invoke methods share the async CLI dispatch shape"
    )]
    pub async fn invoke(self) -> Result<CliOutput> {
        let character = parse_character(&self.character)?;
        let (frame, resolved_character, device) = render_selected(
            self.backend,
            character,
            self.width,
            self.height,
            self.font_size_pixels,
        )?;
        let nonzero_coverage_pixels = frame
            .rgba
            .chunks_exact(4)
            .filter(|pixel| pixel[0] > 0)
            .count() as u64;
        Ok(CliOutput::facet(RenderReport {
            backend: self.backend.name(),
            requested_character: character.to_string(),
            resolved_character: resolved_character.to_string(),
            width: frame.width,
            height: frame.height,
            frame_hash_fnv1a64: format!("{:016x}", frame_hash(&frame)),
            nonzero_coverage_pixels,
            device,
        }))
    }
}

pub(crate) fn parse_character(value: &str) -> Result<char> {
    let mut characters = value.chars();
    let character = characters
        .next()
        .ok_or_else(|| eyre!("--character must contain one Unicode scalar"))?;
    if characters.next().is_some() {
        return Err(eyre!("--character must contain exactly one Unicode scalar"));
    }
    Ok(character)
}

pub(crate) fn render_selected(
    backend: Backend,
    character: char,
    width: u32,
    height: u32,
    font_size_pixels: f32,
) -> Result<(DemoFrame, char, Option<String>)> {
    match backend {
        Backend::Cpu => {
            let frame = render_cpu(character, width, height, font_size_pixels)?;
            let font = crate::slug::SlugFont::embedded()?;
            let geometry = font.glyph_geometry(character)?;
            Ok((frame, geometry.resolved_character, None))
        }
        Backend::Vulkan => {
            #[cfg(feature = "vulkan")]
            {
                let renderer = crate::vulkan_slug::VulkanSlugRenderer::new()?;
                let result = renderer.render(crate::vulkan_slug::VulkanSlugRenderRequest {
                    character,
                    width,
                    height,
                    font_size_pixels,
                })?;
                Ok((
                    DemoFrame {
                        width: result.width,
                        height: result.height,
                        rgba: result.rgba,
                    },
                    result.resolved_character,
                    Some(result.device.device_name),
                ))
            }
            #[cfg(not(feature = "vulkan"))]
            {
                Err(eyre!(
                    "Vulkan backend is not compiled; use --features vulkan"
                ))
            }
        }
        Backend::Directx => {
            #[cfg(all(feature = "directx", windows))]
            {
                let renderer = crate::directx_slug::DirectXSlugRenderer::new()?;
                let result = renderer.render(crate::directx_slug::DirectXSlugRenderRequest {
                    character,
                    width,
                    height,
                    font_size_pixels,
                })?;
                Ok((
                    DemoFrame {
                        width: result.width,
                        height: result.height,
                        rgba: result.rgba,
                    },
                    result.resolved_character,
                    Some(result.device.adapter_name),
                ))
            }
            #[cfg(not(all(feature = "directx", windows)))]
            {
                Err(eyre!(
                    "DirectX backend is not compiled; use --features directx"
                ))
            }
        }
    }
}
