//! Which records a profile reads.

use std::collections::BTreeSet;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container;
use bigjson_core::doc::Containers;
use bigjson_core::error::{Error, ErrorCode};
use bigjson_core::jsonl::Lines;
use bigjson_core::limits::{
    MIB, SAMPLE_AFTER_INDEX_UNDER_BYTES, SAMPLE_MAX_RECORDS, SAMPLE_PLACE_MAX_BYTES, SAMPLE_PLACES,
    TESTED_RECORD_MAX_BYTES,
};
use bigjson_core::profile::{Profile, profile};
use bigjson_core::source::ReadAt;

/// A large file without the memory for it: `head`, then `unit` `count` times,
/// then `tail`. It notes what is read.
struct Repeated {
    head: Vec<u8>,
    unit: Vec<u8>,
    count: u64,
    tail: Vec<u8>,
    /// Offset and length of every read.
    reads: Mutex<Vec<(u64, u64)>>,
    /// A read that reaches past this offset waits while the gate is closed.
    gate_at: u64,
    closed: Mutex<bool>,
    opened: Condvar,
}

impl Repeated {
    fn new(head: &[u8], unit: Vec<u8>, count: u64, tail: &[u8]) -> Self {
        Self {
            head: head.to_vec(),
            unit,
            count,
            tail: tail.to_vec(),
            reads: Mutex::default(),
            gate_at: u64::MAX,
            closed: Mutex::new(false),
            opened: Condvar::new(),
        }
    }

    /// Lines of `length` bytes each, line end included. The padding is white
    /// space, which costs a test build the least to read.
    fn lines(length: u64, count: u64) -> Self {
        let mut unit = br#"{"a":1}"#.to_vec();
        unit.resize(usize::try_from(length).expect("small") - 1, b' ');
        unit.push(b'\n');
        Self::new(b"", unit, count, b"")
    }

    fn open_the_gate(&self) {
        *self.closed.lock().unwrap_or_else(PoisonError::into_inner) = false;
        self.opened.notify_all();
    }

    /// The offsets of the reads of exactly this length, in the order of the
    /// reads.
    fn reads_of(&self, length: u64) -> Vec<u64> {
        let reads = self.reads.lock().expect("no panic");
        let of_length = reads.iter().filter(|read| read.1 == length);
        of_length.map(|read| read.0).collect()
    }

    fn bytes_read(&self) -> u64 {
        self.reads
            .lock()
            .expect("no panic")
            .iter()
            .map(|read| read.1)
            .sum()
    }
}

impl ReadAt for Repeated {
    fn size(&self) -> u64 {
        (self.head.len() + self.tail.len()) as u64 + self.unit.len() as u64 * self.count
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let length = (buffer.len() as u64).min(self.size().saturating_sub(offset));
        if offset + length > self.gate_at {
            let closed = self.closed.lock().unwrap_or_else(PoisonError::into_inner);
            let (_open, waited) = self
                .opened
                .wait_timeout_while(closed, Duration::from_secs(60), |closed| *closed)
                .unwrap_or_else(PoisonError::into_inner);
            if waited.timed_out() {
                return Err(Error::Changed);
            }
        }
        self.reads.lock().expect("no panic").push((offset, length));
        let length = usize::try_from(length).expect("it fits");
        let tail_at = self.size() - self.tail.len() as u64;
        let mut filled = 0;
        while filled < length {
            let at = offset + filled as u64;
            let rest: &[u8] = if at < self.head.len() as u64 {
                &self.head[usize::try_from(at).expect("small")..]
            } else if at < tail_at {
                let inside = (at - self.head.len() as u64) % self.unit.len() as u64;
                &self.unit[usize::try_from(inside).expect("small")..]
            } else {
                &self.tail[usize::try_from(at - tail_at).expect("small")..]
            };
            let take = rest.len().min(length - filled);
            buffer[filled..filled + take].copy_from_slice(&rest[..take]);
            filled += take;
        }
        Ok(length)
    }
}

fn take(container: &dyn Container) -> Profile {
    profile(container, &Cancel::new()).expect("it reads")
}

fn lines(source: &Arc<Repeated>) -> Lines {
    Lines::new(Arc::clone(source) as Arc<dyn ReadAt>, 0, None)
}

#[test]
fn a_small_container_is_read_whole() {
    let source = Arc::new(Repeated::lines(100, SAMPLE_MAX_RECORDS));
    let file = lines(&source);
    let profile = take(&file);
    assert_eq!(profile.sampled, SAMPLE_MAX_RECORDS);
    assert!(profile.whole && !profile.provisional);
    assert!(file.progress().done);
}

#[test]
fn one_record_more_is_sampled() {
    let source = Arc::new(Repeated::lines(100, SAMPLE_MAX_RECORDS + 1));
    let profile = take(&lines(&source));
    assert!(profile.sampled <= SAMPLE_MAX_RECORDS, "{}", profile.sampled);
    assert!(profile.sampled > SAMPLE_MAX_RECORDS / 2);
    assert!(!profile.whole && !profile.provisional);
}

#[test]
fn a_large_file_needs_no_index() {
    let source = Arc::new(Repeated::lines(1024, 70_000));
    assert!(source.size() > SAMPLE_AFTER_INDEX_UNDER_BYTES);
    let file = lines(&source);
    let profile = take(&file);
    assert!(!profile.provisional && !profile.whole);
    assert!(profile.sampled > 0 && profile.sampled <= SAMPLE_MAX_RECORDS);
    assert_eq!(file.progress().bytes, 0);
}

/// Stops the thread that indexes, also when the test fails.
struct Release<'a>(&'a Repeated, &'a Cancel);

impl Drop for Release<'_> {
    fn drop(&mut self) {
        self.1.cancel();
        self.0.open_the_gate();
    }
}

#[test]
fn a_document_that_is_not_indexed_is_provisional() {
    let unit = br#"{"a":1},"#.to_vec();
    let mut source = Repeated::new(b"[", unit, 9_000_000, br#"{"a":1}]"#);
    source.gate_at = 16 * MIB;
    source.closed = Mutex::new(true);
    let source = Arc::new(source);
    assert!(source.size() > SAMPLE_AFTER_INDEX_UNDER_BYTES);
    let root = Containers::new()
        .document(Arc::clone(&source) as Arc<dyn ReadAt>, 0)
        .expect("it opens");

    let cancel = Cancel::new();
    std::thread::scope(|scope| {
        let _release = Release(&source, &cancel);
        scope.spawn(|| root.index(&cancel));
        let until = Instant::now() + Duration::from_secs(60);
        while root.progress().records < 2 * SAMPLE_MAX_RECORDS {
            assert!(Instant::now() < until, "the index does not move");
            std::thread::sleep(Duration::from_millis(5));
        }
        let profile = take(&*root);
        assert!(profile.provisional && !profile.whole);
        assert_eq!(profile.sampled, SAMPLE_MAX_RECORDS);
        assert!(!root.progress().done);
    });
    // Each record that was read has 7 bytes and stands at the start.
    let read = source.reads_of(7);
    assert_eq!(read.len() as u64, SAMPLE_MAX_RECORDS);
    assert_eq!(read.iter().max(), Some(&(1 + 8 * (SAMPLE_MAX_RECORDS - 1))));
}

/// The records that were read whole, checked against the places of an even
/// sample: how many the fullest place has.
fn fullest_place(source: &Repeated, file: &Lines, line: u64, profile: &Profile) -> usize {
    let read = source.reads_of(line - 1);
    assert_eq!(read.len() as u64, profile.sampled);
    let distinct: BTreeSet<u64> = read.iter().copied().collect();
    assert_eq!(distinct.len(), read.len(), "a record was counted twice");
    let extent = file.extent();
    let at = |place: u64| extent.at(place as f64 / SAMPLE_PLACES as f64);
    let mut fullest = 0;
    for place in 0..SAMPLE_PLACES {
        let inside: Vec<_> = distinct.range(at(place)..at(place + 1)).collect();
        if let (Some(&&first), Some(&&last)) = (inside.first(), inside.last()) {
            assert!(last - first < SAMPLE_PLACE_MAX_BYTES, "place {place}");
        }
        fullest = fullest.max(inside.len());
    }
    fullest
}

#[test]
fn places_do_not_overlap() {
    let line = 100 * 1024;
    let source = Arc::new(Repeated::lines(line, 1_000));
    let file = lines(&source);
    let profile = take(&file);
    assert!(profile.sampled > 500);
    fullest_place(&source, &file, line, &profile);
}

#[test]
fn a_place_ends_after_a_mebibyte() {
    let line = 100 * 1024;
    let source = Arc::new(Repeated::lines(line, 3_000));
    let file = lines(&source);
    let profile = take(&file);
    // Places are 1.5 MiB wide. Eleven lines start below 1 MiB.
    assert_eq!(fullest_place(&source, &file, line, &profile), 11);
}

#[test]
fn a_long_line_is_looked_for_once() {
    let source = Arc::new(Repeated::lines(30 * MIB, 3));
    let profile = take(&lines(&source));
    assert_eq!(profile.sampled, 3);
    assert!(source.bytes_read() < 5 * source.size());
}

#[test]
fn a_broken_document_is_not_provisional() {
    let unit = vec![b' '; 1024];
    let source = Arc::new(Repeated::new(br#"[{"a":1}, x"#, unit, 70_000, b"]"));
    assert!(source.size() > SAMPLE_AFTER_INDEX_UNDER_BYTES);
    let root = Containers::new()
        .document(source as Arc<dyn ReadAt>, 0)
        .expect("it opens");
    root.index(&Cancel::new()).expect("it reads");
    let profile = take(&*root);
    assert_eq!(profile.sampled, 1);
    assert!(!profile.provisional);
}

#[test]
fn the_sample_can_be_cancelled() {
    let file = Lines::new(Arc::new(b"{\"a\":1}\n".to_vec()), 0, None);
    let cancel = Cancel::new();
    cancel.cancel();
    let error = profile(&file, &cancel).expect_err("it stops");
    assert_eq!(error.code(), ErrorCode::Cancelled);
}

#[test]
fn a_member_too_large_to_test_has_its_children() {
    let source = Arc::new(Repeated::new(
        br#"{"big":["#,
        b"1,".to_vec(),
        34_000_000,
        b"1]}",
    ));
    assert!(source.size() > TESTED_RECORD_MAX_BYTES);
    let root = Containers::new()
        .document(source as Arc<dyn ReadAt>, 0)
        .expect("it opens");
    root.index(&Cancel::new()).expect("it reads");
    let profile = take(&*root);
    assert_eq!(profile.sampled, 1);
    let members = profile.members.expect("an object");
    assert_eq!(members[0].children, Some(34_000_001));
}

/// One line whose only field nests arrays 4 million deep: 8 MiB.
fn deep_line() -> Vec<u8> {
    let levels = usize::try_from(4 * MIB).expect("small");
    let mut line = br#"{"d":"#.to_vec();
    line.resize(line.len() + levels, b'[');
    line.resize(line.len() + levels, b']');
    line.extend_from_slice(b"}\n");
    line
}

#[test]
fn a_deep_record_is_walked_once() {
    let file = Lines::new(Arc::new(deep_line()), 0, None);
    let start = Instant::now();
    let profile = take(&file);
    let taken = start.elapsed();
    assert_eq!(profile.fields.len(), 2);
    // A walk that reads the record again at each of 64 levels takes far longer.
    assert!(taken < Duration::from_secs(12), "{taken:?}");
}

/// Cancels when a read of exactly `length` bytes is made: the reading of the
/// one record of the file.
struct CancelAt {
    bytes: Vec<u8>,
    length: usize,
    cancel: Cancel,
}

impl ReadAt for CancelAt {
    fn size(&self) -> u64 {
        self.bytes.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        if buffer.len() == self.length {
            self.cancel.cancel();
        }
        self.bytes.read_at(offset, buffer)
    }
}

#[test]
fn a_cancel_inside_a_large_record_stops() {
    let mut line = br#"{"a":["#.to_vec();
    line.extend(b"1,".repeat(1_000_000));
    line.extend_from_slice(b"1]}\n");
    let cancel = Cancel::new();
    let source = CancelAt {
        length: line.len() - 1,
        bytes: line,
        cancel: cancel.clone(),
    };
    let file = Lines::new(Arc::new(source), 0, None);
    let error = profile(&file, &cancel).expect_err("it stops");
    assert_eq!(error.code(), ErrorCode::Cancelled);
}

#[test]
fn a_cancel_while_a_large_record_is_checked_stops() {
    // A broken record: nothing after the check would read it again.
    let mut line = br#"{"a":["#.to_vec();
    line.extend(b"1,".repeat(1_000_000));
    line.push(b'\n');
    let cancel = Cancel::new();
    let source = CancelAt {
        length: line.len() - 1,
        bytes: line,
        cancel: cancel.clone(),
    };
    let file = Lines::new(Arc::new(source), 0, None);
    let error = profile(&file, &cancel).expect_err("it stops");
    assert_eq!(error.code(), ErrorCode::Cancelled);
}
