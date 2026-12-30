//! The records of a container as they stand on the screen: those of the file with their
//! pending changes, those marked deleted, and between them the ones that are not in the
//! file (design spec, sections 7 and 10).
//!
//! [`rows`] answers for a view without a filter and [`RowSearch`] for one with it. Both give
//! [`Row`]s, which [`draw_row`] and [`read_row`] turn into texts. [`every_row`] and
//! [`matching_rows`] give the rows of an export.
//!
//! On the screen each record of the file is followed by the new ones that name it, and the
//! new ones that name none stand before all.
//!
//! # For the caller
//!
//! - **No function of this module is called under a lock of the server.** All of them read the
//!   file, but for [`RowSearch::checked`], and can wait: for a place in memory when a record is
//!   above [`LONG_RECORD_ABOVE_BYTES`](crate::limits::LONG_RECORD_ABOVE_BYTES), and in
//!   [`matching_rows`] for the pass.
//! - [`RowSearch::new`] and [`matching_rows`] test the new records on the thread of the caller
//!   when the pass has not come to them. So this thread has a stack of
//!   [`STACK_BYTES`](crate::cond::STACK_BYTES), and there is one [`RowSearch`] for each
//!   question, however many parts its answer has.
//! - **All calls about one answer get the same `laid`**, and the rows that it gave. That is a
//!   moment that never changes, so an answer never mixes two states.
//! - **A new record can be gone** at the next moment: it was reverted, or undone, or with a
//!   filter it does not match any more and was not listed long enough to be kept, because the
//!   next change came before the pass had looked. Only in the first two cases a question that
//!   starts at it ends with [`Error::BadId`]; a row that is still there and not listed is a
//!   good place to start from. The answer to `BadId` is to ask again from the record that the
//!   id names, with [`Place::Record`], or from the start of the container when it names none.
//!
//! | Module | Does |
//! |---|---|
//! | `place` | Where new records stand, and to which row a place leads |
//! | `window` | The rows of a view without a filter |
//! | `search` | Those of one with it |
//! | `every` | Those that an export writes |
//! | `text` | The texts of rows |
//! | `mark` | What the changes have done to a record, and the places for long ones |

use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::{Container, Direction, End, Place, Record};
use crate::doc::{Drawn, Opened};
use crate::error::Error;
use crate::overlay::{Inserted, Laid, Mark};
use crate::pass::Filtered;
use crate::path::PathStep;
use crate::record::RecordId;

mod every;
mod mark;
mod place;
mod search;
#[cfg(test)]
mod tests;
mod text;
mod window;

use every::Merged;
use mark::Over;
use search::InRows;

/// A record on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// What it is.
    pub of: RowOf,
    /// `None`: it is as in the file.
    pub mark: Option<Mark>,
    /// It no longer matches the filter, and stays listed because it was changed since the
    /// filter was applied.
    pub is_kept: bool,
}

/// See [`Row`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowOf {
    /// A record of the file.
    File(Record),
    /// One that is not in it.
    New(Inserted),
}

impl Row {
    /// Its id.
    #[must_use]
    pub fn id(&self) -> RecordId {
        match &self.of {
            RowOf::File(record) => record.id(),
            RowOf::New(new) => new.id,
        }
    }
}

/// Where to start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowPlace {
    /// As for a container. [`Place::Record`] and [`Place::Number`] lead to a record of the
    /// file. [`Place::Offset`] can lead to a new one: at the start of the container or before
    /// it to the first row, and behind the start of the last record to the last row. In a
    /// container without records of the file each offset and number leads to the first row,
    /// whichever way the question goes.
    File(Place),
    /// At a record that is not in the file.
    New(RecordId),
}

/// A question for neighbouring rows, as [`Query`](crate::container::Query).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowQuery {
    /// Where to start.
    pub from: RowPlace,
    /// Which way.
    pub direction: Direction,
    /// Most rows in the answer.
    pub count: usize,
    /// Whether the one at `from` may be in it.
    pub inclusive: bool,
}

/// The answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundRows {
    /// In the order on the screen, in both directions.
    pub rows: Vec<Row>,
    /// What lies further that way.
    pub end: End,
}

/// The rows of a view without a filter.
///
/// An answer can hold fewer rows than asked for, as that of [`Container::records`]: then `end`
/// is [`End::More`], and the caller asks again from the last row, whatever it is.
/// [`End::End`] is only said when nothing follows. [`End::Pending`]: the index has to go on.
/// New records are given without a copy of their texts, and a window costs what is in it,
/// however many new records stand at its place. Only when these were put in without any order,
/// the ids there are looked through for the one that is named.
///
/// The mark of a record whose end the index has not found says only what lies in its first
/// [`DRAW_CHECK_MAX_BYTES`](crate::limits::DRAW_CHECK_MAX_BYTES).
///
/// # Errors
///
/// Those of [`Container::records`], [`Laid::now`] and [`Laid::marks`]. [`Error::BadId`] also
/// for a new record that is not there any more.
pub fn rows(
    container: &dyn Container,
    laid: &dyn Laid,
    query: &RowQuery,
    cancel: &Cancel,
) -> Result<FoundRows, Error> {
    let over = Over {
        container,
        laid,
        cancel,
    };
    window::rows(over, query)
}

/// The rows of a view with a filter, one after the other: records that match, those marked
/// deleted that match, and those that are only kept.
pub struct RowSearch(InRows);

impl RowSearch {
    /// From the row on to which `from` leads, which need not match and need not be listed.
    ///
    /// Here [`Place::Offset`] means what it does in [`Filtered::search`]: going forward what
    /// starts at or behind it, going backward what starts at or before it. At the start of the
    /// container the new records there are among it. A caller who wants the row that [`rows`]
    /// leads to, such as for a fraction, asks that for one row, and starts here at its id.
    ///
    /// It can test the new records, on this thread: see [the module](self). So it is called
    /// once for each question.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] when `cancel` is set while it does that.
    /// [`Error::BadId`] for a new record that is not there any more. [`Error::Fault`] for
    /// [`Place::Number`]: only [`rows`] knows numbers. With new records also why the pass has
    /// ended.
    pub fn new(
        filtered: &Filtered,
        from: RowPlace,
        direction: Direction,
        inclusive: bool,
        cancel: &Cancel,
    ) -> Result<Self, Error> {
        InRows::new(filtered, from, direction, inclusive, cancel).map(Self)
    }

    /// The next rows, at most `most`, as [`Search::next`](crate::pass::Search::next): it does
    /// not wait for the pass. [`End::Pending`] when that has to go on. There can be rows also
    /// with `Pending` and `End`.
    ///
    /// A new row is given when all records of the file before it are tested, because one of
    /// them could stand between. After an error the search is where it was before.
    ///
    /// # Errors
    ///
    /// Those of [`Search::next`](crate::pass::Search::next), [`Laid::now`] and
    /// [`Laid::marks`].
    pub fn next(&mut self, most: usize, cancel: &Cancel) -> Result<FoundRows, Error> {
        self.0.next(most, cancel)
    }

    /// As [`Search::checked`](crate::pass::Search::checked). 0 when no record of the file lies
    /// that way.
    #[must_use]
    pub fn checked(&self) -> u64 {
        self.0.checked()
    }
}

/// A row as it is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawnRow {
    /// Its text as it looks now, its size and its name.
    pub drawn: Drawn,
    /// The ways to what was changed. An empty one: all of it.
    pub changed: Vec<Vec<PathStep>>,
}

/// Makes the text of a row, as [`draw`](crate::doc::draw) does for a record of the file: with
/// the same limits, of the text as it looks now. The name of a member is the new one. A record
/// that is marked deleted has the text that it had then.
///
/// `row` is one that was made with the same `laid`: what has no mark is drawn without a further
/// look at the changes.
///
/// Of a record above [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES), and
/// of one with more than [`CURRENT_SPLICES_MAX`](crate::limits::CURRENT_SPLICES_MAX) changes,
/// only those in its first [`DRAW_CHECK_MAX_BYTES`](crate::limits::DRAW_CHECK_MAX_BYTES) are
/// looked at. `changed` names only these, the size can be that in the file, and the text ends
/// before a place where another change could be missing.
///
/// `changed` is empty for a new record: all of it is new. For names that an object has more
/// than once a way leads to the last member with that name.
///
/// # Errors
///
/// Those of [`draw`](crate::doc::draw) and of [`Laid::now`], but never for too many changes.
pub fn draw_row(
    container: &dyn Container,
    laid: &dyn Laid,
    row: &Row,
    whole: bool,
    cancel: &Cancel,
) -> Result<DrawnRow, Error> {
    let over = Over {
        container,
        laid,
        cancel,
    };
    text::draw(over, row, whole)
}

/// Opens a row, or a value in it, as [`read_value`](crate::doc::read_value) does. `path` goes
/// through the record as it looks now, and so do the ways of the stubs in an outline.
///
/// # Errors
///
/// Those of [`read_value`](crate::doc::read_value) and of [`Laid::now`]: also
/// [`Error::TooLarge`] for a record with more than
/// [`CURRENT_SPLICES_MAX`](crate::limits::CURRENT_SPLICES_MAX) changes.
pub fn read_row(
    container: &dyn Container,
    laid: &dyn Laid,
    row: &Row,
    path: &[PathStep],
    full: bool,
    cancel: &Cancel,
) -> Result<Opened, Error> {
    let over = Over {
        container,
        laid,
        cancel,
    };
    text::read(over, row, path, full)
}

/// The records that an export writes: without those that are marked deleted or only kept,
/// with the new ones at their places.
pub trait RowsInOrder {
    /// The next ones, at least one. `None` after the last.
    ///
    /// # Errors
    ///
    /// Those of [`Matching::next`](crate::save::Matching::next).
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Row>>, Error>;
}

/// All of a container whose records can all be asked for: its index is complete.
///
/// It gives [`Error::Changed`] when a record is not where it was. After an error it goes on
/// where it was.
#[must_use]
pub fn every_row(container: Arc<dyn Container>, laid: Arc<dyn Laid>) -> Box<dyn RowsInOrder> {
    Box::new(Merged::every(container, laid))
}

/// Those that match. It waits for the pass, as [`Filtered::in_order`] does.
///
/// It can test the new records, on this thread and without a signal to stop it: see
/// [the module](self). What goes wrong with that is told by the first
/// [`next`](RowsInOrder::next).
#[must_use]
pub fn matching_rows(filtered: &Filtered) -> Box<dyn RowsInOrder> {
    Box::new(Merged::matching(filtered))
}
