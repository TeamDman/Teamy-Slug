pub mod compare;
pub mod demo;
pub mod facet_shape;
pub mod global_args;
pub mod output;
pub mod render;
pub mod self_test;
pub mod status;

use crate::cli::compare::CompareArgs;
use crate::cli::demo::DemoArgs;
use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use crate::cli::render::RenderArgs;
use crate::cli::self_test::SelfTestArgs;
use crate::cli::status::StatusArgs;
use arbitrary::Arbitrary;
use eyre::Context;
use facet::Facet;
use figue::FigueBuiltins;
use figue::{self as args};
use teamy_cancellation::CancellationToken;

/// Teamy-Slug cross-backend font-rendering demonstration.
///
/// Environment variables:
/// - `TEAMY_SLUG_HOME_DIR` overrides the application home directory.
/// - `TEAMY_SLUG_CACHE_DIR` overrides the cache directory.
/// - `RUST_LOG` provides a tracing filter when `--log-filter` is omitted.
#[derive(Facet, Arbitrary, Debug)]
pub struct Cli {
    /// Global arguments (`debug`, `log_filter`, `log_file`).
    #[facet(flatten)]
    pub global_args: GlobalArgs,

    /// Standard CLI options (help, version, completions).
    #[facet(flatten)]
    #[arbitrary(default)]
    pub builtins: FigueBuiltins,

    /// The command to run.
    #[facet(args::subcommand)]
    pub command: Command,
}

impl PartialEq for Cli {
    fn eq(&self, other: &Self) -> bool {
        self.global_args == other.global_args && self.command == other.command
    }
}

impl Cli {
    /// # Errors
    ///
    /// This function will return an error if the tokio runtime cannot be built
    /// or if the command fails.
    pub fn invoke(self, cancellation_token: CancellationToken) -> eyre::Result<CliOutput> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .wrap_err("failed to build tokio runtime")?;
        runtime.block_on(async move { self.command.invoke(cancellation_token).await })
    }
}

/// Project commands.
#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum Command {
    /// Open the interactive Vulkan and Direct3D 12 wall demo.
    Demo(DemoArgs),
    /// Compare one backend against the CPU all-curves oracle.
    Compare(CompareArgs),
    /// Render one glyph through the CPU, Vulkan, or DirectX demonstration backend.
    Render(RenderArgs),
    /// Show the current demonstration scope and backend availability policy.
    Status(StatusArgs),
    /// Render deterministic GPU fixtures and compare readbacks against fontdue.
    SelfTest(SelfTestArgs),
}

impl Command {
    /// # Errors
    ///
    /// This function will return an error if the command fails.
    pub async fn invoke(self, cancellation_token: CancellationToken) -> eyre::Result<CliOutput> {
        cancellation_token.bail_if_cancelled()?;
        match self {
            Self::Demo(args) => args.invoke(cancellation_token).await,
            Self::Compare(args) => args.invoke().await,
            Self::Render(args) => args.invoke().await,
            Self::Status(args) => args.invoke().await,
            Self::SelfTest(args) => args.invoke().await,
        }
    }
}
