//! Finds lines from the bytes of the file, without an index.

use super::reader::Reader;
use crate::cancel::Cancel;
use crate::container::{Direction, End, Found, Place, Query, Record};
use crate::error::Error;
use crate::limits::CHUNK_BYTES;
use crate::record::{RecordId, RecordNumber};
use crate::source::ReadAt;

/// One question to a file of lines. All of its reads go to the same source.
pub(super) struct Search<'a> {
    reader: Reader<'a>,
    /// Where the first line starts.
    start: u64,
    size: u64,
}

impl<'a> Search<'a> {
    pub fn new(bytes: &'a dyn ReadAt, start: u64, read_bytes: u64, cancel: &'a Cancel) -> Self {
        Self {
            reader: Reader::new(bytes, read_bytes, cancel),
            start,
            size: bytes.size(),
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
            Place::Number(_) => return Ok(nothing(End::Pending)),
        };
        match query.direction {
            Direction::Forward => self.forward(line, query),
            Direction::Backward => self.backward(line, query),
        }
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
    fn record(&mut self, start: u64, next: Option<u64>) -> Result<Record, Error> {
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

    /// `offset`, if a line starts there.
    fn line_at(&mut self, offset: u64) -> Result<u64, Error> {
        let inside = self.start <= offset && offset < self.size;
        if inside && (offset == self.start || self.reader.byte(offset - 1)? == b'\n') {
            Ok(offset)
        } else {
            Err(Error::BadId {
                place: RecordId::File(offset).to_string(),
            })
        }
    }

    /// The first line that starts at `from` or later. A line starts after each
    /// newline that is not the last byte of the file.
    fn next_start(&mut self, from: u64) -> Result<Option<u64>, Error> {
        if from <= self.start {
            return Ok((self.start < self.size).then_some(self.start));
        }
        let newline = self.reader.first_newline(from - 1, self.size - 1)?;
        Ok(newline.map(|newline| newline + 1))
    }

    /// The last line that starts before `before`.
    fn previous_start(&mut self, before: u64) -> Result<Option<u64>, Error> {
        let before = before.min(self.size);
        if before <= self.start {
            return Ok(None);
        }
        let newline = self.reader.last_newline(self.start, before - 1)?;
        Ok(Some(newline.map_or(self.start, |newline| newline + 1)))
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
