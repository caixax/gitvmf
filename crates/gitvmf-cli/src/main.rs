//! The `gitvmf` command line tool.

use anyhow::Result;
use clap::Parser;
use tracing_subscriber::EnvFilter;

/// Version control for Source engine map projects made with Hammer.
#[derive(Debug, Parser)]
#[command(name = "gitvmf", bin_name = "gitvmf", version)]
struct Cli {
    /// Print detailed diagnostic output.
    #[arg(short, long, global = true)]
    verbose: bool,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    init_tracing(cli.verbose);
    tracing::debug!(version = env!("CARGO_PKG_VERSION"), "starting gitvmf");

    println!("gitvmf is in early development and has no commands yet.");
    Ok(())
}

/// Sends diagnostics to stderr so they never mix with command output.
///
/// Only warnings are shown by default and `--verbose` enables debug output.
/// The `GITVMF_LOG` environment variable, using `tracing` filter syntax,
/// overrides both.
fn init_tracing(verbose: bool) {
    let default_level = if verbose { "debug" } else { "warn" };
    let filter =
        EnvFilter::try_from_env("GITVMF_LOG").unwrap_or_else(|_| EnvFilter::new(default_level));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .init();
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
