//! The changes as they lie over one container, and what is not the same at two moments.
//!
//! What is pending is kept by its place in the file, and nobody writes down to which record
//! it belongs: the same change belongs to a record in each container around it. So a chunk is
//! asked which of its records hold one of those places.
//!
//! What a bulk change makes of a record is worked out here, each time that somebody asks. Only
//! when a record around the container is in the set of one, all that lies in that record is
//! worked out once and kept: see [`Over::unit`].

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

use crate::cancel::Cancel;
use crate::container::{
    Chunk, Container, Direction, LongRecords, Place as At, Query, Record, Walk,
};
use crate::error::Error;
use crate::limits::{CURRENT_SPLICES_MAX, DRAW_CHECK_MAX_BYTES, TESTED_RECORD_MAX_BYTES};
use crate::overlay::changes::bulk::{Bulk, Stands, positions, record_around};
use crate::overlay::changes::join::{Difference, Group, List, Slot, State, span_holds};
use crate::overlay::changes::read::{end_of, paths_to};
use crate::overlay::changes::settle::{Of, Outcome, Settling};
use crate::overlay::changes::single::list_of;
use crate::overlay::changes::{Overlay, Place, steps};
use crate::overlay::{Current, Differs, Inserted, Laid, Look, Mark, Marks, Now, Splice};
use crate::path::{ContainerPath, PathStep};
use crate::record::RecordId;
use crate::scan::decode_string;
use crate::span::Span;

/// With more places in a chunk it is read once, instead of asking for each of them.
const ASKED_ONE_BY_ONE_MAX: usize = 8;

/// A place in the file at which something is pending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Touch {
    span: Span,
    what: What,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    /// Another value or name.
    Text,
    /// A record that is marked deleted.
    Record,
    /// Between two records of a list: new ones stand there.
    Between,
}

impl Touch {
    /// Whether a record is another one because of it.
    fn is_in(self, record: Span) -> bool {
        match self.what {
            What::Text => span_holds(record, self.span),
            What::Record => record.start <= self.span.start && self.span.end <= record.end,
            What::Between => record.start < self.span.start && self.span.end < record.end,
        }
    }

    /// Whether a container that starts at `list` comes or goes with it.
    fn is_over(self, list: List) -> bool {
        self.what != What::Between && list.is_some_and(|start| self.span.contains(start))
    }

    /// New records of a container are not in one of its records.
    fn of_group(group: &Group, list: List) -> Option<Self> {
        (group.gap.list != list && group.is_shown()).then_some(Self {
            span: Span::new(group.gap.at, group.gap.at),
            what: What::Between,
        })
    }
}

fn span_of(record: &Record) -> Option<Span> {
    record.text_end.map(|end| Span::new(record.start, end))
}

/// The places for the long records of all chunks whose marks are worked out, by whichever
/// thread: many at once would take the memory of a record each. A thread that has one here asks
/// for no other one here: what lies in a record is walked with places of its own, see
/// [`Settling::each`].
static ROOM: LazyLock<(Mutex<()>, LongRecords)> = LazyLock::new(Default::default);

/// How a chunk is walked with them.
pub(super) fn in_room(cancel: &Cancel) -> Walk<'_> {
    let (alone, long) = &*ROOM;
    Walk {
        cancel,
        alone,
        long,
    }
}

/// Gets a record, its place in the chunk, and its text in the file if that was read.
type EachOf<'e> = dyn FnMut(&Of, u64, Option<&[u8]>) -> Result<(), Error> + 'e;

/// The records of a container that hold a place, for one chunk after the other.
struct Holders {
    container: Arc<dyn Container>,
    list: List,
    /// The last step to the container, as in the file. `None`: it is a record, or the file.
    last: Option<PathStep>,
    /// The last answer about a place behind a chunk. Many chunks before it ask the same.
    behind: Mutex<Option<(Touch, Option<u64>)>>,
}

impl Holders {
    fn new(place: &Place) -> Self {
        Self {
            container: Arc::clone(&place.container),
            list: list_of(place),
            last: match &place.path {
                ContainerPath::File => None,
                ContainerPath::Inside { steps, .. } => steps.last().cloned(),
            },
            behind: Mutex::default(),
        }
    }

    /// The record that holds a place. One whose end is not known yet may hold it.
    fn holder(&self, touch: Touch, cancel: &Cancel) -> Result<Option<Record>, Error> {
        let ask = |from, count, inclusive| {
            let query = Query {
                from,
                direction: Direction::Backward,
                count,
                inclusive,
            };
            self.container.records(&query, cancel)
        };
        let is_before = |record: &&Record| record.start <= touch.span.start;
        let near = ask(At::Offset(touch.span.start), 2, true)?.records;
        let mut record = near.iter().rev().find(is_before).copied();
        // The first one behind the place can be so large that the answer stops at it.
        if record.is_none()
            && let Some(first) = near.first()
        {
            record = ask(At::Record(first.start), 1, false)?.records.pop();
        }
        Ok(record.filter(|record| span_of(record).is_none_or(|span| touch.is_in(span))))
    }

    /// Whether a place behind a chunk belongs to the last record that starts in it.
    fn reaches_back(&self, touch: Touch, chunk: &Chunk, cancel: &Cancel) -> Result<bool, Error> {
        let lock = || self.behind.lock().unwrap_or_else(PoisonError::into_inner);
        let known = lock().filter(|(known, _)| *known == touch);
        let start = match known {
            Some((_, start)) => start,
            None => {
                let holder = self.holder(touch, cancel)?;
                let start = holder.map(|record| record.start);
                // Only what does not change when the index goes on.
                if holder.is_some_and(|record| record.text_end.is_some()) {
                    *lock() = Some((touch, start));
                }
                start
            }
        };
        Ok(start.is_some_and(|start| chunk.span.contains(start)))
    }

    fn check(&self, chunk: &Chunk) -> Result<(), Error> {
        // A chunk of lines can have grown since.
        let known = self.container.chunk(chunk.index);
        if known.is_some_and(|known| known.span.start == chunk.span.start) {
            Ok(())
        } else {
            Err(Error::Fault)
        }
    }

    /// One bit for each record of the chunk that holds one of the places. They are in
    /// order and start in the chunk, except the last one, which may lie behind it. `None`:
    /// no record.
    fn bits(
        &self,
        chunk: &Chunk,
        touches: &[Touch],
        cancel: &Cancel,
    ) -> Result<Option<Bits>, Error> {
        let mut touches = touches;
        if let Some((last, before)) = touches.split_last()
            && last.span.start >= chunk.span.end
            && !self.reaches_back(*last, chunk, cancel)?
        {
            touches = before;
        }
        if touches.is_empty() {
            return Ok(None);
        }
        if touches.len() <= ASKED_ONE_BY_ONE_MAX
            && let Some(bits) = self.one_by_one(chunk, touches, cancel)?
        {
            return Ok(Some(bits).filter(|bits| !bits.0.is_empty()));
        }
        let mut bits = Bits::default();
        self.walk(chunk, cancel, &mut |record, position| {
            let Some(span) = span_of(record) else {
                bits.set(u64::from(position));
                return;
            };
            let rest = touches.partition_point(|touch| touch.span.start < span.start);
            touches = &touches[rest..];
            let mut inside = touches
                .iter()
                .take_while(|touch| touch.span.start <= span.end);
            if inside.any(|touch| touch.is_in(span)) {
                bits.set(u64::from(position));
            }
        })?;
        Ok(Some(bits).filter(|bits| !bits.0.is_empty()))
    }

    /// `None` when the index does not know the numbers of the records yet.
    fn one_by_one(
        &self,
        chunk: &Chunk,
        touches: &[Touch],
        cancel: &Cancel,
    ) -> Result<Option<Bits>, Error> {
        let known = self.container.chunk(chunk.index);
        let Some(first) = chunk.first.or(known.and_then(|known| known.first)) else {
            return Ok(None);
        };
        let mut bits = Bits::default();
        for touch in touches {
            let Some(record) = self.holder(*touch, cancel)? else {
                continue;
            };
            let Some(number) = record.number.exact() else {
                return Ok(None);
            };
            // One that starts in an earlier chunk only goes on here.
            if let Some(position) = number.checked_sub(first) {
                bits.set(position);
            }
        }
        Ok(Some(bits))
    }

    /// Calls `each` for every record of the chunk with its text in the file.
    fn records_of(
        &self,
        chunk: &Chunk,
        cancel: &Cancel,
        each: &mut EachOf<'_>,
    ) -> Result<(), Error> {
        self.container.walk(chunk, in_room(cancel), &mut |walked| {
            let stands = Stands::InChunk(chunk.span.start, walked.position);
            let of = Of::record(self.list, &walked.record);
            // The end of a record that is still being indexed is that of the file.
            let size = self.container.bytes().size();
            let of = of.unwrap_or(Of {
                list: self.list,
                start: walked.record.start,
                text: Span::new(walked.record.text_start, size),
                stands,
            });
            let position = u64::from(walked.position);
            each(&Of { stands, ..of }, position, walked.text)
        })?;
        Ok(())
    }

    /// All records of the chunk.
    fn all(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Bits>, Error> {
        let mut bits = Bits::default();
        self.walk(chunk, cancel, &mut |_, position| {
            bits.set(u64::from(position));
        })?;
        Ok(Some(bits).filter(|bits| !bits.0.is_empty()))
    }

    fn walk(
        &self,
        chunk: &Chunk,
        cancel: &Cancel,
        each: &mut dyn FnMut(&Record, u32),
    ) -> Result<(), Error> {
        self.container.walk(chunk, in_room(cancel), &mut |walked| {
            each(&walked.record, walked.position);
            Ok(())
        })?;
        Ok(())
    }
}

#[derive(Default)]
struct Bits(Vec<u64>);

impl Bits {
    fn set(&mut self, at: u64) {
        let word = usize::try_from(at / 64).unwrap_or(usize::MAX);
        if self.0.len() <= word {
            self.0.resize(word + 1, 0);
        }
        self.0[word] |= 1 << (at % 64);
    }

    fn clear(&mut self, at: u64) {
        let word = usize::try_from(at / 64).unwrap_or(usize::MAX);
        if let Some(word) = self.0.get_mut(word) {
            *word &= !(1 << (at % 64));
        }
    }

    fn is_empty(&self) -> bool {
        self.0.iter().all(|word| *word == 0)
    }

    fn add(&mut self, other: &Self) {
        if self.0.len() < other.0.len() {
            self.0.resize(other.0.len(), 0);
        }
        for (word, other) in self.0.iter_mut().zip(&other.0) {
            *word |= other;
        }
    }
}

/// The bits of a chunk.
struct Marked {
    touched: Bits,
    deleted: Bits,
}

/// The changes at one moment over one container.
pub(super) struct Over {
    state: State,
    holders: Holders,
    /// The container lies in a record that is marked deleted, or in a value that is another
    /// one now. So none of its records is there any more.
    is_gone: bool,
    /// See [`Unit`]. Not there yet, or it could not be read.
    unit: OnceLock<Option<Unit>>,
    /// For the containers in which bulk changes were made, by their starts: whether one of
    /// their records is another one now.
    inside: Mutex<HashMap<u64, bool>>,
    inserted: OnceLock<Vec<Inserted>>,
    deleted: OnceLock<u64>,
}

/// The record around the container that bulk changes have in their sets, as they leave it. It
/// has at most [`TESTED_RECORD_MAX_BYTES`], and there is one for each [`Over`].
struct Unit {
    /// What lies in it. `None`: nothing was worked out, because the record is only deleted.
    state: Option<State>,
    is_gone: bool,
}

impl Over {
    pub fn new(state: State, place: &Place) -> Self {
        let holders = Holders::new(place);
        Self {
            is_gone: state.fate_of_list(holders.list).is_some(),
            state,
            holders,
            unit: OnceLock::new(),
            inside: Mutex::default(),
            inserted: OnceLock::new(),
            deleted: OnceLock::new(),
        }
    }

    /// Bulk changes whose sets can have a record around the container.
    fn has_bulks_around(&self) -> bool {
        let start = self.holders.list;
        start.is_some_and(|start| {
            let is_around = |bulk: &Arc<Bulk>| {
                let extent = bulk.extent();
                bulk.list.is_none_or(|list| list < start) && start < extent.end
            };
            self.state.bulks.iter().any(is_around)
        })
    }

    /// Whether the record around the container is in the set of a bulk change.
    fn is_in_set_of(&self, bulk: &Bulk, cancel: &Cancel) -> Result<bool, Error> {
        let Some(start) = self.holders.list else {
            return Ok(false);
        };
        let place = Span::new(start, start);
        match record_around(&*bulk.at.container, place, cancel)? {
            Some(record) => bulk.holds(record.start, Stands::Number(record.number.exact()), cancel),
            None => Ok(false),
        }
    }

    /// `None`: no bulk change has a record around the container in its set.
    fn unit(&self, cancel: &Cancel) -> Result<Option<&Unit>, Error> {
        if let Some(unit) = self.unit.get() {
            return Ok(unit.as_ref());
        }
        let list = self.holders.list;
        let unit = match list.filter(|_| self.has_bulks_around()) {
            None => None,
            Some(start) => {
                let settling = Settling::to_look(cancel);
                let around = settling.around(&self.state, Span::new(start, start), None)?;
                let settled = match &around.unit {
                    None => None,
                    Some(of) => settling.record(&self.state, of, None, u64::MAX)?,
                };
                let is_replaced = settled
                    .as_ref()
                    .is_some_and(|state| state.fate_of_list(list).is_some());
                // Also of one that is gone the records look as they did last.
                let is_gone = self.is_gone || is_replaced || around.is_deleted;
                (is_gone || settled.is_some()).then_some(Unit {
                    state: settled,
                    is_gone,
                })
            }
        };
        Ok(self.unit.get_or_init(|| unit).as_ref())
    }

    /// Whether the container is gone, and the state to look at.
    fn seen(&self, cancel: &Cancel) -> Result<(bool, &State, bool), Error> {
        Ok(match self.unit(cancel)? {
            Some(Unit { state, is_gone }) => match state {
                Some(state) => (*is_gone, state, true),
                None => (*is_gone, &self.state, false),
            },
            None => (self.is_gone, &self.state, false),
        })
    }

    /// The bulk changes that delete records of this container.
    fn deletes<'a>(&self, state: &'a State, is_settled: bool) -> Vec<&'a Arc<Bulk>> {
        let list = self.holders.list;
        let is_fixed = |seq| list.is_some_and(|start| state.is_fixed(start, seq));
        let bulks = state.bulks.iter();
        bulks
            .filter(|bulk| !is_settled && bulk.list == list && bulk.is_delete())
            .filter(|bulk| !is_fixed(bulk.seq))
            .collect()
    }

    /// Bits of the records of a chunk that bulk changes have in their sets, or that have a
    /// container with such records in them: those that are other ones now, and the deleted.
    fn bulk_marks(&self, chunk: &Chunk, marks: &mut Marked, cancel: &Cancel) -> Result<(), Error> {
        let list = self.holders.list;
        let own: Vec<&Arc<Bulk>> = self.state.bulks.iter().filter(|b| b.list == list).collect();
        let own_here = own.iter().filter(|bulk| bulk.is_in(chunk.span));
        let own_here: Vec<_> = own_here.copied().collect();
        let holders = self.holders_in(chunk, cancel)?;
        if own_here.is_empty() && holders.is_empty() {
            return Ok(());
        }
        // A delete tells its records without reading them.
        if holders.is_empty()
            && own_here.iter().all(|bulk| bulk.is_delete())
            && self.state.fixed.is_empty()
            && own_here.iter().all(|bulk| bulk.matches(chunk).is_some())
        {
            for bulk in own_here {
                for position in bulk.matches(chunk).into_iter().flat_map(positions) {
                    marks.touched.set(u64::from(position));
                    marks.deleted.set(u64::from(position));
                }
            }
            return Ok(());
        }
        let settling = Settling::to_look(cancel);
        self.holders
            .records_of(chunk, cancel, &mut |of, position, raw| {
                let is_holder = holders.contains(&of.start);
                let is_own = if is_holder {
                    // One that is too large is only looked through.
                    !settling.on_record(&self.state, &own_here, of)?.is_empty()
                } else {
                    let mut own = own_here.iter();
                    own.try_fold(false, |is_own, bulk| {
                        Ok::<bool, Error>(is_own || bulk.holds(of.start, of.stands, cancel)?)
                    })?
                };
                if !is_own && !is_holder {
                    return Ok(());
                }
                // There can be very many records in it, and one is enough.
                let is_touched = self.state.is_touched(of.span());
                if !is_own && is_touched && of.text.len() > TESTED_RECORD_MAX_BYTES {
                    return Ok(());
                }
                if !is_own && !is_touched {
                    if self.is_touched_inside(of, cancel)? {
                        marks.touched.set(position);
                    }
                    return Ok(());
                }
                let state = match settling.outcome(&self.state, of, raw)? {
                    Outcome::Nothing => return Ok(()),
                    Outcome::Splices(_) => {
                        marks.touched.set(position);
                        return Ok(());
                    }
                    Outcome::State(state) => state,
                };
                let is_deleted = state.is_deleted(of.start);
                if is_deleted {
                    marks.deleted.set(position);
                }
                if is_deleted || state.is_touched(of.span()) {
                    marks.touched.set(position);
                } else {
                    marks.touched.clear(position);
                }
                Ok(())
            })
    }

    /// The records that start in a chunk and have a container in them in which bulk changes
    /// were made.
    fn holders_in(&self, chunk: &Chunk, cancel: &Cancel) -> Result<HashSet<u64>, Error> {
        let mut holders = HashSet::new();
        let extent = self.holders.container.extent().span;
        let mut known = HashSet::new();
        for bulk in &*self.state.bulks {
            let Some(start) = bulk.list.filter(|_| bulk.list != self.holders.list) else {
                continue;
            };
            let is_inside = extent.contains(start) && start >= chunk.span.start;
            if !is_inside || !known.insert(start) {
                continue;
            }
            let place = Span::new(start, start);
            if let Some(record) = record_around(&*self.holders.container, place, cancel)?
                && chunk.span.contains(record.start)
            {
                holders.insert(record.start);
            }
        }
        Ok(holders)
    }

    /// Whether bulk changes over the containers in a record make other ones of the records
    /// there.
    fn is_touched_inside(&self, of: &Of, cancel: &Cancel) -> Result<bool, Error> {
        let mut lists: Vec<u64> = Vec::new();
        for bulk in &*self.state.bulks {
            if let Some(start) = bulk.list.filter(|start| of.text.contains(*start))
                && bulk.list != of.list
                && !lists.contains(&start)
            {
                lists.push(start);
            }
        }
        for start in lists {
            let lock = || self.inside.lock().unwrap_or_else(PoisonError::into_inner);
            let known = lock().get(&start).copied();
            let is_touched = match known {
                Some(is_touched) => is_touched,
                None => {
                    // In a record that bulk changes over a list further out have in their set, it
                    // counts what these leave of it. That list is one of these here, too.
                    let place = Span::new(start, start);
                    let around = Settling::to_look(cancel).around(&self.state, place, None)?;
                    let is_touched =
                        around.unit.is_none() && self.has_touched_record(start, cancel)?;
                    lock().insert(start, is_touched);
                    is_touched
                }
            };
            if is_touched {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether bulk changes over one container make another one of one of its records.
    fn has_touched_record(&self, start: u64, cancel: &Cancel) -> Result<bool, Error> {
        let list = Some(start);
        let bulks = self.state.bulks.iter();
        let run = bulks.filter(|bulk| bulk.list == list && !self.state.rests(list, bulk.seq));
        let run: Vec<&Arc<Bulk>> = run.collect();
        let settling = Settling::to_look(cancel);
        let mut is_touched = false;
        let everywhere = Span::new(start, u64::MAX);
        let walked = settling.each(&run, everywhere, &mut |record, raw| {
            is_touched = match settling.outcome(&self.state, record, raw)? {
                Outcome::Nothing => false,
                Outcome::Splices(_) => true,
                Outcome::State(state) => {
                    state.is_deleted(record.start) || state.is_touched(record.span())
                }
            };
            if is_touched {
                // Nothing else has to be read.
                return Err(Error::Cancelled);
            }
            Ok(())
        });
        match walked {
            Err(Error::Cancelled) if is_touched => Ok(true),
            walked => walked.map(|()| false),
        }
    }

    /// The places that start in a part of the container, and the first one behind it.
    fn touches(&self, state: &State, part: Span) -> Vec<Touch> {
        let Span { start, end } = part;
        let list = self.holders.list;
        let puts = state.puts.from((start, start)).map(|put| Touch {
            span: put.span,
            what: What::Text,
        });
        let gone = state.gone.from(start).filter(|gone| {
            // One of these behind the chunk starts a record itself.
            gone.list != list || gone.span.start < end
        });
        let gone = gone.map(|gone| Touch {
            span: gone.span,
            what: What::Record,
        });
        let groups = state
            .groups
            .from(super::join::GapKey {
                at: start,
                is_after_record: false,
            })
            .filter_map(|group| Touch::of_group(group, list));
        let mut touches = Vec::new();
        let mut behind: Option<Touch> = None;
        let mut take = |all: &mut dyn Iterator<Item = Touch>| {
            for touch in all {
                if touch.span.start >= end {
                    if behind.is_none_or(|known| touch.span.start < known.span.start) {
                        behind = Some(touch);
                    }
                    break;
                }
                touches.push(touch);
            }
        };
        take(&mut { puts });
        take(&mut { gone });
        take(&mut { groups });
        touches.sort_by_key(|touch| touch.span.start);
        touches.extend(behind);
        touches
    }

    /// The end of a record whose list is still being indexed, or that of the part that is
    /// looked at.
    fn text_of(&self, record: &Record, limit: u64, cancel: &Cancel) -> Result<Span, Error> {
        let end = match record.text_end {
            Some(end) => end,
            None => {
                let bytes = self.holders.container.bytes();
                let end = end_of(&*bytes, record.text_start, limit, cancel)?;
                end.unwrap_or(bytes.size())
            }
        };
        Ok(Span::new(record.text_start, end))
    }
}

impl Laid for Over {
    fn is_gone(&self, cancel: &Cancel) -> Result<bool, Error> {
        Ok(self.seen(cancel)?.0)
    }

    fn is_empty(&self) -> bool {
        if self.is_gone {
            return false;
        }
        let extent = self.holders.container.extent().span;
        // Whether a bulk change does something here is not asked: that takes reading.
        let is_here = |bulk: &Arc<Bulk>| match (self.holders.list, bulk.list) {
            (Some(_), Some(start)) => extent.contains(start),
            (Some(_), None) => false,
            (None, _) => true,
        };
        if self.state.bulks.iter().any(is_here) || self.has_bulks_around() {
            return false;
        }
        match self.holders.list {
            None => {
                let mut groups = self.state.groups.iter();
                self.state.puts.is_empty()
                    && self.state.gone.is_empty()
                    && !groups.any(|group| group.is_shown())
            }
            Some(_) => !self.state.is_touched(extent),
        }
    }

    fn marks(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
        self.holders.check(chunk)?;
        let (is_gone, state, is_settled) = self.seen(cancel)?;
        if is_gone {
            let all = self.holders.all(chunk, cancel)?;
            return Ok(all.map(|bits| {
                Arc::new(Marks {
                    touched: bits.0.clone(),
                    deleted: bits.0,
                })
            }));
        }
        let touches = self.touches(state, chunk.span);
        let touched = self.holders.bits(chunk, &touches, cancel)?;
        let deleted: Vec<Touch> = state
            .gone
            .from(chunk.span.start)
            .take_while(|gone| gone.span.start < chunk.span.end)
            .filter(|gone| gone.list == self.holders.list)
            .map(|gone| Touch {
                span: gone.span,
                what: What::Record,
            })
            .collect();
        let deleted = self.holders.bits(chunk, &deleted, cancel)?;
        let mut marks = Marked {
            touched: touched.unwrap_or_default(),
            deleted: deleted.unwrap_or_default(),
        };
        marks.touched.add(&marks.deleted);
        if !is_settled {
            self.bulk_marks(chunk, &mut marks, cancel)?;
        }
        Ok((!marks.touched.is_empty()).then(|| {
            Arc::new(Marks {
                touched: marks.touched.0,
                deleted: marks.deleted.0,
            })
        }))
    }

    fn now(&self, record: &Record, look: Look, cancel: &Cancel) -> Result<Option<Now>, Error> {
        let (is_gone, state, is_settled) = self.seen(cancel)?;
        let bytes = self.holders.container.bytes();
        let size = record.text_end.map(|end| end - record.text_start);
        let is_part =
            look == Look::Beginning && size.is_none_or(|size| size > TESTED_RECORD_MAX_BYTES);
        let limit = if is_part {
            record.text_start.saturating_add(DRAW_CHECK_MAX_BYTES)
        } else {
            u64::MAX
        };
        let most = Span::new(record.text_start, record.text_end.unwrap_or(bytes.size()));
        let settled = if is_settled || state.bulks.is_empty() {
            None
        } else {
            // Bulk changes look at the whole record, or leave one alone that is too large.
            let largest = record
                .text_start
                .saturating_add(TESTED_RECORD_MAX_BYTES + 1);
            let end = match record.text_end {
                Some(end) => Some(end),
                None => end_of(&*bytes, record.text_start, largest, cancel)?,
            };
            let of = Of {
                list: self.holders.list,
                start: record.start,
                text: end.map_or(most, |end| Span::new(record.text_start, end)),
                stands: Stands::Number(record.number.exact()),
            };
            let settling = Settling::to_look(cancel);
            match settling.record(state, &of, None, limit) {
                // For a row its beginning is enough.
                Err(Error::TooLarge { .. }) if look == Look::Beginning => {
                    let limit = most.start.saturating_add(DRAW_CHECK_MAX_BYTES);
                    settling.record(state, &of, None, limit)?
                }
                settled => settled?,
            }
        };
        let state = settled.as_ref().unwrap_or(state);
        let is_deleted = is_gone || state.is_deleted(record.start);
        let key = record
            .key
            .and_then(|key| state.puts.get((key.start, key.end)))
            .filter(|_| !is_gone);
        // Most records are not touched. They are not read here.
        if !is_deleted && key.is_none() && !state.is_touched(most) {
            return Ok(None);
        }
        let text = self.text_of(record, limit, cancel)?;
        let mut pieces = state.pieces(text, limit);
        if pieces.len() > CURRENT_SPLICES_MAX && look == Look::Beginning {
            // For a row this much is enough, and it holds fewer.
            let limit = text.start.saturating_add(DRAW_CHECK_MAX_BYTES);
            pieces = state.pieces(text, limit);
        }
        if !is_deleted && key.is_none() && pieces.is_empty() {
            return Ok(None);
        }
        if pieces.len() > CURRENT_SPLICES_MAX {
            return Err(Error::TooLarge {
                bytes: pieces.len() as u64,
                limit: CURRENT_SPLICES_MAX as u64,
            });
        }
        let splices: Arc<[Splice]> = pieces.into_iter().map(|piece| piece.splice).collect();
        let mut places = Vec::with_capacity(splices.len());
        let (mut before, mut at) = (0, text.start);
        for splice in &*splices {
            before += splice.span.start - at;
            let start = before;
            before += splice.text.len() as u64;
            places.push(Span::new(start, before));
            at = splice.span.end;
        }
        let text = Current::new(bytes, text, splices);
        let changed = paths_to(&text, &places, cancel)?;
        Ok(Some(Now {
            mark: if is_deleted {
                Mark::Deleted
            } else {
                Mark::Edited
            },
            text,
            key: key.map(|put| decode_string(&put.text).into_owned()),
            changed,
        }))
    }

    fn inserted(&self, cancel: &Cancel) -> Result<&[Inserted], Error> {
        if let Some(inserted) = self.inserted.get() {
            return Ok(inserted);
        }
        let (is_gone, state, _) = self.seen(cancel)?;
        Ok(self.inserted.get_or_init(|| {
            if is_gone {
                return Vec::new();
            }
            let groups = state.groups.iter();
            groups
                .filter(|group| group.gap.list == self.holders.list)
                .flat_map(|group| {
                    let after = group.gap.after;
                    group.shown().map(move |(sequence, new)| Inserted {
                        id: RecordId::Inserted { after, sequence },
                        after,
                        text: Arc::clone(&new.text),
                    })
                })
                .collect()
        }))
    }

    fn deleted(&self) -> u64 {
        if let Some(deleted) = self.deleted.get() {
            return *deleted;
        }
        let list = self.holders.list;
        let cancel = Cancel::new();
        let Ok((is_gone, state, is_settled)) = self.seen(&cancel) else {
            return 0;
        };
        if is_gone {
            return self.holders.container.progress().records;
        }
        let deletes = self.deletes(state, is_settled);
        let mut deleted: u64 = deletes.iter().map(|bulk| bulk.count_in_file()).sum();
        // Two of them never have the same record, and no single change deletes one of theirs.
        // But an earlier bulk change can take a member out that is in a set, when the one that
        // stood between them was taken back.
        for gone in state.gone.iter().filter(|gone| gone.list == list) {
            let mut is_counted = false;
            if !deletes.is_empty() && is_of_bulk(state, gone.seq) {
                let stands = Stands::Number(None);
                for bulk in &deletes {
                    let Ok(is_in) = bulk.holds(gone.span.start, stands, &cancel) else {
                        return 0;
                    };
                    is_counted |= is_in;
                }
            }
            deleted += u64::from(!is_counted);
        }
        *self.deleted.get_or_init(|| deleted)
    }

    fn changed_alone(&self, most: usize, cancel: &Cancel) -> Result<Vec<Record>, Error> {
        let (is_gone, state, _) = self.seen(cancel)?;
        let mut records: Vec<Record> = Vec::new();
        if is_gone {
            return Ok(records);
        }
        let extent = self.holders.container.extent().span;
        let mut last: Option<Span> = None;
        for touch in self.touches(state, extent) {
            if records.len() == most {
                break;
            }
            let is_known = last.is_some_and(|last| touch.is_in(last));
            if is_known || touch.what == What::Record {
                continue;
            }
            if let Some(record) = self.holders.holder(touch, cancel)? {
                last = span_of(&record);
                records.push(record);
            }
        }
        Ok(records)
    }

    fn made_by_bulks(&self, cancel: &Cancel) -> Result<Vec<Vec<u8>>, Error> {
        let mut made = Vec::new();
        if self.is_gone {
            return Ok(made);
        }
        let bulks = &self.state.bulks;
        for (at, bulk) in bulks.iter().enumerate() {
            let is_here = if bulk.list == self.holders.list {
                bulk.is_of_records()
            } else {
                let renamed = |name: &str| bulks.iter().any(|other| other.renames_to(name));
                bulk.leads_into(self.holders.last.as_ref(), renamed)
                    && self.is_in_set_of(bulk, cancel)?
            };
            let is_gone = |name: &str| bulks[at + 1..].iter().any(|later| later.takes(name, bulk));
            made.extend(is_here.then(|| bulk.made(is_gone)).flatten());
        }
        Ok(made)
    }

    fn is_known(&self) -> bool {
        if self.unit.get().is_none() && self.has_bulks_around() {
            return false;
        }
        if self.deleted.get().is_some() {
            return true;
        }
        let Ok((is_gone, state, is_settled)) = self.seen(&Cancel::new()) else {
            return false;
        };
        let list = self.holders.list;
        let mut gone = state.gone.iter().filter(|gone| gone.list == list);
        is_gone
            || self.deletes(state, is_settled).is_empty()
            || !gone.any(|gone| is_of_bulk(state, gone.seq))
    }
}

fn is_of_bulk(state: &State, seq: u64) -> bool {
    let place = state.bulks.binary_search_by_key(&seq, |bulk| bulk.seq);
    place.is_ok()
}

/// What lies between two moments, for one container.
pub(super) struct Between {
    holders: Holders,
    /// In order.
    touches: Vec<Touch>,
    /// The container came or went.
    is_all: bool,
    /// The new records of the container that came, went or got another text.
    new: Vec<RecordId>,
    /// Where new records of the container came, went or got another text.
    new_places: Vec<u64>,
    /// The bulk changes that came or went.
    changed: Vec<Arc<Bulk>>,
    /// All that there are at one of the moments.
    bulks: Vec<Arc<Bulk>>,
    /// Whether what was done around the container can make others of all of its records.
    is_all_around: OnceLock<bool>,
}

impl Between {
    /// Between two moments of one file.
    pub fn of(place: &Place, one: &Overlay, other: &Overlay) -> Self {
        let mut bulks = one.state.bulks.to_vec();
        bulks.extend(other.state.bulks.iter().cloned());
        bulks.sort_by_key(|bulk| bulk.seq);
        bulks.dedup_by_key(|bulk| bulk.seq);
        Self::new(place, &steps::between(one, other), bulks)
    }

    /// `differences` are those of the steps between the moments, in any order.
    fn new(place: &Place, differences: &[Arc<Difference>], bulks: Vec<Arc<Bulk>>) -> Self {
        let holders = Holders::new(place);
        let list = holders.list;
        let mut touches = Vec::new();
        let mut new = Vec::new();
        let mut new_places = Vec::new();
        let mut changed: Vec<Arc<Bulk>> = Vec::new();
        let mut seen = HashSet::new();
        let mut take_slot = |after: Option<u64>, sequence: u64| {
            if seen.insert(sequence) {
                new.push(RecordId::Inserted { after, sequence });
            }
        };
        for difference in differences {
            changed.extend(difference.bulks());
            match &**difference {
                Difference::Parts {
                    puts,
                    gone,
                    slots,
                    fixed,
                    ..
                } => {
                    // What bulk changes make of a record can be another thing without any
                    // entry that says so: they are worked out once more.
                    for fixed in fixed.out.iter().chain(&fixed.put) {
                        if fixed.is_deep {
                            touches.push(Touch {
                                span: fixed.span,
                                what: What::Record,
                            });
                        }
                    }
                    for put in puts.out.iter().chain(&puts.put) {
                        touches.push(Touch {
                            span: put.span,
                            what: What::Text,
                        });
                    }
                    for gone in gone.out.iter().chain(&gone.put) {
                        touches.push(Touch {
                            span: gone.span,
                            what: What::Record,
                        });
                    }
                    for swap in slots {
                        if swap.gap.list != list {
                            touches.push(Touch {
                                span: Span::new(swap.gap.at, swap.gap.at),
                                what: What::Between,
                            });
                            continue;
                        }
                        new_places.push(swap.gap.at);
                        let shown = |slot: &&Slot| slot.new.is_some();
                        for slot in swap.out.iter().chain(&swap.put).filter(shown) {
                            take_slot(swap.gap.after, slot.sequence);
                        }
                    }
                }
                Difference::Everything(state) => {
                    touches.extend(state.puts.iter().map(|put| Touch {
                        span: put.span,
                        what: What::Text,
                    }));
                    touches.extend(state.gone.iter().map(|gone| Touch {
                        span: gone.span,
                        what: What::Record,
                    }));
                    for group in state.groups.iter() {
                        touches.extend(Touch::of_group(group, list));
                        if group.gap.list == list {
                            new_places.push(group.gap.at);
                            for (sequence, _) in group.shown() {
                                take_slot(group.gap.after, sequence);
                            }
                        }
                    }
                }
            }
        }
        touches.sort_by_key(|touch| (touch.span.start, touch.span.end));
        touches.dedup();
        changed.sort_by_key(|bulk| bulk.seq);
        changed.dedup_by_key(|bulk| bulk.seq);
        Self {
            is_all: touches.iter().any(|touch| touch.is_over(list)),
            holders,
            touches,
            new,
            new_places,
            changed,
            bulks,
            is_all_around: OnceLock::new(),
        }
    }

    /// Whether all records of the container count as other ones. So it is when a bulk change
    /// has a record around the container in its set, and came or went itself, or something
    /// in that record did: what it makes of one part of a record depends on the others.
    fn is_all(&self, cancel: &Cancel) -> Result<bool, Error> {
        if self.is_all {
            return Ok(true);
        }
        if let Some(is_all) = self.is_all_around.get() {
            return Ok(*is_all);
        }
        let is_all = self.is_changed_around(cancel)?;
        Ok(*self.is_all_around.get_or_init(|| is_all))
    }

    fn is_changed_around(&self, cancel: &Cancel) -> Result<bool, Error> {
        let Some(start) = self.holders.list else {
            return Ok(false);
        };
        let mut around: HashMap<List, Option<Of>> = HashMap::new();
        for bulk in &self.bulks {
            let holds = bulk.list.is_none_or(|list| list < start) && start < bulk.extent().end;
            if !holds {
                continue;
            }
            let of = match around.get(&bulk.list) {
                Some(of) => *of,
                None => {
                    let place = Span::new(start, start);
                    let record = record_around(&*bulk.at.container, place, cancel)?;
                    let of = record.and_then(|record| Of::record(bulk.list, &record));
                    around.insert(bulk.list, of);
                    of
                }
            };
            let Some(of) = of else {
                continue;
            };
            if !bulk.holds(of.start, of.stands, cancel)? {
                continue;
            }
            let span = of.span();
            let is_in = |at: u64| span.start <= at && at <= span.end;
            let is_changed = self.changed.iter().any(|one| {
                one.seq == bulk.seq || one.list.is_some_and(|list| of.text.contains(list))
            });
            let touches = self.touches.iter();
            if is_changed
                || touches
                    .clone()
                    .any(|touch| is_in(touch.span.start) || is_in(touch.span.end))
                || self.new_places.iter().any(|at| is_in(*at))
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The records of the container with bulk changes that came or went over the containers
    /// in them.
    fn holders_of_changed(&self, cancel: &Cancel) -> Result<Vec<Record>, Error> {
        let extent = self.holders.container.extent().span;
        let mut all = Vec::new();
        let mut known = HashSet::new();
        for bulk in &self.changed {
            let Some(start) = bulk.list.filter(|_| bulk.list != self.holders.list) else {
                continue;
            };
            if !extent.contains(start) || !known.insert(start) {
                continue;
            }
            let place = Span::new(start, start);
            all.extend(record_around(&*self.holders.container, place, cancel)?);
        }
        Ok(all)
    }

    /// Those that came or went over the container itself.
    fn own(&self) -> impl Iterator<Item = &Arc<Bulk>> {
        let list = self.holders.list;
        self.changed.iter().filter(move |bulk| bulk.list == list)
    }

    /// The ids of all records. `None` when there are more than `most`.
    pub fn records(&self, most: usize, cancel: &Cancel) -> Result<Option<Vec<RecordId>>, Error> {
        if self.new.len() > most || self.is_all(cancel)? {
            return Ok(None);
        }
        let of_own = self.own().map(|bulk| bulk.count_in_file());
        if of_own.max().is_some_and(|count| count > most as u64) {
            return Ok(None);
        }
        let mut ids = Vec::new();
        let mut last: Option<Span> = None;
        for touch in &self.touches {
            if last.is_some_and(|last| touch.is_in(last)) {
                continue;
            }
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let Some(record) = self.holders.holder(*touch, cancel)? else {
                continue;
            };
            last = span_of(&record);
            if ids.last() != Some(&record.id()) {
                ids.push(record.id());
            }
            if ids.len() + self.new.len() > most {
                return Ok(None);
            }
        }
        if !self.changed.is_empty() {
            let mut known: HashSet<RecordId> = ids.iter().copied().collect();
            let mut take = |id: RecordId| {
                if known.insert(id) {
                    ids.push(id);
                }
            };
            for record in self.holders_of_changed(cancel)? {
                take(record.id());
            }
            for bulk in self.own() {
                let extent = bulk.extent();
                Settling::to_look(cancel).each(&[bulk], extent, &mut |record, _| {
                    if bulk.holds(record.start, record.stands, cancel)? {
                        take(RecordId::File(record.start));
                    }
                    Ok(())
                })?;
            }
            if ids.len() + self.new.len() > most {
                return Ok(None);
            }
        }
        ids.extend(&self.new);
        Ok(Some(ids))
    }
}

impl Differs for Between {
    fn in_chunk(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Arc<Vec<u64>>>, Error> {
        self.holders.check(chunk)?;
        let mut bits = if self.is_all(cancel)? {
            return Ok(self
                .holders
                .all(chunk, cancel)?
                .map(|bits| Arc::new(bits.0)));
        } else {
            let from = |offset| {
                self.touches
                    .partition_point(|touch| touch.span.start < offset)
            };
            let first = from(chunk.span.start);
            // With the first one behind the chunk.
            let end = self.touches.len().min(from(chunk.span.end) + 1);
            self.holders
                .bits(chunk, &self.touches[first..end], cancel)?
        };
        let holders = self.holders_of_changed(cancel)?;
        let mut holders: Vec<u64> = holders.iter().map(|record| record.start).collect();
        holders.retain(|start| chunk.span.contains(*start));
        let own: Vec<_> = self.own().filter(|bulk| bulk.is_in(chunk.span)).collect();
        if holders.is_empty() && own.iter().all(|bulk| bulk.matches(chunk).is_some()) {
            // They are known without reading a record.
            for matches in own.iter().filter_map(|bulk| bulk.matches(chunk)) {
                let bits = bits.get_or_insert_default();
                positions(matches).for_each(|position| bits.set(u64::from(position)));
            }
        } else {
            self.holders
                .records_of(chunk, cancel, &mut |of, position, _| {
                    let mut is_it = holders.contains(&of.start);
                    for bulk in &own {
                        is_it = is_it || bulk.holds(of.start, of.stands, cancel)?;
                    }
                    if is_it {
                        bits.get_or_insert_default().set(position);
                    }
                    Ok(())
                })?;
        }
        let bits = bits.filter(|bits| !bits.is_empty());
        Ok(bits.map(|bits| Arc::new(bits.0)))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use super::*;
    use crate::doc::Containers;
    use crate::doc::value::Sizes;
    use crate::jsonl::Lines;
    use crate::kind::FileKind;
    use crate::limits::{LONG_RECORD_ABOVE_BYTES, LONG_RECORDS_AT_ONCE};
    use crate::overlay::Frozen;
    use crate::overlay::changes::join::{Put, Swap};
    use crate::overlay::changes::{Action, Changes, NewChange, Step};
    use crate::path::{ContainerPath, FieldPath, FieldStep, PathStep};
    use crate::source::ReadAt;

    fn numbers(chance: &mut u64, below: u64) -> u64 {
        *chance = chance
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (*chance >> 33) % below
    }

    /// The bits of all chunks as numbers of records, from 0.
    fn all_bits(
        container: &dyn Container,
        mut of: impl FnMut(&Chunk) -> Option<Vec<u64>>,
    ) -> Vec<u64> {
        let mut all = Vec::new();
        let mut first = 0;
        for index in 0..container.chunks().known {
            let chunk = container.chunk(index).expect("it is known");
            // Before the walk, which indexes the chunk on its way.
            let words = of(&chunk).unwrap_or_default();
            let alone = Mutex::new(());
            let how = Walk {
                cancel: &Cancel::new(),
                alone: &alone,
                long: &LongRecords::default(),
            };
            let count = container.walk(&chunk, how, &mut |_| Ok(()));
            let set = |at: &u64| {
                words
                    .get(*at as usize / 64)
                    .is_some_and(|w| w >> (at % 64) & 1 == 1)
            };
            all.extend(
                (0..64 * words.len() as u64)
                    .filter(set)
                    .map(|at| first + at),
            );
            first += u64::from(count.expect("the file can be read"));
        }
        all
    }

    /// A file that notes how many long records are held when somebody reads it.
    struct Watched {
        text: Vec<u8>,
        most: AtomicUsize,
    }

    impl ReadAt for Watched {
        fn size(&self) -> u64 {
            self.text.size()
        }

        fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
            self.most.fetch_max(ROOM.1.taken(), Ordering::AcqRel);
            self.text.read_at(offset, buffer)
        }
    }

    /// Bulk changes are worked out on the whole text of a record, by many threads at once. They
    /// have the places for that together.
    #[test]
    fn long_records_are_held_in_one_room() {
        const RECORDS: usize = 2 * LONG_RECORDS_AT_ONCE;
        let line = format!("[{}]\n", "1".repeat(LONG_RECORD_ABOVE_BYTES as usize + 1));
        let bytes = Arc::new(Watched {
            text: line.repeat(RECORDS).into_bytes(),
            most: AtomicUsize::new(0),
        });
        let lines = Lines::new(Arc::<Watched>::clone(&bytes), 0, None);
        lines.index(&Cancel::new()).expect("an index");
        let file: Arc<dyn Container> = Arc::new(lines);
        let root = Place {
            path: ContainerPath::File,
            container: Arc::clone(&file),
        };
        // A line is longer than a chunk, so no two of them begin in one.
        let starts = (0..RECORDS as u64).map(|at| at * line.len() as u64);
        let index_of = |start| file.chunk_at(start).expect("it is indexed");
        let chunks: Vec<Chunk> = starts
            .map(|start| file.chunk(index_of(start)).expect("a chunk"))
            .collect();
        let set = chunks.iter().map(|chunk| (*chunk, 1, vec![0])).collect();
        let mut changes = Changes::new(Arc::clone(&file), FileKind::Jsonl);
        let step = Step::Bulk {
            at: root.clone(),
            set: Frozen::from_positions(set, Vec::new()),
            action: Action::Set {
                path: FieldPath(vec![FieldStep::Position(0)]),
                text: "2".to_owned(),
            },
            label: "".into(),
        };
        let prepared = changes
            .prepare(step, &Cancel::new())
            .expect("it can be made");
        changes.apply(prepared);
        let laid = changes.overlay().over(&root);
        thread::scope(|scope| {
            for chunk in &chunks {
                let laid = &laid;
                scope.spawn(move || {
                    let marks = laid.marks(chunk, &Cancel::new()).expect("the marks");
                    assert_eq!(marks.expect("it is touched").touched, [1]);
                });
            }
        });
        // Whoever reads such a record holds a place, and there are no others than in the room.
        let most = bytes.most.load(Ordering::Acquire);
        assert!((1..=LONG_RECORDS_AT_ONCE).contains(&most), "{most}");
    }

    /// Records go over the borders of chunks, and one can lie in many of them. The marks are
    /// those that `now` tells of each record, with and without an index.
    #[test]
    fn marks_do_not_depend_on_the_chunks() {
        let mut chance = 3;
        for case in 0..300 {
            let mut text = String::new();
            for _ in 0..2 + numbers(&mut chance, 12) {
                let items = numbers(&mut chance, 6);
                let items: Vec<String> = (0..items)
                    .map(|_| "7".repeat(1 + numbers(&mut chance, 9) as usize))
                    .collect();
                text += &format!("[{}]\n", items.join(","));
            }
            let is_document = case % 3 == 0;
            let chunk_bytes = 1 + numbers(&mut chance, 40);
            let sizes = Sizes {
                chunk_bytes,
                read_bytes: 16,
            };
            let containers = Containers::with_sizes(sizes);
            let (kind, file): (_, Arc<dyn Container>) = if is_document {
                let text = format!("[{}]", text.trim_end().replace('\n', ",\n"));
                let bytes = Arc::new(text.into_bytes());
                let file = containers.document(bytes, 0).expect("a document");
                file.index(&Cancel::new()).expect("an index");
                (FileKind::Json, file)
            } else {
                let bytes = Arc::new(text.into_bytes());
                let lines = Lines::with_chunks(bytes, 0, chunk_bytes, 16);
                if case % 3 == 1 {
                    lines.index(&Cancel::new()).expect("an index");
                } else {
                    // The index knows the first chunks, or none.
                    for index in 0..numbers(&mut chance, 4) {
                        let Some(chunk) = lines.chunk(index) else {
                            break;
                        };
                        let how = Walk {
                            cancel: &Cancel::new(),
                            alone: &Mutex::new(()),
                            long: &LongRecords::default(),
                        };
                        lines.walk(&chunk, how, &mut |_| Ok(())).expect("lines");
                    }
                }
                (FileKind::Jsonl, Arc::new(lines))
            };
            let root = Place {
                path: ContainerPath::File,
                container: Arc::clone(&file),
            };
            let query = Query {
                from: At::Offset(0),
                direction: Direction::Forward,
                count: 100,
                inclusive: true,
            };
            let records = file
                .records(&query, &Cancel::new())
                .expect("records")
                .records;
            let mut changes = Changes::new(Arc::clone(&file), kind);
            let mut before = changes.overlay();
            for _ in 0..1 + numbers(&mut chance, 12) {
                let record = &records[numbers(&mut chance, records.len() as u64) as usize];
                let change = match numbers(&mut chance, 5) {
                    0 => NewChange::Delete,
                    1 => NewChange::Insert {
                        text: "5".to_owned(),
                    },
                    2 => NewChange::Replace {
                        text: "[1,2,3]".to_owned(),
                    },
                    _ => NewChange::Set {
                        path: vec![PathStep::Position(numbers(&mut chance, 4))],
                        text: "[]".to_owned(),
                    },
                };
                let step = Step::Add {
                    at: root.clone(),
                    record: Some(record.id()),
                    change,
                };
                let Ok(prepared) = changes.prepare(step, &Cancel::new()) else {
                    continue;
                };
                before = changes.overlay();
                changes.apply(prepared);
            }
            // The last change is one in a list inside, if there is one.
            let path = ContainerPath::Inside {
                record: records[0].start,
                steps: Vec::new(),
            };
            if let Ok(inside) = containers.open(&*file, &path, &Cancel::new()) {
                inside.index(&Cancel::new()).expect("an index");
                let at = Place {
                    path,
                    container: inside,
                };
                let step = Step::Add {
                    at,
                    record: None,
                    change: NewChange::Insert {
                        text: "6".to_owned(),
                    },
                };
                if let Ok(prepared) = changes.prepare(step, &Cancel::new()) {
                    before = changes.overlay();
                    changes.apply(prepared);
                }
            }
            let overlay = changes.overlay();
            let laid = overlay.over(&root);
            let cancel = Cancel::new();
            let marks = |chunk: &Chunk| laid.marks(chunk, &cancel).expect("marks");
            let touched = all_bits(&*file, |chunk| {
                marks(chunk).map(|marks| marks.touched.clone())
            });
            let deleted = all_bits(&*file, |chunk| {
                marks(chunk).map(|marks| marks.deleted.clone())
            });
            let of = |overlay: &Arc<crate::overlay::changes::Overlay>, record: &Record| {
                let now = overlay.over(&root).now(record, Look::Whole, &cancel);
                now.expect("the file can be read").map(|now| {
                    let whole = Span::new(0, now.text.size());
                    (now.mark, now.text.read_span(whole).expect("a text"))
                })
            };
            let with = |is_wanted: &dyn Fn(&Record) -> bool| -> Vec<u64> {
                (0..)
                    .zip(&records)
                    .filter(|(_, record)| is_wanted(record))
                    .map(|(at, _)| at)
                    .collect()
            };
            assert_eq!(
                touched,
                with(&|one| of(&overlay, one).is_some()),
                "case {case}"
            );
            let is_deleted =
                |one: &Record| of(&overlay, one).is_some_and(|now| now.0 == Mark::Deleted);
            assert_eq!(deleted, with(&is_deleted), "case {case}");
            let differs = overlay.differs_from(&before, &root);
            let named = all_bits(&*file, |chunk| {
                let bits = differs.in_chunk(chunk, &cancel).expect("bits");
                bits.map(|bits| bits.to_vec())
            });
            let differing = with(&|one| of(&overlay, one) != of(&before, one));
            assert!(differing.iter().all(|at| named.contains(at)), "case {case}");
            assert!(named.len() <= 1, "one change is one record: {named:?}");
            // What is no chunk of the container is refused.
            let mut other = file.chunk(0).expect("there is one");
            other.span.start += 1;
            assert!(matches!(laid.marks(&other, &cancel), Err(Error::Fault)));
            other = file.chunk(0).expect("there is one");
            other.index = file.chunks().known;
            assert!(matches!(
                differs.in_chunk(&other, &cancel),
                Err(Error::Fault)
            ));
        }
    }

    /// At the limit it can be opened, one above it is only a row.
    #[test]
    fn a_record_with_too_many_changes_is_a_row() {
        let count = CURRENT_SPLICES_MAX + 1;
        let bytes: Vec<u8> = format!("[{}1]", "1,".repeat(count - 1)).into_bytes();
        let text: Arc<[u8]> = b"2".as_slice().into();
        let puts: Box<[Arc<Put>]> = (0..count as u64)
            .map(|at| {
                Arc::new(Put {
                    span: Span::new(1 + 2 * at, 2 + 2 * at),
                    text: Arc::clone(&text),
                    parts: Box::default(),
                    seq: 1,
                    seen: None,
                    tail: None,
                })
            })
            .collect();
        let size = bytes.len() as u64;
        let lines: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(bytes), 0, None));
        let place = Place {
            path: ContainerPath::File,
            container: lines,
        };
        let record = Record {
            start: 0,
            number: crate::record::RecordNumber::Exact(1),
            key: None,
            text_start: 0,
            text_end: Some(size),
        };
        let now = |count: usize, look| {
            let difference = Difference::Parts {
                puts: Swap {
                    out: Box::default(),
                    put: puts[..count].into(),
                },
                gone: Swap::default(),
                slots: Vec::new(),
                fixed: Swap::default(),
                bulks: Swap::default(),
            };
            let state = State::default().with(&difference, false);
            Over::new(state, &place).now(&record, look, &Cancel::new())
        };
        let whole = now(count - 1, Look::Whole).expect("it can be read");
        assert_eq!(whole.expect("it is edited").text.splices().len(), count - 1);
        let refused = now(count, Look::Whole).map(|_| ());
        let Err(Error::TooLarge { bytes, limit }) = refused else {
            panic!("it can be opened: {refused:?}");
        };
        assert_eq!((bytes, limit), (count as u64, CURRENT_SPLICES_MAX as u64));
        let row = now(count, Look::Beginning).expect("it can be read");
        let row = row.expect("it is edited");
        assert_eq!(row.changed, [Vec::new()]);
        let start = row.text.read_span(Span::new(0, 4));
        assert_eq!(start.expect("a text"), b"[2,2");
    }
}
