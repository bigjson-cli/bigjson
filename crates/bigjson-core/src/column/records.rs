//! The part of a chunk that serves all fields: its records without their content.

use super::packed::{List, Reader, Sameness, write};
use super::{RecordState, Records};

const BITS: usize = 64;

impl Records {
    /// For a chunk that starts at `start`.
    #[must_use]
    pub fn new(start: u64) -> Self {
        Self {
            start,
            starts: Vec::new(),
            sizes: Vec::new(),
            valid: Vec::new(),
            broken: Vec::new(),
        }
    }

    /// The next record: where it starts, the size of its text, what it is.
    ///
    /// Records are added in their order, and none starts before the end of the one
    /// before it or before the chunk. One that does cannot be [read](Self::read)
    /// back.
    pub fn add(&mut self, start: u64, bytes: u64, state: RecordState) {
        debug_assert!(self.end().is_some_and(|end| end <= start), "in their order");
        let at = self.starts.len();
        if at.is_multiple_of(BITS) {
            self.valid.push(0);
            self.broken.push(0);
        }
        let bit = 1 << (at % BITS);
        match state {
            RecordState::Valid => self.valid[at / BITS] |= bit,
            RecordState::Broken => self.broken[at / BITS] |= bit,
            RecordState::Unread => {}
        }
        self.starts.push(start);
        self.sizes.push(bytes);
    }

    /// The number of records.
    ///
    /// # Panics
    ///
    /// With more than 2^32 records, which no chunk has.
    #[must_use]
    pub fn len(&self) -> u32 {
        u32::try_from(self.starts.len()).expect("a chunk has fewer records")
    }

    /// Whether there is no record.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }

    /// Where each record starts.
    pub(crate) fn starts(&self) -> &[u64] {
        &self.starts
    }

    /// The size of the text of each record.
    pub(crate) fn sizes(&self) -> &[u64] {
        &self.sizes
    }

    /// Bit `n % 64` of word `n / 64` is set when record `n` is one valid JSON value.
    pub(crate) fn valid(&self) -> &[u64] {
        &self.valid
    }

    /// The same for the records that are not. One in neither was not read.
    pub(crate) fn broken(&self) -> &[u64] {
        &self.broken
    }

    /// Where the last record ends. `None` when no file is so large.
    fn end(&self) -> Option<u64> {
        match (self.starts.last(), self.sizes.last()) {
            (Some(start), Some(size)) => start.checked_add(*size),
            _ => Some(self.start),
        }
    }

    fn state(&self, at: usize) -> RecordState {
        let has = |bits: &[u64]| bits[at / BITS] >> (at % BITS) & 1 == 1;
        if has(&self.valid) {
            RecordState::Valid
        } else if has(&self.broken) {
            RecordState::Broken
        } else {
            RecordState::Unread
        }
    }

    /// For [`read`](Self::read).
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(32 + 4 * self.starts.len());
        bytes.extend(self.len().to_le_bytes());
        let ends = self.starts().iter().zip(self.sizes());
        let ends = ends.map(|(start, size)| start.wrapping_add(*size));
        let ends = std::iter::once(self.start).chain(ends);
        let gaps = self.starts.iter().zip(ends);
        let gaps = gaps.map(|(start, end)| start.wrapping_sub(end));
        write(gaps, Sameness::Once, &mut bytes);
        // The sizes say by their number how many records there are.
        write(self.sizes.iter().copied(), Sameness::Each, &mut bytes);
        let states = (0..self.starts.len()).map(|at| match self.state(at) {
            RecordState::Valid => 0,
            RecordState::Broken => 1,
            RecordState::Unread => 2,
        });
        write(states, Sameness::Once, &mut bytes);
        bytes
    }

    /// `None` when the bytes are not those of such a chunk.
    #[must_use]
    pub fn read(start: u64, bytes: &[u8]) -> Option<Self> {
        let mut reader = Reader(bytes);
        let count = usize::try_from(reader.u32()?).ok()?;
        let gaps = List::read(&mut reader, count, Sameness::Once)?;
        let sizes = List::read(&mut reader, count, Sameness::Each)?;
        let states = List::read(&mut reader, count, Sameness::Once)?;
        reader.end(())?;

        let sizes = sizes.numbers(count);
        let mut starts = gaps.numbers(count);
        let mut end = start;
        for (start, size) in starts.iter_mut().zip(&sizes) {
            // It holds the gap so far.
            *start = end.checked_add(*start)?;
            end = start.checked_add(*size)?;
        }
        let mut valid = vec![0; count.div_ceil(BITS)];
        let mut broken = valid.clone();
        for (at, state) in states.numbers(count).into_iter().enumerate() {
            match state {
                0 => valid[at / BITS] |= 1 << (at % BITS),
                1 => broken[at / BITS] |= 1 << (at % BITS),
                2 => {}
                _ => return None,
            }
        }
        Some(Self {
            start,
            starts,
            sizes,
            valid,
            broken,
        })
    }
}
