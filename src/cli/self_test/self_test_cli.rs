use crate::cli::output::CliOutput;
#[cfg(any(feature = "vulkan", all(feature = "directx", windows)))]
use crate::demo::DemoFrame;
#[cfg(any(feature = "vulkan", all(feature = "directx", windows)))]
use crate::gpu_verification::GPU_VERIFICATION_FIXTURES;
#[cfg(any(feature = "vulkan", all(feature = "directx", windows)))]
use crate::gpu_verification::GpuVerificationFixture;
#[cfg(any(feature = "vulkan", all(feature = "directx", windows)))]
use crate::gpu_verification::GpuVerificationReport;
#[cfg(any(feature = "vulkan", all(feature = "directx", windows)))]
use crate::gpu_verification::verify_gpu_frame;
use arbitrary::Arbitrary;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use figue::{self as args};

/// GPU backend(s) selected by the runtime verification command.
#[derive(Arbitrary, Clone, Copy, Debug, Default, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum SelfTestBackend {
    /// Run the Vulkan and Direct3D 12 readback suites.
    #[default]
    Both,
    /// Run only the ash/Vulkan readback suite.
    Vulkan,
    /// Run only the Direct3D 12 readback suite.
    Directx,
}

impl SelfTestBackend {
    const fn name(self) -> &'static str {
        match self {
            Self::Both => "both",
            Self::Vulkan => "vulkan",
            Self::Directx => "directx",
        }
    }
}

/// Run the actual offscreen GPU renderers and compare their readbacks with
/// fontdue using the shared integration-test fixtures.
#[derive(Arbitrary, Debug, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
pub struct SelfTestArgs {
    /// GPU suite to run; defaults to both backends.
    #[facet(args::named, default)]
    #[arbitrary(default)]
    pub backend: SelfTestBackend,
}

#[derive(Facet, Debug)]
struct SelfTestReport {
    backend: &'static str,
    passed: bool,
    suites: Vec<BackendReport>,
}

#[derive(Facet, Debug)]
struct BackendReport {
    backend: &'static str,
    device: String,
    passed: bool,
    fixtures: Vec<FixtureReport>,
}

#[derive(Facet, Debug)]
struct FixtureReport {
    character: String,
    resolved_character: String,
    width: u32,
    height: u32,
    max_delta: f32,
    mean_delta: f32,
    mismatched_pixels: u64,
    pixels: u64,
    passed: bool,
}

impl SelfTestArgs {
    /// # Errors
    ///
    /// Returns an error when a requested GPU backend is unavailable, cannot
    /// render a fixture, or fails the shared fontdue tolerance.
    #[expect(
        clippy::unused_async,
        reason = "command invoke methods share the async CLI dispatch shape"
    )]
    pub async fn invoke(self) -> Result<CliOutput> {
        #[cfg(all(feature = "demo", windows))]
        crate::gpu_demo::DemoGlyphData::new()
            .map_err(|error| eyre!("demo GPU data-pack self-test failed: {error}"))?;
        let suites = match self.backend {
            SelfTestBackend::Both => vec![run_vulkan()?, run_directx()?],
            SelfTestBackend::Vulkan => vec![run_vulkan()?],
            SelfTestBackend::Directx => vec![run_directx()?],
        };
        let passed = suites.iter().all(|suite| suite.passed);
        let report = SelfTestReport {
            backend: self.backend.name(),
            passed,
            suites,
        };
        if !report.passed {
            return Err(eyre!("GPU self-test failed: {report:?}"));
        }
        Ok(CliOutput::facet(report))
    }
}

#[cfg(any(feature = "vulkan", all(feature = "directx", windows)))]
fn report_fixture(
    fixture: GpuVerificationFixture,
    report: &GpuVerificationReport,
) -> FixtureReport {
    FixtureReport {
        character: fixture.character.to_string(),
        resolved_character: report.resolved_character.to_string(),
        width: fixture.width,
        height: fixture.height,
        max_delta: report.summary.max_delta,
        mean_delta: report.summary.mean_delta,
        mismatched_pixels: report.summary.mismatched_pixels,
        pixels: report.summary.pixels,
        passed: report.passed,
    }
}

#[cfg(feature = "vulkan")]
fn run_vulkan() -> Result<BackendReport> {
    let renderer = crate::vulkan_slug::VulkanSlugRenderer::new()
        .map_err(|error| eyre!("Vulkan self-test setup failed: {error}"))?;
    let mut device = None;
    let mut fixtures = Vec::with_capacity(GPU_VERIFICATION_FIXTURES.len());
    for fixture in GPU_VERIFICATION_FIXTURES {
        let result = renderer
            .render(crate::vulkan_slug::VulkanSlugRenderRequest {
                character: fixture.character,
                width: fixture.width,
                height: fixture.height,
                font_size_pixels: fixture.font_size_pixels,
            })
            .map_err(|error| eyre!("Vulkan self-test {:?} failed: {error}", fixture.character))?;
        device = Some(result.device.device_name.clone());
        let actual = DemoFrame {
            width: result.width,
            height: result.height,
            rgba: result.rgba,
        };
        let report = verify_gpu_frame(*fixture, &actual).map_err(|error| {
            eyre!(
                "Vulkan self-test {:?} comparison failed: {error}",
                fixture.character
            )
        })?;
        fixtures.push(report_fixture(*fixture, &report));
    }
    let passed = fixtures.iter().all(|fixture| fixture.passed);
    Ok(BackendReport {
        backend: "vulkan",
        device: device.unwrap_or_else(|| "unknown".to_owned()),
        passed,
        fixtures,
    })
}

#[cfg(not(feature = "vulkan"))]
fn run_vulkan() -> Result<BackendReport> {
    Err(eyre!("Vulkan self-test requires --features vulkan"))
}

#[cfg(all(feature = "directx", windows))]
fn run_directx() -> Result<BackendReport> {
    let renderer = crate::directx_slug::DirectXSlugRenderer::new()
        .map_err(|error| eyre!("DirectX self-test setup failed: {error}"))?;
    let mut device = None;
    let mut fixtures = Vec::with_capacity(GPU_VERIFICATION_FIXTURES.len());
    for fixture in GPU_VERIFICATION_FIXTURES {
        let result = renderer
            .render(crate::directx_slug::DirectXSlugRenderRequest {
                character: fixture.character,
                width: fixture.width,
                height: fixture.height,
                font_size_pixels: fixture.font_size_pixels,
            })
            .map_err(|error| eyre!("DirectX self-test {:?} failed: {error}", fixture.character))?;
        device = Some(result.device.adapter_name.clone());
        let actual = DemoFrame {
            width: result.width,
            height: result.height,
            rgba: result.rgba,
        };
        let report = verify_gpu_frame(*fixture, &actual).map_err(|error| {
            eyre!(
                "DirectX self-test {:?} comparison failed: {error}",
                fixture.character
            )
        })?;
        fixtures.push(report_fixture(*fixture, &report));
    }
    let passed = fixtures.iter().all(|fixture| fixture.passed);
    Ok(BackendReport {
        backend: "directx",
        device: device.unwrap_or_else(|| "unknown".to_owned()),
        passed,
        fixtures,
    })
}

#[cfg(not(all(feature = "directx", windows)))]
fn run_directx() -> Result<BackendReport> {
    Err(eyre!(
        "DirectX self-test requires Windows and --features directx"
    ))
}
