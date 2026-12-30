//! Developer commands, run as `cargo xtask <command>`.

use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod drive;
mod fuzz;
// `gen` is a reserved word in edition 2024, so the module has the long name.
mod generate;
mod guide;
mod large;
mod measure;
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
    /// Try the examples, the options and the links of the user guide.
    Guide(guide::Args),
    /// Assemble the npm packages.
    Npm(npm::Args),
    /// Measure the targets of the design spec, section 18.
    Measure(measure::Args),
    /// Work through a file of 10 GB and check answers and memory.
    Large(large::Args),
    /// Run the fuzz targets, each for some minutes.
    Fuzz(fuzz::Args),
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Gen(args) => generate::run(args),
        Command::Guide(args) => guide::run(args),
        Command::Npm(args) => npm::run(args),
        Command::Measure(args) => measure::run(args),
        Command::Large(args) => large::run(args),
        Command::Fuzz(args) => fuzz::run(args),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_commands_are_registered() {
        Cli::command().debug_assert();
        let command = |name| Cli::try_parse_from(["xtask", name]).map(|cli| cli.command);
        assert!(matches!(command("guide"), Ok(Command::Guide(_))));
        assert!(matches!(command("measure"), Ok(Command::Measure(_))));
        assert!(matches!(command("large"), Ok(Command::Large(_))));
        assert!(matches!(command("fuzz"), Ok(Command::Fuzz(_))));
    }
}
