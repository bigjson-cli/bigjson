//! What an export is asked for when there are pending changes: the rows of a list that has
//! them, by a plain loop, and a list whose changes are all somewhere else.

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Chunk, Container, Record};
use bigjson_core::error::Error;
use bigjson_core::overlay::{Inserted, Laid, Look, Mark, Marks, Now};
use bigjson_core::rows::{Row, RowOf, RowsInOrder};
use bigjson_core::scan::decode_string;
use bigjson_core::source::ReadAt;
use bigjson_core::span::Span;

use super::all;

/// Rows, a few at a time.
pub struct Rows(Vec<Vec<Row>>);

impl Rows {
    pub fn of(rows: &[Row], at_once: usize) -> Self {
        let mut parts: Vec<Vec<Row>> = rows.chunks(at_once).map(<[Row]>::to_vec).collect();
        parts.reverse();
        Self(parts)
    }
}

impl RowsInOrder for Rows {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Vec<Row>>, Error> {
        Ok(self.0.pop())
    }
}

/// Changes of other lists of the file: nothing is touched here, and nobody knows it before he
/// asks.
pub struct Elsewhere;

impl Laid for Elsewhere {
    fn is_empty(&self) -> bool {
        false
    }

    fn marks(&self, _: &Chunk, _: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
        Ok(None)
    }

    fn now(&self, _: &Record, _: Look, _: &Cancel) -> Result<Option<Now>, Error> {
        Ok(None)
    }

    fn inserted(&self, _: &Cancel) -> Result<&[Inserted], Error> {
        Ok(&[])
    }

    fn deleted(&self) -> u64 {
        0
    }
}

/// A row and what stands there.
pub struct Shown {
    pub row: Row,
    /// `None` for a new record.
    pub number: Option<u64>,
    pub key: Option<String>,
    pub text: Vec<u8>,
}

impl Shown {
    pub fn is_deleted(&self) -> bool {
        self.row.mark == Some(Mark::Deleted)
    }
}

/// All rows of a list as they stand on the screen, those marked deleted too.
pub fn shown(container: &dyn Container, laid: &dyn Laid) -> Vec<Shown> {
    let cancel = Cancel::new();
    let bytes = container.bytes();
    let read = |text: &dyn ReadAt, span| text.read_span(span).expect("it reads");
    let new_after = |after: Option<u64>| {
        let new = laid.inserted(&cancel).expect("it reads");
        let new = new.iter().filter(move |new| new.after == after);
        new.map(|new| Shown {
            row: Row {
                of: RowOf::New(new.clone()),
                mark: Some(Mark::Inserted),
                is_kept: false,
            },
            number: None,
            key: None,
            text: new.text.to_vec(),
        })
    };
    let mut rows: Vec<Shown> = new_after(None).collect();
    for (record, number) in all(container).into_iter().zip(1..) {
        let now = laid.now(&record, Look::Whole, &cancel).expect("it reads");
        let key = record.key.map(|key| read(&*bytes, key));
        let key = key.map(|key| decode_string(&key).into_owned());
        let text = match &now {
            Some(now) => read(&now.text, Span::new(0, now.text.size())),
            None => read(&*bytes, record.text().expect("it has an end")),
        };
        rows.push(Shown {
            row: Row {
                of: RowOf::File(record),
                mark: now.as_ref().map(|now| now.mark),
                is_kept: false,
            },
            number: Some(number),
            key: now.and_then(|now| now.key).or(key),
            text,
        });
        rows.extend(new_after(Some(record.start)));
    }
    rows
}

/// Only the rows.
pub fn rows_of(shown: &[Shown]) -> Vec<Row> {
    shown.iter().map(|shown| shown.row.clone()).collect()
}
