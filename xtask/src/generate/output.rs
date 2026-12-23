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

/// Writes `count` records of a data set and returns what it wrote.
pub fn write(dataset: Dataset, seed: u64, count: u64, out: &mut impl Write) -> io::Result<Tally> {
    let document = dataset.is_document();
    let mut tally = Tally::default();
    let mut text = String::new(); // one record; its space is used again
    if document {
        let head = head(count);
        out.write_all(head.as_bytes())?;
        tally.bytes += head.len() as u64;
    }
    for index in 0..count {
        text.clear();
        let marks = dataset.record(seed, index, &mut text);
        if document && index + 1 < count {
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
