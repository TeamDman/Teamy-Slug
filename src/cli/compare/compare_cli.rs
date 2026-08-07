use crate::cli::output::CliOutput;
use crate::cli::render::Backend;
use crate::cli::render::parse_character;
use crate::cli::render::render_selected;
use crate::demo::compare_frames;
use crate::demo::render_cpu;
use arbitrary::Arbitrary;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use figue::{self as args};

/// Compare a selected backend against the independent CPU all-curves oracle.
#[derive(Arbitrary, Debug, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
pub struct CompareArgs {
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
    /// Backend to compare against the CPU oracle.
    #[facet(args::named)]
    #[arbitrary(default)]
    pub backend: Backend,
    /// Maximum permitted per-pixel red-channel delta in `[0, 1]`.
    #[facet(args::named, default = 1.0)]
    #[arbitrary(default)]
    pub max_delta: f32,
    /// Maximum permitted mean red-channel delta in `[0, 1]`.
    #[facet(args::named, default = 0.01)]
    #[arbitrary(default)]
    pub mean_delta: f32,
}

#[derive(Facet, Debug)]
struct CompareReport {
    backend: &'static str,
    requested_character: String,
    resolved_character: String,
    width: u32,
    height: u32,
    max_delta: f32,
    mean_delta: f32,
    mismatched_pixels: u64,
    pixels: u64,
    device: Option<String>,
}

impl CompareArgs {
    /// # Errors
    ///
    /// Returns an error when the request is invalid or the selected backend
    /// exceeds either comparison threshold.
    #[expect(
        clippy::unused_async,
        reason = "command invoke methods share the async CLI dispatch shape"
    )]
    pub async fn invoke(self) -> Result<CliOutput> {
        if !self.max_delta.is_finite()
            || !self.mean_delta.is_finite()
            || self.max_delta < 0.0
            || self.mean_delta < 0.0
        {
            return Err(eyre!(
                "comparison thresholds must be finite and non-negative"
            ));
        }
        let character = parse_character(&self.character)?;
        let expected = render_cpu(character, self.width, self.height, self.font_size_pixels)?;
        let (actual, resolved_character, device) = render_selected(
            self.backend,
            character,
            self.width,
            self.height,
            self.font_size_pixels,
        )?;
        let summary = compare_frames(&expected, &actual).map_err(|error| eyre!(error))?;
        if summary.max_delta > self.max_delta || summary.mean_delta > self.mean_delta {
            return Err(eyre!(
                "{} comparison failed: max delta {:.6} (limit {:.6}), mean delta {:.6} (limit {:.6})",
                self.backend.name(),
                summary.max_delta,
                self.max_delta,
                summary.mean_delta,
                self.mean_delta,
            ));
        }
        Ok(CliOutput::facet(CompareReport {
            backend: self.backend.name(),
            requested_character: character.to_string(),
            resolved_character: resolved_character.to_string(),
            width: actual.width,
            height: actual.height,
            max_delta: summary.max_delta,
            mean_delta: summary.mean_delta,
            mismatched_pixels: summary.mismatched_pixels,
            pixels: summary.pixels,
            device,
        }))
    }
}
