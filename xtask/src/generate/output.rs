//! Lays the records out in a file.
//!
//! A JSONL file has one record on each line, and every line ends with `\n`.
//!
//! The `orders` document is one JSON object with one order on each line:
//!
//! ```text
//! {"generated_at":"2026-12-20T02:15:00Z",
//! "meta":{"source":"shop-db","currency":"USD","count":2,"schema_version":3},
//! "orders":[
//! {"id":700000,...},
//! {"id":700001,...}
//! ]}
//! ```
//!
//! With `--size`, records are added until the file is at least that large. The
//! document names the number of its orders before the first one, so that number
//! is found first, by making the orders once without writing them.

use std::io::{self, Write};

use super::Dataset;
use super::report::Tally;

/// The end of the document.
const FOOT: &str = "]}\n";

/// The start of the document, up to the first order.
fn head(count: u64) -> String {
    format!(
        "{{\"generated_at\":\"2026-12-20T02:15:00Z\",\n\
         \"meta\":{{\"source\":\"shop-db\",\"currency\":\"USD\",\"count\":{count},\
         \"schema_version\":3}},\n\
         \"orders\":[\n"
    )
}

/// How much to write.
#[derive(Clone, Copy)]
pub enum Limit {
    /// This number of records.
    Records(u64),
    /// Whole records until the file has at least this number of bytes.
    Size(u64),
}

/// The number of orders of a document of at least `size` bytes.
fn orders_for(dataset: Dataset, seed: u64, size: u64) -> u64 {
    let mut count = 0;
    let mut records = 0; // the bytes of the orders without their line ends
    let mut text = String::new();
    loop {
        // A comma and a `\n` follow each order, but no comma the last one.
        let ends = (2 * count).max(1) - 1;
        let bytes = head(count).len() as u64 + records + ends + FOOT.len() as u64;
        if bytes >= size {
            return count;
        }
        text.clear();
        dataset.record(seed, count, &mut text);
        records += text.len() as u64;
        count += 1;
    }
}

/// Writes records of a data set and returns what it wrote.
pub fn write(dataset: Dataset, seed: u64, limit: Limit, out: &mut impl Write) -> io::Result<Tally> {
    let document = dataset.is_document();
    // The number of records, where it is known before the first one.
    let count = match limit {
        Limit::Records(count) => Some(count),
        Limit::Size(size) if document => Some(orders_for(dataset, seed, size)),
        Limit::Size(_) => None,
    };
    let mut tally = Tally::default();
    let mut text = String::new(); // one record; its space is used again
    if document {
        let head = head(count.unwrap_or_default());
        out.write_all(head.as_bytes())?;
        tally.bytes += head.len() as u64;
    }
    loop {
        let done = match (count, limit) {
            (Some(count), _) => tally.records >= count,
            (None, Limit::Size(size)) => tally.bytes >= size,
            (None, Limit::Records(_)) => true, // `count` holds this number
        };
        if done {
            break;
        }
        text.clear();
        let marks = dataset.record(seed, tally.records, &mut text);
        if document && Some(tally.records + 1) != count {
            text.push(',');
        }
        text.push('\n');
        out.write_all(text.as_bytes())?;
        tally.bytes += text.len() as u64;
        tally.add(marks);
    }
    if document {
        out.write_all(FOOT.as_bytes())?;
        tally.bytes += FOOT.len() as u64;
    }
    Ok(tally)
}
