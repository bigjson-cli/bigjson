//! Every lookup against a plain split of the bytes (design spec, section 18).

use std::sync::Arc;
use std::time::SystemTime;

use proptest::prelude::*;

use super::{Lines, Sizes};
use crate::cancel::Cancel;
use crate::container::{Container, Direction, End, Found, Place, Query, Record};
use crate::error::{Error, ErrorCode};
use crate::record::RecordNumber;
use crate::source::Identity;

const MARK: &[u8] = b"\xef\xbb\xbf";

/// A file and the offset of its first line: up to 400 lines of 0 to 200 bytes,
/// with every kind of line end, with and without the last one, with and without
/// a byte-order mark.
pub(super) fn files() -> impl Strategy<Value = (Vec<u8>, u64)> {
    let byte = prop::sample::select(b"ab \r\xff".to_vec());
    let short = prop::collection::vec(byte.clone(), 0..4);
    let long = prop::collection::vec(byte, 0..=200);
    let line = (prop_oneof![short, long], any::<bool>());
    let lines = prop_oneof![
        prop::collection::vec(line.clone(), 0..8),
        prop::collection::vec(line, 0..=400)
    ];
    (lines, any::<bool>(), any::<bool>()).prop_map(|(lines, ends, marked)| {
        let start = if marked { MARK.len() } else { 0 };
        let mut bytes = MARK[..start].to_vec();
        let count = lines.len();
        for (number, (line, returns)) in (1..).zip(lines) {
            bytes.extend(line);
            if ends || number < count {
                bytes.extend(if returns { &b"\r\n"[..] } else { b"\n" });
            }
        }
        (bytes, start as u64)
    })
}

/// Small chunks, with reads that end inside a line, a chunk or a line end.
fn sizes() -> impl Strategy<Value = Sizes> {
    (1..=100_u64).prop_map(|read_bytes| Sizes {
        chunk_bytes: 64,
        read_bytes,
        ..Sizes::default()
    })
}

/// The lines of a file, found by splitting it.
pub(super) fn split(bytes: &[u8], first: u64) -> Vec<Record> {
    let mut start = first;
    let mut records = Vec::new();
    let lines = bytes[usize::try_from(first).expect("it is short")..]
        .split_inclusive(|&byte| byte == b'\n');
    for (number, line) in (1..).zip(lines) {
        let text = match line {
            [text @ .., b'\r', b'\n'] | [text @ .., b'\n'] => text,
            text => text,
        };
        records.push(Record {
            start,
            number: RecordNumber::Exact(number),
            key: None,
            text_start: start,
            text_end: Some(start + text.len() as u64),
        });
        start += line.len() as u64;
    }
    records
}

/// What the answer must be. The files are too small for an answer to end early
/// because of its size.
fn expected(records: &[Record], query: &Query) -> Result<Found, ErrorCode> {
    let last = records.len().saturating_sub(1);
    let place = match query.from {
        Place::Record(offset) => records
            .iter()
            .position(|record| record.start == offset)
            .ok_or(ErrorCode::BadId)?,
        Place::Offset(offset) => records
            .iter()
            .position(|record| record.start >= offset)
            .unwrap_or(last),
        Place::Number(number) => usize::try_from(number.max(1) - 1).map_or(last, |n| n.min(last)),
    };
    let skipped = usize::from(!query.inclusive);
    let (from, to, more) = match query.direction {
        Direction::Forward => {
            let from = (place + skipped).min(records.len());
            let to = (from + query.count).min(records.len());
            (from, to, to < records.len())
        }
        Direction::Backward => {
            let to = (place + 1 - skipped).min(records.len());
            let from = to.saturating_sub(query.count);
            (from, to, from > 0)
        }
    };
    Ok(Found {
        records: records[from..to].to_vec(),
        end: if more { End::More } else { End::End },
    })
}

fn answer(lines: &Lines, query: &Query) -> Result<Found, ErrorCode> {
    let found = lines.records(query, &Cancel::new());
    found.map_err(|error: Error| error.code())
}

/// Asks for every line by its offset, by the offset after it, and by its number.
pub(super) fn check(lines: &Lines, bytes: &[u8], first: u64) -> Result<(), TestCaseError> {
    let records = split(bytes, first);
    prop_assert_eq!(lines.progress().records, records.len() as u64);
    prop_assert!(lines.progress().done);
    let places = records.iter().zip(1..).flat_map(|(record, number)| {
        [
            Place::Record(record.start),
            Place::Offset(record.start),
            Place::Offset(record.start + 1),
            Place::Number(number),
        ]
    });
    let around = [
        Place::Record(first),
        Place::Record(first + 1),
        Place::Record(bytes.len() as u64),
        Place::Offset(0),
        Place::Offset(u64::MAX),
        Place::Number(0),
        Place::Number(u64::MAX),
    ];
    for (step, from) in around.into_iter().chain(places).enumerate() {
        // Not all combinations for each place, but all of them again and again.
        let query = Query {
            from,
            direction: [Direction::Forward, Direction::Backward][step % 2],
            count: 1 + step % 5,
            inclusive: step % 3 != 0,
        };
        prop_assert_eq!(
            answer(lines, &query),
            expected(&records, &query),
            "{:?}",
            query
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn every_lookup_equals_a_plain_split((bytes, first) in files(), sizes in sizes()) {
        let lines = Lines::with_sizes(Arc::new(bytes.clone()), first, None, sizes);
        // Without an index the lines are the same, but have no numbers.
        let query = Query {
            from: Place::Offset(bytes.len() as u64 / 2),
            direction: Direction::Forward,
            count: 9,
            inclusive: true,
        };
        let mut without_numbers = expected(&split(&bytes, first), &query);
        for record in without_numbers.iter_mut().flat_map(|found| &mut found.records) {
            record.number = RecordNumber::Unknown;
        }
        prop_assert_eq!(answer(&lines, &query), without_numbers);

        lines.index(&Cancel::new()).expect("it reads");
        check(&lines, &bytes, first)?;
    }

    #[test]
    fn the_order_of_chunks_does_not_matter(
        (bytes, first) in files(),
        sizes in sizes(),
        focus in any::<prop::sample::Index>(),
    ) {
        let lines = Lines::with_sizes(Arc::new(bytes.clone()), first, None, sizes);
        lines.focus(focus.index(bytes.len() + 1) as u64);
        lines.index(&Cancel::new()).expect("it reads");
        check(&lines, &bytes, first)?;
    }
    #[test]
    fn growing_equals_a_fresh_index(
        (bytes, first) in files(),
        sizes in sizes(),
        cut in any::<prop::sample::Index>(),
        indexed in any::<bool>(),
    ) {
        let first_byte = usize::try_from(first).expect("it is short");
        let cut = first_byte + cut.index(bytes.len() - first_byte + 1);
        let lines = Lines::with_sizes(Arc::new(bytes[..cut].to_vec()), first, None, sizes);
        if indexed {
            lines.index(&Cancel::new()).expect("it reads");
        }
        let identity = Identity {
            size: bytes.len() as u64,
            modified: SystemTime::UNIX_EPOCH,
            head: [0; 32],
            tail: [0; 32],
        };
        lines.grow(Arc::new(bytes.clone()), identity);
        lines.index(&Cancel::new()).expect("it reads");
        check(&lines, &bytes, first)?;
    }
}
