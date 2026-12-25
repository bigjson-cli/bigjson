//! Where the bytes of an export go: a new file, or a stream that was given.

use std::io::{self, Write};
use std::path::Path;

use super::{Output, not_written};
use crate::cancel::Cancel;
use crate::error::Error;

const BUFFER_BYTES: usize = 256 * 1024;

/// What errors call a stream. It has no path.
const STREAM_NAME: &str = "standard output";

/// Collects small writes. Dropped, it writes nothing more: after an error a stream gets
/// no further byte.
pub(super) struct Sink<'a, W> {
    out: W,
    buffer: Vec<u8>,
    /// The bytes that were written, those in `buffer` included.
    length: u64,
    /// Only named in errors.
    target: &'a Path,
}

impl<'a, W: Output> Sink<'a, W> {
    /// `out` is empty.
    pub(super) fn new(out: W, target: &'a Path) -> Self {
        Self {
            out,
            buffer: Vec::with_capacity(BUFFER_BYTES),
            length: 0,
            target,
        }
    }

    pub(super) fn length(&self) -> u64 {
        self.length
    }

    pub(super) fn write(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.length += bytes.len() as u64;
        if self.buffer.len() + bytes.len() > BUFFER_BYTES {
            self.empty_buffer()?;
        }
        if bytes.len() >= BUFFER_BYTES {
            let written = self.out.write_all(bytes);
            return written.map_err(|error| self.failed(error));
        }
        self.buffer.extend_from_slice(bytes);
        Ok(())
    }

    /// Hands on what waits here, when somebody reads it as it comes.
    pub(super) fn hand_on(&mut self) -> Result<(), Error> {
        if self.out.can_cut() || self.buffer.is_empty() {
            return Ok(());
        }
        self.flush()
    }

    /// Whether what was written can be taken back.
    pub(super) fn can_cut(&self) -> bool {
        self.out.can_cut()
    }

    /// Drops everything behind the first `length` bytes.
    pub(super) fn back_to(&mut self, length: u64) -> Result<(), Error> {
        self.flush()?;
        self.length = length;
        self.out.cut(length).map_err(|error| self.failed(error))
    }

    /// Returns when all is where it belongs. Gives the size.
    pub(super) fn finish(mut self, cancel: &Cancel) -> Result<u64, Error> {
        self.flush()?;
        // To bring all of it to the disk can take long.
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        self.out.sync().map_err(|error| self.failed(error))?;
        Ok(self.length)
    }

    fn flush(&mut self) -> Result<(), Error> {
        self.empty_buffer()?;
        self.out.flush().map_err(|error| self.failed(error))
    }

    fn empty_buffer(&mut self) -> Result<(), Error> {
        let written = self.out.write_all(&self.buffer);
        self.buffer.clear();
        written.map_err(|error| self.failed(error))
    }

    fn failed(&self, reason: io::Error) -> Error {
        not_written(self.target, reason)
    }
}

/// A stream as an output. What it got is gone.
pub(super) struct Stream<'a>(pub(super) &'a mut dyn Write);

impl Stream<'_> {
    /// What errors call it.
    pub(super) fn name() -> &'static Path {
        Path::new(STREAM_NAME)
    }
}

impl Write for Stream<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl Output for Stream<'_> {
    fn can_cut(&self) -> bool {
        false
    }

    fn cut(&mut self, _length: u64) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn sync(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
