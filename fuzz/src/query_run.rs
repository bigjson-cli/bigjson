//! `query_run`: a query on one record. The input is the query, byte 0, the record.

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::pass::Candidate;
use bigjson_core::query::{Outputs, compile, is_all};
use bigjson_core::save::{Made, Maker};
use bigjson_core::scan::validate;
use bigjson_core::table::{Form, Format, Missing};

/// A sentence of the oracle. That nothing panics has none: the fuzzer sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryRun {
    /// Each output is valid JSON.
    Valid,
    /// Twice the same bytes.
    Twice,
    /// A query that ends in `.map(r => r)` more has the same outputs.
    Map,
}

pub fn query_run(data: &[u8]) {
    query_run_with(data, None);
}

pub fn query_run_with(data: &[u8], fault: Option<QueryRun>) {
    let Some(at) = data.iter().position(|&byte| byte == 0) else {
        return;
    };
    let (Ok(text), record) = (std::str::from_utf8(&data[..at]), &data[at + 1..]) else {
        return;
    };
    if is_all(text) {
        return;
    }
    let Some(outputs) = maker(text) else { return };
    let (made, mut out) = run(&outputs, record);
    if fault == Some(QueryRun::Valid) {
        out.extend_from_slice(b"{\n");
    }
    if matches!(made, Made::Outputs(_)) {
        let lines = out.split(|&byte| byte == b'\n');
        // The last line end leaves an empty piece behind it.
        let count = lines.clone().count() - 1;
        for line in lines.take(count) {
            let found = validate(line);
            assert!(
                found.is_ok(),
                "an output is valid JSON: {found:?} in {:?}",
                String::from_utf8_lossy(line)
            );
        }
        assert!(
            out.is_empty() || out.ends_with(b"\n"),
            "an output is valid JSON: the last one has no line end"
        );
    } else {
        out.clear();
    }

    let (made_again, mut again) = run(&outputs, record);
    if fault == Some(QueryRun::Twice) {
        again.push(b' ');
    }
    assert_eq!((made, &out), (made_again, &again), "twice the same bytes");

    // On a line of its own, so that a comment at the end does not take it.
    let Some(longer) = maker(&format!("{text}\n.map(r => r)")) else {
        return;
    };
    let (made_longer, mut longer) = run(&longer, record);
    if fault == Some(QueryRun::Map) {
        longer.push(b' ');
    }
    // One more step is more work, so only two runs that reached their end are compared.
    if matches!(made, Made::Outputs(_)) && matches!(made_longer, Made::Outputs(_)) {
        assert!(out == longer, "one more map changes nothing");
    }
}

fn maker(text: &str) -> Option<Outputs> {
    let query = compile(text).ok()?;
    // Told apart from `null`.
    let missing = Missing::write("\"?\"").expect("it is JSON");
    let form = Form::new(Format::Jsonl, missing, Vec::new());
    Some(Outputs::new(Arc::new(query), form))
}

fn run(outputs: &Outputs, record: &[u8]) -> (Made, Vec<u8>) {
    let candidate = Candidate {
        text: Some(record),
        bytes: record.len() as u64,
        number: Some(1),
        key: None,
    };
    let mut out = Vec::new();
    let made = outputs.make(&candidate, &mut out, &Cancel::new());
    (made.expect("nothing stops it"), out)
}
