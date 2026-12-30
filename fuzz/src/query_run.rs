//! `query_run`: a query on one record. The input is the query, byte 0, the record.

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::pass::Candidate;
use bigjson_core::query::{Outputs, compile};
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
    /// The same query with `.map(r => r)` more compiles.
    Longer,
    /// And has the same outputs.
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
    let Some(outputs) = maker(text) else { return };
    let (made, mut out) = run(&outputs, record);
    if fault == Some(QueryRun::Valid) {
        out.extend_from_slice(b"{\n");
    }
    // A record that gives no outputs leaves nothing to look at.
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

    let (made_again, mut again) = run(&outputs, record);
    if fault == Some(QueryRun::Twice) {
        again.push(b' ');
    }
    assert_eq!((made, &out), (made_again, &again), "twice the same bytes");

    // On a line of its own, so that a comment at the end does not take it.
    let longer = maker(&format!("{text}\n.map(r => r)"))
        .filter(|_| fault != Some(QueryRun::Longer))
        .expect("the longer query compiles");
    let (made_longer, mut out_longer) = run(&longer, record);
    if made_longer == Made::Failed
        && matches!(made, Made::Outputs(_))
        && is_near_limit(text, record)
    {
        // One more map is more work, and there is a limit for that.
        return;
    }
    if fault == Some(QueryRun::Map) {
        out_longer.push(b' ');
    }
    assert!(
        made == made_longer && out == out_longer,
        "one more map changes nothing: {made:?} and {made_longer:?}"
    );
}

/// Whether the work of a query is near the limit for one record: sixteen times as much is
/// above it.
fn is_near_limit(text: &str, record: &[u8]) -> bool {
    let copies = vec!["r"; 16].join(", ");
    let more = text.replacen('$', &format!("$.flatMap(r => [{copies}])"), 1);
    // Such a text can be none, when the first `$` stands in a comment.
    maker(&more).is_none_or(|more| run(&more, record).0 == Made::Failed)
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
