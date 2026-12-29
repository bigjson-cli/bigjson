//! How fast records are tested, on one thread. The goal is at least 300 MB a
//! second with a condition on two fields (design spec, section 18).
//!
//! The records are in memory already, so this is the speed of the engine alone.

use std::fmt::Write as _;
use std::hint::black_box;
use std::time::Duration;

use bigjson_core::cond::{Content, Subject, compile};
use bigjson_core::truth::Truth;
use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion, Throughput, criterion_group, criterion_main};

/// Different records, so that the processor cannot learn one by heart.
const RECORDS: usize = 2_000;
const FIELDS: usize = 40;

/// 40 short fields: numbers, texts and booleans.
fn wide(number: usize) -> String {
    let mut record = String::from("{");
    for field in 0..FIELDS {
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

/// 40 fields in 4 objects, two levels down.
fn nested(number: usize) -> String {
    let mut record = format!(r#"{{"id":{number}"#);
    for group in 0..4 {
        let _ = write!(record, r#","group_{group}":{{"inner":{{"#);
        for field in 0..FIELDS / 4 {
            let comma = if field == 0 { "" } else { "," };
            let value = number * 31 + field * 7;
            let _ = write!(record, r#"{comma}"field_{field}":{value}"#);
        }
        record.push_str("}}");
    }
    record.push('}');
    record
}

fn small(number: usize) -> String {
    format!(r#"{{"a":{number},"b":"text {number}","c":[1,2,3]}}"#)
}

/// An array of 5 items.
fn order(number: usize) -> String {
    let items: Vec<_> = (0..5)
        .map(|item| {
            let price = number % 90 + item;
            format!(r#"{{"sku":"part-{number}-{item}","qty":{item},"price":{price}.5}}"#)
        })
        .collect();
    format!(
        r#"{{"id":{number},"customer":"c-{number}","items":[{}]}}"#,
        items.join(",")
    )
}

/// The name of a field of [`wide`].
fn field(at: usize) -> String {
    let name = ["field", "name", "flag", "ratio"][at % 4];
    format!("{name}_{at}")
}

/// A condition on `count` fields, spread over the record, that reads them all.
fn on_fields(count: usize) -> String {
    let parts: Vec<_> = (0..count)
        .map(|at| format!("{} == -1", field(at * FIELDS / count + 1)))
        .collect();
    parts.join(" or ")
}

fn on_nested_fields() -> String {
    let parts: Vec<_> = (0..10)
        .map(|at| format!("group_{}.inner.field_{at} == -1", at % 4))
        .collect();
    parts.join(" or ")
}

fn group<'a>(criterion: &'a mut Criterion, name: &str) -> BenchmarkGroup<'a, WallTime> {
    let mut group = criterion.benchmark_group(name);
    group
        .sample_size(20)
        .warm_up_time(Duration::from_millis(500))
        .measurement_time(Duration::from_millis(1_500));
    group
}

/// The same with records left out that cannot match. The first line shows what
/// that costs when it never helps: compare it with `test/wide/text in all`.
fn skip_records(criterion: &mut Criterion) {
    let records: Vec<_> = (0..RECORDS).map(wide).collect();
    let bytes = records.iter().map(String::len).sum::<usize>();
    let mut group = group(criterion, "skip");
    group.throughput(Throughput::BytesDecimal(bytes as u64));
    for (name, condition) in [
        ("wide/text in all", "name_21 == \"text\""),
        ("wide/text in none", "name_21 == \"gone\""),
        (
            "wide/8 texts in none",
            r#""s1" or "s2" or "s3" or "s4" or "s5" or "s6" or "s7" or "s8""#,
        ),
    ] {
        let condition = compile(condition).expect("it compiles");
        group.bench_function(name, |bencher| {
            bencher.iter(|| {
                for record in &records {
                    let text = black_box(record.as_bytes());
                    let matches = !condition.cannot_match(text)
                        && condition.test(&Subject {
                            content: Content::Text(text),
                            number: None,
                            key: None,
                        }) == Truth::True;
                    assert!(!matches, "no record matches");
                }
            });
        });
    }
    group.finish();
}

fn test_records(criterion: &mut Criterion) {
    let make = |record: fn(usize) -> String| -> Vec<String> { (0..RECORDS).map(record).collect() };
    let (wide, nested, small, orders) = (make(wide), make(nested), make(small), make(order));
    let cases = [
        ("small/a", &small, ".a == -1".to_owned()),
        ("wide/1 field", &wide, on_fields(1)),
        ("wide/2 fields", &wide, on_fields(2)),
        ("wide/5 fields", &wide, on_fields(5)),
        ("wide/10 fields", &wide, on_fields(10)),
        (
            "nested/3 levels",
            &nested,
            "group_2.inner.field_5 == -1".to_owned(),
        ),
        ("nested/10 fields", &nested, on_nested_fields()),
        (
            "items/any fan",
            &orders,
            "any(items[*], price > 1000)".to_owned(),
        ),
        (
            "items/any 2 fields",
            &orders,
            "any(items, qty > 1000 and price > 5)".to_owned(),
        ),
        ("items/fan", &orders, "items[*].price > 1000".to_owned()),
        (
            "items/any text",
            &orders,
            "any(items, sku == \"x\")".to_owned(),
        ),
        // The same with a field of the record: it is read once for all items.
        (
            "items/any of the record",
            &orders,
            "any(items, sku == $record.customer)".to_owned(),
        ),
        ("wide/search", &wide, "\"not there\"".to_owned()),
        ("wide/regex", &wide, "name_21 matches /x[0-9]+$/".to_owned()),
        ("wide/regex search", &wide, "/x[0-9]+y/".to_owned()),
        // The text is in every record, but nowhere the whole value.
        ("wide/text in all", &wide, "name_21 == \"text\"".to_owned()),
    ];

    let mut group = group(criterion, "test");
    for (name, records, condition) in &cases {
        let condition = compile(condition).expect("it compiles");
        let bytes = records.iter().map(String::len).sum::<usize>();
        group.throughput(Throughput::BytesDecimal(bytes as u64));
        group.bench_function(*name, |bencher| {
            bencher.iter(|| {
                for (number, record) in records.iter().enumerate() {
                    let truth = condition.test(&Subject {
                        content: Content::Text(black_box(record.as_bytes())),
                        number: Some(number as u64 + 1),
                        key: None,
                    });
                    assert_eq!(truth, Truth::False, "no record matches");
                }
            });
        });
    }
    group.finish();
}

criterion_group!(benches, test_records, skip_records);
criterion_main!(benches);
