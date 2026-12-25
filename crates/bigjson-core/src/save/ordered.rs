//! Outputs of records in the order of the file, which several threads make at once: into
//! a file, into a stream, and the first of them as a text (design spec, section 11a).
//!
//! Only the types are there so far: nothing here exports yet.

use std::io::Write;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;

use super::{Exported, Matching};
use crate::cancel::Cancel;
use crate::container::Container;
use crate::error::Error;
use crate::kind::FileKind;
use crate::pass::{Candidate, Filtered, RecordTest};
use crate::table::Frame;

/// Makes the bytes of an export from its records, on several threads at once.
pub trait Maker: Send + Sync {
    /// Whether it must know the number of a record.
    fn needs_number(&self) -> bool;

    /// Appends the outputs of one record to `out`. When the answer is not
    /// [`Made::Outputs`], `out` is as before.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] soon after `cancel` is set. Any other error ends the export.
    fn make(
        &self,
        record: &Candidate<'_>,
        out: &mut Vec<u8>,
        cancel: &Cancel,
    ) -> Result<Made, Error>;
}

/// What became of a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    /// So many outputs.
    Outputs(u64),
    /// It is broken, and left out.
    Broken,
    /// It is too large, or its work was. It is left out.
    Failed,
}

/// Writes records as [`export`](super::export) does. For the preview of an export
/// without a query.
pub struct AsIs(pub FileKind);

impl Maker for AsIs {
    fn needs_number(&self) -> bool {
        false
    }

    fn make(
        &self,
        _record: &Candidate<'_>,
        _out: &mut Vec<u8>,
        _cancel: &Cancel,
    ) -> Result<Made, Error> {
        Err(Error::Fault)
    }
}

/// Which records an export takes.
#[derive(Clone, Copy)]
pub enum Choice<'a> {
    /// All of them.
    Every,
    /// Those that match. A chunk that `known` has tested is not tested again.
    Matching {
        /// The same test as that of `known`.
        test: &'a dyn RecordTest,
        /// A pass that runs, was stopped or is done.
        known: Option<&'a Filtered>,
    },
}

/// Where an export goes.
pub enum To<'a> {
    /// As [`export`](super::export) does it.
    File {
        /// The new file.
        path: &'a Path,
        /// Whether it may take the place of another one.
        overwrite: bool,
    },
    /// Written as it comes, and flushed at the end. [`Error::Write`] then has the path
    /// `standard output` and the reason of the stream, such as `BrokenPipe`.
    Stream(&'a mut dyn Write),
}

/// What an export with a maker works with.
pub struct Ordered<'a> {
    /// The caller runs its index beside the export.
    pub container: &'a Arc<dyn Container>,
    /// Which of its records.
    pub choice: Choice<'a>,
    /// What makes the outputs.
    pub maker: &'a dyn Maker,
    /// What stands around them.
    pub frame: &'a Frame,
    /// Threads that make outputs, each with the stack of
    /// [`STACK_BYTES`](crate::cond::STACK_BYTES).
    pub threads: NonZeroUsize,
    /// Told the part of the bytes that is written, from 0 to 1, now and then, on the
    /// thread that called.
    pub progress: &'a mut dyn FnMut(f64),
    /// Called once on that thread when all bytes are in the new file, and before it takes
    /// its name: the last moment to refuse. An error ends the export without a file. Not
    /// called for a stream.
    pub before_finish: &'a mut dyn FnMut() -> Result<(), Error>,
}

/// What an export with a maker has done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counted {
    /// Outputs that were written.
    pub outputs: u64,
    /// Broken records that were left out.
    pub skipped: u64,
    /// Records that were left out for their size or their work. Also those that the
    /// choice could not test for their size.
    pub failed: u64,
    /// The number of the first one of these.
    pub first_failed: Option<u64>,
}

/// Makes and writes all outputs, in the order of the file.
///
/// # Errors
///
/// As [`export`](super::export); those of the choice and of the maker; [`Error::Fault`]
/// when one of them panics.
pub fn export_made(_work: Ordered<'_>, _to: To<'_>, _cancel: &Cancel) -> Result<Counted, Error> {
    Err(Error::Fault)
}

/// [`export`](super::export), also to a stream. The bytes are the same. `progress` as in
/// [`Ordered`]. Whoever wants to refuse at the end does it in `matches`, when no record is
/// left.
///
/// # Errors
///
/// As [`export`](super::export).
pub fn export_to(
    _container: &dyn Container,
    _matches: &mut dyn Matching,
    _format: FileKind,
    _to: To<'_>,
    _progress: &mut dyn FnMut(f64),
    _cancel: &Cancel,
) -> Result<Exported, Error> {
    Err(Error::Fault)
}

/// How much a preview looks at, and how much it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct First {
    /// The most records that it looks at.
    pub records: u64,
    /// The most outputs that it shows.
    pub outputs: u64,
    /// The most bytes of its text.
    pub bytes: u64,
}

/// The beginning of an export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    /// The head of the frame and the outputs. One that was cut ends with `…`.
    pub text: String,
    /// The outputs in `text`.
    pub outputs: u64,
    /// The records that were looked at.
    pub looked: u64,
    /// Broken records among them that were left out.
    pub skipped: u64,
    /// Records among them that were left out for their size or their work.
    pub failed: u64,
    /// `matches` had no more records. A caller whose `matches` ends early, because the
    /// time is up, knows that itself.
    pub is_all: bool,
}

/// Makes the first outputs, on the thread that calls. It asks `matches` for no more
/// records than it needs. When the maker needs numbers, `matches` gives only records
/// whose number is known.
///
/// # Errors
///
/// Those of `matches` and of the maker, and why a record cannot be read.
pub fn first_outputs(
    _container: &dyn Container,
    _matches: &mut dyn Matching,
    _maker: &dyn Maker,
    _frame: &Frame,
    _most: First,
    _cancel: &Cancel,
) -> Result<Preview, Error> {
    Err(Error::Fault)
}
