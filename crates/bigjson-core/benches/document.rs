//! How fast a single JSON document is read, on one thread: its index, and a walk
//! over its records as a filter makes it. The goal for the index is 0.6 GB a
//! second (plan of phase 5, decision 12).
//!
//! The documents are in memory already, so this is the speed of bigjson alone.

use std::fmt::Write as _;
use std::hint::black_box;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, LongRecords, Walk};
use bigjson_core::doc::Containers;
use bigjson_core::limits::MIB;
use criterion::{Criterion, Throughput, criterion_group, criterion_main};

const DOCUMENT_BYTES: u64 = 64 * MIB;
/// Different records, so that the processor cannot learn one by heart.
const RECORDS: usize = 2_000;

/// As `cargo xtask gen --only orders` writes them: names, short texts, objects
/// in objects.
fn order(number: usize) -> String {
    let lines: Vec<_> = (0..=number * 7 % 4)
        .map(|line| {
            let (sku, qty) = (number * 31 + line, 1 + line % 3);
            let name = &"Desk lamp, adjustable arm, white"[..12 + (number + line) % 20];
            format!(r#"{{"sku":"SKU-{sku}","name":"{name}","qty":{qty},"unit_price":{qty}9.95}}"#)
        })
        .collect();
    let notes = match number % 7 {
        0 => "\"Leave it at the door \u{2013} thank you\"".to_owned(),
        _ => "null".to_owned(),
    };
    let id = 700_000 + number;
    let customer = number * 7_919 % 48_210;
    let (minute, second) = (number / 60 % 60, number % 60);
    let status = ["shipped", "paid", "cancelled", "refunded"][number * 5 % 4];
    let lines = lines.join(",");
    format!(
        r#"{{"id":{id},"created_at":"2026-01-01T07:{minute:02}:{second:02}.480Z","customer":{{"id":{customer},"name":"Customer {customer}","country":"DE"}},"status":"{status}","total":{number}.95,"currency":"USD","lines":[{lines}],"shipping":{{"method":"standard","address":{{"city":"Leipzig","country":"DE","zip":"04109"}}}},"notes":{notes}}}"#
    )
}

/// 40 short fields: numbers, texts and booleans.
fn wide(number: usize) -> String {
    let mut record = String::from("{");
    for field in 0..40 {
        let value = number * 31 + field * 7;
        let comma = if field == 0 { "" } else { "," };
        let _ = match field % 4 {
            0 => write!(record, r#"{comma}"field_{field}":{value}"#),
            1 => write!(record, r#"{comma}"name_{field}":"text {value}""#),
            2 => write!(
                record,
                r#"{comma}"flag_{field}":{}"#,
                value.is_multiple_of(2)
            ),
            _ => write!(record, r#"{comma}"ratio_{field}":{value}.25"#),
        };
    }
    record.push('}');
    record
}

/// 24 levels.
fn deep(number: usize) -> String {
    let levels = 12;
    let (open, close) = (r#"{"in":["#.repeat(levels), "]}".repeat(levels));
    format!("{open}{number}{close}")
}

/// One text of some KiB, with an escape now and then.
fn long_text(number: usize) -> String {
    let text = "It was a bright cold day, and the clocks were striking.\\n ";
    format!(
        r#"{{"id":{number},"text":"{}"}}"#,
        text.repeat(20 + number % 60)
    )
}

fn numbers(number: usize) -> String {
    let items: Vec<_> = (0..30)
        .map(|item| {
            let value = (number * 7_919 + item * 104_729) % 1_000_000;
            match item % 3 {
                0 => format!("{value}"),
                1 => format!("-{}.{value}", value % 100),
                _ => format!("{}", value % 10),
            }
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// A list with these records again and again, one on each line.
fn document(record: fn(usize) -> String) -> Vec<u8> {
    let records: Vec<_> = (0..RECORDS).map(record).collect();
    let mut text = String::from("[\n");
    for record in records.iter().cycle() {
        text.push_str(record);
        if text.len() as u64 >= DOCUMENT_BYTES {
            break;
        }
        text.push_str(",\n");
    }
    text.push_str("\n]\n");
    text.into_bytes()
}

fn indexed(bytes: &Arc<Vec<u8>>) -> Arc<dyn Container> {
    let list = Containers::new()
        .document(Arc::clone(bytes) as _, 0)
        .expect("it opens");
    list.index(&Cancel::new()).expect("it reads");
    assert!(list.syntax_error().is_none(), "the document is valid");
    list
}

fn walk(list: &dyn Container) -> u64 {
    let (cancel, alone) = (Cancel::new(), Mutex::new(()));
    let long = LongRecords::default();
    let how = Walk {
        cancel: &cancel,
        alone: &alone,
        long: &long,
    };
    let mut records = 0;
    for index in 0..list.chunks().known {
        let chunk = list.chunk(index).expect("the chunk is known");
        let count = list.walk(&chunk, how, &mut |walked| {
            black_box(walked.text);
            Ok(())
        });
        records += u64::from(count.expect("it reads"));
    }
    records
}

fn documents(criterion: &mut Criterion) {
    for (name, record) in [
        ("orders", order as fn(usize) -> String),
        ("wide", wide),
        ("deep", deep),
        ("long texts", long_text),
        ("numbers", numbers),
    ] {
        let bytes = Arc::new(document(record));
        let mut group = criterion.benchmark_group("document");
        group
            .sample_size(10)
            .warm_up_time(Duration::from_millis(500))
            .measurement_time(Duration::from_secs(2))
            .throughput(Throughput::BytesDecimal(bytes.len() as u64));
        group.bench_function(format!("index/{name}"), |bencher| {
            bencher.iter(|| black_box(indexed(&bytes)));
        });
        let list = indexed(&bytes);
        let records = list.progress().records;
        group.bench_function(format!("walk/{name}"), |bencher| {
            bencher.iter(|| assert_eq!(walk(&*list), records));
        });
        group.finish();
    }
}

criterion_group!(benches, documents);
criterion_main!(benches);
