//! `cargo xtask large`: works through a file of 10 GB and checks answers and memory. Package b of phase 5 writes it.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufWriter, Write as _};
use std::path::Path;
use std::process::ExitCode;

use crate::drive::Failed;
use crate::generate;
use crate::measure::page::failed;

/// Options of `cargo xtask large`.
#[derive(clap::Args)]
pub struct Args {}

/// Runs the command and returns its exit code.
pub fn run(_args: Args) -> ExitCode {
    eprintln!("Not built yet");
    ExitCode::FAILURE
}

/// Writes records of these lengths in turns until the file has `bytes`, and gives their
/// number. Each is an event with a list of events in it: a long record has many values.
pub fn write_long(path: &Path, lengths: &[u64], bytes: u64) -> Result<u64, Failed> {
    let why = "the long records cannot be written";
    let mut out = BufWriter::with_capacity(1 << 20, File::create(path).map_err(failed(why))?);
    let (mut records, mut written, mut event) = (0, 0, 0);
    let mut line = String::new();
    for &length in lengths.iter().cycle() {
        if written >= bytes {
            break;
        }
        line.clear();
        let _ = write!(line, r#"{{"id":"{records}","level":"error","events":["#);
        let mut has_one = false;
        while !has_one || (line.len() as u64) < length {
            let before = line.len();
            if has_one {
                line.push(',');
            }
            if generate::push_event(0, event, &mut line) {
                has_one = true;
            } else {
                line.truncate(before);
            }
            event += 1;
        }
        line.push_str("]}\n");
        out.write_all(line.as_bytes()).map_err(failed(why))?;
        written += line.len() as u64;
        records += 1;
    }
    out.flush().map_err(failed(why))?;
    Ok(records)
}
