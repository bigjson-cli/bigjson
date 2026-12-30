//! How fast records are checked against a schema, on one thread. The design spec sets no
//! goal; the trial of phase 4 had 147 to 173 MB/s.
//!
//! The records are in memory already, so this is the speed of the engine alone.
//! `BIGJSON_BENCH_FILE` names a file that `cargo xtask gen events --size 20MB` has written:
//! its first 60,000 lines are checked. Without it lines like those are made.

use std::fmt::Write as _;
use std::hint::black_box;
use std::thread;
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::STACK_BYTES;
use bigjson_core::schema::{Checked, Schema};
use criterion::{Criterion, Throughput};
use serde_json::{Value, json};

const RECORDS: usize = 60_000;

/// What bigjson infers from the events: each field with its type, and most of them required.
fn inferred(latency: &Value) -> Value {
    let text = json!({ "type": "string" });
    let whole = json!({ "type": "integer" });
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "properties": {
            "ts": { "type": "string", "format": "date-time" },
            "level": { "type": "string", "enum": ["info", "warn", "error", "debug"] },
            "service": {
                "type": "string",
                "enum": ["api", "auth", "billing", "search", "worker"]
            },
            "method": { "type": "string", "enum": ["GET", "POST", "PUT", "DELETE", "PATCH"] },
            "path": text,
            "status": whole,
            "latency_ms": latency,
            "bytes": whole,
            "user": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "format": "uuid" },
                    "email": { "type": "string", "format": "email" },
                    "plan": {
                        "type": ["string", "null"], "enum": ["free", "pro", "team", null]
                    }
                },
                "required": ["email", "plan"]
            },
            "trace_id": text,
            "tags": { "type": "array", "items": text },
            "items": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": { "sku": text, "qty": whole, "price": { "type": "number" } },
                    "required": ["sku", "qty", "price"]
                }
            },
            "error": {
                "type": "object",
                "properties": { "code": text, "message": text },
                "required": ["code", "message"]
            },
            "msg": text
        },
        "required": [
            "ts", "level", "service", "method", "path", "status", "latency_ms", "bytes", "user",
            "tags", "msg"
        ]
    })
}

/// A line of about 330 bytes, as an event has.
fn event(number: usize) -> String {
    let mixed = number.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let level = ["info", "info", "info", "warn", "error", "debug"][mixed % 6];
    let mut line = format!(
        "{{\"ts\":\"2026-12-{:02}T{:02}:{:02}:{:02}.{:03}Z\",\"level\":\"{level}\",\
         \"service\":\"{}\",\"method\":\"GET\",\"path\":\"/v1/orders/{}\",\"status\":200,\
         \"latency_ms\":{},\"bytes\":{},\"user\":{{\
         \"id\":\"123e4567-e89b-12d3-a456-{:012x}\",\"email\":\"user{}@example.com\",\
         \"plan\":\"free\"}},\"trace_id\":\"{mixed:016x}\",\"tags\":[\"web\",\"beta\"]",
        1 + number % 28,
        number % 24,
        number / 24 % 60,
        number / 7 % 60,
        number % 1_000,
        ["api", "auth", "billing", "search"][mixed / 8 % 4],
        1_000 + mixed % 99_000,
        1 + mixed % 3_000,
        mixed % 90_000,
        number % (1 << 40),
        mixed % 20_000,
    );
    if number.is_multiple_of(10) {
        let _ = write!(
            line,
            r#","items":[{{"sku":"A-{}","qty":2,"price":12.5}}]"#,
            mixed % 400
        );
    }
    line + r#","msg":"request done, all is well"}"#
}

fn events() -> Vec<String> {
    match std::env::var_os("BIGJSON_BENCH_FILE") {
        Some(file) => {
            let text = std::fs::read_to_string(file).expect("the file can be read");
            text.lines().take(RECORDS).map(str::to_owned).collect()
        }
        None => (0..RECORDS).map(event).collect(),
    }
}

/// 200 keys, each with a type and a rule of its own.
fn wide_schema() -> Value {
    let keys = (0..200).map(|number| {
        let rule = match number % 4 {
            0 => json!({ "type": "integer", "minimum": 0 }),
            1 => json!({ "type": "string", "maxLength": 40 }),
            2 => json!({ "type": "boolean" }),
            _ => json!({ "type": "number", "maximum": 1e9 }),
        };
        (format!("field_{number}"), rule)
    });
    let properties: serde_json::Map<String, Value> = keys.collect();
    let required: Vec<&String> = properties.keys().take(100).collect();
    json!({ "type": "object", "required": required, "properties": properties })
}

fn wide_record(number: usize) -> String {
    let fields = (0..200).map(|field| {
        let value = number * 31 + field * 7;
        match field % 4 {
            0 => format!(r#""field_{field}":{value}"#),
            1 => format!(r#""field_{field}":"text {value}""#),
            2 => format!(r#""field_{field}":{}"#, value.is_multiple_of(2)),
            _ => format!(r#""field_{field}":{value}.25"#),
        }
    });
    format!("{{{}}}", fields.collect::<Vec<_>>().join(","))
}

fn counted(schema: &Schema, records: &[String]) -> [usize; 3] {
    let cancel = Cancel::new();
    let mut counts = [0; 3];
    for record in records {
        let said = schema.check(record.as_bytes(), &cancel);
        counts[match said.expect("nobody stops it") {
            Checked::Fits => 0,
            Checked::Breaks(_) => 1,
            _ => 2,
        }] += 1;
    }
    counts
}

fn benches(criterion: &mut Criterion) {
    let events = events();
    let wide: Vec<String> = (0..2_000).map(wide_record).collect();
    let numbers: Vec<String> = (0..60_000)
        .map(|n| format!("{{\"n\":{}}}", n % 1_500))
        .collect();
    let choices: Vec<usize> = (0..1_000).collect();
    let texts: Vec<String> = (0..1_000).map(|n| format!("a word {n}")).collect();
    let words: Vec<String> = (0..60_000)
        .map(|n| format!("{{\"n\":\"a word {}\"}}", n % 1_500))
        .collect();
    let loose = json!({ "type": ["integer", "string"] });
    let whole = json!({ "type": "integer" });
    let text = json!({ "type": "string" });
    let runs: [(&str, Value, &[String]); 7] = [
        ("inferred schema", inferred(&whole), &events),
        ("inferred schema, nearly all fit", inferred(&loose), &events),
        ("inferred schema, all break", inferred(&text), &events),
        ("an empty schema", json!({}), &events),
        (
            "enum of 1,000 numbers",
            json!({ "properties": { "n": { "enum": choices } } }),
            &numbers,
        ),
        (
            "enum of 1,000 texts",
            json!({ "properties": { "n": { "enum": texts } } }),
            &words,
        ),
        ("200 keys", wide_schema(), &wide),
    ];
    let mut group = criterion.benchmark_group("schema");
    group
        .sample_size(10)
        .warm_up_time(Duration::from_millis(500))
        .measurement_time(Duration::from_secs(3));
    for (name, schema, records) in &runs {
        let schema = Schema::read(&schema.to_string()).expect("a schema");
        let bytes: usize = records.iter().map(String::len).sum();
        println!(
            "{name}: {} records of {bytes} bytes, fits, breaks, else: {:?}",
            records.len(),
            counted(&schema, records)
        );
        group.throughput(Throughput::Bytes(bytes as u64));
        group.bench_function(*name, |bencher| {
            bencher.iter(|| counted(&schema, black_box(records)));
        });
    }
    group.finish();
}

/// On a thread with the stack that a check needs.
fn main() {
    let thread = thread::Builder::new().stack_size(STACK_BYTES);
    let run = || {
        let mut criterion = Criterion::default().configure_from_args();
        benches(&mut criterion);
        criterion.final_summary();
    };
    let done = thread.spawn(run).expect("a thread").join();
    done.expect("it ends");
}
