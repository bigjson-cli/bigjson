//! The cases of the query language (Queries reference, section 17), as far as reading a
//! query goes: which text is one, what is wrong with the others, and which columns a table
//! has.

use std::fs;
use std::path::PathBuf;
use std::thread;

use bigjson_core::cond::{STACK_BYTES, TextSpan};
use bigjson_core::query::{Query, QueryError, compile, is_all, line_and_column};
use serde_json::{Map, Value};

fn file(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/queries");
    let text = fs::read_to_string(path.join(name)).expect("the file is there");
    serde_json::from_str(&text).expect("it is JSON")
}

fn cases() -> Vec<Map<String, Value>> {
    let cases = file("cases.json");
    let cases = cases.as_array().expect("an array");
    let case = |case: &Value| case.as_object().expect("an object").clone();
    cases.iter().map(case).collect()
}

/// Runs a test on a thread with the stack that a query needs.
fn with_a_stack(test: impl FnOnce() + Send) {
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(STACK_BYTES);
        let thread = thread.spawn_scoped(scope, test).expect("a thread");
        if let Err(panic) = thread.join() {
            std::panic::resume_unwind(panic);
        }
    });
}

/// The start of a text: one case is 256 KiB long.
fn start_of(text: &str) -> String {
    text.chars().take(200).collect()
}

/// What the export of a case says of its query: `None` when there is none.
fn read(case: &Map<String, Value>) -> Option<Result<Query, QueryError>> {
    let text = case["query"].as_str().expect("a text");
    let is_table = case
        .get("format")
        .is_some_and(|format| format == "csv" || format == "tsv");
    if is_all(text) {
        return None;
    }
    Some(compile(text).and_then(|query| {
        if is_table {
            query.columns()?;
        }
        Ok(query)
    }))
}

#[test]
fn every_error_case_has_its_message_and_its_place() {
    with_a_stack(|| {
        let mut wrong = Vec::new();
        let mut count = 0;
        for (at, case) in cases().iter().enumerate() {
            let Some(expected) = case.get("error") else {
                continue;
            };
            count += 1;
            let number = |name: &str| {
                let number = expected.get(name).and_then(Value::as_u64);
                number.map(|number| usize::try_from(number).expect("a place"))
            };
            let expected = QueryError {
                message: expected["message"].as_str().expect("a text").to_owned(),
                span: number("start")
                    .zip(number("end"))
                    .map(|(start, end)| TextSpan { start, end }),
            };
            let query = start_of(case["query"].as_str().expect("a text"));
            match read(case) {
                Some(Err(error)) if error == expected => {}
                Some(Err(error)) => {
                    wrong.push(format!("case {at}: {query}\n  {error:?}\n  {expected:?}"));
                }
                Some(Ok(_)) => wrong.push(format!("case {at}: {query}\n  was read")),
                None => wrong.push(format!("case {at}: {query}\n  is no query")),
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        assert_eq!(count, 175);
    });
}

#[test]
fn every_other_case_is_read() {
    with_a_stack(|| {
        let mut counts = (0, 0);
        for (at, case) in cases().iter().enumerate() {
            if case.contains_key("error") {
                continue;
            }
            let query = start_of(case["query"].as_str().expect("a text"));
            match read(case) {
                Some(Ok(_)) => counts.0 += 1,
                Some(Err(error)) => panic!("case {at}: {query}: {error:?}"),
                None => counts.1 += 1,
            }
        }
        assert_eq!(counts.0 + counts.1, 626);
        assert!(counts.1 > 0, "some cases have no query");
    });
}

#[test]
fn every_generated_query_is_read() {
    with_a_stack(|| {
        let generated = file("generated.json");
        let cases = generated["cases"].as_array().expect("an array");
        assert_eq!(cases.len(), 400);
        for case in cases {
            let query = case["query"].as_str().expect("a text");
            assert!(!is_all(query), "{query}");
            if let Err(error) = compile(query) {
                panic!("{query}: {error:?}");
            }
        }
    });
}

#[test]
fn a_place_has_a_line_and_a_column() {
    for (text, at, expected) in [
        ("", 0, (1, 1)),
        ("abc", 0, (1, 1)),
        ("abc", 2, (1, 3)),
        ("abc", 3, (1, 4)),
        ("a\nbc", 1, (1, 2)),
        ("a\nbc", 2, (2, 1)),
        ("a\nbc", 4, (2, 3)),
        ("a\n\nb", 2, (2, 1)),
        ("a\n\nb", 3, (3, 1)),
        ("a\n", 2, (2, 1)),
        // The `\r` belongs to its line, and one by itself ends none.
        ("a\r\nb", 1, (1, 2)),
        ("a\r\nb", 2, (1, 3)),
        ("a\r\nb", 3, (2, 1)),
        ("a\rb", 2, (1, 3)),
        // UTF-16 units, here and in the place.
        ("😀b", 2, (1, 3)),
        ("é\n😀b", 4, (2, 3)),
        // Inside of a character, and behind the text.
        ("😀b", 1, (1, 2)),
        ("a\nb", 9, (2, 2)),
    ] {
        assert_eq!(line_and_column(text, at), expected, "{text:?} at {at}");
    }
}

#[test]
fn the_columns_of_the_cases() {
    with_a_stack(|| {
        let mut count = 0;
        for (at, case) in cases().iter().enumerate() {
            let Some(expected) = case.get("columns") else {
                continue;
            };
            count += 1;
            let query = read(case).expect("a query").expect("it is read");
            let columns = query.columns().expect("it has columns");
            let names: Vec<_> = columns.iter().map(|column| column.name()).collect();
            assert_eq!(
                Value::from(names),
                *expected,
                "case {at}: {}",
                case["query"]
            );
        }
        assert!(count > 0, "some cases tell their columns");
    });
}
