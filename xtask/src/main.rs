//! Developer commands, run as `cargo xtask <command>`.

use std::process::ExitCode;

use clap::{Parser, Subcommand};

// `gen` is a reserved word in edition 2024, so the module has the long name.
mod generate;
mod npm;
mod table;

#[derive(Parser)]
#[command(name = "xtask", about = "Developer commands for bigjson")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write a synthetic test file.
    Gen(generate::Args),
    /// Assemble the npm packages.
    Npm(npm::Args),
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Gen(args) => generate::run(args),
        Command::Npm(args) => npm::run(args),
    }
}
