//! What indexes on fields cost and what they save (design spec, section 8a): the time
//! to build them, their size, the memory that this needs, and filters with and without
//! them.
//!
//! The file was just written, so the system reads it from its memory and not from the
//! disk. `BIGJSON_BENCH_MIB` sets its size, 1,024 when it is not set. The memory is
//! that of a program of its own, for a file of this size and for one of four times as
//! much. A word behind `--` picks the parts whose name holds it: `build`, `filter`,
//! `open`, `memory`.

#[path = "../tests/pass_support/mod.rs"]
mod pass_support;

use std::fmt::Write as _;
use std::fs;
use std::io::{BufWriter, Write as _};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{Condition, compile, field_path};
use bigjson_core::container::{Chunk, Container, Walk};
use bigjson_core::error::Error;
use bigjson_core::fields::{FieldIndexes, FieldReader, Room};
use bigjson_core::jsonl::Lines;
use bigjson_core::limits::{FIELD_INDEXES_MAX_BYTES, MIB};
use bigjson_core::pass::{Answered, Candidate, Count, Passes, RecordTest, Verdict};
use bigjson_core::path::{ContainerPath, FieldPath};
use bigjson_core::saved::{IndexFolder, Seal};
use bigjson_core::source::{ReadAt, SourceFile};
use pass_support::{ByCondition, workers};

/// Each number is the median of so many runs.
const RUNS: usize = 3;

const FIELDS: [&str; 6] = ["level", "latency_ms", "path", "ts", "user.id", "trace_id"];

/// Set in the program that only measures the memory: the path of the file.
const CHILD: &str = "BIGJSON_BENCH_MEMORY_OF";

/// A cheap random number, the same for the same record.
fn mixed(number: u64, salt: u64) -> u64 {
    let mixed = (number ^ salt.wrapping_mul(0xa076_1d64_78bd_642f))
        .wrapping_add(0x9e37_79b9_7f4a_7c15)
        .wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^ (mixed >> 31)
}

/// A line of about 340 bytes, as a log of requests has.
fn line(text: &mut String, number: u64) {
    text.clear();
    // About a quarter of a second between two of them, from the first of December on.
    let millis = number * 260 + mixed(number, 1) % 200;
    let (seconds, millis) = (millis / 1_000, millis % 1_000);
    let (day, second) = (1 + seconds / 86_400 % 28, seconds % 86_400);
    let level = match mixed(number, 2) % 100 {
        0..=4 => "error",
        5..=14 => "warn",
        15..=29 => "debug",
        _ => "info",
    };
    let latency = 1 + mixed(number, 3) % 60 * (mixed(number, 4) % 60) * (mixed(number, 5) % 4);
    let user = mixed(mixed(number, 6) % 20_000, 7);
    let _ = write!(
        text,
        "{{\"ts\":\"2026-12-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z\",\"level\":\"{level}\",\
         \"service\":\"{}\",\"method\":\"GET\",\"path\":\"/v1/orders/{}\",\"status\":200,\
         \"latency_ms\":{latency},\"user\":{{\"id\":\"{user:016x}-{:016x}\",\
         \"email\":\"user{}@example.com\",\"plan\":\"free\"}},\"trace_id\":\"{:016x}\",\
         \"tags\":[\"web\",\"beta\"],\"msg\":\"request done after {latency} ms, {}\"}}",
        second / 3_600,
        second / 60 % 60,
        second % 60,
        ["api", "auth", "billing", "search"][(mixed(number, 8) % 4) as usize],
        1_000 + mixed(number, 9) % 99_000,
        mixed(user, 10),
        user % 97,
        mixed(number, 11),
        ["all is well", "a lock was held", "the cache was cold"][(mixed(number, 12) % 3) as usize],
    );
    text.push('\n');
}

struct WithIndex {
    condition: Condition,
    reader: FieldReader,
    by_record: ByCondition,
}

impl RecordTest for WithIndex {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.by_record.test(record, cancel)
    }

    fn cannot_match(&self, text: &[u8]) -> bool {
        self.by_record.cannot_match(text)
    }

    fn needs_number(&self) -> bool {
        self.by_record.needs_number()
    }

    fn whole_chunk(
        &self,
        container: &dyn Container,
        chunk: &Chunk,
        how: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        self.reader
            .answer(&self.condition, container, chunk, how.cancel)
    }
}

/// The highest resident memory of this program so far, in MB. Only Linux tells it in
/// this way.
fn peak_memory() -> f64 {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find(|line| line.starts_with("VmHWM:"));
    let kib = line.and_then(|line| line.split_whitespace().nth(1)?.parse::<f64>().ok());
    kib.map_or(f64::NAN, |kib| kib * 1_024.0 / 1e6)
}

/// A pass from its opening to its last chunk.
fn run(lines: &Arc<dyn Container>, test: Arc<dyn RecordTest>, threads: usize) -> (f64, Count) {
    let passes = Passes::new();
    let _workers = workers(&passes, threads);
    let started = Instant::now();
    let filtered = passes.open(lines, "bench", test, 0, 0, Arc::new(|| ()));
    loop {
        let count = filtered.count();
        if count.done {
            return (started.elapsed().as_secs_f64(), count);
        }
        if let Some(error) = filtered.failure() {
            panic!("the pass has failed: {error}");
        }
        thread::sleep(Duration::from_micros(100));
    }
}

fn median(runs: usize, mut run: impl FnMut() -> f64) -> f64 {
    let mut times: Vec<f64> = (0..runs).map(|_| run()).collect();
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

struct Bench {
    lines: Arc<dyn Container>,
    source: Arc<SourceFile>,
    place: tempfile::TempDir,
    runs: usize,
}

impl Bench {
    fn new(path: &Path, runs: usize) -> Self {
        let source = Arc::new(SourceFile::open(path).expect("it opens"));
        let lines = Lines::new(Arc::clone(&source) as Arc<dyn ReadAt>, 0, None);
        lines.index(&Cancel::new()).expect("it reads");
        Self {
            lines: Arc::new(lines),
            source,
            place: tempfile::tempdir().expect("a folder"),
            runs,
        }
    }

    fn folder(&self, name: &str) -> IndexFolder {
        let path = self.place.path().join(name).join("file");
        let folder = IndexFolder::new(path, Seal::new([1; 32]));
        if folder.identity().is_none() {
            folder
                .set_identity(self.source.identity())
                .expect("it writes");
        }
        folder
    }

    fn open(&self, name: &str) -> Arc<FieldIndexes> {
        let folder = self.folder(name);
        let room = Room::new(FIELD_INDEXES_MAX_BYTES, folder.sizes().1);
        FieldIndexes::open(&folder, &ContainerPath::File, &room)
    }

    /// The time to build these indexes from nothing, and their size.
    fn build(&self, fields: &[&str], threads: usize) -> (f64, u64) {
        let paths: Vec<FieldPath> = fields
            .iter()
            .map(|field| field_path(field).expect("it is a path"))
            .collect();
        let mut bytes = 0;
        let time = median(self.runs, || {
            let indexes = self.open("build");
            let test = indexes.build(&paths).expect("it is made");
            let (time, _) = run(&self.lines, test, threads);
            bytes = indexes.list().iter().map(|index| index.bytes).sum();
            fs::remove_dir_all(self.place.path().join("build")).expect("it is deleted");
            time
        });
        (time, bytes)
    }

    fn builds(&self, all: usize) {
        let size = self.source.size() as f64;
        println!(
            "\nbuild               | 1 thread | {all} threads | in passes |    size | of the file"
        );
        let each = FIELDS.map(|field| vec![field]);
        for fields in each.into_iter().chain([FIELDS.to_vec()]) {
            let name = match fields[..] {
                [field] => field,
                _ => "all six",
            };
            // A pass that reads the field of each record.
            let condition = fields.iter().map(|field| format!("missing({field})"));
            let condition = condition.collect::<Vec<_>>().join(" and ");
            let pass = median(self.runs, || {
                run(&self.lines, ByCondition::of(&condition), all).0
            });
            let (alone, _) = self.build(&fields, 1);
            let (time, bytes) = self.build(&fields, all);
            println!(
                "{name:<19} | {alone:>6.2} s | {time:>7.2} s | {:>9.2} | {:>4.0} MB | {:>5.1}%",
                time / pass,
                bytes as f64 / 1e6,
                bytes as f64 / size * 100.0
            );
        }
        let indexes = self.open("build");
        let paths = FIELDS.map(|field| field_path(field).expect("it is a path"));
        let test = indexes.build(&paths).expect("it is made");
        run(&self.lines, test, all);
        let all_bytes = self.folder("build").sizes().1;
        let own: u64 = indexes.list().iter().map(|index| index.bytes).sum();
        println!(
            "for all fields together: {:.0} MB",
            (all_bytes - own) as f64 / 1e6
        );
    }

    fn filters(&self, all: usize) {
        let indexes = self.open("filter");
        let paths = FIELDS.map(|field| field_path(field).expect("it is a path"));
        run(&self.lines, indexes.build(&paths).expect("it is made"), all);
        let mut text = String::new();
        line(&mut text, 1_234);
        let place = text.find("trace_id").expect("it is there") + 11;
        let trace = &text[place..place + 16];
        let conditions = [
            "level == \"error\"".to_owned(),
            "level != \"info\"".to_owned(),
            "level in [\"warn\",\"error\"] and latency_ms > 1000".to_owned(),
            "ts >= 2026-12-02 and ts < 2026-12-03".to_owned(),
            "ts >= 2026-12-02T10:00 and ts < 2026-12-02T10:05".to_owned(),
            "latency_ms > 5000".to_owned(),
            format!("trace_id == \"{trace}\""),
            "user.id startswith \"da28\"".to_owned(),
            "path matches /orders.10\\d\\d$/".to_owned(),
            "level == \"error\" and msg contains \"lock\"".to_owned(),
            "level == \"error\" or msg contains \"lock\"".to_owned(),
        ];
        println!(
            "\nfilter, in ms on {all} threads                       |   pass | index | 1 thread | matches"
        );
        for text in conditions {
            let mut expected = None;
            let pass = median(self.runs, || {
                let (time, count) = run(&self.lines, ByCondition::of(&text), all);
                expected = Some(count.matched);
                time
            });
            let with_index = |threads| {
                median(self.runs, || {
                    let condition = compile(&text).expect("it compiles");
                    let test = Arc::new(WithIndex {
                        reader: indexes.reader(&condition).expect("an index helps"),
                        by_record: ByCondition(compile(&text).expect("it compiles")),
                        condition,
                    });
                    let (time, count) = run(&self.lines, test, threads);
                    assert_eq!(Some(count.matched), expected, "{text}");
                    time
                })
            };
            let (many, one) = (with_index(all), with_index(1));
            println!(
                "{text:<51} | {:>6.0} | {:>5.1} | {:>8.1} | {}",
                pass * 1e3,
                many * 1e3,
                one * 1e3,
                expected.unwrap_or(0)
            );
        }
    }

    fn opening(&self, all: usize) {
        let indexes = self.open("open");
        let paths = FIELDS.map(|field| field_path(field).expect("it is a path"));
        run(&self.lines, indexes.build(&paths).expect("it is made"), all);
        drop(indexes);
        let time = |bench: &Self| {
            median(bench.runs, || {
                let started = Instant::now();
                assert_eq!(bench.open("open").list().len(), FIELDS.len());
                started.elapsed().as_secs_f64()
            })
        };
        let without = time(self);
        let started = Instant::now();
        self.open("open").save().expect("it writes");
        let saving = started.elapsed().as_secs_f64();
        println!(
            "\nopen all six: {:.1} ms without the lists, {:.1} ms with them; \
             to write them after a build: {:.0} ms",
            without * 1e3,
            time(self) * 1e3,
            saving * 1e3
        );
    }
}

/// The memory of building four fields and of filtering with them.
fn measure_memory(path: &Path, all: usize) {
    let bench = Bench::new(path, 1);
    let before = peak_memory();
    let indexes = bench.open("memory");
    let paths = FIELDS.map(|field| field_path(field).expect("it is a path"));
    let test = indexes.build(&paths[..4]).expect("it is made");
    run(&bench.lines, test, all);
    let built = peak_memory();
    let condition = compile("level != \"info\" or ts < 2026-12-03").expect("it compiles");
    let test = Arc::new(WithIndex {
        reader: indexes.reader(&condition).expect("an index helps"),
        by_record: ByCondition(compile("level != \"info\" or ts < 2026-12-03").expect("ok")),
        condition,
    });
    run(&bench.lines, test, all);
    println!(
        "{:>5} MiB: {before:.0} MB before, {built:.0} MB after building four fields, \
         {:.0} MB after a filter",
        bench.source.size() / MIB,
        peak_memory()
    );
}

fn write_file(size: u64) -> tempfile::NamedTempFile {
    let file = tempfile::NamedTempFile::new().expect("a file for temporary data");
    let mut writer = BufWriter::with_capacity(1 << 20, file.as_file());
    let (mut written, mut number, mut text) = (0, 0, String::new());
    while written < size {
        line(&mut text, number);
        writer.write_all(text.as_bytes()).expect("it writes");
        written += text.len() as u64;
        number += 1;
    }
    writer.flush().expect("it writes");
    drop(writer);
    println!("{number} lines, {written} bytes");
    file
}

fn main() {
    let cores = thread::available_parallelism().map_or(1, usize::from);
    let all = cores.min(4);
    if let Some(path) = std::env::var_os(CHILD) {
        measure_memory(Path::new(&path), all);
        return;
    }
    // `cargo bench` hands over options, and `cargo test` runs this to see whether it
    // works.
    let is_test = !std::env::args().any(|argument| argument == "--bench");
    let mib = std::env::var("BIGJSON_BENCH_MIB").ok();
    let mib = mib.and_then(|text| text.parse().ok());
    let size = MIB * if is_test { 9 } else { mib.unwrap_or(1_024) };
    let picked = std::env::args()
        .skip(1)
        .find(|argument| !argument.starts_with('-'));
    let is_picked = |name: &str| {
        picked
            .as_ref()
            .is_none_or(|picked| name.contains(&picked[..]))
    };
    println!("{cores} cores");

    if ["build", "filter", "open"].into_iter().any(is_picked) {
        let file = write_file(size);
        let bench = Bench::new(file.path(), if is_test { 1 } else { RUNS });
        if is_picked("build") {
            bench.builds(all);
        }
        if is_picked("filter") {
            bench.filters(all);
        }
        if is_picked("open") {
            bench.opening(all);
        }
    }
    if is_picked("memory") {
        println!("\nmemory");
        for size in [size, 4 * size] {
            let file = write_file(size);
            let program = std::env::current_exe().expect("it runs");
            let status = Command::new(program).env(CHILD, file.path()).status();
            assert!(status.expect("it starts").success());
        }
    }
}
