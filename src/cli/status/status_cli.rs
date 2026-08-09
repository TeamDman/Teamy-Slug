use crate::cli::output::CliOutput;
use arbitrary::Arbitrary;
use eyre::Result;
use facet::Facet;

#[derive(Facet, Debug)]
struct StatusReport {
    project: &'static str,
    algorithm: &'static str,
    cpu_reference: &'static str,
    vulkan_backend: &'static str,
    directx_backend: &'static str,
}

/// Show the current Teamy-Slug demonstration scope.
#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct StatusArgs;

impl StatusArgs {
    /// # Errors
    ///
    /// This command currently reports static project metadata and cannot fail.
    #[expect(
        clippy::unused_async,
        reason = "command invoke methods share the async CLI dispatch shape"
    )]
    pub async fn invoke(self) -> Result<CliOutput> {
        Ok(CliOutput::facet(StatusReport {
            project: "Teamy-Slug",
            algorithm: "Slug analytic outline coverage",
            cpu_reference: "fontdue oracle plus GPU self-test",
            vulkan_backend: "ash/Vulkan compute demonstration",
            directx_backend: "Direct3D 12 compute demonstration",
        }))
    }
}
