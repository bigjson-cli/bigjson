//! `document`: a container over the bytes against itself and against `serde_json`.

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Place, Query, Record};
use bigjson_core::doc::{Containers, draw};
use bigjson_core::error::Error;

/// A sentence of the oracle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Document {
    /// A container over the bytes is indexed.
    Indexed,
    /// All its records, asked 7 at a time, are as many as `progress().records`: forwards.
    Forwards,
    /// The same backwards.
    Backwards,
    /// Each record can be drawn.
    Drawn,
    /// A valid list has as many records as `serde_json` finds.
    AsSerde,
    /// A valid list has no syntax error.
    NoSyntaxError,
}

/// How many records one question asks for.
const AT_ONCE: usize = 7;

pub fn document(data: &[u8]) {
    document_with(data, None);
}

pub fn document_with(data: &[u8], fault: Option<Document>) {
    let container = Containers::new()
        .document(Arc::new(data.to_vec()), 0)
        .expect("the container is indexed: it does not open");
    let indexed = container.index(&Cancel::new());
    let progress = container.progress();
    assert!(
        indexed.is_ok() && progress.done && fault != Some(Document::Indexed),
        "the container is indexed: {indexed:?}, {progress:?}"
    );

    let mut forwards = all(&*container, Direction::Forward, data.len());
    if fault == Some(Document::Forwards) {
        forwards.pop();
    }
    assert_eq!(
        forwards.len() as u64,
        progress.records,
        "all records forwards"
    );
    let mut backwards = all(&*container, Direction::Backward, data.len());
    if fault == Some(Document::Backwards) {
        backwards.pop();
    }
    assert_eq!(backwards, forwards, "all records backwards");

    for record in &forwards {
        for whole in [false, true] {
            let mut drawn = draw(&*container, record, whole);
            if fault == Some(Document::Drawn) {
                drawn = Err(Error::Changed);
            }
            assert!(drawn.is_ok(), "each record is drawn: {drawn:?}, {record:?}");
        }
    }

    if let Ok(serde_json::Value::Array(items)) = serde_json::from_slice(data) {
        let found = items.len() + usize::from(fault == Some(Document::AsSerde));
        assert_eq!(
            forwards.len(),
            found,
            "a list has the records of serde_json"
        );
        let error = container.syntax_error();
        assert!(
            error.is_none() && fault != Some(Document::NoSyntaxError),
            "a valid list has no syntax error: {error:?}"
        );
    }
}

/// The records from one end to the other, in file order.
fn all(container: &dyn Container, direction: Direction, size: usize) -> Vec<Record> {
    let is_forward = direction == Direction::Forward;
    let mut query = Query {
        from: Place::Offset(if is_forward { 0 } else { u64::MAX }),
        direction,
        count: AT_ONCE,
        inclusive: true,
    };
    let mut pages = Vec::new();
    let mut found_so_far = 0;
    loop {
        let found = container
            .records(&query, &Cancel::new())
            .expect("all records: a question is refused");
        assert_ne!(found.end, End::Pending, "all records: pending when done");
        let next = if is_forward {
            found.records.last()
        } else {
            found.records.first()
        };
        let Some(next) = next else {
            assert_eq!(found.end, End::End, "all records: an empty answer");
            break;
        };
        query.from = Place::Record(next.start);
        query.inclusive = false;
        // A record has at least one byte, so more than that would not end.
        found_so_far += found.records.len();
        assert!(found_so_far <= size + 1, "all records: they do not end");
        let is_end = found.end == End::End;
        pages.push(found.records);
        if is_end {
            break;
        }
    }
    if !is_forward {
        pages.reverse();
    }
    pages.concat()
}
