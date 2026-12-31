//! What a chain of stages costs against the same conditions as one text: the goal is
//! within 3 in 100 (plan of phase 2z, package a).
//!
//! `BIGJSON_BENCH_FILE` names the file, such as one that `cargo xtask gen --dataset
//! events --size 400MiB` has written. Without it a few lines like those are made, to
//! see that this works. The file is read once before, so the system has it in memory.
//!
//! This makes a table of its own, as `benches/pass.rs` does. The chain and the text run
//! in turns, so that a machine that becomes slower does so for both. On a machine that
//! others use, too, single runs differ by more than the goal: `BIGJSON_BENCH_RUNS` sets
//! how many there are, and 31 were enough. A word behind `--` picks the cases whose name
//! holds it.

#[path = "../tests/pass_support/mod.rs"]
mod pass_support;

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use bigjson_core::cond::{Condition, Link, compile, compile_chain, joined_text};
use bigjson_core::container::Container;
use bigjson_core::jsonl::Lines;
use bigjson_core::limits::PASS_SPARE_CORES;
use bigjson_core::pass::{Count, Passes};
use bigjson_core::source::{ReadAt, SourceFile};
use pass_support::{ByCondition, workers};

/// Each number is the median of so many runs, when nothing else is set.
const RUNS: usize = 9;

const fn stage(text: &str) -> Link<'_> {
    Link {
        text,
        is_rest: false,
        is_search: false,
        search_in: None,
    }
}

const fn rest(text: &str) -> Link<'_> {
    Link {
        text,
        is_rest: true,
        is_search: false,
        search_in: None,
    }
}

/// Four that need much time for each record.
const SLOW: [Link<'_>; 4] = [
    stage("path matches /^(\\/[a-z0-9_]+)+$/i"),
    stage("$raw matches /[0-9a-f]{12}.*(timeout|refused|request)/"),
    stage("any(tags, lower(.) != \"none\")"),
    stage("$raw icontains \"REQUEST\""),
];

const CASES: [(&str, &[Link<'_>]); 4] = [
    (
        "5 stages",
        &[
            stage("status >= 200"),
            stage("latency_ms > 5"),
            stage("service != \"nobody\""),
            stage("user.email or level != \"debug\""),
            stage("msg contains \"re\""),
        ],
    ),
    (
        "5 stages, a rest in the middle",
        &[
            stage("status >= 200"),
            stage("latency_ms > 5"),
            rest("service == \"billing\" or level == \"debug\""),
            stage("user.email or level != \"debug\""),
            stage("msg contains \"re\""),
        ],
    ),
    (
        "errors, then 4 slow stages",
        &[
            stage("level == \"error\""),
            SLOW[0],
            SLOW[1],
            SLOW[2],
            SLOW[3],
        ],
    ),
    // For comparison: what the first stage above saves.
    ("the 4 slow stages alone", &SLOW),
];

/// A pass from its opening to its last chunk, over a new container.
fn run(source: &Arc<SourceFile>, condition: Condition, threads: usize) -> (Duration, Count) {
    let source = Arc::clone(source) as Arc<dyn ReadAt>;
    let lines: Arc<dyn Container> = Arc::new(Lines::new(source, 0, None));
    let passes = Passes::new();
    let _workers = workers(&passes, threads);
    let test = Arc::new(ByCondition(condition));
    let started = Instant::now();
    let filtered = passes.open(&lines, "bench", test, 0, 0, Arc::new(|| ()));
    loop {
        let count = filtered.count();
        if count.done {
            return (started.elapsed(), count);
        }
        assert!(filtered.failure().is_none(), "the pass has failed");
        thread::sleep(Duration::from_micros(200));
    }
}

fn median(times: &mut [Duration]) -> f64 {
    times.sort_unstable();
    times[times.len() / 2].as_secs_f64()
}

fn write_lines(path: &Path) {
    let mut file = fs::File::create(path).expect("a file for temporary data");
    for number in 0..5_000 {
        let level = ["info", "error", "debug"][number % 3];
        writeln!(
            file,
            r#"{{"level":"{level}","service":"pay","path":"/v1/orders/{number}","status":200,"latency_ms":{number},"user":{{"email":"a@example.com"}},"tags":["web"],"msg":"request done"}}"#
        )
        .expect("it writes");
    }
}

fn main() {
    // `cargo test` runs this to see whether it works.
    let is_test = !std::env::args().any(|argument| argument == "--bench");
    let folder = tempfile::tempdir().expect("a folder for temporary data");
    let named = std::env::var_os("BIGJSON_BENCH_FILE").map(PathBuf::from);
    let path = named.unwrap_or_else(|| {
        let path = folder.path().join("lines.jsonl");
        write_lines(&path);
        path
    });
    let bytes = fs::read(&path).expect("it reads").len();
    let source = Arc::new(SourceFile::open(&path).expect("it opens"));
    let cores = thread::available_parallelism().map_or(1, usize::from);
    let mut all_threads = vec![1, cores.saturating_sub(PASS_SPARE_CORES).max(1)];
    all_threads.dedup();
    let runs = std::env::var("BIGJSON_BENCH_RUNS").ok();
    let runs = runs.and_then(|text| text.parse().ok()).unwrap_or(RUNS);
    let runs = if is_test { 1 } else { runs.max(1) };
    let picked = std::env::args()
        .skip(1)
        .find(|argument| !argument.starts_with('-'));
    println!("{bytes} bytes, {cores} cores, the median of {runs} runs");
    println!(
        "{:32}| threads | matches |  chain ms |   text ms | chain/text",
        ""
    );
    for (name, links) in CASES {
        if picked.as_ref().is_some_and(|word| !name.contains(word)) {
            continue;
        }
        let text = joined_text(links).expect("it compiles");
        for &threads in &all_threads {
            let (mut of_chain, mut of_text) = (Vec::new(), Vec::new());
            let mut matched = 0;
            for run_number in 0..runs {
                let chain = || run(&source, compile_chain(links).expect("it compiles"), threads);
                let copy = || run(&source, compile(&text).expect("it compiles"), threads);
                let ((chain_time, chain), (text_time, copy)) = if run_number % 2 == 0 {
                    let first = chain();
                    (first, copy())
                } else {
                    let first = copy();
                    (chain(), first)
                };
                assert_eq!(chain.matched, copy.matched, "{name}");
                assert_eq!(chain.density, copy.density, "{name}");
                matched = chain.matched;
                of_chain.push(chain_time);
                of_text.push(text_time);
            }
            let (chain, text) = (median(&mut of_chain), median(&mut of_text));
            println!(
                "{name:<32}| {threads:>7} | {matched:>7} | {:>9.1} | {:>9.1} | {:>10.3}",
                chain * 1e3,
                text * 1e3,
                chain / text
            );
        }
    }
}
