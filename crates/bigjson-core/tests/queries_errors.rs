//! The cases of the query language (Queries reference, section 17), as far as reading a
//! query goes: which text is one, what is wrong with the others, and which columns a table
//! has.

use std::fs;
use std::path::PathBuf;
use std::thread;

use bigjson_core::cond::STACK_BYTES;
use bigjson_core::query::{Query, QueryError, compile, is_all};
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
