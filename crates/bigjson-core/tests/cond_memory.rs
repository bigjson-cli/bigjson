//! What a condition holds in memory that goes over many items, or over the JSON in a text.
//!
//! One test alone, because it measures the whole process, and the most that it ever had.
#![cfg(target_os = "linux")]

use bigjson_core::cond::{Content, Subject, compile};
use bigjson_core::truth::Truth;

const MIB: u64 = 1 << 20;

/// A figure of this process in bytes, as Linux counts it.
fn memory(name: &str) -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("Linux has it");
    let line = status.lines().find_map(|line| line.strip_prefix(name));
    let number = line.and_then(|line| line.trim_start_matches(':').split_whitespace().next());
    let kib: u64 = number.and_then(|kib| kib.parse().ok()).expect("a number");
    kib * 1024
}

fn takes(condition: &str, record: &str, most: u64) {
    let start: String = condition.chars().take(40).collect();
    let compiled = compile(condition).unwrap_or_else(|error| panic!("{start}: {error}"));
    let before = memory("VmRSS");
    let found = compiled.test(&Subject {
        content: Content::Text(record.as_bytes()),
        number: None,
        key: None,
    });
    let added = memory("VmHWM").saturating_sub(before);
    assert_eq!(found, Truth::False, "{start}");
    assert!(added < most, "{start}: {added} bytes");
}

/// The parts with commas between them. No second copy of them all is made: the most that the
/// process had would tell nothing any more.
fn joined(open: char, parts: impl Iterator<Item = String>, close: char) -> String {
    let mut whole = String::with_capacity(64 << 20);
    whole.push(open);
    for (at, part) in parts.enumerate() {
        whole.push_str(if at > 0 { "," } else { "" });
        whole.push_str(&part);
    }
    whole.push(close);
    whole
}

#[test]
fn a_condition_holds_little() {
    // The members of an object are not kept, only that no name comes twice.
    let members = (0..500_000).map(|at| format!("\"{at}\":1"));
    let object = joined('{', members, '}');
    takes("any(., $name == \"x\" and . == 0)", &object, 12 * MIB);

    // Each text has an escape, so a value in it has a text of its own. Those of the items
    // before are gone.
    let text = format!(r#""\n[{}2]""#, " ".repeat(1 << 18));
    let texts = joined('[', (0..80).map(|_| text.clone()), ']');
    takes("any(., json(.)[-1] == 0)", &texts, 6 * MIB);
    takes("sum(., len(json(.))) == 0", &texts, 6 * MIB);

    // A text that many levels ask for is there once.
    let record = format!("{{\"a\":{text}}}");
    let levels = |open: &str, inner: &str, close: &str| {
        let (open, close) = (open.repeat(180), close.repeat(180));
        format!("{open}{inner}{close}")
    };
    for condition in [
        levels("json(a) == (", "json(a)", ")"),
        levels("lower(a) == (", "lower(a)", ")"),
        levels("(", "lower(a)", " == lower(a))"),
        levels("any(json($record.a), ", ". == 0", ")"),
        format!("{} == 0", ["len(json(a))"; 100].join(" + ")),
    ] {
        takes(&condition, &record, 12 * MIB);
    }
}
