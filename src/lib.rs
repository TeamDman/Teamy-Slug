#![deny(clippy::disallowed_methods)]
#![deny(clippy::disallowed_macros)]

pub mod cli;
pub mod demo;
#[cfg(all(feature = "directx", windows))]
pub mod directx_slug;
#[cfg(all(feature = "demo", windows))]
pub mod gpu_demo;
pub mod gpu_verification;
#[cfg(all(feature = "demo", windows))]
pub mod interactive_demo;
pub mod logging_init;
pub mod paths;
/// Renderer-neutral Slug outline, band, packing, and coverage contract.
pub mod slug;
#[cfg(feature = "vulkan")]
pub mod vulkan_offscreen;
#[cfg(feature = "vulkan")]
pub mod vulkan_slug;
#[cfg(windows)]
mod windows_startup;

/// The deterministic font fixture used by every backend and correctness test.
pub const EMBEDDED_FONT: &[u8] =
    include_bytes!("../resources/CaskaydiaCoveNerdFontMono-Regular.ttf");

/// Stable identifier for the bundled regular monospace face.
pub const EMBEDDED_FONT_ID: &str = "CaskaydiaCoveNerdFontMono-Regular";

/// SHA-256 of [`EMBEDDED_FONT`], recorded for reproducible comparisons.
pub const EMBEDDED_FONT_SHA256: &str =
    "32aa528c1d9be2240ceac90aa05f4e554679cabeb11b93684eb24ec4930bd0ea";

use crate::cli::Cli;
use chrono::DateTime;
use chrono::Local;
use chrono::Utc;
use teamy_cancellation::CtrlCHandler;

/// Version string combining package version, git repository metadata, and build time.
fn version() -> String {
    let built_at = option_env!("BUILD_TIMESTAMP_UNIX")
        .and_then(|value| value.parse::<i64>().ok())
        .and_then(|timestamp| DateTime::<Utc>::from_timestamp(timestamp, 0))
        .map_or_else(
            || "unknown build time".to_string(),
            |timestamp| {
                timestamp
                    .with_timezone(&Local)
                    .format("%Y-%m-%d %H:%M:%S %Z")
                    .to_string()
            },
        );

    format!(
        "{} (repo {}, branch {}, rev {}, worktree {}, built {})",
        env!("CARGO_PKG_VERSION"),
        env!("GIT_REPOSITORY_URL"),
        env!("GIT_BRANCH"),
        env!("GIT_REVISION"),
        env!("GIT_WORKTREE_STATUS"),
        built_at,
    )
}

/// Entrypoint for the program.
///
/// # Errors
///
/// This function will return an error if `color_eyre` installation, CLI parsing, logging initialization, command execution, or command output rendering fails.
///
/// # Panics
///
/// Panics if the CLI schema is invalid (should never happen with correct code).
pub fn main() -> eyre::Result<()> {
    // Install color_eyre for better error reports
    color_eyre::install()?;
    let cancellation_token = CtrlCHandler::default().install()?;

    #[cfg(windows)]
    {
        // Enable ANSI support on Windows
        // This fails in a pipe scenario, so we ignore the error
        let _ = windows_startup::enable_ansi_support();

        // Warn if UTF-8 is not enabled on Windows
        #[cfg(windows)]
        windows_startup::warn_if_utf8_not_enabled();
    };

    // Parse command line arguments using figue
    // unwrap() is figue's intended CLI entry behavior:
    // it exits with proper codes for --help/--version/completions/parse-errors.
    let version = version();

    let cli: Cli = figue::Driver::new(
        figue::builder::<Cli>()
            .expect("schema should be valid")
            .cli(move |cli| cli.args_os(std::env::args_os().skip(1)).strict())
            .help(move |help| {
                help.version(version)
                    .include_implementation_source_file(true)
                    .include_implementation_github_url("TeamDman/Teamy-Slug", env!("GIT_REVISION"))
            })
            .build(),
    )
    .run()
    .unwrap();

    let _stop_after_duration_thread = cli
        .global_args
        .stop_after
        .start_stop_after_duration_thread(cancellation_token.clone())?;

    // Initialize logging
    logging_init::init_logging(&cli.global_args, cancellation_token.clone())?;

    // Invoke whatever command was requested and render its output once at the top level
    let requested_output_format = cli.global_args.output_format;
    let output = cli.invoke(cancellation_token.clone())?;
    cancellation_token.bail_if_cancelled()?;
    output.emit(requested_output_format)?;
    cancellation_token.bail_if_cancelled()?;
    Ok(())
}
