//! The `bigjson` program.

use std::process::ExitCode;

use bigjson::cli::Options;
use bigjson::server;
use clap::Parser;

fn main() -> ExitCode {
    server::run(Options::parse())
}
