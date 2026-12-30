//! Containers, tests and threads for the tests of the pass.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use super::{Answered, Candidate, Filtered, News, Notes, Passes, RecordTest, Verdict};
use crate::cancel::Cancel;
use crate::cond::{self, Condition, Content, Subject};
use crate::container::{
    Chunk, Chunks, Container, Extent, Found, Progress, Query, Record, SyntaxError, Walk, Walked,
};
use crate::error::Error;
use crate::jsonl::Lines;
use crate::kind::ContainerKind;
use crate::scan::validate;
use crate::source::{Identity, ReadAt};
use crate::span::Span;
use crate::truth::Truth;

/// How long a test waits for another thread before it fails.
pub(crate) const PATIENCE: Duration = Duration::from_secs(20);

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Waits until something is so.
#[track_caller]
pub(crate) fn wait_for(what: &str, mut is_so: impl FnMut() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < PATIENCE, "waited too long for: {what}");
        thread::sleep(Duration::from_millis(1));
    }
}

/// Lets a number of walks through.
pub(crate) struct Gate {
    left: Mutex<usize>,
    waiting: AtomicUsize,
    changed: Condvar,
}

impl Gate {
    pub(crate) fn open() -> Self {
        Self::with(usize::MAX)
    }

    pub(crate) fn shut() -> Self {
        Self::with(0)
    }

    pub(crate) fn with(left: usize) -> Self {
        Self {
            left: Mutex::new(left),
            waiting: AtomicUsize::new(0),
            changed: Condvar::new(),
        }
    }

    /// Nobody goes through any more.
    pub(crate) fn shut_again(&self) {
        *lock(&self.left) = 0;
    }

    /// How many threads stand before it.
    pub(crate) fn waiting(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }

    pub(crate) fn let_through(&self, count: usize) {
        let mut left = lock(&self.left);
        *left = left.saturating_add(count);
        self.changed.notify_all();
    }

    pub(crate) fn pass(&self) {
        let left = lock(&self.left);
        self.waiting.fetch_add(1, Ordering::SeqCst);
        let waited = self
            .changed
            .wait_timeout_while(left, PATIENCE, |left| *left == 0);
        let (mut left, waited) = waited.unwrap_or_else(PoisonError::into_inner);
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        assert!(!waited.timed_out(), "nobody opened the gate");
        if *left != usize::MAX {
            *left -= 1;
        }
    }
}

/// A container that writes down which chunks are walked, before each one goes
/// through the gate. The containers of a test can share the list.
pub(crate) struct Spy<C: ?Sized> {
    pub(crate) name: &'static str,
    pub(crate) walks: Arc<Mutex<Vec<(&'static str, u64)>>>,
    pub(crate) gate: Gate,
    /// How often it was asked for its chunks.
    pub(crate) asked: AtomicUsize,
    /// Called before a chunk is walked, and before records are picked.
    pub(crate) before: Box<dyn Fn() + Send + Sync>,
    pub(crate) inner: Arc<C>,
}

impl<C: Container + ?Sized + 'static> Spy<C> {
    pub(crate) fn new(name: &'static str, inner: Arc<C>, gate: Gate) -> Arc<Self> {
        Arc::new(Self::with(name, inner, gate))
    }

    pub(crate) fn with(name: &'static str, inner: Arc<C>, gate: Gate) -> Self {
        Self {
            name,
            walks: Arc::default(),
            gate,
            asked: AtomicUsize::new(0),
            before: Box::new(|| ()),
            inner,
        }
    }

    /// The chunks that were walked, in the order in which they began.
    pub(crate) fn walked(&self) -> Vec<u64> {
        let walks = lock(&self.walks);
        let own = walks.iter().filter(|(name, _)| *name == self.name);
        own.map(|&(_, index)| index).collect()
    }
}

impl<C: Container + ?Sized> Container for Spy<C> {
    fn kind(&self) -> ContainerKind {
        self.inner.kind()
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        self.inner.bytes()
    }

    fn extent(&self) -> Extent {
        self.inner.extent()
    }

    fn progress(&self) -> Progress {
        self.inner.progress()
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        self.inner.syntax_error()
    }

    fn focus(&self, offset: u64) {
        self.inner.focus(offset);
    }

    fn index(&self, cancel: &Cancel) -> Result<(), Error> {
        self.inner.index(cancel)
    }

    fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error> {
        self.inner.records(query, cancel)
    }

    fn chunks(&self) -> Chunks {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.inner.chunks()
    }

    fn chunk(&self, index: u64) -> Option<Chunk> {
        self.inner.chunk(index)
    }

    fn chunk_at(&self, offset: u64) -> Option<u64> {
        self.inner.chunk_at(offset)
    }

    fn walk(
        &self,
        chunk: &Chunk,
        how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        lock(&self.walks).push((self.name, chunk.index));
        self.gate.pass();
        (self.before)();
        self.inner.walk(chunk, how, each)
    }

    fn pick(
        &self,
        chunk: &Chunk,
        positions: &[u32],
        cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        (self.before)();
        self.inner.pick(chunk, positions, cancel)
    }
}

/// The bytes of a chunk of [`lines`]: 8 lines of 8 bytes.
pub(crate) const CHUNK: u64 = 64;

/// Lines in chunks of [`CHUNK`] bytes.
pub(crate) fn lines(bytes: impl Into<Vec<u8>>) -> Arc<Lines> {
    lines_of(Arc::new(bytes.into()))
}

pub(crate) fn lines_of(bytes: Arc<dyn ReadAt>) -> Arc<Lines> {
    Arc::new(Lines::with_chunks(bytes, 0, CHUNK, 50))
}

/// So many chunks of lines. A line is `a` or, where `matches` says so, `x`, and
/// its number from 0.
pub(crate) fn numbered(chunks: u64, matches: impl Fn(u64) -> bool) -> Vec<u8> {
    let line = |number| {
        let letter = if matches(number) { 'x' } else { 'a' };
        format!("{letter}{number:06}\n")
    };
    (0..8 * chunks).map(line).collect::<String>().into_bytes()
}

pub(crate) fn grow(lines: &Lines, bytes: impl Into<Vec<u8>>) {
    let bytes = bytes.into();
    let identity = Identity {
        size: bytes.size(),
        modified: SystemTime::UNIX_EPOCH,
        head: [0; 32],
        tail: [0; 32],
    };
    lines.grow(Arc::new(bytes), identity);
}

/// A test made of a function, which counts its calls.
pub(crate) struct Asks<F> {
    ask: F,
    pub(crate) calls: AtomicUsize,
    needs_number: bool,
}

impl<F: Fn(&Candidate<'_>, &Cancel) -> Result<Verdict, Error> + Send + Sync> Asks<F> {
    pub(crate) fn new(ask: F) -> Arc<Self> {
        Arc::new(Self {
            ask,
            calls: AtomicUsize::new(0),
            needs_number: false,
        })
    }

    pub(crate) fn with_number(ask: F) -> Arc<Self> {
        Arc::new(Self {
            ask,
            calls: AtomicUsize::new(0),
            needs_number: true,
        })
    }

    pub(crate) fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl<F: Fn(&Candidate<'_>, &Cancel) -> Result<Verdict, Error> + Send + Sync> RecordTest
    for Asks<F>
{
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        (self.ask)(record, cancel)
    }

    fn needs_number(&self) -> bool {
        self.needs_number
    }
}

/// Each record has so many kinds.
pub(crate) struct ManyKinds(pub(crate) u32);

impl RecordTest for ManyKinds {
    fn test(&self, _: &Candidate<'_>, _: &Cancel) -> Result<Verdict, Error> {
        verdict(false)
    }

    fn test_noting(
        &self,
        record: &Candidate<'_>,
        cancel: &Cancel,
        notes: &mut Notes,
    ) -> Result<Verdict, Error> {
        (0..self.0).rev().for_each(|kind| notes.add_kind(3 * kind));
        self.test(record, cancel)
    }

    fn needs_number(&self) -> bool {
        false
    }
}

pub(crate) fn verdict(truth: impl Into<Truth>) -> Result<Verdict, Error> {
    Ok(Verdict {
        truth: truth.into(),
        valid: Some(true),
    })
}

/// Finds the records that start with `x`.
pub(crate) fn starts_with_x() -> Arc<dyn RecordTest> {
    starts_with(b'x')
}

pub(crate) fn starts_with(letter: u8) -> Arc<dyn RecordTest> {
    Asks::new(move |record, _| {
        verdict(
            record
                .text
                .is_some_and(|text| text.first() == Some(&letter)),
        )
    })
}

/// A condition as a test, as the program makes one.
pub(crate) struct ByCondition(pub(crate) Condition);

impl ByCondition {
    pub(crate) fn of(text: &str) -> Arc<dyn RecordTest> {
        Arc::new(Self(cond::compile(text).expect("it compiles")))
    }

    pub(crate) fn subject<'a>(record: &Candidate<'a>) -> Subject<'a> {
        Subject {
            content: match record.text {
                Some(text) => Content::Text(text),
                None => Content::TooLarge {
                    bytes: record.bytes,
                },
            },
            number: record.number,
            key: record.key,
        }
    }
}

impl RecordTest for ByCondition {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        let tested = self.0.test_within(&Self::subject(record), cancel)?;
        Ok(Verdict {
            truth: tested.truth,
            valid: tested.valid,
        })
    }

    fn cannot_match(&self, text: &[u8]) -> bool {
        self.0.cannot_match(text)
    }

    fn needs_number(&self) -> bool {
        self.0.reads().meta.contains(&cond::MetaField::Line)
    }
}

/// A test that does chunks as a whole, and asks another one about single records.
pub(crate) struct ByChunk<F> {
    pub(crate) records: Arc<dyn RecordTest>,
    pub(crate) whole: F,
    pub(crate) is_kept: bool,
}

impl<F> ByChunk<F>
where
    F: Fn(&dyn Container, &Chunk, Walk<'_>) -> Result<Option<Answered>, Error> + Send + Sync,
{
    pub(crate) fn new(records: Arc<dyn RecordTest>, whole: F) -> Arc<Self> {
        Arc::new(Self {
            records,
            whole,
            is_kept: true,
        })
    }
}

impl<F> RecordTest for ByChunk<F>
where
    F: Fn(&dyn Container, &Chunk, Walk<'_>) -> Result<Option<Answered>, Error> + Send + Sync,
{
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.records.test(record, cancel)
    }

    fn cannot_match(&self, text: &[u8]) -> bool {
        self.records.cannot_match(text)
    }

    fn needs_number(&self) -> bool {
        self.records.needs_number()
    }

    fn whole_chunk(
        &self,
        container: &dyn Container,
        chunk: &Chunk,
        how: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        (self.whole)(container, chunk, how)
    }

    fn is_kept(&self) -> bool {
        self.is_kept
    }
}

pub(crate) fn set_bit(bits: &mut [u64], position: u32) {
    bits[position as usize / 64] |= 1 << (position % 64);
}

/// What an index would say about a chunk: that of a test on each record. Nothing is
/// said about the records that `is_open` picks, and about those that were not read.
pub(crate) fn answer(
    container: &dyn Container,
    chunk: &Chunk,
    how: Walk<'_>,
    test: &dyn RecordTest,
    is_open: &dyn Fn(u32) -> bool,
) -> Result<Answered, Error> {
    // Asked first, because the file can grow during the walk.
    let end = container.extent().span.end;
    let mut all: Vec<(u64, bool, bool, bool)> = Vec::new();
    let mut last_end = None;
    let records = container.walk(chunk, how, &mut |walked| {
        let candidate = Candidate {
            text: walked.text,
            bytes: walked.record.text().map_or(0, Span::len),
            number: walked.record.number.exact(),
            key: walked.key.as_deref(),
        };
        let is_match = test.test(&candidate, how.cancel)?.truth.is_true();
        let is_open = is_open(walked.position) || walked.text.is_none();
        let is_valid = walked.text.is_some_and(|text| validate(text).is_ok());
        last_end = walked.record.text_end;
        all.push((walked.record.start, is_match, is_open, is_valid));
        Ok(())
    })?;
    let words = records.div_ceil(64) as usize;
    let mut answered = Answered {
        records,
        matches: vec![0; words],
        open: vec![0; words],
        valid: vec![0; words],
        starts: all.iter().map(|record| record.0).collect(),
        is_open_ended: last_end >= Some(end),
    };
    for ((_, is_match, is_open, is_valid), position) in all.into_iter().zip(0..) {
        if is_open {
            set_bit(&mut answered.open, position);
        } else if is_match {
            set_bit(&mut answered.matches, position);
        }
        if is_valid {
            set_bit(&mut answered.valid, position);
        }
    }
    Ok(answered)
}

/// Threads in [`Passes::work`]. At the end they are stopped, also when a test
/// fails, and joined: one that does not end fails the test.
pub(crate) struct Workers {
    passes: Arc<Passes>,
    threads: Vec<JoinHandle<()>>,
}

pub(crate) fn workers(passes: &Arc<Passes>, count: usize) -> Workers {
    let threads = (0..count).map(|_| {
        let passes = Arc::clone(passes);
        let builder = thread::Builder::new().stack_size(cond::STACK_BYTES);
        builder.spawn(move || passes.work()).expect("it starts")
    });
    Workers {
        passes: Arc::clone(passes),
        threads: threads.collect(),
    }
}

impl Workers {
    /// How many of its threads have not ended.
    pub(crate) fn running(&self) -> usize {
        let threads = self.threads.iter();
        threads.filter(|thread| !thread.is_finished()).count()
    }

    /// Waits until all threads have ended.
    pub(crate) fn join(&mut self) {
        let started = Instant::now();
        while !self.threads.iter().all(JoinHandle::is_finished) {
            if started.elapsed() > PATIENCE {
                // A second panic would end the process.
                assert!(thread::panicking(), "a thread of the pass does not end");
                return;
            }
            thread::sleep(Duration::from_millis(1));
        }
        for thread in self.threads.drain(..) {
            let ended = thread.join();
            assert!(ended.is_ok() || thread::panicking(), "a thread panicked");
        }
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        self.passes.stop();
        self.join();
    }
}

/// Waits until so many threads, which are all there are and have nothing to do, sleep and no
/// earlier call wakes them any more. The number of those that sleep does not tell that: one
/// that was called counts until it has the lock.
#[track_caller]
pub(crate) fn settle(passes: &Passes, threads: usize) {
    wait_for("the threads to sleep", || {
        passes.state().sleeping == threads
    });
    let looks = {
        let state = passes.state();
        passes.work.notify_all();
        state.looks + threads as u64
    };
    wait_for("the threads to sleep again", || {
        let state = passes.state();
        state.looks >= looks && state.sleeping == threads
    });
}

pub(crate) fn no_news() -> News {
    Arc::new(|| ())
}

pub(crate) fn dynamic<C: Container + 'static>(container: &Arc<C>) -> Arc<dyn Container> {
    Arc::clone(container) as Arc<dyn Container>
}

/// Opens a pass at the start of a container, without changes.
pub(crate) fn open<C: Container + 'static>(
    passes: &Arc<Passes>,
    container: &Arc<C>,
    name: &str,
    test: Arc<dyn RecordTest>,
) -> Filtered {
    passes.open(&dynamic(container), name, test, 0, 0, no_news())
}

#[track_caller]
pub(crate) fn wait_until_done(filtered: &Filtered) -> super::Count {
    wait_for("the count", || {
        if let Some(error) = filtered.failure() {
            panic!("the pass has failed: {error}");
        }
        filtered.count().done
    });
    filtered.count()
}
