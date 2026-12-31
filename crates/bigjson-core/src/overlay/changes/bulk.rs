//! Changes of all records in a set: what one is, which records it has, and the step that
//! adds one.
//!
//! What it makes of a record of the file is worked out when somebody looks at it: see
//! `settle`. Only new records in its set get their text at once, because they are in memory.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};

use crate::cancel::Cancel;
use crate::cond::quoted;
use crate::container::{
    Chunk, Container, Direction, LongRecords, Place as At, Query, Record, Walk, room_for,
};
use crate::error::Error;
use crate::limits::{
    BULK_CHANGES_MAX, CHANGE_TEXT_MAX_BYTES, CURRENT_SPLICES_MAX, PENDING_MAX_BYTES,
    TESTED_RECORD_MAX_BYTES,
};
use crate::overlay::changes::join::{
    Difference, Fresh, List, Names, New, Part, Slot, SlotSwap, State, Swap, edited, which_at,
};
use crate::overlay::changes::settle::is_crowded;
use crate::overlay::changes::single::Maker;
use crate::overlay::changes::{Action, Place, Refused};
use crate::overlay::text::{Act, Style, act, respaced};
use crate::overlay::{Frozen, Splice};
use crate::pass::Matches;
use crate::path::{ContainerPath, FieldPath, FieldStep, PathStep};
use crate::record::RecordId;
use crate::scan::machine::{Machine, Step};
use crate::scan::validate;
use crate::span::Span;

/// A bulk change in the list.
pub(super) struct Bulk {
    pub seq: u64,
    pub at: Arc<Place>,
    /// Where the value of its container starts.
    pub list: List,
    pub set: Frozen,
    /// As it was given, for the list.
    pub action: Action,
    /// The text of [`Action::Set`] as it is put in.
    text: Arc<[u8]>,
    pub label: Arc<str>,
    /// The size of the file, when the set has its last line and that has no line end.
    pub tail: Option<u64>,
}

impl std::fmt::Debug for Bulk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bulk")
            .field("seq", &self.seq)
            .field("list", &self.list)
            .field("action", &self.action)
            .finish_non_exhaustive()
    }
}

/// Where a record stands in its chunk, as far as the caller knows it.
#[derive(Clone, Copy, Debug)]
pub(super) enum Stands {
    /// The start of the chunk, and its place in it.
    InChunk(u64, u32),
    /// Its number, when the index knew it.
    Number(Option<u64>),
}

impl Bulk {
    /// The part of the file in which its records lie.
    pub fn extent(&self) -> Span {
        match self.list {
            None => Span::new(0, u64::MAX),
            Some(_) => self.at.container.extent().span,
        }
    }

    pub fn is_delete(&self) -> bool {
        self.action == Action::Delete
    }

    fn path(&self) -> &[FieldStep] {
        match &self.action {
            Action::Set { path, .. } | Action::Remove { path } | Action::Rename { path, .. } => {
                &path.0
            }
            Action::Delete => &[],
        }
    }

    /// Whether its path can lead to a member of the records of a container inside its own
    /// ones, by the last step to that container. The names there are those in the file, and
    /// `renamed` tells those that a bulk change has given since. What comes before that step
    /// is not compared.
    pub fn leads_into(&self, last: Option<&PathStep>, renamed: impl Fn(&str) -> bool) -> bool {
        let [before @ .., _, FieldStep::Key(_)] = self.path() else {
            return false;
        };
        match (before.last(), last) {
            (Some(FieldStep::Key(name)), Some(PathStep::Key(own))) => name == own || renamed(name),
            (Some(FieldStep::Key(_)), _) | (_, Some(PathStep::Key(_))) => false,
            _ => true,
        }
    }

    /// Whether it gives a member this name.
    pub fn renames_to(&self, name: &str) -> bool {
        matches!(&self.action, Action::Rename { to, .. } if to == name)
    }

    /// Whether it can make a field in the records themselves. With more steps it changes a
    /// value that a record has already.
    pub fn is_of_records(&self) -> bool {
        self.path().len() <= 1
    }

    /// A record with the field to which its path leads, and nothing else. `None` when it makes
    /// none, and when `is_gone` says so of its name.
    pub fn made(&self, is_gone: impl Fn(&str) -> bool) -> Option<Vec<u8>> {
        let name = match (&self.action, self.path().last()) {
            (Action::Set { .. }, None) => return Some(self.text.to_vec()),
            (Action::Set { .. }, Some(FieldStep::Key(name))) => name,
            (Action::Rename { to, .. }, _) => to,
            _ => return None,
        };
        (!is_gone(name)).then(|| format!("{{{}:null}}", quoted(name)).into_bytes())
    }

    /// Whether it takes this name out of every record in which `earlier` can have put it. Only
    /// the same path and the same set are known to hold all of them.
    pub fn takes(&self, name: &str, earlier: &Self) -> bool {
        let is_taken = match &self.action {
            // One that gives the same name again makes the field itself.
            Action::Remove { path } | Action::Rename { path, .. } => {
                let around = earlier
                    .path()
                    .split_last()
                    .map_or(&[][..], |(_, around)| around);
                matches!(path.0.split_last(), Some((FieldStep::Key(own), before))
                    if own == name && before == around)
            }
            // Another record stands there.
            Action::Set { path, .. } => path.0.is_empty(),
            // It still has its fields, and can be restored.
            Action::Delete => false,
        };
        let is_same = |(one, other): (&(Chunk, Matches), &(Chunk, Matches))| {
            one.0.span == other.0.span && one.1 == other.1
        };
        let (own, before) = (&self.set, &earlier.set);
        is_taken
            && self.list == earlier.list
            && own.chunks.len() == before.chunks.len()
            && own.inserted == before.inserted
            && own.chunks.iter().zip(&*before.chunks).all(is_same)
    }

    /// How deep in a record the objects lie whose members it changes.
    pub fn depth(&self) -> u64 {
        match &self.action {
            Action::Set { path, .. } | Action::Remove { path } | Action::Rename { path, .. } => {
                (path.0.len() as u64).saturating_sub(1)
            }
            Action::Delete => 0,
        }
    }

    /// How many records of the file are in its set.
    pub fn count_in_file(&self) -> u64 {
        self.set.count - self.set.inserted.len() as u64
    }

    /// The numbers of the new records in its set.
    pub fn new_ones(&self) -> impl Iterator<Item = u64> {
        self.set.inserted.iter().filter_map(|id| match id {
            RecordId::Inserted { sequence, .. } => Some(*sequence),
            RecordId::File(_) => None,
        })
    }

    /// Whether a new record is in its set.
    pub fn has_new(&self, sequence: u64) -> bool {
        // They were sorted when it was made.
        let of = |id: &RecordId| match id {
            RecordId::Inserted { sequence, .. } => *sequence,
            RecordId::File(_) => 0,
        };
        self.set
            .inserted
            .binary_search_by_key(&sequence, of)
            .is_ok()
    }

    /// Whether a record of its container that starts at `start` is in its set.
    pub fn holds(&self, start: u64, stands: Stands, cancel: &Cancel) -> Result<bool, Error> {
        let chunks = &self.set.chunks;
        let after = chunks.partition_point(|(chunk, _)| chunk.span.start <= start);
        // An empty container has a chunk without a byte at the start of the next one.
        let Some((chunk, matches)) = after.checked_sub(1).map(|index| &chunks[index]) else {
            return Ok(false);
        };
        let is_last_line = chunk.span.is_empty() && chunk.span.start == start;
        if !chunk.span.contains(start) && !is_last_line {
            return Ok(false);
        }
        match matches {
            Matches::None => return Ok(false),
            Matches::All(_) => return Ok(true),
            Matches::List(_) | Matches::Bits(_) => {}
        }
        let position = match stands {
            Stands::InChunk(chunk_start, position) if chunk_start == chunk.span.start => position,
            Stands::InChunk(..) => self.position(chunk, start, None, cancel)?,
            Stands::Number(number) => self.position(chunk, start, number, cancel)?,
        };
        Ok(has(matches, position))
    }

    /// The place of a record in its chunk.
    fn position(
        &self,
        chunk: &Chunk,
        start: u64,
        number: Option<u64>,
        cancel: &Cancel,
    ) -> Result<u32, Error> {
        let container = &self.at.container;
        let known = container.chunk(chunk.index);
        let known = known.filter(|known| known.span.start == chunk.span.start);
        let first = chunk.first.or(known.and_then(|known| known.first));
        if let (Some(number), Some(first)) = (number, first) {
            return Ok(u32::try_from(number.saturating_sub(first)).unwrap_or(u32::MAX));
        }
        // The index did not know the number then, or does not know it yet.
        if let Some(first) = first {
            let query = Query {
                from: At::Record(start),
                direction: Direction::Forward,
                count: 1,
                inclusive: true,
            };
            let found = container.records(&query, cancel)?;
            if let Some(number) = found.records.first().and_then(|one| one.number.exact()) {
                return Ok(u32::try_from(number.saturating_sub(first)).unwrap_or(u32::MAX));
            }
        }
        let alone = Mutex::new(());
        let how = Walk {
            cancel,
            alone: &alone,
            long: &LongRecords::default(),
        };
        let mut position = u32::MAX;
        container.walk(chunk, how, &mut |walked| {
            if walked.record.start == start {
                position = walked.position;
            }
            Ok(())
        })?;
        Ok(position)
    }

    /// Whether it has records of a chunk, of which `starts` are the places of the records.
    pub fn is_in(&self, starts: Span) -> bool {
        let chunks = &self.set.chunks;
        let first = chunks.partition_point(|(chunk, _)| chunk.span.end <= starts.start);
        chunks[first..]
            .iter()
            .take_while(|(chunk, _)| chunk.span.start < starts.end)
            .any(|(_, matches)| *matches != Matches::None)
    }

    /// Its matches in a chunk that starts there.
    pub fn matches(&self, chunk: &Chunk) -> Option<&Matches> {
        let chunks = &self.set.chunks;
        let index = chunks.partition_point(|(one, _)| one.span.start < chunk.span.start);
        let (one, matches) = chunks.get(index)?;
        (one.span.start == chunk.span.start).then_some(matches)
    }

    /// What it does to the text of one record. `None`: nothing, because the record is not
    /// valid, has nothing at the path, or would become too large.
    pub fn act(&self, record: &[u8], cancel: &Cancel) -> Result<Option<Vec<Splice>>, Error> {
        acted(record, &self.action, &self.text, cancel)
    }

    /// The splices of [`act`](Self::act) with what each brings from where. `which` tells the
    /// value that starts at a place of the record.
    pub fn brought(
        &self,
        record: &[u8],
        splices: Vec<Splice>,
        which: impl Fn(u64) -> Option<Names>,
    ) -> Result<Vec<Fresh>, Error> {
        let Action::Set { path, .. } = &self.action else {
            // Nobody asks for a name.
            let of_name = |splice| Fresh::whole(splice, Part::whole(0, None));
            return Ok(splices.into_iter().map(of_name).collect());
        };
        // Of all members with one name a path means one, so the object tells the value.
        let owners = matches!(path.0.last(), Some(FieldStep::Key(_)))
            .then(|| owners(record, &splices))
            .transpose()?;
        let of = |at: u64| which(at).ok_or(Error::Fault);
        let fresh = splices.into_iter().enumerate().map(|(index, splice)| {
            let is_added = splice.span.is_empty() && !record.is_empty();
            let owner = owners
                .as_ref()
                .map(|owners| of(owners[index]))
                .transpose()?;
            let replaced = if is_added {
                None
            } else {
                Some(of(splice.span.start)?)
            };
            let around = owner.as_ref().or(replaced.as_ref()).ok_or(Error::Fault)?;
            let whole = Part::of_bulk(self.seq, around, owner.is_none(), replaced.clone());
            let part = |start: usize| Part {
                start: start as u64,
                ..whole.clone()
            };
            let parts = if is_added {
                // The name stands before the value, and white space can stand behind it.
                let end = splice.text.trim_ascii_end().len();
                let start = end - self.text.len();
                let mut parts = vec![Part::whole(0, None), part(start)];
                if end < splice.text.len() {
                    parts.push(Part {
                        start: end as u64,
                        ..Part::whole(0, None)
                    });
                }
                parts.into()
            } else {
                [part(0)].into()
            };
            Ok(Fresh { splice, parts })
        });
        fresh.collect()
    }

    /// The memory that it takes, about.
    pub fn bytes(&self) -> u64 {
        let texts = self.text.len() + self.label.len() + action_bytes(&self.action);
        let pieces = 5 * super::ALLOCATED_BYTES;
        self.set.bytes() + (size_of::<Self>() + texts + pieces) as u64
    }
}

fn action_bytes(action: &Action) -> usize {
    let of_path = |path: &FieldPath| {
        let names = path.0.iter().map(|step| match step {
            FieldStep::Key(name) => name.capacity() + super::ALLOCATED_BYTES,
            FieldStep::Position(_) | FieldStep::Each => 0,
        });
        size_of_val(&*path.0) + names.sum::<usize>()
    };
    match action {
        Action::Set { path, text } => of_path(path) + text.capacity(),
        Action::Remove { path } => of_path(path),
        Action::Rename { path, to } => of_path(path) + to.capacity(),
        Action::Delete => 0,
    }
}

/// Where the object starts in which each of the splices of a set puts a value: in the place of
/// one, or as a new member behind the last one.
fn owners(record: &[u8], splices: &[Splice]) -> Result<Vec<u64>, Error> {
    let mut owners = Vec::with_capacity(splices.len());
    let mut open: Vec<u64> = Vec::new();
    let mut machine = Machine::strict(0);
    while let Some(next) = splices.get(owners.len()) {
        let place = next.span.start;
        match machine.next(record, 0, true) {
            Step::Start { at, depth, .. } => {
                open.truncate(depth as usize);
                if at == place && !next.span.is_empty() {
                    owners.push(*open.last().ok_or(Error::Fault)?);
                }
                open.push(at);
            }
            // The first value that ends behind the place and has begun before it.
            Step::End { at, depth } => {
                let start = open.get(depth as usize).copied().ok_or(Error::Fault)?;
                if next.span.is_empty() && start < place && place < at {
                    owners.push(start);
                }
            }
            Step::Key { .. } => {}
            Step::More | Step::Done | Step::Fault(_) => return Err(Error::Fault),
        }
    }
    Ok(owners)
}

/// What an action makes of one record, with `text` as that of a set. `None`: nothing. A record
/// above [`TESTED_RECORD_MAX_BYTES`] stays as it is, and so does one that would grow above it
/// or get more splices than one record may have.
pub(super) fn acted(
    record: &[u8],
    action: &Action,
    text: &[u8],
    cancel: &Cancel,
) -> Result<Option<Vec<Splice>>, Error> {
    let (path, what) = match action {
        Action::Set { path, .. } => (path, Act::Set(text)),
        Action::Remove { path } => (path, Act::Remove),
        Action::Rename { path, to } => (path, Act::Rename(to)),
        Action::Delete => return Ok(None),
    };
    if record.len() as u64 > TESTED_RECORD_MAX_BYTES {
        return Ok(None);
    }
    let splices = match act(record, path, what, cancel) {
        Err(Error::TooLarge { .. }) => return Ok(None),
        splices => splices?,
    };
    if splices.is_empty() || size_with(record.len() as u64, &splices) > TESTED_RECORD_MAX_BYTES {
        return Ok(None);
    }
    Ok(Some(splices))
}

/// The size of a text after these splices.
pub(super) fn size_with(size: u64, splices: &[Splice]) -> u64 {
    let sum = |of: fn(&Splice) -> u64| splices.iter().map(of).sum::<u64>();
    size + sum(|splice| splice.text.len() as u64) - sum(|splice| splice.span.len())
}

/// The text with these splices.
pub(super) fn text_with(text: &[u8], splices: &[Splice]) -> Vec<u8> {
    let size = size_with(text.len() as u64, splices);
    let mut new = Vec::with_capacity(room_for(usize::try_from(size).unwrap_or(0)));
    let mut at = 0;
    for splice in splices {
        let span = splice.span.range();
        new.extend_from_slice(&text[at..span.start]);
        new.extend_from_slice(&splice.text);
        at = span.end;
    }
    new.extend_from_slice(&text[at..]);
    new
}

// -------------------------------------------------------------------------- the set

pub(super) fn has(matches: &Matches, position: u32) -> bool {
    match matches {
        Matches::None => false,
        Matches::All(records) => position < *records,
        Matches::List(positions) => positions.binary_search(&position).is_ok(),
        Matches::Bits(bits) => {
            let byte = usize::try_from(position / 8).unwrap_or(usize::MAX);
            bits.get(byte)
                .is_some_and(|byte| byte >> (position % 8) & 1 == 1)
        }
    }
}

/// The positions of the matches, going up.
pub(super) fn positions(matches: &Matches) -> Box<dyn Iterator<Item = u32> + '_> {
    match matches {
        Matches::None => Box::new(std::iter::empty()),
        Matches::All(records) => Box::new(0..*records),
        Matches::List(positions) => Box::new(positions.iter().copied()),
        Matches::Bits(bits) => {
            let all = (0..).step_by(8).zip(&**bits);
            Box::new(all.flat_map(|(first, byte)| {
                let is_set = move |bit: &u32| byte >> bit & 1 == 1;
                (0..8).filter(is_set).map(move |bit| first + bit)
            }))
        }
    }
}

/// How many there are, all or only those before a position.
pub(super) fn count_before(matches: &Matches, position: u32) -> u64 {
    positions(matches).take_while(|one| *one < position).count() as u64
}

/// The smaller one of the two forms, as a pass makes them.
fn matches_of(positions: Vec<u32>, records: u32) -> Matches {
    if positions.is_empty() {
        return Matches::None;
    }
    if positions.len() as u64 == u64::from(records) {
        return Matches::All(records);
    }
    let size = usize::try_from(records.div_ceil(8)).unwrap_or(usize::MAX);
    if size_of_val(&*positions) < size {
        return Matches::List(positions.into());
    }
    let mut bits = vec![0_u8; size];
    for position in positions {
        bits[position as usize / 8] |= 1 << (position % 8);
    }
    Matches::Bits(bits.into())
}

impl Frozen {
    /// A set of the records at these positions of each chunk, which has so many, and of new
    /// ones. Only for tests and benchmarks: the matches of a filter come from
    /// [`Filtered::freeze`](crate::pass::Filtered::freeze).
    #[doc(hidden)]
    #[must_use]
    pub fn from_positions(chunks: Vec<(Chunk, u32, Vec<u32>)>, inserted: Vec<RecordId>) -> Self {
        let in_file: usize = chunks.iter().map(|(_, _, positions)| positions.len()).sum();
        let count = (in_file + inserted.len()) as u64;
        let chunks = chunks.into_iter();
        let chunks =
            chunks.map(|(chunk, records, positions)| (chunk, matches_of(positions, records)));
        Self {
            chunks: chunks.collect(),
            inserted,
            count,
        }
    }

    /// Without some positions of some chunks, which are named by where they start.
    fn without(self, gone: &BTreeMap<u64, HashSet<u32>>) -> Self {
        if gone.is_empty() {
            return self;
        }
        let mut count = self.count;
        let left = |(chunk, matches): &(Chunk, Matches)| {
            let Some(gone) = gone.get(&chunk.span.start) else {
                return (*chunk, matches.clone());
            };
            let before = count_before(matches, u32::MAX);
            let left: Vec<u32> = positions(matches).filter(|at| !gone.contains(at)).collect();
            count -= before - left.len() as u64;
            // How many records the chunk has is told only by the largest position.
            let records = match matches {
                Matches::All(records) => *records,
                Matches::Bits(bits) => u32::try_from(8 * bits.len()).unwrap_or(u32::MAX),
                _ => left.last().map_or(0, |last| last + 1),
            };
            (*chunk, bits_or_list(left, records))
        };
        let chunks = self.chunks.iter().map(left).collect();
        Self {
            chunks,
            inserted: self.inserted,
            count,
        }
    }
}

/// As [`matches_of`], when nobody knows whether these are all records of the chunk.
fn bits_or_list(positions: Vec<u32>, records: u32) -> Matches {
    match matches_of(positions, records) {
        Matches::All(records) => Matches::List((0..records).collect()),
        matches => matches,
    }
}

// ------------------------------------------------------------------------- the step

/// A bulk change that was worked out, and what it does to all that is pending.
pub(super) struct MadeBulk {
    pub bulk: Arc<Bulk>,
    pub difference: Difference,
}

/// What a step is given.
pub(super) struct NewBulk {
    pub at: Arc<Place>,
    pub set: Frozen,
    pub action: Action,
    pub label: Arc<str>,
}

/// The number of bulk changes has a limit: each read of a record goes through all of them.
pub(super) fn check_count(state: &State) -> Result<(), Refused> {
    if state.bulks.len() >= BULK_CHANGES_MAX {
        return Err(Refused::TooManyBulk);
    }
    Ok(())
}

/// A text of [`Action::Set`] as it is put in: one for all records, so it is not spaced like
/// each of them. Only a line end in it goes, which would break a file of lines.
fn text_for_all(text: &str) -> Result<Vec<u8>, Refused> {
    let valid = validate(text.as_bytes()).map_err(Refused::NotJson)?;
    if text.contains(['\n', '\r']) {
        let line = Style::Line { is_wide: false };
        return respaced(text, &line).map_err(Refused::NotJson);
    }
    Ok(text.as_bytes()[valid.span.range()].to_vec())
}

/// The text that an action puts in: none but for a set.
pub(super) fn text_of(action: &Action) -> Result<Arc<[u8]>, Refused> {
    let check_size = |text: &str| {
        let bytes = text.len() as u64;
        if bytes > CHANGE_TEXT_MAX_BYTES {
            let limit = CHANGE_TEXT_MAX_BYTES;
            return Err(Refused::File(Error::TooLarge { bytes, limit }));
        }
        Ok(())
    };
    Ok(match action {
        Action::Set { text, .. } => {
            check_size(text)?;
            text_for_all(text)?.into()
        }
        Action::Rename { to, .. } => {
            check_size(to)?;
            Arc::default()
        }
        Action::Remove { .. } | Action::Delete => Arc::default(),
    })
}

/// Makes a bulk change. `None`: its set has no record.
pub(super) fn make(maker: &Maker<'_>, new: NewBulk) -> Result<Option<MadeBulk>, Refused> {
    let NewBulk {
        at,
        mut set,
        action,
        label,
    } = new;
    let text = text_of(&action)?;
    maker.check_place(&at)?;
    let list = super::single::list_of(&at);
    if action == Action::Delete {
        let gone = deleted_already(maker, &at, list, &set)?;
        set = set.without(&gone);
    }
    let of = |id: &RecordId| match id {
        RecordId::Inserted { sequence, .. } => Some(*sequence),
        RecordId::File(_) => None,
    };
    set.inserted.sort_by_key(of);
    if set.count == 0 {
        return Ok(None);
    }
    let bulk = Bulk {
        seq: maker.seq,
        tail: tail(maker, &at, list, &set),
        at,
        list,
        set,
        action,
        text,
        label,
    };
    // All that lies in a record of an earlier set is worked out together.
    if let Some(unit) = maker.unit_around(list)?
        && is_crowded(maker.base, unit.text, u64::MAX, Some(&bulk))
    {
        return Err(Refused::File(Error::TooLarge {
            bytes: bulk.count_in_file(),
            limit: CURRENT_SPLICES_MAX as u64,
        }));
    }
    let bulk = Arc::new(bulk);
    let mut difference = on_new_records(maker, &bulk, None)?;
    if let Difference::Parts { bulks, .. } = &mut difference {
        *bulks = Swap {
            out: Box::default(),
            put: [Arc::clone(&bulk)].into(),
        };
    }
    Ok(Some(MadeBulk { bulk, difference }))
}

/// The size of the file, when a set has something in its last line and that has no line end.
fn tail(maker: &Maker<'_>, at: &Place, list: List, set: &Frozen) -> Option<u64> {
    let start = maker.tail.start?;
    let is_in = match at.path {
        ContainerPath::Inside { .. } => list.is_some_and(|list| list >= start),
        // The last line is the last record of the last chunk in which one starts.
        ContainerPath::File => {
            let mut chunks = set.chunks.iter();
            let found = chunks.find(|(chunk, _)| chunk.span.contains(start));
            found.is_some_and(|(chunk, matches)| match matches {
                Matches::None => false,
                Matches::All(_) => true,
                matches => {
                    let first = chunk.first;
                    let last = at.container.progress();
                    let position = first.filter(|_| last.done).and_then(|first| {
                        u32::try_from((last.records + 1).checked_sub(first + 1)?).ok()
                    });
                    // Not known: it may be in the set.
                    position.is_none_or(|position| has(matches, position))
                }
            })
        }
    };
    is_in.then_some(maker.tail.size)
}

/// The records of a set that are marked deleted, as positions in the chunks that start there.
fn deleted_already(
    maker: &Maker<'_>,
    at: &Place,
    list: List,
    set: &Frozen,
) -> Result<BTreeMap<u64, HashSet<u32>>, Refused> {
    let mut all: BTreeMap<u64, HashSet<u32>> = BTreeMap::new();
    let container = &at.container;
    let mut take = |chunk: &Chunk, gone: &mut dyn Iterator<Item = u32>| {
        let mine = set
            .chunks
            .binary_search_by_key(&chunk.span.start, |(one, _)| one.span.start);
        let Ok(mine) = mine else {
            return;
        };
        let gone: Vec<u32> = gone.filter(|at| has(&set.chunks[mine].1, *at)).collect();
        if !gone.is_empty() {
            all.entry(chunk.span.start).or_default().extend(gone);
        }
    };
    for gone in maker.state.gone.iter().filter(|gone| gone.list == list) {
        let chunk = container.chunk_at(gone.span.start);
        let Some(chunk) = chunk.and_then(|index| container.chunk(index)) else {
            continue;
        };
        let query = Query {
            from: At::Record(gone.span.start),
            direction: Direction::Forward,
            count: 1,
            inclusive: true,
        };
        let found = container.records(&query, maker.cancel)?;
        let number = found.records.first().and_then(|one| one.number.exact());
        if let (Some(number), Some(first)) = (number, chunk.first)
            && let Ok(position) = u32::try_from(number.saturating_sub(first))
        {
            take(&chunk, &mut std::iter::once(position));
        }
    }
    for bulk in &*maker.state.bulks {
        if bulk.list != list || !bulk.is_delete() {
            continue;
        }
        for (chunk, matches) in &*bulk.set.chunks {
            if *matches != Matches::None {
                take(chunk, &mut *positions(matches));
            }
        }
    }
    Ok(all)
}

/// The new records of its set get their new text, or go. `only`: those that stand there.
pub(super) fn on_new_records(
    maker: &Maker<'_>,
    bulk: &Bulk,
    only: Option<Span>,
) -> Result<Difference, Refused> {
    if bulk.set.inserted.is_empty() {
        return Ok(Difference::default());
    }
    let fixed = maker.fixed_around(bulk.list)?;
    let state = fixed.as_ref().map_or(maker.state, |fixed| &fixed.state);
    if state.rests(bulk.list, bulk.seq) {
        return Ok(Difference::default());
    }
    let mut slots = Vec::new();
    let mut bytes = 0;
    for group in state.groups.iter() {
        let gap = &group.gap;
        if gap.list != bulk.list
            || only.is_some_and(|only| gap.at < only.start || only.end < gap.at)
        {
            continue;
        }
        let changed = group.slots.iter().map(|slot| {
            let Some(new) = slot.new.as_ref().filter(|_| bulk.has_new(slot.sequence)) else {
                return Ok(None);
            };
            if maker.cancel.is_cancelled() {
                return Err(Refused::File(Error::Cancelled));
            }
            let new = match on_new(bulk, new, maker.cancel)? {
                OnNew::Same => return Ok(None),
                OnNew::Gone => None,
                OnNew::Other(new) => Some(new),
            };
            // They would stand in memory one by one, however many there are.
            bytes += new.as_ref().map_or(0, |new| new.text.len() as u64);
            if bytes > PENDING_MAX_BYTES {
                return Err(Refused::NoRoom);
            }
            Ok(Some(Slot {
                sequence: slot.sequence,
                new,
            }))
        });
        let changed: Vec<Option<Slot>> = changed.collect::<Result<_, _>>()?;
        let is_changed = |slot: &Option<Slot>| slot.is_some();
        let (Some(first), Some(last)) = (
            changed.iter().position(is_changed),
            changed.iter().rposition(is_changed),
        ) else {
            continue;
        };
        let out: Box<[Slot]> = group.slots[first..=last].into();
        let put = changed.into_iter().skip(first).zip(&out);
        slots.push(SlotSwap {
            gap: Arc::clone(gap),
            at: first,
            put: put
                .map(|(new, old)| new.unwrap_or_else(|| old.clone()))
                .collect(),
            out,
        });
    }
    let difference = Difference::Parts {
        puts: Swap::default(),
        gone: Swap::default(),
        slots,
        fixed: Swap::default(),
        bulks: Swap::default(),
    };
    Ok(match fixed {
        None => difference,
        Some(fixed) => fixed.with(maker.state, difference),
    })
}

/// What a bulk change makes of a new record.
pub(super) enum OnNew {
    Same,
    Gone,
    Other(Arc<New>),
}

pub(super) fn on_new(bulk: &Bulk, new: &New, cancel: &Cancel) -> Result<OnNew, Error> {
    if bulk.is_delete() {
        return Ok(OnNew::Gone);
    }
    let Some(splices) = bulk.act(&new.text, cancel)? else {
        return Ok(OnNew::Same);
    };
    let fresh = bulk.brought(&new.text, splices, |at| which_at(&new.parts, at))?;
    let (text, parts) = edited(new, &fresh);
    Ok(OnNew::Other(Arc::new(New {
        text,
        parts,
        seq: bulk.seq,
    })))
}

/// The record of a container that holds a place of the file: its text begins there or before,
/// and ends there or behind. An empty place at its end is behind it. One whose end is not
/// known yet may hold it.
pub(super) fn record_around(
    container: &dyn Container,
    place: Span,
    cancel: &Cancel,
) -> Result<Option<Record>, Error> {
    let ask = |from, count, inclusive| {
        let query = Query {
            from,
            direction: Direction::Backward,
            count,
            inclusive,
        };
        container.records(&query, cancel)
    };
    let is_before = |record: &&Record| record.start <= place.start;
    let near = ask(At::Offset(place.start), 2, true)?.records;
    let mut record = near.iter().rev().find(is_before).copied();
    // The first one behind the place can be so large that the answer stops at it.
    if record.is_none()
        && let Some(first) = near.first()
    {
        record = ask(At::Record(first.start), 1, false)?.records.pop();
    }
    Ok(record.filter(|record| {
        let holds = |end| {
            place.end <= end && (place.start < end || Span::new(record.text_start, end) == place)
        };
        record.text_start <= place.start && record.text_end.is_none_or(holds)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At the limit a record is changed, one byte above it is not looked at. What comes out
    /// has the same limit.
    #[test]
    fn a_record_above_the_limit_is_left_alone() {
        let path = || FieldPath(vec![FieldStep::Key("a".to_owned())]);
        let acts = |size: usize, old: &str, text: &str| {
            let around = r#"{"a":,"p":""}"#;
            let long = "p".repeat(size - old.len() - around.len());
            let record = format!(r#"{{"a":{old},"p":"{long}"}}"#);
            assert_eq!(record.len(), size);
            let action = Action::Set {
                path: path(),
                text: text.to_owned(),
            };
            let splices = acted(record.as_bytes(), &action, text.as_bytes(), &Cancel::new());
            splices.expect("nothing stops it").is_some()
        };
        let most = usize::try_from(TESTED_RECORD_MAX_BYTES).expect("it fits in memory");
        assert!(acts(most, "1", "2"));
        assert!(!acts(most + 1, "1", "2"));
        assert!(acts(most - 1, "1", "22"));
        assert!(!acts(most, "1", "22"));
        // Also when it would be small enough afterwards.
        assert!(!acts(most + 1, "11", "2"));
    }

    /// The forms of a set give the same answers.
    #[test]
    fn a_set_has_its_positions() {
        for records in [1, 7, 8, 9, 200] {
            for step in [1, 2, 9, 100] {
                let chosen: Vec<u32> = (0..records).step_by(step).collect();
                let matches = matches_of(chosen.clone(), records);
                assert_eq!(positions(&matches).collect::<Vec<_>>(), chosen);
                for at in 0..records + 9 {
                    assert_eq!(has(&matches, at), chosen.contains(&at), "{at} of {records}");
                    let before = chosen.iter().filter(|one| **one < at).count() as u64;
                    assert_eq!(count_before(&matches, at), before);
                }
            }
        }
        assert_eq!(matches_of(Vec::new(), 5), Matches::None);
        assert_eq!(matches_of(vec![0, 1], 2), Matches::All(2));
        assert!(matches!(matches_of(vec![3], 500), Matches::List(_)));
        assert!(matches!(
            matches_of((0..90).collect(), 100),
            Matches::Bits(_)
        ));
    }
}
