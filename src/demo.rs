//! Shared single-glyph demo request, CPU rendering, and comparison summaries.

use crate::slug::Point;
use crate::slug::SlugError;
use crate::slug::SlugFont;
use crate::slug::coverage_all_curves;
use fontdue::Font;
use fontdue::FontSettings;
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

/// Mean-delta tolerance used by the independent fontdue comparison harness.
pub const FONTDUE_MEAN_DELTA_TOLERANCE: f32 = 0.06;
/// Fraction of pixels allowed to differ by more than the visual tolerance.
pub const FONTDUE_MISMATCH_RATIO_TOLERANCE: f32 = 0.10;
/// Per-pixel difference treated as a visible fontdue mismatch.
pub const FONTDUE_PIXEL_DELTA_TOLERANCE: f32 = 0.20;

/// Render the fontdue reference into the same centered, ascender-based frame
/// coordinates used by the Slug demo and GPU backends.
///
/// This is intentionally a separate raster implementation. It consumes only
/// the embedded font bytes and fontdue's bitmap; it does not call Slug
/// coverage or reuse the GPU packing path.
///
/// # Errors
///
/// Returns an error when the dimensions, size, embedded font, or coordinate
/// conversions are invalid.
pub fn render_fontdue(
    character: char,
    width: u32,
    height: u32,
    font_size_pixels: f32,
) -> Result<(DemoFrame, char), String> {
    if width == 0 || height == 0 {
        return Err("fontdue frame dimensions must be non-zero".to_owned());
    }
    if !font_size_pixels.is_finite() || font_size_pixels <= 0.0 {
        return Err("fontdue font size must be finite and positive".to_owned());
    }
    let slug_font = SlugFont::embedded().map_err(|error| error.to_string())?;
    let geometry = slug_font
        .glyph_geometry(character)
        .map_err(|error| error.to_string())?;
    let metrics = slug_font.metrics();
    let scale = font_size_pixels / f32::from(metrics.units_per_em);
    let centered_offset = ((width
        .to_f32()
        .ok_or_else(|| "width conversion failed".to_owned())?
        - geometry.advance * scale)
        * 0.5)
        .max(0.0);
    let fontdue = Font::from_bytes(crate::EMBEDDED_FONT, FontSettings::default())
        .map_err(|error| format!("fontdue rejected the embedded font: {error}"))?;
    let (fontdue_metrics, bitmap) =
        fontdue.rasterize(geometry.resolved_character, font_size_pixels);
    let raster_left = fontdue_metrics
        .xmin
        .to_f32()
        .ok_or_else(|| "fontdue xmin conversion failed".to_owned())?;
    let raster_bottom = fontdue_metrics
        .ymin
        .to_f32()
        .ok_or_else(|| "fontdue ymin conversion failed".to_owned())?;
    let raster_extent_y = fontdue_metrics
        .height
        .to_f32()
        .ok_or_else(|| "fontdue height conversion failed".to_owned())?;
    let byte_count = usize::try_from(width)
        .ok()
        .and_then(|width| usize::try_from(height).ok()?.checked_mul(width))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "fontdue frame byte length overflows usize".to_owned())?;
    let mut rgba = vec![0_u8; byte_count];
    let ascender_pixels = metrics.ascender * scale;
    for row in 0..height {
        for column in 0..width {
            let frame_x = column
                .to_f32()
                .ok_or_else(|| "column conversion failed".to_owned())?
                + 0.5
                - centered_offset;
            let frame_y = ascender_pixels
                - (row
                    .to_f32()
                    .ok_or_else(|| "row conversion failed".to_owned())?
                    + 0.5);
            let fontdue_column = (frame_x - raster_left - 0.5)
                .round()
                .to_isize()
                .ok_or_else(|| "fontdue column conversion failed".to_owned())?;
            let fontdue_row = (raster_bottom + raster_extent_y - 0.5 - frame_y)
                .round()
                .to_isize()
                .ok_or_else(|| "fontdue row conversion failed".to_owned())?;
            let alpha = if fontdue_column >= 0
                && fontdue_row >= 0
                && usize::try_from(fontdue_column)
                    .is_ok_and(|column| column < fontdue_metrics.width)
                && usize::try_from(fontdue_row).is_ok_and(|row| row < fontdue_metrics.height)
            {
                let index = usize::try_from(fontdue_row)
                    .map_err(|error| format!("fontdue row index conversion failed: {error}"))?
                    * fontdue_metrics.width
                    + usize::try_from(fontdue_column).map_err(|error| {
                        format!("fontdue column index conversion failed: {error}")
                    })?;
                bitmap.get(index).copied().unwrap_or(0)
            } else {
                0
            };
            let row_index = usize::try_from(row)
                .map_err(|error| format!("row index conversion failed: {error}"))?;
            let width_index = usize::try_from(width)
                .map_err(|error| format!("width index conversion failed: {error}"))?;
            let column_index = usize::try_from(column)
                .map_err(|error| format!("column index conversion failed: {error}"))?;
            let index = (row_index * width_index + column_index) * 4;
            rgba[index] = alpha;
            rgba[index + 1] = alpha;
            rgba[index + 2] = alpha;
            rgba[index + 3] = 255;
        }
    }
    Ok((
        DemoFrame {
            width,
            height,
            rgba,
        },
        geometry.resolved_character,
    ))
}

/// Compare a real backend readback with the independent fontdue frame.
///
/// The boolean indicates the declared visual tolerance used by the runtime
/// self-test and backend integration tests.
///
/// # Errors
///
/// Returns an error when the fontdue reference cannot be rendered or the
/// readback dimensions/bytes are malformed.
pub fn compare_to_fontdue(
    actual: &DemoFrame,
    character: char,
    font_size_pixels: f32,
) -> Result<(ComparisonSummary, bool, char), String> {
    let (expected, resolved_character) =
        render_fontdue(character, actual.width, actual.height, font_size_pixels)?;
    let summary = compare_frames_with_threshold(&expected, actual, FONTDUE_PIXEL_DELTA_TOLERANCE)?;
    let mismatch_ratio = summary.mismatched_pixels.to_f32().unwrap_or(f32::MAX)
        / summary.pixels.max(1).to_f32().unwrap_or(f32::MAX);
    let within_tolerance = summary.mean_delta <= FONTDUE_MEAN_DELTA_TOLERANCE
        && mismatch_ratio <= FONTDUE_MISMATCH_RATIO_TOLERANCE;
    Ok((summary, within_tolerance, resolved_character))
}

/// Compare the red/coverage channels of two same-sized frames.
///
/// # Errors
///
/// Returns an error when dimensions differ or either frame is malformed.
pub fn compare_frames(lhs: &DemoFrame, rhs: &DemoFrame) -> Result<ComparisonSummary, String> {
    compare_frames_with_threshold(lhs, rhs, 1.0 / 255.0)
}

/// Compare two same-sized RGBA8 frames with a caller-selected mismatch delta.
///
/// # Errors
///
/// Returns an error when dimensions or byte lengths differ, or when the
/// mismatch threshold is outside `[0, 1]`.
pub fn compare_frames_with_threshold(
    lhs: &DemoFrame,
    rhs: &DemoFrame,
    mismatch_threshold: f32,
) -> Result<ComparisonSummary, String> {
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
    if !mismatch_threshold.is_finite() || !(0.0..=1.0).contains(&mismatch_threshold) {
        return Err("mismatch threshold must be finite and in [0, 1]".to_owned());
    }
    let mut max_delta = 0.0_f32;
    let mut total_delta = 0.0_f32;
    let mut mismatched_pixels = 0_u64;
    for (left, right) in lhs.rgba.chunks_exact(4).zip(rhs.rgba.chunks_exact(4)) {
        let delta = (f32::from(left[0]) - f32::from(right[0])).abs() / 255.0;
        max_delta = max_delta.max(delta);
        total_delta += delta;
        mismatched_pixels += u64::from(delta > mismatch_threshold);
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
