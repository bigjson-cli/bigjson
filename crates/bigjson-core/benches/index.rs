//! How fast the lines of a file are indexed. The goal is at least 1 GB a second
//! on a fast disk (design spec, section 18).
//!
//! The file was just written, so the system reads it from its memory and not
//! from the disk: this is the speed of bigjson, and the disk sets a limit of
//! its own.

use std::hint::black_box;
use std::io::{BufWriter, Write};
use std::sync::Arc;
use std::thread;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container;
use bigjson_core::jsonl::Lines;
use bigjson_core::limits::{MIB, PASS_SPARE_CORES};
use bigjson_core::source::{ReadAt, SourceFile};
use criterion::{Criterion, Throughput, criterion_group, criterion_main};

const FILE_BYTES: u64 = 256 * MIB;
/// With the newline.
const LINE_BYTES: usize = 300;

fn index_lines(criterion: &mut Criterion) {
    let file = tempfile::NamedTempFile::new().expect("a file for temporary data");
    let frame = r#"{"id":1234567,"text":""}"#.len() + 1;
    let text = "x".repeat(LINE_BYTES - frame);
    let count = FILE_BYTES / LINE_BYTES as u64;
    let mut writer = BufWriter::new(file.as_file());
    for number in 0..count {
        let id = 1_000_000 + number;
        writeln!(writer, r#"{{"id":{id},"text":"{text}"}}"#).expect("it writes");
    }
    writer.flush().expect("it writes");
    drop(writer);

    let source = Arc::new(SourceFile::open(file.path()).expect("it opens"));
    assert_eq!(source.size(), count * LINE_BYTES as u64);
    let cores = thread::available_parallelism().map_or(1, usize::from);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(cores.saturating_sub(PASS_SPARE_CORES).max(1))
        .build()
        .expect("the threads start");

    let mut group = criterion.benchmark_group("jsonl");
    group.throughput(Throughput::BytesDecimal(source.size()));
    group.sample_size(20);
    group.bench_function("index_lines", |bencher| {
        bencher.iter(|| {
            let lines = Lines::new(source.clone(), 0, None);
            pool.install(|| lines.index(&Cancel::new()))
                .expect("it reads");
            assert_eq!(lines.progress().records, count);
            black_box(lines)
        });
    });
    group.finish();
}

criterion_group!(benches, index_lines);
criterion_main!(benches);
