use crate::cli::output::CliOutput;
use arbitrary::Arbitrary;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use figue::{self as args};
#[cfg(all(feature = "demo", windows))]
use std::path::PathBuf;
use teamy_cancellation::CancellationToken;

/// Open the interactive two-backend Slug wall demo.
#[derive(Arbitrary, Debug, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
pub struct DemoArgs {
    /// Write synchronized backend frames, a diff image, and a JSON report.
    #[facet(args::named)]
    #[arbitrary(default)]
    pub capture_dir: Option<String>,
    /// Number of synchronized frames to capture when `--capture-dir` is set.
    #[facet(args::named, default = 1)]
    #[arbitrary(default)]
    pub capture_frames: u32,
}

impl DemoArgs {
    /// Run the interactive demo until either window closes or cancellation is
    /// requested.
    ///
    /// # Errors
    ///
    /// Returns an actionable error when the demo feature, platform, window
    /// system, Vulkan device, or Direct3D 12 device is unavailable.
    #[expect(
        clippy::unused_async,
        reason = "command invoke methods share the async CLI dispatch shape"
    )]
    pub async fn invoke(self, cancellation_token: CancellationToken) -> Result<CliOutput> {
        if self.capture_dir.is_some() && self.capture_frames == 0 {
            return Err(eyre!("--capture-frames must be at least 1"));
        }
        #[cfg(all(feature = "demo", windows))]
        {
            let summary = crate::interactive_demo::run(
                &cancellation_token,
                self.capture_dir.map(PathBuf::from),
                self.capture_frames,
            )?;
            Ok(summary.map_or_else(CliOutput::none, CliOutput::facet))
        }

        #[cfg(not(all(feature = "demo", windows)))]
        {
            let _ = cancellation_token;
            let _ = self;
            Err(eyre!(
                "the interactive demo requires Windows and --features demo"
            ))
        }
    }
}
