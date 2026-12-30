//! What all passes know, and which chunk is tested next.
//!
//! All of this is behind one lock. Nothing here reads the file, asks a
//! [`RecordTest`] or calls [`News`]. Nor is one of them dropped here, or an error
//! that somebody else made: they can own anything, also something that asks the
//! passes when it goes. So what a function here takes out or does not need, it
//! hands back, and it is dropped when the lock is free. Containers are only asked
//! questions that they answer at once, and each through [`Pass::ask`]: a panic in an
//! answer ends the pass and nothing else.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use super::board::Checked;
use super::chunk::{Done, Job, Outcome, Task};
use super::density::{Density, SPOTS_MAX};
use super::matches::Matches;
use super::new::New;
use super::past::{History, Nothing, Past, PastNew, Shed};
use super::{News, RecordTest, guarded};
use crate::cancel::Cancel;
use crate::container::{Chunk, Container, Direction};
use crate::error::Error;
use crate::limits::{CHUNK_BYTES, KEPT_EARLIER_RESULTS};
use crate::overlay::{Differs, Laid};

/// The state of all passes of the program.
#[derive(Default)]
pub(super) struct State {
    pub(super) is_stopped: bool,
    /// Goes up when a waiting search may have a new answer.
    pub(super) version: u64,
    /// Only [`insert`](Self::insert) and [`remove`](Self::remove) add one or take one out.
    pub(super) passes: BTreeMap<u64, Pass>,
    /// The passes of each container, by its address: hundreds of files can have some.
    by_container: BTreeMap<usize, OfContainer>,
    /// The bytes that all of them take: see [`Weight`].
    weight: Arc<AtomicU64>,
    /// Counts passes, holds, wishes and turns.
    clock: u64,
    /// How far the line of the searches has come: where the one that got the last
    /// chunk stands since then. It never goes down, also when nobody waits.
    floor: u64,
    /// Pending changes of earlier moments that nobody needs any more.
    shed: Shed,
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
    /// The `rev` at which the filter was applied. What has matched since then stays listed,
    /// so a view that has applied it later has a pass of its own.
    since_rev: u64,
    test: Arc<dyn RecordTest>,
    needs_number: bool,
    is_kept: bool,
    focus: u64,
    /// The pending changes, at the moment that this pass is about.
    laid: Arc<dyn Laid>,
    /// The number of this moment.
    now: u32,
    /// The moment at which the filter was applied. A chunk that the index comes to later was
    /// there then, too.
    applied: u32,
    /// Whether the history has that moment for such chunks.
    awaits_chunks: bool,
    /// The moments before, as far as a chunk needs them.
    history: History,
    slots: Vec<Slot>,
    /// How many of them are done.
    done: usize,
    /// The chunks that nobody has tested or works on.
    open: BTreeSet<u64>,
    /// Those of them that were counted at an earlier moment. They are looked at first.
    late: BTreeSet<u64>,
    /// So much differs that each late chunk is a job of its own.
    is_much: bool,
    /// The records that are not in the file.
    new: NewSlot,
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
    weight: Weight,
}

/// The part of a pass in the sum of the bytes of all. It is put right wherever a pass changes
/// its size, so that nobody has to ask all passes when one is opened or left. It changes only
/// under the lock.
#[derive(Default)]
struct Weight {
    all: Arc<AtomicU64>,
    own: u64,
}

impl Weight {
    fn set(&mut self, own: u64) {
        self.all.fetch_add(own, Ordering::Relaxed);
        self.all.fetch_sub(self.own, Ordering::Relaxed);
        self.own = own;
    }
}

/// The passes of one container.
struct OfContainer {
    /// Whether it is closed is asked at each look, so it is here and not only in the passes.
    container: Weak<dyn Container>,
    ids: BTreeSet<u64>,
}

/// A chunk of a pass.
enum Slot {
    Open(Past),
    Running(Past),
    Done(Arc<Checked>),
}

impl Slot {
    /// What is in the sums of the pass.
    fn counted(&self) -> Option<&Arc<Checked>> {
        match self {
            Self::Done(checked) => Some(checked),
            Self::Open(past) | Self::Running(past) => {
                past.checked.as_ref().filter(|_| past.is_counted)
            }
        }
    }

    fn counted_mut(&mut self) -> Option<&mut Arc<Checked>> {
        match self {
            Self::Done(checked) => Some(checked),
            Self::Open(past) | Self::Running(past) => {
                past.checked.as_mut().filter(|_| past.is_counted)
            }
        }
    }
}

/// The records that are not in the file.
enum NewSlot {
    Open(PastNew),
    Running(PastNew),
    Done(Arc<New>),
}

/// The sums over all chunks that are done, or were at an earlier moment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Tally {
    pub(super) matched: u64,
    pub(super) matched_bytes: u64,
    pub(super) checked: u64,
    pub(super) too_large: u64,
    pub(super) large: u64,
    pub(super) broken: u64,
    /// How many records have each kind, by its number. None has 0.
    kinds: BTreeMap<u32, u64>,
    /// The bytes that these chunks cover.
    pub(super) covered: u64,
    /// The bytes of those that the test did as a whole.
    pub(super) answered: u64,
    /// The chunks.
    chunks: usize,
    /// The memory that they take.
    bytes: u64,
}

/// What a pass asks its test for once and for all, asked before the lock was
/// taken.
pub(super) struct Asked {
    pub(super) test: Arc<dyn RecordTest>,
    pub(super) needs_number: bool,
    pub(super) is_kept: bool,
    pub(super) laid: Arc<dyn Laid>,
    /// Whether that has no pending changes.
    pub(super) is_untouched: bool,
}

/// What is to be dropped without the lock.
pub(super) type Gone = (Option<Hold>, Vec<Pass>);

/// What a view is told of a change.
pub(super) struct Change {
    pub(super) laid: Arc<dyn Laid>,
    pub(super) differs: Arc<dyn Differs>,
    pub(super) rev: u64,
    pub(super) is_settled: bool,
    pub(super) news: News,
}

pub(super) struct Hold {
    news: News,
    counts: bool,
}

/// What a search waits for: the next matches from a place on.
pub(super) struct Wish {
    pub(super) direction: Direction,
    pub(super) from: u64,
    /// Whether it leaves out what is listed and does not count.
    only_counted: bool,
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
    /// the chunk has no more. And those of them that are only kept.
    Matches(Vec<u32>, bool, Vec<u32>),
}

impl Tally {
    fn add(&mut self, checked: &Checked) {
        self.matched += u64::from(checked.matched);
        self.matched_bytes += checked.matched_bytes;
        self.checked += u64::from(checked.left());
        self.too_large += checked.too_large.len() as u64;
        self.large += checked.large.len() as u64;
        self.broken += u64::from(checked.broken.count());
        for &(kind, records) in &checked.kinds {
            *self.kinds.entry(kind).or_default() += u64::from(records);
        }
        self.covered += checked.span.len();
        self.answered += checked.answered_bytes();
        self.chunks += 1;
        self.bytes += checked.bytes();
    }

    fn remove(&mut self, checked: &Checked) {
        self.matched -= u64::from(checked.matched);
        self.matched_bytes -= checked.matched_bytes;
        self.checked -= u64::from(checked.left());
        self.too_large -= checked.too_large.len() as u64;
        self.large -= checked.large.len() as u64;
        self.broken -= u64::from(checked.broken.count());
        for &(kind, records) in &checked.kinds {
            if let Entry::Occupied(mut all) = self.kinds.entry(kind) {
                *all.get_mut() -= u64::from(records);
                if *all.get() == 0 {
                    all.remove();
                }
            }
        }
        self.covered -= checked.span.len();
        self.answered -= checked.answered_bytes();
        self.chunks -= 1;
        self.bytes -= checked.bytes();
    }
}

/// An address that tells containers apart. As long as there is a [`Weak`] to one,
/// no other one can have it.
pub(super) fn address(container: *const dyn Container) -> *const () {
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

    /// Whether [`open`](Self::open) would go on with a pass that has counted something.
    pub(super) fn has_counted(&self, container: &Arc<dyn Container>, name: &str, rev: u64) -> bool {
        let mut known = self.passes_of(address(Arc::as_ptr(container)).addr());
        known.any(|(_, pass)| {
            let is_it = pass.name == name && pass.rev == rev && pass.failure.is_none();
            is_it && pass.tally.chunks > 0
        })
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
        // To open again after a fault is to try again.
        let known = self.passes_of(address(Arc::as_ptr(container)).addr());
        let known = known
            .filter(|(_, pass)| pass.name == name && pass.rev == rev && pass.failure.is_none());
        // One that a view with the same filter had before the last change knows all, too.
        let known = known
            .max_by_key(|(_, pass)| (pass.since_rev == rev, pass.done))
            .map(|(id, pass)| (id, pass.since_rev == rev));
        let (id, spare) = match known {
            Some((id, true)) => (id, Some(test)),
            Some((id, false)) => {
                let step = Arc::new(Nothing);
                let pass = &self.passes[&id];
                let (pass, shed) = pass.after(Arc::clone(&pass.laid), step, rev, rev);
                self.shed.join(shed);
                (self.insert(pass), Some(test))
            }
            None => {
                let pass = Pass::new(container, name.to_owned(), test, rev);
                (self.insert(pass), None)
            }
        };
        let hold = Hold { news, counts: true };
        let hold = self.hold(id, hold, focus, container);
        (id, hold, spare)
    }

    fn insert(&mut self, mut pass: Pass) -> u64 {
        let id = self.tick();
        pass.weight.all = Arc::clone(&self.weight);
        pass.weigh();
        let of = self.by_container.entry(pass.address().addr());
        let of = of.or_insert_with(|| OfContainer {
            container: Weak::clone(&pass.container),
            ids: BTreeSet::new(),
        });
        of.ids.insert(id);
        self.passes.insert(id, pass);
        id
    }

    fn hold(&mut self, id: u64, hold: Hold, focus: u64, container: &Arc<dyn Container>) -> u64 {
        let number = self.tick();
        if let Some(pass) = self.passes.get_mut(&id) {
            if !pass.is_used() {
                pass.cancel = Cancel::new();
            }
            pass.holds.insert(number, hold);
            pass.focus = focus;
            pass.refresh(&**container);
        }
        number
    }

    /// The pass that goes on from another one after a change, with a hold like the one that
    /// is named. What is not needed comes back.
    pub(super) fn change(
        &mut self,
        container: &Arc<dyn Container>,
        (id, hold): (u64, u64),
        change: Change,
    ) -> (u64, u64, Option<Change>) {
        let Change {
            rev, is_settled, ..
        } = change;
        let pass = self.passes.get(&id);
        let pass = pass.expect("a pass stays as long as it is held");
        let counts = pass.holds.get(&hold).is_some_and(|hold| hold.counts);
        let focus = pass.focus;
        let since_rev = if is_settled { rev } else { pass.since_rev };
        let known = self.passes_of(pass.address().addr()).find(|(_, other)| {
            other.name == pass.name
                && (other.rev, other.since_rev) == (rev, since_rev)
                && other.failure.is_none()
        });
        let news = Arc::clone(&change.news);
        let (id, spare) = match known {
            Some((known, _)) if pass.failure.is_none() => (known, Some(change)),
            _ => {
                let (pass, shed) = pass.after(change.laid, change.differs, rev, since_rev);
                self.shed.join(shed);
                (self.insert(pass), None)
            }
        };
        let hold = self.hold(id, Hold { news, counts }, focus, container);
        (id, hold, spare)
    }

    /// Ends a hold or a wish.
    pub(super) fn leave(&mut self, id: u64, hold_or_wish: u64, limit: u64) -> Gone {
        let now = self.tick();
        let mut hold = None;
        let mut address = None;
        if let Some(pass) = self.passes.get_mut(&id) {
            address = Some(pass.address().addr());
            hold = pass.holds.remove(&hold_or_wish);
            pass.wishes.remove(&hold_or_wish);
            if !pass.is_used() {
                pass.cancel.cancel();
                pass.last_use = now;
            }
        }
        let gone = address.map(|address| self.clean(address, limit));
        (hold, gone.unwrap_or_default())
    }

    /// The passes of the container with this address, in the order in which they came.
    fn passes_of(&self, address: usize) -> impl Iterator<Item = (u64, &Pass)> {
        let of = self.by_container.get(&address).into_iter();
        of.flat_map(|of| &of.ids)
            .filter_map(|&id| Some((id, self.passes.get(&id)?)))
    }

    fn remove(&mut self, id: u64) -> Option<Pass> {
        let mut pass = self.passes.remove(&id)?;
        // At once, and not when it is dropped.
        pass.weight.set(0);
        let address = pass.address().addr();
        if let Some(of) = self.by_container.get_mut(&address) {
            of.ids.remove(&id);
            if of.ids.is_empty() {
                self.by_container.remove(&address);
            }
        }
        Some(pass)
    }

    /// Takes out the results of a container that are no longer kept, after something has
    /// changed there, and of those that are closed. The others are looked at only when all
    /// together take too much.
    pub(super) fn clean(&mut self, address: usize, limit: u64) -> Vec<Pass> {
        let mut gone = self.clean_at(address);
        let all = self.by_container.iter();
        let closed = all.filter(|(_, of)| of.container.strong_count() == 0);
        let closed: Vec<usize> = closed.map(|(&address, _)| address).collect();
        for address in closed {
            gone.extend(self.clean_at(address));
        }
        if self.bytes() > limit {
            gone.extend(self.clean_all(limit));
        }
        gone
    }

    fn clean_at(&mut self, address: usize) -> Vec<Pass> {
        // Also that of a pass in use.
        let newest = self.passes_of(address).map(|(_, pass)| pass.rev).max();
        let mut unused = Vec::new();
        let mut gone = Vec::new();
        for (id, pass) in self.passes_of(address) {
            if pass.is_used() {
                continue;
            }
            let is_useless = pass.failure.is_some()
                || !pass.is_kept
                || pass.tally.chunks == 0
                || pass.container.strong_count() == 0
                || Some(pass.rev) < newest;
            if is_useless {
                gone.push(id);
            } else {
                unused.push((pass.last_use, id));
            }
        }
        // From the one that was used last to the one that was used longest ago.
        unused.sort_unstable();
        let earlier = unused.iter().rev().skip(KEPT_EARLIER_RESULTS);
        gone.extend(earlier.map(|&(_, id)| id));
        gone.into_iter().filter_map(|id| self.remove(id)).collect()
    }

    /// The same for all containers, those included that are closed. When what is left takes
    /// too much, the results go that were used longest ago.
    pub(super) fn clean_all(&mut self, limit: u64) -> Vec<Pass> {
        let all: Vec<usize> = self.by_container.keys().copied().collect();
        let mut gone = Vec::new();
        for address in all {
            gone.extend(self.clean_at(address));
        }
        if self.bytes() <= limit {
            return gone;
        }
        let unused = self.passes.iter().filter(|(_, pass)| !pass.is_used());
        let mut unused: Vec<(u64, u64)> = unused.map(|(&id, pass)| (pass.last_use, id)).collect();
        unused.sort_unstable();
        for (_, id) in unused {
            if self.bytes() <= limit {
                break;
            }
            gone.extend(self.remove(id));
        }
        gone
    }

    pub(super) fn bytes(&self) -> u64 {
        let bytes = self.weight.load(Ordering::Relaxed);
        debug_assert_eq!(
            bytes,
            self.passes.values().map(Pass::bytes).sum::<u64>(),
            "a pass has changed its size unnoticed"
        );
        bytes
    }

    /// Whether the passes by container are all passes.
    #[cfg(test)]
    pub(super) fn is_in_order(&self) -> bool {
        let known = self.by_container.iter().flat_map(|(address, of)| {
            assert!(!of.ids.is_empty(), "nobody is left there");
            of.ids.iter().map(move |id| (*id, *address))
        });
        let known: BTreeMap<u64, usize> = known.collect();
        let all = self.passes.iter();
        let all: BTreeMap<u64, usize> =
            all.map(|(&id, pass)| (id, pass.address().addr())).collect();
        known == all
    }

    fn take_out(&mut self, is_gone: impl Fn(&Pass) -> bool) -> Vec<Pass> {
        let gone = self.passes.iter().filter(|(_, pass)| is_gone(pass));
        let gone: Vec<u64> = gone.map(|(&id, _)| id).collect();
        gone.into_iter().filter_map(|id| self.remove(id)).collect()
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

    /// What nobody needs any more, to be dropped when the lock is free.
    pub(super) fn take_shed(&mut self) -> Shed {
        std::mem::take(&mut self.shed)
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
        // One that has to catch up with a change, which is quick.
        let mut behind: Option<(u64, u64)> = None;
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
            if pass.is_behind() && behind.is_none_or(|(turn, _)| pass.turn < turn) {
                behind = Some((pass.turn, id));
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
            // What was counted is put right also when nobody counts on.
            if (counts || !pass.late.is_empty())
                && counted.is_none_or(|(turn, ..)| pass.turn < turn)
                && let Some(chunk) = pass.nearest(&*container, ready, counts)
            {
                counted = Some((pass.turn, id, chunk));
            }
            let is_waited_for = counts || pass.wishes.values().any(|wish| wish.wanted > 0);
            asks_again |= is_waited_for && (!pass.is_complete || ready < pass.slots.len() as u64);
        }
        let job = match (wished, counted) {
            _ if behind.is_some() => behind.and_then(|(_, id)| self.catch_up(id)),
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
        let past = pass.take(index)?;
        Some(pass.job(id, Task::Chunk(chunk, past), container))
    }

    /// Everything that was found at an earlier moment, in one job.
    fn catch_up(&mut self, id: u64) -> Option<Job> {
        let pass = self.passes.get_mut(&id)?;
        let container = pass.container.upgrade()?;
        let late = std::mem::take(&mut pass.late).into_iter();
        let late = late
            .filter_map(|index| Some((index, pass.take(index)?)))
            .collect();
        let new = match &pass.new {
            NewSlot::Open(past) => Some(past.clone()),
            NewSlot::Running(_) | NewSlot::Done(_) => None,
        };
        if let Some(past) = &new {
            pass.new = NewSlot::Running(past.clone());
        }
        Some(pass.job(id, Task::CatchUp { late, new }, container))
    }

    /// Takes in what became of a job. An error is one that [`again`] made.
    pub(super) fn commit(&mut self, job: &Job, result: Result<Done, Error>) -> Vec<News> {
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
        let (done, error) = match result {
            Ok(done) => (done, None),
            Err(error) => (job.nothing_done(), Some(error)),
        };
        // Whether the container has other records by now. Of a chunk with a new answer that
        // is asked about the answer, and otherwise about what was known.
        let stale = pass.ask(|pass| {
            let is_stale = |(index, outcome): &(u64, Outcome)| {
                let known = match outcome {
                    Outcome::Checked(checked) => Some(&**checked),
                    Outcome::Same | Outcome::Left => pass.slots[in_memory(*index)]
                        .counted()
                        .map(|checked| &**checked),
                };
                known.is_some_and(|checked| checked.is_stale(*index, &*job.container))
            };
            done.chunks.iter().map(is_stale).collect::<Vec<bool>>()
        });
        let is_good = pass.failure.is_none();
        pass.is_much |= done.is_much;
        for (at, (index, outcome)) in done.chunks.into_iter().enumerate() {
            let is_stale = stale.as_ref().is_some_and(|stale| stale[at]);
            // When the file has grown meanwhile, or the pass has ended, it is done again.
            let outcome = if is_stale || !is_good {
                Outcome::Left
            } else {
                outcome
            };
            let shed = pass.settle(index, outcome, is_stale);
            self.shed.join(shed);
        }
        if let NewSlot::Running(past) = &pass.new
            && matches!(&job.task, Task::CatchUp { new: Some(_), .. })
        {
            match done.new.filter(|_| is_good) {
                Some(new) => {
                    self.shed.join(pass.history.let_go_of_moment(past.since));
                    pass.new = NewSlot::Done(Arc::new(new));
                }
                None => pass.new = NewSlot::Open(past.clone()),
            }
        }
        if let Some(error) = error {
            let was_stopped = job.cancel.is_cancelled();
            match error {
                Error::Cancelled if was_stopped => {}
                // Nobody stopped it, so it would only do it again.
                Error::Cancelled => pass.fail(Error::Fault),
                error => pass.fail(error),
            }
        }
        pass.weigh();
        pass.news()
    }
}

impl Job {
    /// What becomes of a job that has failed.
    fn nothing_done(&self) -> Done {
        let left = |index: u64| (index, Outcome::Left);
        Done {
            chunks: match &self.task {
                Task::Chunk(chunk, _) => vec![left(chunk.index)],
                Task::CatchUp { late, .. } => late.iter().map(|late| left(late.0)).collect(),
            },
            new: None,
            is_much: false,
        }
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
            since_rev: rev,
            // Without changes there is nothing to look at.
            new: if test.is_untouched {
                NewSlot::Done(Arc::default())
            } else {
                NewSlot::Open(PastNew::default())
            },
            laid: test.laid,
            now: 0,
            applied: 0,
            awaits_chunks: false,
            history: History::default(),
            focus: 0,
            slots: Vec::new(),
            done: 0,
            open: BTreeSet::new(),
            late: BTreeSet::new(),
            is_much: false,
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
            weight: Weight::default(),
        }
    }

    /// The pass of the next moment, which nobody holds yet. What this one has found is taken
    /// over, and is late there: a thread looks at what differs. `since_rev` is that of this
    /// pass, or `rev`: then nothing is kept from before.
    fn after(
        &self,
        laid: Arc<dyn Laid>,
        differs: Arc<dyn Differs>,
        rev: u64,
        since_rev: u64,
    ) -> (Self, Shed) {
        let now = self.now + 1;
        // The same moment with another start of what is kept. Then only a chunk that has
        // something kept is another one.
        let is_same = Arc::ptr_eq(&laid, &self.laid) && rev == self.rev;
        let goes_on = since_rev == self.since_rev;
        let since = |since: u32| if goes_on { since } else { now };
        let mut history = self
            .history
            .after(self.now, Arc::clone(&self.laid), differs);
        let applied = since(self.applied);
        if !self.is_complete {
            history.need_moment(applied);
        }
        let slots = self.slots.iter().map(|slot| match slot {
            Slot::Done(checked) if is_same && !checked.has_kept() => {
                Slot::Done(Arc::clone(checked))
            }
            Slot::Done(checked) => Slot::Open(Past {
                checked: Some(Arc::clone(checked)),
                is_counted: true,
                at: self.now,
                since: since(self.now),
            }),
            Slot::Open(past) | Slot::Running(past) => Slot::Open(Past {
                since: since(past.since),
                ..past.clone()
            }),
        });
        let slots: Vec<Slot> = slots.collect();
        let (mut open, mut late) = (Vec::new(), Vec::new());
        for (slot, index) in slots.iter().zip(0..) {
            if let Slot::Open(past) = slot {
                history.need(past);
                open.push(index);
                if past.is_counted {
                    late.push(index);
                }
            }
        }
        let new = match &self.new {
            NewSlot::Done(new) if is_same && !new.has_kept => NewSlot::Done(Arc::clone(new)),
            NewSlot::Done(new) => NewSlot::Open(PastNew {
                known: Some(Arc::clone(new)),
                goes_on,
                since: since(self.now),
            }),
            NewSlot::Open(past) | NewSlot::Running(past) => NewSlot::Open(PastNew {
                known: past.known.clone(),
                goes_on: past.goes_on && goes_on,
                since: since(past.since),
            }),
        };
        if let NewSlot::Open(past) = &new {
            history.need_moment(past.since);
        }
        let shed = history.clean();
        let next = Self {
            container: Weak::clone(&self.container),
            name: self.name.clone(),
            rev,
            since_rev,
            test: Arc::clone(&self.test),
            needs_number: self.needs_number,
            is_kept: self.is_kept,
            focus: self.focus,
            laid,
            now,
            applied,
            awaits_chunks: !self.is_complete,
            history,
            done: slots.len() - open.len(),
            slots,
            open: open.into_iter().collect(),
            late: late.into_iter().collect(),
            is_much: false,
            new,
            is_complete: self.is_complete,
            // Nothing has happened that a view must hear of before the first job is done.
            told_complete: self.told_complete,
            tally: self.tally.clone(),
            cell: self.cell,
            spots: self.spots,
            holds: BTreeMap::new(),
            wishes: BTreeMap::new(),
            cancel: Cancel::new(),
            failure: self.failure(),
            is_failure_new: false,
            turn: self.turn,
            last_use: self.last_use,
            running: 0,
            since: None,
            worked: self.worked(),
            weight: Weight::default(),
        };
        (next, shed)
    }

    /// Whether something was counted at an earlier moment, or not at all, that one job can
    /// put right.
    fn is_behind(&self) -> bool {
        (!self.is_much && !self.late.is_empty()) || matches!(self.new, NewSlot::Open(_))
    }

    /// A chunk goes to a thread.
    fn take(&mut self, index: u64) -> Option<Past> {
        let slot = self.slots.get_mut(in_memory(index))?;
        let Slot::Open(past) = slot else {
            return None;
        };
        let past = past.clone();
        *slot = Slot::Running(past.clone());
        self.open.remove(&index);
        self.late.remove(&index);
        Some(past)
    }

    fn job(&mut self, id: u64, task: Task, container: Arc<dyn Container>) -> Job {
        self.running += 1;
        self.since.get_or_insert_with(Instant::now);
        self.job_for(id, task, container)
    }

    fn job_for(&self, id: u64, task: Task, container: Arc<dyn Container>) -> Job {
        Job {
            pass: id,
            task,
            container,
            test: Arc::clone(&self.test),
            laid: Arc::clone(&self.laid),
            history: self.history.clone(),
            cancel: self.cancel.clone(),
            cell: self.cell,
        }
    }

    /// What the sums say of the records that are not in the file.
    pub(super) fn new_records(&self) -> Option<&Arc<New>> {
        match &self.new {
            NewSlot::Done(new) => Some(new),
            NewSlot::Open(past) | NewSlot::Running(past) => past.known.as_ref(),
        }
    }

    /// The new records, when they were tested at this moment, and otherwise a job that
    /// tests them.
    pub(super) fn new_or_job(
        &self,
        container: &Arc<dyn Container>,
    ) -> Result<Arc<New>, Box<(Job, PastNew)>> {
        match &self.new {
            NewSlot::Done(new) => Ok(Arc::clone(new)),
            NewSlot::Open(past) | NewSlot::Running(past) => {
                let task = Task::CatchUp {
                    late: Vec::new(),
                    new: None,
                };
                let job = self.job_for(0, task, Arc::clone(container));
                Err(Box::new((job, past.clone())))
            }
        }
    }

    /// Whether something was counted at an earlier moment and is not looked at yet.
    pub(super) fn is_late(&self) -> bool {
        let is_late = |slot: &Slot| !matches!(slot, Slot::Done(_)) && slot.counted().is_some();
        self.failure.is_none()
            && (!matches!(self.new, NewSlot::Done(_)) || self.slots.iter().any(is_late))
    }

    /// The bytes of the chunks that were counted at an earlier moment.
    pub(super) fn late_bytes(&self) -> u64 {
        let late = self.slots.iter().filter_map(|slot| match slot {
            Slot::Done(_) => None,
            Slot::Open(_) | Slot::Running(_) => slot.counted(),
        });
        late.map(|checked| checked.span.len()).sum()
    }

    /// All chunks, when each is done. They must still be those of the container.
    pub(super) fn finished(&self) -> Option<(Vec<Arc<Checked>>, Arc<New>)> {
        let NewSlot::Done(new) = &self.new else {
            return None;
        };
        if !self.is_done() {
            return None;
        }
        let chunks = self.slots.iter().filter_map(Slot::counted);
        Some((chunks.cloned().collect(), Arc::clone(new)))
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

    /// To be called after its size may have changed.
    fn weigh(&mut self) {
        self.weight.set(self.bytes());
    }

    fn bytes(&self) -> u64 {
        let own = size_of::<Slot>() * self.slots.len() + self.name.len();
        own as u64 + self.tally.bytes + self.new_records().map_or(0, |new| new.bytes())
    }

    /// How many records have each kind, those included that are not in the file.
    pub(super) fn kinds(&self) -> Vec<(u32, u64)> {
        let of_new = self.new_records().filter(|new| !new.kinds.is_empty());
        let Some(new) = of_new else {
            let kinds = self.tally.kinds.iter();
            return kinds.map(|(&kind, &records)| (kind, records)).collect();
        };
        let mut all = self.tally.kinds.clone();
        for &(kind, records) in &new.kinds {
            *all.entry(kind).or_default() += u64::from(records);
        }
        all.into_iter().collect()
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
                    && checked.too_large.is_empty()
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
        self.failure.is_none()
            && self.is_complete
            && self.done == self.slots.len()
            && matches!(self.new, NewSlot::Done(_))
    }

    pub(super) fn worked(&self) -> Duration {
        self.worked + self.since.map_or(Duration::ZERO, |since| since.elapsed())
    }

    pub(super) fn densities(&self) -> impl Iterator<Item = &Density> {
        let counted = self.slots.iter().filter_map(Slot::counted);
        counted.map(|checked| &checked.density)
    }

    /// How many earlier moments and steps it still has.
    #[cfg(test)]
    pub(super) fn earlier(&self) -> (usize, usize) {
        self.history.len()
    }

    /// Whether the sums are those of the chunks.
    #[cfg(test)]
    pub(super) fn is_sound(&self) -> bool {
        let mut tally = Tally::default();
        let counted = self.slots.iter().filter_map(Slot::counted);
        counted.for_each(|checked| tally.add(checked));
        let spots: usize = self.densities().map(|density| density.spots().len()).sum();
        let is_open = |index: &u64| matches!(self.slots[in_memory(*index)], Slot::Open(_));
        let is_late = |slot: &Slot| matches!(slot, Slot::Open(past) if past.is_counted);
        let of = |is: &dyn Fn(&Slot) -> bool| self.slots.iter().filter(|slot| is(slot)).count();
        (&tally, spots) == (&self.tally, self.spots)
            && self.open.iter().all(is_open)
            && self.late.is_subset(&self.open)
            && self.late.len() == of(&is_late)
            && self.open.len() == of(&|slot| matches!(slot, Slot::Open(_)))
            && self.done == of(&|slot| matches!(slot, Slot::Done(_)))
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
        // Also after a panic in there.
        self.weigh();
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
        let since = if self.is_complete {
            // The file has grown, and nothing of them is known at an earlier moment.
            self.now
        } else {
            self.applied
        };
        let past = Past {
            at: since,
            since,
            ..Past::default()
        };
        (new.clone()).for_each(|_| self.history.need(&past));
        self.slots.extend(new.map(|_| Slot::Open(past.clone())));
        self.is_complete = chunks.complete;
        for wish in self.wishes.values_mut() {
            wish.find_origin(container);
        }
    }

    /// Gives up the results of chunks that have other records now.
    fn revise(&mut self, container: &dyn Container) {
        for (place, index) in (0..self.slots.len()).zip(0..) {
            // One in work is looked at when it comes back.
            let past = match &self.slots[place] {
                Slot::Done(checked) if checked.is_stale(index, container) => {
                    self.done -= 1;
                    Past {
                        checked: Some(Arc::clone(checked)),
                        is_counted: true,
                        at: self.now,
                        since: self.now,
                    }
                }
                Slot::Open(past)
                    if (self.slots[place].counted())
                        .is_some_and(|checked| checked.is_stale(index, container)) =>
                {
                    past.clone()
                }
                _ => continue,
            };
            self.reopen(index, past, true);
        }
    }

    /// Nobody works on a chunk any more. When it `is_stale`, what is known of it does not
    /// count.
    fn reopen(&mut self, index: u64, mut past: Past, is_stale: bool) {
        self.late.remove(&index);
        if let Some(checked) = past.checked.as_deref()
            && past.is_counted
        {
            if is_stale {
                self.tally.remove(checked);
                self.spots -= checked.density.spots().len();
                past.is_counted = false;
            } else {
                self.late.insert(index);
            }
        }
        self.slots[in_memory(index)] = Slot::Open(past);
        self.open.insert(index);
    }

    /// Takes in what came of a chunk that was in work.
    fn settle(&mut self, index: u64, outcome: Outcome, is_stale: bool) -> Shed {
        // Nothing else changes the slot of a chunk in work.
        let Slot::Running(past) = &self.slots[in_memory(index)] else {
            return Shed::default();
        };
        let past = past.clone();
        match (outcome, &past.checked) {
            (Outcome::Checked(checked), _) => self.keep(index, &past, *checked),
            (Outcome::Same, Some(checked)) => {
                self.slots[in_memory(index)] = Slot::Done(Arc::clone(checked));
            }
            (Outcome::Same | Outcome::Left, _) => {
                self.reopen(index, past, is_stale);
                return Shed::default();
            }
        }
        self.done += 1;
        let mut shed = self.history.let_go(&past);
        if self.is_complete && std::mem::take(&mut self.awaits_chunks) {
            shed.join(self.history.let_go_of_moment(self.applied));
        }
        shed
    }

    fn keep(&mut self, index: u64, past: &Past, mut checked: Checked) {
        checked.density.coarsen(self.cell);
        if let Some(old) = past.checked.as_deref().filter(|_| past.is_counted) {
            self.tally.remove(old);
            self.spots -= old.density.spots().len();
        } else {
            for wish in self.wishes.values_mut() {
                wish.count(index, checked.records.saturating_sub(past.records()));
            }
        }
        self.tally.add(&checked);
        self.spots += checked.density.spots().len();
        self.slots[in_memory(index)] = Slot::Done(Arc::new(checked));
        // With more chunks than spots, one for each has to do.
        while self.spots > SPOTS_MAX && self.cell < CHUNK_BYTES {
            self.cell *= 2;
            self.spots = 0;
            for slot in &mut self.slots {
                if let Some(checked) = slot.counted_mut() {
                    self.tally.bytes -= checked.bytes();
                    // Another pass can have it, too.
                    Arc::make_mut(checked).density.coarsen(self.cell);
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

    /// The open chunk that is nearest to the focus, a late one if there is one. When nobody
    /// `counts`, only a late one.
    fn nearest(&mut self, container: &dyn Container, ready: u64, counts: bool) -> Option<u64> {
        let focus = self.ask(|pass| container.chunk_at(pass.focus))?;
        // Not known yet: it lies behind all that are.
        let focus = focus.unwrap_or(ready).min(ready);
        let open = if self.late.range(..ready).next().is_some() {
            &self.late
        } else if counts {
            &self.open
        } else {
            return None;
        };
        let after = open.range(focus..ready).next().copied();
        let before = open.range(..focus).next_back().copied();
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
                        wish.count_matches(checked.shown(wish.only_counted), bound)
                    }
                    _ => in_memory(u64::from(checked.shown_count(wish.only_counted))),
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
        let shown = checked.shown(wish.only_counted);
        let left = wish.count_matches(shown, bound);
        let matches = match wish.direction {
            Direction::Forward => shown.from(bound),
            Direction::Backward => shown.before(bound),
        };
        let matches: Vec<u32> = matches.take(most).collect();
        let kept = matches.iter().copied().filter(|&at| checked.is_kept(at));
        let kept = kept.collect();
        Here::Matches(matches, left <= most, kept)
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
    pub(super) fn new(from: u64, direction: Direction, wanted: usize, only_counted: bool) -> Self {
        Self {
            direction,
            from,
            only_counted,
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
