//! The list of changes, and the steps that make them, take them back and do them again.
//!
//! A step keeps what lies between the two states around it, so undo and redo read nothing
//! and cost what the step has changed.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use crate::cancel::Cancel;
use crate::container::Container;
use crate::error::Error;
use crate::kind::FileKind;
use crate::limits::PENDING_CHANGES_MAX;
use crate::overlay::Frozen;
use crate::overlay::changes::bulk::{
    self, Bulk, MadeBulk, NewBulk, Stands, on_new_records, record_around,
};
use crate::overlay::changes::join::{
    Brought, Difference, Fixed, Gap, Gone, Group, List, Names, New, Part, Put, SlotSwap, State,
    Swap, turned,
};
use crate::overlay::changes::rests::resting;
use crate::overlay::changes::settle::{Swaps, difference};
use crate::overlay::changes::single::{Change, Does, Maker, Member, Reach, Tail, Target};
use crate::overlay::changes::{
    ALLOCATED_BYTES, Action, Applied, NewChange, Overlay, Place, Refused,
};
use crate::path::{ContainerPath, PathStep};
use crate::record::RecordId;
use crate::source::ReadAt;
use crate::span::Span;

/// A moment knows the way to the ones after it, and not to those before. So what lies
/// between an old moment and now is there as long as a reader holds the old one, and goes
/// with it.
#[derive(Default)]
pub(super) struct Moment {
    next: OnceLock<(Arc<Difference>, Arc<Moment>)>,
}

impl Moment {
    /// What lies between this moment and a later one, each step once. `None` when it is no
    /// later one.
    fn until(&self, later: &Self) -> Option<Vec<Arc<Difference>>> {
        let mut all = Vec::new();
        // Undo and redo go over one and the same.
        let mut known = HashSet::new();
        let mut here = self;
        while !std::ptr::eq(here, later) {
            let (difference, next) = here.next.get()?;
            if known.insert(Arc::as_ptr(difference)) {
                all.push(Arc::clone(difference));
            }
            here = next;
        }
        Some(all)
    }
}

impl Drop for Moment {
    /// One after the other: a long way of moments that go together would go deeper with
    /// each of them.
    fn drop(&mut self) {
        let mut next = self.next.take();
        while let Some((_, moment)) = next {
            next = Arc::into_inner(moment).and_then(|mut moment| moment.next.take());
        }
    }
}

/// The differences between two moments, whichever is the later one.
pub(super) fn between(one: &Overlay, other: &Overlay) -> Vec<Arc<Difference>> {
    let ways = one
        .moment
        .until(&other.moment)
        .or_else(|| other.moment.until(&one.moment));
    // No step leads from one to the other: one of them was prepared and never applied.
    ways.unwrap_or_else(|| {
        [one, other]
            .map(|overlay| Arc::new(Difference::Everything(overlay.state.clone())))
            .into()
    })
}

/// What a step does to the list.
#[derive(Debug)]
enum Entries {
    Added(Arc<Change>),
    /// In the order of the list.
    Taken(Box<[Arc<Change>]>),
}

/// A step that was made.
pub(super) struct Done {
    entries: Entries,
    difference: Arc<Difference>,
    /// The numbers that come to [`Steps::missed`], or go from it.
    turned: Box<[u64]>,
    /// What it holds that nothing before it held.
    bytes: u64,
}

/// How a prepared step is taken in.
enum Doing {
    Nothing,
    New(Done),
    Undo,
    Redo,
}

/// A step that is ready.
pub(super) struct Ready {
    /// The moment on which it was made.
    before: Arc<Moment>,
    overlay: Arc<Overlay>,
    doing: Doing,
    tail: Option<Tail>,
    pub applied: Applied,
}

/// The changes of a file with their steps.
pub(super) struct Steps {
    file: Arc<dyn Container>,
    kind: FileKind,
    overlay: Arc<Overlay>,
    list: Vec<Arc<Change>>,
    /// The changes of one record that found nothing to change when they were last made again. What
    /// is there now can look as if they had: so the marks of the list are taken from here, too.
    missed: BTreeSet<u64>,
    done: Vec<Done>,
    undone: Vec<Done>,
    /// The bytes of the steps in both.
    done_bytes: u64,
    undone_bytes: u64,
    next_seq: u64,
    next_sequence: u64,
    tail: Option<Tail>,
}

impl Steps {
    pub fn new(file: Arc<dyn Container>, kind: FileKind) -> Self {
        Self {
            overlay: Arc::new(Overlay {
                state: State::default(),
                moment: Arc::default(),
                file: Arc::clone(&file),
                kind,
            }),
            file,
            kind,
            list: Vec::new(),
            missed: BTreeSet::new(),
            done: Vec::new(),
            undone: Vec::new(),
            done_bytes: 0,
            undone_bytes: 0,
            next_seq: 1,
            next_sequence: 1,
            tail: None,
        }
    }

    /// See [`Changes::copy`](super::Changes::copy).
    pub fn copy(&self) -> Self {
        Self {
            file: Arc::clone(&self.file),
            overlay: Arc::clone(&self.overlay),
            list: self.list.clone(),
            missed: self.missed.clone(),
            done: Vec::new(),
            undone: Vec::new(),
            done_bytes: 0,
            undone_bytes: 0,
            ..*self
        }
    }

    pub fn overlay(&self) -> &Arc<Overlay> {
        &self.overlay
    }

    pub fn list(&self) -> &[Arc<Change>] {
        &self.list
    }

    /// Those of some changes that rest. A number that is not pending is left out.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`].
    pub fn resting(&self, seqs: &[u64], cancel: &Cancel) -> Result<HashSet<u64>, Error> {
        let of = |seq: &u64| {
            self.list
                .binary_search_by_key(seq, |change| change.seq)
                .ok()
        };
        let wanted: Vec<_> = seqs
            .iter()
            .filter_map(of)
            .map(|at| &self.list[at])
            .collect();
        let file = self.file.bytes();
        // Whoever only looks needs no tail.
        let tail = Tail {
            size: file.size(),
            start: None,
        };
        let maker = self.maker(&self.overlay.state, u64::MAX, (&*file, tail), cancel);
        let mut rests = resting(&maker, &self.list, &wanted)?;
        let missed = wanted.iter().filter(|one| self.missed.contains(&one.seq));
        rests.extend(missed.map(|one| one.seq));
        Ok(rests)
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    fn maker<'a>(
        &self,
        state: &'a State,
        seq: u64,
        (file, tail): (&'a dyn ReadAt, Tail),
        cancel: &'a Cancel,
    ) -> Maker<'a> {
        Maker {
            file,
            base: state,
            state,
            kind: self.kind,
            tail,
            seq,
            cancel,
        }
    }

    fn tail(&self, cancel: &Cancel) -> Result<Tail, Error> {
        Tail::of(&*self.file, self.kind, self.tail, cancel)
    }

    fn nothing(&self) -> Ready {
        Ready {
            before: Arc::clone(&self.overlay.moment),
            overlay: Arc::clone(&self.overlay),
            doing: Doing::Nothing,
            tail: self.tail,
            applied: Applied {
                seq: None,
                id: None,
                is_changed: false,
                is_bulk: false,
                bytes: self.bytes(&self.overlay.state, self.done_bytes + self.undone_bytes),
            },
        }
    }

    /// All bytes, with those of the steps given.
    fn bytes(&self, state: &State, steps: u64) -> u64 {
        // Both lists of steps and the list of changes have room for more.
        let entries = (self.done.len() + self.undone.len() + 1) * size_of::<Done>()
            + (self.list.len() + 1) * size_of::<Arc<Change>>();
        state.bytes() + steps + entries as u64
    }

    fn ready(&self, state: State, doing: Doing, tail: Option<Tail>, steps: u64) -> Ready {
        let applied = Applied {
            seq: None,
            id: None,
            is_changed: true,
            is_bulk: false,
            bytes: self.bytes(&state, steps),
        };
        Ready {
            before: Arc::clone(&self.overlay.moment),
            overlay: Arc::new(Overlay {
                state,
                moment: Arc::default(),
                file: Arc::clone(&self.file),
                kind: self.kind,
            }),
            doing,
            tail,
            applied,
        }
    }

    pub fn add(
        &self,
        at: &Place,
        record: Option<RecordId>,
        change: &NewChange,
        cancel: &Cancel,
    ) -> Result<Ready, Refused> {
        if self.list.len() >= PENDING_CHANGES_MAX {
            return Err(Refused::NoRoom);
        }
        let tail = self.tail(cancel)?;
        // Most changes follow one in the same container.
        let last = self
            .list
            .last()
            .map(|last| &last.at)
            .filter(|last| last.path == at.path && Arc::ptr_eq(&last.container, &at.container));
        let is_new_place = last.is_none();
        let at = last.map_or_else(|| Arc::new(at.clone()), Arc::clone);
        let file = self.file.bytes();
        let maker = self.maker(&self.overlay.state, self.next_seq, (&*file, tail), cancel);
        let Some(made) = maker.make(&at, record, change, self.next_sequence)? else {
            return Ok(self.nothing());
        };
        let state = self.overlay.state.with(&made.difference, false);
        let shared = texts_of(&made.change).collect();
        let mut bytes = change_bytes(&made.change) + difference_bytes(&made.difference, &shared);
        if is_new_place {
            bytes += (size_of::<Place>() + ALLOCATED_BYTES) as u64 + path_bytes(&at.path);
        }
        let id = made.change.makes().and(made.change.record);
        let done = Done {
            entries: Entries::Added(Arc::new(made.change)),
            difference: Arc::new(made.difference),
            turned: Box::default(),
            bytes,
        };
        let mut ready = self.ready(state, Doing::New(done), Some(tail), self.done_bytes + bytes);
        ready.applied.seq = Some(self.next_seq);
        ready.applied.id = id;
        Ok(ready)
    }

    /// A step that adds a bulk change.
    pub fn add_bulk(
        &self,
        at: &Place,
        set: Frozen,
        action: Action,
        label: Arc<str>,
        cancel: &Cancel,
    ) -> Result<Ready, Refused> {
        bulk::check_count(&self.overlay.state)?;
        if self.list.len() >= PENDING_CHANGES_MAX {
            return Err(Refused::NoRoom);
        }
        let tail = self.tail(cancel)?;
        let file = self.file.bytes();
        let maker = self.maker(&self.overlay.state, self.next_seq, (&*file, tail), cancel);
        let new = NewBulk {
            at: Arc::new(at.clone()),
            set,
            action,
            label,
        };
        let Some(MadeBulk { bulk, difference }) = bulk::make(&maker, new)? else {
            return Ok(self.nothing());
        };
        let state = self.overlay.state.with(&difference, false);
        let change = Change::of_bulk(Arc::clone(&bulk));
        let place = (size_of::<Place>() + ALLOCATED_BYTES) as u64 + path_bytes(&at.path);
        let bytes = change_bytes(&change) + place + difference_bytes(&difference, &HashSet::new());
        let done = Done {
            entries: Entries::Added(Arc::new(change)),
            difference: Arc::new(difference),
            turned: Box::default(),
            bytes,
        };
        let mut ready = self.ready(state, Doing::New(done), Some(tail), self.done_bytes + bytes);
        ready.applied.seq = Some(self.next_seq);
        ready.applied.is_bulk = true;
        Ok(ready)
    }

    pub fn undo(&self, cancel: &Cancel) -> Result<Ready, Refused> {
        self.walk(self.done.last(), true, Doing::Undo, cancel)
    }

    pub fn undo_of(&self, seq: u64, cancel: &Cancel) -> Result<Ready, Refused> {
        let last = self.done.last().map(|step| &step.entries);
        if !matches!(last, Some(Entries::Added(change)) if change.seq == seq) {
            return Err(Refused::NoSuchChange);
        }
        self.undo(cancel)
    }

    pub fn redo(&self, cancel: &Cancel) -> Result<Ready, Refused> {
        self.walk(self.undone.last(), false, Doing::Redo, cancel)
    }

    fn walk(
        &self,
        step: Option<&Done>,
        is_back: bool,
        doing: Doing,
        cancel: &Cancel,
    ) -> Result<Ready, Refused> {
        let Some(step) = step else {
            return Ok(self.nothing());
        };
        let tail = self.tail(cancel)?;
        // What comes back was made on a last line that has gone on since.
        let is_past = tails_that_come(&step.difference, is_back).any(|size| size != tail.size);
        if is_past {
            return Err(Error::Changed.into());
        }
        let state = self.overlay.state.with(&step.difference, is_back);
        let steps = self.done_bytes + self.undone_bytes;
        let mut ready = self.ready(state, doing, Some(tail), steps);
        ready.applied.is_bulk = !step.difference.bulks().is_empty();
        Ok(ready)
    }

    pub fn discard(&self) -> Ready {
        if self.list.is_empty() {
            return self.nothing();
        }
        let turned: Box<[u64]> = self.missed.iter().copied().collect();
        let bytes = (size_of_val(&*self.list) + size_of::<Difference>() + 2 * ALLOCATED_BYTES)
            as u64
            + allocated(size_of_val(&*turned))
            + self.overlay.state.bytes();
        let done = Done {
            entries: Entries::Taken(self.list.as_slice().into()),
            difference: Arc::new(Difference::Everything(self.overlay.state.clone())),
            turned,
            bytes,
        };
        let steps = self.done_bytes + bytes;
        let mut ready = self.ready(State::default(), Doing::New(done), self.tail, steps);
        ready.applied.is_bulk = !self.overlay.state.bulks.is_empty();
        ready
    }

    /// The changes that are left of those which can notice that one is taken back are made
    /// again, from the oldest on.
    pub fn revert(&self, seq: u64, cancel: &Cancel) -> Result<Ready, Refused> {
        let index = self.list.binary_search_by_key(&seq, |change| change.seq);
        let Ok(index) = index else {
            return Err(Refused::NoSuchChange);
        };
        let reverted = &self.list[index];
        let new = reverted.makes();
        let is_taken =
            |change: &Change| change.seq == seq || new.is_some() && change.edits() == new;
        let tail = self.tail(cancel)?;
        let bytes = self.file.bytes();
        let before = &self.overlay.state;
        let mut bulks = Swap::default();
        let mut left = before.clone();
        if let Some(bulk) = reverted.bulk() {
            bulks.out = [Arc::clone(bulk)].into();
            left.bulks = before
                .bulks
                .iter()
                .filter(|one| one.seq != seq)
                .cloned()
                .collect();
        }
        let regions = self.regions(reverted, cancel)?;
        let mut shared = HashSet::new();
        let mut of_regions: Vec<Vec<&Arc<Change>>> = vec![Vec::new(); regions.spans.len()];
        let mut of_news: HashMap<u64, Vec<&Arc<Change>>> = HashMap::new();
        for change in &self.list {
            if is_taken(change) {
                continue;
            }
            if let Some(bulk) = change.bulk() {
                // Of a record of the file it is worked out by whoever looks at it.
                if !bulk.set.inserted.is_empty() {
                    for (index, _) in regions.meeting(bulk.extent()) {
                        of_regions[index].push(change);
                    }
                    for sequence in regions.news.keys() {
                        if bulk.has_new(*sequence) {
                            of_news.entry(*sequence).or_default().push(change);
                        }
                    }
                }
            } else if let Some(index) = regions.around(change.reach) {
                of_regions[index].push(change);
            } else if let Some(new) = change
                .reach
                .new
                .filter(|new| regions.news.contains_key(new))
            {
                of_news.entry(new).or_default().push(change);
            } else {
                continue;
            }
            shared.extend(texts_of(change));
        }
        let turned = RefCell::new(BTreeSet::new());
        let again = |mut state: State, changes: &[&Arc<Change>], only: Option<Span>| {
            for change in changes {
                if cancel.is_cancelled() {
                    return Err(Error::Cancelled.into());
                }
                if let Some(seen) = &change.seen {
                    seen.check(&*bytes, cancel)?;
                }
                let maker = self.maker(&state, change.seq, (&*bytes, tail), cancel);
                let made = match change.bulk() {
                    Some(bulk) => on_new_records(&maker, bulk, only).map(Some),
                    None => maker.again(change),
                };
                // A record that is deleted already is what a deletion wants.
                let is_missed = matches!(
                    made,
                    Err(Refused::IsDeleted
                        | Refused::File(Error::ContainerGone | Error::BadId { .. }))
                ) && !matches!(change.does, Does::Delete { .. });
                if is_missed != self.missed.contains(&change.seq) {
                    turned.borrow_mut().insert(change.seq);
                }
                match made {
                    Ok(Some(difference)) => state = state.with(&difference, false),
                    Ok(None) => {}
                    Err(Refused::File(
                        error @ (Error::Cancelled | Error::Changed | Error::Read(_) | Error::Fault),
                    )) => return Err(error.into()),
                    Err(error @ Refused::NoRoom) => return Err(error),
                    // What it changes is not there now. It stays in the list, and does
                    // something again when that comes back.
                    Err(_) => {}
                }
            }
            Ok::<State, Refused>(state)
        };
        let mut all = Swaps::default();
        for (span, changes) in regions.spans.iter().zip(&of_regions) {
            let old = before.cut(*span);
            let mut new = old.with(&old.inside(*span), false);
            new.bulks = Arc::clone(&left.bulks);
            let new = again(new, changes, Some(*span))?;
            all.add_all(difference(&old, &new), &old, &new);
        }
        all.slots
            .extend(news_again(before, &left, &regions.news, |state, new| {
                again(state, of_news.get(&new).map_or(&[], Vec::as_slice), None)
            })?);
        let mut difference = all.difference();
        if let Difference::Parts { bulks: swap, .. } = &mut difference {
            *swap = bulks;
        }
        let taken: Box<[Arc<Change>]> = self
            .list
            .iter()
            .filter(|change| is_taken(change))
            .cloned()
            .collect();
        let gone = taken.iter().map(|change| change.seq);
        let gone = gone.filter(|seq| self.missed.contains(seq));
        let turned: Box<[u64]> = turned.into_inner().into_iter().chain(gone).collect();
        let bytes = size_of_val(&*taken) as u64
            + allocated(size_of_val(&*turned))
            + difference_bytes(&difference, &shared);
        let done = Done {
            entries: Entries::Taken(taken),
            difference: Arc::new(difference),
            turned,
            bytes,
        };
        let state = before.with(&done.difference, false);
        let steps = self.done_bytes + bytes;
        let mut ready = self.ready(state, Doing::New(done), Some(tail), steps);
        ready.applied.is_bulk = reverted.bulk().is_some();
        Ok(ready)
    }

    /// The parts of the file, and the new records, in which it can be noticed that a change
    /// is taken back. What was made there is made again.
    fn regions(&self, reverted: &Change, cancel: &Cancel) -> Result<Regions, Error> {
        let mut regions = Regions::default();
        // Of the last changes that were looked at, where their records are.
        let mut waits: Vec<Reach> = match reverted.bulk() {
            None => vec![reverted.reach],
            Some(bulk) => self.reaches_on(bulk, cancel)?,
        };
        let bulks = &self.overlay.state.bulks;
        let mut lists: Vec<List> = Vec::new();
        for bulk in &**bulks {
            if !lists.contains(&bulk.list) {
                lists.push(bulk.list);
            }
        }
        while !waits.is_empty() {
            let mut grown = Vec::new();
            for reach in waits {
                if cancel.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                let reach = around_in_sets(bulks, &lists, reach, cancel)?;
                if let Some(reach) = regions.add(reach) {
                    grown.push(reach);
                }
            }
            regions.join();
            waits = Vec::new();
            if grown.is_empty() {
                break;
            }
            // One that is larger than what it meets takes that along.
            for change in self.list.iter().filter(|change| change.bulk().is_none()) {
                let reach = change.reach;
                if reach.new.is_none()
                    && regions.around(reach).is_none()
                    && regions.is_met_by(reach)
                {
                    waits.push(reach);
                }
            }
        }
        Ok(regions)
    }

    /// Where later changes stand on what a bulk change has made, and the new records in its
    /// set. Whether these changes do something now does not count: without the bulk change
    /// they can find again what they change.
    fn reaches_on(&self, bulk: &Bulk, cancel: &Cancel) -> Result<Vec<Reach>, Error> {
        let (extent, outermost) = (bulk.extent(), bulk.at.container.extent().span);
        let holds = |span: Span| match bulk.list {
            // Nothing but the container itself or what is around it holds its start.
            Some(start) => span.start <= start && start < span.end,
            None => span == outermost,
        };
        let mut all = Vec::new();
        for change in &self.list {
            if change.seq <= bulk.seq || change.bulk().is_some() {
                continue;
            }
            let reach = change.reach;
            if holds(reach.span) && reach.new.is_none() {
                all.push(reach);
                continue;
            }
            if !(extent.start <= reach.span.start && reach.span.end <= extent.end) {
                continue;
            }
            let of_own = match &change.target {
                Some(Target::File { start, text, .. }) if change.list == bulk.list => {
                    Some((Span::new(*start, text.end), Stands::Number(change.number)))
                }
                // One that stands between its records, or is a new one itself.
                _ if change.list == bulk.list => None,
                _ => {
                    let around = record_around(&*bulk.at.container, reach.span, cancel)?;
                    around.and_then(|record| {
                        let span = Span::new(record.start, record.text_end?);
                        Some((span, Stands::Number(record.number.exact())))
                    })
                }
            };
            if let Some((span, stands)) = of_own
                && bulk.holds(span.start, stands, cancel)?
            {
                all.push(Reach { span, new: None });
            }
        }
        // Where a later bulk change has changed a new record, all around that is fixed, too.
        for fixed in self.overlay.state.fixed.iter() {
            let span = fixed.span;
            if fixed.seq <= bulk.seq {
                continue;
            }
            let is_in = extent.start <= span.start && span.end <= extent.end;
            let is_changed = holds(span)
                || is_in
                    && match record_at(bulk, span, cancel)? {
                        Some((start, _, number)) => {
                            bulk.holds(start, Stands::Number(number), cancel)?
                        }
                        None => false,
                    };
            if is_changed {
                all.push(Reach { span, new: None });
            }
        }
        if !bulk.set.inserted.is_empty() {
            for group in self.overlay.state.groups.iter() {
                if group.gap.list != bulk.list {
                    continue;
                }
                let at = group.gap.at;
                let slots = group.slots.iter();
                let mine = slots.filter(|slot| bulk.has_new(slot.sequence));
                all.extend(mine.map(|slot| Reach {
                    span: Span::new(at, at),
                    new: Some(slot.sequence),
                }));
            }
        }
        Ok(all)
    }

    /// Takes in a step. One that was not prepared on the present moment does nothing.
    pub fn apply(&mut self, ready: Ready) -> Applied {
        let Ready {
            before,
            overlay,
            doing,
            tail,
            applied,
        } = ready;
        if !Arc::ptr_eq(&before, &self.overlay.moment) {
            return self.nothing().applied;
        }
        let difference = match doing {
            Doing::Nothing => return applied,
            Doing::New(done) => {
                self.undone = Vec::new();
                self.undone_bytes = 0;
                self.done_bytes += done.bytes;
                if let Entries::Added(change) = &done.entries {
                    self.next_seq += 1;
                    self.next_sequence += u64::from(change.makes().is_some());
                }
                self.enter(&done, false);
                let difference = Arc::clone(&done.difference);
                self.done.push(done);
                difference
            }
            Doing::Undo => {
                let Some(step) = self.done.pop() else {
                    return applied;
                };
                self.done_bytes -= step.bytes;
                self.undone_bytes += step.bytes;
                self.enter(&step, true);
                let difference = Arc::clone(&step.difference);
                self.undone.push(step);
                difference
            }
            Doing::Redo => {
                let Some(step) = self.undone.pop() else {
                    return applied;
                };
                self.undone_bytes -= step.bytes;
                self.done_bytes += step.bytes;
                self.enter(&step, false);
                let difference = Arc::clone(&step.difference);
                self.done.push(step);
                difference
            }
        };
        self.tail = tail;
        let next = (difference, Arc::clone(&overlay.moment));
        let is_first = self.overlay.moment.next.set(next).is_ok();
        debug_assert!(is_first, "each moment has one after it");
        self.overlay = overlay;
        applied
    }

    fn enter(&mut self, step: &Done, is_back: bool) {
        // Each goes to the other side, in both directions.
        for seq in &step.turned {
            if !self.missed.remove(seq) {
                self.missed.insert(*seq);
            }
        }
        match (&step.entries, is_back) {
            (Entries::Added(change), false) => self.list.push(Arc::clone(change)),
            // No other change was made after it: that one was undone before.
            (Entries::Added(change), true) => {
                let last = self.list.pop();
                debug_assert!(last.is_some_and(|last| Arc::ptr_eq(&last, change)));
            }
            (Entries::Taken(taken), false) => {
                let mut taken = taken.iter().map(|change| change.seq).peekable();
                self.list
                    .retain(|change| taken.next_if_eq(&change.seq).is_none());
            }
            (Entries::Taken(taken), true) => {
                self.list.extend(taken.iter().cloned());
                self.list.sort_by_key(|change| change.seq);
            }
        }
    }
}

/// Parts of the file that do not overlap, and new records outside of them.
#[derive(Default)]
struct Regions {
    /// In order.
    spans: Vec<Span>,
    /// With the places of their groups.
    news: BTreeMap<u64, u64>,
    /// These places, in order.
    places: Vec<u64>,
    /// Those that were not put in their order yet.
    added: Vec<Span>,
}

impl Regions {
    /// Takes in one more. The answer is what is new, if anything is.
    fn add(&mut self, reach: Reach) -> Option<Reach> {
        if self.around(reach).is_some() {
            return None;
        }
        if let Some(new) = reach.new {
            let is_new = self.news.insert(new, reach.span.start).is_none();
            return is_new.then_some(reach);
        }
        self.added.push(reach.span);
        Some(reach)
    }

    /// Of parts that lie in one another only the largest stay.
    fn join(&mut self) {
        self.spans.append(&mut self.added);
        self.spans
            .sort_by_key(|span| (span.start, std::cmp::Reverse(span.end)));
        let mut end = None;
        self.spans.retain(|span| {
            let is_inside = end.is_some_and(|(start, end)| {
                span.start < end || span.start == start && span.end <= end
            });
            if !is_inside {
                end = Some((span.start, span.end));
            }
            !is_inside
        });
        let mut news = std::mem::take(&mut self.news);
        news.retain(|new, at| {
            let span = Span::new(*at, *at);
            self.around(Reach {
                span,
                new: Some(*new),
            })
            .is_none()
        });
        self.places = news.values().copied().collect();
        self.places.sort_unstable();
        self.places.dedup();
        self.news = news;
    }

    /// The part in which a change lies.
    fn around(&self, reach: Reach) -> Option<usize> {
        let after = self
            .spans
            .partition_point(|span| span.start <= reach.span.start);
        let index = after.checked_sub(1)?;
        let span = self.spans[index];
        let is_in = match reach.new {
            Some(_) => span.start < reach.span.start && reach.span.start < span.end,
            None => {
                span == reach.span
                    || reach.span.end <= span.end && reach.span.start < span.end && !span.is_empty()
            }
        };
        is_in.then_some(index)
    }

    /// Whether a part or a new record lies in a change.
    fn is_met_by(&self, reach: Reach) -> bool {
        let inside = |span: Span| Reach { span, new: None };
        // New records stand between those of the file, so not at the ends of the change.
        let first = self.places.partition_point(|at| *at <= reach.span.start);
        self.meeting(reach.span)
            .any(|(_, span)| reach.meets(inside(span)))
            || self
                .places
                .get(first)
                .is_some_and(|at| *at < reach.span.end)
    }

    /// The parts that overlap with a span.
    fn meeting(&self, other: Span) -> impl Iterator<Item = (usize, Span)> {
        let first = self.spans.partition_point(|span| span.end < other.start);
        let all = self.spans.iter().copied().enumerate().skip(first);
        all.take_while(move |(_, span)| span.start <= other.end)
    }
}

/// The outermost record around a change that a bulk change has in its set, or else the reach
/// itself.
fn around_in_sets(
    bulks: &[Arc<Bulk>],
    lists: &[List],
    reach: Reach,
    cancel: &Cancel,
) -> Result<Reach, Error> {
    let mut widest = reach;
    for list in lists {
        let mut bulks = bulks.iter().filter(|bulk| bulk.list == *list);
        let Some(first) = bulks.clone().next() else {
            continue;
        };
        let extent = first.extent();
        let place = reach.span;
        let is_around = list.is_none_or(|start| start < place.start) && place.end <= extent.end;
        if !is_around {
            continue;
        }
        let Some(record) = record_at(first, place, cancel)? else {
            continue;
        };
        let span = Span::new(record.0, record.1);
        // A new record stands behind the last byte of the one before it, or at the first byte of
        // the one behind it, and not in them.
        let is_beside = place.start <= span.start || span.end <= place.start;
        if reach.new.is_some() && is_beside || widest.span.len() >= span.len() {
            continue;
        }
        let stands = Stands::Number(record.2);
        let is_held = bulks.try_fold(false, |is_held, bulk| {
            Ok::<bool, Error>(is_held || bulk.holds(span.start, stands, cancel)?)
        })?;
        if is_held {
            widest = Reach { span, new: None };
        }
    }
    Ok(widest)
}

/// Start, end and number of the record that holds a place, its name included.
fn record_at(
    bulk: &Bulk,
    place: Span,
    cancel: &Cancel,
) -> Result<Option<(u64, u64, Option<u64>)>, Error> {
    let container = &*bulk.at.container;
    // The last byte of the place lies in a value also when it begins at a name.
    let last = Span::new(place.start.max(place.end.saturating_sub(1)), place.end);
    let found = record_around(container, last, cancel)?;
    Ok(found.and_then(|record| {
        let is_around = record.start <= place.start;
        Some((record.start, record.text_end?, record.number.exact())).filter(|_| is_around)
    }))
}

/// Makes new records again, each on its own, and gives what is another one then. `again`
/// makes the changes of one of them on a state that has nothing else.
fn news_again(
    before: &State,
    left: &State,
    news: &BTreeMap<u64, u64>,
    mut again: impl FnMut(State, u64) -> Result<State, Refused>,
) -> Result<Vec<SlotSwap>, Refused> {
    let mut swaps = Vec::new();
    if news.is_empty() {
        return Ok(swaps);
    }
    let places: HashSet<u64> = news.values().copied().collect();
    for group in before.groups.iter() {
        if !places.contains(&group.gap.at) {
            continue;
        }
        let mut put = Vec::with_capacity(group.slots.len());
        for slot in &group.slots {
            if !news.contains_key(&slot.sequence) {
                put.push(slot.clone());
                continue;
            }
            let alone = Group {
                gap: Arc::clone(&group.gap),
                slots: [slot.emptied()].into(),
            };
            let mut state = State::default();
            state.bulks = Arc::clone(&left.bulks);
            state.groups = state.groups.with(&[], &[Arc::new(alone)]);
            let state = again(state, slot.sequence)?;
            let new = state.groups.get(group.gap.key());
            let new = new.and_then(|group| group.slots.first().cloned());
            put.push(new.unwrap_or_else(|| slot.emptied()));
        }
        let new = Group {
            gap: Arc::clone(&group.gap),
            slots: put.into(),
        };
        let only = |group: Arc<Group>| {
            let mut state = State::default();
            state.groups = state.groups.with(&[], &[group]);
            state
        };
        let between = difference(&only(Arc::clone(group)), &only(Arc::new(new)));
        if let Difference::Parts { slots, .. } = between {
            swaps.extend(slots);
        }
    }
    Ok(swaps)
}

/// The sizes that the file had when what comes was made on its last line.
fn tails_that_come(difference: &Difference, is_back: bool) -> Box<dyn Iterator<Item = u64> + '_> {
    match difference {
        Difference::Parts {
            puts,
            gone,
            slots,
            bulks,
            ..
        } => {
            let (_, bulks) = turned(&bulks.out, &bulks.put, is_back);
            let (_, puts) = turned(&puts.out, &puts.put, is_back);
            let (_, gone) = turned(&gone.out, &gone.put, is_back);
            let slots = slots.iter().filter(move |swap| {
                let (_, put) = turned(&swap.out, &swap.put, is_back);
                put.iter().any(|slot| slot.new.is_some())
            });
            Box::new(
                puts.iter()
                    .filter_map(|put| put.tail)
                    .chain(gone.iter().filter_map(|gone| gone.tail))
                    .chain(slots.filter_map(|swap| swap.gap.tail))
                    .chain(bulks.iter().filter_map(|bulk| bulk.tail)),
            )
        }
        Difference::Everything(state) if is_back && state.has_tail() => {
            let groups = state.groups.iter().filter(|group| group.is_shown());
            Box::new(
                state
                    .puts
                    .iter()
                    .filter_map(|put| put.tail)
                    .chain(state.gone.iter().filter_map(|gone| gone.tail))
                    .chain(groups.filter_map(|group| group.gap.tail))
                    .chain(state.bulks.iter().filter_map(|bulk| bulk.tail)),
            )
        }
        Difference::Everything(_) => Box::new(std::iter::empty()),
    }
}

// ------------------------------------------------------------------ what it takes

/// The texts that a change holds itself.
fn texts_of(change: &Change) -> impl Iterator<Item = *const u8> + use<> {
    let text = match &change.does {
        Does::Set { text, .. } | Does::Replace { text } | Does::Insert { text, .. } => {
            Some(text.as_ptr())
        }
        Does::Rename { .. } | Does::Delete { .. } | Does::Bulk(_) => None,
    };
    text.into_iter()
}

fn allocated(bytes: usize) -> u64 {
    if bytes == 0 {
        return 0;
    }
    (bytes + ALLOCATED_BYTES) as u64
}

fn steps_bytes(path: &[PathStep]) -> u64 {
    let names = path.iter().map(|step| match step {
        PathStep::Key(name) => allocated(name.capacity()),
        PathStep::Position(_) => 0,
    });
    allocated(size_of_val(path)) + names.sum::<u64>()
}

fn path_bytes(path: &ContainerPath) -> u64 {
    match path {
        ContainerPath::File => 0,
        ContainerPath::Inside { steps, .. } => steps_bytes(steps),
    }
}

fn names_bytes(names: &Names) -> u64 {
    allocated(size_of_val::<[_]>(names))
}

fn change_bytes(change: &Change) -> u64 {
    let own = match &change.does {
        // The names of the value are those that its new text has, too.
        Does::Set { path, text, .. } => steps_bytes(path) + allocated(text.len()),
        Does::Rename {
            path,
            which,
            to,
            is_one: _,
        } => {
            let of = |member: &Member| names_bytes(&member.object) + names_bytes(&member.value);
            steps_bytes(path) + which.as_ref().map_or(0, of) + allocated(to.len())
        }
        Does::Replace { text } => allocated(text.len()),
        Does::Insert { text, gap, .. } => {
            let beside = [Some(&gap.comma), Some(&gap.space), gap.lead.as_ref()];
            let beside = beside
                .into_iter()
                .flatten()
                .map(|text| allocated(text.len()));
            let text = if change.is_text_shared { 0 } else { text.len() };
            allocated(size_of::<Gap>()) + beside.sum::<u64>() + allocated(text)
        }
        Does::Delete { .. } => 0,
        Does::Bulk(bulk) => bulk.bytes(),
    };
    let shown = allocated(change.before.len()) + allocated(change.after.len());
    allocated(size_of::<Change>()) + own + shown
}

/// `shared` are the texts that are counted with a change.
fn difference_bytes(difference: &Difference, shared: &HashSet<*const u8>) -> u64 {
    let Difference::Parts {
        puts,
        gone,
        slots,
        fixed,
        ..
    } = difference
    else {
        return 0;
    };
    // A bulk change brings one text to many places.
    let known = std::cell::RefCell::new(HashSet::new());
    let text = |text: &Arc<[u8]>| {
        if shared.contains(&text.as_ptr()) || !known.borrow_mut().insert(text.as_ptr()) {
            0
        } else {
            allocated(text.len())
        }
    };
    // The value that a text took the place of is shared by all texts that hold a part of it.
    let parts = |parts: &[Part], seq: u64| {
        let own = parts.iter().filter(|part| part.seq == seq);
        let brought = own.filter_map(|part| part.brought.as_ref());
        let brought = brought.filter(|one| known.borrow_mut().insert(Arc::as_ptr(one).cast()));
        let brought = brought.map(|one| {
            let names = [&one.replaced, &one.around].into_iter().flatten();
            let names = names.filter(|names| known.borrow_mut().insert(names.as_ptr().cast()));
            allocated(size_of::<Brought>())
                + allocated(size_of_val(&*one.anchors))
                + names.map(names_bytes).sum::<u64>()
        });
        allocated(size_of_val(parts)) + brought.sum::<u64>()
    };
    let refs = |out: usize, put: usize| {
        allocated(out * size_of::<usize>()) + allocated(put * size_of::<usize>())
    };
    let of_puts = puts
        .put
        .iter()
        .map(|put| allocated(size_of::<Put>()) + parts(&put.parts, put.seq) + text(&put.text));
    let of_slots = slots.iter().map(|swap| {
        let news = swap.put.iter().filter_map(|slot| slot.new.as_ref());
        let news = news
            .map(|new| allocated(size_of::<New>()) + parts(&new.parts, new.seq) + text(&new.text));
        size_of::<SlotSwap>() as u64
            + allocated(size_of_val(&*swap.out))
            + allocated(size_of_val(&*swap.put))
            + news.sum::<u64>()
    });
    allocated(size_of::<Difference>())
        + refs(puts.out.len(), puts.put.len())
        + refs(gone.out.len(), gone.put.len())
        + refs(fixed.out.len(), fixed.put.len())
        + fixed.put.len() as u64 * allocated(size_of::<Fixed>())
        + of_puts.sum::<u64>()
        + gone.put.len() as u64 * allocated(size_of::<Gone>())
        + of_slots.sum::<u64>()
        + if slots.is_empty() {
            0
        } else {
            ALLOCATED_BYTES as u64
        }
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::jsonl::Lines;
    use crate::limits::SEEN_MAX_BYTES;
    use crate::overlay::Seen;
    use crate::overlay::changes::join::Slot;
    use crate::overlay::changes::join::Which;

    #[test]
    fn a_change_remembers_its_place() {
        let long = "y".repeat(10_000);
        let text = format!(
            "{{\"a\":1,\"b\":\"{long}\"}}\n{}[2]\n3\n",
            "0\n".repeat(2_000)
        );
        let bytes = Arc::new(text.clone().into_bytes());
        let file: Arc<dyn Container> =
            Arc::new(Lines::new(Arc::clone(&bytes) as Arc<dyn ReadAt>, 0, None));
        file.index(&Cancel::new()).expect("an index");
        let at = Place {
            path: ContainerPath::File,
            container: Arc::clone(&file),
        };
        let mut steps = Steps::new(file, FileKind::Jsonl);
        let mut add = |record: u64, change: NewChange| {
            let record = Some(RecordId::File(record));
            let ready = steps.add(&at, record, &change, &Cancel::new());
            assert!(steps.apply(ready.expect("it can be made")).is_changed);
            steps.overlay().state.clone()
        };
        let set = |name: &str, text: &str| NewChange::Set {
            path: vec![PathStep::Key(name.to_owned())],
            text: text.to_owned(),
        };
        let check = |seen: &Seen, place: Span| {
            assert!(seen.span.len() <= SEEN_MAX_BYTES, "{seen:?}");
            assert!(seen.span.start <= place.start, "{seen:?}");
            let end = place.end.min(seen.span.start + SEEN_MAX_BYTES);
            assert!(end <= seen.span.end, "{seen:?}");
            let now: [u8; 32] = Sha256::digest(&bytes[seen.span.range()]).into();
            assert_eq!(seen.hash, now);
        };
        let find = |part: &str| text.find(part).expect("the text has it") as u64;
        let state = add(0, set("a", "10"));
        let first = Arc::clone(state.puts.iter().next().expect("a value"));
        let seen = |seen: &Option<Seen>| seen.clone().expect("it was seen");
        check(&seen(&first.seen), Span::new(5, 6));
        // It begins with the file, and there is some of what follows.
        assert_eq!(seen(&first.seen).span.start, 0);
        assert!(seen(&first.seen).span.end > 6);
        // The same place once more: what was there at first still counts.
        let state = add(0, set("a", "11"));
        let second = state.puts.iter().next().expect("a value");
        assert_eq!(second.seen, first.seen);
        // A long value: not all of it.
        let state = add(0, set("b", "0"));
        let value = state.puts.iter().nth(1).expect("the other value");
        check(&seen(&value.seen), value.span);
        assert_eq!(seen(&value.seen).span.len(), SEEN_MAX_BYTES);
        let two = find("[2]");
        let state = add(two, NewChange::Delete);
        let gone = state.gone.iter().next().expect("a record");
        let of_gone = seen(&gone.seen);
        check(&of_gone, Span::new(two, two + 3));
        assert!(of_gone.span.start < two && of_gone.span.end > two + 3);
        // The place behind the last line, up to the end of the file.
        let text = "[4]".to_owned();
        let state = add(find("3\n"), NewChange::Insert { text });
        let group = state.groups.iter().next().expect("a new record");
        let end = bytes.len() as u64;
        check(&group.gap.seen, Span::new(end - 1, end - 1));
        assert_eq!(group.gap.seen.span.end, end);
    }

    /// Each text knows from where its bytes came. That can take more than the bytes.
    #[test]
    fn parts_are_counted() {
        let text: Arc<[u8]> = vec![b'1'; 1_000].into();
        let parts = |count: usize| -> Box<[Part]> { vec![Part::whole(1, None); count].into() };
        let of_put = |count| {
            let put = Put {
                span: Span::new(0, 1),
                text: Arc::clone(&text),
                parts: parts(count),
                seq: 1,
                seen: None,
                tail: None,
            };
            let mut difference = Difference::default();
            if let Difference::Parts { puts, .. } = &mut difference {
                puts.put = [Arc::new(put)].into();
            }
            difference_bytes(&difference, &HashSet::new())
        };
        let of_new = |count| {
            let new = New {
                text: Arc::clone(&text),
                parts: parts(count),
                seq: 1,
            };
            let gap = Gap {
                at: 0,
                list: None,
                after: None,
                number: None,
                before: crate::overlay::changes::join::Side::Nothing,
                behind: crate::overlay::changes::join::Side::Nothing,
                comma: Box::default(),
                space: Box::default(),
                lead: None,
                seen: Seen {
                    span: Span::default(),
                    hash: [0; 32],
                },
                tail: None,
            };
            let slot = Slot {
                sequence: 1,
                new: Some(Arc::new(new)),
            };
            let difference = Difference::of_slots(SlotSwap {
                gap: Arc::new(gap),
                at: 0,
                out: Box::default(),
                put: [slot].into(),
            });
            difference_bytes(&difference, &HashSet::new())
        };
        let more = 999 * size_of::<Part>() as u64;
        assert_eq!(of_put(1_000) - of_put(1), more);
        assert_eq!(of_new(1_000) - of_new(1), more);
        // The names of a value count, too, and once for all parts of its text.
        let of_names = |count: usize, pieces: usize| {
            let names = match count {
                1 => Names::from([Which::File(0)]),
                _ => Names::from([Which::File(0); 10]),
            };
            let part = Part::of_bulk(1, &names, false, Some(names.clone()));
            let put = Put {
                span: Span::new(0, 1),
                text: Arc::clone(&text),
                parts: vec![part; pieces].into(),
                seq: 1,
                seen: None,
                tail: None,
            };
            let mut difference = Difference::default();
            if let Difference::Parts { puts, .. } = &mut difference {
                puts.put = [Arc::new(put)].into();
            }
            difference_bytes(&difference, &HashSet::new())
        };
        let more = 9 * (size_of::<Which>() + size_of::<u64>()) as u64;
        assert_eq!(of_names(10, 1) - of_names(1, 1), more);
        assert_eq!(of_names(10, 5) - of_names(1, 5), more);
        // So do those of the object around a new member.
        let of_member = |around: &Names| {
            let put = Put {
                span: Span::new(0, 1),
                text: Arc::clone(&text),
                parts: [Part::of_bulk(1, around, false, None)].into(),
                seq: 1,
                seen: None,
                tail: None,
            };
            let mut difference = Difference::default();
            if let Difference::Parts { puts, .. } = &mut difference {
                puts.put = [Arc::new(put)].into();
            }
            difference_bytes(&difference, &HashSet::new())
        };
        let around = Names::from([Which::File(0); 10]);
        let anchors = 9 * size_of::<u64>() as u64;
        let more = of_member(&around) - of_member(&[Which::File(0)].into());
        assert_eq!(more, anchors + names_bytes(&around));
        // One text in many places counts once.
        let put = |at: u64| {
            Arc::new(Put {
                span: Span::new(at, at + 1),
                text: Arc::clone(&text),
                parts: Box::default(),
                seq: 1,
                seen: None,
                tail: None,
            })
        };
        let of_many = |count: u64| {
            let mut difference = Difference::default();
            if let Difference::Parts { puts, .. } = &mut difference {
                puts.put = (0..count).map(put).collect();
            }
            difference_bytes(&difference, &HashSet::new())
        };
        assert!(of_many(100) < of_many(1) + 99 * 300, "{}", of_many(100));
    }

    /// No step is known that comes here: whatever takes a list away was there before the
    /// change, and then it was refused. If one does, two texts would stand in one place.
    #[test]
    fn a_change_is_not_made_again_in_a_list_that_is_gone() {
        let cancel = Cancel::new();
        let bytes: Arc<dyn ReadAt> = Arc::new(b"[[1]]\n".to_vec());
        let file: Arc<dyn Container> = Arc::new(Lines::new(Arc::clone(&bytes), 0, None));
        let containers = crate::doc::Containers::new();
        let steps = vec![PathStep::Position(0)];
        let path = ContainerPath::Inside { record: 0, steps };
        let list = containers.open(&*file, &path, &cancel);
        let at = |path, container| Place { path, container };
        let list = at(path, list.expect("a list"));
        list.container.index(&cancel).expect("an index");
        let root = at(ContainerPath::File, Arc::clone(&file));
        let steps = Steps::new(file, FileKind::Jsonl);
        let state_after = |at: &Place, record: u64, change: &NewChange| {
            let ready = steps.add(at, Some(RecordId::File(record)), change, &cancel);
            let ready = ready.expect("it can be made");
            let Doing::New(done) = ready.doing else {
                panic!("it changes something");
            };
            (ready.overlay.state.clone(), done.entries)
        };
        let text = "9".to_owned();
        let (_, inside) = state_after(&list, 2, &NewChange::Replace { text });
        let Entries::Added(inside) = inside else {
            panic!("it was added");
        };
        let again = |state: &State| {
            let tail = steps.tail(&cancel).expect("a file");
            let maker = steps.maker(state, 1, (&*bytes, tail), &cancel);
            maker.again(&inside).map(|made| made.is_some())
        };
        assert!(again(&State::default()).expect("the list is there"));
        let (gone, _) = state_after(&root, 0, &NewChange::Delete);
        assert!(matches!(again(&gone), Err(Refused::IsDeleted)));
        let (path, text) = (vec![PathStep::Position(0)], "0".to_owned());
        let (replaced, _) = state_after(&root, 0, &NewChange::Set { path, text });
        let refused = again(&replaced);
        assert!(matches!(refused, Err(Refused::File(Error::ContainerGone))));
    }
}
