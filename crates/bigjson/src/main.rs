//! The `bigjson` program.

use std::env;
use std::ffi::OsString;
use std::process::ExitCode;

use bigjson::cli::Command;
use bigjson::server;

fn main() -> ExitCode {
    let words: Vec<OsString> = env::args_os().collect();
    match Command::try_from_words(words.clone()) {
        Ok(Command::Serve(options)) => server::run(options),
        Ok(Command::Export(options)) => bigjson::run_export(options),
        Err(error) => bigjson::refuse_words(&error, &words),
    }
}
