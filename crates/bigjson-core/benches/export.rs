//! What an export costs: one record after the other, as it is ([`export_to`]), against
//! what a maker makes of them on several threads ([`export_made`]) (design spec, section
//! 11a). The maker writes the records as they are too, so both give the same bytes.
//!
//! The file was just written, so the system reads it from its memory and not from the
//! disk. The lines with "changed" are about a file with pending changes: one, or a bulk change
//! that sets a value in a tenth of the records. `BIGJSON_BENCH_MIB` sets its size, 400 when it is not set. Each export goes to a
//! file, which includes bringing it to the disk, and to a stream that forgets it. A word
//! behind `--` picks the lines of the table whose name holds it.

#[path = "../tests/pass_support/mod.rs"]
mod pass_support;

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
use bigjson_core::overlay::changes::{Action, Changes, NewChange, Place as At, Step};
use bigjson_core::overlay::{Laid, untouched};
use bigjson_core::pass::{Filtered, Passes, RecordTest};
use bigjson_core::path::{ContainerPath, FieldPath, FieldStep, PathStep};
use bigjson_core::record::RecordId;
use bigjson_core::rows::{Row, RowOf, RowsInOrder};
use bigjson_core::save::{
    AsIs, Choice, Matching, Ordered, To, export_made, export_rows, export_to,
};
use bigjson_core::source::{ReadAt, SourceFile};
use bigjson_core::table::Frame;
use pass_support::{ByCondition, open, wait_until_done, workers};

/// Each number is the median of so many runs.
const RUNS: usize = 5;

/// A tenth of the records matches.
const FILTER: &str = "level == \"warn\"";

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

/// The same as rows, with what the changes make of them.
struct EveryRow<'a>(EveryRecord<'a>, &'a dyn Laid);

impl RowsInOrder for EveryRow<'_> {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Row>>, Error> {
        let Some(records) = self.0.next(cancel)? else {
            return Ok(None);
        };
        let is_untouched = self.1.is_empty();
        let as_row = |record: Record| {
            let now = if is_untouched {
                None
            } else {
                self.1
                    .now(&record, bigjson_core::overlay::Look::Whole, cancel)?
            };
            Ok(Row {
                of: RowOf::File(record),
                mark: now.map(|now| now.mark),
                is_kept: false,
            })
        };
        records
            .into_iter()
            .map(as_row)
            .collect::<Result<_, _>>()
            .map(Some)
    }
}

/// The file after one step.
fn after(file: &Arc<dyn Container>, step: impl FnOnce(At) -> Step) -> Arc<dyn Laid> {
    let at = At {
        path: ContainerPath::File,
        container: Arc::clone(file),
    };
    let mut changes = Changes::new(Arc::clone(file), FileKind::Jsonl);
    let prepared = changes.prepare(step(at.clone()), &Cancel::new());
    changes.apply(prepared.unwrap_or_else(|refused| panic!("{refused}")));
    changes.overlay().over(&at)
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

/// An export to somewhere. Gives the number of its records.
type Run<'a> = Box<dyn Fn(To<'_>) -> Result<u64, Error> + 'a>;

/// Runs an export to a file and to nowhere, and gives the median times.
fn measure(runs: usize, target: &Path, run: &Run<'_>, records: u64) -> [Duration; 2] {
    let median = |to: &dyn Fn() -> Result<u64, Error>| {
        let mut times: Vec<Duration> = (0..runs)
            .map(|_| {
                let started = Instant::now();
                assert_eq!(to().expect("it is written"), records);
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

fn made<'a>(
    container: &'a Arc<dyn Container>,
    laid: &'a Arc<dyn Laid>,
    choice: Choice<'a>,
    threads: usize,
) -> Run<'a> {
    Box::new(move |to| {
        let frame = Frame {
            head: Vec::new(),
            lead: b"",
            tail: b"",
            empty: Vec::new(),
        };
        let work = Ordered {
            container,
            laid,
            choice,
            maker: &AsIs(FileKind::Jsonl),
            frame: &frame,
            threads: NonZeroUsize::new(threads).expect("a thread"),
            progress: &mut |_| (),
            before_finish: &mut || Ok(()),
        };
        export_made(work, to, &Cancel::new()).map(|done| done.outputs)
    })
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
    let passes = Passes::new();
    let _workers = workers(&passes, cores);
    let filtered: Filtered = open(&passes, &file, FILTER);
    let matched = wait_until_done(&filtered).matched;
    let test: Arc<dyn RecordTest> = ByCondition::of(FILTER);

    println!("{records} lines, {written} bytes, {matched} match, {cores} cores");
    println!("{:<34}| threads | to a file | to nowhere | memory", "ms");
    let mut all_threads = vec![1, 3, cores];
    all_threads.sort_unstable();
    all_threads.dedup();
    let known = Choice::Matching {
        test: &*test,
        known: Some(&filtered),
    };
    let tested = Choice::Matching {
        test: &*test,
        known: None,
    };
    let every: Run<'_> = Box::new(|to| {
        let mut matches = EveryRecord {
            container: &*file,
            last: None,
        };
        let (progress, cancel) = (&mut |_| (), Cancel::new());
        let done = export_to(&*file, &mut matches, FileKind::Jsonl, to, progress, &cancel);
        done.map(|done| done.records)
    });
    let in_order: Run<'_> = Box::new(|to| {
        let mut matches = filtered.in_order();
        let (progress, cancel) = (&mut |_| (), Cancel::new());
        let done = export_to(&*file, &mut matches, FileKind::Jsonl, to, progress, &cancel);
        done.map(|done| done.records)
    });
    let nothing = untouched();
    let one = after(&file, |at| Step::Add {
        at,
        record: Some(RecordId::File(0)),
        change: NewChange::Set {
            path: vec![PathStep::Key("latency_ms".to_owned())],
            text: "1".to_owned(),
        },
    });
    let many = after(&file, |at| Step::Bulk {
        at,
        set: filtered.freeze().expect("the count is done"),
        action: Action::Set {
            path: FieldPath(vec![FieldStep::Key("latency_ms".to_owned())]),
            text: "1".to_owned(),
        },
        label: "warnings".into(),
    });
    let rows = |laid: &'_ Arc<dyn Laid>| -> Run<'_> {
        let (file, laid) = (Arc::clone(&file), Arc::clone(laid));
        Box::new(move |to| {
            let all = EveryRecord {
                container: &*file,
                last: None,
            };
            let mut rows = EveryRow(all, &*laid);
            let (progress, cancel) = (&mut |_| (), Cancel::new());
            let format = FileKind::Jsonl;
            let done = export_rows(&*file, &*laid, &mut rows, format, to, progress, &cancel);
            done.map(|done| done.records)
        })
    };
    let mut cases = vec![
        ("export, every record", 1, every, records),
        ("export, known matches", 1, in_order, matched),
        ("export, rows", 1, rows(&nothing), records),
        ("export, a tenth changed", 1, rows(&many), records),
    ];
    for (name, laid, choice, count) in [
        ("made, every record", &nothing, Choice::Every, records),
        ("made, known matches", &nothing, known, matched),
        ("made, tested on the way", &nothing, tested, matched),
        ("made, one changed", &one, Choice::Every, records),
        ("made, a tenth changed", &many, Choice::Every, records),
        ("made, a tenth changed, tested", &many, tested, matched),
    ] {
        for &threads in &all_threads {
            cases.push((name, threads, made(&file, laid, choice, threads), count));
        }
    }
    let picked = std::env::args()
        .skip(1)
        .find(|argument| !argument.starts_with('-'));
    let target = folder.path().join("out");
    for (name, threads, run, count) in cases {
        if picked
            .as_ref()
            .is_some_and(|picked| !name.contains(picked.as_str()))
        {
            continue;
        }
        peak_memory();
        let [to_file, to_nowhere] =
            measure(runs, &target, &run, count).map(|time| time.as_secs_f64() * 1e3);
        let memory = peak_memory();
        println!(
            "{name:<34}| {threads:>7} | {to_file:>9.0} | {to_nowhere:>10.0} | {memory:>4.0} MB"
        );
    }
}
