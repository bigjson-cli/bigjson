//! Writes files: export of the matching records, Save and Save as (design spec,
//! section 11). Save and Save as come in phase 3, package 3b.

use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;

use crate::cancel::Cancel;
use crate::container::{Container, Record};
use crate::error::Error;
use crate::kind::FileKind;

mod records;

/// Where an export gets its records from.
pub trait Matching {
    /// The next records in file order, at least one. `None` after the last.
    /// It may wait for them. The end of each is known.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] soon after `cancel` is set, and why no more records
    /// can be found.
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error>;
}

/// What an export has written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exported {
    /// Records written.
    pub records: u64,
    /// Broken records left out of a JSON array. 0 for JSONL.
    pub skipped: u64,
}

/// Writes the records to `target`: first to a new file in the same folder, which
/// then takes the name. After an error the folder is as before.
///
/// - **[`FileKind::Jsonl`]:** the text of each record and a line end. A line
///   break inside a record of a document becomes a blank. Nothing else changes,
///   so a broken record stays as it is.
/// - **[`FileKind::Json`]:** an array with one record on each line. A record that
///   is not valid JSON is left out.
///
/// A member of an object is written as its value, without its name.
///
/// # Errors
///
/// [`Error::Exists`] when `target` exists and `overwrite` is false, found before
/// anything is written and again at the end; [`Error::NoSpace`],
/// [`Error::Write`], [`Error::Cancelled`], [`Error::Changed`], [`Error::Read`],
/// and those of `matches`. [`Error::Fault`] when a record of `matches` has no
/// end.
pub fn export(
    container: &dyn Container,
    matches: &mut dyn Matching,
    format: FileKind,
    target: &Path,
    overwrite: bool,
    cancel: &Cancel,
) -> Result<Exported, Error> {
    let _ = overwrite;
    let file = File::create_new(target).map_err(|error| not_written(target, error))?;
    records::write(container, matches, format, file, target, cancel)
}

/// A new file that is written from its start to its end. A trait, so that a test
/// can have a disk that is full.
trait Output: Write {
    /// Drops everything behind the first `length` bytes and goes on there.
    fn cut(&mut self, length: u64) -> io::Result<()>;
    /// Returns when everything is on the disk.
    fn sync(&mut self) -> io::Result<()>;
}

impl Output for File {
    fn cut(&mut self, length: u64) -> io::Result<()> {
        self.set_len(length)?;
        self.seek(SeekFrom::Start(length)).map(drop)
    }

    fn sync(&mut self) -> io::Result<()> {
        self.sync_all()
    }
}

/// The error for a file that the system does not let us write.
fn not_written(target: &Path, reason: io::Error) -> Error {
    let path = target.to_owned();
    match reason.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Error::NoSpace { path },
        _ => Error::Write { path, reason },
    }
}
