//! How fast the field profile of a file is taken: of usual records, and of long ones, of
//! which it looks at the first 100,000 values and checks the rest.
//!
//! The file was just written, so the system reads it from its memory and not from the disk.
//! The profile runs on one core whatever the machine has, and its time depends on the sample
//! and not on the size of the file. So the numbers to compare are the times.

use std::hint::black_box;
use std::io::{BufWriter, Write};
use std::sync::Arc;
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::jsonl::Lines;
use bigjson_core::limits::MIB;
use bigjson_core::profile::profile;
use bigjson_core::source::SourceFile;
use criterion::{Criterion, criterion_group, criterion_main};
use tempfile::NamedTempFile;

/// A line of about 300 bytes, as a log of requests has them.
fn event(out: &mut dyn Write, number: u64) {
    let level = ["info", "info", "info", "warn", "error"][usize::from(number.to_le_bytes()[0]) % 5];
    let (second, latency) = (number % 60, number * 7919 % 4_000);
    let user = number * 31 % 10_000;
    writeln!(
        out,
        r#"{{"ts":"2026-12-01T00:00:{second:02}.000Z","level":"{level}","service":"search","method":"GET","path":"/v1/orders/{number}","status":200,"latency_ms":{latency},"user":{{"id":"{user}","email":"user{user}@example.com","plan":"free"}},"tags":["apac","mobile"],"items":[{{"sku":"NBK-{user:04}","qty":2,"price":12.8}}],"msg":"request completed"}}"#
    )
    .expect("it writes");
}

/// A line of many small items, of about `bytes` bytes.
fn long(out: &mut dyn Write, number: u64, bytes: u64) {
    write!(out, r#"{{"level":"info","id":{number},"items":["#).expect("it writes");
    // Each item has 80 bytes.
    for item in 0..bytes / 80 {
        let comma = if item == 0 { " " } else { "," };
        let (sku, price) = (item * 7919 % 10_000, 100 + item % 800);
        write!(
            out,
            r#"{comma}{{"sku":"NBK-{sku:04}","qty":{},"price":{price}.25,"tags":["a","b"],"note":"as usual"}}"#,
            10 + item % 50
        )
        .expect("it writes");
    }
    writeln!(out, "]}}").expect("it writes");
}

fn file(write: impl FnOnce(&mut dyn Write)) -> NamedTempFile {
    let file = NamedTempFile::new().expect("a file for temporary data");
    let mut writer = BufWriter::new(file.as_file());
    write(&mut writer);
    writer.flush().expect("it writes");
    drop(writer);
    file
}

fn profiles(criterion: &mut Criterion) {
    let files = [
        // Large enough for a sample without an index.
        (
            "events",
            file(|out| (0..400_000).for_each(|number| event(out, number))),
        ),
        (
            "records_of_1_mib",
            file(|out| (0..100).for_each(|number| long(out, number, MIB))),
        ),
        (
            "records_of_15_mib",
            file(|out| (0..15).for_each(|number| long(out, number, 15 * MIB))),
        ),
    ];
    let mut group = criterion.benchmark_group("profile");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(10));
    for (name, file) in &files {
        let source = Arc::new(SourceFile::open(file.path()).expect("it opens"));
        group.bench_function(*name, |bencher| {
            bencher.iter(|| {
                let lines = Lines::new(source.clone(), 0, None);
                let profile = profile(&lines, &Cancel::new()).expect("it reads");
                assert!(!profile.fields.is_empty());
                black_box(profile)
            });
        });
    }
    group.finish();
}

criterion_group!(benches, profiles);
criterion_main!(benches);
