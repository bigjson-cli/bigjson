//! A pass against a plain loop over the same file, with chunks of their real
//! size. `src/pass/property_tests.rs` does the same with chunks of a few bytes.

mod generated;
#[allow(dead_code, reason = "a part is enough here")]
mod ordered_support;
mod pass_support;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{Condition, Content, Subject, compile};
use bigjson_core::container::{Container, Direction, End, Place};
use bigjson_core::doc::Containers;
use bigjson_core::jsonl::Lines;
use bigjson_core::limits::CHUNK_BYTES;
use bigjson_core::pass::{Count, Filtered, Passes, Question, RecordTest};
use bigjson_core::rows::{RowOf, RowPlace, RowSearch};
use bigjson_core::save::Matching;
use bigjson_core::scan::{children, decode_string, validate};
use bigjson_core::source::Identity;
use generated::json;
use ordered_support::{Cut, Whole, document, lines};
use pass_support::changes::{Once, World, assert_counts, follow_with, in_steps, plans};
use pass_support::{ByCondition, PATIENCE, open, wait_until_done, workers};
use proptest::prelude::*;
use serde_json::Value;

fn cases(field: &str) -> Vec<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conditions/cases.json");
    let text = fs::read_to_string(path).expect("the file is there");
    let cases: Vec<Value> = serde_json::from_str(&text).expect("it is a JSON array");
    let texts: BTreeSet<&str> = cases
        .iter()
        .filter_map(|case| case[field].as_str())
        .collect();
    texts.into_iter().map(str::to_owned).collect()
}

fn conditions() -> Vec<String> {
    let own = [
        "$line % 5 == 2",
        "$bytes > 1000",
        "$key == \"a\"",
        "\"x\"",
        "not $valid",
    ];
    let mut all = cases("condition");
    all.retain(|text| compile(text).is_ok());
    all.extend(own.map(str::to_owned));
    all
}

/// What a plain loop finds: where each record starts, and whether it matches.
type Plain = Vec<(u64, bool)>;

fn matches(condition: &Condition, text: &[u8], number: usize, key: Option<&str>) -> bool {
    let subject = Subject {
        content: Content::Text(text),
        number: Some(number as u64),
        key,
    };
    condition.test(&subject).is_true()
}

fn plain_lines(text: &[u8], condition: &Condition) -> Plain {
    let mut start = 0;
    let lines = text.split_inclusive(|&byte| byte == b'\n');
    let test = |(line, number): (&[u8], usize)| {
        let own = line
            .strip_suffix(b"\n")
            .map_or(line, |own| own.strip_suffix(b"\r").unwrap_or(own));
        let here = start;
        start += line.len() as u64;
        (here, matches(condition, own, number, None))
    };
    lines.zip(1..).map(test).collect()
}

fn plain_document(text: &[u8], condition: &Condition) -> Plain {
    let test = |(child, number): (Result<_, _>, usize)| {
        let child: bigjson_core::scan::Child = child.expect("it is valid");
        let own = &text[child.value.span.range()];
        let key = child.key.map(|key| decode_string(&text[key.range()]));
        let start = child.key.unwrap_or(child.value.span).start;
        (start, matches(condition, own, number, key.as_deref()))
    };
    children(text).zip(1..).map(test).collect()
}

#[derive(Clone, Debug)]
struct File {
    bytes: Arc<Vec<u8>>,
    is_document: bool,
}

/// Some records over and over again, with long texts between them, so that the
/// file has several chunks and is tested quickly.
fn files() -> impl Strategy<Value = File> {
    let record = prop_oneof![
        3 => prop::sample::select(cases("record")),
        1 => json().prop_map(|value| value.compact()),
    ];
    (
        prop::collection::vec(record, 1..100),
        prop::collection::vec(1..150_000_usize, 1..8),
        0..3_u8,
        9..13_usize,
    )
        .prop_map(|(records, long, kind, mib)| {
            let is_document = kind > 0;
            let is_object = kind == 2;
            let (mut bytes, mut count) = (Vec::with_capacity(mib << 20), 0);
            let mut add = |text: &str| {
                if is_document && validate(text.as_bytes()).is_err() {
                    return bytes.len();
                }
                bytes.extend(match (count, kind) {
                    (0, 0) => &b""[..],
                    (0, 1) => b" [",
                    (0, _) => b"{",
                    (_, 0) if count % 3 == 0 => b"\r\n",
                    (_, 0) => b"\n",
                    _ => b" ,\n",
                });
                if is_object {
                    let name = ["\"a\":", "\"b\\n\" : ", "\"é\":"][count % 3];
                    bytes.extend(name.as_bytes());
                }
                let is_line = !is_document;
                bytes.extend(text.bytes().filter(|&byte| !is_line || byte != b'\n'));
                count += 1;
                bytes.len()
            };
            let mut long = long.into_iter().cycle();
            'full: loop {
                let length = long.next().unwrap_or(1);
                let text = format!("{{\"long\":\"{}\"}}", "x漢\\n".repeat(length / 6));
                for text in records.iter().chain([&text]) {
                    if add(text) >= mib << 20 {
                        break 'full;
                    }
                }
            }
            bytes.extend(match kind {
                0 => &b""[..],
                1 => b"]",
                _ => b"}\n",
            });
            File {
                bytes: Arc::new(bytes),
                is_document,
            }
        })
}

#[derive(Clone, Copy, Debug)]
enum Act {
    Focus(prop::sample::Index),
    Search(prop::sample::Index, bool, usize),
    Stop,
    Grow(prop::sample::Index),
}

fn acts() -> impl Strategy<Value = Vec<Act>> {
    let index = any::<prop::sample::Index>;
    let act = prop_oneof![
        index().prop_map(Act::Focus),
        (index(), any::<bool>(), 1..300_usize)
            .prop_map(|(at, forward, most)| Act::Search(at, forward, most)),
        Just(Act::Stop),
        index().prop_map(Act::Grow),
    ];
    prop::collection::vec(act, 0..6)
}

fn grow(lines: &Lines, bytes: Vec<u8>) {
    let identity = Identity {
        size: bytes.len() as u64,
        modified: SystemTime::UNIX_EPOCH,
        head: [0; 32],
        tail: [0; 32],
    };
    lines.grow(Arc::new(bytes), identity);
}

/// Asks a search until it has `most` records or an end.
fn find(filtered: &Filtered, from: u64, direction: Direction, most: usize) -> Vec<u64> {
    let mut search = filtered.search(from, direction, true);
    let started = std::time::Instant::now();
    let mut found: Vec<u64> = Vec::new();
    loop {
        let part = search
            .next(most - found.len(), &Cancel::new())
            .expect("it reads");
        let starts: Vec<u64> = part.records.iter().map(|record| record.start).collect();
        match direction {
            Direction::Forward => found.extend(starts),
            Direction::Backward => found = [starts, found].concat(),
        }
        if part.end != End::Pending {
            return found;
        }
        assert!(started.elapsed() < PATIENCE, "the search does not end");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// What such a search has to find.
fn expected(plain: &Plain, from: u64, direction: Direction, most: usize) -> Vec<u64> {
    let all = plain.iter().filter(|(_, matches)| *matches);
    let all = all.map(|&(start, _)| start);
    match direction {
        Direction::Forward => all.filter(|&start| start >= from).take(most).collect(),
        Direction::Backward => {
            let before: Vec<u64> = all.filter(|&start| start <= from).collect();
            before[before.len().saturating_sub(most)..].to_vec()
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    #[test]
    fn a_pass_equals_a_plain_filter(
        file in files(),
        texts in prop::collection::vec(prop::sample::select(conditions()), 2),
        threads in 1..=4_usize,
        acts in acts(),
        is_indexed in any::<bool>(),
    ) {
        let File { bytes, is_document } = file;
        let mut size = bytes.len();
        if !is_document && acts.iter().any(|act| matches!(act, Act::Grow(_))) {
            size /= 2;
        }
        let (container, lines): (Arc<dyn Container>, _) = if is_document {
            let root = Containers::new().document(Arc::new(bytes.to_vec()), 0);
            (root.expect("it opens"), None)
        } else {
            let lines = Arc::new(Lines::new(Arc::new(bytes[..size].to_vec()), 0, None));
            (Arc::clone(&lines) as Arc<dyn Container>, Some(lines))
        };
        if is_document || is_indexed {
            container.index(&Cancel::new()).expect("it reads");
        }
        let passes = Passes::new();
        let _workers = workers(&passes, threads);
        // Several at a time, so that they take turns.
        let mut filters: Vec<_> = texts.iter().map(|text| open(&passes, &container, text)).collect();
        for act in acts {
            for (filtered, text) in filters.iter_mut().zip(&texts) {
                match act {
                    Act::Focus(at) => filtered.focus(at.index(size) as u64),
                    Act::Search(at, forward, most) => {
                        let way = if forward { Direction::Forward } else { Direction::Backward };
                        let from = at.index(size) as u64;
                        let found = find(filtered, from, way, most);
                        let condition = compile(text).expect("it compiles");
                        let plain = if is_document {
                            plain_document(&bytes[..size], &condition)
                        } else {
                            plain_lines(&bytes[..size], &condition)
                        };
                        prop_assert_eq!(found, expected(&plain, from, way, most));
                    }
                    Act::Stop => {
                        filtered.stop_counting();
                        *filtered = open(&passes, &container, text);
                    }
                    Act::Grow(_) => {}
                }
            }
            if let (Act::Grow(to), Some(lines)) = (act, &lines) {
                size += to.index(bytes.len() - size + 1);
                grow(lines, bytes[..size].to_vec());
                passes.grown(&container);
            }
        }
        prop_assert!(container.extent().span.len() > CHUNK_BYTES);
        for (filtered, text) in filters.iter().zip(&texts) {
            let count = wait_until_done(filtered);
            let condition = compile(text).expect("it compiles");
            let plain = if is_document {
                plain_document(&bytes[..size], &condition)
            } else {
                plain_lines(&bytes[..size], &condition)
            };
            let matched: Vec<u64> = plain.iter().filter(|one| one.1).map(|one| one.0).collect();
            prop_assert_eq!(count.matched, matched.len() as u64, "{}", text);
            prop_assert_eq!(count.checked, plain.len() as u64);
            prop_assert_eq!(count.total, Some(plain.len() as u64));
            prop_assert_eq!(count.density.iter().sum::<u64>(), count.matched);
            let mut in_order = filtered.in_order();
            let mut found = Vec::new();
            while let Some(records) = in_order.next(&Cancel::new()).expect("it reads") {
                found.extend(records.iter().map(|record| record.start));
                prop_assert!(found.len() <= matched.len(), "it finds one twice");
            }
            prop_assert_eq!(found, matched);
        }
    }
}

/// The records of the file that a view lists, each with whether it is only kept.
fn listed(filtered: &Filtered, direction: Direction, most: usize) -> Vec<(u64, bool)> {
    let from = match direction {
        Direction::Forward => 0,
        Direction::Backward => u64::MAX,
    };
    let from = RowPlace::File(Place::Offset(from));
    let search = RowSearch::new(filtered, from, direction, true, &Cancel::new());
    let mut search = search.expect("a place in the file");
    in_steps(direction, || {
        let found = search.next(most, &Cancel::new()).expect("it reads");
        let rows = found.rows.into_iter().filter_map(|row| match row.of {
            RowOf::File(record) => Some((record.start, row.is_kept)),
            RowOf::New(_) => None,
        });
        (rows.collect(), found.end)
    })
}

/// Small records of the cases file, valid ones only in a document.
fn records(is_document: bool) -> impl Strategy<Value = Vec<String>> {
    let mut all = cases("record");
    all.retain(|text| !text.contains('\n') && (!is_document || validate(text.as_bytes()).is_ok()));
    prop::collection::vec(prop::sample::select(all), 0..200)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// After each step the pass that goes on says what one from the start says over the same
    /// changes (design spec, section 18).
    #[test]
    fn adjusted_counts_equal_counts_from_scratch(
        (kind, texts) in (0..3_u8).prop_flat_map(|kind| (Just(kind), records(kind > 0))),
        condition in prop::sample::select(conditions()),
        steps in plans(prop::sample::select(cases("record")).prop_map(String::into_bytes), 1..8),
        in_a_chunk in 1..90_usize,
        index in prop::option::of(any::<u64>()),
        threads in prop::sample::select(vec![1_usize, 4]),
        names_too_much in any::<bool>(),
        most in 1..20_usize,
    ) {
        let inner = match kind {
            0 => lines(texts.iter().map(|text| format!("{text}\n")).collect::<String>()),
            1 => document(format!("[{}]", texts.join(","))),
            _ => {
                let member = |(text, at): (&String, usize)| {
                    format!("{}:{text}", ["\"a\"", "\"b\\n\"", "\"é\""][at % 3])
                };
                let members: Vec<String> = texts.iter().zip(0..).map(member).collect();
                document(format!("{{{}}}", members.join(",")))
            }
        };
        let container: Arc<dyn Container> = Arc::new(Cut::new(inner, in_a_chunk));
        let by_record = ByCondition::of(&condition);
        let test: Arc<dyn RecordTest> = match index {
            Some(seed) => Arc::new(Whole { test: Arc::clone(&by_record), seed }),
            None => Arc::clone(&by_record),
        };
        let mut world = World::new(&container);
        if names_too_much {
            world.named_too = world.starts.iter().copied().step_by(3).collect();
        }
        let passes = Passes::new();
        let _workers = workers(&passes, threads);
        let from_start = |world: &World, passes: &Arc<Passes>| {
            let question = Question {
                name: &condition,
                test: Arc::clone(&test),
                laid: world.laid(),
                rev: world.rev,
                focus: 0,
            };
            passes.open_over(&world.container, question, Arc::new(|| ()))
        };
        let mut view = from_start(&world, &passes);
        wait_until_done(&view);
        let mut once = Once::default();
        world.shown(&*by_record, &mut once);
        let mut earlier = vec![world.state.clone()];
        for step in &steps {
            let (change, is_settled) = world.follow_plan(step, &earlier);
            earlier.push(world.state.clone());
            view = follow_with(&view, &change, is_settled, Arc::new(|| ()));
            if is_settled {
                once = Once::default();
            }
            let count = wait_until_done(&view);
            let fresh = Passes::new();
            let _workers = workers(&fresh, threads);
            let scratch = from_start(&world, &fresh);
            let expected = wait_until_done(&scratch);
            // An answer of an index is not taken back by an edit, so the share is the same.
            let expected = Count { elapsed: count.elapsed, ..expected };
            prop_assert_eq!(&count, &expected);
            // And both are what a loop finds. That knows what is kept, too.
            let shown = world.shown(&*by_record, &mut once);
            assert_counts(&count, &shown, world.container.extent().span);
            for direction in [Direction::Forward, Direction::Backward] {
                prop_assert_eq!(&listed(&view, direction, most), &shown.listed);
                let of_scratch = listed(&scratch, direction, most);
                let without_kept = shown.listed.iter().filter(|one| !one.1);
                prop_assert!(of_scratch.iter().eq(without_kept));
            }
        }
    }
}
