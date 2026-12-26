//! `cargo xtask fuzz`: runs the fuzz targets. Package f of phase 5 writes it.

use std::process::ExitCode;

/// Options of `cargo xtask fuzz`.
#[derive(clap::Args)]
pub struct Args {}

/// Runs the command and returns its exit code.
pub fn run(_args: Args) -> ExitCode {
    eprintln!("Not built yet");
    ExitCode::FAILURE
}
