//! How fast a pass tests a file, and how much memory it needs. The goals are 300
//! MB a second for each core with a condition on two fields, and at most 300 MB of
//! memory beside the file cache of the system (design spec, section 18).
//!
//! The file was just written, so the system reads it from its memory and not from
//! the disk. `BIGJSON_BENCH_MIB` sets its size, 1,024 when it is not set. A word
//! behind `--` picks the conditions whose name holds it.
//!
//! This makes a table of its own: a pass over a gibibyte is long enough to be
//! measured a few times, and the memory is that of the whole program.

#[path = "../tests/pass_support/mod.rs"]
mod pass_support;

use std::fmt::Write as _;
use std::fs;
use std::io::{BufWriter, Write as _};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container;
use bigjson_core::jsonl::Lines;
use bigjson_core::limits::{MIB, PASS_SPARE_CORES};
use bigjson_core::pass::{Count, Filtered, Passes};
use bigjson_core::source::{ReadAt, SourceFile};
use pass_support::changes::{Act, State, World, follow};
use pass_support::{open, workers};

const FIELDS: usize = 40;
/// Each number is the median of so many runs.
const RUNS: usize = 3;

/// A line of about 1 KB: 40 short fields, as in `benches/cond.rs`.
fn line(record: &mut String, number: u64) {
    record.clear();
    record.push('{');
    for field in 0..FIELDS as u64 {
        let value = number * 31 + field * 7;
        let comma = if field == 0 { "" } else { "," };
        let _ = match field % 4 {
            0 => write!(record, r#"{comma}"field_{field}":{value}"#),
            1 => write!(
                record,
                r#"{comma}"name_{field}":"text of the value {value}""#
            ),
            2 => write!(
                record,
                r#"{comma}"flag_{field}":{}"#,
                value.is_multiple_of(2)
            ),
            _ => write!(record, r#"{comma}"ratio_{field}":{value}.25"#),
        };
    }
    let _ = write!(record, r#","hundredth":{}}}"#, number % 100);
    record.push('\n');
}

/// A condition on `count` fields, spread over the line, that reads them all: the
/// same as in `benches/cond.rs`.
fn on_fields(count: usize) -> String {
    let field = |at: usize| format!("{}_{at}", ["field", "name", "flag", "ratio"][at % 4]);
    let parts = (0..count).map(|at| format!("{} == -1", field(at * FIELDS / count + 1)));
    parts.collect::<Vec<_>>().join(" or ")
}

/// The highest resident memory of this program so far, in MB. Only Linux tells
/// it in this way.
fn peak_memory() -> Option<f64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmHWM:"))?;
    let kib: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1_024.0 / 1e6)
}

/// How long a view needs after a change: from the change to the count that is done. For one
/// edit, and for one in each of `share` records.
fn after_a_change(source: &Arc<SourceFile>, records: u64, threads: usize) {
    let lines: Arc<dyn Container> =
        Arc::new(Lines::new(Arc::clone(source) as Arc<dyn ReadAt>, 0, None));
    lines.index(&Cancel::new()).expect("it reads");
    let passes = Passes::new();
    let _workers = workers(&passes, threads);
    let mut view = open(&passes, &lines, "hundredth == 7");
    let wait = |view: &Filtered| {
        let started = Instant::now();
        while !view.count().done {
            assert!(view.failure().is_none(), "the pass has failed");
            thread::sleep(Duration::from_micros(20));
        }
        started.elapsed()
    };
    wait(&view);
    let mut world = World::new(&lines);
    let edit = |number: u64| Act::Set(number as usize, b"{\"hundredth\":7}".to_vec());
    for (name, share) in [
        ("one edit", records),
        ("1 in 1,000", 1_000),
        ("1 in 10", 10),
    ] {
        let mut times = Vec::new();
        for run in 0..RUNS as u64 {
            let numbers = (0..records).skip(run as usize).step_by(share as usize);
            let change = world.act(numbers.map(edit));
            view = follow(&view, &change);
            times.push(wait(&view));
            view = follow(&view, &world.go_to(State::default()));
            wait(&view);
        }
        times.sort_unstable();
        let time = times[times.len() / 2].as_secs_f64() * 1e3;
        println!("{name:<25}| {threads:>7} | {time:>8.2} ms");
    }
}

/// Runs a pass over a new container for the file. The time is that of the whole
/// pass, from its opening to its last chunk.
fn run(
    source: &Arc<SourceFile>,
    condition: &str,
    threads: usize,
    is_indexed: bool,
) -> (Duration, Count) {
    let lines: Arc<dyn Container> =
        Arc::new(Lines::new(Arc::clone(source) as Arc<dyn ReadAt>, 0, None));
    if is_indexed {
        lines.index(&Cancel::new()).expect("it reads");
    }
    let passes = Passes::new();
    let _workers = workers(&passes, threads);
    let started = Instant::now();
    let filtered = open(&passes, &lines, condition);
    loop {
        let count = filtered.count();
        if count.done {
            return (started.elapsed(), count);
        }
        assert!(filtered.failure().is_none(), "the pass has failed");
        thread::sleep(Duration::from_millis(1));
    }
}

fn main() {
    // `cargo bench` hands over options for criterion, and `cargo test` runs this
    // to see whether it works.
    let is_test = !std::env::args().any(|argument| argument == "--bench");
    let mib = std::env::var("BIGJSON_BENCH_MIB").ok();
    let mib = mib.and_then(|text| text.parse().ok());
    let size = MIB * if is_test { 1 } else { mib.unwrap_or(1_024) };

    let file = tempfile::NamedTempFile::new().expect("a file for temporary data");
    let mut writer = BufWriter::new(file.as_file());
    let (mut written, mut records, mut text) = (0, 0, String::new());
    while written < size {
        line(&mut text, records);
        writer.write_all(text.as_bytes()).expect("it writes");
        written += text.len() as u64;
        records += 1;
    }
    writer.flush().expect("it writes");
    drop(writer);
    let source = Arc::new(SourceFile::open(file.path()).expect("it opens"));

    let cores = thread::available_parallelism().map_or(1, usize::from);
    let spared = cores.saturating_sub(PASS_SPARE_CORES).max(1);
    let mut all_threads = vec![1, 2, spared, 4];
    all_threads.sort_unstable();
    all_threads.dedup();
    println!("{records} lines, {written} bytes, {cores} cores");
    println!(
        "before: {:.0} MB of memory",
        peak_memory().unwrap_or(f64::NAN)
    );

    let cases = [
        ("1 field", on_fields(1), 0.0),
        ("2 fields", on_fields(2), 0.0),
        (
            "2 fields, 1% match",
            "hundredth == 7 and field_0 >= 0".to_owned(),
            0.01,
        ),
        (
            "2 fields, all match",
            "field_0 >= 0 and ratio_23 > 0".to_owned(),
            1.0,
        ),
        ("5 fields", on_fields(5), 0.0),
        ("10 fields", on_fields(10), 0.0),
        ("text in none", "name_21 == \"gone\"".to_owned(), 0.0),
        ("text in all", "name_21 == \"text\"".to_owned(), 0.0),
        ("search", "\"not there\"".to_owned(), 0.0),
        ("search, all match", "\"text of\"".to_owned(), 1.0),
        ("regex", "name_21 matches /x[0-9]+$/".to_owned(), 0.0),
        (
            "$line, 2 fields",
            format!("$line < 0 or {}", on_fields(2)),
            0.0,
        ),
    ];
    println!(
        "MB a second{:14}| threads | no index |  indexed | a core",
        ""
    );
    let picked = std::env::args()
        .skip(1)
        .find(|argument| !argument.starts_with('-'));
    for (name, condition, share) in cases {
        if picked
            .as_ref()
            .is_some_and(|picked| !name.contains(picked.as_str()))
        {
            continue;
        }
        for &threads in &all_threads {
            let speed = |is_indexed| {
                let runs = if is_test { 1 } else { RUNS };
                let mut times: Vec<Duration> = (0..runs)
                    .map(|_| {
                        let (time, count) = run(&source, &condition, threads, is_indexed);
                        assert_eq!((count.checked, count.total), (records, Some(records)));
                        let found = count.matched as f64 / records as f64;
                        assert!((found - share).abs() < 0.01, "{name}: {found}");
                        time
                    })
                    .collect();
                times.sort_unstable();
                written as f64 / times[times.len() / 2].as_secs_f64() / 1e6
            };
            let (without, with) = (speed(false), speed(true));
            let core = without / threads.min(cores) as f64;
            println!("{name:<25}| {threads:>7} | {without:>8.0} | {with:>8.0} | {core:>6.0}");
        }
    }
    let name = "after a change";
    if picked.is_none_or(|picked| name.contains(picked.as_str())) {
        println!("{name}");
        after_a_change(&source, records, spared);
    }
    println!(
        "after: {:.0} MB of memory",
        peak_memory().unwrap_or(f64::NAN)
    );
}
