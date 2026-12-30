//! An index that is made while the lines are written.

use super::index::{Chunk, Index};
use crate::limits::{CHUNK_BYTES, INDEX_STEP};

/// Counts lines in bytes that come one after the other from the first line on.
pub struct Counter {
    counted: Counted,
    /// What is known of the last chunk in which a line starts.
    lines: u64,
    every: Vec<u32>,
    /// A line starts at the next byte, if there is one.
    is_at_line: bool,
}

/// What a [`Counter`] has found: the whole index of a file of lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counted {
    /// Where the first line starts.
    start: u64,
    /// How many bytes there are from there on.
    bytes: u64,
    chunk_bytes: u64,
    chunks: Vec<Chunk>,
}

impl Counted {
    /// Its chunks, if it is about a file that is cut like this one.
    pub(super) fn fitting(self, empty: &Index, size: u64) -> Option<Vec<Chunk>> {
        let fits = self.start == empty.start()
            && self.start + self.bytes == size
            && self.chunk_bytes == empty.chunk_bytes();
        fits.then_some(self.chunks)
    }
}

impl Counter {
    /// `start` is where the first line starts in the file.
    #[must_use]
    pub fn new(start: u64) -> Self {
        Self::with_chunks(start, CHUNK_BYTES)
    }

    /// With small chunks, so that few bytes cross many borders.
    fn with_chunks(start: u64, chunk_bytes: u64) -> Self {
        Self {
            counted: Counted {
                start,
                chunk_bytes,
                ..Counted::default()
            },
            lines: 0,
            every: Vec::new(),
            is_at_line: true,
        }
    }

    /// The next bytes.
    pub fn add(&mut self, bytes: &[u8]) {
        let Some(last) = bytes.len().checked_sub(1) else {
            return;
        };
        let at = self.counted.bytes;
        if self.is_at_line {
            self.line_at(at);
        }
        for newline in memchr::memchr_iter(b'\n', &bytes[..last]) {
            self.line_at(at + newline as u64 + 1);
        }
        self.is_at_line = bytes[last] == b'\n';
        self.counted.bytes += bytes.len() as u64;
    }

    /// A line starts so many bytes behind the first one.
    #[inline]
    fn line_at(&mut self, place: u64) {
        let chunk_bytes = self.counted.chunk_bytes;
        while place >= (self.counted.chunks.len() as u64 + 1) * chunk_bytes {
            self.end_chunk(chunk_bytes);
        }
        if self.lines.is_multiple_of(INDEX_STEP) {
            let start = u32::try_from(place - self.counted.chunks.len() as u64 * chunk_bytes);
            self.every
                .push(start.expect("a chunk is smaller than 4 GiB"));
        }
        self.lines += 1;
    }

    fn end_chunk(&mut self, bytes: u64) {
        self.counted.chunks.push(Chunk {
            bytes,
            lines: std::mem::take(&mut self.lines),
            every: std::mem::take(&mut self.every).into(),
        });
    }

    /// After the last one.
    #[must_use]
    pub fn finish(mut self) -> Counted {
        // No line starts in the chunks behind the last one that has any.
        loop {
            let ended = self.counted.chunks.len() as u64 * self.counted.chunk_bytes;
            let left = self.counted.bytes.saturating_sub(ended);
            if left == 0 {
                return self.counted;
            }
            self.end_chunk(left.min(self.counted.chunk_bytes));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use proptest::prelude::*;

    use super::super::Lines;
    use super::*;
    use crate::cancel::Cancel;
    use crate::container::Container;

    #[test]
    fn a_count_in_other_chunks_is_not_used() {
        let file = b"1\n2\n3\n".to_vec();
        for (chunk_bytes, fits) in [(CHUNK_BYTES, true), (4, false)] {
            let mut counter = Counter::with_chunks(0, chunk_bytes);
            counter.add(&file);
            let lines = Lines::counted(Arc::new(file.clone()), 0, None, counter.finish());
            assert_eq!(lines.progress().done, fits);
        }
    }

    /// Two states of a file can have the same size, time and ends. The index that is kept for
    /// the one before must not stay for the new one.
    #[test]
    fn a_count_takes_the_place_of_what_is_kept() {
        use crate::jsonl::{CacheEntry, Kept};
        use crate::limits::CACHED_INDEX_MIN_FILE_BYTES;
        use crate::source::SourceFile;

        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("a.jsonl");
        let half = usize::try_from(CACHED_INDEX_MIN_FILE_BYTES / 2).expect("it is small");
        let file = |line: &[u8]| {
            let mut file = b"1234567\n".repeat(half / 4);
            file[half..half + line.len()].copy_from_slice(line);
            file
        };
        let (old, new) = (file(b""), file(&b"1\n".repeat(4_000)));
        std::fs::write(&path, &old).expect("it is written");
        let identity = SourceFile::open(&path)
            .expect("it opens")
            .identity()
            .clone();
        let kept = || {
            Some(Kept::Cache(CacheEntry {
                folder: folder.path().join("cache"),
                file: path.clone(),
                identity: identity.clone(),
            }))
        };
        let index = |lines: Lines| lines.index(&Cancel::new()).expect("it reads");
        index(Lines::new(Arc::new(old), 0, kept()));
        let mut counter = Counter::new(0);
        counter.add(&new);
        let new = Arc::new(new);
        index(Lines::counted(new.clone(), 0, kept(), counter.finish()));
        let again = Lines::new(new.clone(), 0, kept());
        assert!(again.progress().done, "nothing is kept");
        let plain = Lines::new(new, 0, None);
        plain.index(&Cancel::new()).expect("it reads");
        for index in 0..plain.chunks().known {
            assert_eq!(again.chunk(index), plain.chunk(index));
        }
    }

    proptest! {
        /// However the bytes are cut, the index is the one that reading the file gives.
        #[test]
        fn a_count_does_not_depend_on_the_parts(
            text in "[a\n]{0,400}",
            start in 0_u64..4,
            chunk_bytes in 1_u64..90,
            part in 1_usize..50,
        ) {
            let file = ["\u{feff}".as_bytes(), text.as_bytes()].concat();
            let start = start.min(file.len() as u64);
            let from = usize::try_from(start).expect("it is small");
            let lines = Lines::with_chunks(Arc::new(file.clone()), start, chunk_bytes, 7);
            lines.index(&Cancel::new()).expect("it reads");
            let mut counter = Counter::with_chunks(start, chunk_bytes);
            for bytes in file[from..].chunks(part) {
                counter.add(bytes);
                counter.add(b"");
            }
            let counted = counter.finish();
            let chunks = lines.state().index.chunks().to_vec();
            prop_assert_eq!(counted.chunks, chunks);
            prop_assert_eq!(counted.bytes, text.len() as u64 + 3 - start);
        }
    }
}
