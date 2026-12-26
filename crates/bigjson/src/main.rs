//! The `bigjson` program.

use std::env;
use std::ffi::OsString;
use std::process::ExitCode;

use bigjson::cli::Command;
use bigjson::server;

/// The allocator of musl has one lock for all threads. A pass with patterns takes twice
/// as long with it (docs/measurements/).
#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Freed memory goes back to the system at once. Otherwise it stays for seconds, and for
/// longer when nothing runs: 200 open files then hold three times as much.
#[cfg(target_env = "musl")]
fn keep_no_freed_memory() {
    mimalloc::option_set(mimalloc::sys::mi_option_purge_delay, 0);
}

fn main() -> ExitCode {
    #[cfg(target_env = "musl")]
    keep_no_freed_memory();
    let words: Vec<OsString> = env::args_os().collect();
    match Command::try_from_words(words.clone()) {
        Ok(Command::Serve(options)) => server::run(options),
        Ok(Command::Export(options)) => bigjson::run_export(options),
        Err(error) => bigjson::refuse_words(&error, &words),
    }
}
