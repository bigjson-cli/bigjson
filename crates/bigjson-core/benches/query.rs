//! What a query costs: the outputs that it makes of each record, on several threads
//! ([`export_made`]), against the records as they are, one after the other ([`export_to`])
//! (design spec, section 11a). `benches/export.rs` measures the threads without a query.
//!
//! The file was just written, so the system reads it from its memory and not from the
//! disk. The lines with "changed" are about a file with a pending change in every 100th record.
//! `BIGJSON_BENCH_MIB` sets its size, 400 when it is not set. Each export goes to a
//! file, which includes bringing it to the disk, and to a stream that forgets it. A word
//! behind `--` picks the lines of the table whose name holds it.

use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufWriter, Write as _};
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, Place, Query, Record};
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::FileKind;
use bigjson_core::limits::MIB;
use bigjson_core::overlay::changes::{Changes, NewChange, Place as At, Step};
use bigjson_core::overlay::{Laid, untouched};
use bigjson_core::path::{ContainerPath, PathStep};
use bigjson_core::query::{Outputs, compile};
use bigjson_core::record::RecordId;
use bigjson_core::save::{Choice, Matching, Ordered, To, export_made, export_to};
use bigjson_core::source::{ReadAt, SourceFile};
use bigjson_core::table::{Form, Format, Missing};

/// Each number is the median of so many runs.
const RUNS: usize = 5;

/// The names of the table, the queries and their formats. The example is that of the design
/// spec, with the list that these records have.
const QUERIES: [(&str, Format, &str); 6] = [
    (
        "a filter",
        Format::Jsonl,
        r#"$.filter(level == "error" and latency_ms > 500)"#,
    ),
    (
        "three fields",
        Format::Jsonl,
        "$.map(r => ({time: r.ts, who: r.user.id, level: r.level}))",
    ),
    ("the record", Format::Jsonl, "$.map(r => r)"),
    (
        "the whole record",
        Format::Jsonl,
        "$.map(r => ({...r, x: 1}))",
    ),
    (
        "the example",
        Format::Jsonl,
        r#"$.filter(level == "error" and any(tags, . != "web"))
 .map(r => ({
   time: r.ts,
   who: { id: r.user.id, name: r.user.name ?? "unknown" },
   big: r.tags.filter(. > "a").map(t => t.length)
 }))"#,
    ),
    (
        "six columns",
        Format::Csv,
        "$.map(r => ({time: r.ts, level: r.level, service: r.service, path: r.path, \
         ms: r.latency_ms, message: r.msg}))",
    ),
];

/// A cheap random number, the same for the same record.
fn mixed(number: u64, salt: u64) -> u64 {
    let mixed = (number ^ salt.wrapping_mul(0xa076_1d64_78bd_642f))
        .wrapping_add(0x9e37_79b9_7f4a_7c15)
        .wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^ (mixed >> 31)
}

/// A line of about 330 bytes, as the data set `events` of `cargo xtask gen` has.
fn line(text: &mut String, number: u64) {
    text.clear();
    let seconds = number * 2_600 / 1_000;
    let level = match mixed(number, 2) % 100 {
        0..=4 => "error",
        5..=14 => "warn",
        15..=29 => "debug",
        _ => "info",
    };
    let latency = 1 + mixed(number, 3) % 3_000;
    let _ = writeln!(
        text,
        "{{\"ts\":\"2026-12-{:02}T{:02}:{:02}:{:02}.{:03}Z\",\"level\":\"{level}\",\
         \"service\":\"{}\",\"method\":\"GET\",\"path\":\"/v1/orders/{}\",\"status\":200,\
         \"latency_ms\":{latency},\"user\":{{\"id\":\"{:016x}\",\
         \"email\":\"user{}@example.com\",\"plan\":\"free\"}},\"trace_id\":\"{:016x}\",\
         \"tags\":[\"web\",\"beta\"],\"msg\":\"request done after {latency} ms, all is well\"}}",
        1 + seconds / 86_400 % 28,
        seconds / 3_600 % 24,
        seconds / 60 % 60,
        seconds % 60,
        mixed(number, 1) % 1_000,
        ["api", "auth", "billing", "search"][(mixed(number, 8) % 4) as usize],
        1_000 + mixed(number, 9) % 99_000,
        mixed(number, 7),
        mixed(number, 10) % 20_000,
        mixed(number, 11),
    );
}

/// All records, as the server asks for them.
struct EveryRecord<'a> {
    container: &'a dyn Container,
    last: Option<u64>,
}

impl Matching for EveryRecord<'_> {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        let query = Query {
            from: self.last.map_or(Place::Offset(0), Place::Record),
            direction: Direction::Forward,
            count: 1_024,
            inclusive: self.last.is_none(),
        };
        let records = self.container.records(&query, cancel)?.records;
        self.last = records.last().map(|record| record.start).or(self.last);
        Ok((!records.is_empty()).then_some(records))
    }
}

/// The highest resident memory of this program since the last time, in MB. Only Linux
/// tells it in this way.
fn peak_memory() -> f64 {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find_map(|line| line.strip_prefix("VmHWM:"));
    let kib = line.and_then(|line| line.trim().strip_suffix(" kB")?.parse::<f64>().ok());
    // Starts anew.
    let _ = fs::write("/proc/self/clear_refs", "5");
    kib.map_or(f64::NAN, |kib| kib * 1_024.0 / 1e6)
}

/// Runs an export to a file and to nowhere, and gives the median times.
fn measure(
    runs: usize,
    target: &Path,
    run: &dyn Fn(To<'_>) -> Result<u64, Error>,
) -> [Duration; 2] {
    let median = |to: &dyn Fn() -> Result<u64, Error>| {
        let mut times: Vec<Duration> = (0..runs)
            .map(|_| {
                let started = Instant::now();
                assert!(to().expect("it is written") > 0);
                started.elapsed()
            })
            .collect();
        times.sort_unstable();
        times[times.len() / 2]
    };
    let to_file = || {
        run(To::File {
            path: target,
            overwrite: true,
        })
    };
    [
        median(&to_file),
        median(&|| run(To::Stream(&mut io::sink()))),
    ]
}

/// The file with another latency in every 100th record.
fn changed(file: &Arc<dyn Container>) -> Arc<dyn Laid> {
    let at = At {
        path: ContainerPath::File,
        container: Arc::clone(file),
    };
    let mut changes = Changes::new(Arc::clone(file), FileKind::Jsonl);
    let cancel = Cancel::new();
    let mut all = EveryRecord {
        container: &**file,
        last: None,
    };
    let mut records = Vec::new();
    while let Some(found) = all.next(&cancel).expect("it reads") {
        records.extend(found);
    }
    for record in records.iter().step_by(100) {
        let step = Step::Add {
            at: at.clone(),
            record: Some(RecordId::File(record.start)),
            change: NewChange::Set {
                path: vec![PathStep::Key("latency_ms".to_owned())],
                text: "1".to_owned(),
            },
        };
        let prepared = changes.prepare(step, &cancel);
        changes.apply(prepared.unwrap_or_else(|refused| panic!("{refused}")));
    }
    changes.overlay().over(&at)
}

fn made(
    (container, laid): (&Arc<dyn Container>, &Arc<dyn Laid>),
    (query, format): (&str, Format),
    threads: usize,
    to: To<'_>,
) -> Result<u64, Error> {
    let query = compile(query).expect("it is a query");
    let columns = if format.is_table() {
        query.columns().expect("it has columns")
    } else {
        Vec::new()
    };
    let form = Form::new(format, Missing::Omit, columns);
    let frame = form.frame();
    let work = Ordered {
        container,
        laid,
        choice: Choice::Every,
        maker: &Outputs::new(Arc::new(query), form),
        frame: &frame,
        threads: NonZeroUsize::new(threads).expect("a thread"),
        progress: &mut |_| (),
        before_finish: &mut || Ok(()),
    };
    let done = export_made(work, to, &Cancel::new())?;
    assert_eq!((done.skipped, done.failed), (0, 0));
    Ok(done.outputs)
}

fn as_it_is(container: &dyn Container, to: To<'_>) -> Result<u64, Error> {
    let mut matches = EveryRecord {
        container,
        last: None,
    };
    let (progress, cancel) = (&mut |_| (), Cancel::new());
    let done = export_to(
        container,
        &mut matches,
        FileKind::Jsonl,
        to,
        progress,
        &cancel,
    );
    done.map(|done| done.records)
}

fn main() {
    // `cargo bench` hands over options for criterion, and `cargo test` runs this
    // to see whether it works.
    let is_test = !std::env::args().any(|argument| argument == "--bench");
    let mib = std::env::var("BIGJSON_BENCH_MIB").ok();
    let mib = mib.and_then(|text| text.parse().ok());
    let size = MIB * if is_test { 1 } else { mib.unwrap_or(400) };
    let runs = if is_test { 1 } else { RUNS };

    let folder = tempfile::tempdir().expect("a folder for temporary data");
    let path = folder.path().join("events.jsonl");
    let mut writer = BufWriter::new(fs::File::create(&path).expect("a file"));
    let (mut written, mut records, mut text) = (0, 0, String::new());
    while written < size {
        line(&mut text, records);
        writer.write_all(text.as_bytes()).expect("it writes");
        written += text.len() as u64;
        records += 1;
    }
    writer.flush().expect("it writes");
    drop(writer);
    let source: Arc<dyn ReadAt> = Arc::new(SourceFile::open(&path).expect("it opens"));
    let file: Arc<dyn Container> = Arc::new(Lines::new(source, 0, None));
    file.index(&Cancel::new()).expect("it reads");

    let cores = thread::available_parallelism().map_or(1, usize::from);
    println!("{records} lines, {written} bytes, {cores} cores");
    println!(
        "{:<24}| threads | to a file | to nowhere | against export | memory",
        "ms"
    );
    let mut all_threads = vec![1, 3, cores];
    all_threads.sort_unstable();
    all_threads.dedup();
    let picked = std::env::args()
        .skip(1)
        .find(|argument| !argument.starts_with('-'));
    let target = folder.path().join("out");
    let mut plain = None;
    let mut show = |name: &str, threads: usize, run: &dyn Fn(To<'_>) -> Result<u64, Error>| {
        peak_memory();
        let times = measure(runs, &target, run).map(|time| time.as_secs_f64() * 1e3);
        let [to_file, to_nowhere] = times;
        let [plain_file, plain_nowhere] = *plain.get_or_insert(times);
        println!(
            "{name:<24}| {threads:>7} | {to_file:>9.0} | {to_nowhere:>10.0} | {:>6.2} {:>7.2} | {:>4.0} MB",
            to_file / plain_file,
            to_nowhere / plain_nowhere,
            peak_memory()
        );
    };
    let nothing = untouched();
    show("export, no query", 1, &|to| as_it_is(&*file, to));
    for (name, format, query) in QUERIES {
        if picked
            .as_ref()
            .is_some_and(|picked| !name.contains(picked.as_str()))
        {
            continue;
        }
        for &threads in &all_threads {
            show(name, threads, &|to| {
                made((&file, &nothing), (query, format), threads, to)
            });
        }
    }
    let name = "three fields, changed";
    if picked.is_none_or(|picked| name.contains(picked.as_str())) {
        let (_, format, query) = QUERIES
            .into_iter()
            .find(|(of, ..)| *of == "three fields")
            .expect("it is one of them");
        let laid = changed(&file);
        for &threads in &all_threads {
            show(name, threads, &|to| {
                made((&file, &laid), (query, format), threads, to)
            });
        }
    }
}
