//! How a caller uses `pass`: count the matches of a filter, find those around a
//! place, and go through all of them. And how a test counts kinds of records.

#[allow(dead_code, reason = "a part is enough here")]
mod ordered_support;
mod pass_support;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Instant, SystemTime};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Chunk, Container, Direction, End, Record, Walk};
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::pass::{Answered, Candidate, Notes, Passes, RecordTest, Verdict};
use bigjson_core::save::Matching;
use bigjson_core::source::Identity;
use ordered_support::{Cut, lines};
use pass_support::{ByCondition, PATIENCE, open, wait_until_done, workers};

const RECORDS: u64 = 100_000;

/// Every seventh line is an error.
fn is_error(number: u64) -> bool {
    number.is_multiple_of(7)
}

/// Lines of a log, and where each of them starts.
fn log() -> (Arc<dyn Container>, Vec<u64>) {
    let (mut text, mut starts) = (String::new(), Vec::new());
    for number in 0..RECORDS {
        starts.push(text.len() as u64);
        let level = if is_error(number) { "error" } else { "info" };
        text += &format!("{{\"id\":{number},\"level\":\"{level}\",\"msg\":\"the {number}th\"}}\n");
    }
    (
        Arc::new(Lines::new(Arc::new(text.into_bytes()), 0, None)),
        starts,
    )
}

fn starts(records: &[Record]) -> Vec<u64> {
    records.iter().map(|record| record.start).collect()
}

/// The starts of the errors with these numbers.
fn errors(starts: &[u64], numbers: std::ops::Range<u64>) -> Vec<u64> {
    let numbers = numbers.filter(|&number| is_error(number));
    numbers.map(|number| starts[number as usize]).collect()
}

#[test]
fn count_the_matches() {
    let (file, _) = log();
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let filtered = open(&passes, &file, "level == \"error\"");
    let count = wait_until_done(&filtered);
    assert_eq!(count.matched, RECORDS.div_ceil(7));
    assert_eq!((count.checked, count.total), (RECORDS, Some(RECORDS)));
    assert!(count.done);
    assert!((count.share - 1.0).abs() < 1e-9);
    assert_eq!((count.too_large, count.broken), (0, 0));
    assert_eq!(count.density.iter().sum::<u64>(), count.matched);
    assert!(filtered.failure().is_none());
}

#[test]
fn find_the_matches_around_a_place() {
    let (file, places) = log();
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    // The caller is told when it is worth asking again.
    let (tell, told) = mpsc::channel();
    let news = Arc::new(move || {
        let _ = tell.send(());
    });
    let condition = "level == \"error\"";
    let middle = RECORDS / 2;
    let from = places[middle as usize];
    let test = ByCondition::of(condition);
    let filtered = passes.open(&file, condition, test, 0, from, news);
    filtered.stop_counting();

    for direction in [Direction::Forward, Direction::Backward] {
        let mut search = filtered.search(from, direction, true);
        let found = loop {
            let found = search.next(20, &Cancel::new()).expect("it reads");
            if found.end != End::Pending {
                break found;
            }
            assert!(found.records.is_empty());
            told.recv_timeout(PATIENCE).expect("there is news");
        };
        assert_eq!(found.end, End::More);
        let expected = match direction {
            Direction::Forward => errors(&places, middle..RECORDS)[..20].to_vec(),
            Direction::Backward => {
                let before = errors(&places, 0..middle + 1);
                before[before.len() - 20..].to_vec()
            }
        };
        assert_eq!(starts(&found.records), expected);
    }
}

#[test]
fn go_through_all_matches() {
    let (file, places) = log();
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let filtered = open(&passes, &file, "level == \"error\"");
    let mut all = filtered.in_order();
    let mut found = Vec::new();
    while let Some(records) = all.next(&Cancel::new()).expect("it reads") {
        found.extend(starts(&records));
        assert!(found.len() as u64 <= RECORDS, "it finds one twice");
    }
    assert_eq!(found, errors(&places, 0..RECORDS));
}

/// Knows from the number of a line alone whether it is an error, but only up to the
/// line of this number. About the first one behind that it cannot say.
struct FromAnIndex {
    condition: Arc<dyn RecordTest>,
    up_to: u64,
}

impl RecordTest for FromAnIndex {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        assert!(record.number > Some(self.up_to), "the index knows it");
        self.condition.test(record, cancel)
    }

    fn needs_number(&self) -> bool {
        true
    }

    fn whole_chunk(
        &self,
        container: &dyn Container,
        chunk: &Chunk,
        how: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        let Some(first) = chunk.first.filter(|&first| first <= self.up_to) else {
            return Ok(None);
        };
        // An index knows where the records start. This one has to look.
        let end = container.extent().span.end;
        let mut starts = Vec::new();
        let mut last_end = None;
        let records = container.walk(chunk, how, &mut |walked| {
            starts.push(walked.record.start);
            last_end = walked.record.text_end;
            Ok(())
        })?;
        let none = vec![0; records.div_ceil(64) as usize];
        let (mut matches, mut open) = (none.clone(), none.clone());
        for position in 0..records {
            let number = first + u64::from(position);
            let (word, bit) = (position as usize / 64, 1 << (position % 64));
            if number > self.up_to {
                open[word] |= bit;
            } else if is_error(number - 1) {
                matches[word] |= bit;
            }
        }
        Ok(Some(Answered {
            records,
            // All of them, so also those that match.
            valid: matches.clone(),
            matches,
            open,
            starts,
            is_open_ended: last_end >= Some(end),
        }))
    }
}

#[test]
fn answer_whole_chunks() {
    let (file, places) = log();
    file.index(&Cancel::new()).expect("it reads");
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let condition = "level == \"error\"";
    for up_to in [RECORDS, RECORDS - 5, RECORDS / 2] {
        let test = Arc::new(FromAnIndex {
            condition: ByCondition::of(condition),
            up_to,
        });
        let name = format!("{condition} up to {up_to}");
        let filtered = passes.open(&file, &name, test, 0, 0, Arc::new(|| ()));
        let count = wait_until_done(&filtered);
        assert_eq!(count.matched, RECORDS.div_ceil(7));
        assert_eq!((count.checked, count.broken), (RECORDS, 0));
        assert_eq!(count.density.iter().sum::<u64>(), count.matched);
        assert!(count.from_index > 0.5 && count.from_index <= 1.0);
        let found = filtered
            .search(0, Direction::Forward, true)
            .next(5, &Cancel::new());
        let found = found.expect("it reads").records;
        assert_eq!(starts(&found), errors(&places, 0..RECORDS)[..5]);
    }
}

// ------------------------------------------------------------- kinds of records

/// Notes what a function says about each text. A record that fits has no kind.
struct Noting<F>(F);

impl<F: Fn(&[u8], &mut Notes) -> bool + Send + Sync> RecordTest for Noting<F> {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.test_noting(record, cancel, &mut Notes::default())
    }

    fn test_noting(
        &self,
        record: &Candidate<'_>,
        _: &Cancel,
        notes: &mut Notes,
    ) -> Result<Verdict, Error> {
        Ok(Verdict {
            truth: (self.0)(record.text.expect("it is small"), notes).into(),
            valid: Some(true),
        })
    }

    fn needs_number(&self) -> bool {
        false
    }
}

fn number_in(text: &[u8]) -> u32 {
    let text = str::from_utf8(text).expect("a number");
    text.parse().expect("a number")
}

/// Lines with the numbers from 0 on, in chunks of so many records.
fn numbers(count: u32, in_a_chunk: usize) -> Arc<dyn Container> {
    let text: String = (0..count).map(|number| format!("{number}\n")).collect();
    Arc::new(Cut::new(lines(text), in_a_chunk))
}

#[test]
fn kinds_are_counted_over_chunks() {
    let file = numbers(1_000, 20);
    assert_eq!(file.chunks().known, 50);
    let passes = Passes::new();
    let _workers = workers(&passes, 4);
    let test = Arc::new(Noting(|text: &[u8], notes: &mut Notes| {
        let number = number_in(text);
        // In any order, and two of one record.
        for (kind, part) in [(9, 3), (0, 7), (4, 500)] {
            if number.is_multiple_of(part) {
                notes.add_kind(kind);
            }
        }
        number.is_multiple_of(3)
    }));
    let filtered = passes.open(&file, "kinds", test, 0, 0, Arc::new(|| ()));
    let count = wait_until_done(&filtered);
    assert_eq!(count.kinds, [(0, 143), (4, 2), (9, 334)]);
    assert_eq!(count.matched, 334);
}

#[test]
fn a_test_without_notes_has_no_kinds() {
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let filtered = open(&passes, &numbers(100, 10), "$line > 7");
    let count = wait_until_done(&filtered);
    assert_eq!((count.matched, count.kinds), (93, Vec::new()));
}

/// The last line has no end yet, so its text and its kind change when the file grows.
#[test]
fn kinds_go_with_a_chunk_that_is_read_again() {
    let bytes = b"1\n2\n3".to_vec();
    let lines = Arc::new(Lines::new(Arc::new(bytes), 0, None));
    let file = Arc::clone(&lines) as Arc<dyn Container>;
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(Noting(|text: &[u8], notes: &mut Notes| {
        notes.add_kind(number_in(text) % 10);
        true
    }));
    let filtered = passes.open(&file, "kinds", test, 0, 0, Arc::new(|| ()));
    assert_eq!(wait_until_done(&filtered).kinds, [(1, 1), (2, 1), (3, 1)]);
    let bytes = b"1\n2\n32\n41\n".to_vec();
    let identity = Identity {
        size: bytes.len() as u64,
        modified: SystemTime::UNIX_EPOCH,
        head: [0; 32],
        tail: [0; 32],
    };
    lines.grow(Arc::new(bytes), identity);
    passes.grown(&file);
    // Nobody has the kind 3 any more.
    assert_eq!(wait_until_done(&filtered).kinds, [(1, 2), (2, 2)]);
}

#[test]
fn a_record_that_is_not_tested_is_no_match() {
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let test = Arc::new(Noting(|text: &[u8], notes: &mut Notes| {
        notes.add_kind(1);
        if number_in(text) == 4 {
            notes.is_not_tested();
        }
        true
    }));
    let filtered = passes.open(&numbers(10, 10), "kinds", test, 0, 0, Arc::new(|| ()));
    let count = wait_until_done(&filtered);
    // The ones behind it are tested, and its kind does not count.
    assert_eq!((count.matched, count.too_large), (9, 1));
    assert_eq!((count.checked, count.kinds), (10, vec![(1, 9)]));
    let found = filtered.search(0, Direction::Forward, true);
    let found = { found }.next(20, &Cancel::new()).expect("it reads");
    assert!(!starts(&found.records).contains(&8), "the record 4");
}

/// Each record has a kind. It is asked only for those that the index leaves open.
struct LeavesOpen {
    inner: Arc<dyn RecordTest>,
}

impl RecordTest for LeavesOpen {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.inner.test(record, cancel)
    }

    fn test_noting(
        &self,
        record: &Candidate<'_>,
        cancel: &Cancel,
        notes: &mut Notes,
    ) -> Result<Verdict, Error> {
        self.inner.test_noting(record, cancel, notes)
    }

    fn needs_number(&self) -> bool {
        false
    }

    fn whole_chunk(
        &self,
        container: &dyn Container,
        chunk: &Chunk,
        how: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        let mut answered = Answered::default();
        let (mut open, mut matches) = (0, 0);
        answered.records = container.walk(chunk, how, &mut |walked| {
            answered.starts.push(walked.record.start);
            let bit = 1 << walked.position;
            if walked.position.is_multiple_of(5) {
                open |= bit;
            } else {
                matches |= bit;
            }
            Ok(())
        })?;
        answered.open = vec![open];
        answered.valid = vec![matches];
        answered.matches = vec![matches];
        Ok(Some(answered))
    }
}

#[test]
fn kinds_of_open_records_are_counted() {
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let inner = Arc::new(Noting(|text: &[u8], notes: &mut Notes| {
        notes.add_kind(number_in(text) % 2);
        false
    }));
    let test = Arc::new(LeavesOpen { inner });
    let file = numbers(200, 20);
    let filtered = passes.open(&file, "kinds", test, 0, 0, Arc::new(|| ()));
    let count = wait_until_done(&filtered);
    assert_eq!((count.checked, count.matched), (200, 160));
    // 0, 5, 10 and so on.
    assert_eq!(count.kinds, [(0, 20), (1, 20)]);
}

/// The largest number of kinds that a schema can have, in each record. The time is for the
/// report of whoever changes this: it grows with the notes, and not with their square.
#[test]
fn a_thousand_kinds_in_each_record() {
    const KINDS: u32 = 1_000;
    let mut times = Vec::new();
    for records in [5_000, 20_000] {
        let test = Arc::new(Noting(|text: &[u8], notes: &mut Notes| {
            // Another order in each record: 7 and 1,000 have no common part.
            let first = number_in(text);
            (0..KINDS).for_each(|at| notes.add_kind((first + 7 * at) % KINDS));
            true
        }));
        let passes = Passes::new();
        let _workers = workers(&passes, 1);
        let file = numbers(records, 1_000);
        let started = Instant::now();
        let filtered = passes.open(&file, "kinds", test, 0, 0, Arc::new(|| ()));
        let count = wait_until_done(&filtered);
        times.push(started.elapsed());
        let expected: BTreeMap<u32, u64> =
            (0..KINDS).map(|kind| (kind, u64::from(records))).collect();
        assert_eq!(count.kinds, expected.into_iter().collect::<Vec<_>>());
    }
    println!("5,000 and 20,000 records with 1,000 kinds each: {times:?}");
}
