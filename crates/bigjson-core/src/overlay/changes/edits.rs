//! All changes of a file in its order, for the writer.
//!
//! What single changes have made lies in sets that are in this order. What bulk changes make
//! is worked out chunk by chunk, ahead of the writer and on threads of its own. Both flow
//! together in [`All`], and [`Runs`] makes splices of them: there it is decided which commas
//! and line ends go with a record, so it does not matter in which chunk it lies.

use std::collections::{BTreeMap, VecDeque};
use std::iter::Peekable;
use std::num::NonZeroUsize;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::cancel::Cancel;
use crate::container::{Chunk, Container, LongRecords, Walk};
use crate::error::Error;
use crate::kind::FileKind;
use crate::limits::{CHUNK_BYTES, LONG_RECORD_ABOVE_BYTES, MIB};
use crate::overlay::changes::bulk::{Bulk, Stands, positions, record_around, size_with};
use crate::overlay::changes::join::{
    Event, Gap, Gone, Group, List, Piece, Runs, Side, State, span_holds,
};
use crate::overlay::changes::settle::{
    Of, Outcome, Purpose, Settling, line_end_at, line_end_before, line_sides,
};
use crate::overlay::changes::{Action, Overlay};
use crate::overlay::{Edit, Edits, Seen, Splice};
use crate::record::RecordId;
use crate::source::ReadAt;
use crate::span::Span;

/// So many chunks for each thread are worked out ahead of the writer at the most.
const CHUNKS_AHEAD: usize = 2;

/// What all chunks together may take that the writer has not come to yet, about.
const AHEAD_MAX_BYTES: u64 = 32 * MIB;

/// A walk can have a place among the long records while a record of this size is in memory: it
/// takes it for one that may be longer until its line end was read. Over lines it keeps the
/// place until it ends, so that line must be the last one of its chunk.
const MAY_BE_LONG_BYTES: u64 = LONG_RECORD_ABOVE_BYTES;
const _: () = assert!(CHUNK_BYTES <= MAY_BE_LONG_BYTES);

/// So many records are handed on at once.
const BATCH_RECORDS: usize = 1_024;

/// Whoever waits for a thread looks this often whether it was stopped.
const STOP_CHECK_INTERVAL: Duration = Duration::from_millis(20);

/// See [`Overlay::edits`].
pub(super) fn edits(overlay: &Arc<Overlay>, threads: NonZeroUsize) -> Box<dyn Edits> {
    let work = Work {
        state: overlay.state.clone(),
        file: Arc::clone(&overlay.file),
        kind: overlay.kind,
    };
    Box::new(All::new(work, threads))
}

/// See [`Overlay::size_after`].
pub(super) fn size_after(overlay: &Overlay, size: u64) -> u64 {
    let mut state = overlay.state.clone();
    state.bulks = Arc::new([]);
    let work = Work {
        state,
        file: Arc::clone(&overlay.file),
        kind: overlay.kind,
    };
    let (mut out, mut put) = (0, 0);
    let mut all = All::new(work, NonZeroUsize::MIN);
    // A file that cannot be read is told by whoever writes the new one.
    while let Ok(Some(edit)) = all.next(&Cancel::new()) {
        out += edit.splice.span.len();
        put += edit.splice.text.len() as u64;
    }
    for bulk in &*overlay.state.bulks {
        let (gains, loses) = about(bulk);
        put += gains;
        out += loses;
    }
    (size + put).saturating_sub(out)
}

/// So many chunks of a set, and so many records of each, stand for all of them.
const SAMPLE_CHUNKS: usize = 16;
const SAMPLE_RECORDS: usize = 8;

/// How many bytes a bulk change brings and takes, about: those of some records out of its
/// set, times their number.
fn about(bulk: &Bulk) -> (u64, u64) {
    let count = bulk.count_in_file();
    let mut looked = 0_u64;
    let (mut gains, mut loses) = (0, 0);
    let cancel = Cancel::new();
    let container = &bulk.at.container;
    let bytes = container.bytes();
    let chunks: Vec<_> = bulk
        .set
        .chunks
        .iter()
        .filter(|(chunk, _)| bulk.is_in(chunk.span))
        .collect();
    let every = chunks.len().div_ceil(SAMPLE_CHUNKS).max(1);
    for (chunk, matches) in chunks.into_iter().step_by(every) {
        let some: Vec<u32> = positions(matches).take(SAMPLE_RECORDS).collect();
        let Ok(records) = container.pick(chunk, &some, &cancel) else {
            continue;
        };
        for record in records {
            let Some(text) = record.text() else {
                continue;
            };
            looked += 1;
            if bulk.is_delete() {
                loses += text.end - record.start + 1;
                continue;
            }
            if text.len() > MIB {
                continue;
            }
            let Ok(text) = bytes.read_span(text) else {
                continue;
            };
            if let Ok(Some(splices)) = bulk.act(&text, &cancel) {
                let after = size_with(text.len() as u64, &splices);
                gains += after.saturating_sub(text.len() as u64);
                loses += (text.len() as u64).saturating_sub(after);
            }
        }
    }
    let of_all = |sum: u64| {
        let all = u128::from(sum) * u128::from(count) / u128::from(looked.max(1));
        u64::try_from(all).unwrap_or(u64::MAX / 4)
    };
    if looked == 0
        && let Action::Set { text, .. } = &bulk.action
    {
        return (count.saturating_mul(text.len() as u64), 0);
    }
    (of_all(gains), of_all(loses))
}

/// What the changes are worked out of.
struct Work {
    state: State,
    file: Arc<dyn Container>,
    kind: FileKind,
}

/// A record that bulk changes have changed. Of what single changes have made of it, all is
/// in here.
struct Changed {
    /// With its name.
    start: u64,
    text: Span,
    what: Now,
}

/// What is there now.
enum Now {
    Gone(Arc<Gone>),
    /// Most have one.
    One(Splice),
    Events(Box<[Event]>),
}

impl Changed {
    fn place(&self) -> (u64, u8) {
        match self.what {
            Now::Gone(_) => (self.start, 1),
            Now::One(_) | Now::Events(_) => (self.text.start, 1),
        }
    }

    /// Whether this is in the text of the record already.
    fn hides(&self, event: &Event) -> bool {
        match event {
            Event::Put(put) => span_holds(self.text, put.span),
            Event::Text(splice) => span_holds(self.text, splice.span),
            Event::Gone(gone) => self.start <= gone.span.start && gone.span.end <= self.text.end,
            Event::Group(group) => self.text.start < group.gap.at && group.gap.at < self.text.end,
        }
    }

    /// The memory that it holds, about.
    fn bytes(&self) -> u64 {
        let texts = match &self.what {
            Now::Gone(_) => size_of::<Gone>(),
            Now::One(splice) => splice.text.len(),
            Now::Events(events) => {
                let of = |event: &Event| match event {
                    Event::Put(put) => 128 + put.text.len(),
                    Event::Text(splice) => splice.text.len(),
                    Event::Gone(_) | Event::Group(_) => 128,
                };
                size_of_val(&**events) + events.iter().map(of).sum::<usize>()
            }
        };
        (size_of::<Self>() + texts) as u64
    }
}

/// See [`edits`].
struct All {
    work: Arc<Work>,
    threads: NonZeroUsize,
    /// What single changes have made.
    base: Peekable<std::vec::IntoIter<Event>>,
    /// What bulk changes have made. `None`: nobody has asked for it yet.
    ahead: Option<Ahead>,
    front: Option<Changed>,
    /// The last one that was taken in.
    last: Option<Changed>,
    runs: Runs,
    ready: VecDeque<Piece>,
    is_done: bool,
}

impl All {
    fn new(work: Work, threads: NonZeroUsize) -> Self {
        let base: Vec<Event> = work.state.events().collect();
        Self {
            work: Arc::new(work),
            threads,
            base: base.into_iter().peekable(),
            ahead: None,
            front: None,
            last: None,
            runs: Runs::default(),
            ready: VecDeque::new(),
            is_done: false,
        }
    }

    /// Takes in the next one of all that is pending.
    fn go_on(&mut self, cancel: &Cancel) -> Result<(), Error> {
        if self.ahead.is_none() {
            let tasks = self.work.plan(cancel)?;
            self.ahead = Some(Ahead::new(&self.work, tasks, self.threads));
        }
        if self.front.is_none()
            && let Some(ahead) = &mut self.ahead
        {
            self.front = ahead.next(cancel)?;
        }
        let mut pieces = Vec::new();
        let is_hidden = |event: &Event| {
            let changed = self.last.iter().chain(&self.front);
            changed.into_iter().any(|changed| changed.hides(event))
        };
        if self.base.next_if(is_hidden).is_some() {
            return Ok(());
        }
        let is_before = |event: &Event| {
            let front = self.front.as_ref();
            front.is_none_or(|front| event.place() < front.place())
        };
        if let Some(event) = self.base.next_if(is_before) {
            let event = self.work.with_line_ends(event, cancel)?;
            self.runs.push(event, &mut pieces);
        } else if let Some(mut changed) = self.front.take() {
            match std::mem::replace(&mut changed.what, Now::Events(Box::default())) {
                Now::Gone(gone) => self.runs.push(Event::Gone(gone), &mut pieces),
                Now::One(splice) => self.runs.push(Event::Text(splice), &mut pieces),
                Now::Events(events) => {
                    for event in events {
                        self.runs.push(event, &mut pieces);
                    }
                }
            }
            self.last = Some(changed);
        } else {
            std::mem::take(&mut self.runs).finish(&mut pieces);
            self.is_done = true;
        }
        self.ready.extend(pieces);
        Ok(())
    }

    /// A change for the writer.
    fn edit(&self, piece: Piece, cancel: &Cancel) -> Result<Edit, Error> {
        let Piece {
            splice,
            news,
            put,
            seen,
            ..
        } = piece;
        let mut seen = seen;
        seen.extend(put.and_then(|put| put.seen.clone()));
        let seen = if seen.len() > 1 {
            // Records side by side: each was seen by its own change. The writer compares
            // once more what is seen now.
            let bytes = self.work.file.bytes();
            for one in &seen {
                one.check(&*bytes, cancel)?;
            }
            Some(Seen::around(&*bytes, splice.span, cancel)?)
        } else {
            seen.pop()
        };
        let records = news.iter().map(|new| {
            let id = RecordId::Inserted {
                after: new.after,
                sequence: new.sequence,
            };
            (id, new.span.start)
        });
        Ok(Edit {
            records: records.collect(),
            splice,
            seen,
        })
    }
}

impl Edits for All {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Edit>, Error> {
        loop {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if let Some(piece) = self.ready.pop_front() {
                return self.edit(piece, cancel).map(Some);
            } else if self.is_done {
                return Ok(None);
            } else {
                self.go_on(cancel)?;
            }
        }
    }
}

// ----------------------------------------------------------------------- the work

/// A part of the work, in the order of the file.
enum Task {
    /// The records that start in a part of a chunk.
    Records {
        run: Arc<[Arc<Bulk>]>,
        /// The records in it with containers in them in which bulk changes were made.
        holders: Vec<u64>,
        chunk: Chunk,
        starts: Span,
    },
    /// A large record that is deleted.
    Deleted(Arc<Bulk>, Of),
}

impl Work {
    fn settling<'a>(&self, file: &'a dyn ReadAt, cancel: &'a Cancel) -> Settling<'a> {
        Settling {
            purpose: Purpose::Write {
                file,
                kind: self.kind,
            },
            below: u64::MAX,
            cancel,
        }
    }

    fn plan(&self, cancel: &Cancel) -> Result<Vec<Task>, Error> {
        let mut tasks = Vec::new();
        self.plan_in(None, &mut tasks, cancel)?;
        Ok(tasks)
    }

    /// The work in a large record, or in the whole file.
    fn plan_in(
        &self,
        within: Option<Span>,
        tasks: &mut Vec<Task>,
        cancel: &Cancel,
    ) -> Result<(), Error> {
        let mut lists: BTreeMap<List, Vec<Arc<Bulk>>> = BTreeMap::new();
        for bulk in &*self.state.bulks {
            let is_here = match (within, bulk.list) {
                (None, _) => true,
                (Some(within), Some(start)) => within.contains(start),
                (Some(_), None) => false,
            };
            // Whatever takes a container away takes it away from the file.
            let is_there = !self.state.rests(bulk.list, u64::MAX);
            if is_here && is_there && bulk.count_in_file() > 0 {
                lists.entry(bulk.list).or_default().push(Arc::clone(bulk));
            }
        }
        // Containers that lie in others are dealt with there.
        let mut end = 0;
        let keys: Vec<List> = lists.keys().copied().collect();
        for list in &keys {
            if list.is_some_and(|start| start < end) {
                continue;
            }
            let run: Arc<[Arc<Bulk>]> = lists[list].as_slice().into();
            let extent = run[0].extent();
            end = extent.end;
            let container = &*run[0].at.container;
            let mut holders: BTreeMap<u64, Of> = BTreeMap::new();
            for start in keys.iter().copied().flatten() {
                if Some(start) != *list && extent.contains(start) {
                    let place = Span::new(start, start);
                    let record = record_around(container, place, cancel)?;
                    if let Some(of) = record.and_then(|record| Of::record(*list, &record)) {
                        holders.insert(of.start, of);
                    }
                }
            }
            self.plan_list(&run, &holders, tasks, cancel)?;
        }
        Ok(())
    }

    fn plan_list(
        &self,
        run: &Arc<[Arc<Bulk>]>,
        holders: &BTreeMap<u64, Of>,
        tasks: &mut Vec<Task>,
        cancel: &Cancel,
    ) -> Result<(), Error> {
        let container = &*run[0].at.container;
        for index in 0..container.chunks().known {
            let Some(chunk) = container.chunk(index) else {
                break;
            };
            let is_in = run.iter().any(|bulk| bulk.is_in(chunk.span));
            let holders = holders.range(chunk.span.start..chunk.span.end);
            if !is_in && holders.clone().next().is_none() {
                continue;
            }
            // A line without a byte can stand at the very end.
            let chunk_end = chunk.span.end.max(chunk.span.start + 1);
            let mut from = chunk.span.start;
            let mut small = Vec::new();
            let task = |starts, holders| Task::Records {
                run: Arc::clone(run),
                holders,
                chunk,
                starts,
            };
            let bytes = self.file.bytes();
            let settling = self.settling(&*bytes, cancel);
            let run_here: Vec<&Arc<Bulk>> = run.iter().collect();
            for (start, of) in holders {
                let on = settling.on_record(&self.state, &run_here, of)?;
                if on.iter().any(|bulk| !bulk.is_delete()) {
                    small.push(*start);
                    continue;
                }
                // Nothing is done with its text as a whole, so what lies in it is work of its
                // own.
                tasks.push(task(Span::new(from, *start), std::mem::take(&mut small)));
                from = start + 1;
                match on.first() {
                    Some(bulk) => tasks.push(Task::Deleted(Arc::clone(bulk), *of)),
                    None => self.plan_in(Some(of.text), tasks, cancel)?,
                }
            }
            tasks.push(task(Span::new(from, chunk_end), small));
        }
        Ok(())
    }

    /// Does a part of the work and hands on what it finds. `give` gets whether it may wait.
    fn run(
        &self,
        task: &Task,
        (alone, long): (&Mutex<()>, &LongRecords),
        cancel: &Cancel,
        give: &mut dyn FnMut(Changed, bool) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let file = self.file.bytes();
        let settling = self.settling(&*file, cancel);
        let (run, holders, chunk, starts) = match task {
            Task::Records {
                run,
                holders,
                chunk,
                starts,
            } => (run, holders, chunk, *starts),
            Task::Deleted(bulk, of) => {
                let gone = settling.gone(bulk, of, true)?;
                let changed = Changed {
                    start: of.start,
                    text: of.text,
                    what: Now::Gone(Arc::new(gone)),
                };
                return give(changed, true);
            }
        };
        let how = Walk {
            cancel,
            alone,
            long,
        };
        let list = run[0].list;
        run[0].at.container.walk(chunk, how, &mut |walked| {
            let record = &walked.record;
            if !starts.contains(record.start) {
                return Ok(());
            }
            let of = Of {
                list,
                start: record.start,
                text: record.text().ok_or(Error::Fault)?,
                stands: Stands::InChunk(chunk.span.start, walked.position),
            };
            let mut is_in = holders.contains(&of.start);
            for bulk in &**run {
                is_in = is_in || bulk.holds(of.start, of.stands, cancel)?;
            }
            if !is_in {
                return Ok(());
            }
            let what = match settling.outcome(&self.state, &of, walked.text)? {
                Outcome::Nothing => return Ok(()),
                Outcome::Splices(mut splices) => match splices.pop() {
                    Some(one) if splices.is_empty() => Now::One(one),
                    last => {
                        splices.extend(last);
                        Now::Events(splices.into_iter().map(Event::Text).collect())
                    }
                },
                Outcome::State(state) => match state.gone.get(of.start) {
                    Some(_) if self.state.is_deleted(of.start) => return Ok(()),
                    Some(gone) => Now::Gone(Arc::clone(gone)),
                    None => {
                        let is_name = |event: &Event| {
                            matches!(event, Event::Put(put) if put.span.start < of.text.start)
                        };
                        let events = state.events().filter(|event| !is_name(event));
                        Now::Events(events.collect())
                    }
                },
            };
            let changed = Changed {
                start: of.start,
                text: of.text,
                what,
            };
            // While a long record is in memory this thread can have the place that the one
            // before the writer waits for. So it must not wait for the writer.
            let is_short = record.bytes().is_some_and(|bytes| bytes < MAY_BE_LONG_BYTES);
            give(changed, is_short)
        })?;
        Ok(())
    }

    /// Records that go or come in a file of lines take line ends along, as those of a list
    /// take commas.
    fn with_line_ends(&self, event: Event, cancel: &Cancel) -> Result<Event, Error> {
        if self.kind != FileKind::Jsonl {
            return Ok(event);
        }
        let bytes = self.file.bytes();
        let first = self.file.extent().span.start;
        Ok(match event {
            Event::Gone(gone) if gone.list.is_none() => {
                let (before, after) = line_sides(&*bytes, first, gone.span, cancel)?;
                Event::Gone(Arc::new(Gone {
                    before,
                    after,
                    span: gone.span,
                    list: None,
                    seq: gone.seq,
                    seen: gone.seen.clone(),
                    tail: gone.tail,
                }))
            }
            Event::Group(group) if group.gap.list.is_none() => {
                let gap = line_gap(&*bytes, first, &group.gap, &*self.file, cancel)?;
                Event::Group(Arc::new(Group {
                    gap: Arc::new(gap),
                    slots: group.slots.clone(),
                }))
            }
            event => event,
        })
    }
}

/// The place of new lines, with the line end that each of them brings.
fn line_gap(
    bytes: &dyn ReadAt,
    first: u64,
    gap: &Gap,
    file: &dyn Container,
    cancel: &Cancel,
) -> Result<Gap, Error> {
    let text_of = |size: u64| -> Option<&'static [u8]> {
        match size {
            0 => None,
            1 => Some(b"\n"),
            _ => Some(b"\r\n"),
        }
    };
    let (behind, line_end) = match gap.after {
        // Behind a line, with its line end. The last line may have none, and then the line
        // before it tells.
        Some(line) => {
            let size = line_end_at(bytes, gap.at, cancel)?;
            let behind = match size {
                0 => Side::Nothing,
                size => Side::Record(gap.at + size),
            };
            let line_end = match text_of(size) {
                Some(line_end) => Some(line_end),
                None => text_of(line_end_before(bytes, first, line, cancel)?),
            };
            (behind, line_end)
        }
        // At the start.
        None => match record_around(file, Span::new(first, first), cancel)? {
            None => (Side::Nothing, None),
            Some(record) => {
                let end = record.text_end.ok_or(Error::Fault)?;
                (
                    Side::Record(first),
                    text_of(line_end_at(bytes, end, cancel)?),
                )
            }
        },
    };
    Ok(Gap {
        behind,
        comma: line_end.unwrap_or(b"\n").into(),
        ..gap.clone()
    })
}

// ------------------------------------------------------------------- ahead of the writer

/// The work on threads, handed on in the order of the file.
struct Ahead {
    work: Arc<Work>,
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
    batch: std::vec::IntoIter<Changed>,
}

struct Shared {
    tasks: Vec<Task>,
    queue: Mutex<Queue>,
    /// Told whenever the queue has changed.
    moved: Condvar,
    /// So that only one large record is in memory at a time.
    alone: Mutex<()>,
    /// And only a few long ones, whatever the number of threads.
    long: LongRecords,
    cancel: Cancel,
    /// What one task may have ready before it waits for the writer.
    most_bytes: u64,
    most_ahead: usize,
}

#[derive(Default)]
struct Queue {
    /// The next task for a thread.
    next: usize,
    /// The one from which the writer takes.
    current: usize,
    /// Those from `current` on.
    ready: BTreeMap<usize, Ready>,
}

/// What a task has found.
#[derive(Default)]
struct Ready {
    batches: VecDeque<(u64, Vec<Changed>)>,
    bytes: u64,
    end: Option<Result<(), Error>>,
}

impl Shared {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'q>(&self, queue: MutexGuard<'q, Queue>) -> MutexGuard<'q, Queue> {
        let waited = self.moved.wait_timeout(queue, STOP_CHECK_INTERVAL);
        waited.unwrap_or_else(PoisonError::into_inner).0
    }

    /// Hands on a batch. It waits until there is room, if it may.
    fn give(&self, task: usize, batch: Vec<Changed>, may_wait: bool) -> Result<(), Error> {
        let bytes = batch.iter().map(Changed::bytes).sum::<u64>();
        let mut queue = self.queue();
        loop {
            if self.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let ready = queue.ready.entry(task).or_default();
            if !may_wait || ready.bytes == 0 || ready.bytes + bytes <= self.most_bytes {
                ready.bytes += bytes;
                ready.batches.push_back((bytes, batch));
                self.moved.notify_all();
                return Ok(());
            }
            queue = self.long.rest(|| self.wait(queue));
        }
    }

    fn end(&self, task: usize, end: Result<(), Error>) {
        self.queue().ready.entry(task).or_default().end = Some(end);
        self.moved.notify_all();
    }

    /// Takes one task after the other. Whoever waits for the writer needs no memory for long
    /// records meanwhile.
    fn work(&self, work: &Work) {
        let _awake = self.long.stay_awake();
        loop {
            let mut queue = self.queue();
            let task = loop {
                if self.cancel.is_cancelled() || queue.next >= self.tasks.len() {
                    return;
                }
                if queue.next < queue.current + self.most_ahead {
                    break queue.next;
                }
                queue = self.long.rest(|| self.wait(queue));
            };
            queue.next += 1;
            drop(queue);
            // A thread that panics must not leave the writer waiting.
            let mut ending = Ending {
                shared: self,
                task,
                end: Some(Err(Error::Fault)),
            };
            ending.end = Some(self.run(work, task));
        }
    }

    fn run(&self, work: &Work, task: usize) -> Result<(), Error> {
        let mut batch = Vec::new();
        let mut bytes = 0;
        let mut give = |changed: Changed, may_wait| {
            bytes += changed.bytes();
            batch.push(changed);
            if batch.len() < BATCH_RECORDS && bytes < self.most_bytes / 4 {
                return Ok(());
            }
            bytes = 0;
            self.give(task, std::mem::take(&mut batch), may_wait)
        };
        work.run(
            &self.tasks[task],
            (&self.alone, &self.long),
            &self.cancel,
            &mut give,
        )?;
        self.give(task, batch, true)
    }
}

struct Ending<'s> {
    shared: &'s Shared,
    task: usize,
    end: Option<Result<(), Error>>,
}

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        if let Some(end) = self.end.take() {
            self.shared.end(self.task, end);
        }
    }
}

impl Ahead {
    fn new(work: &Arc<Work>, tasks: Vec<Task>, threads: NonZeroUsize) -> Self {
        let threads = threads.get().min(tasks.len());
        let most_ahead = CHUNKS_AHEAD * threads.max(1);
        let shared = Arc::new(Shared {
            tasks,
            queue: Mutex::default(),
            moved: Condvar::new(),
            alone: Mutex::new(()),
            long: LongRecords::default(),
            cancel: Cancel::new(),
            most_bytes: AHEAD_MAX_BYTES / most_ahead as u64,
            most_ahead,
        });
        let start = |_| {
            let (shared, work) = (Arc::clone(&shared), Arc::clone(work));
            let name = thread::Builder::new().name("edits".to_owned());
            name.spawn(move || shared.work(&work)).ok()
        };
        // One more thread would only make the writer wait for it. If the system gives none,
        // the writer does the work itself, too.
        let threads = if threads > 1 {
            (0..threads).filter_map(start).collect()
        } else {
            Vec::new()
        };
        Self {
            work: Arc::clone(work),
            shared,
            threads,
            batch: Vec::new().into_iter(),
        }
    }

    /// The next record that bulk changes have changed.
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Changed>, Error> {
        loop {
            if let Some(changed) = self.batch.next() {
                return Ok(Some(changed));
            }
            let batch = if self.threads.is_empty() {
                self.work_here(cancel)?
            } else {
                self.wait_for_batch(cancel)?
            };
            match batch {
                Some(batch) => self.batch = batch.into_iter(),
                None => return Ok(None),
            }
        }
    }

    /// Does the next task in this thread.
    fn work_here(&self, cancel: &Cancel) -> Result<Option<Vec<Changed>>, Error> {
        let next = {
            let mut queue = self.shared.queue();
            queue.next += 1;
            queue.next - 1
        };
        let Some(task) = self.shared.tasks.get(next) else {
            return Ok(None);
        };
        let mut all = Vec::new();
        self.work.run(
            task,
            (&self.shared.alone, &self.shared.long),
            cancel,
            &mut |changed, _| {
                all.push(changed);
                Ok(())
            },
        )?;
        Ok(Some(all))
    }

    fn wait_for_batch(&self, cancel: &Cancel) -> Result<Option<Vec<Changed>>, Error> {
        let mut queue = self.shared.queue();
        loop {
            let current = queue.current;
            if current >= self.shared.tasks.len() {
                return Ok(None);
            }
            let ready = queue.ready.entry(current).or_default();
            if let Some((bytes, batch)) = ready.batches.pop_front() {
                ready.bytes -= bytes;
                self.shared.moved.notify_all();
                return Ok(Some(batch));
            }
            if let Some(end) = ready.end.take() {
                end?;
                queue.ready.remove(&current);
                queue.current += 1;
                self.shared.moved.notify_all();
                continue;
            }
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            queue = self.shared.wait(queue);
        }
    }
}

impl Drop for Ahead {
    /// No thread goes on when nobody asks any more.
    fn drop(&mut self) {
        self.shared.cancel.cancel();
        self.shared.moved.notify_all();
        for thread in self.threads.drain(..) {
            // One that has panicked has told it.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container::{Direction, Place as At, Query, Record};
    use crate::doc::Containers;
    use crate::doc::value::Sizes;
    use crate::jsonl::Lines;
    use crate::overlay::changes::{Applied, Changes, NewChange, Place, Refused, Step};
    use crate::overlay::{Frozen, Look, Mark};
    use crate::path::{ContainerPath, FieldPath, FieldStep, PathStep};

    fn numbers(chance: &mut u64, below: usize) -> usize {
        *chance = chance
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((*chance >> 33) % below as u64) as usize
    }

    /// A file with chunks of some size, and its changes.
    struct Side {
        places: Vec<Place>,
        changes: Changes,
        moments: Vec<Arc<Overlay>>,
        /// Sets do not know the numbers of their chunks.
        is_without_numbers: bool,
    }

    impl Side {
        fn new(text: &str, kind: FileKind, chunk_bytes: u64, knows: bool) -> Self {
            let sizes = Sizes {
                chunk_bytes,
                read_bytes: 16,
            };
            let containers = Containers::with_sizes(sizes);
            let bytes = Arc::new(text.as_bytes().to_vec());
            let file: Arc<dyn Container> = match kind {
                FileKind::Json => containers.document(bytes, 0).expect("a document"),
                FileKind::Jsonl => Arc::new(Lines::with_chunks(bytes, 0, chunk_bytes, 16)),
            };
            file.index(&Cancel::new()).expect("an index");
            let root = Place {
                path: ContainerPath::File,
                container: Arc::clone(&file),
            };
            let mut places = vec![root];
            for record in records(&*file) {
                for steps in [vec![], vec![PathStep::Key("l".to_owned())]] {
                    let path = ContainerPath::Inside {
                        record: record.start,
                        steps,
                    };
                    if let Ok(container) = containers.open(&*file, &path, &Cancel::new()) {
                        container.index(&Cancel::new()).expect("an index");
                        places.push(Place { path, container });
                    }
                }
            }
            Self {
                changes: Changes::new(file, kind),
                places,
                moments: Vec::new(),
                is_without_numbers: !knows,
            }
        }

        fn set(&self, at: usize, starts: &[u64]) -> Frozen {
            let container = &self.places[at].container;
            let all = records(&**container);
            let chunks = (0..container.chunks().known).map(|index| {
                let mut chunk = container.chunk(index).expect("a chunk");
                let here = all.iter().filter(|one| chunk.span.contains(one.start));
                let here: Vec<u64> = here.map(|one| one.start).collect();
                let chosen = (0..).zip(&here).filter(|(_, start)| starts.contains(start));
                let chosen = chosen.map(|(position, _)| position).collect();
                if self.is_without_numbers {
                    chunk.first = None;
                }
                (chunk, here.len() as u32, chosen)
            });
            Frozen::from_positions(chunks.collect(), Vec::new())
        }

        fn step(&mut self, step: Step) -> Result<Applied, Refused> {
            let prepared = self.changes.prepare(step, &Cancel::new())?;
            Ok(self.changes.apply(prepared))
        }

        fn saved(&self, threads: usize) -> String {
            let bytes = self.places[0].container.bytes();
            let threads = NonZeroUsize::new(threads).expect("some");
            let mut edits = self.changes.overlay().edits(threads);
            let (mut new, mut at) = (Vec::new(), 0);
            while let Some(edit) = edits.next(&Cancel::new()).expect("a file") {
                let span = edit.splice.span;
                assert!(at <= span.start, "{at} and {span:?}");
                new.extend(bytes.read_span(Span::new(at, span.start)).expect("a file"));
                new.extend_from_slice(&edit.splice.text);
                at = span.end;
            }
            new.extend(
                bytes
                    .read_span(Span::new(at, bytes.size()))
                    .expect("a file"),
            );
            String::from_utf8(new).expect("it is UTF-8")
        }

        /// Each record as it looks, and the starts of those that are marked and that differ.
        fn looks(&self, at: usize) -> Looks {
            let place = &self.places[at];
            let overlay = self.changes.overlay();
            let laid = overlay.over(place);
            let cancel = Cancel::new();
            let all = records(&*place.container);
            let now = all.iter().map(|record| {
                let now = laid.now(record, Look::Whole, &cancel).expect("a record");
                now.map(|now| {
                    let whole = Span::new(0, now.text.size());
                    let text = now.text.read_span(whole).expect("a text");
                    (now.mark, String::from_utf8(text).expect("UTF-8"), now.key)
                })
            });
            let now: Vec<_> = now.collect();
            let starts = |of: &dyn Fn(&Chunk) -> Vec<u64>| {
                let mut starts = Vec::new();
                for index in 0..place.container.chunks().known {
                    let chunk = place.container.chunk(index).expect("a chunk");
                    let words = of(&chunk);
                    let here = all.iter().filter(|one| chunk.span.contains(one.start));
                    for (position, record) in here.enumerate() {
                        let word = words.get(position / 64).copied().unwrap_or(0);
                        if word >> (position % 64) & 1 == 1 {
                            starts.push(record.start);
                        }
                    }
                }
                starts
            };
            let marks = |chunk: &Chunk| laid.marks(chunk, &cancel).expect("marks");
            let touched =
                starts(&|chunk| marks(chunk).map_or(Vec::new(), |marks| marks.touched.clone()));
            let deleted =
                starts(&|chunk| marks(chunk).map_or(Vec::new(), |marks| marks.deleted.clone()));
            let with = |is_it: &dyn Fn(&Mark) -> bool| -> Vec<u64> {
                let both = all.iter().zip(&now);
                let both = both.filter(|(_, now)| now.as_ref().is_some_and(|now| is_it(&now.0)));
                both.map(|(record, _)| record.start).collect()
            };
            assert_eq!(touched, with(&|_| true));
            assert_eq!(deleted, with(&|mark| *mark == Mark::Deleted));
            assert_eq!(laid.deleted(), deleted.len() as u64);
            let old = self.moments.first().expect("the first moment");
            let differs = overlay.differs_from(old, place);
            let named = starts(&|chunk| {
                let bits = differs.in_chunk(chunk, &cancel).expect("bits");
                bits.map_or(Vec::new(), |bits| bits.to_vec())
            });
            assert!(touched.iter().all(|start| named.contains(start)));
            let way = overlay.path_after(&place.path, Some(5), &cancel);
            (now, named, way.expect("a way"))
        }
    }

    type Looks = (
        Vec<Option<(Mark, String, Option<String>)>>,
        Vec<u64>,
        Option<ContainerPath>,
    );

    fn records(container: &dyn Container) -> Vec<Record> {
        let mut all: Vec<Record> = Vec::new();
        loop {
            let query = Query {
                from: all
                    .last()
                    .map_or(At::Offset(0), |last| At::Record(last.start)),
                direction: Direction::Forward,
                count: 100,
                inclusive: all.is_empty(),
            };
            let found = container.records(&query, &Cancel::new()).expect("records");
            if found.records.is_empty() {
                return all;
            }
            all.extend(found.records);
        }
    }

    fn random_action(chance: &mut u64) -> Action {
        let key = |name: &str| FieldStep::Key(name.to_owned());
        let paths = [
            vec![key("a")],
            vec![key("l"), FieldStep::Each],
            vec![key("l"), FieldStep::Position(0)],
            vec![FieldStep::Each, key("a")],
            vec![],
        ];
        let path = FieldPath(paths[numbers(chance, paths.len())].clone());
        match numbers(chance, 6) {
            0 | 1 => Action::Delete,
            2 => Action::Remove { path },
            3 => Action::Rename {
                path,
                to: ["l", "z"][numbers(chance, 2)].to_owned(),
            },
            _ => Action::Set {
                path,
                text: ["7", "[1,2]", "{\"a\":[]}"][numbers(chance, 3)].to_owned(),
            },
        }
    }

    /// The chunks of a file lie anywhere in it: records go over their borders, and so do runs
    /// of deleted ones and what lies in a record. All is as with one chunk, whether a set
    /// knows the numbers of its records or not.
    #[test]
    fn changes_do_not_depend_on_the_chunks() {
        let mut chance = 9;
        let mut long_runs = 0;
        for case in 0..1_000 {
            let is_document = case % 2 == 0;
            let mut items = Vec::new();
            for at in 0..1 + numbers(&mut chance, 14) {
                let inside = (0..numbers(&mut chance, 7)).map(|at| at.to_string());
                let inside = inside.collect::<Vec<_>>().join(", ");
                items.push(match numbers(&mut chance, 4) {
                    0 => format!("[{inside}]"),
                    1 => format!("{at}"),
                    _ => format!("{{\"a\":{at},\"l\":[{inside}]}}"),
                });
            }
            let (kind, text) = if is_document {
                (FileKind::Json, format!("[{}]", items.join(" ,\n ")))
            } else {
                (FileKind::Jsonl, items.join("\n") + ["", "\n"][case % 3 % 2])
            };
            let size = 1 + numbers(&mut chance, 60) as u64;
            let mut sides = [
                Side::new(&text, kind, 1 << 20, true),
                Side::new(&text, kind, size, case % 5 > 0),
            ];
            for side in &mut sides {
                side.moments.push(side.changes.overlay());
            }
            for _ in 0..1 + numbers(&mut chance, 8) {
                let at = numbers(&mut chance, sides[0].places.len());
                let all = records(&*sides[0].places[at].container);
                let share = 1 + numbers(&mut chance, 5);
                let chosen: Vec<u64> = all
                    .iter()
                    .map(|record| record.start)
                    .filter(|_| numbers(&mut chance, 5) < share)
                    .collect();
                let kind = numbers(&mut chance, 7);
                let action = random_action(&mut chance);
                long_runs += usize::from(action == Action::Delete && chosen.len() > 5);
                let count = sides[0].changes.count();
                let seqs: Vec<u64> = sides[0].changes.list().map(|entry| entry.seq).collect();
                let reverted = seqs.get(numbers(&mut chance, count.max(1))).copied();
                let results = sides.each_mut().map(|side| {
                    let place = side.places[at].clone();
                    let one = |change| Step::Add {
                        at: place.clone(),
                        record: chosen
                            .first()
                            .map(|start| crate::record::RecordId::File(*start)),
                        change,
                    };
                    let text = "[8,9]".to_owned();
                    let step = match (kind, reverted) {
                        (0, Some(seq)) => Step::Revert(seq),
                        (1, _) => one(NewChange::Insert { text }),
                        (2, _) => one(NewChange::Delete),
                        (3, _) => one(NewChange::Replace { text }),
                        _ => Step::Bulk {
                            at: place.clone(),
                            set: side.set(at, &chosen),
                            action: action.clone(),
                            label: "".into(),
                        },
                    };
                    side.step(step)
                        .map(|applied| (applied.seq, applied.is_changed))
                        .ok()
                });
                assert_eq!(results[0], results[1], "case {case}");
                let threads = 1 + numbers(&mut chance, 4);
                assert_eq!(sides[0].saved(1), sides[1].saved(threads), "case {case}");
                for at in 0..sides[0].places.len() {
                    let (one, other) = (sides[0].looks(at), sides[1].looks(at));
                    assert_eq!(one.0, other.0, "case {case}, place {at}");
                    assert_eq!(one.1, other.1, "case {case}, place {at}");
                    assert_eq!(one.2, other.2, "case {case}, place {at}");
                }
            }
        }
        assert!(long_runs > 50, "{long_runs}");
    }

    /// A thread that ends in the middle of its work tells it, and nobody waits for it.
    #[test]
    fn a_thread_that_fails_ends_the_edits() {
        struct Failing(Vec<u8>);
        impl ReadAt for Failing {
            fn size(&self) -> u64 {
                self.0.len() as u64
            }

            fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
                let is_worker = thread::current().name() == Some("edits");
                assert!(!is_worker, "this thread is to fail");
                self.0.read_at(offset, buffer)
            }
        }
        let bytes = Arc::new(Failing(b"{\"a\":1}\n".repeat(50)));
        let lines = Lines::with_chunks(bytes, 0, 40, 16);
        lines.index(&Cancel::new()).expect("an index");
        let file: Arc<dyn Container> = Arc::new(lines);
        let mut side = Side {
            places: vec![Place {
                path: ContainerPath::File,
                container: Arc::clone(&file),
            }],
            changes: Changes::new(Arc::clone(&file), FileKind::Jsonl),
            moments: Vec::new(),
            is_without_numbers: false,
        };
        let starts: Vec<u64> = records(&*file).iter().map(|one| one.start).collect();
        let step = Step::Bulk {
            at: side.places[0].clone(),
            set: side.set(0, &starts),
            action: Action::Set {
                path: FieldPath::default(),
                text: "1".to_owned(),
            },
            label: "".into(),
        };
        side.step(step).expect("it can be made");
        let mut edits = side
            .changes
            .overlay()
            .edits(NonZeroUsize::new(2).expect("some"));
        // If nobody told it, this would wait for ever. So somebody stops it.
        let (cancel, (end, ended)) = (Cancel::new(), std::sync::mpsc::channel::<()>());
        let signal = cancel.clone();
        let watch = thread::spawn(move || {
            let _ = ended.recv_timeout(std::time::Duration::from_secs(20));
            signal.cancel();
        });
        let next = edits.next(&cancel);
        drop(end);
        watch.join().expect("it only waits");
        assert!(matches!(next, Err(Error::Fault)));
    }

    /// Threads that only wait for the writer do not keep the memory of long records.
    #[test]
    fn threads_that_wait_are_not_awake() {
        let text = "{\"a\":1}\n".repeat(200);
        let mut side = Side::new(&text, FileKind::Jsonl, 40, true);
        let starts = records(&*side.places[0].container);
        let starts: Vec<u64> = starts.iter().map(|one| one.start).collect();
        let step = Step::Bulk {
            at: side.places[0].clone(),
            set: side.set(0, &starts),
            action: Action::Set {
                path: FieldPath::default(),
                text: "1".to_owned(),
            },
            label: "".into(),
        };
        side.step(step).expect("it can be made");
        let overlay = side.changes.overlay();
        let work = Work {
            state: overlay.state.clone(),
            file: Arc::clone(&overlay.file),
            kind: overlay.kind,
        };
        let mut all = All::new(work, NonZeroUsize::new(2).expect("some"));
        let first = all.next(&Cancel::new()).expect("the file can be read");
        assert!(first.is_some());
        let shared = Arc::clone(&all.ahead.as_ref().expect("it has begun").shared);
        // They have worked ahead as far as they may, and there is more to do.
        let started = std::time::Instant::now();
        let is_waiting = || {
            let queue = shared.queue();
            queue.next == queue.current + shared.most_ahead && shared.long.awake() == 0
        };
        // Each looks again from time to time, so this is not so at every moment.
        let mut have_waited = false;
        while !have_waited && started.elapsed() < Duration::from_secs(20) {
            thread::yield_now();
            have_waited = is_waiting();
        }
        assert!(have_waited);
        assert!(shared.queue().next < shared.tasks.len());
        let mut count = 1;
        while all.next(&Cancel::new()).expect("it goes on").is_some() {
            count += 1;
        }
        assert_eq!(count, 200);
    }
}
