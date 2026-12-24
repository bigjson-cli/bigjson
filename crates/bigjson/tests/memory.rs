//! What a filter really takes, against the guess by which the server limits all
//! open filters. Only Linux tells a process its memory without `unsafe` code.
#![cfg(target_os = "linux")]

use std::process::Command;
use std::sync::Barrier;
use std::thread;

use bigjson::server::testing::guessed_filter_bytes;
use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{Condition, Content, STACK_BYTES, Subject, compile};

/// Set in the processes that the test starts: the expression to measure.
const PATTERN: &str = "BIGJSON_TEST_PATTERN";
const COPIES: usize = 4;

/// The guess may not be below this part of the real memory, nor, if it comes to
/// some size for each thread, above so many times of it.
const LEAST: f64 = 0.5;
const MOST: f64 = 8.0;
const SOME_SIZE: f64 = 1e6;

const PATTERNS: [&str; 28] = [
    ".",
    "[a-c]{3,20}x",
    "[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}",
    r"\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}",
    "time out",
    "foo|bar|baz",
    r"\w+@\w+\.com",
    r"^\d{4}-\d{2}-\d{2}T",
    "(error|fail)\\s+\\w+",
    r"\d{10}",
    ".{10}",
    ".*x.*y",
    "ab?c?d?e?f?g?h?z",
    "[^,]*,[^,]*,[^,]*,x",
    r"\w{40}",
    r"\pL{40}",
    r"\p{L}{10}",
    r"\p{Han}{40}",
    r"(\w{20}){9}",
    r"[\w\p{L}]{40}x{50}\p{Greek}{40}",
    ".{1000}",
    "[a-c].{200}x",
    "(?i)[a-c].{200}x",
    "^.*a.{200}x",
    r"a\w{20}b",
    "a[ab]{20}c",
    "(a|b|cc).{60}z",
    "(a|b)*a(a|b)(a|b)(a|b)(a|b)(a|b)(a|b)(a|b)(a|b)(a|b)(a|b)(a|b)c",
];

#[test]
fn the_guess_is_near_the_real_memory() {
    let threads = thread::available_parallelism().map_or(1, usize::from);
    let threads = threads.saturating_sub(1).max(1);
    if let Ok(pattern) = std::env::var(PATTERN) {
        println!("real {}", real_bytes(&pattern, threads));
        return;
    }
    let own = std::env::current_exe().expect("this program");
    let mut wrong = Vec::new();
    for pattern in PATTERNS {
        // A process of its own: memory that is free again is not given back.
        let output = Command::new(&own)
            .args([
                "the_guess_is_near_the_real_memory",
                "--exact",
                "--nocapture",
            ])
            .env(PATTERN, pattern)
            .output()
            .expect("it runs");
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let real = text
            .split("real ")
            .nth(1)
            .and_then(|rest| rest.lines().next());
        let real: f64 = real
            .unwrap_or_else(|| panic!("{pattern}: {text}"))
            .parse()
            .expect("bytes");
        let guess = guessed_filter_bytes(&filter(pattern, 0), threads) as f64;
        let ratio = guess / real;
        println!("{pattern}: real {real:.0}, guess {guess:.0}, {ratio:.2}");
        if ratio < LEAST || (ratio > MOST && guess > SOME_SIZE * threads as f64) {
            wrong.push(format!("{pattern}: {ratio:.2}"));
        }
    }
    assert!(wrong.is_empty(), "with {threads} threads: {wrong:?}");
}

/// A name of its own keeps the copies apart, and matches nothing.
fn filter(pattern: &str, copy: usize) -> String {
    format!("a matches /{pattern}/ and b == {copy}")
}

fn memory() -> f64 {
    let pages = std::fs::read_to_string("/proc/self/statm").expect("Linux tells it");
    let pages = pages.split(' ').nth(1).expect("the resident pages");
    // Every system that these tests run on has pages of this size.
    pages.parse::<f64>().expect("a number") * 4096.0
}

/// What one copy takes after so many threads have searched all kinds of texts.
fn real_bytes(pattern: &str, threads: usize) -> f64 {
    let records = records();
    let search = |condition: &Condition, records: &[String]| {
        for record in records {
            let subject = Subject {
                content: Content::Text(record.as_bytes()),
                number: None,
                key: None,
            };
            let tested = condition.test_within(&subject, &Cancel::new());
            tested.expect("nobody stops it");
        }
    };
    // What the first condition of a process needs once.
    search(
        &compile("a matches /x/i").expect("it compiles"),
        &records[..1],
    );
    let before = memory();
    let copies: Vec<Condition> = (0..COPIES)
        .map(|copy| compile(&filter(pattern, copy)).expect("it compiles"))
        .collect();
    // All at the same time, or one thread would use what another has left.
    let begin = Barrier::new(threads);
    thread::scope(|scope| {
        for _ in 0..threads {
            let thread = thread::Builder::new().stack_size(STACK_BYTES);
            let job = || {
                for condition in &copies {
                    begin.wait();
                    search(condition, &records);
                }
            };
            thread.spawn_scoped(scope, job).expect("a thread");
        }
    });
    (memory() - before) / COPIES as f64
}

/// Texts that lead a search to many different places. Always the same ones.
fn records() -> Vec<String> {
    let mut seed = 7_u64;
    let mut below = move |count: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % count as u64).expect("it is small")
    };
    let letters = (0x20..0x3000_u32).step_by(3).filter_map(char::from_u32);
    let letters = letters.filter(|letter| !matches!(letter, '"' | '\\'));
    let mut sets: Vec<Vec<char>> = vec![letters.collect()];
    for set in [
        "abcx",
        "ab",
        "abcdefghijklmnopqrstuvwxyz -",
        "0123456789-",
        "a漢é😀жαb ",
    ] {
        sets.push(set.chars().collect());
    }
    let mut records = Vec::new();
    for set in &sets {
        for _ in 0..20 {
            let text: String = (0..1_000).map(|_| set[below(set.len())]).collect();
            records.push(format!("{{\"a\":\"{text}\"}}"));
        }
    }
    records
}
