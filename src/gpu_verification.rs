//! Shared GPU-readback verification fixtures and fontdue comparison policy.
//!
//! Backend tests and the runtime `self-test` command use this module so they
//! cannot silently drift into testing different glyphs, sizes, or tolerances.

use crate::demo::ComparisonSummary;
use crate::demo::DemoFrame;
use crate::demo::compare_to_fontdue;

/// One deterministic offscreen GPU verification fixture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpuVerificationFixture {
    /// Requested Unicode scalar.
    pub character: char,
    /// Readback width in pixels.
    pub width: u32,
    /// Readback height in pixels.
    pub height: u32,
    /// Font em size in physical pixels.
    pub font_size_pixels: f32,
}

/// Shared fixtures covering curved glyphs, diagonals, and demo-sized straight
/// edges. The latter are the regression cases for the analytic GPU solver.
pub const GPU_VERIFICATION_FIXTURES: &[GpuVerificationFixture] = &[
    GpuVerificationFixture {
        character: 'g',
        width: 128,
        height: 128,
        font_size_pixels: 128.0,
    },
    GpuVerificationFixture {
        character: '/',
        width: 128,
        height: 128,
        font_size_pixels: 128.0,
    },
    GpuVerificationFixture {
        character: 'b',
        width: 128,
        height: 128,
        font_size_pixels: 128.0,
    },
    GpuVerificationFixture {
        character: 'r',
        width: 128,
        height: 128,
        font_size_pixels: 128.0,
    },
    GpuVerificationFixture {
        character: '6',
        width: 128,
        height: 128,
        font_size_pixels: 128.0,
    },
    GpuVerificationFixture {
        character: 'L',
        width: 160,
        height: 192,
        font_size_pixels: 176.0,
    },
    GpuVerificationFixture {
        character: 'G',
        width: 160,
        height: 192,
        font_size_pixels: 176.0,
    },
];

/// Result of comparing one actual GPU readback with fontdue.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuVerificationReport {
    /// Requested fixture.
    pub fixture: GpuVerificationFixture,
    /// Character selected after Slug fallback resolution.
    pub resolved_character: char,
    /// Coverage comparison metrics.
    pub summary: ComparisonSummary,
    /// Whether the shared fontdue tolerance passed.
    pub passed: bool,
}

/// Compare one true backend readback with the independent fontdue oracle.
///
/// # Errors
///
/// Returns an error when the readback is malformed or the fontdue reference
/// cannot be produced.
pub fn verify_gpu_frame(
    fixture: GpuVerificationFixture,
    actual: &DemoFrame,
) -> Result<GpuVerificationReport, String> {
    if actual.width != fixture.width || actual.height != fixture.height {
        return Err(format!(
            "GPU readback dimensions are {}x{}, expected {}x{}",
            actual.width, actual.height, fixture.width, fixture.height
        ));
    }
    let (summary, passed, resolved_character) =
        compare_to_fontdue(actual, fixture.character, fixture.font_size_pixels)?;
    Ok(GpuVerificationReport {
        fixture,
        resolved_character,
        summary,
        passed,
    })
}
