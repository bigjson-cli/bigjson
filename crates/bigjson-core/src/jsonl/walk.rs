//! The lines of one chunk for a pass: all of them with their texts, or a few of
//! them by their places.

use std::sync::Arc;

use super::index::{Counted, Numbering};
use super::reader::{in_memory, read_whole};
use super::search::Search;
use super::{Claim, Lines};
use crate::cancel::Cancel;
use crate::container::{Chunk, LongHeld, LongRecords, Piece, Record, Walk, Walked, move_to_front};
use crate::error::Error;
use crate::limits::{
    CHUNK_BYTES, INDEX_STEP, KIB, LONG_RECORD_ABOVE_BYTES, TESTED_ALONE_ABOVE_BYTES,
    TESTED_RECORD_MAX_BYTES,
};
use crate::record::RecordNumber;
use crate::source::ReadAt;
use crate::span::Span;

/// The first read behind the end of a chunk, for the rest of its last line. Each
/// further one has twice the size.
const FIRST_REST_BYTES: u64 = 16 * KIB;

/// A line of this size without its line end is above the limit, also when its
/// last byte turns out to belong to the line end.
const LINE_MAX_BYTES: u64 = TESTED_RECORD_MAX_BYTES + 1;

/// The same for a line that is not long. A walk reads so much of a line and no more before
/// it has a place among the long ones.
const SHORT_LINE_MAX_BYTES: u64 = LONG_RECORD_ABOVE_BYTES + 1;

/// So the line that a walk takes a place for is the last one of its chunk, and the index has
/// the chunk by then: nobody waits for this walk while it waits.
const _: () = assert!(CHUNK_BYTES < SHORT_LINE_MAX_BYTES);

/// The longest buffer that a walk has of its own.
const OWN_MAX_BYTES: usize = 1 << 20;

/// The memory of a walk: first a buffer of its own, which is all that usual lines need, then
/// a piece that is used again, then that of a place among the long records.
struct Buffer<'a> {
    room: &'a LongRecords,
    own: Vec<u8>,
    part: Option<Piece<'a>>,
    long: Option<LongHeld<'a>>,
}

impl<'a> Buffer<'a> {
    fn new(room: &'a LongRecords) -> Self {
        Self {
            room,
            own: Vec::new(),
            part: None,
            long: None,
        }
    }

    /// The first `bytes`, of which `filled` have been read before.
    fn first(&mut self, filled: usize, bytes: usize) -> &mut [u8] {
        if self.long.is_none() && self.part.is_none() && bytes > self.own.len() {
            if bytes <= OWN_MAX_BYTES {
                self.own.resize((2 * filled).clamp(bytes, OWN_MAX_BYTES), 0);
            } else {
                let mut part = self.room.part_of_a_line();
                part.first(filled).copy_from_slice(&self.own[..filled]);
                self.own = Vec::new();
                self.part = Some(part);
            }
        }
        match (&mut self.long, &mut self.part) {
            (Some(long), _) => long.memory(bytes),
            (None, Some(part)) => part.first(bytes),
            (None, None) => &mut self.own[..bytes],
        }
    }

    /// Goes on in the memory of a place. That of a part of a line is free for others then.
    fn take_place(&mut self, mut long: LongHeld<'a>, filled: usize) {
        long.memory(filled)
            .copy_from_slice(self.first(filled, filled));
        self.own = Vec::new();
        self.part = None;
        self.long = Some(long);
    }
}

/// The numbers of the lines of a chunk.
#[derive(Clone, Copy)]
struct Numbers(RecordNumber);

impl Numbers {
    /// The number of the line at a position.
    fn at(self, position: u32) -> RecordNumber {
        let after = u64::from(position);
        match self.0 {
            RecordNumber::Exact(first) => RecordNumber::Exact(first + after),
            RecordNumber::Estimate(first) => RecordNumber::Estimate(first.saturating_add(after)),
            RecordNumber::Unknown => RecordNumber::Unknown,
        }
    }
}

/// What the index knew when a walk or a question began.
struct Known<'a> {
    bytes: Arc<dyn ReadAt>,
    generation: u64,
    numbers: Numbers,
    /// The number of lines in the chunk, and where every 64th of them starts.
    lines: Option<(u64, Arc<[u32]>)>,
    /// The chunk itself, to index it on the way.
    claim: Option<Claim<'a>>,
}

impl Lines {
    fn known(&self, chunk: &Chunk, claims: bool) -> Known<'_> {
        let mut state = self.state();
        let bytes = Arc::clone(&state.bytes);
        let generation = state.generation;
        let index = &mut state.index;
        let lines = index.indexed(chunk.span);
        let lines = lines.map(|known| (known.lines, Arc::clone(&known.every)));
        let numbers = Numbers(match chunk.first {
            Some(first) => RecordNumber::Exact(first),
            None => match index.number_of(chunk.span.start) {
                Numbering::Estimate(number) | Numbering::Missing(number) => {
                    RecordNumber::Estimate(number)
                }
                // Known since the caller asked for the chunk. The estimate must
                // not be taken for a number, but it is a good one.
                Numbering::CountFrom { number, .. } => RecordNumber::Estimate(number),
                Numbering::Unknown => RecordNumber::Unknown,
            },
        });
        let job = if claims {
            index.claim_chunk(in_memory(chunk.index))
        } else {
            None
        };
        let job = job.and_then(|job| {
            // A chunk that has grown since is left to a walk that knows it.
            let fits = job.starts.end == chunk.span.end && job.starts.start >= chunk.span.start;
            if !fits {
                index.release(&job);
            }
            fits.then_some(job)
        });
        let claim = job.map(|job| Claim {
            lines: self,
            job,
            generation,
            bytes: Arc::clone(&bytes),
            counted: None,
        });
        Known {
            bytes,
            generation,
            numbers,
            lines,
            claim,
        }
    }

    /// See [`Container::walk`](crate::container::Container::walk).
    pub(super) fn walk_chunk(
        &self,
        chunk: &Chunk,
        how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        let known = self.known(chunk, true);
        // One long line goes through this chunk.
        if matches!(known.lines, Some((0, _))) {
            return Ok(0);
        }
        let reading = Reading {
            lines: self,
            bytes: &*known.bytes,
            generation: known.generation,
            span: chunk.span,
            how,
            numbers: known.numbers,
            each,
            marking: Marking {
                claim: known.claim,
                counted: Counted::default(),
            },
            count: 0,
        };
        let count = reading.walk()?;
        match known.lines {
            Some((lines, _)) if lines != u64::from(count) && !self.distrust(known.generation) => {
                // The index was made from this file, so its bytes are others now.
                Err(Error::Changed)
            }
            _ => Ok(count),
        }
    }

    /// See [`Container::pick`](crate::container::Container::pick).
    pub(super) fn pick_lines(
        &self,
        chunk: &Chunk,
        positions: &[u32],
        cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        let Known {
            bytes,
            generation,
            numbers,
            lines,
            ..
        } = self.known(chunk, false);
        let every = lines.map_or_else(Arc::default, |(_, every)| every);
        let mut search = Search::new(self, &*bytes, generation, None, cancel);
        let mut records = Vec::with_capacity(positions.len());
        // A line, and its position in the chunk.
        let mut at: Option<(u64, u64)> = None;
        for &position in positions {
            let wanted = u64::from(position);
            let step = wanted / INDEX_STEP;
            if let Some(&start) = every.get(in_memory(step))
                && at.is_none_or(|(known, _)| known < step * INDEX_STEP)
            {
                let start = chunk.span.start + u64::from(start);
                if !search.starts_line(start)? {
                    if self.distrust(generation) {
                        return self.pick_lines(chunk, positions, cancel);
                    }
                    return Err(Error::Changed);
                }
                at = Some((step * INDEX_STEP, start));
            }
            let (mut known, mut start) = match at {
                Some(at) => at,
                None => (
                    0,
                    search.next_start(chunk.span.start)?.ok_or(Error::Changed)?,
                ),
            };
            while known < wanted {
                start = search.next_start(start + 1)?.ok_or(Error::Changed)?;
                known += 1;
            }
            if !chunk.span.contains(start) {
                return Err(Error::Changed);
            }
            let next = search.next_start(start + 1)?;
            let mut record = search.record(start, next)?;
            record.number = numbers.at(position);
            records.push(record);
            // A line that starts at the end of the file does not exist. Then
            // nothing can be asked for after this one.
            at = Some(next.map_or((known, start), |next| (known + 1, next)));
        }
        Ok(records)
    }
}

/// The chunk of the index that a walk reads on its way.
struct Marking<'a> {
    claim: Option<Claim<'a>>,
    counted: Counted,
}

impl Marking<'_> {
    /// A line of the chunk starts at `offset`.
    fn line_at(&mut self, offset: u64) {
        if let Some(claim) = &self.claim
            && offset >= claim.job.starts.start
        {
            self.counted.line_at(offset, &claim.job);
        }
    }

    /// All lines that start in the chunk are known.
    fn commit(&mut self) {
        if let Some(claim) = self.claim.take() {
            claim.commit(std::mem::take(&mut self.counted));
        }
    }
}

/// One walk over a chunk.
struct Reading<'a, 'b> {
    lines: &'a Lines,
    bytes: &'a dyn ReadAt,
    generation: u64,
    span: Span,
    how: Walk<'a>,
    numbers: Numbers,
    each: &'a mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    marking: Marking<'b>,
    /// Lines that were handed out.
    count: u32,
}

impl Reading<'_, '_> {
    /// Reads the chunk piece by piece, and the rest of its last line. Only the
    /// line that is not complete yet stays in memory.
    fn walk(mut self) -> Result<u32, Error> {
        let (span, size) = (self.span, self.bytes.size());
        let read_bytes = self.lines.sizes.read_bytes;
        let mut rest = FIRST_REST_BYTES.min(read_bytes);
        // A line starts after a newline, so that of the first one is read too.
        let is_first = span.start == self.lines.start;
        let mut at = span.start - u64::from(!is_first);
        // Where the line starts that is being read.
        let mut line = is_first.then_some(span.start);
        if is_first {
            self.marking.line_at(span.start);
        }
        // The place goes before the lock: see `LongHeld::become_large`.
        let mut alone = None;
        // Starts with the bytes from `line` up to `at`, `filled` of them.
        let mut buffer = Buffer::new(self.how.long);
        let mut filled = 0;
        loop {
            let is_behind = at + 1 >= span.end;
            if is_behind {
                self.marking.commit();
            }
            let limit = match line {
                None if is_behind => return Ok(self.count),
                None => span.end - 1,
                Some(_) if at < span.end => span.end,
                Some(_) => size,
            };
            if let Some(start) = line
                && at == limit
            {
                // The file ends without a line end.
                self.give(start, buffer.first(filled, filled))?;
                return Ok(self.count);
            }
            if let Some(start) = line
                && filled as u64 > LINE_MAX_BYTES
            {
                drop(buffer);
                drop(alone);
                return self.pass_over(start, at);
            }
            let mut count = read_bytes.min(limit - at);
            if at >= span.end {
                count = count.min(rest);
                rest = (2 * rest).min(read_bytes);
            }
            if buffer.long.is_none() {
                let left = SHORT_LINE_MAX_BYTES - filled as u64;
                if left == 0 {
                    buffer.take_place(self.how.hold_long()?, filled);
                } else {
                    count = count.min(left);
                }
            }
            let end = filled + in_memory(count);
            if end as u64 > TESTED_ALONE_ABOVE_BYTES && alone.is_none() {
                alone = Some(self.how.hold_alone()?);
                if let Some(long) = &mut buffer.long {
                    long.become_large(filled);
                }
            }
            let read = buffer.first(filled, end);
            read_whole(self.bytes, at, &mut read[filled..end], self.how.cancel)?;

            // The offset of the first byte in the buffer, and where in the
            // buffer the current line starts.
            let base = at - filled as u64;
            let mut from = 0;
            for newline in memchr::memchr_iter(b'\n', &read[filled..end]) {
                let newline = filled + newline;
                if let Some(start) = line {
                    let text = &read[from..newline];
                    self.give(start, text.strip_suffix(b"\r").unwrap_or(text))?;
                }
                let next = base + newline as u64 + 1;
                if next >= span.end {
                    self.marking.commit();
                    return Ok(self.count);
                }
                self.marking.line_at(next);
                line = Some(next);
                from = newline + 1;
            }
            at += count;
            if line.is_none() {
                from = end;
            }
            move_to_front(read, from, end);
            filled = end - from;
        }
    }

    /// Hands out a line.
    fn give(&mut self, start: u64, text: &[u8]) -> Result<(), Error> {
        let size = text.len() as u64;
        let is_read = size <= TESTED_RECORD_MAX_BYTES;
        let record = Record {
            start,
            number: self.numbers.at(self.count),
            key: None,
            text_start: start,
            text_end: Some(start + size),
        };
        self.hand_out(record, is_read.then_some(text))
    }

    /// Hands out a line that is too large to be read. No other line starts in
    /// the chunk behind it. Up to `at` it has no end.
    fn pass_over(mut self, start: u64, at: u64) -> Result<u32, Error> {
        const { assert!(CHUNK_BYTES < TESTED_RECORD_MAX_BYTES) };
        let cancel = self.how.cancel;
        let mut search = Search::new(self.lines, self.bytes, self.generation, None, cancel);
        let next = search.next_start(at)?;
        let mut record = search.record(start, next)?;
        record.number = self.numbers.at(self.count);
        self.hand_out(record, None)?;
        Ok(self.count)
    }

    fn hand_out(&mut self, record: Record, text: Option<&[u8]>) -> Result<(), Error> {
        let position = self.count;
        self.count += 1;
        (self.each)(Walked {
            record,
            position,
            key: None,
            text,
        })
    }
}
