//! Finds lines from the bytes of the file. The index gives numbers, and helps
//! over long lines.

use super::Lines;
use super::index::{Lookup, Numbering};
use super::reader::Reader;
use crate::cancel::Cancel;
use crate::container::{Direction, End, Found, Place, Query, Record};
use crate::error::Error;
use crate::limits::CHUNK_BYTES;
use crate::record::{RecordId, RecordNumber};
use crate::source::ReadAt;

/// One question to a file of lines. All of its reads go to the same source.
pub(super) struct Search<'a> {
    lines: &'a Lines,
    reader: Reader<'a>,
    /// Where the first line starts.
    start: u64,
    size: u64,
    /// The generation of the index that `lookup` comes from.
    generation: u64,
    /// What the index said about the number that is asked for, when it had the
    /// size of this source: a later index may know lines that are not in it.
    lookup: Option<Lookup>,
}

impl<'a> Search<'a> {
    /// `bytes`, `generation` and `lookup` are from one state of `lines`. They
    /// stay the same when the file grows during the search.
    pub fn new(
        lines: &'a Lines,
        bytes: &'a dyn ReadAt,
        generation: u64,
        lookup: Option<Lookup>,
        cancel: &'a Cancel,
    ) -> Self {
        Self {
            lines,
            reader: Reader::new(bytes, lines.sizes.read_bytes, cancel),
            start: lines.start,
            size: bytes.size(),
            generation,
            lookup,
        }
    }

    /// The answer to a question.
    pub fn records(&mut self, query: &Query) -> Result<Found, Error> {
        let nothing = |end| Found {
            records: Vec::new(),
            end,
        };
        if query.count == 0 {
            return Ok(nothing(End::More));
        }
        let line = match query.from {
            Place::Record(offset) => self.line_at(offset)?,
            _ if self.start == self.size => return Ok(nothing(End::End)),
            Place::Offset(offset) => match self.next_start(offset)? {
                Some(line) => line,
                None => self.previous_start(offset)?.unwrap_or(self.start),
            },
            Place::Number(_) => match self.lookup {
                Some(Lookup::Nothing) => return Ok(nothing(End::End)),
                Some(Lookup::Pending) | None => return Ok(nothing(End::Pending)),
                Some(Lookup::After { offset, lines }) => match self.line_after(offset, lines)? {
                    Some(line) => line,
                    // The number is known again when the new index is there.
                    None if self.lines.distrust(self.generation) => {
                        return Ok(nothing(End::Pending));
                    }
                    // The index is right, so the file was changed in place.
                    None => return Err(Error::Changed),
                },
            },
        };
        let mut found = match query.direction {
            Direction::Forward => self.forward(line, query)?,
            Direction::Backward => self.backward(line, query)?,
        };
        self.number(&mut found.records)?;
        Ok(found)
    }

    /// Gives neighbouring records their numbers.
    fn number(&mut self, records: &mut [Record]) -> Result<(), Error> {
        let Some(first) = records.first().map(|record| record.start) else {
            return Ok(());
        };
        let (numbering, exact_end, generation) = {
            let state = self.lines.state();
            let index = &state.index;
            (index.number_of(first), index.exact_end(), state.generation)
        };
        let fits = match numbering {
            Numbering::CountFrom { offset, .. } => self.starts_line(offset)?,
            Numbering::Missing(_) => false,
            Numbering::Estimate(_) | Numbering::Unknown => true,
        };
        if !fits && self.lines.distrust(generation) {
            // As before the index: the records have no numbers.
            return Ok(());
        }
        let (first, exact_end) = match numbering {
            Numbering::CountFrom { offset, number } => (
                number + self.reader.count_newlines(offset, first)?,
                exact_end,
            ),
            Numbering::Estimate(number) | Numbering::Missing(number) => (number, 0),
            Numbering::Unknown => return Ok(()),
        };
        for (number, record) in (first..).zip(records) {
            record.number = if record.start < exact_end {
                RecordNumber::Exact(number)
            } else {
                RecordNumber::Estimate(number)
            };
        }
        Ok(())
    }

    /// The line that comes `lines` lines after the one at `offset`. `None` when
    /// they are not there, although the index knows them.
    fn line_after(&mut self, offset: u64, lines: u64) -> Result<Option<u64>, Error> {
        if !self.starts_line(offset)? {
            return Ok(None);
        }
        let mut line = offset;
        for _ in 0..lines {
            match self.next_start(line + 1)? {
                Some(next) => line = next,
                None => return Ok(None),
            }
        }
        Ok(Some(line))
    }

    fn forward(&mut self, line: u64, query: &Query) -> Result<Found, Error> {
        let mut records: Vec<Record> = Vec::new();
        let mut next = if query.inclusive {
            Some(line)
        } else {
            self.next_start(line + 1)?
        };
        while let Some(line) = next {
            if is_enough(&records, query.count) {
                let end = End::More;
                return Ok(Found { records, end });
            }
            next = self.next_start(line + 1)?;
            records.push(self.record(line, next)?);
        }
        let end = End::End;
        Ok(Found { records, end })
    }

    fn backward(&mut self, line: u64, query: &Query) -> Result<Found, Error> {
        // From the last one to the first one, until they are turned round.
        let mut records: Vec<Record> = Vec::new();
        let (mut previous, mut next) = if query.inclusive {
            (Some(line), self.next_start(line + 1)?)
        } else {
            (self.previous_start(line)?, Some(line))
        };
        while let Some(line) = previous {
            records.push(self.record(line, next)?);
            if line > self.start && is_enough(&records, query.count) {
                records.reverse();
                let end = End::More;
                return Ok(Found { records, end });
            }
            next = Some(line);
            previous = self.previous_start(line)?;
        }
        records.reverse();
        let end = End::End;
        Ok(Found { records, end })
    }

    /// The record that starts at `start`, where `next` is the start of the one
    /// after it.
    pub(super) fn record(&mut self, start: u64, next: Option<u64>) -> Result<Record, Error> {
        let newline = match next {
            Some(next) => Some(next - 1),
            None => (self.reader.byte(self.size - 1)? == b'\n').then(|| self.size - 1),
        };
        let end = match newline {
            Some(end) if end > start && self.reader.byte(end - 1)? == b'\r' => end - 1,
            Some(end) => end,
            None => self.size,
        };
        Ok(Record {
            start,
            number: RecordNumber::Unknown,
            key: None,
            text_start: start,
            text_end: Some(end),
        })
    }

    /// Whether a line starts at `offset`.
    pub(super) fn starts_line(&mut self, offset: u64) -> Result<bool, Error> {
        let inside = self.start <= offset && offset < self.size;
        Ok(inside && (offset == self.start || self.reader.byte(offset - 1)? == b'\n'))
    }

    /// `offset`, if a line starts there.
    fn line_at(&mut self, offset: u64) -> Result<u64, Error> {
        if self.starts_line(offset)? {
            Ok(offset)
        } else {
            Err(Error::BadId {
                place: RecordId::File(offset).to_string(),
            })
        }
    }

    /// The first line that starts at `from` or later. A line starts after each
    /// newline that is not the last byte of the file.
    pub(super) fn next_start(&mut self, from: u64) -> Result<Option<u64>, Error> {
        if from <= self.start {
            return Ok((self.start < self.size).then_some(self.start));
        }
        let mut from = from;
        while from < self.size {
            let border = self.border_before(from) + self.lines.sizes.chunk_bytes;
            let end = border.min(self.size) - 1;
            if let Some(newline) = self.reader.first_newline(from - 1, end)? {
                return Ok(Some(newline + 1));
            }
            from = self.lines.state().index.skip_forward(border);
        }
        Ok(None)
    }

    /// The last line that starts before `before`.
    fn previous_start(&mut self, before: u64) -> Result<Option<u64>, Error> {
        let mut before = before.min(self.size);
        while before > self.start {
            let border = self.border_before(before - 1);
            let from = border.saturating_sub(1).max(self.start);
            if let Some(newline) = self.reader.last_newline(from, before - 1)? {
                return Ok(Some(newline + 1));
            }
            if border == self.start {
                return Ok(Some(self.start));
            }
            before = self.lines.state().index.skip_backward(border);
        }
        Ok(None)
    }

    /// The start of the chunk that holds `offset`.
    fn border_before(&self, offset: u64) -> u64 {
        offset - (offset - self.start) % self.lines.sizes.chunk_bytes
    }
}

/// Whether an answer ends here: it has `count` records, or they cover more than
/// a chunk. The records are in the order of the file or in the opposite one.
fn is_enough(records: &[Record], count: usize) -> bool {
    let (Some(&one), Some(&other)) = (records.first(), records.last()) else {
        return false;
    };
    let (low, high) = if one.start <= other.start {
        (one, other)
    } else {
        (other, one)
    };
    records.len() >= count
        || high
            .text_end
            .is_some_and(|end| end - low.start > CHUNK_BYTES)
}
