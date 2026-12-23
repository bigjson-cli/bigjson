//! Sources that watch or stop the reads of a test.

use std::sync::Mutex;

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
