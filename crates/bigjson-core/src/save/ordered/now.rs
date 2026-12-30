//! Records as they look now: what an export asks the pending changes.

use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::{Chunk, Record};
use crate::error::Error;
use crate::overlay::{Current, Inserted, Laid, Look, Mark, Marks, Now, Splice};
use crate::pass::has_bit;
use crate::rows::{Row, RowOf};
use crate::span::Span;

/// The changes of an export, for one chunk after the other.
pub(super) struct Changed<'a> {
    laid: &'a dyn Laid,
    /// The new records that stand before all others.
    first: &'a [Inserted],
    /// The others, by the record that they follow.
    others: &'a [Inserted],
}

impl<'a> Changed<'a> {
    /// `None`: nothing is touched, and nobody has to ask for each chunk.
    pub(super) fn of(laid: &'a dyn Laid, cancel: &Cancel) -> Result<Option<Self>, Error> {
        if laid.is_empty() {
            return Ok(None);
        }
        let new = laid.inserted(cancel)?;
        let (first, others) = new.split_at(new.partition_point(|new| new.after.is_none()));
        Ok(Some(Self {
            laid,
            first,
            others,
        }))
    }

    pub(super) fn first(&self) -> &'a [Inserted] {
        self.first
    }

    /// Those of a chunk without a record.
    pub(super) fn nothing(&self) -> Here<'a> {
        Here {
            laid: self.laid,
            marks: None,
            new: &[],
        }
    }

    /// Those of a chunk. It can read the file, and in memory of its own.
    pub(super) fn in_chunk(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Here<'a>, Error> {
        let before = |at: u64| self.others.partition_point(|new| new.after < Some(at));
        Ok(Here {
            laid: self.laid,
            marks: self.laid.marks(chunk, cancel)?,
            new: &self.others[before(chunk.span.start)..before(chunk.span.end)],
        })
    }
}

/// The changes of a chunk.
pub(super) struct Here<'a> {
    pub(super) laid: &'a dyn Laid,
    marks: Option<Arc<Marks>>,
    /// The new records that follow one of the chunk.
    pub(super) new: &'a [Inserted],
}

impl Here<'_> {
    pub(super) fn is_touched(&self, position: u32) -> bool {
        let marks = self.marks.as_deref();
        marks.is_some_and(|marks| has_bit(&marks.touched, position))
    }

    pub(super) fn is_deleted(&self, position: u32) -> bool {
        let marks = self.marks.as_deref();
        marks.is_some_and(|marks| has_bit(&marks.deleted, position))
    }

    /// Of some records of a chunk that has so many, those that are not marked deleted, and
    /// all others that are touched.
    pub(super) fn with_touched(&self, mut words: Vec<u64>, records: u32) -> Vec<u64> {
        if let Some(marks) = &self.marks {
            for (word, touched) in words.iter_mut().zip(&marks.touched) {
                *word |= touched;
            }
            for (word, deleted) in words.iter_mut().zip(&marks.deleted) {
                *word &= !deleted;
            }
            // A chunk of lines can have more records by now than somebody has seen in it.
            if let (Some(last), used @ 1..) = (words.last_mut(), records % 64) {
                *last &= !(u64::MAX << used);
            }
        }
        words
    }
}

/// How a record looks now. `None`: as in the file. `false`: it holds more changes than can be
/// looked at, so it is like one that is too large to be read.
pub(super) fn look(
    laid: &dyn Laid,
    record: &Record,
    cancel: &Cancel,
) -> Result<(Option<Now>, bool), Error> {
    match laid.now(record, Look::Whole, cancel) {
        Err(Error::TooLarge { .. }) => Ok((laid.now(record, Look::Beginning, cancel)?, false)),
        now => Ok((now?, true)),
    }
}

/// Whether an export has nothing to do with a row that is on the screen.
pub(in crate::save) fn is_left_out(row: &Row) -> bool {
    row.is_kept || row.mark == Some(Mark::Deleted)
}

/// The text of a row that is not as in the file. `None`: it is.
pub(in crate::save) fn text_of(
    row: &Row,
    laid: &dyn Laid,
    cancel: &Cancel,
) -> Result<Option<Current>, Error> {
    match &row.of {
        RowOf::New(new) => Ok(Some(text_of_new(new))),
        RowOf::File(_) if row.mark.is_none() => Ok(None),
        RowOf::File(record) => {
            let now = laid.now(record, Look::Whole, cancel)?;
            Ok(now.map(|now| now.text))
        }
    }
}

/// A text that is in memory, without a copy of it.
pub(super) fn text_of_new(new: &Inserted) -> Current {
    let splice = Splice {
        span: Span::default(),
        text: Arc::clone(&new.text),
    };
    Current::new(Arc::new(Vec::new()), Span::default(), [splice].into())
}
