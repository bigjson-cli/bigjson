//! `cargo xtask measure`: measures the targets of the design spec, section 18. Package b of phase 5 writes it.

use std::process::ExitCode;

/// Options of `cargo xtask measure`.
#[derive(clap::Args)]
pub struct Args {}

/// Runs the command and returns its exit code.
pub fn run(_args: Args) -> ExitCode {
    eprintln!("Not built yet");
    ExitCode::FAILURE
}
