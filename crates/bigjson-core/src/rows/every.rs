//! The rows that an export writes.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::{Container, Direction, End, Place, Query, Record};
use crate::error::Error;
use crate::overlay::{Laid, Mark};
use crate::pass::Filtered;
use crate::rows::mark::{Known, Over};
use crate::rows::search::listed_new;
use crate::rows::window::{file_row, new_row};
use crate::rows::{Row, RowsInOrder};
use crate::save::Matching;

/// Most rows in one part.
const ROWS_IN_A_PART: usize = 1_024;

/// The records of the file with the new ones between them.
pub(super) struct Merged {
    container: Arc<dyn Container>,
    laid: Arc<dyn Laid>,
    files: Box<dyn Matching>,
    /// Those that come next. Not all of them were given.
    found: VecDeque<Record>,
    is_end: bool,
    news: News,
    /// How many new ones were given.
    given: usize,
    known: Known,
}

/// Which new records there are.
enum News {
    Every,
    /// Those at these places among all.
    Some(Vec<usize>),
    /// They could not be tested. The reason is told once.
    Unknown(Option<Error>),
}

impl Merged {
    pub fn every(container: Arc<dyn Container>, laid: Arc<dyn Laid>) -> Self {
        let files = Every {
            from: Place::Offset(0),
            is_first: true,
            container: Arc::clone(&container),
        };
        Self::new(container, laid, Box::new(files), News::Every)
    }

    pub fn matching(filtered: &Filtered) -> Self {
        let (container, laid) = filtered.over();
        let news = match laid
            .inserted(&Cancel::new())
            .and_then(|inserted| listed_new(filtered, inserted, &Cancel::new()))
        {
            Ok(listed) => {
                let counted = listed.into_iter().filter(|(_, is_kept)| !is_kept);
                News::Some(counted.map(|(at, _)| at).collect())
            }
            Err(error) => News::Unknown(Some(error)),
        };
        let files = Box::new(filtered.in_order());
        Self::new(Arc::clone(container), Arc::clone(laid), files, news)
    }

    fn new(
        container: Arc<dyn Container>,
        laid: Arc<dyn Laid>,
        files: Box<dyn Matching>,
        news: News,
    ) -> Self {
        Self {
            container,
            laid,
            files,
            found: VecDeque::new(),
            is_end: false,
            news,
            given: 0,
            known: Known::default(),
        }
    }
}

impl RowsInOrder for Merged {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Row>>, Error> {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if let News::Unknown(reason) = &mut self.news {
            // When the pass has ended, the records of the file tell why each time.
            let reason = reason.take();
            return Err(match reason {
                Some(reason) => reason,
                None => self.files.next(cancel).err().unwrap_or(Error::Fault),
            });
        }
        let laid = Arc::clone(&self.laid);
        let over = Over {
            container: &*self.container,
            laid: &*laid,
            cancel,
        };
        let inserted = laid.inserted(cancel)?;
        let is_untouched = laid.is_empty();
        let mut rows = Vec::new();
        // They move on only when all has been read.
        let (mut given, mut taken) = (self.given, 0);
        while rows.len() < ROWS_IN_A_PART {
            let new = match &self.news {
                News::Every => inserted.get(given),
                News::Some(all) => all.get(given).map(|at| &inserted[*at]),
                News::Unknown(_) => None,
            };
            let record = self.found.get(taken);
            let next_new = new
                .filter(|new| record.map_or(self.is_end, |record| new.after < Some(record.start)));
            if let Some(new) = next_new {
                rows.push(new_row(new));
                given += 1;
            } else if let Some(record) = record {
                let mark = if is_untouched {
                    None
                } else {
                    over.mark_in_chunk(record, &mut self.known)?
                };
                if mark != Some(Mark::Deleted) {
                    rows.push(Row {
                        mark,
                        ..file_row(*record)
                    });
                }
                taken += 1;
            } else if self.is_end || !rows.is_empty() {
                break;
            } else {
                match self.files.next(cancel)? {
                    Some(records) => self.found.extend(records),
                    None => self.is_end = true,
                }
            }
        }
        self.found.drain(..taken);
        self.given = given;
        Ok((!rows.is_empty()).then_some(rows))
    }
}

/// All records of a container.
struct Every {
    container: Arc<dyn Container>,
    from: Place,
    is_first: bool,
}

impl Matching for Every {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        let query = Query {
            from: self.from,
            direction: Direction::Forward,
            count: ROWS_IN_A_PART,
            inclusive: self.is_first,
        };
        let found = match self.container.records(&query, cancel) {
            // The last record was there, so this is not the same file.
            Err(Error::BadId { .. }) => return Err(Error::Changed),
            found => found?,
        };
        let Some(last) = found.records.last() else {
            return match found.end {
                End::End => Ok(None),
                // Its index was complete.
                End::More | End::Pending => Err(Error::Changed),
            };
        };
        self.from = Place::Record(last.start);
        self.is_first = false;
        Ok(Some(found.records))
    }
}
