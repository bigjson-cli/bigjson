//! Reads a file block by block, and looks for newlines in it.

use crate::cancel::Cancel;
use crate::error::Error;
use crate::source::ReadAt;

/// Keeps the block that was read last, so that neighbouring lines are found in
/// one read. The cancel signal is asked before each read.
pub(super) struct Reader<'a> {
    bytes: &'a dyn ReadAt,
    block_bytes: u64,
    cancel: &'a Cancel,
    block: Vec<u8>,
    /// Offset of the first byte of `block`, a multiple of `block_bytes`.
    block_start: u64,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a dyn ReadAt, block_bytes: u64, cancel: &'a Cancel) -> Self {
        Self {
            bytes,
            block_bytes,
            cancel,
            block: Vec::new(),
            block_start: 0,
        }
    }

    /// The byte at `offset`, which is below the size.
    pub fn byte(&mut self, offset: u64) -> Result<u8, Error> {
        Ok(self.part(offset, offset + 1)?[0])
    }

    /// The first newline from `from` up to, but not including, `to`.
    pub fn first_newline(&mut self, mut from: u64, to: u64) -> Result<Option<u64>, Error> {
        while from < to {
            let part = self.part(from, to)?;
            if let Some(place) = memchr::memchr(b'\n', part) {
                return Ok(Some(from + place as u64));
            }
            from += part.len() as u64;
        }
        Ok(None)
    }

    /// The last newline from `from` up to, but not including, `to`.
    pub fn last_newline(&mut self, from: u64, mut to: u64) -> Result<Option<u64>, Error> {
        while from < to {
            let low = from.max(self.block_start_of(to - 1));
            if let Some(place) = memchr::memrchr(b'\n', self.part(low, to)?) {
                return Ok(Some(low + place as u64));
            }
            to = low;
        }
        Ok(None)
    }

    /// How many newlines there are from `from` up to, but not including, `to`.
    pub fn count_newlines(&mut self, mut from: u64, to: u64) -> Result<u64, Error> {
        let mut count = 0;
        while let Some(newline) = self.first_newline(from, to)? {
            count += 1;
            from = newline + 1;
        }
        Ok(count)
    }

    fn block_start_of(&self, offset: u64) -> u64 {
        offset - offset % self.block_bytes
    }

    /// The bytes from `from` on, up to `to` or to the end of the block that
    /// holds `from`. Never empty: `from` is below `to`, and `to` at most the
    /// size.
    fn part(&mut self, from: u64, to: u64) -> Result<&[u8], Error> {
        let start = self.block_start_of(from);
        if self.block.is_empty() || self.block_start != start {
            self.load(start)?;
        }
        let end = to.min(start + self.block.len() as u64);
        Ok(&self.block[in_memory(from - start)..in_memory(end - start)])
    }

    fn load(&mut self, start: u64) -> Result<(), Error> {
        let count = self.block_bytes.min(self.bytes.size() - start);
        self.block_start = start;
        self.block.resize(in_memory(count), 0);
        let read = read_whole(self.bytes, start, &mut self.block, self.cancel);
        if read.is_err() {
            self.block.clear();
        }
        read
    }
}

/// A number of things that are, or fit, in memory.
pub(super) fn in_memory(count: u64) -> usize {
    usize::try_from(count).expect("it fits in memory")
}

/// Fills `buffer`, whose end is not past the end of the file.
pub(super) fn read_whole(
    bytes: &dyn ReadAt,
    offset: u64,
    buffer: &mut [u8],
    cancel: &Cancel,
) -> Result<(), Error> {
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    if bytes.read_at(offset, buffer)? == buffer.len() {
        Ok(())
    } else {
        Err(Error::Changed)
    }
}
