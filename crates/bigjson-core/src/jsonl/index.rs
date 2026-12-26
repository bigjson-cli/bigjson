//! The index of a file of lines: for each chunk the number of lines that start
//! in it, and the offset of every 64th of them.
//!
//! Nothing here reads the file, except [`scan`], which knows no index. So the
//! index can be locked for each question, and never for long.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::reader::{in_memory, read_whole};
use crate::cancel::Cancel;
use crate::container::Progress;
use crate::error::Error;
use crate::limits::INDEX_STEP;
use crate::source::ReadAt;
use crate::span::Span;

/// What is known about the lines of a file. A copy shares the lists of offsets,
/// so it is made quickly.
#[derive(Clone)]
pub(super) struct Index {
    /// Where the first line, and the first chunk, starts.
    start: u64,
    size: u64,
    chunk_bytes: u64,
    chunks: Vec<Chunk>,
    /// `totals[k]` is the number of lines before chunk `k`. It has an entry for
    /// each chunk whose earlier chunks are all complete, and one more when all
    /// chunks are.
    totals: Vec<u64>,
    /// Incomplete chunks that nobody works on.
    open: BTreeSet<usize>,
    /// Chunks that are being read.
    claimed: BTreeSet<usize>,
    /// Bytes and lines of all chunks together.
    bytes: u64,
    lines: u64,
}

/// A part of the file. A line belongs to the chunk in which it starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Chunk {
    /// How many bytes from its start on are indexed. Less than its length when
    /// it was not read yet, or when it was the last one and the file has grown.
    pub bytes: u64,
    /// Lines that start in these bytes.
    pub lines: u64,
    /// Starts of the lines 0, 64, 128 and so on, from the start of the chunk.
    pub every: Arc<[u32]>,
}

/// A part of a chunk that one thread reads.
pub(super) struct Job {
    chunk: usize,
    /// Offset at which the chunk starts.
    origin: u64,
    /// Where lines may start that this job counts.
    pub starts: Span,
    /// Whether `starts` begins at the first line of the file.
    first: bool,
    /// Lines of the chunk that are counted already.
    lines_before: u64,
}

/// What a job found.
#[derive(Default)]
pub(super) struct Counted {
    lines: u64,
    every: Vec<u32>,
}

impl Counted {
    /// A line starts at `offset`, which lies in the bytes of the job.
    #[inline]
    pub fn line_at(&mut self, offset: u64, job: &Job) {
        if (job.lines_before + self.lines).is_multiple_of(INDEX_STEP) {
            let start = u32::try_from(offset - job.origin);
            self.every
                .push(start.expect("a chunk is smaller than 4 GiB"));
        }
        self.lines += 1;
    }
}

/// Where the line with some number is.
pub(super) enum Lookup {
    /// There are no lines.
    Nothing,
    /// The index does not know it yet.
    Pending,
    /// This many lines after the one that starts at `offset`.
    After { offset: u64, lines: u64 },
}

/// What the index says about the number of a line.
pub(super) enum Numbering {
    /// The line that starts at `offset`, which is the same one or lies at most
    /// 63 lines before it, has this number.
    CountFrom { offset: u64, number: u64 },
    /// Its number is about this.
    Estimate(u64),
    /// The index is complete up to there and knows no line at or before this
    /// place of its chunk, so it does not fit the file. This is the estimate.
    Missing(u64),
    /// Nothing is indexed yet.
    Unknown,
}

impl Index {
    pub fn new(start: u64, size: u64, chunk_bytes: u64) -> Self {
        let count = in_memory((size - start).div_ceil(chunk_bytes));
        Self {
            start,
            size,
            chunk_bytes,
            chunks: vec![Chunk::default(); count],
            totals: vec![0],
            open: (0..count).collect(),
            claimed: BTreeSet::new(),
            bytes: 0,
            lines: 0,
        }
    }

    /// The complete index of the same file with these chunks.
    pub fn completed(&self, chunks: Vec<Chunk>) -> Self {
        let mut index = Self {
            bytes: chunks.iter().map(|chunk| chunk.bytes).sum(),
            lines: chunks.iter().map(|chunk| chunk.lines).sum(),
            chunks,
            totals: vec![0],
            open: BTreeSet::new(),
            claimed: BTreeSet::new(),
            ..*self
        };
        index.add_totals();
        index
    }

    pub fn start(&self) -> u64 {
        self.start
    }

    pub fn chunk_bytes(&self) -> u64 {
        self.chunk_bytes
    }

    pub fn chunks(&self) -> &[Chunk] {
        &self.chunks
    }

    /// How many bytes each chunk covers.
    pub fn chunk_lengths(&self) -> impl Iterator<Item = u64> {
        (0..self.chunks.len()).map(|chunk| self.length_of(chunk))
    }

    /// Goes on with a file that has grown to `size`. What is indexed stays.
    pub fn grow(&mut self, size: u64) {
        let old_count = self.chunks.len();
        self.size = size;
        let count = in_memory((size - self.start).div_ceil(self.chunk_bytes));
        self.chunks.resize(count, Chunk::default());
        // The last chunk was cut by the end of the file and can be longer now.
        let changed = old_count.saturating_sub(1)..count;
        // Its total is added again below if it is still complete.
        self.totals.truncate(old_count.max(1));
        for chunk in changed {
            if !self.is_complete(chunk) && !self.claimed.contains(&chunk) {
                self.open.insert(chunk);
            }
        }
        self.add_totals();
    }

    pub fn progress(&self) -> Progress {
        Progress {
            bytes: self.bytes,
            records: self.lines,
            done: self.is_done(),
            reach: self.size,
        }
    }

    pub fn is_done(&self) -> bool {
        self.open.is_empty() && self.claimed.is_empty()
    }

    /// Whether [`claim`](Self::claim) has something to give.
    pub fn has_open_chunks(&self) -> bool {
        !self.open.is_empty()
    }

    /// Hands out the chunk that holds `focus`, or the nearest one that is still
    /// to be read. It must be given back with [`commit`](Self::commit) or
    /// [`release`](Self::release).
    pub fn claim(&mut self, focus: u64) -> Option<Job> {
        let focus = self.chunk_of(focus.clamp(self.start, self.size));
        let after = self.open.range(focus..).next().copied();
        let before = self.open.range(..focus).next_back().copied();
        let chunk = match (before, after) {
            (Some(before), Some(after)) if focus - before < after - focus => before,
            (before, after) => after.or(before)?,
        };
        Some(self.take(chunk))
    }

    /// The same for one certain chunk. `None` when it is indexed, or when
    /// somebody works on it.
    pub fn claim_chunk(&mut self, chunk: usize) -> Option<Job> {
        self.open.contains(&chunk).then(|| self.take(chunk))
    }

    fn take(&mut self, chunk: usize) -> Job {
        self.open.remove(&chunk);
        self.claimed.insert(chunk);
        let origin = self.origin_of(chunk);
        let known = &self.chunks[chunk];
        Job {
            chunk,
            origin,
            starts: Span::new(origin + known.bytes, origin + self.length_of(chunk)),
            first: chunk == 0 && known.bytes == 0,
            lines_before: known.lines,
        }
    }

    /// The bytes in which the lines of a chunk start. `None` when there is no
    /// such chunk.
    pub fn span_of(&self, chunk: usize) -> Option<Span> {
        let origin = self.origin_of(chunk);
        (chunk < self.chunks.len()).then(|| Span::new(origin, origin + self.length_of(chunk)))
    }

    /// The chunk that holds `offset`. An offset outside the file counts as its
    /// nearest end. `None` when there are no lines.
    pub fn holder_of(&self, offset: u64) -> Option<usize> {
        let last = self.chunks.len().checked_sub(1)?;
        Some(self.chunk_of(offset.max(self.start)).min(last))
    }

    /// The number of the first line of a chunk, when all before it are indexed.
    pub fn first_number(&self, chunk: usize) -> Option<u64> {
        self.totals.get(chunk).map(|before| before + 1)
    }

    /// The chunk that covers exactly these bytes, if it is indexed.
    pub fn indexed(&self, span: Span) -> Option<&Chunk> {
        let chunk = self.holder_of(span.start)?;
        let is_same = self.span_of(chunk) == Some(span) && self.is_complete(chunk);
        is_same.then(|| &self.chunks[chunk])
    }

    /// Takes in what a job found.
    pub fn commit(&mut self, job: &Job, counted: Counted) {
        let chunk = &mut self.chunks[job.chunk];
        chunk.bytes += job.starts.len();
        chunk.lines += counted.lines;
        chunk.every = if chunk.every.is_empty() {
            counted.every.into()
        } else {
            [&chunk.every[..], &counted.every].concat().into()
        };
        self.bytes += job.starts.len();
        self.lines += counted.lines;
        self.release(job);
        self.add_totals();
    }

    /// Adds up the chunks that are complete from the start of the file on.
    fn add_totals(&mut self) {
        while let Some(chunk) = self.chunks.get(self.totals.len() - 1)
            && self.is_complete(self.totals.len() - 1)
        {
            self.totals
                .push(self.lines_before_last_total() + chunk.lines);
        }
    }

    /// Takes a job back. What is left of its chunk can be claimed again.
    pub fn release(&mut self, job: &Job) {
        self.claimed.remove(&job.chunk);
        if !self.is_complete(job.chunk) {
            self.open.insert(job.chunk);
        }
    }

    /// Finds the line with a number, from 1. A number past the last line leads
    /// to the last line.
    pub fn find(&self, number: u64) -> Lookup {
        let partial = self.chunks.get(self.totals.len() - 1);
        let known = self.lines_before_last_total() + partial.map_or(0, |chunk| chunk.lines);
        let number = if number <= known {
            number.max(1)
        } else if self.is_done() {
            known
        } else {
            return Lookup::Pending;
        };
        if known == 0 {
            return if self.is_done() {
                Lookup::Nothing
            } else {
                Lookup::Pending
            };
        }
        // The first total is 0, so there is one below `number`.
        let chunk = self.totals.partition_point(|&total| total < number) - 1;
        let place = number - self.totals[chunk] - 1;
        let step = in_memory(place / INDEX_STEP);
        Lookup::After {
            offset: self.origin_of(chunk) + u64::from(self.chunks[chunk].every[step]),
            lines: place % INDEX_STEP,
        }
    }

    /// What is known about the number of the line that starts at `line`.
    pub fn number_of(&self, line: u64) -> Numbering {
        if self.bytes == 0 {
            return Numbering::Unknown;
        }
        if line < self.exact_end() {
            let chunk = self.chunk_of(line);
            let origin = self.origin_of(chunk);
            let every = &self.chunks[chunk].every;
            let after = every.partition_point(|&start| origin + u64::from(start) <= line);
            return match after.checked_sub(1) {
                Some(step) => Numbering::CountFrom {
                    offset: origin + u64::from(every[step]),
                    number: self.totals[chunk] + step as u64 * INDEX_STEP + 1,
                },
                None => Numbering::Missing(self.estimate(line)),
            };
        }
        Numbering::Estimate(self.estimate(line))
    }

    /// About the number of a line, once something is indexed.
    fn estimate(&self, line: u64) -> u64 {
        // In 128 bits, because the product of two offsets does not fit in 64.
        // No line at all in the indexed bytes: they lie in one long line.
        let lines = u128::from(line - self.start) * u128::from(self.lines.max(1));
        let before = lines / u128::from(self.bytes);
        u64::try_from(before).unwrap_or(u64::MAX - 1) + 1
    }

    /// The numbers of lines that start below this offset are known.
    pub fn exact_end(&self) -> u64 {
        let chunk = self.totals.len() - 1;
        let partial = self.chunks.get(chunk).map_or(0, |chunk| chunk.bytes);
        self.origin_of(chunk) + partial
    }

    /// Goes from a chunk border forward over chunks in which no line starts.
    pub fn skip_forward(&self, border: u64) -> u64 {
        let chunk = self.chunk_of(border);
        let empty = (chunk..self.chunks.len()).take_while(|&chunk| self.is_empty(chunk));
        self.origin_of(chunk + empty.count())
    }

    /// Goes from a chunk border backward over chunks in which no line starts.
    pub fn skip_backward(&self, border: u64) -> u64 {
        let chunk = self.chunk_of(border);
        let empty = (0..chunk).rev().take_while(|&chunk| self.is_empty(chunk));
        self.origin_of(chunk - empty.count())
    }

    fn lines_before_last_total(&self) -> u64 {
        self.totals.last().copied().unwrap_or(0)
    }

    /// Whether a chunk is indexed and no line starts in it.
    fn is_empty(&self, chunk: usize) -> bool {
        self.chunks[chunk].lines == 0 && self.is_complete(chunk)
    }

    fn is_complete(&self, chunk: usize) -> bool {
        self.chunks[chunk].bytes == self.length_of(chunk)
    }

    fn chunk_of(&self, offset: u64) -> usize {
        in_memory((offset - self.start) / self.chunk_bytes)
    }

    fn origin_of(&self, chunk: usize) -> u64 {
        self.start + chunk as u64 * self.chunk_bytes
    }

    fn length_of(&self, chunk: usize) -> u64 {
        self.chunk_bytes.min(self.size - self.origin_of(chunk))
    }
}

/// Counts the lines of a job. `buffer` is used again from job to job.
///
/// A line starts after a newline, so the bytes that are read are those of
/// `job.starts` moved back by one. That way a chunk needs nothing from its
/// neighbours, and the last newline of the file starts no line.
pub(super) fn scan(
    job: &Job,
    bytes: &dyn ReadAt,
    read_bytes: u64,
    buffer: &mut Vec<u8>,
    cancel: &Cancel,
) -> Result<Counted, Error> {
    let mut counted = Counted::default();
    let mut from = if job.first {
        counted.line_at(job.starts.start, job);
        job.starts.start
    } else {
        job.starts.start - 1
    };
    let end = job.starts.end - 1;
    while from < end {
        let count = read_bytes.min(end - from);
        buffer.resize(in_memory(count), 0);
        read_whole(bytes, from, buffer, cancel)?;
        for newline in memchr::memchr_iter(b'\n', buffer) {
            counted.line_at(from + newline as u64 + 1, job);
        }
        from += count;
    }
    Ok(counted)
}
