//! The parts of a run, and its limits.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::*;
use crate::cond::STACK_BYTES;
use crate::limits::{MIB, TESTED_RECORD_MAX_BYTES};
use crate::path::PathStep;
use crate::query::{Outputs, compile};
use crate::save::{Made, Maker};
use crate::table::{Form, Format, Missing, json_text};

/// How long a test waits before it fails.
const PATIENCE: Duration = Duration::from_secs(20);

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
        ("$.filter(r => r.a).map(r => r.a)", &[".a"]),
        ("$.filter(r => r.a).map(r => r.b)", &[".a", ".b"]),
        // Behind a `map` the name is another value.
        ("$.map(r => r.a).map(r => r.b)", &[".a"]),
        ("$.flatMap(r => r.a).filter(r => r.b)", &[".a"]),
        ("$.map(r => r)", &["."]),
        ("$.filter(r => r.a)", &[".a", "."]),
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
        ("r.l.some(x => x == 1 || MUCH)", "true"),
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
        "r.l.every(x => x == 1 || MUCH)",
    ] {
        let query = format!("$.map(r => {})", body.replace("MUCH", too_much));
        let ran = how_it_ends(&query, r#"{"yes": 1, "l": [1, 2]}"#);
        assert_eq!(ran, Ran::Failed, "{body}");
    }
}

#[test]
fn every_output_is_shown() {
    let query = "$.flatMap(r => r.l).filter(x => x != 2).flatMap(x => x).map(x => x.a ?? x)";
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
        ("[[a, 1]].filter(y => true).slice(0, 1)", 2, 2),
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
            format!("\"{}\"", "ab".repeat(10 * MIB_)),
        ),
        (
            "x.v.map(a => x.v.filter(b => a == b + 1).length)",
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
                    thread::sleep(Duration::from_millis(30));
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
    let steps = ".flatMap(x => [x]).filter(x => true)".repeat(1_000);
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
        let (heavy, cancel) = (Heavy::new(), Cancel::new());
        let (gate, inside) = (Gate::default(), AtomicUsize::new(0));
        let (at_gate, reached) = mpsc::channel();
        let run = |query: &Query, each: &mut dyn FnMut()| {
            let mut each = |_: &Value<'_>, _: &Work<'_>| {
                each();
                Ok(())
            };
            query.run_beside(&heavy, &record(b"1"), &cancel, &mut each)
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
            assert!(heavy.wait_for_waiting(3, PATIENCE), "the others wait");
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
        let ran = heavy_query.run_beside(&heavy, &record(b"1"), &Cancel::new(), &mut |_, _| Ok(()));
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
