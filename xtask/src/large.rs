//! `cargo xtask large`: works through a file of 10 GB and checks answers and memory. Package b of phase 5 writes it.

use std::process::ExitCode;

/// Options of `cargo xtask large`.
#[derive(clap::Args)]
pub struct Args {}

/// Runs the command and returns its exit code.
pub fn run(_args: Args) -> ExitCode {
    eprintln!("Not built yet");
    ExitCode::FAILURE
}
