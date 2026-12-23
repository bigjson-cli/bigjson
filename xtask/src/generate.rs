//! `cargo xtask gen`: writes synthetic test files. Written in phase 0, package 0d.

use std::process::ExitCode;

// The command uses these from Task 3 on.
#[allow(dead_code)]
mod json;
#[allow(dead_code)]
mod random;
#[allow(dead_code)]
mod time;

/// Options of `cargo xtask gen`.
#[derive(clap::Args)]
pub struct Args {}

/// Runs the command and returns its exit code.
pub fn run(_args: Args) -> ExitCode {
    eprintln!("cargo xtask gen is not written yet (phase 0, package 0d)");
    ExitCode::from(2)
}
