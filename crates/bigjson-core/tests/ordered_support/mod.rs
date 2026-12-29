//! Containers with small chunks, makers and gates, for the tests of the ordered export.

#[allow(dead_code, reason = "not every test has changes")]
pub mod rows;

use std::collections::BTreeSet;
use std::fs;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread;
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{
    Chunk, Chunks, Container, Direction, End, Extent, Found, Place, Progress, Query, Record,
    SyntaxError, Walk, Walked,
};
use bigjson_core::doc::Containers;
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::ContainerKind;
use bigjson_core::limits::{TESTED_ALONE_ABOVE_BYTES, TESTED_RECORD_MAX_BYTES};
use bigjson_core::pass::{Answered, Candidate, RecordTest, Verdict};
use bigjson_core::record::RecordNumber;
use bigjson_core::save::{Made, Maker};
use bigjson_core::scan::validate;
use bigjson_core::source::ReadAt;
use bigjson_core::span::Span;
use bigjson_core::table::Frame;
use tempfile::TempDir;

use crate::pass_support::PATIENCE;

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Something that a test waits for.
#[derive(Default)]
pub struct Signal {
    count: Mutex<u64>,
    changed: Condvar,
}

impl Signal {
    pub fn add(&self) {
        *lock(&self.count) += 1;
        self.changed.notify_all();
    }

    pub fn count(&self) -> u64 {
        *lock(&self.count)
    }

    /// Waits until it was given so often.
    #[track_caller]
    pub fn wait_for(&self, count: u64, what: &str) {
        let given = lock(&self.count);
        let waited = self
            .changed
            .wait_timeout_while(given, PATIENCE, |given| *given < count);
        let (given, waited) = waited.unwrap_or_else(PoisonError::into_inner);
        drop(given);
        assert!(!waited.timed_out(), "waited too long for: {what}");
    }
}

/// Runs an export, and stops it when it does not end.
#[track_caller]
pub fn within_patience<T>(cancel: &Cancel, export: impl FnOnce() -> T) -> T {
    let (ended, wait) = mpsc::channel::<()>();
    let (result, is_late) = thread::scope(|scope| {
        let watch = scope.spawn(move || {
            let is_late = wait.recv_timeout(PATIENCE) == Err(mpsc::RecvTimeoutError::Timeout);
            if is_late {
                cancel.cancel();
            }
            is_late
        });
        // Dropped also when the export panics.
        let ended = ended;
        let result = export();
        drop(ended);
        (result, watch.join().expect("the watch does not panic"))
    });
    assert!(!is_late, "the export does not end");
    result
}

pub fn lines(bytes: impl Into<Vec<u8>>) -> Arc<dyn Container> {
    let lines = Lines::new(Arc::new(bytes.into()), 0, None);
    lines.index(&Cancel::new()).expect("it reads");
    Arc::new(lines)
}

pub fn document(text: impl Into<Vec<u8>>) -> Arc<dyn Container> {
    let root = Containers::new()
        .document(Arc::new(text.into()), 0)
        .expect("it opens");
    root.index(&Cancel::new()).expect("it reads");
    root
}

/// All records of a container.
pub fn all(container: &dyn Container) -> Vec<Record> {
    let mut records: Vec<Record> = Vec::new();
    loop {
        let last = records.last().map(|record| record.start);
        let query = Query {
            from: last.map_or(Place::Offset(0), Place::Record),
            direction: Direction::Forward,
            count: 1_000,
            inclusive: last.is_none(),
        };
        let found = container.records(&query, &Cancel::new()).expect("it reads");
        records.extend(found.records);
        match found.end {
            End::More => {}
            End::End => return records,
            End::Pending => panic!("the index is complete"),
        }
    }
}

/// The records of a container that is indexed, cut into chunks of a few records.
pub struct Cut {
    inner: Arc<dyn Container>,
    /// What is read in place of the bytes of the container.
    pub bytes: Arc<dyn ReadAt>,
    records: Vec<(Record, Option<String>)>,
    cuts: Vec<(Range<usize>, Span)>,
    /// The chunks that can be asked for.
    known: AtomicU64,
    /// The chunks whose first number is known.
    numbered: AtomicU64,
    /// Given each time a walk holds the lock of the large records.
    pub alone: Signal,
    /// Neighbours are found without exact numbers.
    pub is_vague: AtomicBool,
    /// The file was changed in place: a record from which somebody goes on is not there.
    pub is_other: AtomicBool,
    /// The chunks that were walked, and those of which records were picked.
    pub walked: Mutex<Vec<u64>>,
    pub picked: Mutex<Vec<u64>>,
}

impl Cut {
    pub fn new(inner: Arc<dyn Container>, records_in_a_chunk: usize) -> Self {
        let bytes = inner.bytes();
        let with_name = |record: Record| {
            let name = record.key.map(|key| {
                let name = bytes.read_span(key).expect("it reads");
                serde_json::from_slice(&name).expect("a name")
            });
            (record, name)
        };
        let records: Vec<_> = all(&*inner).into_iter().map(with_name).collect();
        let extent = inner.extent().span;
        let ranges = (0..records.len()).step_by(records_in_a_chunk);
        let cuts = ranges.map(|first| {
            let last = records.len().min(first + records_in_a_chunk);
            let start = if first == 0 {
                extent.start
            } else {
                records[first].0.start
            };
            let end = records.get(last).map_or(extent.end, |next| next.0.start);
            (first..last, Span::new(start, end))
        });
        let cuts: Vec<_> = cuts.collect();
        Self {
            known: AtomicU64::new(cuts.len() as u64),
            numbered: AtomicU64::new(cuts.len() as u64),
            alone: Signal::default(),
            is_vague: AtomicBool::default(),
            is_other: AtomicBool::default(),
            walked: Mutex::default(),
            picked: Mutex::default(),
            inner,
            bytes,
            records,
            cuts,
        }
    }

    pub fn reads(mut self, bytes: impl ReadAt + 'static) -> Self {
        self.bytes = Arc::new(bytes);
        self
    }

    /// Only so many chunks are known, and only so many have a first number.
    pub fn knows(self, chunks: u64, numbers: u64) -> Self {
        self.set_known(chunks);
        self.set_numbered(numbers);
        self
    }

    pub fn set_known(&self, chunks: u64) {
        self.known.store(chunks, Ordering::SeqCst);
    }

    pub fn set_numbered(&self, chunks: u64) {
        self.numbered.store(chunks, Ordering::SeqCst);
    }

    pub fn count(&self) -> u64 {
        self.cuts.len() as u64
    }

    fn number(&self, chunk: &Chunk, position: usize) -> RecordNumber {
        match chunk.first {
            Some(first) => RecordNumber::Exact(first + position as u64),
            None => RecordNumber::Estimate(1),
        }
    }
}

impl Container for Cut {
    fn kind(&self) -> ContainerKind {
        self.inner.kind()
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        Arc::clone(&self.bytes)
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

    fn focus(&self, _offset: u64) {}

    fn index(&self, _cancel: &Cancel) -> Result<(), Error> {
        Ok(())
    }

    fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error> {
        if let (Place::Record(start), true) = (query.from, self.is_other.load(Ordering::SeqCst)) {
            let place = start.to_string();
            return Err(Error::BadId { place });
        }
        let mut found = self.inner.records(query, cancel)?;
        if self.is_vague.load(Ordering::SeqCst) {
            for record in &mut found.records {
                record.number = RecordNumber::Estimate(1);
            }
        }
        Ok(found)
    }

    fn chunks(&self) -> Chunks {
        let known = self.known.load(Ordering::SeqCst);
        Chunks {
            known,
            complete: known == self.count(),
        }
    }

    fn chunk(&self, index: u64) -> Option<Chunk> {
        if index >= self.known.load(Ordering::SeqCst) {
            return None;
        }
        let (records, span) = self.cuts.get(index as usize)?;
        let has_number = index < self.numbered.load(Ordering::SeqCst);
        Some(Chunk {
            index,
            span: *span,
            first: has_number.then_some(records.start as u64 + 1),
        })
    }

    fn chunk_at(&self, offset: u64) -> Option<u64> {
        let chunk = self.cuts.partition_point(|(_, span)| span.end <= offset);
        let chunk = chunk.min(self.cuts.len().checked_sub(1)?) as u64;
        (chunk < self.known.load(Ordering::SeqCst)).then_some(chunk)
    }

    fn walk(
        &self,
        chunk: &Chunk,
        how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        lock(&self.walked).push(chunk.index);
        let records = &self.records[self.cuts[chunk.index as usize].0.clone()];
        for (position, (record, name)) in records.iter().enumerate() {
            let mut record = *record;
            record.number = self.number(chunk, position);
            let span = record.text().expect("it has an end");
            let _alone =
                if (TESTED_ALONE_ABOVE_BYTES + 1..=TESTED_RECORD_MAX_BYTES).contains(&span.len()) {
                    let alone = hold(&how)?;
                    self.alone.add();
                    Some(alone)
                } else {
                    None
                };
            if how.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let is_read = span.len() <= TESTED_RECORD_MAX_BYTES;
            let text = is_read.then(|| self.bytes.read_span(span)).transpose()?;
            each(Walked {
                record,
                position: position as u32,
                key: name.as_deref().map(Into::into),
                text: text.as_deref(),
            })?;
        }
        Ok(records.len() as u32)
    }

    fn pick(
        &self,
        chunk: &Chunk,
        positions: &[u32],
        _cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        lock(&self.picked).push(chunk.index);
        let records = &self.records[self.cuts[chunk.index as usize].0.clone()];
        let picked = positions.iter().map(|&position| {
            let mut record = records.get(position as usize).ok_or(Error::Changed)?.0;
            record.number = self.number(chunk, position as usize);
            Ok(record)
        });
        picked.collect()
    }
}

fn hold<'a>(how: &Walk<'a>) -> Result<MutexGuard<'a, ()>, Error> {
    loop {
        match how.alone.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(TryLockError::Poisoned(guard)) => return Ok(guard.into_inner()),
            Err(TryLockError::WouldBlock) if how.cancel.is_cancelled() => {
                return Err(Error::Cancelled);
            }
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(1)),
        }
    }
}

/// A maker made of a function.
pub struct Make<F> {
    pub make: F,
    pub needs_number: bool,
}

pub fn make<F>(make: F) -> Make<F>
where
    F: Fn(&Candidate<'_>, &mut Vec<u8>, &Cancel) -> Result<Made, Error> + Send + Sync,
{
    Make {
        make,
        needs_number: false,
    }
}

impl<F> Maker for Make<F>
where
    F: Fn(&Candidate<'_>, &mut Vec<u8>, &Cancel) -> Result<Made, Error> + Send + Sync,
{
    fn needs_number(&self) -> bool {
        self.needs_number
    }

    fn make(
        &self,
        record: &Candidate<'_>,
        out: &mut Vec<u8>,
        cancel: &Cancel,
    ) -> Result<Made, Error> {
        (self.make)(record, out, cancel)
    }
}

/// Writes each record on a line.
pub fn copy(record: &Candidate<'_>, out: &mut Vec<u8>) -> Made {
    let Some(text) = record.text else {
        return Made::Failed;
    };
    out.extend(text);
    out.push(b'\n');
    Made::Outputs(1)
}

pub fn of_lines() -> Frame {
    Frame {
        head: Vec::new(),
        lead: b"",
        tail: b"",
        empty: Vec::new(),
    }
}

pub fn of_json() -> Frame {
    Frame {
        head: b"[\n".to_vec(),
        lead: b",\n",
        tail: b"\n]\n",
        empty: b"[]\n".to_vec(),
    }
}

/// `line_end` as in CSV or TSV.
pub fn of_table(line_end: &str) -> Frame {
    let head = format!("\u{feff}a{line_end}").into_bytes();
    Frame {
        empty: head.clone(),
        head,
        lead: b"",
        tail: b"",
    }
}

/// A test that does some chunks as a whole, and leaves some records of them open.
pub struct Whole {
    pub test: Arc<dyn RecordTest>,
    pub seed: u64,
}

impl RecordTest for Whole {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.test.test(record, cancel)
    }

    fn cannot_match(&self, text: &[u8]) -> bool {
        self.test.cannot_match(text)
    }

    fn needs_number(&self) -> bool {
        self.test.needs_number()
    }

    fn whole_chunk(
        &self,
        container: &dyn Container,
        chunk: &Chunk,
        how: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        if mixed(self.seed, chunk.index).is_multiple_of(4) {
            return Ok(None);
        }
        let mut answered = Answered::default();
        let [mut matches, mut open, mut valid] = [(); 3].map(|()| BTreeSet::new());
        let records = container.walk(chunk, how, &mut |walked| {
            answered.starts.push(walked.record.start);
            let candidate = Candidate {
                text: walked.text,
                bytes: walked.record.text().map_or(0, Span::len),
                number: walked.record.number.exact(),
                key: walked.key.as_deref(),
            };
            if mixed(!self.seed, walked.record.start).is_multiple_of(3) {
                open.insert(walked.position);
            } else if self.test.test(&candidate, how.cancel)?.truth.is_true() {
                matches.insert(walked.position);
            }
            if walked.text.is_some_and(|text| validate(text).is_ok()) {
                valid.insert(walked.position);
            }
            Ok(())
        })?;
        let bits = |positions: &BTreeSet<u32>| {
            let mut words = vec![0_u64; records.div_ceil(64) as usize];
            for position in positions {
                words[*position as usize / 64] |= 1 << (position % 64);
            }
            words
        };
        answered.records = records;
        answered.matches = bits(&matches);
        answered.open = bits(&open);
        answered.valid = bits(&valid);
        Ok(Some(answered))
    }
}

/// A cheap random number.
pub fn mixed(seed: u64, index: u64) -> u64 {
    let mixed = (seed ^ index).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    mixed ^ (mixed >> 29)
}

/// The names in a folder.
pub fn names(folder: &TempDir) -> Vec<String> {
    let entries = fs::read_dir(folder.path()).expect("the folder");
    let names = entries.map(|entry| entry.expect("an entry").file_name());
    let mut names: Vec<_> = names
        .map(|name| name.into_string().expect("UTF-8"))
        .collect();
    names.sort();
    names
}
