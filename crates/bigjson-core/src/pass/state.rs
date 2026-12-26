//! What all passes know, and which chunk is tested next.
//!
//! All of this is behind one lock. Nothing here reads the file, asks a
//! [`RecordTest`] or calls [`News`]. Nor is one of them dropped here, or an error
//! that somebody else made: they can own anything, also something that asks the
//! passes when it goes. So what a function here takes out or does not need, it
//! hands back, and it is dropped when the lock is free. Containers are only asked
//! questions that they answer at once, and each through [`Pass::ask`]: a panic in an
//! answer ends the pass and nothing else.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use super::chunk::{Checked, Job};
use super::density::{Density, SPOTS_MAX};
use super::matches::Matches;
use super::{News, RecordTest, guarded};
use crate::cancel::Cancel;
use crate::container::{Chunk, Container, Direction};
use crate::error::Error;
use crate::limits::{CHUNK_BYTES, KEPT_EARLIER_RESULTS};

/// The state of all passes of the program.
#[derive(Default)]
pub(super) struct State {
    pub(super) is_stopped: bool,
    /// Goes up when a waiting search may have a new answer.
    pub(super) version: u64,
    pub(super) passes: BTreeMap<u64, Pass>,
    /// Counts passes, holds, wishes and turns.
    clock: u64,
    /// How far the line of the searches has come: where the one that got the last
    /// chunk stands since then. It never goes down, also when nobody waits.
    floor: u64,
    /// The threads that wait until something is to be tested.
    #[cfg(test)]
    pub(super) sleeping: usize,
    /// How often a thread has looked for something to test.
    #[cfg(test)]
    pub(super) looks: u64,
}

/// What a thread finds to do.
pub(super) enum Next {
    Test(Box<Job>),
    /// Nothing until something changes here. `asks_again` says that a container
    /// can change on its own, because its index is being built.
    Nothing {
        asks_again: bool,
    },
}

/// One test on one container.
pub(super) struct Pass {
    /// Weak, so that a kept result does not keep the file open.
    container: Weak<dyn Container>,
    name: String,
    rev: u64,
    test: Arc<dyn RecordTest>,
    needs_number: bool,
    is_kept: bool,
    focus: u64,
    slots: Vec<Slot>,
    /// The chunks that nobody has tested or works on.
    open: BTreeSet<u64>,
    /// Whether all chunks are in `slots`.
    is_complete: bool,
    /// Whether the holds were told that.
    told_complete: bool,
    pub(super) tally: Tally,
    /// The size of the cells of the density.
    cell: u64,
    spots: usize,
    holds: BTreeMap<u64, Hold>,
    pub(super) wishes: BTreeMap<u64, Wish>,
    /// For the chunks in work. A new one when a kept result is used again.
    cancel: Cancel,
    failure: Option<Error>,
    /// Whether the holds are still to be told of the failure, because it came while the
    /// container was asked.
    pub(super) is_failure_new: bool,
    /// When it had its last turn, and when it was last in use.
    turn: u64,
    last_use: u64,
    running: u32,
    /// Since when a chunk is in work.
    since: Option<Instant>,
    worked: Duration,
}

/// A chunk of a pass. A number is that of the records which an earlier test of the
/// chunk has counted, before the file grew.
enum Slot {
    Open(u32),
    Running(u32),
    Done(Box<Checked>),
}

/// The sums over all chunks that are done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Tally {
    pub(super) matched: u64,
    pub(super) checked: u64,
    pub(super) too_large: u64,
    pub(super) broken: u64,
    /// The bytes that these chunks cover.
    pub(super) covered: u64,
    /// The bytes of those that the test did as a whole.
    pub(super) answered: u64,
    /// The chunks.
    done: usize,
    /// The memory that they take.
    bytes: u64,
}

/// What a pass asks its test for once and for all, asked before the lock was
/// taken.
pub(super) struct Asked {
    pub(super) test: Arc<dyn RecordTest>,
    pub(super) needs_number: bool,
    pub(super) is_kept: bool,
}

/// What is to be dropped without the lock.
pub(super) type Gone = (Option<Hold>, Vec<Pass>);

pub(super) struct Hold {
    news: News,
    counts: bool,
}

/// What a search waits for: the next matches from a place on.
pub(super) struct Wish {
    pub(super) direction: Direction,
    pub(super) from: u64,
    /// The chunk that holds `from`, when the container knows it.
    origin: Option<u64>,
    /// `None` as long as `origin` is.
    pub(super) cursor: Option<Cursor>,
    /// How many matches the search still wants. 0: it has enough for now.
    pub(super) wanted: usize,
    /// Its place in the line: the search with the lowest one goes first, and each
    /// chunk that it gets moves it back by one. One that joins the line, because it
    /// is new or was not waiting for a while, begins at [`State::floor`] or, when
    /// that is further back, where it was. So nobody makes up for a time in which
    /// it did not wait, and a stream of new searches does not hold up a long one.
    served: u64,
    /// Whether there was a chunk for it when a thread last looked.
    is_in_line: bool,
    /// The records that were tested since it began and lie in its direction.
    pub(super) checked: u64,
    /// The chunk at `origin` was tested since then, and it is not known yet how
    /// many of its records lie in the direction.
    origin_was_tested: bool,
}

/// Where a search is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cursor {
    pub(super) chunk: u64,
    /// Forward: the first position that it has not seen. Backward: the one behind
    /// the last. `None` in the first chunk, until its place there is known.
    ///
    /// Positions stay when a file grows, so this stays right when the chunk is
    /// tested again.
    pub(super) bound: Option<u32>,
}

/// What a search finds at its cursor.
pub(super) enum Here {
    /// The chunk is not tested yet.
    Pending,
    /// There is no chunk further on.
    End,
    /// It has so many records. The place in it must be found.
    Unplaced(u32),
    /// The next matches, going away from the start of the search, and whether
    /// the chunk has no more.
    Matches(Vec<u32>, bool),
}

impl Tally {
    fn add(&mut self, checked: &Checked) {
        self.matched += u64::from(checked.matched);
        self.checked += u64::from(checked.records);
        self.too_large += u64::from(checked.too_large);
        self.broken += u64::from(checked.broken);
        self.covered += checked.span.len();
        self.answered += checked.answered_bytes();
        self.done += 1;
        self.bytes += checked.bytes();
    }

    fn remove(&mut self, checked: &Checked) {
        self.matched -= u64::from(checked.matched);
        self.checked -= u64::from(checked.records);
        self.too_large -= u64::from(checked.too_large);
        self.broken -= u64::from(checked.broken);
        self.covered -= checked.span.len();
        self.answered -= checked.answered_bytes();
        self.done -= 1;
        self.bytes -= checked.bytes();
    }
}

/// An address that tells containers apart. As long as there is a [`Weak`] to one,
/// no other one can have it.
fn address(container: *const dyn Container) -> *const () {
    container.cast()
}

/// An [`Error`] cannot be copied, because it can hold one of the system. This
/// makes the same one again, as far as a pass can meet it.
pub(super) fn again(error: &Error) -> Error {
    match error {
        Error::Changed => Error::Changed,
        Error::Cancelled => Error::Cancelled,
        Error::ContainerGone => Error::ContainerGone,
        Error::BadId { place } => Error::BadId {
            place: place.clone(),
        },
        &Error::TooLarge { bytes, limit } => Error::TooLarge { bytes, limit },
        Error::Read(reason) => Error::Read(same_reason(reason)),
        // What ends the build of an index.
        Error::NoSpace { path } => Error::NoSpace { path: path.clone() },
        Error::Write { path, reason } => Error::Write {
            path: path.clone(),
            reason: same_reason(reason),
        },
        Error::IndexRefused { reason } => Error::IndexRefused {
            reason: reason.clone(),
        },
        _ => Error::Fault,
    }
}

/// The kind and the text of an error of the system.
fn same_reason(reason: &std::io::Error) -> std::io::Error {
    std::io::Error::new(reason.kind(), reason.to_string())
}

impl State {
    pub(super) fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    /// The pass for this container, name and `rev`, with one more hold: its number
    /// and that of the hold. The test comes back when it is not needed.
    pub(super) fn open(
        &mut self,
        container: &Arc<dyn Container>,
        name: &str,
        test: Asked,
        rev: u64,
        focus: u64,
        news: News,
    ) -> (u64, u64, Option<Asked>) {
        let hold = self.tick();
        let known = self.passes.iter().find(|(_, pass)| {
            pass.is_for(container)
                && pass.name == name
                && pass.rev == rev
                // To open again after a fault is to try again.
                && pass.failure.is_none()
        });
        let mut spare = None;
        let id = match known {
            Some((&id, _)) => {
                spare = Some(test);
                id
            }
            None => {
                let id = self.tick();
                let pass = Pass::new(container, name.to_owned(), test, rev);
                self.passes.insert(id, pass);
                id
            }
        };
        if let Some(pass) = self.passes.get_mut(&id) {
            if !pass.is_used() {
                pass.cancel = Cancel::new();
            }
            pass.holds.insert(hold, Hold { news, counts: true });
            pass.focus = focus;
            pass.refresh(&**container);
        }
        (id, hold, spare)
    }

    /// Ends a hold or a wish.
    pub(super) fn leave(&mut self, id: u64, hold_or_wish: u64, limit: u64) -> Gone {
        let now = self.tick();
        let mut hold = None;
        if let Some(pass) = self.passes.get_mut(&id) {
            hold = pass.holds.remove(&hold_or_wish);
            pass.wishes.remove(&hold_or_wish);
            if !pass.is_used() {
                pass.cancel.cancel();
                pass.last_use = now;
            }
        }
        (hold, self.clean(limit))
    }

    /// Takes out the results that are no longer kept.
    pub(super) fn clean(&mut self, limit: u64) -> Vec<Pass> {
        let mut unused: Vec<(u64, u64)> = Vec::new();
        let mut gone = Vec::new();
        // The newest `rev` of each container, also of a pass in use.
        let mut newest: BTreeMap<*const (), u64> = BTreeMap::new();
        for pass in self.passes.values() {
            let rev = newest.entry(pass.address()).or_default();
            *rev = pass.rev.max(*rev);
        }
        for (&id, pass) in &self.passes {
            if pass.is_used() {
                continue;
            }
            let is_useless = pass.failure.is_some()
                || !pass.is_kept
                || pass.tally.done == 0
                || pass.container.strong_count() == 0
                || pass.rev < newest[&pass.address()];
            if is_useless {
                gone.push(id);
            } else {
                unused.push((pass.last_use, id));
            }
        }
        // From the one that was used last to the one that was used longest ago.
        unused.sort_unstable();
        unused.reverse();
        let mut seen: BTreeMap<*const (), usize> = BTreeMap::new();
        unused.retain(|&(_, id)| {
            let count = seen.entry(self.passes[&id].address()).or_default();
            *count += 1;
            let stays = *count <= KEPT_EARLIER_RESULTS;
            if !stays {
                gone.push(id);
            }
            stays
        });
        let mut removed: Vec<Pass> = gone
            .iter()
            .filter_map(|id| self.passes.remove(id))
            .collect();
        while self.bytes() > limit
            && let Some((_, id)) = unused.pop()
        {
            removed.extend(self.passes.remove(&id));
        }
        removed
    }

    pub(super) fn bytes(&self) -> u64 {
        self.passes.values().map(Pass::bytes).sum()
    }

    fn take_out(&mut self, is_gone: impl Fn(&Pass) -> bool) -> Vec<Pass> {
        self.passes
            .extract_if(.., |_, pass| is_gone(pass))
            .map(|(_, pass)| pass)
            .collect()
    }

    /// After the file has grown.
    pub(super) fn grown(&mut self, container: &Arc<dyn Container>) -> Vec<News> {
        self.version += 1;
        let mut news = Vec::new();
        for pass in self.passes.values_mut() {
            if pass.is_for(container) && pass.failure.is_none() {
                pass.ask(|pass| pass.revise(&**container));
                pass.refresh(&**container);
                news.extend(pass.news());
            }
        }
        news
    }

    /// Ends all passes of a container.
    pub(super) fn forget(&mut self, container: &Arc<dyn Container>) -> (Vec<Pass>, Vec<News>) {
        self.version += 1;
        let gone = self.take_out(|pass| !pass.is_used() && pass.is_for(container));
        let mut news = Vec::new();
        for pass in self.passes.values_mut() {
            if pass.is_for(container) {
                pass.fail(Error::Changed);
                news.extend(pass.news());
            }
        }
        (gone, news)
    }

    pub(super) fn stop(&mut self) {
        self.is_stopped = true;
        self.version += 1;
        for pass in self.passes.values() {
            pass.cancel.cancel();
        }
    }

    /// The chunk to test next: first those that searches wait for, then those of
    /// the passes that count, in turn. And who must be told that a container has
    /// no more chunks to come.
    pub(super) fn next(&mut self) -> (Next, Vec<News>) {
        #[cfg(test)]
        {
            self.looks += 1;
        }
        let mut news = Vec::new();
        let mut asks_again = false;
        // The search that is first in line, and of several the oldest: its place and
        // number, its pass, and the chunk.
        let mut wished: Option<((u64, u64), u64, u64)> = None;
        let floor = self.floor;
        let mut counted: Option<(u64, u64, u64)> = None;
        for (&id, pass) in &mut self.passes {
            if !pass.is_used() || pass.failure.is_some() {
                continue;
            }
            let Some(container) = pass.container.upgrade() else {
                continue;
            };
            pass.refresh(&*container);
            if pass.is_complete != pass.told_complete {
                pass.told_complete = pass.is_complete;
                self.version += 1;
                news.extend(pass.news());
            }
            let ready = pass.ready(&*container);
            let mut wishes = std::mem::take(&mut pass.wishes);
            for (&number, wish) in &mut wishes {
                let chunk = pass.wished_chunk(wish, ready);
                let was_in_line = std::mem::replace(&mut wish.is_in_line, chunk.is_some());
                let Some(chunk) = chunk else {
                    continue;
                };
                if !was_in_line {
                    wish.served = wish.served.max(floor);
                }
                let rank = (wish.served, number);
                if wished.is_none_or(|(best, ..)| rank < best) {
                    wished = Some((rank, id, chunk));
                }
            }
            pass.wishes = wishes;
            let counts = pass.holds.values().any(|hold| hold.counts);
            if counts
                && counted.is_none_or(|(turn, ..)| pass.turn < turn)
                && let Some(chunk) = pass.nearest(&*container, ready)
            {
                counted = Some((pass.turn, id, chunk));
            }
            let is_waited_for = counts || pass.wishes.values().any(|wish| wish.wanted > 0);
            asks_again |= is_waited_for && (!pass.is_complete || ready < pass.slots.len() as u64);
        }
        let job = match (wished, counted) {
            (Some(((served, number), id, chunk)), _) => {
                // Nobody in the line stands before the floor, so it never goes down.
                self.floor = served + 1;
                let pass = self.passes.get_mut(&id);
                if let Some(wish) = pass.and_then(|pass| pass.wishes.get_mut(&number)) {
                    wish.served = served + 1;
                }
                self.begin(id, chunk)
            }
            (None, Some((_, id, chunk))) => {
                let now = self.tick();
                if let Some(pass) = self.passes.get_mut(&id) {
                    pass.turn = now;
                }
                self.begin(id, chunk)
            }
            (None, None) => None,
        };
        // Also one that failed on the thread of a caller, who told nobody.
        for pass in self.passes.values_mut() {
            if std::mem::take(&mut pass.is_failure_new) {
                self.version += 1;
                news.extend(pass.news());
                // The chunk was to be one of this pass, so others were not looked for.
                asks_again = true;
            }
        }
        let next = job.map_or(Next::Nothing { asks_again }, |job| {
            Next::Test(Box::new(job))
        });
        (next, news)
    }

    fn begin(&mut self, id: u64, index: u64) -> Option<Job> {
        let pass = self.passes.get_mut(&id)?;
        let container = pass.container.upgrade()?;
        let chunk = pass.ask(|_| container.chunk(index)).flatten()?;
        let slot = pass.slots.get_mut(in_memory(index))?;
        let Slot::Open(before) = *slot else {
            return None;
        };
        *slot = Slot::Running(before);
        pass.open.remove(&index);
        pass.running += 1;
        pass.since.get_or_insert_with(Instant::now);
        Some(Job {
            pass: id,
            chunk,
            container,
            test: Arc::clone(&pass.test),
            cancel: pass.cancel.clone(),
            cell: pass.cell,
        })
    }

    /// Takes in what became of a chunk. An error is one that [`again`] made.
    pub(super) fn commit(&mut self, job: &Job, result: Result<Checked, Error>) -> Vec<News> {
        self.version += 1;
        // A kept result can be dropped while its last chunks end.
        let Some(pass) = self.passes.get_mut(&job.pass) else {
            return Vec::new();
        };
        pass.running -= 1;
        if pass.running == 0
            && let Some(since) = pass.since.take()
        {
            pass.worked += since.elapsed();
        }
        let index = job.chunk.index;
        let place = in_memory(index);
        let before = match pass.slots[place] {
            Slot::Running(before) => before,
            // Nothing else changes the slot of a chunk in work.
            Slot::Open(_) | Slot::Done(_) => return Vec::new(),
        };
        match result {
            Ok(checked) => {
                let is_good = pass.failure.is_none()
                    && pass.ask(|_| checked.is_stale(index, &*job.container)) == Some(false);
                if is_good {
                    pass.keep(index, before, checked);
                } else {
                    // The file has grown meanwhile, or the pass has ended.
                    pass.reopen(index, before);
                }
            }
            Err(error) => {
                pass.reopen(index, before);
                let was_stopped = job.cancel.is_cancelled();
                match error {
                    Error::Cancelled if was_stopped => {}
                    // Nobody stopped it, so it would only do it again.
                    Error::Cancelled => pass.fail(Error::Fault),
                    error => pass.fail(error),
                }
            }
        }
        pass.news()
    }
}

impl Pass {
    fn new(container: &Arc<dyn Container>, name: String, test: Asked, rev: u64) -> Self {
        Self {
            container: Arc::downgrade(container),
            name,
            rev,
            needs_number: test.needs_number,
            is_kept: test.is_kept,
            test: test.test,
            focus: 0,
            slots: Vec::new(),
            open: BTreeSet::new(),
            is_complete: false,
            told_complete: false,
            tally: Tally::default(),
            cell: 1,
            spots: 0,
            holds: BTreeMap::new(),
            wishes: BTreeMap::new(),
            cancel: Cancel::new(),
            failure: None,
            is_failure_new: false,
            turn: 0,
            last_use: 0,
            running: 0,
            since: None,
            worked: Duration::ZERO,
        }
    }

    fn address(&self) -> *const () {
        address(self.container.as_ptr())
    }

    pub(super) fn is_for(&self, container: &Arc<dyn Container>) -> bool {
        self.address() == address(Arc::as_ptr(container))
    }

    fn is_used(&self) -> bool {
        !self.holds.is_empty() || !self.wishes.is_empty()
    }

    fn news(&self) -> Vec<News> {
        let news = self.holds.values().map(|hold| Arc::clone(&hold.news));
        news.collect()
    }

    fn bytes(&self) -> u64 {
        let own = size_of::<Slot>() * self.slots.len() + self.name.len();
        own as u64 + self.tally.bytes
    }

    pub(super) fn failure(&self) -> Option<Error> {
        self.failure.as_ref().map(again)
    }

    fn fail(&mut self, error: Error) {
        self.failure.get_or_insert(error);
        self.cancel.cancel();
    }

    /// Asks the container something, on any thread. When it panics, the pass fails, and the
    /// answer is `None`. Whoever changes the pass on the way leaves it sound between two
    /// questions. The holds are told by [`State::next`].
    pub(super) fn ask<T>(&mut self, question: impl FnOnce(&mut Self) -> T) -> Option<T> {
        let answer = guarded(|| question(self));
        if answer.is_none() {
            self.fault();
        }
        answer
    }

    /// The container has panicked.
    pub(super) fn fault(&mut self) {
        // Once: who is told asks again, and the container can panic again.
        self.is_failure_new |= self.failure.is_none();
        self.fail(Error::Fault);
    }

    pub(super) fn focus(&mut self, offset: u64) {
        self.focus = offset;
    }

    pub(super) fn stop_counting(&mut self, hold: u64) {
        if let Some(hold) = self.holds.get_mut(&hold) {
            hold.counts = false;
        }
    }

    /// The number of records of a chunk and those that match, when that is known for
    /// each of them and the container still has these records.
    pub(super) fn tested(
        &mut self,
        chunk: &Chunk,
        container: &dyn Container,
    ) -> Option<(u32, Matches)> {
        self.ask(|pass| pass.done_and_fresh(chunk, container))
            .flatten()
    }

    fn done_and_fresh(&self, chunk: &Chunk, container: &dyn Container) -> Option<(u32, Matches)> {
        match self.slots.get(in_memory(chunk.index))? {
            Slot::Done(checked)
                if self.failure.is_none()
                    && checked.too_large == 0
                    && checked.span == chunk.span
                    && !checked.is_stale(chunk.index, container) =>
            {
                Some((checked.records, checked.matches.clone()))
            }
            Slot::Open(_) | Slot::Running(_) | Slot::Done(_) => None,
        }
    }

    /// Whether every record of the container was tested.
    pub(super) fn is_done(&self) -> bool {
        self.failure.is_none() && self.is_complete && self.tally.done == self.slots.len()
    }

    pub(super) fn worked(&self) -> Duration {
        self.worked + self.since.map_or(Duration::ZERO, |since| since.elapsed())
    }

    pub(super) fn densities(&self) -> impl Iterator<Item = &Density> {
        self.slots.iter().filter_map(|slot| match slot {
            Slot::Done(checked) => Some(&checked.density),
            Slot::Open(_) | Slot::Running(_) => None,
        })
    }

    /// Whether the sums are those of the chunks.
    #[cfg(test)]
    pub(super) fn is_sound(&self) -> bool {
        let done = self.slots.iter().filter_map(|slot| match slot {
            Slot::Done(checked) => Some(checked),
            Slot::Open(_) | Slot::Running(_) => None,
        });
        let mut tally = Tally::default();
        done.for_each(|checked| tally.add(checked));
        let spots: usize = self.densities().map(|density| density.spots().len()).sum();
        let is_open = |index: &u64| matches!(self.slots[in_memory(*index)], Slot::Open(_));
        (tally, spots) == (self.tally, self.spots)
            && self.open.iter().all(is_open)
            && self.open.len() + self.running as usize + tally.done == self.slots.len()
    }

    /// The records and the matches of each chunk that is done.
    #[cfg(test)]
    pub(super) fn results(&self) -> impl Iterator<Item = (u32, &Matches)> {
        self.slots.iter().filter_map(|slot| match slot {
            Slot::Done(checked) => Some((checked.records, &checked.matches)),
            Slot::Open(_) | Slot::Running(_) => None,
        })
    }

    /// Asks the container for chunks that are new.
    pub(super) fn refresh(&mut self, container: &dyn Container) {
        self.ask(|pass| pass.take_new(container));
    }

    fn take_new(&mut self, container: &dyn Container) {
        let chunks = container.chunks();
        let known = in_memory(chunks.known);
        if self.is_complete && known > self.slots.len() {
            // Only a file that has grown gets chunks after that.
            self.revise(container);
        }
        let new = self.slots.len()..known.max(self.slots.len());
        self.open.extend(new.clone().map(|chunk| chunk as u64));
        self.slots.extend(new.map(|_| Slot::Open(0)));
        self.is_complete = chunks.complete;
        for wish in self.wishes.values_mut() {
            wish.find_origin(container);
        }
    }

    /// Gives up the results of chunks that have other records now.
    fn revise(&mut self, container: &dyn Container) {
        for (place, index) in (0..self.slots.len()).zip(0..) {
            if let Slot::Done(checked) = &self.slots[place]
                && checked.is_stale(index, container)
            {
                self.tally.remove(checked);
                self.spots -= checked.density.spots().len();
                let records = checked.records;
                self.reopen(index, records);
            }
        }
    }

    fn reopen(&mut self, index: u64, before: u32) {
        self.slots[in_memory(index)] = Slot::Open(before);
        self.open.insert(index);
    }

    fn keep(&mut self, index: u64, before: u32, mut checked: Checked) {
        checked.density.coarsen(self.cell);
        for wish in self.wishes.values_mut() {
            wish.count(index, checked.records.saturating_sub(before));
        }
        self.tally.add(&checked);
        self.spots += checked.density.spots().len();
        self.slots[in_memory(index)] = Slot::Done(Box::new(checked));
        // With more chunks than spots, one for each has to do.
        while self.spots > SPOTS_MAX && self.cell < CHUNK_BYTES {
            self.cell *= 2;
            self.spots = 0;
            for slot in &mut self.slots {
                if let Slot::Done(checked) = slot {
                    self.tally.bytes -= checked.bytes();
                    checked.density.coarsen(self.cell);
                    self.tally.bytes += checked.bytes();
                    self.spots += checked.density.spots().len();
                }
            }
        }
    }

    /// The chunks before this one can be tested.
    fn ready(&mut self, container: &dyn Container) -> u64 {
        self.ask(|pass| pass.numbered(container)).unwrap_or(0)
    }

    fn numbered(&self, container: &dyn Container) -> u64 {
        let known = self.slots.len() as u64;
        if !self.needs_number {
            return known;
        }
        let has_number = |index| {
            let chunk = container.chunk(index);
            chunk.is_some_and(|chunk| chunk.first.is_some())
        };
        // The first number of a chunk is known when all before it are indexed, so
        // the chunks that have one come first.
        let (mut low, mut high) = (0, known);
        while low < high {
            let middle = low + (high - low) / 2;
            if has_number(middle) {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        low
    }

    /// The open chunk that is nearest to the focus.
    fn nearest(&mut self, container: &dyn Container, ready: u64) -> Option<u64> {
        let focus = self.ask(|pass| container.chunk_at(pass.focus))?;
        // Not known yet: it lies behind all that are.
        let focus = focus.unwrap_or(ready).min(ready);
        let after = self.open.range(focus..ready).next().copied();
        let before = self.open.range(..focus).next_back().copied();
        match (before, after) {
            (Some(before), Some(after)) if focus - before < after - focus => Some(before),
            (before, after) => after.or(before),
        }
    }

    /// The next chunk to test for a search: the first one in its direction that
    /// nobody has tested or works on, as long as those before it do not hold
    /// enough matches.
    fn wished_chunk(&self, wish: &Wish, ready: u64) -> Option<u64> {
        let cursor = wish.cursor.filter(|_| wish.wanted > 0)?;
        let open = match wish.direction {
            Direction::Forward => self.open.range(cursor.chunk..).next(),
            Direction::Backward => self.open.range(..=cursor.chunk).next_back(),
        };
        let open = *open.filter(|&&open| open < ready)?;
        // A file can have very many chunks, so nothing is added up in vain.
        if wish.wanted == usize::MAX {
            return Some(open);
        }
        let (mut index, mut found) = (cursor.chunk, 0);
        while index != open && found < wish.wanted {
            if let Some(Slot::Done(checked)) = self.slots.get(in_memory(index)) {
                found += match cursor.bound {
                    Some(bound) if index == cursor.chunk => {
                        wish.count_matches(&checked.matches, bound)
                    }
                    _ => in_memory(u64::from(checked.matched)),
                };
            }
            index = wish.after(index)?;
        }
        (found < wish.wanted).then_some(open)
    }

    pub(super) fn wish(&mut self, id: u64, wish: Wish, container: &dyn Container) {
        self.wishes.insert(id, wish);
        self.refresh(container);
    }

    /// What there is at a place of a search, at most `most` matches.
    pub(super) fn look(&self, wish: &Wish, cursor: Option<Cursor>, most: usize) -> Here {
        let behind = || {
            if self.is_complete {
                Here::End
            } else {
                Here::Pending
            }
        };
        let Some(cursor) = cursor else {
            return behind();
        };
        let checked = match self.slots.get(in_memory(cursor.chunk)) {
            None => return behind(),
            Some(Slot::Open(_) | Slot::Running(_)) => return Here::Pending,
            Some(Slot::Done(checked)) => checked,
        };
        let Some(bound) = cursor.bound else {
            return Here::Unplaced(checked.records);
        };
        let left = wish.count_matches(&checked.matches, bound);
        let matches = match wish.direction {
            Direction::Forward => checked.matches.from(bound),
            Direction::Backward => checked.matches.before(bound),
        };
        Here::Matches(matches.take(most).collect(), left <= most)
    }

    /// The place from which a search goes on behind a chunk. `None` at the end.
    pub(super) fn behind(&self, wish: &Wish, cursor: Cursor) -> Option<Cursor> {
        let chunk = wish.after(cursor.chunk)?;
        let is_last = self.is_complete && chunk >= self.slots.len() as u64;
        (!is_last).then_some(Cursor {
            chunk,
            bound: Some(match wish.direction {
                Direction::Forward => 0,
                Direction::Backward => u32::MAX,
            }),
        })
    }
}

impl Wish {
    pub(super) fn new(from: u64, direction: Direction, wanted: usize) -> Self {
        Self {
            direction,
            from,
            origin: None,
            cursor: None,
            wanted,
            served: 0,
            is_in_line: false,
            checked: 0,
            origin_was_tested: false,
        }
    }

    fn find_origin(&mut self, container: &dyn Container) {
        if self.origin.is_none()
            && let Some(chunk) = container.chunk_at(self.from)
        {
            self.origin = Some(chunk);
            self.cursor = Some(Cursor { chunk, bound: None });
        }
    }

    /// The next chunk in its direction.
    fn after(&self, chunk: u64) -> Option<u64> {
        match self.direction {
            Direction::Forward => Some(chunk + 1),
            Direction::Backward => chunk.checked_sub(1),
        }
    }

    /// How many matches of a chunk lie from a place on in its direction.
    fn count_matches(&self, matches: &Matches, bound: u32) -> usize {
        match self.direction {
            Direction::Forward => matches.count_from(bound),
            Direction::Backward => matches.count_before(bound),
        }
    }

    /// So many more records of a chunk were tested.
    fn count(&mut self, index: u64, records: u32) {
        let is_placed = self
            .cursor
            .is_some_and(|cursor| cursor.bound.is_some() || self.origin != Some(cursor.chunk));
        let counts = match (self.origin, self.direction) {
            (Some(origin), _) if index == origin && !is_placed => {
                self.origin_was_tested = true;
                false
            }
            // New records of its first chunk come behind the place of the search.
            (Some(origin), Direction::Forward) => index >= origin,
            (Some(origin), Direction::Backward) => index < origin,
            (None, direction) => direction == Direction::Backward,
        };
        if counts {
            self.checked += u64::from(records);
        }
    }

    /// The place of the search in its first chunk, which has `records`.
    pub(super) fn place(&mut self, bound: u32, records: u32) {
        if let Some(cursor) = &mut self.cursor
            && cursor.bound.is_none()
        {
            cursor.bound = Some(bound);
            if std::mem::take(&mut self.origin_was_tested) {
                self.checked += u64::from(match self.direction {
                    Direction::Forward => records - bound,
                    Direction::Backward => bound,
                });
            }
        }
    }
}

fn in_memory(index: u64) -> usize {
    usize::try_from(index).unwrap_or(usize::MAX)
}
