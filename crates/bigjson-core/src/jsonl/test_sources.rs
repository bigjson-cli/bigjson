//! Sources that watch, stop or fail the reads of a test.

use std::sync::{Arc, Mutex};

use crate::cancel::Cancel;
use crate::error::Error;
use crate::source::ReadAt;

/// A gibibyte of the letter `a`, made up while it is read. After `cancel_after`
/// reads it sets `cancel`.
pub(super) struct Endless {
    pub cancel: Cancel,
    pub reads: Mutex<u32>,
    pub cancel_after: u32,
}

impl ReadAt for Endless {
    fn size(&self) -> u64 {
        crate::limits::GIB
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let left = self.size().saturating_sub(offset);
        let count = usize::try_from(left).map_or(buffer.len(), |left| left.min(buffer.len()));
        buffer[..count].fill(b'a');
        let mut reads = self.reads.lock().expect("no test thread panicked");
        *reads += 1;
        if *reads == self.cancel_after {
            self.cancel.cancel();
        }
        Ok(count)
    }
}

/// Bytes in memory, with a function that is called before each read.
pub(super) struct Watched<F> {
    pub bytes: Vec<u8>,
    pub before: F,
}

impl<F: Fn(u64, usize) -> Result<(), Error> + Send + Sync> Watched<F> {
    /// `before` gets the offset and the length of the read.
    pub fn new(bytes: Vec<u8>, before: F) -> Arc<Self> {
        Arc::new(Self { bytes, before })
    }
}

impl<F: Fn(u64, usize) -> Result<(), Error> + Send + Sync> ReadAt for Watched<F> {
    fn size(&self) -> u64 {
        self.bytes.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        (self.before)(offset, buffer.len())?;
        self.bytes.read_at(offset, buffer)
    }
}
