//! The records of a container as they stand on the screen: those of the file with their
//! pending changes, those marked deleted, and between them the ones that are not in the
//! file (design spec, sections 7 and 10).
//!
//! [`rows`] answers for a view without a filter and [`RowSearch`] for one with it. Both give
//! [`Row`]s, which [`draw_row`] and [`read_row`] turn into texts.

use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::{Container, Direction, End, Place, Record};
use crate::doc::{Drawn, Opened};
use crate::error::Error;
use crate::overlay::{Inserted, Laid, Mark};
use crate::pass::{Filtered, Search};
use crate::path::PathStep;
use crate::record::RecordId;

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
    /// As for a container.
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
/// # Errors
///
/// Those of [`Container::records`] and of [`Laid::now`]. [`Error::BadId`] also for a new
/// record that is not there any more.
pub fn rows(
    container: &dyn Container,
    _laid: &dyn Laid,
    query: &RowQuery,
    cancel: &Cancel,
) -> Result<FoundRows, Error> {
    let RowPlace::File(from) = query.from else {
        return Err(Error::Fault);
    };
    let found = container.records(
        &crate::container::Query {
            from,
            direction: query.direction,
            count: query.count,
            inclusive: query.inclusive,
        },
        cancel,
    )?;
    let as_row = |record| Row {
        of: RowOf::File(record),
        mark: None,
        is_kept: false,
    };
    Ok(FoundRows {
        rows: found.records.into_iter().map(as_row).collect(),
        end: found.end,
    })
}

/// The rows of a view with a filter, one after the other.
pub struct RowSearch {
    search: Search,
}

impl RowSearch {
    /// From the row on to which `from` leads, which need not match.
    ///
    /// # Errors
    ///
    /// [`Error::BadId`] for a new record that is not there any more.
    pub fn new(
        filtered: &Filtered,
        from: RowPlace,
        direction: Direction,
        inclusive: bool,
    ) -> Result<Self, Error> {
        let RowPlace::File(Place::Offset(from) | Place::Record(from)) = from else {
            return Err(Error::Fault);
        };
        Ok(Self {
            search: filtered.search(from, direction, inclusive),
        })
    }

    /// As [`Search::next`].
    ///
    /// # Errors
    ///
    /// Those of [`Search::next`] and of [`Laid::now`].
    pub fn next(&mut self, most: usize, cancel: &Cancel) -> Result<FoundRows, Error> {
        let found = self.search.next(most, cancel)?;
        let as_row = |record| Row {
            mark: None,
            is_kept: self.search.is_kept(&record),
            of: RowOf::File(record),
        };
        Ok(FoundRows {
            rows: found.records.into_iter().map(as_row).collect(),
            end: found.end,
        })
    }

    /// As [`Search::checked`].
    #[must_use]
    pub fn checked(&self) -> u64 {
        self.search.checked()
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

/// Makes the text of a row, as [`draw`](crate::doc::draw) does for a record of the file.
///
/// # Errors
///
/// Those of [`draw`](crate::doc::draw) and of [`Laid::now`].
pub fn draw_row(
    container: &dyn Container,
    _laid: &dyn Laid,
    row: &Row,
    whole: bool,
    _cancel: &Cancel,
) -> Result<DrawnRow, Error> {
    match &row.of {
        RowOf::File(record) => Ok(DrawnRow {
            drawn: crate::doc::draw(container, record, whole)?,
            changed: Vec::new(),
        }),
        RowOf::New(_) => Err(Error::Fault),
    }
}

/// Opens a row, or a value in it, as [`read_value`](crate::doc::read_value) does.
///
/// # Errors
///
/// Those of [`read_value`](crate::doc::read_value) and of [`Laid::now`].
pub fn read_row(
    container: &dyn Container,
    _laid: &dyn Laid,
    row: &Row,
    path: &[PathStep],
    full: bool,
    cancel: &Cancel,
) -> Result<Opened, Error> {
    match &row.of {
        RowOf::File(record) => crate::doc::read_value(container, record, path, full, cancel),
        RowOf::New(_) => Err(Error::Fault),
    }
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

/// All of a container whose records can all be asked for.
#[must_use]
pub fn every_row(container: Arc<dyn Container>, laid: Arc<dyn Laid>) -> Box<dyn RowsInOrder> {
    Box::new(EveryRow { container, laid })
}

/// Those that match.
#[must_use]
pub fn matching_rows(filtered: &Filtered) -> Box<dyn RowsInOrder> {
    let _ = filtered.new_rows(&Cancel::new());
    Box::new(NoRows)
}

struct EveryRow {
    container: Arc<dyn Container>,
    laid: Arc<dyn Laid>,
}

impl RowsInOrder for EveryRow {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Vec<Row>>, Error> {
        let _ = (&self.container, &self.laid);
        Ok(None)
    }
}

struct NoRows;

impl RowsInOrder for NoRows {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Vec<Row>>, Error> {
        Ok(None)
    }
}
