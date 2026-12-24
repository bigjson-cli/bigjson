//! What a filter really takes, against the guess by which the server limits all
//! open filters. Only Linux tells a process its memory without `unsafe` code.
#![cfg(target_os = "linux")]

use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Barrier, Mutex};
use std::thread;

use bigjson::server::testing::guessed_filter_bytes;
use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{Condition, Content, STACK_BYTES, Subject, compile};

/// Set in the processes that the test starts: which expression to measure.
const PATTERN: &str = "BIGJSON_TEST_PATTERN";
const COPIES: usize = 4;

/// The guess may not be below this part of the real memory, nor, if it comes to
/// some size for each thread, above so many times of it.
const LEAST: f64 = 0.5;
const MOST: f64 = 40.0;
const SOME_SIZE: f64 = 1e6;

/// Expressions with their flags. [`patterns`] has some more.
const PATTERNS: [&str; 35] = [
    r"/./",
    r"/[a-c]{3,20}x/",
    r"/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}/",
    r"/\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}/",
    r"/time out/",
    r"/foo|bar|baz/",
    r"/\w+@\w+\.com/",
    r"/^\d{4}-\d{2}-\d{2}T/",
    r"/\d{10}/",
    r"/.{10}/",
    r"/.*x.*y/",
    r"/ab?c?d?e?f?g?h?z/",
    r"/[^,]*,[^,]*,[^,]*,x/",
    r"/\w{40}/",
    r"/\pL{40}/",
    r"/\p{Han}{40}/",
    r"/(\w{20}){9}/",
    r"/[\w\p{L}]{40}x{50}\p{Greek}{40}/",
    r"/.{1000}/",
    r"/[a-c].{200}x/",
    r"/^.*a.{200}x/",
    r"/a\w{20}b/",
    r"/(a|b|cc).{60}z/",
    r"/(a|b)*a(a|b)(a|b)(a|b)(a|b)(a|b)(a|b)(a|b)(a|b)(a|b)(a|b)(a|b)c/",
    r"/^.{100}x/ms",
    r"/^.{200}x/ms",
    r"/(?ms)^.{200}x/",
    r"/[a-c] . {200} x/x",
    r"/\w {40}/x",
    r"/a(?x: \w {40} )/",
    r"/\w{2}{2}{2}{2}{2}/",
    r"/\D{40}x/",
    r"/0\w{100}{1}/",
    r"/\b\w{40}\b/",
    r"/[^\d]{40}x/",
];

/// How many are measured at the same time. Each has a process of its own, and its
/// memory does not depend on the others.
const AT_ONCE: usize = 2;

fn patterns() -> Vec<String> {
    // Every second character of Chinese: each is a range of its own.
    let class = |count: usize| -> String {
        let characters = (0x4e00..).step_by(2).take(count);
        characters.filter_map(char::from_u32).collect()
    };
    let mut patterns: Vec<String> = PATTERNS.map(str::to_owned).to_vec();
    patterns.push(format!("/[{}]{{60}}/", class(600)));
    patterns.push(format!("/[{}]{{40}}/", class(2_500)));
    patterns
}

#[test]
fn the_guess_is_near_the_real_memory() {
    let threads = thread::available_parallelism().map_or(1, usize::from);
    let threads = threads.saturating_sub(1).max(1);
    if let Ok(at) = std::env::var(PATTERN) {
        let at: usize = at.parse().expect("a number");
        println!("real {}", real_bytes(&patterns()[at], threads));
        return;
    }
    let patterns = patterns();
    let next = AtomicUsize::new(0);
    let wrong = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                while let at = next.fetch_add(1, Ordering::Relaxed)
                    && let Some(pattern) = patterns.get(at)
                {
                    let real = measured(at);
                    let guess = guessed_filter_bytes(&filter(pattern, 0), threads) as f64;
                    let ratio = guess / real;
                    let name: String = pattern.chars().take(40).collect();
                    println!("{name}: real {real:.0}, guess {guess:.0}, {ratio:.2}");
                    let is_large = guess > SOME_SIZE * threads as f64;
                    if ratio < LEAST || (ratio > MOST && is_large) {
                        let mut wrong = wrong.lock().expect("nobody panics here");
                        wrong.push(format!("{name}: {ratio:.2}"));
                    }
                }
            });
        }
    });
    let wrong = wrong.into_inner().expect("nobody panics here");
    assert!(wrong.is_empty(), "with {threads} threads: {wrong:?}");
}

/// What the process says that measures this one of the [`patterns`]. In its own
/// process, because memory that is free again is not given back.
fn measured(at: usize) -> f64 {
    let output = Command::new(std::env::current_exe().expect("this program"))
        .args([
            "the_guess_is_near_the_real_memory",
            "--exact",
            "--nocapture",
        ])
        .env(PATTERN, at.to_string())
        .output()
        .expect("it runs");
    let text = String::from_utf8_lossy(&output.stdout);
    let real = text.split("real ").nth(1);
    let real = real.and_then(|rest| rest.lines().next());
    let real = real.unwrap_or_else(|| panic!("{at}: {text}"));
    real.parse().expect("bytes")
}

/// A name of its own keeps the copies apart, and matches nothing.
fn filter(pattern: &str, copy: usize) -> String {
    format!("a matches {pattern} and b == {copy}")
}

fn memory() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("Linux tells it");
    // In KiB, whatever the size of a page is.
    let resident = status.lines().find_map(|line| line.strip_prefix("VmRSS:"));
    let resident = resident.and_then(|rest| rest.split_whitespace().next());
    resident
        .expect("the memory of this process")
        .parse::<f64>()
        .expect("a number")
        * 1024.0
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
        for _ in 0..10 {
            let text: String = (0..1_000).map(|_| set[below(set.len())]).collect();
            records.push(format!("{{\"a\":\"{text}\"}}"));
            // The same in lines.
            let length = 2 + below(40);
            let letters: Vec<char> = text.chars().collect();
            let lines: Vec<String> = letters.chunks(length).map(String::from_iter).collect();
            records.push(format!("{{\"a\":\"{}\"}}", lines.join("\\n")));
        }
    }
    records
}
