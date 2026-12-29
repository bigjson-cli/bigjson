//! Outputs of records in the order of the file, which several threads make at once: into
//! a file, into a stream, and the first of them as a text (design spec, section 11a).
//!
//! The threads take the chunks of the container in the order of the file and make their
//! outputs ([`work`]). The thread that called writes: the bytes of the first chunk that
//! is not finished go out as they come, and those of the others wait for their turn
//! ([`desk`]).
//!
//! How a record looks with the pending changes is asked in [`now`]. A new record belongs to
//! the chunk of the record that it follows.

mod desk;
pub(super) mod now;
mod preview;
#[cfg(test)]
mod tests;
mod work;

use std::fs::File;
use std::io::Write;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;

use self::desk::{Desk, Next};
use self::now::Changed;
use self::work::Work;
use super::sink::{Sink, Stream};
use super::{Exported, Matching, Output, Told, into_file, records};
use crate::cancel::Cancel;
use crate::cond::STACK_BYTES;
use crate::container::{Container, LongRecords};
use crate::error::Error;
use crate::kind::FileKind;
use crate::overlay::{Laid, Untouched};
use crate::pass::{Candidate, Filtered, RecordTest, read_record};
use crate::rows::RowsInOrder;
use crate::scan::validate_within;
use crate::source::ReadAt;
use crate::span::Span;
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

    /// Makes the beginning of a record that is not read as a whole for its size. Only a
    /// preview asks for it, which shows at most `most` bytes. `text` is where the text of
    /// the record lies in `bytes`. Without a way of its own it is [`make`](Self::make),
    /// which gets no text.
    ///
    /// # Errors
    ///
    /// Those of [`make`](Self::make), and why the record cannot be read.
    fn make_beginning(
        &self,
        record: &Candidate<'_>,
        (_bytes, _text): (&dyn ReadAt, Span),
        _most: u64,
        out: &mut Vec<u8>,
        cancel: &Cancel,
    ) -> Result<Made, Error> {
        self.make(record, out, cancel)
    }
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
/// without a query, also of a record that is too large to be read as a whole.
/// [`export_made`] gives it no text of such a one, so that is [`Made::Failed`] there.
pub struct AsIs(pub FileKind);

impl Maker for AsIs {
    fn needs_number(&self) -> bool {
        false
    }

    fn make(
        &self,
        record: &Candidate<'_>,
        out: &mut Vec<u8>,
        cancel: &Cancel,
    ) -> Result<Made, Error> {
        let Some(text) = record.text else {
            return Ok(Made::Failed);
        };
        match self.0 {
            FileKind::Jsonl => {
                let start = out.len();
                out.extend_from_slice(text);
                records::on_one_line(&mut out[start..]);
                out.push(b'\n');
            }
            FileKind::Json => {
                if validate_within(text, Some(cancel))
                    .ok_or(Error::Cancelled)?
                    .is_err()
                {
                    return Ok(Made::Broken);
                }
                out.extend_from_slice(b",\n");
                out.extend_from_slice(text);
            }
        }
        Ok(Made::Outputs(1))
    }

    fn make_beginning(
        &self,
        _record: &Candidate<'_>,
        (bytes, text): (&dyn ReadAt, Span),
        most: u64,
        out: &mut Vec<u8>,
        cancel: &Cancel,
    ) -> Result<Made, Error> {
        if self.0 == FileKind::Json {
            // An array leaves out a broken one, and its fault can lie at its end.
            if !records::is_valid(bytes, text, cancel)? {
                return Ok(Made::Broken);
            }
            out.extend_from_slice(b",\n");
        }
        // More than is shown, so that it is seen to be cut.
        let end = text
            .end
            .min(text.start.saturating_add(most).saturating_add(1));
        let mut beginning = Vec::new();
        read_record(bytes, Span::new(text.start, end), &mut beginning, cancel)?;
        if self.0 == FileKind::Jsonl {
            records::on_one_line(&mut beginning);
            beginning.push(b'\n');
        }
        out.append(&mut beginning);
        Ok(Made::Outputs(1))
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
    /// The caller runs its index beside the export. When that fails, it sets the signal of
    /// the export, which can wait for a chunk that never comes. The export then says that it was
    /// cancelled, and not why the index has failed. Only a pass in [`Choice::Matching`]
    /// that was told to forget the container ends it by itself.
    pub container: &'a Arc<dyn Container>,
    /// The pending changes. A record that is marked deleted is left out, and those that are
    /// not in the file are made at their places. When the choice knows a pass, it is one of
    /// these changes.
    pub laid: &'a Arc<dyn Laid>,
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
    /// choice could not test for their size, and those with more changes than can be looked
    /// at.
    pub failed: u64,
    /// The number of the first one of these that is in the file. A new record has none.
    pub first_failed: Option<u64>,
}

/// Makes and writes all outputs, in the order of the file.
///
/// It takes the records that begin before the end that the container has when it is
/// called. The last line of a file is a record also without a line end, as everywhere:
/// when a log grows meanwhile, that line is written as the file has it at one moment, and
/// not as it may be completed later.
///
/// The signal is not seen while a write to a file or a stream blocks. It ends the export
/// when that write returns.
///
/// # Errors
///
/// As [`export`](super::export); those of the choice and of the maker; [`Error::Fault`]
/// when one of them panics. When the pass in [`Choice::Matching`] has failed and the
/// container has no more chunks to give, its error.
pub fn export_made(work: Ordered<'_>, to: To<'_>, cancel: &Cancel) -> Result<Counted, Error> {
    made_through(|file| file, work, to, cancel)
}

/// [`export_made`] with a disk that a test can choose.
pub(super) fn made_through<O: Output>(
    disk: impl FnOnce(File) -> O,
    work: Ordered<'_>,
    to: To<'_>,
    cancel: &Cancel,
) -> Result<Counted, Error> {
    let Ordered {
        container,
        laid,
        choice,
        maker,
        frame,
        threads,
        progress,
        before_finish,
    } = work;
    let extent = container.extent().span;
    let changed = Changed::of(&**laid, cancel)?;
    let desk = Desk::new(threads.get(), cancel);
    let filter_needs_number = match choice {
        Choice::Every => false,
        Choice::Matching { test, .. } => test.needs_number(),
    };
    let work = Work {
        container: &**container,
        choice,
        maker,
        needs_number: maker.needs_number() || filter_needs_number,
        end: extent.end,
        desk: &desk,
        alone: &Mutex::new(()),
        long: &LongRecords::default(),
        is_one_thread: threads.get() == 1,
    };
    match to {
        To::File { path, overwrite } => into_file(
            |file| {
                let sink = Sink::new(disk(file), path);
                run(
                    (&work, changed.as_ref()),
                    threads,
                    frame,
                    extent,
                    progress,
                    sink,
                    cancel,
                )
            },
            path,
            overwrite,
            before_finish,
            cancel,
        ),
        To::Stream(stream) => {
            let sink = Sink::new(Stream(stream), Stream::name());
            let done = run(
                (&work, changed.as_ref()),
                threads,
                frame,
                extent,
                progress,
                sink,
                cancel,
            );
            done.map(|(done, _)| done)
        }
    }
}

/// Runs the threads and writes what they make. When it returns, also with a panic, all
/// of them have ended. Also gives the size of what was written.
fn run<W: Output>(
    (work, changed): (&Work<'_>, Option<&Changed<'_>>),
    threads: NonZeroUsize,
    frame: &Frame,
    extent: Span,
    progress: &mut dyn FnMut(f64),
    mut sink: Sink<'_, W>,
    cancel: &Cancel,
) -> Result<(Counted, u64), Error> {
    let mut told = Told::new(extent, progress);
    let done = thread::scope(|scope| {
        // The scope waits for the threads, so they must hear of the end before.
        let _end = EndsThreads(work.desk);
        let threads = (0..threads.get()).filter(|_| {
            let thread = thread::Builder::new().stack_size(STACK_BYTES);
            thread
                .spawn_scoped(scope, || work.run_over(changed))
                .is_ok()
        });
        // The system may give fewer threads, and the export needs one.
        if threads.count() == 0 {
            return Err(Error::Fault);
        }
        write(work.desk, frame, &mut told, &mut sink)
    })?;
    let size = sink.finish(cancel)?;
    told.all();
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    Ok((done, size))
}

struct EndsThreads<'a>(&'a Desk<'a>);

impl Drop for EndsThreads<'_> {
    fn drop(&mut self) {
        self.0.end();
    }
}

/// Writes the outputs of all chunks, one chunk after the other.
fn write<W: Output>(
    desk: &Desk<'_>,
    frame: &Frame,
    told: &mut Told<'_>,
    sink: &mut Sink<'_, W>,
) -> Result<Counted, Error> {
    let mut counted = Counted {
        outputs: 0,
        skipped: 0,
        failed: 0,
        first_failed: None,
    };
    // The records of all chunks that are written.
    let mut records = 0;
    let mut has_begun = false;
    loop {
        let next = match desk.next()? {
            Some(next) => next,
            None => {
                // Who reads a stream need not wait for the next outputs, too.
                sink.hand_on()?;
                desk.wait_for_next()?
            }
        };
        match next {
            Next::Write(piece) => {
                let mut bytes = &piece.bytes[..];
                if !has_begun {
                    has_begun = true;
                    sink.write(&frame.head)?;
                    // A maker that does not begin with it has another frame.
                    bytes = bytes.strip_prefix(frame.lead).ok_or(Error::Fault)?;
                }
                sink.write(bytes)?;
                told.at(piece.reached);
            }
            Next::Chunk(done) => {
                counted.outputs += done.outputs;
                counted.skipped += done.skipped;
                counted.failed += done.failed;
                if let Some(position) = done.first_failed {
                    let number = records + u64::from(position) + 1;
                    counted.first_failed.get_or_insert(number);
                }
                records += u64::from(done.records);
                told.at(done.reached);
            }
            Next::End => break,
        }
    }
    sink.write(if has_begun { frame.tail } else { &frame.empty })?;
    Ok(counted)
}

/// [`export`](super::export), also to a stream. The bytes are the same. `progress` as in
/// [`Ordered`]. Whoever wants to refuse at the end does it in `matches`, when no record is
/// left.
///
/// # Errors
///
/// As [`export`](super::export).
pub fn export_to(
    container: &dyn Container,
    matches: &mut dyn Matching,
    format: FileKind,
    to: To<'_>,
    progress: &mut dyn FnMut(f64),
    cancel: &Cancel,
) -> Result<Exported, Error> {
    to_through(
        |file| file,
        container,
        matches,
        format,
        to,
        progress,
        cancel,
    )
}

/// [`export_to`] with a disk that a test can choose.
pub(super) fn to_through<O: Output>(
    disk: impl FnOnce(File) -> O,
    container: &dyn Container,
    matches: &mut dyn Matching,
    format: FileKind,
    to: To<'_>,
    progress: &mut dyn FnMut(f64),
    cancel: &Cancel,
) -> Result<Exported, Error> {
    let mut told = Told::new(container.extent().span, progress);
    match to {
        To::File { path, overwrite } => into_file(
            |file| {
                let sink = Sink::new(disk(file), path);
                records::write(container, matches, format, sink, &mut told, cancel)
            },
            path,
            overwrite,
            &mut || Ok(()),
            cancel,
        ),
        To::Stream(stream) => {
            let sink = Sink::new(Stream(stream), Stream::name());
            let done = records::write(container, matches, format, sink, &mut told, cancel);
            done.map(|(done, _)| done)
        }
    }
}

/// [`export_to`] with the records as they look now. The bytes of a record that is not touched
/// are the same. A row that is marked deleted or only kept is left out.
///
/// `rows` says of each record whether it has changes: one without a
/// [`mark`](crate::rows::Row::mark) is written as it is in the file.
///
/// # Errors
///
/// As [`export`](super::export). [`Error::TooLarge`] when a record holds more than
/// [`CURRENT_SPLICES_MAX`](crate::limits::CURRENT_SPLICES_MAX) changes.
pub fn export_rows(
    container: &dyn Container,
    laid: &dyn Laid,
    rows: &mut dyn RowsInOrder,
    format: FileKind,
    to: To<'_>,
    progress: &mut dyn FnMut(f64),
    cancel: &Cancel,
) -> Result<Exported, Error> {
    let mut told = Told::new(container.extent().span, progress);
    let from = (container, laid);
    match to {
        To::File { path, overwrite } => into_file(
            |file| {
                let sink = Sink::new(file, path);
                records::write_rows(from, rows, format, sink, &mut told, cancel)
            },
            path,
            overwrite,
            &mut || Ok(()),
            cancel,
        ),
        To::Stream(stream) => {
            let sink = Sink::new(Stream(stream), Stream::name());
            let done = records::write_rows(from, rows, format, sink, &mut told, cancel);
            done.map(|(done, _)| done)
        }
    }
}

/// [`first_outputs`] with the records as they look now, and `rows` as in [`export_rows`]. A
/// record with too many changes is one that is too large.
///
/// # Errors
///
/// As [`first_outputs`].
pub fn first_of_rows(
    container: &dyn Container,
    laid: &dyn Laid,
    rows: &mut dyn RowsInOrder,
    maker: &dyn Maker,
    frame: &Frame,
    most: First,
    cancel: &Cancel,
) -> Result<Preview, Error> {
    preview::first_of_rows((container, laid), rows, maker, frame, most, cancel)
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
    /// The head of the frame and the outputs. One that was cut ends with `…`, which is
    /// inside the limit. When there is no output and `is_all`, it is the whole file.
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
    container: &dyn Container,
    matches: &mut dyn Matching,
    maker: &dyn Maker,
    frame: &Frame,
    most: First,
    cancel: &Cancel,
) -> Result<Preview, Error> {
    let mut rows = preview::OfFile(matches);
    first_of_rows(container, &Untouched, &mut rows, maker, frame, most, cancel)
}
