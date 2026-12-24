//! How fast a condition is decided from the columns of one chunk, on one thread. The
//! goals are 50 microseconds for a chunk with 4 different values, and 2 milliseconds
//! for one with 12,000 different numbers (plan of phase 2x, package a).
//!
//! `decide` has the parts in memory. `read` also makes them from their bytes, as an
//! index does that was just read from the disk.

use std::fmt::Write as _;
use std::hint::black_box;
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::column::{Column, ColumnBuilder, RecordState, Records, Summary};
use bigjson_core::cond::{ChunkColumns, compile, field_path};
use bigjson_core::error::Error;
use bigjson_core::kind::ValueKind;
use criterion::{Criterion, criterion_group, criterion_main};

/// As many as a chunk of `events` has.
const RECORDS: usize = 12_000;

/// The fields of the chunk, with the kind of their values. The first of each pair of
/// fields has 4 different values, the second one a new one in each record.
const FIELDS: [(&str, ValueKind); 7] = [
    ("level", ValueKind::String),
    ("trace", ValueKind::String),
    ("status", ValueKind::Number),
    ("latency", ValueKind::Number),
    ("ts", ValueKind::String),
    ("tags", ValueKind::Array),
    ("items", ValueKind::Array),
];

fn value(field: &str, record: usize, text: &mut String) {
    text.clear();
    let few = record * 7 % 4;
    // Each number comes once, in no order.
    let many = record * 7_919 % RECORDS;
    let _ = match field {
        "level" => write!(text, "\"{}\"", ["debug", "info", "warn", "error"][few]),
        "trace" => write!(
            text,
            "\"{:016x}\"",
            (many as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ),
        "status" => write!(text, "{}", [200, 301, 404, 500][few]),
        "latency" => write!(text, "{}.{}", many, many % 10),
        "ts" => write!(
            text,
            "\"2026-12-15T{:02}:{:02}:{:02}.{:03}Z\"",
            many / 3_600,
            many / 60 % 60,
            many % 60,
            many % 1_000
        ),
        "tags" => write!(text, "[\"{}\",\"web\"]", ["a", "b", "mobile", "beta"][few]),
        _ => write!(text, "[{many},\"item {many}\"]"),
    };
}

struct InMemory {
    records: Records,
    columns: Vec<(Summary, Column)>,
}

/// The bytes of the parts, as they lie on the disk.
struct Bytes {
    records: Vec<u8>,
    columns: Vec<(Vec<u8>, Vec<u8>)>,
}

impl InMemory {
    fn new() -> Self {
        let mut records = Records::new(0);
        for record in 0..RECORDS {
            let size = 300 + record as u64 * 13 % 90;
            records.add(record as u64 * 400, size, RecordState::Valid);
        }
        let mut text = String::new();
        let columns = FIELDS.map(|(field, kind)| {
            let mut builder = ColumnBuilder::new();
            for record in 0..RECORDS {
                value(field, record, &mut text);
                builder.add(Some((kind, text.as_bytes())));
            }
            builder.finish()
        });
        Self {
            records,
            columns: columns.into(),
        }
    }

    fn to_bytes(&self) -> Bytes {
        let columns = self.columns.iter();
        Bytes {
            records: self.records.to_bytes(),
            columns: columns
                .map(|(summary, column)| (summary.to_bytes(), column.to_bytes()))
                .collect(),
        }
    }

    /// Only these fields. The others hold nothing, so they cost next to nothing.
    fn read(bytes: &Bytes, fields: &[usize]) -> Self {
        let records = Records::read(0, &bytes.records).expect("they are sound");
        let columns = bytes.columns.iter().enumerate();
        let columns = columns.map(|(field, (summary, column))| {
            if !fields.contains(&field) {
                return ColumnBuilder::new().finish();
            }
            let summary = Summary::read(summary).expect("they are sound");
            let column = Column::read(records.len(), column).expect("they are sound");
            (summary, column)
        });
        Self {
            columns: columns.collect(),
            records,
        }
    }
}

impl ChunkColumns for InMemory {
    fn records(&self) -> &Records {
        &self.records
    }

    fn first(&self) -> Option<u64> {
        Some(1)
    }

    fn summary(&self, field: usize) -> Result<Option<&Summary>, Error> {
        Ok(Some(&self.columns[field].0))
    }

    fn column(&self, field: usize) -> Result<Option<&Column>, Error> {
        Ok(Some(&self.columns[field].1))
    }
}

fn decide(criterion: &mut Criterion) {
    let chunk = InMemory::new();
    let bytes = chunk.to_bytes();
    let paths = FIELDS.map(|(field, _)| field_path(field).expect("it is a path"));
    let mut group = criterion.benchmark_group("columns");
    group
        .sample_size(20)
        .warm_up_time(Duration::from_millis(200))
        .measurement_time(Duration::from_millis(600));
    for (name, text, matches) in [
        ("4 texts/==", "level == \"error\"", 3_000),
        ("4 texts/!=", "level != \"info\"", 9_000),
        ("4 numbers/range", "status >= 400", 6_000),
        ("4 texts/matches", "level matches /^(warn|err)/", 6_000),
        ("4 lists/any", "any(tags, \"mob\")", 3_000),
        ("4 and 4/and", "level == \"error\" and status >= 500", 3_000),
        ("12000 texts/==", "trace == \"0000000000000000\"", 1),
        ("12000 texts/== absent", "trace == \"none\"", 0),
        ("12000 texts/!=", "trace != \"0000000000000000\"", 11_999),
        ("12000 numbers/==", "latency == 7.7", 1),
        ("12000 numbers/!=", "latency != 7.7", 11_999),
        ("12000 numbers/range", "latency > 6000", 5_999),
        (
            "12000 moments/range",
            "ts >= 2026-12-15T01:00 and ts < 2026-12-15T02:00",
            3_600,
        ),
        ("12000 texts/matches", "trace matches /^00/", 48),
        ("12000 lists/any", "any(items, . > 6000)", 5_999),
        (
            "12000 and 4/and",
            "latency > 6000 and level == \"error\"",
            1_500,
        ),
        (
            "12000 and 12000/and",
            "latency > 6000 and trace matches /^00/",
            24,
        ),
        ("12000 and 4/one test", "latency > status", 11_648),
        ("12000 numbers/$line", "latency > $line", 5_999),
    ] {
        let condition = compile(text).expect("it compiles");
        let plan = condition.plan(&paths).expect("it is served");
        let cancel = Cancel::new();
        let check = |chunk: &InMemory| {
            let decided = condition.on_columns(&plan, chunk, &cancel);
            let decided = decided.expect("nothing stops it");
            assert!(decided.open.iter().all(|&word| word == 0));
            let found: u32 = decided.matches.iter().map(|word| word.count_ones()).sum();
            assert_eq!(found, matches, "{text}");
        };
        group.bench_function(format!("{name}/decide"), |bencher| {
            bencher.iter(|| check(black_box(&chunk)));
        });
        group.bench_function(format!("{name}/read"), |bencher| {
            bencher.iter(|| check(&InMemory::read(black_box(&bytes), plan.fields())));
        });
    }
    group.finish();
    for ((field, _), (summary, column)) in FIELDS.iter().zip(&bytes.columns) {
        println!(
            "{field}: summary {} bytes, column {} bytes",
            summary.len(),
            column.len()
        );
    }
    println!("records: {} bytes", bytes.records.len());
}

criterion_group!(benches, decide);
criterion_main!(benches);
