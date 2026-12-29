//! `cargo xtask npm`: assembles the npm packages from built binaries.
//!
//! It writes one folder for each package, ready for `npm pack`:
//! `<out>/bigjson/` with the launcher, and `<out>/<platform>/` with one binary.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod assemble;
mod names;
mod platform;

use platform::Platform;

/// Options of `cargo xtask npm`.
#[derive(clap::Args)]
pub struct Args {
    /// The folder with `<platform>/bigjson` (`bigjson.exe` for Windows) and
    /// `<platform>/THIRD-PARTY.txt`
    #[arg(long, value_name = "DIR")]
    binaries: PathBuf,
    /// The folder in which the package folders are written
    #[arg(long, value_name = "DIR")]
    out: PathBuf,
    /// Write the package of one platform only, beside the main package
    #[arg(long, value_name = "PLATFORM")]
    only: Option<Platform>,
    /// Another names file, for tests. The names are those of `npm/names.json`
    #[arg(long, value_name = "FILE", hide = true)]
    names: Option<PathBuf>,
}

/// Runs the command and returns its exit code.
pub fn run(args: Args) -> ExitCode {
    match assemble::assemble(&args) {
        Ok(written) => {
            for folder in written {
                println!("{}", folder.display());
            }
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// The root of the repository.
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lies in the root of the repository")
}
