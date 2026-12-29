//! Writes files: export of the matching records, Save and Save as (design spec,
//! section 11).

use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;

use crate::cancel::Cancel;
use crate::container::{Container, Record};
use crate::error::Error;
use crate::kind::FileKind;
use crate::span::Span;

mod ordered;
mod records;
mod replace;
mod sink;
mod target;

use target::Target;

pub use self::ordered::{
    AsIs, Choice, Counted, First, Made, Maker, Ordered, Preview, To, export_made, export_rows,
    export_to, first_of_rows, first_outputs,
};
pub use self::replace::{
    LastLook, NewContent, SaveHow, SaveStep, SaveWatch, Unwatched, Written, save, save_as,
};
pub(crate) use self::target::keep;
pub use self::target::{Left, delete_unfinished};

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
/// then takes the name. After an error the target is as before.
///
/// Before that it deletes what earlier writers of the same target have left beside it and
/// nobody writes any more, but not a file that a bigjson has open. An export that may not
/// write there deletes nothing.
///
/// - **[`FileKind::Jsonl`]:** the text of each record and a line end. A line
///   break inside a record of a document becomes a blank. Nothing else changes,
///   so a broken record stays as it is.
/// - **[`FileKind::Json`]:** an array with one record on each line. A record that
///   is not valid JSON is left out.
///
/// A member of an object is written as its value, without its name.
///
/// A link at `target` is not followed: with `overwrite` the new file takes its
/// place. A replaced file keeps its permission bits. Only a regular file, or a
/// link, is replaced.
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
    let to = To::File {
        path: target,
        overwrite,
    };
    export_to(container, matches, format, to, &mut |_| (), cancel)
}

/// Makes a new file at `path`. `write` fills it, closes it and gives its size, and after
/// that `before_finish` can still refuse it its name.
fn into_file<T>(
    write: impl FnOnce(File) -> Result<(T, u64), Error>,
    path: &Path,
    overwrite: bool,
    before_finish: &mut dyn FnMut() -> Result<(), Error>,
    cancel: &Cancel,
) -> Result<T, Error> {
    let target = Target::look_at(path, overwrite)?;
    // Before the new file is made: a leftover can have taken the last room on the disk.
    target::clear(path, target::System::default());
    let (file, temporary) = target.begin()?;
    // The file is closed when this returns, also after an error. Only then can
    // Windows delete it or give it another name.
    let (done, size) = write(file)?;
    let goes_on = || {
        if cancel.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    };
    goes_on()?;
    before_finish()?;
    goes_on()?;
    target.finish(temporary, size)?;
    Ok(done)
}

/// Tells how far an export is. What it tells goes up.
struct Told<'a> {
    start: u64,
    bytes: u64,
    last: f64,
    progress: &'a mut dyn FnMut(f64),
}

impl<'a> Told<'a> {
    /// For an export of the records in `span`.
    fn new(span: Span, progress: &'a mut dyn FnMut(f64)) -> Self {
        Self {
            start: span.start,
            bytes: span.len(),
            last: 0.0,
            progress,
        }
    }

    /// All records up to this offset are written.
    fn at(&mut self, offset: u64) {
        let bytes = offset.saturating_sub(self.start);
        if self.bytes > 0 {
            // File sizes are below 2^53, so this is exact.
            self.tell((bytes as f64 / self.bytes as f64).min(1.0));
        }
    }

    fn all(&mut self) {
        self.tell(1.0);
    }

    fn tell(&mut self, part: f64) {
        if part > self.last {
            self.last = part;
            (self.progress)(part);
        }
    }
}

/// A new file that is written from its start to its end, or a stream. A trait, so that a
/// test can have a disk that is full.
trait Output: Write {
    /// Whether what was written can be taken back. A stream cannot do that.
    fn can_cut(&self) -> bool {
        true
    }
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::num::NonZeroUsize;
    use std::sync::Arc;

    use super::*;
    use crate::jsonl::Lines;
    use crate::pass::Candidate;
    use crate::record::RecordNumber;
    use crate::table::Frame;

    /// A disk with room for `left` bytes.
    struct Full {
        file: File,
        left: usize,
        /// Whether the system says it only when the file is flushed.
        late: bool,
        says: io::ErrorKind,
    }

    impl Write for Full {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.late {
                return self.file.write(bytes);
            }
            let count = bytes.len().min(self.left);
            if count == 0 {
                return Err(self.says.into());
            }
            self.left -= count;
            self.file.write(&bytes[..count])
        }

        fn flush(&mut self) -> io::Result<()> {
            self.file.flush()
        }
    }

    impl Output for Full {
        fn cut(&mut self, length: u64) -> io::Result<()> {
            self.file.cut(length)
        }

        fn sync(&mut self) -> io::Result<()> {
            if self.late {
                return Err(self.says.into());
            }
            self.file.sync()
        }
    }

    struct Once(Option<Vec<Record>>);

    impl Matching for Once {
        fn next(&mut self, _cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
            Ok(self.0.take())
        }
    }

    struct Copies;

    impl Maker for Copies {
        fn needs_number(&self) -> bool {
            false
        }

        fn make(
            &self,
            record: &Candidate<'_>,
            out: &mut Vec<u8>,
            _cancel: &Cancel,
        ) -> Result<Made, Error> {
            out.extend(record.text.expect("it is small"));
            Ok(Made::Outputs(1))
        }
    }

    #[test]
    fn a_full_disk_leaves_nothing() {
        let text = vec![b'1'; 3 * 1024 * 1024];
        let size = text.len() as u64;
        let container: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(text), 0, None));
        let frame = Frame {
            head: Vec::new(),
            lead: b"",
            tail: b"",
            empty: Vec::new(),
        };
        let record = Record {
            start: 0,
            number: RecordNumber::Exact(1),
            key: None,
            text_start: 0,
            text_end: Some(size),
        };
        for says in [io::ErrorKind::StorageFull, io::ErrorKind::QuotaExceeded] {
            for (left, late) in [(0, false), (1_000_000, false), (0, true)] {
                for old in [None, Some("old")] {
                    let folder = tempfile::tempdir().expect("a temporary folder");
                    let target = folder.path().join("a.json");
                    if let Some(old) = old {
                        fs::write(&target, old).expect("a file");
                    }
                    let disk = |file| Full {
                        file,
                        left,
                        late,
                        says,
                    };
                    let to = || To::File {
                        path: &target,
                        overwrite: old.is_some(),
                    };
                    let exported = ordered::to_through(
                        disk,
                        &*container,
                        &mut Once(Some(vec![record])),
                        FileKind::Json,
                        to(),
                        &mut |_| (),
                        &Cancel::new(),
                    );
                    let made = Ordered {
                        container: &container,
                        laid: &crate::overlay::untouched(),
                        choice: Choice::Every,
                        maker: &Copies,
                        frame: &frame,
                        threads: NonZeroUsize::MIN,
                        progress: &mut |_| (),
                        before_finish: &mut || panic!("it is not written"),
                    };
                    let made = ordered::made_through(disk, made, to(), &Cancel::new());
                    for error in [exported.err(), made.err()] {
                        match error {
                            Some(Error::NoSpace { path }) => assert_eq!(path, target),
                            other => panic!("{other:?}"),
                        }
                    }
                    let files = fs::read_dir(folder.path()).expect("the folder").count();
                    assert_eq!(files, usize::from(old.is_some()));
                    assert_eq!(fs::read_to_string(&target).ok().as_deref(), old);
                }
            }
        }
    }
}
