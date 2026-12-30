//! A pass against a plain loop over the same container, with chunks and reads of
//! a few bytes: their borders fall into records, strings, escapes and characters.

use std::collections::BTreeSet;
use std::sync::Arc;

use proptest::prelude::*;
use serde_json::Value;

use super::test_support::*;
use super::{Candidate, Count, Filtered, Passes, RecordTest};
use crate::cancel::Cancel;
use crate::cond::compile;
use crate::container::{Chunk, Container, Direction, End, LongRecords, Place, Query, Record, Walk};
use crate::doc::Containers;
use crate::doc::value::Sizes;
use crate::generated::{Json, json, spaces, string};
use crate::jsonl::Lines;
use crate::save::Matching;
use crate::scan::{decode_string, validate};

/// The conditions of the cases file that compile, and some about the record
/// itself.
pub(crate) fn conditions() -> Vec<String> {
    let cases = include_str!("../../tests/conditions/cases.json");
    let cases: Vec<Value> = serde_json::from_str(cases).expect("it is a JSON array");
    let own = [
        "$line > 7",
        "$line % 3 == 1",
        "$valid",
        "not $valid",
        "$bytes > 20",
        "\"a\"",
        "\"é\" or \"\\u00e9\"",
        "$key == \"a\"",
        "$key contains \"b\" or a == 1",
        "exists(a)",
        "missing(a)",
        "a is string",
        "not (a is string)",
        "$raw matches /[0-9]{3}/",
    ];
    let texts = cases.iter().filter_map(|case| case["condition"].as_str());
    let all = texts.chain(own).filter(|text| compile(text).is_ok());
    let all: BTreeSet<&str> = all.collect();
    all.into_iter().map(str::to_owned).collect()
}

/// Records of the cases file, so that its conditions find something.
pub(crate) fn records_of_cases() -> Vec<String> {
    let cases = include_str!("../../tests/conditions/cases.json");
    let cases: Vec<Value> = serde_json::from_str(cases).expect("it is a JSON array");
    let records = cases.iter().filter_map(|case| case["record"].as_str());
    let records: BTreeSet<&str> = records.filter(|text| !text.contains('\n')).collect();
    records.into_iter().map(str::to_owned).collect()
}

fn record() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        4 => prop::sample::select(records_of_cases()).prop_map(String::into_bytes),
        2 => json().prop_map(|value| value.compact().into_bytes()),
        1 => (json(), any::<prop::sample::Index>()).prop_map(|(value, at)| {
            // Broken, also in the middle of a character.
            let mut text = value.compact().into_bytes();
            text.truncate(at.index(text.len()));
            text
        }),
        1 => Just(Vec::new()),
        1 => prop::collection::vec(any::<u8>(), 0..30)
            .prop_map(|bytes| bytes.into_iter().filter(|&byte| byte != b'\n').collect()),
        1 => (1..300_usize).prop_map(|length| format!("[\"é{}\"]", "\\u00e9漢".repeat(length)).into_bytes()),
    ]
}

#[derive(Clone, Debug)]
pub(crate) struct File {
    pub(crate) bytes: Vec<u8>,
    pub(crate) is_document: bool,
}

pub(crate) fn lines_file() -> impl Strategy<Value = File> {
    let lines = prop::collection::vec((record(), any::<bool>()), 0..200);
    (lines, any::<bool>()).prop_map(|(lines, ends)| {
        let mut bytes = Vec::new();
        for (line, returns) in lines {
            bytes.extend(line);
            bytes.extend(if returns { &b"\r\n"[..] } else { b"\n" });
        }
        if !ends {
            bytes.pop();
        }
        File {
            bytes,
            is_document: false,
        }
    })
}

pub(crate) fn document_file() -> impl Strategy<Value = File> {
    let value = || {
        let case = prop::sample::select(records_of_cases());
        prop_oneof![
            2 => case.prop_filter("it is valid", |text| validate(text.as_bytes()).is_ok())
                .prop_map(Json::Scalar),
            1 => json(),
        ]
    };
    let list = prop::collection::vec(value(), 0..150).prop_map(Json::List);
    let name = prop_oneof![Just("\"a\"".to_owned()), string()];
    let object = prop::collection::vec((name, value()), 0..150).prop_map(Json::Object);
    let whole = prop_oneof![list, object, value()];
    let damage = prop::option::of((any::<prop::sample::Index>(), any::<u8>()));
    (whole, spaces(), damage).prop_map(|(value, spaces, damage)| {
        let mut bytes = value.spaced(&spaces).into_bytes();
        if let Some((at, byte)) = damage {
            // This breaks the document, or a string in one of its records.
            let at = at.index(bytes.len());
            bytes[at] = byte;
        }
        File {
            bytes,
            is_document: true,
        }
    })
}

/// What a plain loop finds: the start of each record, whether it matches, and
/// whether it is broken.
fn plain(container: &dyn Container, text: &[u8], test: &dyn RecordTest) -> Vec<(u64, bool, bool)> {
    let mut all: Vec<Record> = Vec::new();
    let query = Query {
        from: Place::Number(1),
        direction: Direction::Forward,
        count: usize::MAX,
        inclusive: true,
    };
    let found = container.records(&query, &Cancel::new()).expect("it reads");
    assert_eq!(found.end, End::End);
    all.extend(found.records);
    let test_one = |(record, number): (&Record, u64)| {
        let span = record.text().expect("it has an end");
        let own = &text[span.range()];
        let key = record.key.map(|key| decode_string(&text[key.range()]));
        let candidate = Candidate {
            text: Some(own),
            bytes: span.len(),
            number: Some(number),
            key: key.as_deref(),
        };
        let verdict = test.test(&candidate, &Cancel::new()).expect("it ends");
        (
            record.start,
            verdict.truth.is_true(),
            validate(own).is_err(),
        )
    };
    all.iter().zip(1..).map(test_one).collect()
}

/// The bytes that these records take, by the container alone: each to the next one of its
/// chunk, and the last one of a chunk to the end of its text.
fn bytes_of(container: &dyn Container, starts: &[u64]) -> u64 {
    let starts: BTreeSet<u64> = starts.iter().copied().collect();
    let cancel = Cancel::new();
    let mut sum = 0;
    for index in 0..container.chunks().known {
        let chunk = container.chunk(index).expect("it is known");
        let mut records = Vec::new();
        walk_all(container, &chunk, &cancel, &mut |record| {
            records.push(record)
        });
        for (at, record) in records.iter().enumerate() {
            let next = records.get(at + 1).map(|next| next.start);
            let end = next.or(record.text_end).expect("it has an end");
            sum += if starts.contains(&record.start) {
                end - record.start
            } else {
                0
            };
        }
    }
    sum
}

fn walk_all(
    container: &dyn Container,
    chunk: &Chunk,
    cancel: &Cancel,
    each: &mut dyn FnMut(Record),
) {
    let how = Walk {
        cancel,
        alone: &std::sync::Mutex::new(()),
        long: &LongRecords::default(),
    };
    let walked = container.walk(chunk, how, &mut |walked| {
        each(walked.record);
        Ok(())
    });
    walked.expect("it reads");
}

fn check_searches(filtered: &Filtered, matches: &[u64], places: &[u64], most: usize) {
    for &from in places {
        for inclusive in [true, false] {
            let after = matches
                .iter()
                .copied()
                .filter(|&start| start > from || (inclusive && start == from));
            let before = matches
                .iter()
                .copied()
                .filter(|&start| start < from || (inclusive && start == from));
            for (direction, expected) in [
                (Direction::Forward, after.collect::<Vec<_>>()),
                (Direction::Backward, before.collect()),
            ] {
                let mut search = filtered.search(from, direction, inclusive);
                let mut found: Vec<u64> = Vec::new();
                // In steps, so that a search goes on in the middle of a chunk.
                loop {
                    let part = search.next(most, &Cancel::new()).expect("it reads");
                    let starts: Vec<u64> = part.records.iter().map(|one| one.start).collect();
                    match direction {
                        Direction::Forward => found.extend(starts),
                        Direction::Backward => {
                            found.splice(0..0, starts);
                        }
                    }
                    assert_ne!(part.end, End::Pending, "the pass is done");
                    if part.end == End::End {
                        break;
                    }
                    assert_eq!(part.records.len(), most);
                    assert!(found.len() <= matches.len(), "it finds one twice");
                }
                assert_eq!(found, expected, "{direction:?} from {from}, {inclusive}");
            }
        }
    }
}

#[derive(Clone, Debug)]
enum Act {
    Focus(prop::sample::Index),
    Search(prop::sample::Index, bool),
    Again,
    Grow(prop::sample::Index),
}

fn acts() -> impl Strategy<Value = Vec<Act>> {
    let act = prop_oneof![
        any::<prop::sample::Index>().prop_map(Act::Focus),
        (any::<prop::sample::Index>(), any::<bool>()).prop_map(|(at, way)| Act::Search(at, way)),
        Just(Act::Again),
        any::<prop::sample::Index>().prop_map(Act::Grow),
    ];
    prop::collection::vec(act, 0..8)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    #[test]
    fn a_pass_over_small_chunks_equals_a_plain_filter(
        file in prop_oneof![lines_file(), document_file()],
        condition in prop::sample::select(conditions()),
        chunk_bytes in 1..200_u64,
        read_bytes in 1..150_u64,
        threads in 1..=4_usize,
        acts in acts(),
        most in 1..9_usize,
        is_indexed in any::<bool>(),
    ) {
        let File { bytes, is_document } = file;
        let passes = Passes::new();
        let _workers = workers(&passes, threads);
        let test = ByCondition::of(&condition);
        let mut size = bytes.len();
        let (container, lines) = if is_document {
            let sizes = Sizes { chunk_bytes, read_bytes };
            let root = Containers::with_sizes(sizes).document(Arc::new(bytes.clone()), 0);
            (root.expect("it opens"), None)
        } else {
            if acts.iter().any(|act| matches!(act, Act::Grow(_))) {
                size /= 3;
            }
            let source = Arc::new(bytes[..size].to_vec());
            let lines = Arc::new(Lines::with_chunks(source, 0, chunk_bytes, read_bytes));
            (dynamic(&lines), Some(lines))
        };
        if is_indexed && !is_document {
            container.index(&Cancel::new()).expect("it reads");
        }
        let open = || passes.open(&container, &condition, Arc::clone(&test), 0, 0, no_news());
        let mut filtered = open();
        if is_document {
            container.index(&Cancel::new()).expect("it reads");
        }
        for act in acts {
            match act {
                Act::Focus(at) => filtered.focus(at.index(size + 2) as u64),
                Act::Search(at, forward) => {
                    let way = if forward { Direction::Forward } else { Direction::Backward };
                    let mut search = filtered.search(at.index(size + 2) as u64, way, true);
                    search.next(most, &Cancel::new()).expect("it reads");
                }
                Act::Again => {
                    filtered.stop_counting();
                    filtered = open();
                }
                Act::Grow(to) => if let Some(lines) = &lines {
                    size += to.index(bytes.len() - size + 1);
                    grow(lines, &bytes[..size]);
                    passes.grown(&container);
                },
            }
        }
        let count = wait_until_done(&filtered);

        let expected = plain(&*container, &bytes[..size], &*test);
        let matches: Vec<u64> = expected.iter().filter(|one| one.1).map(|one| one.0).collect();
        prop_assert_eq!(count.matched, matches.len() as u64);
        prop_assert_eq!(count.checked, expected.len() as u64);
        prop_assert_eq!(count.total, Some(expected.len() as u64));
        prop_assert_eq!(count.density.iter().sum::<u64>(), count.matched);
        prop_assert_eq!(count.matched_bytes, bytes_of(&*container, &matches));
        let broken = expected.iter().filter(|one| one.1 && one.2).count();
        prop_assert_eq!((count.broken, count.too_large), (broken as u64, 0));

        // The result, read back position by position.
        {
            let state = passes.state();
            let pass = state.passes.values().next().expect("there is one");
            let mut at = 0;
            for (records, matches) in pass.results() {
                let found: BTreeSet<u32> = matches.from(0).collect();
                for position in 0..records {
                    prop_assert_eq!(found.contains(&position), expected[at].1);
                    at += 1;
                }
            }
            prop_assert_eq!(at, expected.len());
        }

        let mut in_order = filtered.in_order();
        let mut found = Vec::new();
        while let Some(records) = in_order.next(&Cancel::new()).expect("it reads") {
            prop_assert!(!records.is_empty());
            found.extend(records.iter().map(|record| record.start));
            prop_assert!(found.len() <= matches.len(), "it finds one twice");
        }
        prop_assert_eq!(&found, &matches);
        let middle = expected.len() / 2;
        let places = [
            0,
            u64::MAX,
            size as u64 / 2,
            expected.get(middle).map_or(1, |one| one.0),
            matches.last().copied().unwrap_or(2),
        ];
        check_searches(&filtered, &matches, &places, most);
    }
}

/// Everything that a pass answers, but its time and what came from an index.
fn answers(filtered: &Filtered, places: &[u64], most: usize) -> (Count, Vec<Vec<Record>>) {
    let count = Count {
        elapsed: std::time::Duration::ZERO,
        from_index: 0.0,
        ..wait_until_done(filtered)
    };
    let mut found = Vec::new();
    let mut in_order = filtered.in_order();
    while let Some(records) = in_order.next(&Cancel::new()).expect("it reads") {
        found.push(records);
    }
    for &from in places {
        for direction in [Direction::Forward, Direction::Backward] {
            let mut search = filtered.search(from, direction, true);
            let part = search.next(most, &Cancel::new()).expect("it reads");
            assert_ne!(part.end, End::Pending, "the pass is done");
            found.push(part.records);
        }
    }
    (count, found)
}

/// A cheap random number.
fn mixed(seed: u64, index: u64) -> u64 {
    let mixed = (seed ^ index).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    mixed ^ (mixed >> 29)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    #[test]
    fn whole_chunks_never_change_a_pass(
        file in prop_oneof![lines_file(), document_file()],
        condition in prop::sample::select(conditions()),
        chunk_bytes in prop_oneof![1..200_u64, 1..20_000_u64],
        read_bytes in 1..150_u64,
        threads in 1..=4_usize,
        seed in any::<u64>(),
        // How many of 8 chunks are answered, and of 8 records are open.
        answered in 1..=8_u64,
        open in prop::sample::select(vec![0, 1, 4, 8_u64]),
        grows_from in prop::option::of(any::<prop::sample::Index>()),
        // Whether the file grows only when all chunks were answered.
        waits in any::<bool>(),
        most in 1..9_usize,
    ) {
        let File { bytes, is_document } = file;
        let passes = Passes::new();
        let _workers = workers(&passes, threads);
        let test = ByCondition::of(&condition);
        let mut size = bytes.len();
        let (container, lines) = if is_document {
            let sizes = Sizes { chunk_bytes, read_bytes };
            let root = Containers::with_sizes(sizes).document(Arc::new(bytes.clone()), 0);
            (root.expect("it opens"), None)
        } else {
            size = grows_from.map_or(size, |from| from.index(size + 1));
            let source = Arc::new(bytes[..size].to_vec());
            let lines = Arc::new(Lines::with_chunks(source, 0, chunk_bytes, read_bytes));
            (dynamic(&lines), Some(lines))
        };
        container.index(&Cancel::new()).expect("it reads");
        let asks = Arc::clone(&test);
        let by_chunk = ByChunk::new(Arc::clone(&test), move |container, chunk, how| {
            if mixed(seed, chunk.index) % 8 >= answered {
                return Ok(None);
            }
            let is_open = |position: u32| {
                mixed(!seed, chunk.span.start + u64::from(position)) % 8 < open
            };
            answer(container, chunk, how, &*asks, &is_open).map(Some)
        });
        let by_record = passes.open(&container, "records", test, 0, 0, no_news());
        let by_chunk = passes.open(&container, "chunks", by_chunk, 0, 0, no_news());
        if let Some(lines) = &lines && grows_from.is_some() {
            if waits {
                wait_until_done(&by_chunk);
            }
            size = bytes.len();
            grow(lines, bytes.clone());
            passes.grown(&container);
            container.index(&Cancel::new()).expect("it reads");
        }
        let places = [0, size as u64 / 3, size as u64 / 2, u64::MAX];
        let expected = answers(&by_record, &places, most);
        let found = answers(&by_chunk, &places, most);
        prop_assert_eq!(found, expected);
        prop_assert_eq!(by_record.count().from_index, 0.0);
        let part = by_chunk.count().from_index;
        prop_assert!((0.0..=1.0).contains(&part));
        if answered == 8 && container.chunks().known > 0 {
            prop_assert!((part - 1.0).abs() < 1e-9, "{part}");
        }
    }
}
