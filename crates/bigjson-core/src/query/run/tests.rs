//! The parts of a run, and its limits.

use std::cmp::Reverse;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::*;
use crate::cond::STACK_BYTES;
use crate::limits::{MIB, QUERY_MAX_STEPS, TESTED_RECORD_MAX_BYTES};
use crate::path::PathStep;
use crate::query::{Outputs, compile};
use crate::save::{Made, Maker};
use crate::table::{Form, Format, IDLE_MAX, Missing, json_text};

/// How long a test waits before it fails.
const PATIENCE: Duration = Duration::from_secs(60);

fn read(text: &str) -> Query {
    compile(text).unwrap_or_else(|error| {
        let text: String = text.chars().take(200).collect();
        panic!("{text}: {error:?}")
    })
}

fn record(text: &[u8]) -> Candidate<'_> {
    Candidate {
        text: Some(text),
        bytes: text.len() as u64,
        number: Some(1),
        key: None,
    }
}

/// Runs something on a thread as those of an export.
fn on_a_thread<T: Send>(run: impl FnOnce() -> T + Send) -> T {
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(STACK_BYTES);
        let thread = thread.spawn_scoped(scope, run).expect("a thread");
        thread.join().expect("it comes to its end")
    })
}

/// How a run ends, and its outputs as JSON.
fn run(query: &str, text: &str) -> (Ran, Vec<String>) {
    on_a_thread(|| {
        let mut outputs = Vec::new();
        let ran = read(query).run(
            &record(text.as_bytes()),
            &mut |output| {
                let json = json_text(output, 100 << 20).ok().expect("it is short");
                outputs.push(json.unwrap_or_else(|| "undefined".to_owned()));
                Ok(())
            },
            &Cancel::new(),
        );
        (ran.expect("nothing stops it"), outputs)
    })
}

#[track_caller]
fn gives(query: &str, text: &str, expected: &[&str]) {
    let (ran, outputs) = run(query, text);
    let shown: String = query.chars().take(200).collect();
    assert_eq!(ran, Ran::Done, "{shown}");
    assert_eq!(outputs, expected, "{shown}");
}

fn how_it_ends(query: &str, text: &str) -> Ran {
    run(query, text).0
}

/// What an export makes of a record as JSONL, behind bytes that are there already.
fn made(query: &str, text: &str) -> (Made, Vec<u8>) {
    on_a_thread(|| {
        let form = Form::new(Format::Jsonl, Missing::Omit, Vec::new());
        let maker = Outputs::new(Arc::new(read(query)), form);
        let mut out = b"before".to_vec();
        let made = maker.make(&record(text.as_bytes()), &mut out, &Cancel::new());
        (made.expect("nothing stops it"), out)
    })
}

// --------------------------------------------------------------- the parts

#[test]
fn only_the_named_fields_are_read() {
    fn written(path: &[PathStep]) -> String {
        let step = |step: &PathStep| match step {
            PathStep::Key(name) => format!(".{name}"),
            PathStep::Position(at) => format!("[{at}]"),
        };
        let steps: String = path.iter().map(step).collect();
        if steps.is_empty() {
            ".".to_owned()
        } else {
            steps
        }
    }
    for (query, paths) in [
        ("$.map(r => r.a)", &[".a"][..]),
        ("$.map(r => r.a.b)", &[".a.b"]),
        // A position can also be one of a text.
        ("$.map(r => r[\"c\"][0])", &[".c", ".c[0]"]),
        ("$.map(r => [r.a, r.a.b, r.a, r?.a])", &[".a", ".a.b"]),
        ("$.filter(a).map(r => r.a)", &[".a"]),
        ("$.filter(a).map(r => r.b)", &[".a", ".b"]),
        // Behind a `map` the name is another value.
        ("$.map(r => r.a).map(r => r.b)", &[".a"]),
        ("$.flatMap(r => r.a).filter(b)", &[".a"]),
        ("$.map(r => r)", &["."]),
        ("$.filter(a)", &[".a", "."]),
        // What a condition reads of the record, wherever it stands, and of the name of the step
        // as long as that is the record.
        (
            "$.map(r => r.l.filter(a == $record.b and r.c[0] and r.d[-1]))",
            &[".l", ".b", ".c[0]", ".d"],
        ),
        (
            "$.map(r => r.a).filter(b == $record.c).map(r => r.l.some(r.d))",
            &[".a", ".c"],
        ),
        (
            "$.map(r => r.l.map(r => r.l.some(r.d == . or r.d)))",
            &[".l"],
        ),
        // In the order in which `cond` has them.
        (
            "$.filter(any(l, a > $record.b)).map(r => r.l)",
            &[".l", ".b"],
        ),
        ("$.map(r => ({...r, x: r.a}))", &[".", ".a"]),
        // Inside of other functions, but not a name that hides it.
        ("$.map(r => r.l.map(x => x.a + r.b))", &[".l", ".b"]),
        ("$.map(r => r.l.map(r => r.a))", &[".l"]),
        // What follows a path is done with its value.
        ("$.map(r => r.a.b.trim().c)", &[".a.b"]),
        ("$.map(r => r.a.length)", &[".a"]),
        ("$.map(r => r.length)", &["."]),
        ("$.map(r => r.a[r.b].c)", &[".a", ".b"]),
        ("$.map(r => r.a[-1])", &[".a"]),
        ("$.map(r => 1)", &[]),
    ] {
        let places = Places::of(&read(query).tree);
        let found: Vec<_> = places.paths.iter().map(|path| written(path)).collect();
        assert_eq!(found, paths, "{query}");
    }
}

#[test]
fn a_position_can_be_one_of_a_text() {
    for value in [
        r#""h\u00e9😀""#,
        r#"["ab", ["c", {"b": "de"}]]"#,
        r#"[{"b": [1, "f"]}, "gh"]"#,
        r#"{"b": "ij", "0": 1}"#,
        "12",
        "null",
        "[]",
    ] {
        for links in [
            "[0]",
            "[1]",
            "[2]",
            "[9]",
            "[0][0]",
            "[1][0]",
            "[0].length",
            "[1].length",
            "[0].b",
            "[0].b[1]",
            "[1][1].b[1]",
            "[0][0][0].length",
            ".b[1]",
            ".b[0][0]",
        ] {
            let text = format!("{{\"a\": {value}}}");
            // Behind the `map` nothing is picked.
            let slow = run(&format!("$.map(r => [r.a]).map(l => l[0]{links})"), &text);
            assert_eq!(run(&format!("$.map(r => r.a{links})"), &text), slow);
            let whole = run(&format!("$.map(r => r{links})"), value);
            assert_eq!(whole, slow, "{links} of {value}");
        }
    }
    gives("$.map(r => r.a[1].length)", r#"{"a": "h😀"}"#, &["1"]);
}

#[test]
fn a_side_that_is_not_needed_is_not_run() {
    let too_much = "\"x\".padStart(1e12)";
    assert_eq!(
        how_it_ends(&format!("$.map(r => {too_much})"), "1"),
        Ran::Failed
    );
    for (body, result) in [
        ("r.no && MUCH", "undefined"),
        ("0 && MUCH", "0"),
        ("r.yes || MUCH", "1"),
        ("r.zero ?? MUCH", "0"),
        ("r.yes ? 2 : MUCH", "2"),
        ("r.no ? MUCH : 3", "3"),
        ("`${r.no}${MUCH}`", "undefined"),
    ] {
        let query = format!("$.map(r => {})", body.replace("MUCH", too_much));
        gives(&query, r#"{"yes": 1, "zero": 0, "l": [1, 2]}"#, &[result]);
    }
    for body in [
        "r.yes && MUCH",
        "r.no || MUCH",
        "r.no ?? MUCH",
        "r.no ? 2 : MUCH",
        "r.yes ? MUCH : 3",
    ] {
        let query = format!("$.map(r => {})", body.replace("MUCH", too_much));
        let ran = how_it_ends(&query, r#"{"yes": 1, "l": [1, 2]}"#);
        assert_eq!(ran, Ran::Failed, "{body}");
    }
}

#[test]
fn every_output_is_shown() {
    let query = "$.flatMap(r => r.l).filter(. != 2).flatMap(x => x).map(x => x.a ?? x)";
    let text = r#"{"l": [1, 2, [3, [4]], [], {"a": 5}, null]}"#;
    gives(query, text, &["1", "3", "[4]", "5", "null"]);
    gives("$.map(r => r.a)", "{}", &["undefined"]);
    assert_eq!(run("$.map(r => 1)", "{\"a\": 1,}"), (Ran::Broken, vec![]));
    let refused =
        read("$.map(r => 1)").run(&record(b"1"), &mut |_| Err(Error::Changed), &Cancel::new());
    assert!(matches!(refused, Err(Error::Changed)));
}

// -------------------------------------------------------------- the limits

/// A record with a list of so many numbers and their count.
fn numbers(count: usize) -> String {
    let items = vec!["1"; count].join(",");
    format!("{{\"n\": {count}, \"l\": [{items}]}}")
}

const MIB_: usize = MIB as usize;

#[test]
fn each_limit_fails_the_record_only() {
    let steps = "$.map(r => r.l.map(x => r.l.map(y => 1).length).length)";
    let output = "$.map(r => \" \".padStart(r.n))";
    let depth = "$.map(r => \" \".padStart(r.n).split(\"\").reduce((a, x) => [a], 0))";
    let n = |n: usize| format!("{{\"n\": {n}, \"l\": []}}");
    for (query, below, above) in [
        // Two steps or a little more for each item.
        (steps, numbers(1_000), numbers(4_000)),
        (output, n(21 * MIB_), n(192 * MIB_)),
        (depth, n(330), n(3_000)),
    ] {
        on_a_thread(|| {
            let form = Form::new(Format::Jsonl, Missing::Omit, Vec::new());
            let maker = Outputs::new(Arc::new(read(query)), form);
            let make = |text: &str| {
                let mut out = Vec::new();
                let made = maker.make(&record(text.as_bytes()), &mut out, &Cancel::new());
                (made.expect("nothing stops it"), out.len())
            };
            let plain = n(3);
            let small = make(&plain);
            assert_eq!(small.0, Made::Outputs(1), "{query}");
            assert_eq!(make(&below).0, Made::Outputs(1), "{query}");
            assert_eq!(make(&above), (Made::Failed, 0), "{query}");
            assert_eq!(make(&plain), small, "{query}");
        });
    }
}

#[test]
fn the_depth_is_that_of_the_value() {
    let rounds = "\" \".padStart(3000).split(\"\")";
    // One list of the last round is taken out and goes into the next one. The other one is
    // deeper, and hides how deep this one is.
    let query = format!("$.map(r => {rounds}.reduce((a, x) => [[a[1]], [0]], [0, [0]]))");
    gives(&query, "1", &["[[[0]],[0]]"]);
    let object = format!(
        "$.map(r => {rounds}.reduce((a, x) => ({{a: {{b: a.c}}, c: Object.values(a.a).slice(0, 0)}}), {{a: {{}}, c: []}}))"
    );
    gives(&object, "1", &["{\"a\":{\"b\":[]},\"c\":[]}"]);
    // Exactly the limit, and one round more.
    // `most`: the levels of the deepest value that a round makes on its way.
    for (wrap, levels, most) in [
        ("[a]", 1, 1),
        ("({a})", 1, 1),
        ("[1].map(y => a)", 1, 1),
        ("[].concat(a, [a])", 1, 1),
        ("[...[a]]", 1, 1),
        ("({...{a}})", 1, 1),
        ("Object.fromEntries([[\"a\", a]])", 1, 2),
        ("[[a, 1]].flatMap(y => y)", 1, 2),
        ("Object.entries({a})", 2, 2),
        ("[[a, 1]].filter(true).slice(0, 1)", 2, 2),
    ] {
        let rounds = (999 - most) / levels + 1;
        for (rounds, ran) in [(rounds, Ran::Done), (rounds + 1, Ran::Failed)] {
            let query = format!(
                "$.map(r => \" \".padStart({rounds}).split(\"\").reduce((a, x) => {wrap}, [])).map(x => 1)"
            );
            assert_eq!(how_it_ends(&query, "1"), ran, "{wrap}, {rounds} times");
        }
    }
}

#[test]
fn what_was_made_is_taken_back() {
    let items = |last: &str| format!("{{\"l\": [{}{last}]}}", "1,".repeat(999));
    let query = "$.flatMap(r => r.l).map(n => \"x\".padStart(n))";
    let (is_made, out) = made(query, &items("1"));
    assert_eq!(is_made, Made::Outputs(1_000));
    assert_eq!(out.len(), "before".len() + 1_000 * "\"x\"\n".len());
    let (is_made, out) = made(query, &items("1e12"));
    assert_eq!(is_made, Made::Failed);
    assert_eq!(out, b"before");
    let (is_made, out) = made(query, &format!("{} 1", items("1")));
    assert_eq!((is_made, &out[..]), (Made::Broken, &b"before"[..]));
}

#[test]
fn all_outputs_of_a_record_share_the_limit() {
    for (format, quotes, around) in [
        (Format::Jsonl, 2, 1),
        (Format::Json, 2, 2),
        (Format::Csv, 0, 2),
        (Format::Tsv, 0, 1),
    ] {
        // 16 MiB each with the quotes. What stands around an output does not count.
        let query = format!(
            "$.flatMap(r => r.l).map(n => ({{a: \" \".padStart({} + n)}}))",
            16 * MIB_
                - quotes
                - if format.is_table() {
                    0
                } else {
                    "{\"a\":}".len()
                }
        );
        on_a_thread(|| {
            let query = read(&query);
            let columns = if format.is_table() {
                query.columns().expect("it has one")
            } else {
                Vec::new()
            };
            let maker = Outputs::new(Arc::new(query), Form::new(format, Missing::Omit, columns));
            for (list, expected) in [
                ("[0,0,0,0]", Made::Outputs(4)),
                ("[0,0,0,1]", Made::Failed),
                ("[0,0,0,0,0]", Made::Failed),
            ] {
                let text = format!("{{\"l\": {list}}}");
                let mut out = Vec::new();
                let made = maker.make(&record(text.as_bytes()), &mut out, &Cancel::new());
                assert_eq!(
                    made.expect("nothing stops it"),
                    expected,
                    "{format:?} {list}"
                );
                if expected != Made::Failed {
                    assert_eq!(out.len(), 64 * MIB_ + 4 * around, "{format:?}");
                }
            }
        });
    }
}

#[test]
fn a_text_costs_a_step_for_each_part_of_it() {
    // Few steps to make it, and 2^20 or 2^25 numbers in its text of far less than 320 MB.
    let query = "$.map(r => String(r.l.reduce((a, x) => [a, a], 0)).length)";
    assert_eq!(how_it_ends(query, &numbers(20)), Ran::Done);
    assert_eq!(how_it_ends(query, &numbers(25)), Ran::Failed);
}

#[test]
fn a_large_record_that_is_handed_on() {
    let mut text = String::from("{\"a\": \"");
    text.extend(std::iter::repeat_n('x', 63 * MIB_));
    text.push_str("\"}");
    let (is_made, out) = made("$.map(r => r)", &text);
    assert_eq!(is_made, Made::Outputs(1));
    // Without the blank.
    assert_eq!(out.len(), "before".len() + text.len() - 1 + 1);

    let too_large = Candidate {
        text: None,
        bytes: TESTED_RECORD_MAX_BYTES + 1,
        number: Some(1),
        key: None,
    };
    let query = read("$.map(r => 1)");
    let mut each = |_: &Value<'_>| panic!("nobody knows whether it is valid");
    let ran = query.run(&too_large, &mut each, &Cancel::new());
    assert!(matches!(ran, Ok(Ran::Failed)));
}

#[test]
fn it_can_be_stopped() {
    let list = vec!["1"; 3_000].join(",");
    for (body, value) in [
        (
            "/(a|aa|b){30,60}c/.test(x.v)",
            format!("\"{}\"", "ab".repeat(30 * MIB_)),
        ),
        (
            "x.v.map(a => x.v.filter(a == . + 1).length)",
            format!("[{list}]"),
        ),
        (
            "x.v.toLowerCase().toUpperCase().toLowerCase().toUpperCase().toLowerCase().length",
            format!("\"{}\"", "É".repeat(15 * MIB_)),
        ),
    ] {
        // The first item is done at once, and tells that the second one comes.
        let query = format!("$.flatMap(r => [{{}}, r]).map(x => {body})");
        let text = format!("{{\"v\": {value}}}");
        let cancel = Cancel::new();
        let (started, start) = mpsc::channel();
        let signal = cancel.clone();
        let (result, ended) = on_a_thread(|| {
            thread::scope(|scope| {
                let stopper = scope.spawn(move || {
                    start.recv_timeout(PATIENCE).expect("it starts");
                    // It must not be done by then: the result says so.
                    thread::sleep(Duration::from_millis(10));
                    signal.cancel();
                    Instant::now()
                });
                let mut each = |_: &Value<'_>| {
                    let _ = started.send(());
                    Ok(())
                };
                let result = read(&query).run(&record(text.as_bytes()), &mut each, &cancel);
                let now = Instant::now();
                let stopped = stopper.join().expect("it does not panic");
                (result, now.saturating_duration_since(stopped))
            })
        });
        assert!(
            matches!(result, Err(Error::Cancelled)),
            "{body}: {result:?}"
        );
        assert!(ended < Duration::from_secs(1), "{body}: {ended:?}");
    }
}

/// The highest resident memory of this program so far, in bytes.
#[cfg(target_os = "linux")]
fn peak_memory() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("Linux has it");
    let line = status.lines().find_map(|line| line.strip_prefix("VmHWM:"));
    let kib = line.and_then(|line| line.trim().strip_suffix(" kB")?.parse::<u64>().ok());
    kib.expect("a number") * 1024
}

/// Each one is measured in a process of its own, which this test starts from its own program.
#[cfg(target_os = "linux")]
#[test]
fn memory_of_one_record() {
    const NUMBER: &str = "BIGJSON_TEST_MEMORY_OF";
    let loops = |count: usize| format!("{{\"l\": [{}]}}", vec!["1"; count].join(","));
    let cases: [(&str, &dyn Fn() -> String, Ran); 6] = [
        (
            "r.l.reduce((a, x) => a + a, \"ab\").length",
            &|| loops(40),
            Ran::Failed,
        ),
        (
            "r.l.reduce((a, x) => [...a, ...a], [1]).length",
            &|| loops(40),
            Ran::Failed,
        ),
        (
            "r.s.split(\"\").length",
            &|| format!("{{\"s\": \"{}\"}}", "x".repeat(60 * MIB_)),
            Ran::Failed,
        ),
        (
            "r.l.reduce((a, x) => [...a, x], []).length",
            &|| loops(10_000),
            Ran::Failed,
        ),
        // What stands for the most memory for each step.
        (
            "r.l.map(x => Object.entries({a: x})).length",
            &|| loops(3_000_000),
            Ran::Failed,
        ),
        (
            "r.l.reduce((a, x) => [...a, x], []).length",
            &|| loops(1_000),
            Ran::Done,
        ),
    ];
    if let Ok(number) = std::env::var(NUMBER) {
        let (body, text, ran) = &cases[number.parse::<usize>().expect("a number")];
        let ended = how_it_ends(&format!("$.map(r => {body})"), &text());
        assert_eq!(ended, *ran, "{body}");
        let peak = peak_memory();
        println!("{} MiB: {body}", peak / MIB);
        assert!(peak < 1_536 * MIB, "{body}: {} MiB", peak / MIB);
        return;
    }
    let program = std::env::current_exe().expect("it has a name");
    let name = thread::current().name().expect("a test has one").to_owned();
    for (number, (body, _, _)) in cases.iter().enumerate() {
        let mut child = std::process::Command::new(&program)
            .args(["--exact", &name, "--nocapture"])
            .env(NUMBER, number.to_string())
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("it starts");
        let start = Instant::now();
        let ended = loop {
            if let Some(ended) = child.try_wait().expect("it can be asked") {
                break ended;
            }
            if start.elapsed() > 3 * PATIENCE {
                child.kill().expect("it can be stopped");
                child.wait().expect("it ends");
                panic!("{body} takes too long");
            }
            thread::sleep(Duration::from_millis(10));
        };
        assert!(ended.success(), "{body}");
    }
}

#[test]
fn a_long_chain_runs() {
    let links = 20_000;
    let start = Instant::now();
    let nested = |open: &str, close: &str| {
        format!("{{\"v\": {}1{}}}", open.repeat(links), close.repeat(links))
    };
    for (first, link, text, result) in [
        ("0", " + r.one", "{\"one\": 1}".to_owned(), "20000"),
        ("r.one", " && r.one", "{\"one\": 1}".to_owned(), "1"),
        ("r.a", " ?? r.a", "{}".to_owned(), "undefined"),
        ("r.v", ".a", nested("{\"a\":", "}"), "1"),
        ("r.v", "[0]", nested("[", "]"), "1"),
        ("r.v", ".trim()", "{\"v\": \" a \"}".to_owned(), "\"a\""),
        ("\"\"", " + \"a\"", "{}".to_owned(), ""),
    ] {
        let chain = link.repeat(links);
        let query = format!("$.map(r => {first}{chain})");
        let long = format!("\"{}\"", "a".repeat(links));
        let result = if result.is_empty() { &long } else { result };
        gives(&query, &text, &[result]);
    }
    let steps = ".flatMap(x => [x]).filter(true)".repeat(1_000);
    gives(&format!("${steps}"), "7", &["7"]);
    assert!(start.elapsed() < 3 * PATIENCE);
}

/// A door that is closed at first. It opens also when a test fails.
#[derive(Default)]
struct Gate {
    is_open: Mutex<bool>,
    changed: Condvar,
}

impl Gate {
    fn open(&self) {
        *self.is_open.lock().expect("no panic") = true;
        self.changed.notify_all();
    }

    fn pass(&self) {
        let is_open = self.is_open.lock().expect("no panic");
        let wait = self
            .changed
            .wait_timeout_while(is_open, PATIENCE, |is_open| !*is_open);
        assert!(
            !wait.expect("no panic").1.timed_out(),
            "nobody opens the gate"
        );
    }
}

struct Opens<'g>(&'g Gate);

impl Drop for Opens<'_> {
    fn drop(&mut self) {
        self.0.open();
    }
}

#[test]
fn one_heavy_record_at_a_time() {
    let heavy_query = read(&format!(
        "$.map(r => \"x\".padStart({}).length)",
        100 * MIB_
    ));
    let small_query = read(&format!("$.map(r => \"x\".padStart({}).length)", 60 * MIB_));
    // With the signal, and without it.
    for is_stopped in [true, false] {
        let (limits, cancel) = (Limits::new(QUERY_MAX_STEPS, IDLE_MAX), Cancel::new());
        let (gate, inside) = (Gate::default(), AtomicUsize::new(0));
        let (at_gate, reached) = mpsc::channel();
        let run = |query: &Query, each: &mut dyn FnMut()| {
            let mut each = |_: &Value<'_>, _: &Work<'_>| {
                each();
                Ok(())
            };
            query.run_with(&limits, &record(b"1"), &cancel, &mut each)
        };
        thread::scope(|scope| {
            let _opens = Opens(&gate);
            let (run, gate, inside, heavy_query) = (&run, &gate, &inside, &heavy_query);
            let first = scope.spawn(move || {
                run(heavy_query, &mut || {
                    at_gate.send(()).expect("somebody waits");
                    gate.pass();
                })
            });
            reached
                .recv_timeout(PATIENCE)
                .expect("the first one is heavy");
            let others: Vec<_> = (0..3)
                .map(|_| {
                    scope.spawn(move || {
                        run(heavy_query, &mut || {
                            inside.fetch_add(1, Ordering::SeqCst);
                        })
                    })
                })
                .collect();
            assert!(
                limits.heavy.wait_for_waiting(3, PATIENCE),
                "the others wait"
            );
            // Who needs less goes on.
            assert!(matches!(run(&small_query, &mut || ()), Ok(Ran::Done)));
            assert_eq!(inside.load(Ordering::SeqCst), 0);
            if is_stopped {
                cancel.cancel();
            } else {
                gate.open();
            }
            for other in others {
                let ran = other.join().expect("it does not panic");
                assert!(matches!(
                    (is_stopped, ran),
                    (true, Err(Error::Cancelled)) | (false, Ok(Ran::Done))
                ));
            }
            gate.open();
            assert!(first.join().expect("it does not panic").is_ok());
        });
        let expected = if is_stopped { 0 } else { 3 };
        assert_eq!(inside.load(Ordering::SeqCst), expected);
        // It was given back.
        let ran = heavy_query.run_with(&limits, &record(b"1"), &Cancel::new(), &mut |_, _| Ok(()));
        assert!(matches!(ran, Ok(Ran::Done)));
    }
}

#[test]
fn deep_values_fit_the_stack() {
    let levels = 100_000;
    let list = format!("{}{}", "[".repeat(levels), "]".repeat(levels));
    let object = format!("{}1{}", "{\"a\":".repeat(levels), "}".repeat(levels));
    let made = "\" \".padStart(990).split(\"\").reduce((a, x) => [a], 0)";
    for deep in [&list, &object] {
        let text = format!("{{\"a\": {deep}, \"b\": {deep} }}");
        gives("$.map(r => r.a)", &text, &[deep]);
        gives("$.map(r => r.a == r.b)", &text, &["true"]);
        gives("$.map(r => [r.a].includes(r.b))", &text, &["true"]);
        let spread = format!("[{deep},1]");
        gives("$.map(r => [...[r.a], 1])", &text, &[&spread]);
        gives(
            "$.map(r => [...r.a].length + Object.keys({...r}).length)",
            &text,
            &[if deep.starts_with('[') { "3" } else { "2" }],
        );
        gives(
            "$.map(r => JSON.stringify(r.a).length)",
            &text,
            &[&deep.len().to_string()],
        );
    }
    let made_text = format!("{}0{}", "[".repeat(990), "]".repeat(990));
    let body = |body: &str| format!("$.map(r => {made}).map(v => {body})");
    gives(&body("v"), "1", &[&made_text]);
    let twice = format!("$.map(r => [{made}, {made}]).map(v => v[0] == v[1])");
    gives(&twice, "1", &["true"]);
    gives(&body("String(v).length"), "1", &["1981"]);

    // As deep in the text as it can be: one level for each call, list and object.
    for (open, close, levels) in [
        ("[1].map(x => ", ")", 1),
        ("[1].reduce((a, x) => ", ", 0)", 1),
        ("[", "][0]", 1),
        ("({a: ", "}).a", 2),
        ("[1, ", "].at(1)", 1),
        ("`${", "}`", 1),
        ("(true ? ", " : 0)", 2),
        ("(0 + ", ")", 1),
        ("Math.max(", ")", 1),
        ("Number(", ")", 1),
        ("(null ?? ", ")", 1),
        ("(1 == 1 && ", ")", 1),
        ("!", "", 1),
        ("[...[", "]]", 2),
        ("[1].flatMap(x => ({a: ", "}))", 3),
    ] {
        // The step and `String(…)` are two more.
        let nested = 198 / levels;
        let query = format!(
            "$.map(r => {made}).map(v => {}String(v).length{})",
            open.repeat(nested),
            close.repeat(nested)
        );
        let (ran, outputs) = run(&query, "1");
        assert_eq!((ran, outputs.len()), (Ran::Done, 1), "{open}");
    }
}

// ------------------------------------------------------- what is counted

/// How a run ends within so many steps, and its number of outputs.
fn within(steps: u64, query: &Query, text: &str) -> (Ran, usize) {
    let mut count = 0;
    let ran = query.run_with(
        &Limits::new(steps, IDLE_MAX),
        &record(text.as_bytes()),
        &Cancel::new(),
        &mut |_, _| {
            count += 1;
            Ok(())
        },
    );
    (ran.expect("nothing stops it"), count)
}

/// Whether a query comes to its end, but not within fewer steps than these.
fn takes_at_least(steps: u64, query: &str, text: &str) -> bool {
    on_a_thread(|| {
        let query = read(query);
        let ran = [steps - 1, QUERY_MAX_STEPS].map(|steps| within(steps, &query, text).0);
        ran == [Ran::Failed, Ran::Done]
    })
}

/// The steps that a query needs up to its first output.
fn cost(query: &str, text: &str) -> u64 {
    cost_below(1_000_000, query, text)
}

/// `most` is more than it needs. What is left of it is counted one by one.
fn cost_below(most: u64, query: &str, text: &str) -> u64 {
    spent_below(most, query, text).0
}

/// The steps up to the first output, and the bytes that were made.
fn spent_below(most: u64, query: &str, text: &str) -> (u64, u64) {
    on_a_thread(|| {
        let mut spent = None;
        let limits = Limits::new(most, IDLE_MAX);
        let ran = read(query).run_with(
            &limits,
            &record(text.as_bytes()),
            &Cancel::new(),
            &mut |_, work| {
                spent.get_or_insert_with(|| (work.used(), work.made()));
                Err(Stop::Refused)
            },
        );
        spent.unwrap_or_else(|| panic!("{ran:?}: {query}"))
    })
}

#[test]
fn a_test_without_steps_is_no_answer() {
    // Each of these matches, so with too few steps the record has failed. It is never
    // left out without a word.
    let text = r#"{"s": "aaaa", "t": "aaaa", "o": {"a": [1, 2]}, "p": {"a": [1, 2]}, "l": [1, 2]}"#;
    for body in [
        "/a{3}/.test(r.s)",
        "r.s == r.t",
        "r.o == r.p",
        "r.s <= r.t",
        "r.s != 1",
        "is(r.s, \"string\")",
        "is(r.l, \"unique\")",
        "is(r.l.map(x => x), \"unique\")",
        // Without steps the answer would be the other one.
        "!is([1, 1], \"unique\")",
        "!is(r.l.map(x => 1), \"unique\")",
        "r.l.includes(2)",
        "\"a\" in r.o",
    ] {
        let query = format!("$.flatMap(r => {body} ? [1] : [])");
        let enough = cost(&query, text);
        assert!(enough < 200, "{body}: {enough}");
        let query = read(&query);
        for steps in 0..enough {
            assert_eq!(
                within(steps, &query, text),
                (Ran::Failed, 0),
                "{body}: {steps}"
            );
        }
        assert_eq!(within(enough, &query, text), (Ran::Done, 1), "{body}");
    }
    // The same for a condition: in a step at the record, in one behind another one, and in a
    // method.
    for condition in [
        "s matches /a{3}/",
        "s == t",
        "o == p",
        "s <= t",
        "s != 1",
        "s is string",
        "l is unique",
        "l contains 2",
        "any(l, . == 2)",
        "not (l is empty)",
        "not (s == \"b\")",
        "missing(x)",
        "$record.s == t",
        "\"aaaa\"",
        "sum(l, .) == 3",
    ] {
        for (before, after) in [
            ("$.filter(", ")"),
            ("$.map(r => r).filter(", ")"),
            ("$.map(r => ({...r})).filter(", ")"),
            ("$.flatMap(r => [r].filter(", "))"),
            ("$.flatMap(r => [{...r}].some(", ") ? [1] : [])"),
        ] {
            let query = format!("{before}{condition}{after}");
            let enough = cost(&query, text);
            assert!(enough < 200, "{query}: {enough}");
            let read = read(&query);
            for steps in 0..enough {
                let ran = within(steps, &read, text);
                assert_eq!(ran, (Ran::Failed, 0), "{query}: {steps}");
            }
            assert_eq!(within(enough, &read, text), (Ran::Done, 1), "{query}");
        }
    }
}

#[test]
fn items_behind_the_one_that_decides_cost_nothing() {
    let cost = |body: &str, items: &str| {
        cost(
            &format!("$.map(r => r.l.{body})"),
            &format!("{{\"l\": [{items}]}}"),
        )
    };
    for (body, does_end) in [
        ("some(. == 1)", true),
        ("find(. == 1)", true),
        ("every(. != 1)", true),
        ("some(. == 2)", false),
        ("find(. == 2)", false),
        ("every(. != 2)", false),
        ("filter(. == 1)", false),
    ] {
        let is_same = cost(body, "0, 1") == cost(body, "0, 1, 0, 0, 0");
        assert_eq!(is_same, does_end, "{body}");
    }
}

#[test]
fn long_names_cost_what_long_texts_do() {
    // Two names of 128 KiB that differ at their end. In the objects they are parts of the
    // record, which cost nothing to hand on, and the texts were made before. So nothing but the
    // comparing is counted for them.
    let long = "x".repeat(MIB_ / 8 - 1);
    let text =
        format!("{{\"s\": \"{long}a\", \"t\": \"{long}b\", \"l\": [1,2,3,4,5,6,7,8,9,10,11]}}");
    let many = "Object.fromEntries([[r.s, 1]].concat(\
                r.l.map(x => [String(x), 1]), r.l.map(x => [\"a\" + x, 1])))"
        .replace("\"a\" + x", "\"a\" + String(x)");
    let made = format!(
        "$.map(r => ({{l: r.l, s: r.s + \"\", t: r.t + \"\", js: r.s, jt: r.t, \
         a: Object.fromEntries([[r.s, 1]]), b: Object.fromEntries([[r.t, 1]]), \
         c: Object.fromEntries([[r.s, 1]]), many: {many}, more: {many}}}))"
    );
    for (body, kib) in [
        ("p.a == p.b", 256),
        ("p.a == p.c", 256),
        ("p.s in p.a", 128),
        ("p.t in p.a", 128),
        ("p.a[p.t]", 128),
        ("({...p.a, ...p.b})", 256),
        // Reading the two texts costs as much.
        ("Object.fromEntries([[p.js, 1], [p.jt, 1]])", 2 * 256),
        // With more names than are compared one with the other.
        ("({...p.many, ...p.many})", 6 * 256),
        ("p.many == p.more", 5 * 256),
    ] {
        let query = |rounds: &str| {
            format!("{made}.map(p => p.l{rounds}.map(x => {{ BODY }}).length)")
                .replace("{ BODY }", body)
        };
        let rounds = cost(&query(""), &text) - cost(&query(".slice(0, 1)"), &text);
        assert!(rounds >= 10 * kib, "{body}: {rounds} steps for ten rounds");
    }
}

#[test]
fn members_that_are_not_there_are_gone_over_too() {
    let deep = |value: &str, rounds: &str| {
        format!(
            "$.map(r => [[Object.fromEntries(r.l.map((x, i) => [String(i), {value}])), \
             \" \".padStart(997).split(\"\").reduce((a, x) => [a], 0)]]\
             .map(p => r.l{rounds}.map(x => [[[[p[0]]]]].length).length))"
        )
    };
    let text = numbers(1_000);
    let per_round = |value: &str| {
        let rounds = cost(&deep(value, ".slice(0, 11)"), &text);
        (rounds - cost(&deep(value, ".slice(0, 1)"), &text)) / 10
    };
    assert!(per_round("1") >= 1_000);
    assert!(per_round("undefined") >= 1_000);
    // The same for the text of such an object.
    let written = |rounds: &str| {
        format!(
            "$.map(r => [Object.fromEntries(r.l.map((x, i) => [String(i), undefined]))]\
             .map(o => r.l{rounds}.map(x => String(o)).length))"
        )
    };
    let rounds = cost(&written(".slice(0, 11)"), &text) - cost(&written(".slice(0, 1)"), &text);
    assert!(rounds >= 10_000, "{rounds}");
}

#[test]
fn the_whole_length_of_a_text_is_counted() {
    let kib = 1024;
    let long = "x".repeat(12 * MIB_);
    let text = format!("{{\"a\": \"{long}\", \"b\": \"{long}\"}}");
    // Picking reads both once, looking at the text of each one does it again, and so does
    // comparing, which `cond` counts for one of them: they are read side by side.
    let picked = 24 * kib;
    for body in ["r.a == r.b", "r.a <= r.b", "[r.a] == [r.b]"] {
        let query = format!("$.map(r => {body})");
        assert!(
            takes_at_least(picked + 24 * kib + 12 * kib, &query, &text),
            "{body}"
        );
    }
    // No match can begin in these, and a search finds that out at once. The text is read once
    // for its value and once for the search.
    for pattern in ["/b/", "/[ab]{20}c/", "/(?i)stra\u{df}e/"] {
        let query = format!("$.map(r => {pattern}.test(r.a))");
        assert!(
            takes_at_least(picked + 24 * kib, &query, &text),
            "{pattern}"
        );
    }
    let query = "$.map(r => is(r.a, \"email\"))";
    // The same for one text.
    assert!(takes_at_least(picked + 12 * kib + 12 * kib, query, &text));
    // A text with an escape is made anew: read once more, and 32 bytes for a step.
    let text = format!("{{\"a\": \"\\n{}\"}}", "x".repeat(MIB_));
    assert!(takes_at_least(35 * kib, "$.map(r => r.a.length)", &text));
    // One letter of two bytes becomes three of them.
    let text = format!("{{\"a\": \"{}\"}}", "\u{390}".repeat(16 * 1024));
    let more =
        cost("$.map(r => r.a.toUpperCase())", &text) - cost("$.map(r => r.a.toLowerCase())", &text);
    assert_eq!(more, 2 * kib);
}

#[test]
fn no_record_pays_for_the_first_search() {
    for query in [
        "$.map(r => /a/.test(r.a))",
        "$.filter(a matches /a/)",
        "$.map(r => [1].filter(/1/ or r.a matches /a/))",
    ] {
        let query = read(query);
        assert_eq!(within(100, &query, "{\"a\": \"a\"}"), (Ran::Done, 1));
    }
}

#[test]
fn getting_ready_can_be_stopped() {
    for query in [
        "$.map(r => /a/.test(r.a))",
        "$.filter(a matches /a/)",
        "$.map(r => [1].filter(/1/))",
    ] {
        let query = read(query);
        let cancel = Cancel::new();
        cancel.cancel();
        let ran = query.run(&record(b"{}"), &mut |_| Ok(()), &cancel);
        assert!(matches!(ran, Err(Error::Cancelled)), "{ran:?}");
        assert!(query.prepared.get().is_none(), "it was not made to its end");
        // Another export of the same query is not harmed.
        let ran = query.run(&record(b"{}"), &mut |_| Ok(()), &Cancel::new());
        assert!(matches!(ran, Ok(Ran::Done)), "{ran:?}");
    }
}

/// Within a limit `cond` counts a text in full, however long it is.
#[test]
fn a_condition_counts_all_of_a_long_text() {
    let mib = 1024;
    let text = format!("{{\"a\": \"{}\", \"l\": [1, 2, 3]}}", "x".repeat(6 * MIB_));
    // To read the record costs its length once.
    let read = 6 * mib;
    for (query, scans) in [
        // The search, or the text and what is done with it.
        ("$.filter(not \"b\")", 1),
        ("$.map(r => r.l.filter(not ($raw contains \"b\")))", 3),
        ("$.map(r => r.a).filter(not \"b\")", 1),
        ("$.map(r => [r.a].filter(not \"b\"))", 1),
        ("$.map(r => [r.a + \"\"].filter(not \"b\"))", 1),
    ] {
        assert!(
            takes_at_least(read + scans * 6 * mib, query, &text),
            "{query}"
        );
    }
}

#[test]
fn what_a_condition_reads_of_names_is_found_once() {
    let long = "x".repeat(64 * 1024);
    let text = format!("{{\"a\": \"{long}\", \"b\": 1}}");
    // The name has a made object, whose JSON takes 2,048 steps and is read 65 KiB at a time.
    let cost = |list: &str, condition: &str| {
        let query = format!("$.map(r => ({{...r, c: 2}})).map(v => {list}.every({condition}))");
        cost(&query, &text)
    };
    let one = cost("[1]", "v.b == 1");
    assert!(one > cost("[1]", ". == 1") + 2_048 + 64);
    // Not for each item, and written once for several paths.
    assert!(cost("[1, 1, 1]", "v.b == 1") < one + 64);
    assert!(cost("[1]", "v.b == 1 and v.c == 2 and v.b == v.b") < one + 512);
    assert!(cost("[1]", "v.b == 1 and v.c == 2") > one + 64);
}

#[test]
fn a_condition_sees_what_json_would_say() {
    let text = r#"{"n": 1.0, "o": {"a": 1, "a": 2}, "s": "\u0061"}"#;
    for (list, condition, kept) in [
        // Made numbers, also one whose digits a double does not have.
        (
            "[9007199254740992.5, 0.5]",
            ". is integer",
            "[9007199254740992]",
        ),
        ("[r.n, 1.0, -0]", "text(.) in [\"1\", \"0\"]", "[1,0]"),
        ("[Math.max(1, 2)]", ". == 2", "[2]"),
        // What is not there is missing by itself and in an object, and `null` in a list.
        ("[r.x, [r.x], {a: r.x}]", "missing(.)", "[null]"),
        ("[r.x, [r.x], {a: r.x}]", "exists(.[0])", "[[null]]"),
        ("[r.x, [r.x], {a: r.x}]", ". is empty", "[{}]"),
        // Values of the file are as they are written.
        (
            "[r.o, {...r.o}]",
            "text(.) contains \"1\"",
            "[{\"a\":1,\"a\":2}]",
        ),
        ("[r.s, [r.s]]", "\"\\\\u0061\"", "[[\"\\u0061\"]]"),
        ("[r.s, r.s + \"\"]", "\"a\"", "[\"\\u0061\",\"a\"]"),
        ("[true, null, \"\", 0]", ".", "[true,\"\",0]"),
    ] {
        let list = format!("$.map(r => {list}.filter({condition}))");
        gives(&list, text, &[kept]);
    }
}

#[test]
fn outputs_and_texts_share_what_is_gone_over() {
    // Ten blanks in each value.
    let text = "{\"a\": [          1], \"l\": [1, 2, 3, 4]}";
    for query in [
        "$.flatMap(r => r.l.map(x => r.a))",
        "$.map(r => r.l.map(x => String(r.a)).length)",
        "$.flatMap(r => [r.a, r.a, String(r.a), String(r.a)])",
    ] {
        let form = Form::new(Format::Jsonl, Missing::Omit, Vec::new());
        let maker = Outputs::new(Arc::new(read(query)), form);
        let make = |idle| {
            let limits = Limits::new(QUERY_MAX_STEPS, idle);
            let made = maker.make_within(
                &limits,
                &record(text.as_bytes()),
                &mut Vec::new(),
                &Cancel::new(),
            );
            made.expect("nothing stops it")
        };
        assert_eq!(make(39), Made::Failed, "{query}");
        assert!(matches!(make(40), Made::Outputs(_)), "{query}");
    }
}

// ----------------------------------------------------------- small rules

#[test]
fn made_objects_are_equal_by_name() {
    let text = r#"{"a": 1, "b": 2}"#;
    for (body, result) in [
        ("({a: 1}) == ({b: 1})", "false"),
        ("({a: 1}) == ({a: 1})", "true"),
        ("({a: 1, b: 2}) == ({b: 2, a: 1})", "true"),
        ("({a: 1, b: 2}) == ({a: 1, c: 2})", "false"),
        ("({...r}) == ({b: r.b, a: r.a})", "true"),
        ("({a: r.x}) == ({b: r.x})", "false"),
    ] {
        gives(&format!("$.map(r => {body})"), text, &[result]);
    }
}

#[test]
fn the_last_of_two_members_counts_everywhere() {
    let text = r#"{"o": {"a": 1, "b": 2, "\u0061": 3}, "t": "{\"a\": 1, \"a\": 3}"}"#;
    for query in [
        "$.map(r => r.o.a)",
        "$.map(r => r.o).map(o => o.a)",
        "$.map(r => [r.o][0][\"a\"])",
        "$.map(r => JSON.parse(r.t).a)",
        "$.map(r => ({...r.o}).a)",
    ] {
        gives(query, text, &["3"]);
    }
}

#[test]
fn numbers_beyond_a_double() {
    let text = r#"{"big": -1e400, "small": 1e-400, "t": "-1e400"}"#;
    for body in [
        "r.big - 1",
        "-r.big",
        "r.big * 2",
        "Math.min(r.big, 1)",
        "Math.floor(r.big)",
        "Math.abs(r.big)",
        "Number(r.t)",
    ] {
        gives(&format!("$.map(r => {body})"), text, &["undefined"]);
    }
    gives("$.map(r => Math.max(r.big, 1))", text, &["1"]);
    gives(
        "$.map(r => [r.big, !r.small, r.small || 5, r.small ? 1 : 2])",
        text,
        &["[-1e400,true,5,2]"],
    );
}

// ------------------------------------------- every operation, at its worst

#[test]
fn work_asks_the_signal_often() {
    let cancel = Cancel::new();
    let work = Work::new(&cancel, &LIMITS);
    assert_eq!(work.spend(1_000), Ok(()));
    cancel.cancel();
    let steps = (0..).take_while(|_| work.spend(1) == Ok(())).count();
    assert!(steps < 1_024, "{steps}");
    assert_eq!(work.spend(2_000), Err(Stop::Cancelled));
    // Writing can take long and has no signal of its own, so it is asked before, always.
    let work = Work::new(&cancel, &LIMITS);
    assert_eq!(work.json(&Value::Null), Err(Stop::Cancelled));
    let form = Form::new(Format::Jsonl, Missing::Omit, Vec::new());
    let maker = Outputs::new(Arc::new(read("$.map(r => 1)")), form);
    let made = maker.make(&record(b"1"), &mut Vec::new(), &cancel);
    assert!(matches!(made, Err(Error::Cancelled)), "{made:?}");
}

#[test]
fn looking_among_many_made_members_is_counted() {
    let members: Vec<_> = (0..12_800).map(|at| format!("\"{at}\":1")).collect();
    let text = format!("{{\"o\": {{{}}}}}", members.join(","));
    let query = |body: &str| format!("$.map(r => ({{...r.o}})).map(o => {body})");
    let one = cost(&query("[o.a].length"), &text);
    let three = cost(&query("[o.a, o.b, o[\"c\"]].length"), &text);
    assert!(three - one >= 2 * 200, "{three} and {one}");
}

/// How much an operation touches in one round of a loop, as the least that it has to cost by
/// the Queries reference, 14.1.
#[derive(Clone, Copy, Debug)]
enum Least {
    /// It touches nothing that has a size.
    Nothing,
    /// So many times each KiB of a large value.
    Kib(u64),
    /// Each item of a list, or each character: one for every two bytes.
    Items,
    /// Each member of an object: one for every 16 bytes.
    Members,
    /// Each eighth item: `[i]` and `length`.
    Eighth,
    /// Each eighth member: `.name`.
    EighthMember,
    /// Each 64th member: names that were made are only compared.
    Names,
    /// 32 bytes of a text that is made, and so many times each KiB.
    Made(u64),
}
use Least::{Eighth, EighthMember, Items, Kib, Made as MadeText, Members, Names, Nothing};

/// Every operation of the language that touches bytes, items or members, on a value `v` that
/// was made before, with the fields of [`worst_record`] and [`WORST_VALUES`]. The task list of
/// this package has the same table in words.
///
/// Behind the least that a round has to cost stand the steps that it does cost, on values of
/// 16 KiB, and the bytes that it makes. They are exact, so that no charge can go, come or change
/// without a sign. Who changes one on purpose sees here what it does to all operations.
const OPERATIONS: &[(&str, Least, u64, u64)] = &[
    // Texts that were made.
    ("v.t.length", Kib(1), 17, 0),
    ("v.t[v.n - 1]", Kib(1), 25, 1),
    ("v.t.at(-1)", Kib(1), 20, 1),
    ("v.t.slice(-1)", Kib(1), 20, 1),
    ("v.t.slice(1)", MadeText(0), 530, 16383),
    ("v.t.includes(\"y\")", Kib(1), 19, 0),
    ("v.t.includes(v.u)", Kib(2), 36, 0),
    ("v.t.includes(v.half)", Kib(1), 29, 0),
    ("\"a\".includes(v.t)", Nothing, 4, 0),
    ("v.t.startsWith(v.u)", Kib(1), 20, 0),
    ("v.t.endsWith(v.u)", Kib(1), 20, 0),
    ("v.t.toLowerCase()", MadeText(0), 529, 16384),
    ("v.t.toUpperCase()", MadeText(0), 529, 16384),
    ("v.t.trim()", Kib(1), 529, 16384),
    ("v.blank.trim()", Kib(1), 17, 0),
    ("v.t.split(\"y\")", Kib(1), 532, 16432),
    ("v.t.split(\"\")", Items, 32786, 802816),
    ("v.t.split(v.u)", MadeText(2), 549, 16432),
    ("v.t.split(v.half)", Kib(1), 542, 16432),
    ("\"a\".split(v.t)", Nothing, 4, 0),
    ("v.t.replaceAll(\"y\", \"\")", MadeText(0), 532, 16384),
    ("v.t.replaceAll(\"\", \"y\")", Items, 17429, 32769),
    ("v.t.replaceAll(v.u, \"\")", MadeText(2), 549, 16384),
    ("\"a\".replaceAll(v.t, \"\")", Nothing, 6, 1),
    ("\"a\".replaceAll(\"b\", v.t)", Nothing, 7, 1),
    ("\"a\".replaceAll(\"a\", v.t)", MadeText(0), 519, 16384),
    ("v.t.padStart(3)", Kib(1), 530, 16384),
    ("\"a\".padStart(3, v.t)", Kib(1), 22, 3),
    ("\"a\".padStart(v.n * 2)", MadeText(0), 521, 16384),
    ("v.t + \"a\"", MadeText(0), 516, 16385),
    ("`${v.t}`", MadeText(0), 513, 16384),
    ("String(v.t)", MadeText(0), 513, 16384),
    ("[v.t, 1].join()", MadeText(0), 1032, 32866),
    ("JSON.stringify(v.t)", MadeText(0), 514, 16386),
    ("v.t == v.u", Kib(1), 21, 0),
    ("v.t < v.u", Kib(1), 21, 0),
    ("[v.t].includes(v.u)", Kib(1), 536, 16432),
    ("/y/.test(v.t)", Kib(2), 594, 0),
    ("/[ab]{20}c/.test(v.t)", Kib(2), 1074, 0),
    ("/(?i)stra\u{df}e/.test(v.t)", Kib(2), 914, 0),
    ("/(x|xx)*y/.test(v.t)", Kib(2), 690, 0),
    ("Number(v.t)", Kib(1), 17, 0),
    ("Number(v.digits)", Kib(1), 17, 0),
    ("JSON.parse(v.json)", Kib(1), 531, 16385),
    ("JSON.parse(v.blank)", Kib(1), 17, 0),
    ("is(v.t, \"string\")", Nothing, 1, 0),
    ("is(v.t, \"empty\")", Nothing, 1, 0),
    ("is(v.t, \"unique\")", Nothing, 1, 0),
    ("is(v.t, \"email\")", Kib(1), 18, 0),
    ("is(v.t, \"uuid\")", Kib(1), 18, 0),
    ("is(v.t, \"date-time\")", Kib(1), 18, 0),
    ("is(v.t, \"date\")", Kib(1), 18, 0),
    ("is(v.t, \"ipv4\")", Kib(1), 18, 0),
    ("is(v.t, \"url\")", Kib(1), 18, 0),
    ("is(v.digits, \"int\")", Kib(1), 17, 0),
    ("is(v.digits, \"numeric\")", Kib(1), 17, 0),
    ("is(v.json, \"json\")", Kib(1), 35, 0),
    ("v.t in v.o", Members, 1038, 0),
    // Texts of the record, with an escape at their end.
    ("v.e.length", MadeText(0), 546, 16383),
    ("v.e == v.f", MadeText(0), 1078, 32766),
    ("v.e < v.f", MadeText(0), 1078, 32766),
    ("v.e + \"\"", MadeText(0), 1044, 32766),
    ("is(v.e, \"date\")", MadeText(0), 546, 16383),
    ("[v.e] == [v.f]", MadeText(0), 1083, 32958),
    ("!v.e", Nothing, 1, 0),
    // Lists of the record.
    ("v.l.length", Eighth, 1042, 0),
    ("v.l[v.n]", Eighth, 1046, 0),
    ("v.l.at(-1)", Items, 9252, 0),
    ("v.l.slice(-1)", Items, 16420, 48),
    ("v.l.slice(0, 0)", Items, 8212, 0),
    ("v.l.concat()", Items, 8210, 393216),
    ("[...v.l]", Items, 8210, 393216),
    ("v.l.map(y => 0)", Items, 16402, 393216),
    ("v.l.filter(false)", Items, 16402, 0),
    ("v.l.flatMap(y => [])", Items, 16402, 0),
    ("[1].flatMap(y => v.l)", Items, 8214, 393264),
    ("v.l.some(false)", Items, 16402, 0),
    ("v.l.every(true)", Items, 16402, 0),
    ("v.l.find(false)", Items, 16402, 0),
    ("v.l.reduce((a, y) => 0)", Items, 16401, 0),
    ("v.l.includes(2)", Items, 16403, 0),
    ("v.l.join(\"\")", Items, 16403, 8192),
    ("String(v.l)", MadeText(0), 531, 16385),
    ("v.l == v.k", Items, 16441, 0),
    ("v.l == [...v.k]", Items, 49208, 1179648),
    ("v.l == v.b", Kib(1), 44, 0),
    ("is(v.l, \"array\")", Nothing, 1, 0),
    ("is(v.l, \"empty\")", Nothing, 1, 0),
    ("is(v.l, \"unique\")", Items, 8248, 0),
    ("is(v.distinct, \"unique\")", Members, 2061, 0),
    ("!v.l", Nothing, 1, 0),
    ("v.l == 1", Nothing, 2, 0),
    ("v.l < v.l", Nothing, 4, 0),
    ("v.l + 1", Nothing, 3, 0),
    ("Array.isArray(v.l)", Nothing, 1, 0),
    // The same as they are made.
    ("v.ml.length", Nothing, 1, 0),
    ("v.ml[v.n]", Nothing, 5, 0),
    ("v.ml.slice(1)", Items, 8193, 393168),
    ("v.ml.slice(-1)", Nothing, 4, 48),
    ("v.ml.concat()", Items, 8193, 393216),
    ("[...v.ml]", Items, 8193, 393216),
    ("v.ml.map(y => 0)", Items, 16385, 393216),
    ("v.ml.filter(false)", Items, 16385, 0),
    ("v.ml.flatMap(y => [])", Items, 16385, 0),
    ("v.ml.some(false)", Items, 16385, 0),
    ("v.ml.every(true)", Items, 16385, 0),
    ("v.ml.find(false)", Items, 16385, 0),
    ("v.ml.reduce((a, y) => 0)", Items, 16384, 0),
    ("v.ml.includes(2)", Items, 16386, 0),
    ("v.ml.join(\"\")", Items, 16386, 8192),
    ("v.ml == v.mk", Items, 40964, 786432),
    ("JSON.stringify(v.ml)", Items, 8714, 16385),
    ("is(v.ml, \"unique\")", Items, 16961, 16385),
    // Objects of the record, and as they are made.
    ("v.o.zz", EighthMember, 139, 0),
    ("v.o[\"z\" + \"z\"]", EighthMember, 144, 2),
    ("\"zz\" in v.o", Members, 1036, 0),
    ("Object.keys(v.o)", Members, 3129, 98400),
    ("Object.values(v.o)", Members, 3129, 98400),
    ("Object.entries(v.o)", Members, 5179, 246000),
    ("({...v.o})", Members, 3173, 98400),
    ("v.o == v.p", Members, 6185, 0),
    ("v.o == ({...v.p})", Members, 10502, 246000),
    ("is(v.o, \"object\")", Nothing, 1, 0),
    ("is(v.o, \"empty\")", Nothing, 1, 0),
    ("v.mo.zz", Names, 18, 0),
    ("v.mo[\"z\" + \"z\"]", Names, 23, 2),
    ("\"zz\" in v.mo", Members, 1028, 0),
    ("Object.keys(v.mo)", Members, 2051, 98400),
    ("Object.values(v.mo)", Members, 2051, 98400),
    ("Object.entries(v.mo)", Members, 4101, 246000),
    ("Object.fromEntries(v.me)", Members, 2095, 98400),
    ("({...v.mo})", Members, 2095, 98400),
    ("v.mo == v.mp", Members, 5217, 98400),
    ("JSON.stringify(v.mo)", Members, 1314, 9140),
    ("JSON.stringify(v.none)", Members, 1027, 2),
    ("is(v.none, \"empty\")", Members, 1026, 0),
    // Blanks and digits, which are no items.
    ("v.b.length", Kib(1), 19, 0),
    ("v.b[0]", Kib(1), 20, 0),
    ("v.b == v.c", Kib(1), 46, 0),
    ("v.b == [2]", Kib(1), 41, 144),
    ("[...v.b]", Kib(1), 19, 48),
    ("String(v.b)", Kib(1), 19, 3),
    ("JSON.stringify([v.b])", Kib(1), 21, 53),
    ("is(v.b, \"unique\")", Kib(1), 54, 0),
    ("is(v.b, \"empty\")", Kib(1), 18, 0),
    ("v.d + 0", Kib(1), 20, 0),
    ("-v.d", Kib(1), 18, 0),
    ("!v.d", Kib(1), 18, 0),
    ("v.d == v.d2", Kib(1), 38, 0),
    ("v.d < v.d2", Kib(1), 38, 0),
    ("[v.d] == [v.d2]", Kib(1), 43, 192),
    ("[v.d][0] == [v.d2][0]", Kib(1), 46, 96),
    ("Math.max(v.d, 1)", Kib(1), 19, 0),
    ("Math.floor(v.d)", Kib(1), 18, 0),
    ("Number(v.d)", Nothing, 1, 0),
    ("`${v.d}`", MadeText(0), 514, 16387),
    ("[v.d].join()", MadeText(0), 517, 16435),
    ("is(v.d, \"integer\")", Kib(1), 18, 0),
    ("\"a\"[v.d]", Kib(1), 20, 0),
    // The first item is large, and nobody asks for it.
    ("is(v.deep, \"empty\")", Nothing, 1, 0),
    ("v.deep.length", Kib(1), 19, 0),
    // Made texts that are put together, copied or handed on in a list or an object.
    ("[1, 2].join(v.t)", MadeText(0), 521, 16482),
    ("[v.t, v.t].join(\"\")", MadeText(3), 2057, 65632),
    ("\"a\" + \"b\" + v.t", MadeText(0), 518, 16386),
    ("v.t + v.t", MadeText(3), 1029, 32768),
    ("({a: v.t})", MadeText(0), 513, 16480),
    ("v.mt.map(y => y)", MadeText(0), 515, 16432),
    ("v.mt.filter(true)", MadeText(0), 515, 16432),
    ("v.mt.find(true)", MadeText(0), 515, 16384),
    ("v.mt.flatMap(y => y)", MadeText(0), 515, 16432),
    ("[1].flatMap(y => v.mt)", MadeText(0), 518, 16480),
    ("[...v.mt]", MadeText(0), 514, 16432),
    ("[...[v.mt][0]]", MadeText(0), 518, 16480),
    ("v.mt.slice(0)", MadeText(0), 515, 16432),
    ("v.mt.concat()", MadeText(0), 514, 16432),
    ("[].concat(v.t)", MadeText(0), 515, 16432),
    ("v.mt[0]", MadeText(0), 514, 16384),
    ("[v.mt][0][0]", MadeText(0), 518, 16432),
    ("v.mt.at(0)", MadeText(0), 514, 16384),
    ("v.mt.reduce((a, y) => y, 0)", MadeText(0), 516, 16384),
    ("v.mt.reduce((a, y) => y)", MadeText(0), 514, 16384),
    ("v.mt.includes(v.u)", Kib(1), 22, 0),
    ("Object.values(v.ot)", MadeText(0), 515, 16480),
    ("Object.entries(v.ot)", MadeText(0), 517, 16624),
    ("Object.keys(v.ot)", MadeText(0), 515, 16480),
    ("({...v.ot})", MadeText(0), 515, 16480),
    ("v.ot.a", MadeText(0), 513, 16384),
    ("[v.ot][0].a", MadeText(0), 517, 16432),
    ("Object.fromEntries(v.nt)", MadeText(0), 515, 16480),
    (
        "Object.fromEntries([[v.t, 1], [v.u, 1]])",
        MadeText(3),
        2093,
        66016,
    ),
    (
        "Object.fromEntries([[v.t, 1], [v.t, 2], [v.u, 1]])",
        MadeText(3),
        3188,
        99024,
    ),
    // Objects with long names.
    ("Object.keys(v.w)", Kib(3), 56, 192),
    ("Object.values(v.w)", Kib(3), 56, 192),
    ("Object.entries(v.w)", Kib(4), 60, 480),
    ("({...v.w})", Kib(4), 72, 192),
    ("({...v.w, ...v.w})", Kib(8), 178, 384),
    ("Object.keys(v.we)", Kib(8), 277, 8288),
    ("Object.keys(v.jw)", MadeText(3), 568, 16576),
    ("({...v.jw})", MadeText(3), 584, 16576),
    ("Object.keys(v.mw)", Nothing, 5, 192),
    ("({...v.mw})", Kib(1), 21, 192),
    ("Object.keys(v.ow)", MadeText(0), 517, 16576),
    ("({...v.ow})", MadeText(1), 533, 16576),
    ("({...v.ow, ...v.ow})", MadeText(3), 1100, 33152),
    ("v.w == v.mw", Kib(8), 148, 288),
    ("v.mw == v.ow", Kib(5), 78, 192),
    ("v.mw[v.name]", Kib(1), 20, 0),
    ("v.name in v.mw", Kib(1), 22, 0),
    ("v.w[v.name]", Kib(1), 22, 0),
    ("v.name in v.w", Kib(1), 23, 0),
    ("JSON.stringify(v.mw)", MadeText(0), 517, 16395),
    // 64 bytes that the text of the query has, and one more.
    (
        "`xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx${1}`",
        Nothing,
        2,
        65,
    ),
    // Other values, and other ends of the same loops.
    ("({...v.mo, ...v.mo})", Members, 4199, 196800),
    (
        "Object.fromEntries(Object.entries(v.o))",
        Members,
        7274,
        344400,
    ),
    ("String(v.ml)", Items, 8714, 16385),
    ("String(v.t).length", MadeText(1), 531, 16384),
    ("v.l.at(0)", Nothing, 4, 0),
    ("v.l.at(1)", Nothing, 4, 0),
    ("v.l.slice(1, 3)", Items, 8216, 96),
    ("v.ml.slice(1, 3)", Nothing, 5, 96),
    ("v.ml.at(-1)", Nothing, 3, 0),
    ("v.l.includes(1)", Nothing, 5, 0),
    ("v.l.some(true)", Nothing, 4, 0),
    ("is(v.ml, \"empty\")", Nothing, 1, 0),
    ("is(v.none, \"object\")", Nothing, 1, 0),
    ("is([1, 2, 3], \"unique\")", Nothing, 15, 151),
    ("\"ab\".split(\"\")", Nothing, 4, 96),
    ("v.t.replaceAll(\"x\", \"y\")", Items, 16916, 16384),
    ("v.t.split(\"x\")", Items, 16404, 786480),
    ("v.digits.replaceAll(\"7\", \"\")", Items, 16402, 0),
    ("JSON.parse(v.t)", Kib(1), 17, 0),
    ("JSON.parse(v.e)", MadeText(2), 546, 16383),
    ("v.l == v.l", Kib(3), 55, 0),
    ("v.ml == v.ml", Nothing, 4, 0),
    ("v.ml == [1]", Items, 8196, 393312),
    ("v.ml != v.mk", Items, 40964, 786432),
    ("v.e.trim()", MadeText(2), 546, 16383),
    ("v.e.toUpperCase()", MadeText(3), 1058, 32766),
    ("v.e.split(\"y\")", MadeText(3), 1061, 32814),
    ("v.e in v.o", Members, 1567, 16383),
    ("v.o[v.e]", MadeText(3), 671, 16383),
    ("/y/.test(v.e)", MadeText(3), 1122, 16383),
    ("Number(v.e)", MadeText(2), 546, 16383),
    ("String(v.e)", MadeText(1), 530, 16383),
    ("`${v.e}`", MadeText(3), 1042, 32766),
    ("[v.e].join()", MadeText(3), 1045, 32814),
    ("JSON.stringify(v.e)", MadeText(1), 531, 16390),
    ("JSON.stringify(v.l)", MadeText(1), 531, 16385),
    ("JSON.stringify([v.e])", MadeText(1), 533, 16440),
    ("v.e[0]", MadeText(1), 532, 16384),
    ("v.e.at(-1)", MadeText(2), 549, 16384),
    ("v.t.at(0)", Kib(1), 19, 1),
    ("v.t[0]", Nothing, 3, 1),
    ("v.t.slice(0, 1)", Kib(1), 20, 1),
    ("v.t.slice(-1, 1)", Kib(1), 20, 0),
    ("v.t.map(y => y)", Nothing, 1, 0),
    ("v.t.concat(v.t)", Kib(1), 20, 0),
    ("v.d % 2", Kib(1), 20, 0),
    ("Math.min(v.d, v.d2)", Kib(2), 38, 0),
    ("Math.round(v.d)", Kib(1), 18, 0),
    ("Math.trunc(v.d)", Kib(1), 18, 0),
    ("Math.ceil(v.d)", Kib(1), 18, 0),
    ("Math.abs(v.d)", Kib(1), 18, 0),
    ("v.d ? 1 : 2", Kib(1), 19, 0),
    ("v.d || 1", Kib(1), 18, 0),
    ("v.l[v.d]", Kib(1), 21, 0),
    ("v.l.at(v.d)", Kib(1), 21, 0),
    ("v.l.slice(v.d)", Items, 8230, 0),
    ("\"a\".padStart(v.d)", Kib(1), 21, 0),
];

/// A record whose large values take about so many bytes.
fn worst_record(bytes: usize) -> String {
    let x = "x".repeat(bytes - 2);
    let ones = vec!["1"; bytes / 2 - 1].join(",");
    let members = |last: &str| {
        let members = (0..bytes / 16).map(|at| format!("\"m{at}\":1,"));
        format!("{{{}\"last\":{last}}}", members.collect::<String>())
    };
    let distinct: Vec<_> = (0..bytes / 16).map(|at| at.to_string()).collect();
    let blanks = " ".repeat(bytes);
    let digits = "7".repeat(bytes);
    let deep = bytes / 2;
    format!(
        "{{\"n\": {n}, \"s\": \"{x}\", \"e\": \"{x}\\u0061\", \"f\": \"{x}\\u0062\", \
         \"l\": [{ones},1], \"k\": [{ones},2], \"distinct\": [{}], \
         \"o\": {}, \"p\": {}, \"b\": [{blanks} 1], \"c\": [{blanks}1], \
         \"d\": 1.{digits}1, \"d2\": 1.{digits}2, \"deep\": [{}{}], \
         \"w\": {{\"{y}a\": 1, \"{y}b\": 2}}, \"we\": {{\"{y}\\u0061\": 1}}}}",
        distinct.join(","),
        members("1"),
        members("2"),
        "[".repeat(deep),
        "]".repeat(deep),
        n = bytes / 2,
        y = "y".repeat(bytes / 2 - 1),
    )
}

/// What is made of it before the loop, and what of the record goes on as it is.
const WORST_VALUES: &[(&str, &str)] = &[
    ("n", "r.n"),
    ("t", "r.s + \"xx\""),
    ("u", "r.s + \"xy\""),
    ("half", "r.s.slice(0, r.n) + \"y\""),
    ("blank", "r.s.replaceAll(\"x\", \" \")"),
    ("digits", "r.s.replaceAll(\"x\", \"7\")"),
    ("json", "JSON.stringify(r.l)"),
    ("e", "r.e"),
    ("f", "r.f"),
    ("l", "r.l"),
    ("k", "r.k"),
    ("distinct", "r.distinct"),
    ("o", "r.o"),
    ("p", "r.p"),
    ("b", "r.b"),
    ("c", "r.c"),
    ("d", "r.d"),
    ("d2", "r.d2"),
    ("deep", "r.deep"),
    // Objects with long names: of the record, of a text that was parsed, and as they are made
    // with names that are parts of the record and with names of their own.
    ("w", "r.w"),
    ("we", "r.we"),
    ("jw", "JSON.parse(JSON.stringify(r.w))"),
    ("mw", "({...r.w})"),
    ("ow", "({...JSON.parse(JSON.stringify(r.w))})"),
    ("name", "Object.keys(JSON.parse(JSON.stringify(r.w)))[1]"),
    ("mt", "[r.s + \"xx\"]"),
    ("ot", "({a: r.s + \"xx\"})"),
    ("nt", "[[r.s + \"xx\", 1]]"),
    ("ml", "r.l.map(y => y)"),
    ("mk", "r.k.map(y => y)"),
    ("mo", "({...r.o})"),
    ("mp", "({...r.p})"),
    ("me", "Object.entries(r.o)"),
    (
        "none",
        "Object.fromEntries(Object.keys(r.o).map(k => [k, r.no]))",
    ),
];

/// The first step of a query for an operation: an object of the values that it needs.
fn values_for(body: &str) -> String {
    let is_used = |name: &str| {
        let name = format!("v.{name}");
        body.match_indices(&name).any(|(at, _)| {
            let next = body[at + name.len()..].chars().next();
            next.is_none_or(|next| !next.is_alphanumeric())
        })
    };
    let used = WORST_VALUES.iter().filter(|(name, _)| is_used(name));
    let used: String = used
        .map(|(name, value)| format!("{name}: {value}, "))
        .collect();
    format!("$.map(r => ({{{used}rounds: \" \".padStart(5000).split(\"\")}}))")
}

/// Runs something for each of these, on as many threads as there are.
fn for_each<T: Sync>(all: &[T], run: impl Fn(&T) + Sync) {
    let next = AtomicUsize::new(0);
    let threads = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        for _ in 0..threads {
            let thread = thread::Builder::new().stack_size(STACK_BYTES);
            let work = || {
                while let Some(one) = all.get(next.fetch_add(1, Ordering::SeqCst)) {
                    run(one);
                }
            };
            thread.spawn_scoped(scope, work).expect("a thread");
        }
    });
}

/// What one round of a loop around an operation costs: its steps, and the bytes that it makes.
fn round(body: &str, text: &str) -> (u64, u64) {
    let spent = |rounds: &str| {
        let query = format!(
            "{}.map(v => [{rounds}].map(x => [{body}].length).length)",
            values_for(body)
        );
        spent_below(1_000_000, &query, text)
    };
    let (one, three) = (spent("1"), spent("1, 1, 1"));
    ((three.0 - one.0) / 2, (three.1 - one.1) / 2)
}

/// What the loop and its list take themselves.
const EMPTY_ROUND: (u64, u64) = (8, 3 * SLOT);

/// The bytes that a value takes in a list.
const SLOT: u64 = 48;

/// Compares each row of a table with what it costs on values of so many bytes.
#[track_caller]
fn check_costs(operations: &[(&str, Least, u64, u64)], bytes: usize) {
    assert_eq!(
        size_of::<Value<'_>>() as u64,
        SLOT,
        "the tables count with it"
    );
    let text = worst_record(bytes);
    let wrong = Mutex::new(Vec::new());
    for_each(operations, |&(body, least, steps, made)| {
        let round = round(body, &text);
        let is = (round.0 - EMPTY_ROUND.0, round.1 - EMPTY_ROUND.1);
        let bytes = bytes as u64;
        let kib = bytes / 1024 - 1;
        let least_steps = match least {
            Nothing => 0,
            Kib(times) => times * kib,
            Items => bytes / 2,
            Members => bytes / 16,
            Eighth => bytes / 2 / 8,
            EighthMember => bytes / 16 / 8,
            Names => bytes / 16 / 64,
            MadeText(times) => bytes / 32 - 1 + times * kib,
        };
        let is_right = match least {
            Nothing => is.0 < 20,
            _ => is.0 >= least_steps,
        };
        if !is_right || is != (steps, made) {
            let line = format!(
                "{body}: {is:?} steps and bytes, not {:?}; {least:?} is {least_steps}",
                (steps, made)
            );
            wrong.lock().expect("no panic").push(line);
        }
    });
    let wrong = wrong.into_inner().expect("no panic");
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn every_operation_costs_what_it_touches() {
    check_costs(OPERATIONS, 16 * 1024);
}

/// A search in a longer text finds out at once that no match can begin in it, and counts
/// nothing itself.
#[test]
fn a_search_in_a_long_text_costs_its_length() {
    let operations = [
        ("/y/.test(v.t)", Kib(1), 257, 0),
        ("/[ab]{20}c/.test(v.t)", Kib(1), 257, 0),
        ("/(?i)stra\u{df}e/.test(v.t)", Kib(1), 257, 0),
        ("/(x|xx)*y/.test(v.t)", Kib(1), 16641, 0),
        ("/y/.test(v.e)", MadeText(2), 8706, 262143),
    ];
    check_costs(&operations, 256 * 1024);
}

/// What follows the first step of a query, and what it costs beyond a step that gives a number.
#[test]
fn every_step_costs_what_it_hands_on() {
    let text = worst_record(16 * 1024);
    let wrong = Mutex::new(Vec::new());
    let steps: [(&str, u64, u64); 13] = [
        (".map(v => 1).map(v => 1)", 2, 0),
        // A made value is written as JSON, whatever the condition asks of it.
        (".filter(true).map(v => 1)", 5629, 20012),
        (".flatMap(v => 1)", 0, 0),
        (".flatMap(v => v.l)", 8211, 393216),
        (".flatMap(v => v.ml)", 8194, 393216),
        (".flatMap(v => [v.t]).map(t => 1)", 518, 16480),
        (".flatMap(v => v.mt)", 515, 16432),
        (".map(v => v.t)", 514, 16384),
        (".map(v => v.t).map(t => t)", 1028, 32768),
        (".map(v => v.t).filter(true)", 516, 16384),
        (".flatMap(v => [1, 2]).flatMap(n => [n, n])", 10, 384),
        (".map(v => v.l)", 2, 0),
        (".map(v => v)", 0, 0),
    ];
    for_each(&steps, |&(rest, steps, made)| {
        let begin = values_for(rest);
        let spent = |rest: &str| spent_below(1_000_000, &format!("{begin}{rest}"), &text);
        let (plain, all) = (spent(".map(v => 1)"), spent(rest));
        let is = (all.0 - plain.0, all.1 - plain.1);
        if is != (steps, made) {
            let line = format!("{rest}: {is:?} steps and bytes, not {:?}", (steps, made));
            wrong.lock().expect("no panic").push(line);
        }
    });
    let wrong = wrong.into_inner().expect("no panic");
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn what_the_picker_has_followed_is_counted() {
    let text = r#"{"a": {"b": [1, "c"]}}"#;
    let one = cost("$.map(r => 1)", text);
    for (body, steps) in [
        // One for the record and one for each link.
        ("r.a", 2),
        ("r.a.b", 3),
        ("r.a.b[0]", 4),
        // Nothing is found there, so the last link is followed anew: it, its position, the first
        // item and the KiB that is read.
        ("r.a.b[7]", 8),
    ] {
        assert_eq!(
            cost(&format!("$.map(r => {body})"), text) - one,
            steps,
            "{body}"
        );
    }
}

#[test]
fn an_output_costs_no_steps() {
    let text = worst_record(16 * 1024);
    for body in ["v.t", "v.ml", "v.mo", "[v.t, v.l, v.b, v.d]"] {
        on_a_thread(|| {
            let query = format!("{}.map(v => {body})", values_for(body));
            let steps = cost(&query, &text);
            let form = Form::new(Format::Jsonl, Missing::Omit, Vec::new());
            let maker = Outputs::new(Arc::new(read(&query)), form);
            for (steps, expected) in [(steps, Made::Outputs(1)), (steps - 1, Made::Failed)] {
                let limits = Limits::new(steps, IDLE_MAX);
                let record = record(text.as_bytes());
                let made = maker.make_within(&limits, &record, &mut Vec::new(), &Cancel::new());
                assert_eq!(made.expect("nothing stops it"), expected, "{body}");
            }
        });
    }
}

/// How often an operation may take as long for a step as the slowest that is known. The slowest of
/// all is compared with the next one, and honestly takes up to 3.4 times as long on a busy
/// machine. One that takes ten times as long is found.
const SLOWER_MAX: u32 = 6;

/// Honest operations that take the longest for a step.
const SLOWEST: [&str; 4] = [
    "Number(v.digits)",
    "Math.round(v.d)",
    "v.deep.length",
    "is(v.json, \"json\")",
];

/// So many times both are measured before one is called quick, and before it is called slow.
const ROUNDS_LEAST: usize = 3;
const ROUNDS_MOST: usize = 12;

/// The shortest times of some work and of the `known` one, when the work takes more than
/// [`SLOWER_MAX`] times as long. Other tests run beside this one, and that only makes a time
/// longer. So both are measured in turns, under the same load, and the shortest time of each
/// counts: one that is slow by itself is slow each time.
///
/// The known one is repeated until it has taken as long as the work, and its time is that of one
/// among them: a time of a few milliseconds can pass without a wait for the processor, on a
/// machine where a longer one always has many.
fn too_slow(
    mut work: impl FnMut() -> Duration,
    mut known: impl FnMut() -> Duration,
) -> Option<(Duration, Duration)> {
    let mut least = (Duration::MAX, Duration::MAX);
    for round in 1..=ROUNDS_MOST {
        let time = work();
        let (mut all, mut count) = (known(), 1);
        // With so many it is too slow, whatever comes.
        while all < time && count < 2 * SLOWER_MAX {
            all += known();
            count += 1;
        }
        least = (least.0.min(time), least.1.min(all / count));
        if round >= ROUNDS_LEAST && least.0 <= SLOWER_MAX * least.1 {
            println!("{least:?} after {round}");
            return None;
        }
    }
    Some(least)
}

/// Goes round and round with an operation, on a record in which each has much to do.
struct Rounds {
    text: String,
}

/// A query, and the steps that it takes to its first output.
type Prepared = (Query, u64);

/// One of [`SLOWEST`], and the time that it takes with nothing beside it in this test.
struct Known {
    body: &'static str,
    prepared: Prepared,
    calm: Duration,
}

impl Rounds {
    /// A small part of the steps that a record has, so also of the time: a debug build is slow.
    const STEPS: u64 = QUERY_MAX_STEPS / 5_000;

    fn new() -> Self {
        let text = worst_record(MIB_ / 8);
        Self { text }
    }

    /// The first output comes when the values are there, and the loop follows. It has no end
    /// that a test could wait for.
    fn prepare(&self, body: &str) -> Prepared {
        let begin = format!("{}.flatMap(v => [1, v])", values_for(body));
        let to_begin = cost_below(400_000, &format!("{begin}.map(v => 1)"), &self.text);
        let query = read(&format!(
            "{begin}.map(v => v == 1 ? 1 : v.rounds.map(x => v.rounds.map(z => [{body}] == 1).length).length)"
        ));
        (query, to_begin)
    }

    /// How it ends, and when: from the first output on when it may take `steps`, and else from
    /// the signal that stops it.
    fn run(&self, prepared: &Prepared, steps: Option<u64>) -> (Result<Ran, Error>, Duration) {
        let (query, to_begin) = prepared;
        let cancel = Cancel::new();
        let (started, start) = mpsc::channel();
        let signal = cancel.clone();
        thread::scope(|scope| {
            let stopper = scope.spawn(move || {
                let first = start.recv_timeout(3 * PATIENCE).expect("it starts");
                if steps.is_some() {
                    return first;
                }
                thread::sleep(Duration::from_millis(20));
                signal.cancel();
                Instant::now()
            });
            let ran = query.run_with(
                &Limits::new(
                    steps.map_or(QUERY_MAX_STEPS, |steps| to_begin + steps),
                    IDLE_MAX,
                ),
                &record(self.text.as_bytes()),
                &cancel,
                &mut |_, _| {
                    // Taken here: the other thread may wake up late, and the time be too short.
                    let _ = started.send(Instant::now());
                    Ok(())
                },
            );
            let now = Instant::now();
            let since = stopper.join().expect("it does not panic");
            (ran, now.saturating_duration_since(since))
        })
    }

    /// The time in which so many steps are taken.
    fn time(&self, prepared: &Prepared, steps: u64) -> Duration {
        let (ran, time) = self.run(prepared, Some(steps));
        assert!(
            matches!(ran, Ok(Ran::Failed)),
            "it ends without them: {ran:?}"
        );
        time
    }

    /// All of [`SLOWEST`] with their shortest times. The one that takes the longest comes first.
    fn slowest(&self) -> [Known; SLOWEST.len()] {
        let mut all = SLOWEST.map(|body| {
            let prepared = self.prepare(body);
            let times = (0..ROUNDS_LEAST).map(|_| self.time(&prepared, Self::STEPS));
            let calm = times.min().expect("there are some");
            Known {
                body,
                prepared,
                calm,
            }
        });
        all.sort_by_key(|known| Reverse(known.calm));
        all
    }
}

/// Whether an operation counts what it touches, is seen by the exact numbers above. This one
/// looks at the clock, for an operation that costs far more than its steps say: honest ones
/// differ by a factor of several hundred, so each is compared with the slowest of the others.
/// Compared with itself, the slowest one could take any time.
#[test]
fn every_operation_ends_and_can_be_stopped() {
    let rounds = Rounds::new();
    let slowest = on_a_thread(|| rounds.slowest());
    let wrong = Mutex::new(Vec::new());
    for_each(OPERATIONS, |&(body, ..)| {
        let prepared = rounds.prepare(body);
        let time = |prepared| rounds.time(prepared, Rounds::STEPS);
        let mut others = slowest.iter().filter(|known| known.body != body);
        let known = others.next().expect("there are more than one");
        // Most are quicker than the slowest by far, and need no second look.
        let slow = (time(&prepared) > known.calm)
            .then(|| too_slow(|| time(&prepared), || time(&known.prepared)))
            .flatten();
        if let Some((time, slowest)) = slow {
            let line = format!("{body}: {time:?} for steps that take {slowest:?} at most");
            wrong.lock().expect("no panic").push(line);
        }
        let (ran, time) = rounds.run(&prepared, None);
        if !matches!(ran, Err(Error::Cancelled) | Ok(Ran::Failed)) || time > Duration::from_secs(1)
        {
            let line = format!("{body}: {ran:?} {time:?} after the signal");
            wrong.lock().expect("no panic").push(line);
        }
    });
    let wrong = wrong.into_inner().expect("no panic");
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

/// One that costs ten times what its steps say is found, whatever runs beside this test.
#[test]
fn an_operation_with_too_few_steps_is_found() {
    let rounds = Rounds::new();
    on_a_thread(|| {
        let [slowest, ..] = rounds.slowest();
        let time = |steps| rounds.time(&slowest.prepared, steps);
        let known = || time(Rounds::STEPS);
        assert!(too_slow(|| time(10 * Rounds::STEPS), known).is_some());
        assert_eq!(too_slow(known, known), None);
    });
}
