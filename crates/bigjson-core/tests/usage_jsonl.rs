//! How a caller uses `jsonl`: show a window before anything is indexed, build
//! the index, go to a number, and go on when the file grows.

use std::sync::Arc;
use std::time::SystemTime;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Found, Place, Progress, Query, Record};
use bigjson_core::error::ErrorCode;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::ContainerKind;
use bigjson_core::record::RecordNumber;
use bigjson_core::source::Identity;
use bigjson_core::span::Span;

/// Lines at 0, 8, 9 and 18: valid, blank, ended by `\r\n`, without a line end.
const FILE: &[u8] = b"{\"a\":1}\n\n{\"a\":2}\r\n{\"a\":3}";

fn ask(lines: &Lines, from: Place, direction: Direction, count: usize, inclusive: bool) -> Found {
    let query = Query {
        from,
        direction,
        count,
        inclusive,
    };
    lines.records(&query, &Cancel::new()).expect("it reads")
}

fn starts(found: &Found) -> Vec<u64> {
    found.records.iter().map(|record| record.start).collect()
}

#[test]
#[ignore = "package 1a"]
fn find_records_before_the_index_exists() {
    let lines = Lines::new(Arc::new(FILE.to_vec()), 0, None);
    assert_eq!(lines.kind(), ContainerKind::List);
    assert_eq!(lines.extent().span, Span::new(0, 25));
    assert!(lines.extent().end_known);
    assert_eq!(
        lines.progress(),
        Progress {
            bytes: 0,
            records: 0,
            done: false,
            reach: 25
        }
    );

    let first = ask(&lines, Place::Offset(0), Direction::Forward, 3, true);
    assert_eq!(first.end, End::More);
    let record = |start, text_end| Record {
        start,
        number: RecordNumber::Unknown,
        key: None,
        text_start: start,
        text_end: Some(text_end),
    };
    assert_eq!(first.records, [record(0, 7), record(8, 8), record(9, 16)]);

    let next = ask(&lines, Place::Record(9), Direction::Forward, 3, false);
    assert_eq!((starts(&next), next.end), (vec![18], End::End));
    let back = ask(&lines, Place::Record(9), Direction::Backward, 1, false);
    assert_eq!((starts(&back), back.end), (vec![8], End::More));
    let all = ask(&lines, Place::Record(18), Direction::Backward, 9, true);
    assert_eq!((starts(&all), all.end), (vec![0, 8, 9, 18], End::End));

    // A place between two records leads to the next one, past the last to the last.
    let middle = ask(
        &lines,
        Place::Offset(lines.extent().at(0.5)),
        Direction::Forward,
        1,
        true,
    );
    assert_eq!(starts(&middle), [18]);
    let last = ask(&lines, Place::Offset(25), Direction::Forward, 1, true);
    assert_eq!((starts(&last), last.end), (vec![18], End::End));

    let number = ask(&lines, Place::Number(3), Direction::Forward, 1, true);
    assert_eq!((starts(&number), number.end), (vec![], End::Pending));

    let inside = Query {
        from: Place::Record(10),
        direction: Direction::Forward,
        count: 1,
        inclusive: true,
    };
    let error = lines
        .records(&inside, &Cancel::new())
        .expect_err("no record starts there");
    assert_eq!(error.code(), ErrorCode::BadId);
}

#[test]
#[ignore = "package 1a"]
fn index_and_go_to_a_number() {
    let lines = Lines::new(Arc::new(FILE.to_vec()), 0, None);
    lines.focus(20);
    let stopped = Cancel::new();
    stopped.cancel();
    let error = lines.index(&stopped).expect_err("it stops");
    assert_eq!(error.code(), ErrorCode::Cancelled);

    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(
        lines.progress(),
        Progress {
            bytes: 25,
            records: 4,
            done: true,
            reach: 25
        }
    );
    let third = ask(&lines, Place::Number(3), Direction::Forward, 9, true);
    assert_eq!((starts(&third), third.end), (vec![9, 18], End::End));
    assert_eq!(third.records[0].number, RecordNumber::Exact(3));
    let past = ask(&lines, Place::Number(99), Direction::Backward, 1, true);
    assert_eq!((starts(&past), past.end), (vec![18], End::More));
}

#[test]
#[ignore = "package 1a"]
fn go_on_when_the_file_grows() {
    let lines = Lines::new(Arc::new(FILE.to_vec()), 0, None);
    lines.index(&Cancel::new()).expect("it reads");

    let longer = [FILE, b" \n{\"a\":4}\n"].concat();
    // Only the size matters here. A real identity comes from `source::compare`.
    let identity = Identity {
        size: longer.len() as u64,
        modified: SystemTime::UNIX_EPOCH,
        head: [0; 32],
        tail: [0; 32],
    };
    lines.grow(Arc::new(longer), identity);
    assert!(!lines.progress().done);
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(
        lines.progress(),
        Progress {
            bytes: 35,
            records: 5,
            done: true,
            reach: 35
        }
    );
    // The last record of the old file had no line end, so the space belongs to it.
    let end = ask(&lines, Place::Record(18), Direction::Forward, 9, true);
    assert_eq!(starts(&end), [18, 27]);
    assert_eq!(end.records[0].text(), Some(Span::new(18, 26)));
}

#[test]
#[ignore = "package 1a"]
fn an_empty_file_has_no_records() {
    let lines = Lines::new(Arc::new(b"\xef\xbb\xbf".to_vec()), 3, None);
    let nothing = ask(&lines, Place::Offset(0), Direction::Forward, 9, true);
    assert_eq!(
        nothing,
        Found {
            records: vec![],
            end: End::End
        }
    );
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(
        lines.progress(),
        Progress {
            bytes: 0,
            records: 0,
            done: true,
            reach: 3
        }
    );
}
