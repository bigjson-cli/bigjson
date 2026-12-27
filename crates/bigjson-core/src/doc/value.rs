//! The container for a JSON value inside a file.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use crate::cancel::Cancel;
use crate::container::{
    self, Chunk, Chunks, Container, Direction, End, Extent, Found, Place, Progress, Query, Record,
    SyntaxError, Walked,
};
use crate::doc::chunks::{Course, Cuts, Piece};
use crate::doc::marks::{Finished, Growing, Marks};
use crate::doc::pass::Pass;
use crate::doc::saved::{SavedIn, Wanted};
use crate::doc::stream::{Stream, find};
use crate::error::Error;
use crate::kind::ContainerKind;
use crate::limits::{CHUNK_BYTES, INDEX_STEP, KIB};
use crate::path::ContainerPath;
use crate::record::RecordNumber;
use crate::scan::machine::{Machine, Step};
use crate::scan::text::is_space;
use crate::source::ReadAt;
use crate::span::Span;

/// How often a call of `index` that waits for another one looks at its cancel
/// signal.
const WAIT_STEP: Duration = Duration::from_millis(20);

/// A lock is held only for a few assignments, so a panic of another thread
/// leaves nothing half done behind it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The sizes that a test makes smaller.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sizes {
    /// The least size of one chunk.
    pub(crate) chunk_bytes: u64,
    /// One read of a walk.
    pub(crate) read_bytes: u64,
}

impl Default for Sizes {
    fn default() -> Self {
        Self {
            chunk_bytes: CHUNK_BYTES,
            read_bytes: WALK_READ_BYTES,
        }
    }
}

/// How much a walk reads at once: small enough for the cache of a processor core.
const WALK_READ_BYTES: u64 = 256 * KIB;

/// What the containers of one file share.
#[derive(Default)]
pub(super) struct Registry {
    sizes: Sizes,
    /// The indexes of large containers that a pass found on its way, by the
    /// offset of the opening bracket. They stay as long as the file is open.
    kept: Mutex<HashMap<u64, Arc<Finished>>>,
    /// The containers that somebody holds, by the same offset.
    open: Mutex<HashMap<u64, Weak<List>>>,
    /// The root of the document, as long as somebody holds it.
    root: Mutex<Weak<List>>,
    /// Where complete indexes are saved.
    place: Mutex<Option<SavedIn>>,
}

impl Registry {
    #[cfg(test)]
    pub(super) fn with_sizes(sizes: Sizes) -> Self {
        Self {
            sizes,
            ..Self::default()
        }
    }

    /// Keeps the index of a large container as long as the file is open.
    pub(super) fn keep(&self, index: Finished) {
        let index = Arc::new(index);
        lock(&self.kept).insert(index.span.start, Arc::clone(&index));
        self.save(&index);
    }

    /// From now on complete indexes are saved there: these at once.
    pub(super) fn keep_in(&self, place: SavedIn) {
        // Before the lists are asked. One that is complete a moment later saves
        // itself there.
        *lock(&self.place) = Some(place);
        let mut lists: Vec<Arc<List>> = Vec::new();
        lists.extend(lock(&self.root).upgrade());
        lists.extend(lock(&self.open).values().filter_map(Weak::upgrade));
        for list in lists {
            list.save();
        }
        let kept: Vec<_> = lock(&self.kept).values().cloned().collect();
        for index in kept {
            self.save(&index);
        }
    }

    fn save(&self, index: &Finished) {
        let place = lock(&self.place).clone();
        if let Some(place) = place {
            place.save(index);
        }
    }

    /// Gives the list its saved index, if there is one.
    fn load(&self, list: &List) {
        let place = lock(&self.place).clone();
        if let (Some(place), Some(path)) = (place, &list.path) {
            let index = place.load(&Wanted {
                path,
                kind: list.kind(),
                start: list.start,
                end: list.value_end,
                limit: list.limit,
                file_bytes: list.bytes.size(),
            });
            if let Some(index) = index {
                list.take_over(&index);
            }
        }
    }

    /// The root of the document.
    pub(super) fn root(this: &Arc<Self>, list: List) -> Arc<List> {
        this.load(&list);
        let list = Arc::new(list);
        *lock(&this.root) = Arc::downgrade(&list);
        list
    }

    /// The container that starts at `start`, if somebody holds it.
    fn held(&self, start: u64) -> Option<Arc<List>> {
        let list = lock(&self.open).get(&start).and_then(Weak::upgrade);
        list.or_else(|| {
            lock(&self.root)
                .upgrade()
                .filter(|root| root.start == start)
        })
    }

    /// The container at `path`, which starts at `start`: the open one, or a new
    /// one. `end` is its end, if that is known already, and `limit` the end of the
    /// text that it lies in.
    pub(super) fn open(
        this: &Arc<Self>,
        bytes: Arc<dyn ReadAt>,
        path: &ContainerPath,
        (shape, start, end): (Shape, u64, Option<u64>),
        limit: u64,
    ) -> Arc<List> {
        // When a line of a file goes on after the file has grown, a container
        // that ended with the old line does not know the rest.
        let there = |open: &HashMap<u64, Weak<List>>| {
            let list = open.get(&start).and_then(Weak::upgrade);
            list.filter(|list| limit <= list.limit || list.is_closed())
        };
        let known = there(&lock(&this.open));
        if let Some(list) = known {
            return list;
        }
        let mut list = List::new(Arc::clone(this), bytes, shape, false, start, limit);
        list.value_end = end;
        list.path = Some(path.clone());
        let kept = lock(&this.kept).get(&start).cloned();
        match &kept {
            Some(kept) => list.take_over(kept),
            // This reads a file, so nothing is locked.
            None => this.load(&list),
        }
        let list = Arc::new(list);
        {
            let mut open = lock(&this.open);
            // Another thread can have opened it meanwhile.
            if let Some(other) = there(&open) {
                return other;
            }
            open.retain(|_, list| list.strong_count() > 0);
            open.insert(start, Arc::downgrade(&list));
        }
        if kept.is_some_and(|kept| kept.path.is_none()) {
            // Now its path is known.
            list.save();
        }
        list
    }

    /// The kind of the container that starts at `start`, if it is known.
    pub(super) fn kind_at(&self, start: u64) -> Option<ContainerKind> {
        lock(&self.kept).get(&start).map(|index| index.kind)
    }

    /// Asks the marks of the container that starts at `start`, if there are
    /// any.
    pub(super) fn ask<T>(&self, start: u64, question: impl Fn(&Marks) -> Option<T>) -> Option<T> {
        let kept = lock(&self.kept).get(&start).cloned();
        if let Some(index) = kept {
            return question(&index.marks);
        }
        let list = self.held(start)?;
        let known = lock(&list.known);
        question(&known.marks)
    }
}

/// What a container holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// One value that is neither an array nor an object, or no value.
    Single,
    Array,
    Object,
}

/// A JSON value as a list of records.
pub(super) struct List {
    pub(super) registry: Arc<Registry>,
    pub(super) bytes: Arc<dyn ReadAt>,
    /// The way to it. Without one its index is not saved.
    pub(super) path: Option<ContainerPath>,
    pub(super) shape: Shape,
    /// Whether this is the root of a document, so that text behind it is an
    /// error.
    pub(super) is_document: bool,
    /// Offset of the first byte of the value.
    start: u64,
    /// The end of the text that the value lies in: the file, or a record.
    pub(super) limit: u64,
    /// The end of the value, when it was found on the way to it.
    value_end: Option<u64>,
    known: Mutex<Known>,
    turn: Mutex<Turn>,
    turn_ended: Condvar,
}

/// What the index knows now.
struct Known {
    marks: Arc<Marks>,
    /// Records that have ended.
    complete: u64,
    /// The record that the pass is in.
    current: Option<Record>,
    /// The parser has read everything before this.
    reach: u64,
    /// The end of the value.
    end: Option<u64>,
    error: Option<SyntaxError>,
    done: bool,
    cuts: Cuts,
}

impl Known {
    fn update(&mut self, root: &mut Growing, reach: u64, end: Option<u64>) {
        if !root.marks.is_empty() {
            // Nobody else holds these marks as long as they grow.
            Arc::make_mut(&mut self.marks).append(&mut root.marks);
            self.cuts.grow(&self.marks);
        }
        self.complete = root.complete;
        self.current = root.current;
        self.reach = reach;
        self.end = end;
    }

    /// The chunks that are finished. The last one ends with the container. After
    /// a syntax error in its first record it has none.
    fn chunks(&self) -> usize {
        if self.done && self.complete > 0 {
            self.cuts.closed() + 1
        } else {
            self.cuts.closed()
        }
    }
}

/// Who runs the pass.
enum Turn {
    /// Nobody. The next caller of `index` does.
    Free(Box<Pass>),
    Taken,
    Done,
}

/// Gives the turn back when the pass stops, also by a panic.
struct Running<'a> {
    list: &'a List,
    pass: Option<Box<Pass>>,
    done: bool,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        *lock(&self.list.turn) = match self.pass.take() {
            Some(pass) if !self.done => Turn::Free(pass),
            _ => Turn::Done,
        };
        self.list.turn_ended.notify_all();
    }
}

impl List {
    /// The root value of a document.
    pub(super) fn document(
        registry: Arc<Registry>,
        bytes: Arc<dyn ReadAt>,
        start: u64,
        cancel: &Cancel,
    ) -> Result<Self, Error> {
        let limit = bytes.size();
        let start = find(&*bytes, start, limit, cancel, |byte| !is_space(byte))?.unwrap_or(limit);
        let mut first = [0];
        bytes.read_at(start, &mut first)?;
        let shape = match first {
            [b'['] => Shape::Array,
            [b'{'] => Shape::Object,
            _ => Shape::Single,
        };
        let mut list = Self::new(registry, bytes, shape, true, start, limit);
        list.path = Some(ContainerPath::File);
        Ok(list)
    }

    fn new(
        registry: Arc<Registry>,
        bytes: Arc<dyn ReadAt>,
        shape: Shape,
        is_document: bool,
        start: u64,
        limit: u64,
    ) -> Self {
        let cuts = Cuts::new(start, registry.sizes.chunk_bytes);
        let mut list = Self {
            registry,
            bytes,
            path: None,
            shape,
            is_document,
            start,
            limit,
            value_end: None,
            known: Mutex::new(Known {
                marks: Arc::default(),
                complete: 0,
                current: None,
                reach: start,
                end: None,
                error: None,
                done: false,
                cuts,
            }),
            turn: Mutex::new(Turn::Done),
            turn_ended: Condvar::new(),
        };
        let pass = Box::new(Pass::new(start, list.kind()));
        list.turn = Mutex::new(Turn::Free(pass));
        list
    }

    /// Takes over an index that is complete.
    fn take_over(&self, index: &Finished) {
        let mut cuts = Cuts::new(self.start, self.registry.sizes.chunk_bytes);
        cuts.grow(&index.marks);
        *lock(&self.known) = Known {
            marks: Arc::clone(&index.marks),
            complete: index.count,
            current: None,
            reach: self.limit,
            end: Some(index.span.end),
            error: None,
            done: true,
            cuts,
        };
        *lock(&self.turn) = Turn::Done;
    }

    /// Its index, when it is complete and there is no syntax error.
    fn finished(&self) -> Option<Finished> {
        let known = lock(&self.known);
        if !known.done || known.error.is_some() {
            return None;
        }
        Some(Finished {
            path: self.path.clone(),
            file_bytes: self.bytes.size(),
            span: Span::new(self.start, known.end?),
            kind: self.kind(),
            count: known.complete,
            marks: Arc::clone(&known.marks),
        })
    }

    /// Saves the index, if it is complete and there is a place for it.
    fn save(&self) {
        if let Some(index) = self.finished() {
            self.registry.save(&index);
        }
    }

    /// Whether there is a closing bracket, as far as anybody knows.
    fn is_closed(&self) -> bool {
        if self.value_end.is_some() {
            return true;
        }
        let known = lock(&self.known);
        known.end.is_some() && known.error.is_none()
    }

    /// Takes over what the pass has found. `root` keeps no marks.
    pub(super) fn publish(&self, root: &mut Growing, reach: u64, end: Option<u64>) {
        lock(&self.known).update(root, reach, end);
    }

    /// The pass is at its end. A record that holds the error is none.
    ///
    /// All of it changes under one lock: a question in between would take the
    /// end of the text for a place where the text only goes on.
    pub(super) fn finish(&self, root: &mut Growing, end: Option<u64>, error: Option<SyntaxError>) {
        root.current = None;
        let end = end.or_else(|| error.as_ref().map(|error| error.error.offset));
        let mut known = lock(&self.known);
        known.update(root, self.limit, end);
        known.error = error;
        known.done = true;
    }

    /// The machine in front of the first record.
    fn at_start(&self) -> Machine {
        Machine::lenient(self.start)
    }

    fn view(&self) -> View {
        let known = lock(&self.known);
        View {
            complete: known.complete,
            current: known.current,
            reach: known.reach,
            closed: known.end.is_some(),
            done: known.done,
        }
    }
}

/// How far the index was when a question came.
#[derive(Clone, Copy)]
struct View {
    complete: u64,
    current: Option<Record>,
    reach: u64,
    /// Whether no record can follow.
    closed: bool,
    done: bool,
}

impl View {
    fn found(&self) -> u64 {
        self.complete + u64::from(self.current.is_some())
    }

    fn end_after(&self, records: u64) -> End {
        if records < self.found() {
            End::More
        } else if self.closed {
            End::End
        } else {
            End::Pending
        }
    }
}

fn index_of(record: &Record) -> u64 {
    record.number.exact().unwrap_or(1) - 1
}

/// Goes from record to record, by reading the file again. It reads no large
/// record, and nothing that the index has not read.
struct Walk<'a> {
    list: &'a List,
    view: View,
    /// The index of the next record.
    index: u64,
    /// The next record, when it is known without reading.
    ready: Option<Record>,
    stream: Stream<'a>,
}

impl<'a> Walk<'a> {
    /// The next record is the kept one, or the first one.
    fn from_mark(list: &'a List, view: View, mark: Option<(u64, u64)>, cancel: &'a Cancel) -> Self {
        let (index, machine) = match mark {
            Some((index, start)) => {
                let object = list.shape == Shape::Object;
                (index, Machine::before_child(object, start))
            }
            None => (0, list.at_start()),
        };
        Self {
            list,
            view,
            index,
            ready: None,
            stream: Stream::new(&*list.bytes, machine, view.reach, view.done, cancel),
        }
    }

    /// The next record is the one with this index. There is such a record.
    fn from_index(
        list: &'a List,
        view: View,
        index: u64,
        cancel: &'a Cancel,
    ) -> Result<Self, Error> {
        let (large, mark) = {
            let known = lock(&list.known);
            (
                known.marks.large_with(index),
                known.marks.up_to_index(index),
            )
        };
        if let Some(record) = large {
            return Ok(Self::from_record(list, view, record, cancel));
        }
        let mut walk = Self::from_mark(list, view, mark, cancel);
        if index == view.complete {
            walk.index = index;
        }
        while walk.index < index {
            walk.next()?;
        }
        Ok(walk)
    }

    /// The next record is this large one.
    fn from_record(list: &'a List, view: View, record: Record, cancel: &'a Cancel) -> Self {
        let mut walk = Self::from_mark(list, view, None, cancel);
        if let Some(end) = record.text_end {
            let object = list.shape == Shape::Object;
            let machine = Machine::after_child(object, end);
            walk.stream = Stream::new(&*list.bytes, machine, view.reach, view.done, cancel);
        }
        walk.index = index_of(&record);
        walk.ready = Some(record);
        walk
    }

    /// `None` behind the last record that was found.
    fn next(&mut self) -> Result<Option<Record>, Error> {
        let record = if self.ready.is_some() {
            self.ready.take()
        } else if self.index < self.view.complete {
            Some(self.read()?)
        } else if self.index == self.view.complete {
            self.view.current
        } else {
            None
        };
        self.index += u64::from(record.is_some());
        Ok(record)
    }

    fn read(&mut self) -> Result<Record, Error> {
        let records = u64::from(self.list.shape != Shape::Single);
        let mut key = None;
        let mut text_start = 0;
        loop {
            match self.stream.next()? {
                Step::Key { span, depth } if depth == records => key = Some(span),
                Step::Start { at, depth, .. } if depth == records => {
                    let start = key.map_or(at, |key: Span| key.start);
                    let large = lock(&self.list.known).marks.large_at(start);
                    if let Some((record, end)) = large.and_then(|r| Some((r, r.text_end?))) {
                        self.stream.skip_value(end);
                        return Ok(record);
                    }
                    text_start = at;
                }
                Step::End { at, depth } if depth == records => {
                    return Ok(Record {
                        start: key.map_or(text_start, |key| key.start),
                        number: RecordNumber::Exact(self.index + 1),
                        key,
                        text_start,
                        text_end: Some(at),
                    });
                }
                // The index has seen that this record is complete, so a number or
                // a word that goes up to the limit ends there. For anything
                // else this gives a fault.
                Step::More => self.stream.go_on_to(self.view.reach),
                // The index has read records here. They are gone.
                Step::Done | Step::Fault(_) => return Err(Error::Changed),
                _ => {}
            }
        }
    }
}

impl List {
    /// A walk whose next record is the one that a question starts from. `None`
    /// when there is none, or when the index has not come so far.
    fn target<'a>(
        &'a self,
        view: View,
        place: Place,
        cancel: &'a Cancel,
    ) -> Result<Option<Walk<'a>>, Error> {
        let found = view.found();
        let index = match place {
            Place::Record(offset) => {
                return self.record_at(view, offset, cancel).map(Some);
            }
            Place::Number(number) => number.saturating_sub(1),
            Place::Offset(offset) => {
                if let Some(walk) = self.first_from(view, offset, cancel)? {
                    return Ok(Some(walk));
                }
                found.saturating_sub(1)
            }
        };
        if found == 0 || (index >= found && !view.closed) {
            return Ok(None);
        }
        Walk::from_index(self, view, index.min(found - 1), cancel).map(Some)
    }

    /// The first record that starts at or after `offset`.
    fn first_from<'a>(
        &'a self,
        view: View,
        offset: u64,
        cancel: &'a Cancel,
    ) -> Result<Option<Walk<'a>>, Error> {
        if offset >= view.reach {
            return Ok(None);
        }
        let mark = lock(&self.known).marks.up_to_offset(offset);
        let mut walk = Walk::from_mark(self, view, mark, cancel);
        while let Some(record) = walk.next()? {
            if record.start >= offset {
                walk.index -= 1;
                walk.ready = Some(record);
                return Ok(Some(walk));
            }
        }
        Ok(None)
    }

    fn record_at<'a>(
        &'a self,
        view: View,
        offset: u64,
        cancel: &'a Cancel,
    ) -> Result<Walk<'a>, Error> {
        let large = lock(&self.known).marks.large_at(offset);
        if let Some(record) = large.filter(|record| index_of(record) < view.complete) {
            return Ok(Walk::from_record(self, view, record, cancel));
        }
        if view.current.is_some_and(|record| record.start == offset) {
            return Walk::from_index(self, view, view.complete, cancel);
        }
        self.first_from(view, offset, cancel)?
            .filter(|walk| walk.ready.is_some_and(|record| record.start == offset))
            .ok_or_else(|| Error::BadId {
                place: offset.to_string(),
            })
    }

    fn forward(
        view: View,
        mut walk: Walk<'_>,
        inclusive: bool,
        count: usize,
    ) -> Result<Found, Error> {
        if !inclusive {
            walk.next()?;
        }
        let mut records: Vec<Record> = Vec::new();
        while records.len() < count
            && let Some(record) = walk.next()?
        {
            records.push(record);
            if record.text_end.unwrap_or(view.reach) - records[0].start > CHUNK_BYTES {
                break;
            }
        }
        Ok(Found {
            records,
            end: view.end_after(walk.index),
        })
    }

    fn backward(
        &self,
        view: View,
        walk: Walk<'_>,
        inclusive: bool,
        count: usize,
        cancel: &Cancel,
    ) -> Result<Found, Error> {
        let mut records: VecDeque<Record> = VecDeque::new();
        // The records before this index are still to be looked at.
        let mut before = walk.index;
        if inclusive && let Some(record) = { walk }.next()? {
            records.push_front(record);
        }
        let end = |record: &Record| record.text_end.unwrap_or(view.reach);
        let enough = |records: &VecDeque<Record>| {
            records.len() >= count
                || matches!((records.front(), records.back()), (Some(first), Some(last))
                    if end(last) - first.start > CHUNK_BYTES)
        };
        while before > 0 && !enough(&records) {
            // From the last kept record on. They are read forward, but looked at
            // backward.
            let mut walk = {
                let last = before - 1;
                let (large, mark) = {
                    let known = lock(&self.known);
                    (known.marks.large_with(last), known.marks.up_to_index(last))
                };
                match large {
                    Some(record) => Walk::from_record(self, view, record, cancel),
                    None => Walk::from_mark(self, view, mark, cancel),
                }
            };
            let first = walk.index;
            let mut run = Vec::new();
            while walk.index < before
                && let Some(record) = walk.next()?
            {
                run.push(record);
            }
            for record in run.into_iter().rev() {
                if enough(&records) {
                    break;
                }
                records.push_front(record);
            }
            before = first;
        }
        let left = records.front().map_or(before, index_of);
        Ok(Found {
            records: records.into(),
            end: if left > 0 { End::More } else { End::End },
        })
    }
}

impl List {
    /// What is known about a chunk, and how many records it has.
    fn piece(&self, known: &Known, index: u64) -> Option<(Piece, u64)> {
        let place = usize::try_from(index).ok()?;
        let piece = (place < known.chunks()).then(|| known.cuts.piece(place, self.start))?;
        let next = piece.next.map_or(known.complete, |(next, _)| next);
        Some((piece, next - piece.first))
    }

    /// The end of the last chunk.
    fn end(&self, known: &Known) -> u64 {
        known.end.unwrap_or(self.limit)
    }
}

impl Container for List {
    fn kind(&self) -> ContainerKind {
        match self.shape {
            Shape::Object => ContainerKind::Object,
            Shape::Single | Shape::Array => ContainerKind::List,
        }
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        Arc::clone(&self.bytes)
    }

    fn extent(&self) -> Extent {
        let end = lock(&self.known).end.or(self.value_end);
        Extent {
            span: Span::new(self.start, end.unwrap_or_else(|| self.bytes.size())),
            end_known: end.is_some(),
        }
    }

    fn progress(&self) -> Progress {
        let known = lock(&self.known);
        let reach = known.end.map_or(known.reach, |end| end.min(known.reach));
        Progress {
            bytes: reach - self.start,
            records: known.complete + u64::from(known.current.is_some()),
            done: known.done,
            reach,
        }
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        lock(&self.known).error.clone()
    }

    fn focus(&self, _offset: u64) {}

    fn index(&self, cancel: &Cancel) -> Result<(), Error> {
        let mut turn = lock(&self.turn);
        let pass = loop {
            match std::mem::replace(&mut *turn, Turn::Taken) {
                Turn::Free(pass) => break pass,
                Turn::Done => {
                    *turn = Turn::Done;
                    return Ok(());
                }
                Turn::Taken => {}
            }
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            turn = self
                .turn_ended
                .wait_timeout(turn, WAIT_STEP)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        };
        drop(turn);
        let mut running = Running {
            list: self,
            pass: Some(pass),
            done: false,
        };
        if let Some(pass) = &mut running.pass {
            pass.run(self, cancel)?;
            // Whoever waits for the end of the index finds it on the disk.
            self.save();
        }
        running.done = true;
        Ok(())
    }

    fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error> {
        let nothing = |end| Found {
            records: Vec::new(),
            end,
        };
        if query.count == 0 {
            return Ok(nothing(End::More));
        }
        let view = self.view();
        let Some(walk) = self.target(view, query.from, cancel)? else {
            return Ok(nothing(if view.closed { End::End } else { End::Pending }));
        };
        match query.direction {
            Direction::Forward => Self::forward(view, walk, query.inclusive, query.count),
            Direction::Backward => self.backward(view, walk, query.inclusive, query.count, cancel),
        }
    }

    fn chunks(&self) -> Chunks {
        let known = lock(&self.known);
        Chunks {
            known: known.chunks() as u64,
            complete: known.done,
        }
    }

    fn chunk(&self, index: u64) -> Option<Chunk> {
        let known = lock(&self.known);
        let (piece, _) = self.piece(&known, index)?;
        let end = piece
            .next
            .map_or_else(|| self.end(&known), |(_, start)| start);
        Some(Chunk {
            index,
            span: Span::new(piece.start, end),
            first: Some(piece.first + 1),
        })
    }

    fn chunk_at(&self, offset: u64) -> Option<u64> {
        let known = lock(&self.known);
        let (place, chunks) = (known.cuts.holder_of(offset), known.chunks());
        if place < chunks {
            Some(place as u64)
        } else {
            None
        }
    }

    fn walk(
        &self,
        chunk: &Chunk,
        how: container::Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        let course = {
            let known = lock(&self.known);
            let (piece, count) = self.piece(&known, chunk.index).ok_or(Error::Changed)?;
            Course {
                bytes: Arc::clone(&self.bytes),
                shape: self.shape,
                first: piece.first,
                count,
                start: piece.start,
                limit: piece
                    .next
                    .map_or_else(|| self.end(&known), |(_, start)| start),
                ends: piece.next.is_none(),
                large: known.marks.large_among(piece.first, count),
                read_bytes: self.registry.sizes.read_bytes,
            }
        };
        course.walk(how, each)
    }

    fn pick(
        &self,
        chunk: &Chunk,
        positions: &[u32],
        cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        let piece = self.piece(&lock(&self.known), chunk.index);
        let (piece, count) = piece.ok_or(Error::Changed)?;
        let view = self.view();
        let mut records = Vec::with_capacity(positions.len());
        let mut walk: Option<Walk<'_>> = None;
        for &position in positions {
            if u64::from(position) >= count {
                return Err(Error::Changed);
            }
            let index = piece.first + u64::from(position);
            // From a record that is not far before this one it goes on reading.
            let near = walk
                .take()
                .filter(|walk| walk.index <= index && index - walk.index < INDEX_STEP);
            let mut here = match near {
                Some(near) => near,
                None => Walk::from_index(self, view, index, cancel)?,
            };
            while here.index < index {
                here.next()?;
            }
            records.push(here.next()?.ok_or(Error::Changed)?);
            walk = Some(here);
        }
        Ok(records)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Containers;
    use crate::limits::NESTED_INDEX_ABOVE_BYTES;
    use crate::scan::children;

    /// The index and all records of a document.
    fn indexed(text: &[u8]) -> (Vec<Record>, Option<SyntaxError>) {
        let list = Containers::new()
            .document(Arc::new(text.to_vec()), 0)
            .expect("it opens");
        list.index(&Cancel::new()).expect("it reads");
        let query = Query {
            from: Place::Number(1),
            direction: Direction::Forward,
            count: usize::MAX,
            inclusive: true,
        };
        let found = list.records(&query, &Cancel::new()).expect("it reads");
        assert_eq!(found.end, End::End);
        assert_eq!(list.progress().records, found.records.len() as u64);
        (found.records, list.syntax_error())
    }

    /// The index leaves out what lies whole in a piece, so records across the borders
    /// of the pieces, which are at 64 and about 192 KiB, count.
    #[test]
    fn the_index_of_a_document_of_several_pieces_is_that_of_its_text() {
        let member =
            |number: usize| format!(r#""m{number}": {{"a":[1,{{"é":"漢\n"}},[ ]],"b":-0.5e3}}"#);
        let members: Vec<_> = (0..6_000).map(member).collect();
        for shift in (0..members[0].len()).step_by(7) {
            let start = " ".repeat(shift);
            let mut text = format!("{{{start}{}}}", members.join(",")).into_bytes();
            assert!(text.len() > 200 * 1024);
            let expected: Vec<_> = children(&text)
                .map(|child| child.expect("it is valid"))
                .map(|child| (child.key, child.value.span))
                .collect();
            let places = |records: &[Record]| -> Vec<_> {
                let place = |record: &Record| (record.key, record.text().expect("it has ended"));
                records.iter().map(place).collect()
            };
            let (records, error) = indexed(&text);
            assert_eq!(places(&records), expected);
            assert_eq!(error, None);

            // A fault in a record behind the first border.
            let broken = 3_000 + shift;
            let at = expected[broken].1.start + 5;
            text[usize::try_from(at).expect("it is in memory")] = b':';
            let (records, error) = indexed(&text);
            assert_eq!(places(&records), expected[..broken]);
            assert_eq!(error.map(|error| error.error.offset), Some(at));
        }
    }

    /// The pieces end at 64, 192, 448 and 960 KiB, and then after each further MiB: the
    /// last of these ends lies 32 KiB before the items.
    #[test]
    fn a_large_container_with_blanks_behind_its_bracket_has_its_records() {
        let blanks = NESTED_INDEX_ABOVE_BYTES + (960 + 32) * KIB;
        let blanks = " ".repeat(usize::try_from(blanks).expect("it fits"));
        for (open, items) in [("[", "1,2,3]"), ("{", r#""a":1,"b":2,"c":3}"#)] {
            let text = format!("[7,{open}{blanks}{items},8]").into_bytes();
            let containers = Containers::new();
            let root = containers.document(Arc::new(text), 0).expect("it opens");
            root.index(&Cancel::new()).expect("it reads");
            assert_eq!(root.progress().records, 3);
            let path = ContainerPath::Inside {
                record: 3,
                steps: Vec::new(),
            };
            let inner = containers
                .open(&*root, &path, &Cancel::new())
                .expect("it opens");
            // The pass over the root has indexed it.
            let progress = inner.progress();
            assert_eq!((progress.done, progress.records), (true, 3));
        }
    }
}
