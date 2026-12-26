//! The list of changes, and the steps that make them, take them back and do them again.
//!
//! A step keeps what lies between the two states around it, so undo and redo read nothing
//! and cost what the step has changed.

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use crate::cancel::Cancel;
use crate::container::Container;
use crate::error::Error;
use crate::kind::FileKind;
use crate::limits::PENDING_CHANGES_MAX;
use crate::overlay::changes::join::{
    Difference, Gap, Gone, New, Part, Put, Slot, SlotSwap, State, Swap, turned,
};
use crate::overlay::changes::single::{Change, Does, Maker, Reach, Tail, Target};
use crate::overlay::changes::sorted::Placed;
use crate::overlay::changes::{ALLOCATED_BYTES, Applied, NewChange, Overlay, Place, Refused};
use crate::path::{ContainerPath, PathStep};
use crate::record::RecordId;
use crate::source::ReadAt;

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
            }),
            file,
            kind,
            list: Vec::new(),
            done: Vec::new(),
            undone: Vec::new(),
            done_bytes: 0,
            undone_bytes: 0,
            next_seq: 1,
            next_sequence: 1,
            tail: None,
        }
    }

    pub fn overlay(&self) -> &Arc<Overlay> {
        &self.overlay
    }

    pub fn list(&self) -> &[Arc<Change>] {
        &self.list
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
        let id = made.change.makes().map(|_| made.change.record);
        let done = Done {
            entries: Entries::Added(Arc::new(made.change)),
            difference: Arc::new(made.difference),
            bytes,
        };
        let mut ready = self.ready(state, Doing::New(done), Some(tail), self.done_bytes + bytes);
        ready.applied.seq = Some(self.next_seq);
        ready.applied.id = id;
        Ok(ready)
    }

    pub fn undo(&self, cancel: &Cancel) -> Result<Ready, Refused> {
        self.walk(self.done.last(), true, Doing::Undo, cancel)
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
        Ok(self.ready(state, doing, Some(tail), steps))
    }

    pub fn discard(&self) -> Ready {
        if self.list.is_empty() {
            return self.nothing();
        }
        let bytes = (size_of_val(&*self.list) + size_of::<Difference>() + 2 * ALLOCATED_BYTES)
            as u64
            + self.overlay.state.bytes();
        let done = Done {
            entries: Entries::Taken(self.list.as_slice().into()),
            difference: Arc::new(Difference::Everything(self.overlay.state.clone())),
            bytes,
        };
        let steps = self.done_bytes + bytes;
        self.ready(State::default(), Doing::New(done), self.tail, steps)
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
        let reach = self.reach_around(reverted.reach);
        let tail = self.tail(cancel)?;
        let bytes = self.file.bytes();
        let before = &self.overlay.state;
        let mut state = before.with(&cleared(before, reach, reverted), false);
        let mut shared = HashSet::new();
        for change in &self.list {
            if is_taken(change) || !change.reach.meets(reach) {
                continue;
            }
            if cancel.is_cancelled() {
                return Err(Error::Cancelled.into());
            }
            if let Some(seen) = &change.seen {
                seen.check(&*bytes, cancel)?;
            }
            shared.extend(texts_of(change));
            let maker = self.maker(&state, change.seq, (&*bytes, tail), cancel);
            match maker.again(change) {
                Ok(Some(difference)) => state = state.with(&difference, false),
                Ok(None) => {}
                Err(Refused::File(
                    error @ (Error::Cancelled | Error::Changed | Error::Read(_) | Error::Fault),
                )) => return Err(error.into()),
                // What it changes is not there now. It stays in the list, and does something
                // again when that comes back.
                Err(_) => {}
            }
        }
        let difference = difference_in(before, &state, reach, reverted);
        let taken: Box<[Arc<Change>]> = self
            .list
            .iter()
            .filter(|change| is_taken(change))
            .cloned()
            .collect();
        let bytes = size_of_val(&*taken) as u64 + difference_bytes(&difference, &shared);
        let done = Done {
            entries: Entries::Taken(taken),
            difference: Arc::new(difference),
            bytes,
        };
        let state = before.with(&done.difference, false);
        let steps = self.done_bytes + bytes;
        Ok(self.ready(state, Doing::New(done), Some(tail), steps))
    }

    /// The part of the file in which a change can be noticed, by whatever way.
    fn reach_around(&self, reach: Reach) -> Reach {
        // One that meets the largest of them holds it or lies in it. So whatever is larger
        // than this change meets it, and all are found in one go.
        let meets = |all: Reach, change: &Arc<Change>| {
            if change.reach.meets(all) {
                all.with(change.reach)
            } else {
                all
            }
        };
        self.list.iter().fold(reach, meets)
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
                self.enter(&done.entries, false);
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
                self.enter(&step.entries, true);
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
                self.enter(&step.entries, false);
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

    fn enter(&mut self, entries: &Entries, is_back: bool) {
        match (entries, is_back) {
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

/// Everything in the reach of a change, to be taken out.
fn cleared(state: &State, reach: Reach, change: &Change) -> Difference {
    if reach.new.is_none() {
        return state.inside(reach.span);
    }
    let slot = slot_of(state, change).filter(|(_, _, slot)| slot.new.is_some());
    slot.map_or_else(Difference::default, |(gap, at, slot)| {
        Difference::of_slots(SlotSwap {
            gap: Arc::clone(gap),
            at,
            out: [slot.clone()].into(),
            put: [slot.emptied()].into(),
        })
    })
}

/// The slot of the new record that a change makes or changes.
fn slot_of<'s>(state: &'s State, change: &Change) -> Option<(&'s Arc<Gap>, usize, &'s Slot)> {
    let (gap, sequence) = match (&change.does, &change.target) {
        (Does::Insert { gap, sequence, .. }, _) => (gap.key(), *sequence),
        (_, Some(Target::New { gap, sequence })) => (*gap, *sequence),
        _ => return None,
    };
    let group = state.groups.get(gap)?;
    let index = group
        .slots
        .iter()
        .position(|slot| slot.sequence == sequence)?;
    Some((&group.gap, index, &group.slots[index]))
}

/// What lies between two states that are the same outside of `reach`.
fn difference_in(before: &State, after: &State, reach: Reach, change: &Change) -> Difference {
    if reach.new.is_some() {
        let (Some((gap, at, old)), Some((_, _, new))) =
            (slot_of(before, change), slot_of(after, change))
        else {
            return Difference::default();
        };
        if is_same_new(old.new.as_ref(), new.new.as_ref()) {
            return Difference::default();
        }
        return Difference::of_slots(SlotSwap {
            gap: Arc::clone(gap),
            at,
            out: [old.clone()].into(),
            put: [new.clone()].into(),
        });
    }
    let (
        Difference::Parts {
            puts: old_puts,
            gone: old_gone,
            ..
        },
        Difference::Parts {
            puts: new_puts,
            gone: new_gone,
            ..
        },
    ) = (before.inside(reach.span), after.inside(reach.span))
    else {
        return Difference::default();
    };
    let mut slots = Vec::new();
    for old in before.groups.iter() {
        let is_inside = reach.span.start < old.gap.at && old.gap.at < reach.span.end;
        let Some(new) = after.groups.get(old.gap.key()).filter(|_| is_inside) else {
            continue;
        };
        debug_assert_eq!(old.slots.len(), new.slots.len(), "no place comes or goes");
        for (at, (old_slot, new_slot)) in old.slots.iter().zip(&new.slots).enumerate() {
            if !is_same_new(old_slot.new.as_ref(), new_slot.new.as_ref()) {
                slots.push(SlotSwap {
                    gap: Arc::clone(&old.gap),
                    at,
                    out: [old_slot.clone()].into(),
                    put: [new_slot.clone()].into(),
                });
            }
        }
    }
    let is_same_put = |one: &Put, other: &Put| {
        (one.span, one.seq) == (other.span, other.seq)
            && is_same_text(&one.text, &other.text)
            && one.parts == other.parts
    };
    Difference::Parts {
        puts: without_same(old_puts.out, new_puts.out, is_same_put),
        gone: without_same(old_gone.out, new_gone.out, |one: &Gone, other| {
            (one.span, one.seq) == (other.span, other.seq)
        }),
        slots,
    }
}

fn is_same_text(one: &Arc<[u8]>, other: &Arc<[u8]>) -> bool {
    Arc::ptr_eq(one, other) || one == other
}

fn is_same_new(one: Option<&Arc<New>>, other: Option<&Arc<New>>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => {
            Arc::ptr_eq(one, other)
                || one.seq == other.seq
                    && one.parts == other.parts
                    && is_same_text(&one.text, &other.text)
        }
        (None, None) => true,
        _ => false,
    }
}

/// Leaves out what is in both.
fn without_same<T: Placed>(
    out: Box<[Arc<T>]>,
    put: Box<[Arc<T>]>,
    is_same: impl Fn(&T, &T) -> bool,
) -> Swap<T> {
    let mut stays = Vec::new();
    let mut comes = Vec::with_capacity(put.len());
    let mut out = out.into_iter().peekable();
    for new in put {
        while let Some(old) = out.next_if(|old| old.key() < new.key()) {
            stays.push(old);
        }
        match out.next_if(|old| old.key() == new.key()) {
            Some(old) if is_same(&old, &new) => {}
            Some(old) => {
                stays.push(old);
                comes.push(new);
            }
            None => comes.push(new),
        }
    }
    stays.extend(out);
    Swap {
        out: stays.into(),
        put: comes.into(),
    }
}

/// The sizes that the file had when what comes was made on its last line.
fn tails_that_come(difference: &Difference, is_back: bool) -> Box<dyn Iterator<Item = u64> + '_> {
    match difference {
        Difference::Parts { puts, gone, slots } => {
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
                    .chain(slots.filter_map(|swap| swap.gap.tail)),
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
                    .chain(groups.filter_map(|group| group.gap.tail)),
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
        Does::Rename { .. } | Does::Delete { .. } => None,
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

fn change_bytes(change: &Change) -> u64 {
    let own = match &change.does {
        Does::Set { path, text, .. } => steps_bytes(path) + allocated(text.len()),
        Does::Rename { path, to, .. } => steps_bytes(path) + allocated(to.len()),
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
    };
    let shown = allocated(change.before.len()) + allocated(change.after.len());
    allocated(size_of::<Change>()) + own + shown
}

/// `shared` are the texts that are counted with a change.
fn difference_bytes(difference: &Difference, shared: &HashSet<*const u8>) -> u64 {
    let Difference::Parts { puts, gone, slots } = difference else {
        return 0;
    };
    let text = |text: &Arc<[u8]>| {
        if shared.contains(&text.as_ptr()) {
            0
        } else {
            allocated(text.len())
        }
    };
    let parts = |parts: &[Part]| allocated(size_of_val(parts));
    let refs = |out: usize, put: usize| {
        allocated(out * size_of::<usize>()) + allocated(put * size_of::<usize>())
    };
    let of_puts = puts
        .put
        .iter()
        .map(|put| allocated(size_of::<Put>()) + parts(&put.parts) + text(&put.text));
    let of_slots = slots.iter().map(|swap| {
        let news = swap.put.iter().filter_map(|slot| slot.new.as_ref());
        let news =
            news.map(|new| allocated(size_of::<New>()) + parts(&new.parts) + text(&new.text));
        size_of::<SlotSwap>() as u64
            + allocated(size_of_val(&*swap.out))
            + allocated(size_of_val(&*swap.put))
            + news.sum::<u64>()
    });
    allocated(size_of::<Difference>())
        + refs(puts.out.len(), puts.put.len())
        + refs(gone.out.len(), gone.put.len())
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
    use crate::span::Span;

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
        check(&first.seen, Span::new(5, 6));
        // It begins with the file, and there is some of what follows.
        assert_eq!(first.seen.span.start, 0);
        assert!(first.seen.span.end > 6);
        // The same place once more: what was there at first still counts.
        let state = add(0, set("a", "11"));
        let second = state.puts.iter().next().expect("a value");
        assert_eq!(second.seen, first.seen);
        // A long value: not all of it.
        let state = add(0, set("b", "0"));
        let value = state.puts.iter().nth(1).expect("the other value");
        check(&value.seen, value.span);
        assert_eq!(value.seen.span.len(), SEEN_MAX_BYTES);
        let two = find("[2]");
        let state = add(two, NewChange::Delete);
        let gone = state.gone.iter().next().expect("a record");
        check(&gone.seen, Span::new(two, two + 3));
        assert!(gone.seen.span.start < two && gone.seen.span.end > two + 3);
        // The place behind the last line, up to the end of the file.
        let text = "[4]".to_owned();
        let state = add(find("3\n"), NewChange::Insert { text });
        let group = state.groups.iter().next().expect("a new record");
        let end = bytes.len() as u64;
        check(&group.gap.seen, Span::new(end - 1, end - 1));
        assert_eq!(group.gap.seen.span.end, end);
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
