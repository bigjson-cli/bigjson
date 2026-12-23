//! `cargo xtask npm`: assembles the npm packages. Written in phase 1, package 1h.

use std::process::ExitCode;

/// Options of `cargo xtask npm`.
#[derive(clap::Args)]
pub struct Args {}

/// Runs the command and returns its exit code.
pub fn run(_args: Args) -> ExitCode {
    eprintln!("cargo xtask npm is not written yet (phase 1, package 1h)");
    ExitCode::from(2)
}
