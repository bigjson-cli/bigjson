//! Finding the matches around a place, and all of them.

use std::collections::HashSet;
use std::sync::{Arc, PoisonError};

use super::state::{Cursor, Here, Wish};
use super::{CONTAINER_CHECK_INTERVAL, Filtered, Passes, guarded, leave};
use crate::cancel::Cancel;
use crate::container::{Chunk, Container, Direction, End, Found, Record};
use crate::error::Error;
use crate::save::Matching;

/// Most records in one answer of [`InOrder`].
const IN_ORDER_RECORDS: usize = 1_024;

/// A search. Its wish ends when it is dropped.
pub struct Search {
    passes: Arc<Passes>,
    container: Arc<dyn Container>,
    pass: u64,
    wish: u64,
    from: u64,
    direction: Direction,
    inclusive: bool,
    /// Where those start that it has found and that are only kept.
    kept: HashSet<u64>,
}

impl Search {
    /// Whether a record that this search has found is only kept: it is listed and does not
    /// count.
    pub(crate) fn is_kept(&self, record: &Record) -> bool {
        self.kept.contains(&record.start)
    }

    pub(super) fn new(
        filtered: &Filtered,
        from: u64,
        direction: Direction,
        inclusive: bool,
        wanted: usize,
        only_counted: bool,
    ) -> Self {
        let container = Arc::clone(&filtered.container);
        let mut state = filtered.passes.state();
        let id = state.tick();
        if let Some(pass) = state.passes.get_mut(&filtered.pass) {
            pass.wish(
                id,
                Wish::new(from, direction, wanted, only_counted),
                &*container,
            );
        }
        drop(state);
        filtered.passes.work.notify_all();
        Self {
            passes: Arc::clone(&filtered.passes),
            container,
            pass: filtered.pass,
            wish: id,
            from,
            direction,
            inclusive,
            kept: HashSet::new(),
        }
    }

    /// The next matches, at most `most`, in file order. It tests nothing and does
    /// not wait: [`End::Pending`] when the next chunk that way is not tested yet,
    /// [`End::More`] when `most` were found, [`End::End`] when nothing is left.
    /// There can be records also with `Pending` and `End`.
    ///
    /// After an error the search is where it was before.
    ///
    /// # Errors
    ///
    /// Why the pass ended, [`Error::Cancelled`] soon after `cancel` is set, and
    /// [`Error::Changed`] and [`Error::Read`] when the records cannot be read.
    pub fn next(&mut self, most: usize, cancel: &Cancel) -> Result<Found, Error> {
        self.find(most, None, cancel)
    }

    /// The same. `ahead` is how many matches the pass looks for after this; else
    /// it is what is missing to `most`.
    fn find(&mut self, most: usize, ahead: Option<usize>, cancel: &Cancel) -> Result<Found, Error> {
        if most == 0 {
            return Ok(Found {
                records: Vec::new(),
                end: End::More,
            });
        }
        // In the direction of the search. The records of each chunk are in file
        // order.
        let mut parts: Vec<Vec<Record>> = Vec::new();
        let mut count = 0;
        // It moves on only when all has been read.
        let mut cursor: Option<Cursor> = None;
        let end = loop {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let (here, at) = self.look(cursor, most - count)?;
            let Some(at) = at else {
                break match here {
                    Here::End => End::End,
                    _ => End::Pending,
                };
            };
            cursor = Some(at);
            match here {
                Here::Pending => break End::Pending,
                Here::End => break End::End,
                Here::Unplaced(records) => {
                    let bound = self.place(at.chunk, records, cancel)?;
                    cursor = Some(Cursor {
                        bound: Some(bound),
                        ..at
                    });
                }
                Here::Matches(mut positions, is_all, mut kept) => {
                    if let Some(&last) = positions.last() {
                        cursor = Some(Cursor {
                            bound: Some(match self.direction {
                                Direction::Forward => last + 1,
                                Direction::Backward => last,
                            }),
                            ..at
                        });
                        positions.sort_unstable();
                        let records = self.pick(at.chunk, &positions, cancel)?;
                        let only_kept = records.iter().zip(&positions);
                        kept.sort_unstable();
                        let only_kept = only_kept.filter(|(_, at)| kept.binary_search(at).is_ok());
                        self.kept.extend(only_kept.map(|(record, _)| record.start));
                        count += records.len();
                        parts.push(records);
                    }
                    if count == most {
                        break End::More;
                    }
                    if is_all {
                        match self.behind(cursor.unwrap_or(at)) {
                            Some(next) => cursor = Some(next),
                            None => break End::End,
                        }
                    }
                }
            }
        };
        self.go_on(cursor, ahead.unwrap_or(most - count));
        if self.direction == Direction::Backward {
            parts.reverse();
        }
        Ok(Found {
            records: parts.concat(),
            end,
        })
    }

    /// Records tested for this search so far: those that the pass has tested since
    /// it began and that lie in its direction. It never goes down. Which records
    /// of its first chunk lie there is known when [`next`](Self::next) has looked
    /// at that chunk, and they are counted then.
    pub fn checked(&self) -> u64 {
        let state = self.passes.state();
        let pass = state.passes.get(&self.pass);
        let wish = pass.and_then(|pass| pass.wishes.get(&self.wish));
        wish.map_or(0, |wish| wish.checked)
    }

    /// What there is at a place, or where the search was before. And that place.
    fn look(&self, at: Option<Cursor>, most: usize) -> Result<(Here, Option<Cursor>), Error> {
        let mut state = self.passes.state();
        let pass = state.passes.get_mut(&self.pass).ok_or(Error::Fault)?;
        if let Some(error) = pass.failure() {
            return Err(error);
        }
        pass.refresh(&*self.container);
        if let Some(error) = pass.failure() {
            // The container has just panicked. A thread tells those who hold the pass.
            self.passes.work.notify_all();
            return Err(error);
        }
        let wish = pass.wishes.get(&self.wish).ok_or(Error::Fault)?;
        let at = at.or(wish.cursor);
        Ok((pass.look(wish, at, most), at))
    }

    /// The place behind a chunk that has nothing more.
    fn behind(&self, at: Cursor) -> Option<Cursor> {
        let state = self.passes.state();
        let pass = state.passes.get(&self.pass)?;
        pass.behind(pass.wishes.get(&self.wish)?, at)
    }

    /// Finds the place of the search in its first chunk.
    fn place(&self, chunk: u64, records: u32, cancel: &Cancel) -> Result<u32, Error> {
        let span = self.chunk(chunk)?.span;
        // Whether a record that starts at `from` itself comes before the place:
        // going forward it is left out then, going backward it is found.
        let with_from = (self.direction == Direction::Backward) == self.inclusive;
        let is_before = |start: u64| start < self.from || (with_from && start == self.from);
        let (mut low, mut high) = if !is_before(span.start) {
            (0, 0)
        } else if self.from >= span.end {
            (records, records)
        } else {
            (0, records)
        };
        while low < high {
            let middle = low + (high - low) / 2;
            let record = self.pick(chunk, &[middle], cancel)?[0];
            if is_before(record.start) {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        let mut state = self.passes.state();
        if let Some(pass) = state.passes.get_mut(&self.pass)
            && let Some(wish) = pass.wishes.get_mut(&self.wish)
        {
            wish.place(low, records);
        }
        Ok(low)
    }

    /// A panic of the container is an error of this search, and the pass goes on.
    fn chunk(&self, index: u64) -> Result<Chunk, Error> {
        let chunk = guarded(|| self.container.chunk(index));
        chunk.ok_or(Error::Fault)?.ok_or(Error::Changed)
    }

    fn pick(&self, chunk: u64, positions: &[u32], cancel: &Cancel) -> Result<Vec<Record>, Error> {
        let chunk = self.chunk(chunk)?;
        let records = guarded(|| self.container.pick(&chunk, positions, cancel));
        let records = records.unwrap_or(Err(Error::Fault))?;
        if records.len() == positions.len() {
            Ok(records)
        } else {
            Err(Error::Changed)
        }
    }

    /// Lets the pass look for so many more matches from a place on.
    fn go_on(&self, at: Option<Cursor>, wanted: usize) {
        let mut state = self.passes.state();
        if let Some(pass) = state.passes.get_mut(&self.pass)
            && let Some(wish) = pass.wishes.get_mut(&self.wish)
        {
            wish.cursor = at.or(wish.cursor);
            wish.wanted = wanted;
        }
        drop(state);
        // The threads may sleep, because the search had enough until now.
        self.passes.work.notify_all();
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        leave(&self.passes, self.pass, self.wish);
    }
}

/// All records of the file that match and are not marked deleted, in file order. It waits for the pass, and it asks for the chunks
/// that it needs. So it needs the threads in [`Passes::work`], and an index that
/// runs or is complete: see [`Passes`] about one that fails, and
/// [`Passes::grown`] about a file that grows meanwhile.
pub struct InOrder {
    search: Search,
}

impl InOrder {
    pub(super) fn new(filtered: &Filtered) -> Self {
        // All of them are wanted, so the pass does not wait for the reader.
        Self {
            search: Search::new(filtered, 0, Direction::Forward, true, usize::MAX, true),
        }
    }
}

impl Matching for InOrder {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        loop {
            // Asked before looking, so that no answer is missed.
            let version = self.search.passes.state().version;
            let found = self
                .search
                .find(IN_ORDER_RECORDS, Some(usize::MAX), cancel)?;
            if !found.records.is_empty() {
                return Ok(Some(found.records));
            }
            if found.end == End::End {
                return Ok(None);
            }
            let passes = &self.search.passes;
            let mut state = passes.state();
            while state.version == version {
                if state.is_stopped || cancel.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                // The cancel signal wakes nobody, so it is asked now and then.
                let waited = passes.answers.wait_timeout(state, CONTAINER_CHECK_INTERVAL);
                state = waited.unwrap_or_else(PoisonError::into_inner).0;
            }
            if state.is_stopped {
                return Err(Error::Cancelled);
            }
        }
    }
}
