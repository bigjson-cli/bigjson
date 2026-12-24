//! Answers a condition for a chunk from what the files say about it.

use std::cell::OnceCell;
use std::sync::Arc;

use super::format::{Opened, Piece};
use super::part::{Data, Part, Place};
use super::{FieldIndexes, FieldReader, lock};
use crate::cancel::Cancel;
use crate::column::{Column, Records, Summary};
use crate::cond::{ChunkColumns, Condition};
use crate::container::{Chunk, Container};
use crate::error::Error;
use crate::pass::Answered;

/// The piece of a field about the chunk. The file is opened, so what is read of it
/// belongs together, whatever becomes of the index meanwhile.
struct Slot<'a> {
    place: &'a Place,
    part: &'a Part,
    data: Arc<Data>,
    piece: Piece,
    summary: OnceCell<Option<(Opened, Summary)>>,
    column: OnceCell<Option<Column>>,
}

impl Slot<'_> {
    /// The seal is checked before the summary is read.
    fn opened(&self) -> Option<&(Opened, Summary)> {
        let open = || {
            let opened = self.part.open(self.place, &self.data, &self.piece)?;
            let summary = Summary::read(&opened.summary);
            if summary.is_none() {
                self.part.drop_piece(&self.data, &self.piece);
            }
            Some((opened, summary?))
        };
        self.summary.get_or_init(open).as_ref()
    }

    /// The hash of the body, which the seal vouches for, is checked before the column
    /// is read.
    fn column(&self) -> Option<&Column> {
        let read = || {
            let (opened, _) = self.opened()?;
            let body = self.part.body(self.place, &self.data, opened)?;
            let column = Column::read(self.piece.records, &body);
            if column.is_none() {
                self.part.drop_piece(&self.data, &self.piece);
            }
            column
        };
        self.column.get_or_init(read).as_ref()
    }

    /// Whether something of it was asked for and could not be read.
    fn is_damaged(&self) -> bool {
        matches!(self.summary.get(), Some(None)) || matches!(self.column.get(), Some(None))
    }
}

/// The parts about one chunk.
struct Columns<'a> {
    records: Records,
    first: Option<u64>,
    /// For each field of the plan's list.
    slots: Vec<Option<Slot<'a>>>,
}

impl ChunkColumns for Columns<'_> {
    fn records(&self) -> &Records {
        &self.records
    }

    fn first(&self) -> Option<u64> {
        self.first
    }

    fn summary(&self, field: usize) -> Result<Option<&Summary>, Error> {
        let slot = self.slots.get(field).and_then(Option::as_ref);
        Ok(slot.and_then(Slot::opened).map(|(_, summary)| summary))
    }

    fn column(&self, field: usize) -> Result<Option<&Column>, Error> {
        let slot = self.slots.get(field).and_then(Option::as_ref);
        Ok(slot.and_then(Slot::column))
    }
}

/// The records part of a chunk.
fn records_of(place: &Place, part: &Part, data: &Arc<Data>, piece: &Piece) -> Option<Records> {
    let opened = part.open(place, data, piece)?;
    let body = part.body(place, data, &opened)?;
    let records = Records::read(piece.span.start, &body);
    let records = records.filter(|records| records.len() == piece.records);
    if records.is_none() {
        part.drop_piece(data, piece);
    }
    records
}

impl FieldReader {
    /// For [`RecordTest::whole_chunk`](crate::pass::RecordTest::whole_chunk). `None`
    /// when the chunk is not in the indexes, or what is there is damaged. It never
    /// gives an error for the index files: they only save time.
    ///
    /// `condition` is the one that the reader was made for.
    ///
    /// # Errors
    ///
    /// Those of [`RecordTest::whole_chunk`](crate::pass::RecordTest::whole_chunk) that
    /// are not about the index files: [`Error::Cancelled`] soon after `cancel` is set,
    /// and those of `container`. [`Error::Fault`] when `condition` reads something else
    /// than the one of the reader.
    pub fn answer(
        &self,
        condition: &Condition,
        container: &dyn Container,
        chunk: &Chunk,
        cancel: &Cancel,
    ) -> Result<Option<Answered>, Error> {
        if *condition.reads() != self.reads {
            return Err(Error::Fault);
        }
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        // Asked first: the file can grow meanwhile.
        let end = container.extent().span.end;
        let indexes: &FieldIndexes = &self.indexes;
        let place = &indexes.place;
        let mut slots: Vec<Option<Slot<'_>>> = Vec::new();
        slots.resize_with(self.parts.len(), || None);
        for &field in self.plan.fields() {
            slots[field] = self.parts[field]
                .believed(place, chunk)
                .map(|(data, piece)| Slot {
                    place,
                    part: &self.parts[field],
                    data,
                    piece,
                    summary: OnceCell::new(),
                    column: OnceCell::new(),
                });
        }
        if slots.iter().all(Option::is_none) {
            return Ok(None);
        }
        let Some(records_part) = lock(&indexes.parts).records.clone() else {
            return Ok(None);
        };
        let Some((data, piece)) = records_part.believed(place, chunk) else {
            return Ok(None);
        };
        let Some(records) = records_of(place, &records_part, &data, &piece) else {
            return Ok(None);
        };
        for slot in &mut slots {
            // One of the two is about something else, and nobody knows which. The next
            // build writes both.
            if let Some(other) = slot.take_if(|slot| slot.piece.records != piece.records) {
                other.part.drop_piece(&other.data, &other.piece);
                records_part.drop_piece(&data, &piece);
            }
        }
        let columns = Columns {
            records,
            first: chunk.first,
            slots,
        };
        let decided = condition.on_columns(&self.plan, &columns, cancel)?;
        if columns.slots.iter().flatten().all(Slot::is_damaged) {
            // Nothing was decided from an index.
            return Ok(None);
        }
        let Columns { records, .. } = columns;
        let last = records.starts().last().zip(records.sizes().last());
        let last_end = last.map(|(start, size)| start + size);
        let is_needed = |words: &[u64]| words.iter().any(|&word| word != 0);
        Ok(Some(Answered {
            records: records.len(),
            starts: if is_needed(&decided.matches) || is_needed(&decided.open) {
                records.starts().to_vec()
            } else {
                Vec::new()
            },
            matches: decided.matches,
            open: decided.open,
            valid: records.valid().to_vec(),
            // Lines that are kept have a line end. Only a document that is one value has
            // such a chunk here.
            is_open_ended: last_end.is_some_and(|last| last >= end),
        }))
    }
}
