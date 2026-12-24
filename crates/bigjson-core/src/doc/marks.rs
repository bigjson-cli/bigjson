//! What is kept of a container: where some of its records start.

use std::sync::Arc;

use crate::container::Record;
use crate::kind::ContainerKind;
use crate::limits::{INDEX_STEP, KIB, MIB};
use crate::path::ContainerPath;
use crate::record::RecordNumber;
use crate::span::Span;

/// A record that starts this far behind the last kept one is kept too, so that
/// a search never reads much more than this.
pub(super) const KEEP_AFTER_BYTES: u64 = MIB;

/// Of a record above this size both ends are kept, so that a search can leave
/// it out.
pub(super) const KEEP_WHOLE_ABOVE_BYTES: u64 = 256 * KIB;

/// Kept record starts of one container, in the order of the file. The first
/// record is not kept: it is found from the start of the container.
#[derive(Clone, Default)]
pub(super) struct Marks {
    /// The starts of the records with the indexes 64, 128, 192 and so on.
    pub(super) steps: Vec<u64>,
    /// Other records, as index and start.
    pub(super) between: Vec<(u64, u64)>,
    /// The large ones.
    pub(super) large: Vec<Record>,
}

impl Marks {
    /// The last kept record whose index is at most `index`: its index and
    /// start.
    pub(super) fn up_to_index(&self, index: u64) -> Option<(u64, u64)> {
        let steps = index_in(index / INDEX_STEP).min(self.steps.len());
        let between = self.between.partition_point(|&(known, _)| known <= index);
        self.latest(steps, between)
    }

    /// The start of the first kept record behind the one with this index. The large
    /// ones are not looked at.
    pub(super) fn after_index(&self, index: u64) -> Option<u64> {
        let step = self.steps.get(index_in(index / INDEX_STEP));
        let between = self.between.partition_point(|&(known, _)| known <= index);
        let between = self.between.get(between).map(|(_, start)| start);
        step.into_iter().chain(between).min().copied()
    }

    /// The last kept record that starts at or before `offset`.
    pub(super) fn up_to_offset(&self, offset: u64) -> Option<(u64, u64)> {
        let steps = self.steps.partition_point(|&start| start <= offset);
        let between = self.between.partition_point(|&(_, start)| start <= offset);
        self.latest(steps, between)
    }

    /// The later one of the last of the first `steps` and `between` marks.
    fn latest(&self, steps: usize, between: usize) -> Option<(u64, u64)> {
        let step = steps
            .checked_sub(1)
            .map(|last| (steps as u64 * INDEX_STEP, self.steps[last]));
        let other = between.checked_sub(1).map(|last| self.between[last]);
        step.max(other)
    }

    /// The large record that starts at `start`.
    pub(super) fn large_at(&self, start: u64) -> Option<Record> {
        let place = self
            .large
            .binary_search_by_key(&start, |record| record.start);
        place.ok().map(|at| self.large[at])
    }

    /// The large record with this index.
    pub(super) fn large_with(&self, index: u64) -> Option<Record> {
        let number = |record: &Record| record.number.exact().unwrap_or(0);
        let place = self.large.binary_search_by_key(&(index + 1), number);
        place.ok().map(|at| self.large[at])
    }

    /// The large records among the `count` ones from `index` on.
    pub(super) fn large_among(&self, index: u64, count: u64) -> Vec<Record> {
        let number = |record: &Record| record.number.exact().unwrap_or(0);
        let from = self.large.partition_point(|record| number(record) <= index);
        let to = self
            .large
            .partition_point(|record| number(record) <= index + count);
        self.large[from..to].to_vec()
    }

    /// The records with the indexes 64, 128 and so on, without the first `known`
    /// of them: index and start.
    pub(super) fn steps_from(&self, known: usize) -> impl Iterator<Item = (u64, u64)> {
        let index = |step: usize| (step as u64 + 1) * INDEX_STEP;
        let steps = self.steps.iter().enumerate().skip(known);
        steps.map(move |(step, &start)| (index(step), start))
    }

    /// Moves the marks of `new`, which come behind all of these, to the end.
    pub(super) fn append(&mut self, new: &mut Self) {
        self.steps.append(&mut new.steps);
        self.between.append(&mut new.between);
        self.large.append(&mut new.large);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.steps.is_empty() && self.between.is_empty() && self.large.is_empty()
    }
}

fn index_in(index: u64) -> usize {
    usize::try_from(index).unwrap_or(usize::MAX)
}

/// The index of a container while a pass reads it.
pub(super) struct Growing {
    /// Offset of the opening bracket.
    pub(super) start: u64,
    pub(super) kind: ContainerKind,
    /// Records that have ended.
    pub(super) complete: u64,
    /// The record that the pass is in.
    pub(super) current: Option<Record>,
    pub(super) marks: Marks,
    last_mark: u64,
    name: Option<Span>,
}

impl Growing {
    pub(super) fn new(start: u64, kind: ContainerKind) -> Self {
        Self {
            start,
            kind,
            complete: 0,
            current: None,
            marks: Marks::default(),
            last_mark: start,
            name: None,
        }
    }

    /// The name of the next member was read.
    pub(super) fn name(&mut self, name: Span) {
        self.name = Some(name);
    }

    /// The value of a record starts at `at`.
    pub(super) fn begin(&mut self, at: u64) {
        let key = self.name.take();
        let start = key.map_or(at, |key| key.start);
        let index = self.complete;
        if index > 0 {
            if index.is_multiple_of(INDEX_STEP) {
                self.marks.steps.push(start);
                self.last_mark = start;
            } else if start - self.last_mark >= KEEP_AFTER_BYTES {
                self.marks.between.push((index, start));
                self.last_mark = start;
            }
        }
        self.current = Some(Record {
            start,
            number: RecordNumber::Exact(index + 1),
            key,
            text_start: at,
            text_end: None,
        });
    }

    /// The value of the current record ends at `at`.
    pub(super) fn end(&mut self, at: u64) {
        let Some(mut record) = self.current.take() else {
            return;
        };
        self.complete += 1;
        if at - record.start > KEEP_WHOLE_ABOVE_BYTES {
            record.text_end = Some(at);
            self.marks.large.push(record);
        }
    }
}

/// The complete index of a container without a syntax error.
pub(super) struct Finished {
    /// The way to it. `None` when a pass has met it and could not tell.
    pub(super) path: Option<ContainerPath>,
    /// The size of the file that it was made from.
    pub(super) file_bytes: u64,
    pub(super) span: Span,
    pub(super) kind: ContainerKind,
    pub(super) count: u64,
    pub(super) marks: Arc<Marks>,
}
