//! The `bigjson` program.

use std::env;
use std::io::{self, Write};
use std::process::ExitCode;

use bigjson::cli::Command;
use bigjson::server;

fn main() -> ExitCode {
    match Command::try_from_words(env::args_os()) {
        Ok(Command::Serve(options)) => server::run(options),
        Ok(Command::Export(_)) => {
            let _ = writeln!(io::stderr(), "This version of bigjson cannot do this yet.");
            ExitCode::FAILURE
        }
        Err(error) => error.exit(),
    }
}
