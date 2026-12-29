//! The rows of a view without a filter.

use std::ops::Range;

use crate::container::{Direction, End, Found, Place, Query, Record};
use crate::error::Error;
use crate::overlay::{Inserted, Mark};
use crate::rows::mark::{Known, Over};
use crate::rows::place::{Lead, behind, index_of, lead};
use crate::rows::{FoundRows, Row, RowOf, RowPlace, RowQuery};

pub(super) fn rows(over: Over<'_>, query: &RowQuery) -> Result<FoundRows, Error> {
    let inserted = over.laid.inserted();
    if let RowPlace::New(id) = query.from {
        index_of(inserted, id)?;
    }
    if query.count == 0 {
        return Ok(FoundRows {
            rows: Vec::new(),
            end: End::More,
        });
    }
    let mut found = match query.from {
        RowPlace::File(from) if inserted.is_empty() => {
            let window = Window::new(over, query);
            let found = window.ask(from, query.inclusive)?;
            FoundRows {
                rows: found.records.into_iter().map(file_row).collect(),
                end: found.end,
            }
        }
        from => match lead(over.container, inserted, from, over.cancel)? {
            None => FoundRows {
                rows: Vec::new(),
                end: End::Pending,
            },
            Some(lead) => Window::new(over, query).with_new(lead)?,
        },
    };
    if !over.laid.is_empty() {
        let mut known = Known::default();
        for row in &mut found.rows {
            if let RowOf::File(record) = &row.of {
                row.mark = over.mark(record, &mut known)?;
            }
        }
    }
    Ok(found)
}

pub(super) fn file_row(record: Record) -> Row {
    Row {
        of: RowOf::File(record),
        mark: None,
        is_kept: false,
    }
}

pub(super) fn new_row(new: &Inserted) -> Row {
    Row {
        of: RowOf::New(new.clone()),
        mark: Some(Mark::Inserted),
        is_kept: false,
    }
}

/// A window that is being filled, from its start outwards.
struct Window<'a> {
    over: Over<'a>,
    inserted: &'a [Inserted],
    query: &'a RowQuery,
    rows: Vec<Row>,
}

impl<'a> Window<'a> {
    fn new(over: Over<'a>, query: &'a RowQuery) -> Self {
        Self {
            over,
            inserted: over.laid.inserted(),
            query,
            rows: Vec::new(),
        }
    }

    fn left(&self) -> usize {
        self.query.count - self.rows.len()
    }

    /// As many records of the file as have room.
    fn ask(&self, from: Place, inclusive: bool) -> Result<Found, Error> {
        let query = Query {
            from,
            direction: self.query.direction,
            count: self.left(),
            inclusive,
        };
        self.over.container.records(&query, self.over.cancel)
    }

    /// Takes new records, as many as have room. `false`: some are left.
    fn take(&mut self, news: Range<usize>) -> bool {
        let is_all = news.len() <= self.left();
        let count = news.len().min(self.left());
        let news = &self.inserted[news];
        match self.query.direction {
            Direction::Forward => self.rows.extend(news[..count].iter().map(new_row)),
            Direction::Backward => {
                let news = news[news.len() - count..].iter().rev();
                self.rows.extend(news.map(new_row));
            }
        }
        is_all
    }

    fn with_new(mut self, lead: Lead) -> Result<FoundRows, Error> {
        let end = match self.query.direction {
            Direction::Forward => self.forward(lead)?,
            Direction::Backward => {
                let end = self.backward(lead)?;
                self.rows.reverse();
                end
            }
        };
        Ok(FoundRows {
            rows: self.rows,
            end,
        })
    }

    fn forward(&mut self, lead: Lead) -> Result<End, Error> {
        let inclusive = self.query.inclusive;
        let (news, from, inclusive) = match lead {
            Lead::File(start) if inclusive => (0..0, Place::Record(start), true),
            Lead::File(start) => {
                let news = behind(self.inserted, Some(start));
                (news, Place::Record(start), false)
            }
            Lead::New(at) => {
                let after = self.inserted[at].after;
                let news = at + usize::from(!inclusive)..behind(self.inserted, after).end;
                match after {
                    Some(start) => (news, Place::Record(start), false),
                    None => (news, Place::Offset(0), true),
                }
            }
        };
        self.take(news);
        // What follows is not asked for when there is no room for it.
        if self.left() == 0 {
            return Ok(End::More);
        }
        let found = self.ask(from, inclusive)?;
        for record in &found.records {
            if self.left() == 0 {
                return Ok(End::More);
            }
            self.rows.push(file_row(*record));
            if !self.take(behind(self.inserted, Some(record.start))) {
                return Ok(End::More);
            }
        }
        Ok(found.end)
    }

    fn backward(&mut self, lead: Lead) -> Result<End, Error> {
        let inclusive = self.query.inclusive;
        // Behind the record from which this starts there are new ones that lie the other way,
        // or that were taken already.
        let (from, inclusive, mut is_first) = match lead {
            Lead::File(start) => (start, inclusive, inclusive),
            Lead::New(at) => {
                let after = self.inserted[at].after;
                let news = behind(self.inserted, after).start..at + usize::from(inclusive);
                let is_all = self.take(news);
                match after {
                    Some(start) if self.left() > 0 => (start, true, true),
                    None if is_all => return Ok(End::End),
                    _ => return Ok(End::More),
                }
            }
        };
        let found = self.ask(Place::Record(from), inclusive)?;
        for record in found.records.iter().rev() {
            if !std::mem::take(&mut is_first)
                && !self.take(behind(self.inserted, Some(record.start)))
            {
                return Ok(End::More);
            }
            if self.left() == 0 {
                return Ok(End::More);
            }
            self.rows.push(file_row(*record));
        }
        if found.end == End::End && !self.take(behind(self.inserted, None)) {
            return Ok(End::More);
        }
        Ok(found.end)
    }
}
