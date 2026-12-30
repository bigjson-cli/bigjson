//! The rows of a view with a filter.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::{Container, Direction, End, Place, Record};
use crate::error::Error;
use crate::overlay::{Inserted, Laid};
use crate::pass::{Filtered, Search};
use crate::record::RecordId;
use crate::rows::mark::{Known, Over};
use crate::rows::place::{behind, index_of};
use crate::rows::window::{file_row, new_row};
use crate::rows::{FoundRows, Row, RowPlace};

/// The new records that a view lists, by their places among all, each with whether it is only
/// kept.
pub(super) fn listed_new(
    filtered: &Filtered,
    inserted: &[Inserted],
    cancel: &Cancel,
) -> Result<Vec<(usize, bool)>, Error> {
    if inserted.is_empty() {
        return Ok(Vec::new());
    }
    let listed = filtered.new_rows(cancel)?;
    // Both are in the order on the screen.
    let mut listed = listed.into_iter().peekable();
    let all = inserted.iter().enumerate();
    let listed = all.filter_map(|(at, new)| {
        let is_it = |(id, _): &(RecordId, bool)| *id == new.id;
        listed.next_if(is_it).map(|(_, is_kept)| (at, is_kept))
    });
    Ok(listed.collect())
}

pub(super) struct InRows {
    container: Arc<dyn Container>,
    laid: Arc<dyn Laid>,
    direction: Direction,
    /// `None`: no record of the file lies that way.
    search: Option<Search>,
    /// What the search has said last.
    end: End,
    /// The records that the search has found and that have not been given.
    found: VecDeque<Record>,
    /// The listed new ones that lie that way, the next one first.
    news: Vec<(usize, bool)>,
    at: At,
}

#[derive(Clone, Copy)]
struct At {
    /// How many of the new ones were given.
    new: usize,
    /// How many of those in `found` were.
    file: usize,
    /// New ones that name this record directly follow what was given last. So nothing that
    /// the search has not found yet can stand before them.
    follows: Option<Option<u64>>,
}

impl InRows {
    pub fn new(
        filtered: &Filtered,
        from: RowPlace,
        direction: Direction,
        inclusive: bool,
        cancel: &Cancel,
    ) -> Result<Self, Error> {
        let (container, laid) = filtered.over();
        let inserted = laid.inserted(cancel)?;
        let is_forward = direction == Direction::Forward;
        // The first new one behind the place, where the search starts, and what follows.
        let (border, search, follows) = match from {
            RowPlace::New(id) => {
                let at = index_of(inserted, id)?;
                let after = inserted[at].after;
                let border = at + usize::from(is_forward != inclusive);
                let search = match after {
                    Some(start) => Some((start, !is_forward)),
                    None => is_forward.then_some((0, true)),
                };
                (border, search, Some(after))
            }
            RowPlace::File(Place::Number(_)) => return Err(Error::Fault),
            RowPlace::File(from @ (Place::Offset(start) | Place::Record(start))) => {
                let is_offset = matches!(from, Place::Offset(_));
                let is_top =
                    is_forward && inclusive && is_offset && start <= container.extent().span.start;
                let border = if is_top {
                    0
                } else {
                    behind(inserted, Some(start)).start
                };
                let follows = match (is_top, is_forward && !inclusive) {
                    (true, _) => Some(None),
                    (_, true) => Some(Some(start)),
                    _ => None,
                };
                (border, Some((start, inclusive)), follows)
            }
        };
        let mut news = listed_new(filtered, inserted, cancel)?;
        let border = news.partition_point(|(at, _)| *at < border);
        if is_forward {
            news.drain(..border);
        } else {
            news.truncate(border);
            news.reverse();
        }
        let search = search.map(|(from, inclusive)| filtered.search(from, direction, inclusive));
        Ok(Self {
            container: Arc::clone(container),
            laid: Arc::clone(laid),
            direction,
            end: if search.is_some() {
                End::More
            } else {
                End::End
            },
            search,
            found: VecDeque::new(),
            news,
            at: At {
                new: 0,
                file: 0,
                follows,
            },
        })
    }

    pub fn next(&mut self, most: usize, cancel: &Cancel) -> Result<FoundRows, Error> {
        let mut rows: Vec<Row> = Vec::new();
        let mut known = Known::default();
        let laid = Arc::clone(&self.laid);
        let inserted = laid.inserted(cancel)?;
        // It moves on only when all has been read.
        let mut at = self.at;
        let end = loop {
            let new = self.news.get(at.new).copied();
            let new = new.map(|(index, is_kept)| (&inserted[index], is_kept));
            let record = self.found.get(at.file).copied();
            let is_end = self.end == End::End;
            if rows.len() == most {
                let is_all = is_end && new.is_none() && record.is_none();
                break if is_all { End::End } else { End::More };
            }
            let next_new = new.filter(|(new, _)| {
                at.follows == Some(new.after)
                    || record.map_or(is_end, |record| self.comes_first(new, &record))
            });
            if let Some((new, is_kept)) = next_new {
                rows.push(Row {
                    is_kept,
                    ..new_row(new)
                });
                at.new += 1;
                at.follows = Some(new.after);
            } else if let Some(record) = record {
                rows.push(self.row(record, &mut known, cancel)?);
                at.file += 1;
                let is_forward = self.direction == Direction::Forward;
                at.follows = is_forward.then_some(Some(record.start));
            } else if is_end {
                break End::End;
            } else if !self.look(most - rows.len(), cancel)? {
                break self.end;
            }
        };
        self.found.drain(..at.file);
        self.at = At { file: 0, ..at };
        if self.direction == Direction::Backward {
            rows.reverse();
        }
        Ok(FoundRows { rows, end })
    }

    /// Whether a new record comes before one of the file on the way.
    fn comes_first(&self, new: &Inserted, record: &Record) -> bool {
        match self.direction {
            Direction::Forward => new.after < Some(record.start),
            Direction::Backward => new.after >= Some(record.start),
        }
    }

    fn row(&self, record: Record, known: &mut Known, cancel: &Cancel) -> Result<Row, Error> {
        let mark = if self.laid.is_empty() {
            None
        } else {
            let over = Over {
                container: &*self.container,
                laid: &*self.laid,
                cancel,
            };
            over.mark(&record, known)?
        };
        let search = self.search.as_ref();
        Ok(Row {
            mark,
            is_kept: search.is_some_and(|search| search.is_kept(&record)),
            ..file_row(record)
        })
    }

    /// Asks the search. `false`: there is nothing to go on with now.
    fn look(&mut self, most: usize, cancel: &Cancel) -> Result<bool, Error> {
        let Some(search) = &mut self.search else {
            return Ok(false);
        };
        let found = search.next(most, cancel)?;
        self.end = found.end;
        let is_new = !found.records.is_empty();
        match self.direction {
            Direction::Forward => self.found.extend(found.records),
            Direction::Backward => self.found.extend(found.records.into_iter().rev()),
        }
        Ok(is_new || self.end == End::End)
    }

    pub fn checked(&self) -> u64 {
        self.search.as_ref().map_or(0, Search::checked)
    }
}
