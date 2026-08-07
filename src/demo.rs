//! Shared single-glyph demo request, CPU rendering, and comparison summaries.

use crate::slug::Point;
use crate::slug::SlugError;
use crate::slug::SlugFont;
use crate::slug::coverage_all_curves;
use num_traits::ToPrimitive;

/// A tightly packed top-left RGBA8 demo frame.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DemoFrame {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// RGBA8 pixels in row-major order.
    pub rgba: Vec<u8>,
}

/// Render one glyph through the independent all-curves CPU oracle.
///
/// # Errors
///
/// Returns a Slug contract error when the embedded face, request scale, glyph
/// geometry, coverage sample, or output allocation is invalid.
pub fn render_cpu(
    character: char,
    width: u32,
    height: u32,
    font_size_pixels: f32,
) -> Result<DemoFrame, SlugError> {
    if width == 0 || height == 0 {
        return Err(SlugError::InvalidScale);
    }
    if !font_size_pixels.is_finite() || font_size_pixels <= 0.0 {
        return Err(SlugError::InvalidScale);
    }
    let font = SlugFont::embedded()?;
    let geometry = font.glyph_geometry(character)?;
    let metrics = font.metrics();
    let scale = font_size_pixels / f32::from(metrics.units_per_em);
    let width_f32 = width
        .to_f32()
        .ok_or(SlugError::CountOverflow("demo width conversion"))?;
    let centered_offset = ((width_f32 - geometry.advance * scale) * 0.5).max(0.0);
    let byte_count = usize::try_from(width)
        .ok()
        .and_then(|width| usize::try_from(height).ok()?.checked_mul(width))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(SlugError::CountOverflow("demo frame byte length"))?;
    let mut rgba = vec![0_u8; byte_count];
    for row in 0..height {
        for column in 0..width {
            let column_f32 = column
                .to_f32()
                .ok_or(SlugError::CountOverflow("demo column conversion"))?;
            let row_f32 = row
                .to_f32()
                .ok_or(SlugError::CountOverflow("demo row conversion"))?;
            let sample = Point::new(
                (column_f32 + 0.5 - centered_offset) / scale,
                metrics.ascender - (row_f32 + 0.5) / scale,
            );
            let coverage = coverage_all_curves(&geometry.curves, geometry.bounds, sample, scale)?;
            let alpha = (coverage * 255.0)
                .round()
                .clamp(0.0, 255.0)
                .to_u8()
                .ok_or(SlugError::CountOverflow("demo alpha conversion"))?;
            let index = (usize::try_from(row)
                .map_err(|_error| SlugError::CountOverflow("demo row index"))?
                * usize::try_from(width)
                    .map_err(|_error| SlugError::CountOverflow("demo width index"))?
                + usize::try_from(column)
                    .map_err(|_error| SlugError::CountOverflow("demo column index"))?)
                * 4;
            rgba[index] = alpha;
            rgba[index + 1] = alpha;
            rgba[index + 2] = alpha;
            rgba[index + 3] = 255;
        }
    }
    Ok(DemoFrame {
        width,
        height,
        rgba,
    })
}

/// Summary metrics for comparing two same-sized RGBA8 frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ComparisonSummary {
    /// Maximum absolute channel delta normalized to `[0, 1]`.
    pub max_delta: f32,
    /// Mean absolute channel delta normalized to `[0, 1]`.
    pub mean_delta: f32,
    /// Pixels whose red-channel delta exceeds one quantization step.
    pub mismatched_pixels: u64,
    /// Total pixels compared.
    pub pixels: u64,
}

/// Compare the red/coverage channels of two same-sized frames.
///
/// # Errors
///
/// Returns an error when dimensions differ or either frame is malformed.
pub fn compare_frames(lhs: &DemoFrame, rhs: &DemoFrame) -> Result<ComparisonSummary, String> {
    let expected_bytes = usize::try_from(lhs.width)
        .ok()
        .and_then(|width| usize::try_from(lhs.height).ok()?.checked_mul(width))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "frame dimensions overflow usize".to_owned())?;
    if lhs.width != rhs.width || lhs.height != rhs.height {
        return Err("frame dimensions differ".to_owned());
    }
    if lhs.rgba.len() != expected_bytes || rhs.rgba.len() != expected_bytes {
        return Err("frame byte length does not match dimensions".to_owned());
    }
    let mut max_delta = 0.0_f32;
    let mut total_delta = 0.0_f32;
    let mut mismatched_pixels = 0_u64;
    for (left, right) in lhs.rgba.chunks_exact(4).zip(rhs.rgba.chunks_exact(4)) {
        let delta = (f32::from(left[0]) - f32::from(right[0])).abs() / 255.0;
        max_delta = max_delta.max(delta);
        total_delta += delta;
        mismatched_pixels += u64::from(delta > (1.0 / 255.0));
    }
    let pixels = u64::from(lhs.width) * u64::from(lhs.height);
    Ok(ComparisonSummary {
        max_delta,
        mean_delta: total_delta / pixels.max(1).to_f32().unwrap_or(f32::MAX),
        mismatched_pixels,
        pixels,
    })
}

/// Stable FNV-1a identity for a rendered frame.
#[must_use]
pub fn frame_hash(frame: &DemoFrame) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in &frame.rgba {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
