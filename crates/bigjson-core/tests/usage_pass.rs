//! How a caller uses `pass`: count the matches of a filter, find those around a
//! place, and go through all of them.

mod pass_support;

use std::sync::Arc;
use std::sync::mpsc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Chunk, Container, Direction, End, Record, Walk};
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::pass::{Answered, Candidate, Passes, RecordTest, Verdict};
use bigjson_core::save::Matching;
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
