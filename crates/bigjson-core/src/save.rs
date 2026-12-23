//! Writes files: export of the matching records, Save and Save as (design spec,
//! section 11). The export is written in phase 2, package 2f, the rest in
//! phase 3, package 3b.

use std::path::Path;

use crate::cancel::Cancel;
use crate::container::{Container, Record};
use crate::error::Error;
use crate::kind::FileKind;

/// Where an export gets its records from.
pub trait Matching {
    /// The next records in file order, at least one. `None` after the last.
    /// It may wait for them.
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
/// **Not written yet:** it writes nothing and always answers [`Error::Fault`].
/// Its body comes with package 2f, together with the errors `Exists`, `NoSpace`
/// and `Write`.
///
/// # Errors
///
/// `Exists` when `target` exists and `overwrite` is false, found before anything
/// is written and again at the end; `NoSpace`, `Write`, [`Error::Cancelled`],
/// [`Error::Changed`], [`Error::Read`], and those of `matches`.
pub fn export(
    container: &dyn Container,
    matches: &mut dyn Matching,
    format: FileKind,
    target: &Path,
    overwrite: bool,
    cancel: &Cancel,
) -> Result<Exported, Error> {
    let _ = (container, matches, format, target, overwrite, cancel);
    Err(Error::Fault)
}
