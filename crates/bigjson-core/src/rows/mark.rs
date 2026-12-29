//! What the pending changes have done to a record, and the room in which that is worked out.

use std::sync::{Arc, LazyLock, Mutex};

use crate::cancel::Cancel;
use crate::container::{Chunk, Container, Held, LongRecords, Record, Walk};
use crate::error::Error;
use crate::limits::{DRAW_CHECK_MAX_BYTES, TESTED_RECORD_MAX_BYTES};
use crate::overlay::{Laid, Look, Mark, Marks, Now};
use crate::pass::{has_bit, ones};
use crate::span::Span;

/// The places for long records of all rows. A bulk change is worked out on the whole text of a
/// record up to [`TESTED_RECORD_MAX_BYTES`], and many tabs can ask at the same time.
pub(super) static ROOM: LazyLock<(Mutex<()>, LongRecords)> = LazyLock::new(Default::default);

/// Waits for a place for a record with so many bytes. Whoever has one asks for no other here.
/// Only the place is used and not its memory.
fn hold(bytes: u64, cancel: &Cancel) -> Result<Held<'_>, Error> {
    let (alone, long) = &*ROOM;
    let how = Walk {
        cancel,
        alone,
        long,
    };
    how.hold_for(bytes)
}

/// A container with its changes, and the signal of whoever asks.
#[derive(Clone, Copy)]
pub(super) struct Over<'a> {
    pub container: &'a dyn Container,
    pub laid: &'a dyn Laid,
    pub cancel: &'a Cancel,
}

/// The marks of the chunk that was asked for last.
#[derive(Default)]
pub(super) struct Known(Option<OfChunk>);

struct OfChunk {
    chunk: Chunk,
    marks: Option<Arc<Marks>>,
    /// The touched records by their starts, when their numbers do not tell which they are.
    starts: Option<Vec<(u64, Mark)>>,
}

impl Over<'_> {
    /// [`Laid::now`], with a place for a long record.
    pub fn now(&self, record: &Record, look: Look) -> Result<Option<Now>, Error> {
        let bytes = match record.text() {
            // Nobody takes a text above this into memory.
            Some(text) if text.len() > TESTED_RECORD_MAX_BYTES => 0,
            Some(text) => text.len(),
            None => {
                let size = self.container.bytes().size();
                let left = size.saturating_sub(record.text_start);
                left.min(TESTED_RECORD_MAX_BYTES)
            }
        };
        let _held = hold(bytes, self.cancel)?;
        self.laid.now(record, look, self.cancel)
    }

    /// The mark of a record on the screen. Of one whose end is not known only what lies in its
    /// first [`DRAW_CHECK_MAX_BYTES`] counts.
    pub fn mark(&self, record: &Record, known: &mut Known) -> Result<Option<Mark>, Error> {
        if let Some(now) = self.now(record, Look::Beginning)? {
            return Ok(Some(now.mark));
        }
        // The changes of a large record can lie behind its beginning.
        match record.text() {
            Some(text) if text.len() > DRAW_CHECK_MAX_BYTES => self.mark_in_chunk(record, known),
            _ => Ok(None),
        }
    }

    /// The same from the marks of its chunk. For one record after the other this is much less
    /// work: a bulk change is not worked out for each of them once more.
    pub fn mark_in_chunk(&self, record: &Record, known: &mut Known) -> Result<Option<Mark>, Error> {
        let is_there = |of: &OfChunk| of.chunk.span.contains(record.start);
        if !known.0.as_ref().is_some_and(is_there) {
            let index = self.container.chunk_at(record.start);
            let Some(chunk) = index.and_then(|index| self.container.chunk(index)) else {
                return self.mark_without_chunk(record);
            };
            let bytes = record.text().map_or(TESTED_RECORD_MAX_BYTES, Span::len);
            let _held = hold(bytes.min(TESTED_RECORD_MAX_BYTES), self.cancel)?;
            known.0 = Some(OfChunk {
                chunk,
                marks: self.laid.marks(&chunk, self.cancel)?,
                starts: None,
            });
        }
        match &mut known.0 {
            Some(known) => self.mark_from(record, known),
            None => Ok(None),
        }
    }

    fn mark_from(&self, record: &Record, known: &mut OfChunk) -> Result<Option<Mark>, Error> {
        let Some(marks) = &known.marks else {
            return Ok(None);
        };
        let mark_at = |position| {
            let mark = if has_bit(&marks.deleted, position) {
                Mark::Deleted
            } else {
                Mark::Edited
            };
            has_bit(&marks.touched, position).then_some(mark)
        };
        if let (Some(first), Some(number)) = (known.chunk.first, record.number.exact()) {
            let position = number.checked_sub(first).ok_or(Error::Changed)?;
            return Ok(u32::try_from(position).ok().and_then(mark_at));
        }
        if known.starts.is_none() {
            let positions: Vec<u32> = ones(&marks.touched).collect();
            let records = self.container.pick(&known.chunk, &positions, self.cancel)?;
            if records.len() != positions.len() {
                return Err(Error::Changed);
            }
            let starts = records.iter().map(|record| record.start);
            let marks = positions.into_iter().filter_map(mark_at);
            known.starts = Some(starts.zip(marks).collect());
        }
        let starts = known.starts.as_deref().unwrap_or_default();
        let at = starts.binary_search_by_key(&record.start, |(start, _)| *start);
        Ok(at.ok().map(|at| starts[at].1))
    }

    /// The index has not finished the chunk yet, so all of the record is looked at.
    fn mark_without_chunk(&self, record: &Record) -> Result<Option<Mark>, Error> {
        match self.now(record, Look::Whole) {
            // There are only too many changes in it to open it.
            Err(Error::TooLarge { .. }) => Ok(Some(Mark::Edited)),
            now => Ok(now?.map(|now| now.mark)),
        }
    }
}
