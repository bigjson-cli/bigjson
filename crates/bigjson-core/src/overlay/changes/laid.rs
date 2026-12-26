//! The changes as they lie over one container, and what is not the same at two moments.
//!
//! What is pending is kept by its place in the file, and nobody writes down to which record
//! it belongs: the same change belongs to a record in each container around it. So a chunk is
//! asked which of its records hold one of those places.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::cancel::Cancel;
use crate::container::{
    Chunk, Container, Direction, LongRecords, Place as At, Query, Record, Walk,
};
use crate::error::Error;
use crate::limits::{CURRENT_SPLICES_MAX, DRAW_CHECK_MAX_BYTES, TESTED_RECORD_MAX_BYTES};
use crate::overlay::changes::Place;
use crate::overlay::changes::join::{Difference, Group, List, Slot, State, span_holds};
use crate::overlay::changes::read::{end_of, paths_to};
use crate::overlay::changes::single::list_of;
use crate::overlay::{Current, Differs, Inserted, Laid, Look, Mark, Marks, Now, Splice};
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

/// The records of a container that hold a place, for one chunk after the other.
struct Holders {
    container: Arc<dyn Container>,
    list: List,
    /// The last answer about a place behind a chunk. Many chunks before it ask the same.
    behind: Mutex<Option<(Touch, Option<u64>)>>,
}

impl Holders {
    fn new(place: &Place) -> Self {
        Self {
            container: Arc::clone(&place.container),
            list: list_of(place),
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
        let alone = Mutex::new(());
        let how = Walk {
            cancel,
            alone: &alone,
            long: &LongRecords::default(),
        };
        self.container.walk(chunk, how, &mut |walked| {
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
}

/// The changes at one moment over one container.
pub(super) struct Over {
    state: State,
    holders: Holders,
    /// The container lies in a record that is marked deleted, or in a value that is another
    /// one now. So none of its records is there any more.
    is_gone: bool,
    inserted: OnceLock<Vec<Inserted>>,
    deleted: OnceLock<u64>,
}

impl Over {
    pub fn new(state: State, place: &Place) -> Self {
        let holders = Holders::new(place);
        Self {
            is_gone: state.fate_of_list(holders.list).is_some(),
            state,
            holders,
            inserted: OnceLock::new(),
            deleted: OnceLock::new(),
        }
    }

    /// The places that start in the chunk, and the first one behind it.
    fn touches(&self, chunk: &Chunk) -> Vec<Touch> {
        let Span { start, end } = chunk.span;
        let list = self.holders.list;
        let puts = self.state.puts.from((start, start)).map(|put| Touch {
            span: put.span,
            what: What::Text,
        });
        let gone = self.state.gone.from(start).filter(|gone| {
            // One of these behind the chunk starts a record itself.
            gone.list != list || gone.span.start < end
        });
        let gone = gone.map(|gone| Touch {
            span: gone.span,
            what: What::Record,
        });
        let groups = self
            .state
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
    fn is_empty(&self) -> bool {
        if self.is_gone {
            return false;
        }
        match self.holders.list {
            None => {
                let mut groups = self.state.groups.iter();
                self.state.puts.is_empty()
                    && self.state.gone.is_empty()
                    && !groups.any(|group| group.is_shown())
            }
            Some(_) => !self.state.is_touched(self.holders.container.extent().span),
        }
    }

    fn marks(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
        self.holders.check(chunk)?;
        if self.is_gone {
            let all = self.holders.all(chunk, cancel)?;
            return Ok(all.map(|bits| {
                Arc::new(Marks {
                    touched: bits.0.clone(),
                    deleted: bits.0,
                })
            }));
        }
        let touches = self.touches(chunk);
        let Some(touched) = self.holders.bits(chunk, &touches, cancel)? else {
            return Ok(None);
        };
        let deleted: Vec<Touch> = self
            .state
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
        Ok(Some(Arc::new(Marks {
            touched: touched.0,
            deleted: deleted.unwrap_or_default().0,
        })))
    }

    fn now(&self, record: &Record, look: Look, cancel: &Cancel) -> Result<Option<Now>, Error> {
        let bytes = self.holders.container.bytes();
        let size = record.text_end.map(|end| end - record.text_start);
        let is_part =
            look == Look::Beginning && size.is_none_or(|size| size > TESTED_RECORD_MAX_BYTES);
        let limit = if is_part {
            record.text_start.saturating_add(DRAW_CHECK_MAX_BYTES)
        } else {
            u64::MAX
        };
        let is_deleted = self.is_gone || self.state.is_deleted(record.start);
        let key = record
            .key
            .and_then(|key| self.state.puts.get((key.start, key.end)))
            .filter(|_| !self.is_gone);
        // Most records are not touched. They are not read here.
        let most = Span::new(record.text_start, record.text_end.unwrap_or(bytes.size()));
        if !is_deleted && key.is_none() && !self.state.is_touched(most) {
            return Ok(None);
        }
        let text = self.text_of(record, limit, cancel)?;
        let mut pieces = self.state.pieces(text, limit);
        if pieces.len() > CURRENT_SPLICES_MAX && look == Look::Beginning {
            // For a row this much is enough, and it holds fewer.
            let limit = text.start.saturating_add(DRAW_CHECK_MAX_BYTES);
            pieces = self.state.pieces(text, limit);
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

    fn inserted(&self) -> &[Inserted] {
        self.inserted.get_or_init(|| {
            if self.is_gone {
                return Vec::new();
            }
            let groups = self.state.groups.iter();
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
        })
    }

    fn deleted(&self) -> u64 {
        if self.is_gone {
            return self.holders.container.progress().records;
        }
        *self.deleted.get_or_init(|| {
            let gone = self.state.gone.iter();
            gone.filter(|gone| gone.list == self.holders.list).count() as u64
        })
    }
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
}

impl Between {
    /// `differences` are those of the steps between the moments, in any order.
    pub fn new(place: &Place, differences: &[Arc<Difference>]) -> Self {
        let holders = Holders::new(place);
        let list = holders.list;
        let mut touches = Vec::new();
        let mut new = Vec::new();
        let mut seen = HashSet::new();
        let mut take_slot = |after: Option<u64>, sequence: u64| {
            if seen.insert(sequence) {
                new.push(RecordId::Inserted { after, sequence });
            }
        };
        for difference in differences {
            match &**difference {
                Difference::Parts { puts, gone, slots } => {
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
        Self {
            is_all: touches.iter().any(|touch| touch.is_over(list)),
            holders,
            touches,
            new,
        }
    }

    /// The ids of all records. `None` when there are more than `most`.
    pub fn records(&self, most: usize, cancel: &Cancel) -> Result<Option<Vec<RecordId>>, Error> {
        if self.is_all || self.new.len() > most {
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
        ids.extend(&self.new);
        Ok(Some(ids))
    }
}

impl Differs for Between {
    fn in_chunk(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Arc<Vec<u64>>>, Error> {
        self.holders.check(chunk)?;
        let bits = if self.is_all {
            self.holders.all(chunk, cancel)?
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
        Ok(bits.map(|bits| Arc::new(bits.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Containers;
    use crate::doc::value::Sizes;
    use crate::jsonl::Lines;
    use crate::kind::FileKind;
    use crate::overlay::Seen;
    use crate::overlay::changes::join::{Put, Swap};
    use crate::overlay::changes::{Changes, NewChange, Step};
    use crate::path::{ContainerPath, PathStep};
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
                    seen: Seen {
                        span: Span::default(),
                        hash: [0; 32],
                    },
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
