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

/// The allocator of the shipped program, which holds the filters there: the one of musl
/// takes less for many small values, and the guess would be compared with that.
#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Set in the processes that the test starts: which condition to measure.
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

/// Where a place in a text can be the beginning of a match or not, and the next one too.
/// The texts for them are made of [`PIECES`].
const PATTERNS_OF_PIECES: [&str; 14] = [
    r"/-1(-\d){30}x/",
    r"/-1-\d-\d-\d-\d-\d-\d-\d-\d-\d-\d-\d-\d-\d-\d-\dx/",
    r"/-1-\d-\d-\d-\dx/",
    r"/-1(-\d{1,2}){30}x/",
    r"/\/a(\/[a-z]+){12}x/",
    r"/\.1(\.\d{1,3}){20}x/",
    r"/aa(b?a){30}c/",
    r"/aa(b{0,1}a){30}c/",
    r"/^aa(b?a){30}c/",
    r"/#|(?x: a . {200} b )/",
    // These do not double, and are often typed.
    r"/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/",
    r"/\d{4}-\d{2}-\d{2}T\d{2}:\d{2}/",
    r"/https?:\/\/[^\/]+\/[a-z]+/",
    r"/colou?r/",
];

/// What [`records`] puts together in any order, beside characters.
const PIECES: [&[&str]; 5] = [
    &["-1", "-1", "-2"],
    &["/a", "/a", "/b", "/ab"],
    &["a", "ba"],
    &[".1", ".12", ".255"],
    &["1a2b3c4d", "-1a2b", "-12345678"],
];

/// How many are measured at the same time. Each has a process of its own, and its
/// memory does not depend on the others.
const AT_ONCE: usize = 2;

/// The conditions that are measured: `a matches` each expression, and some that are long
/// without one.
fn conditions() -> Vec<String> {
    // Every second character of Chinese: each is a range of its own.
    let class = |count: usize| -> String {
        let characters = (0x4e00..).step_by(2).take(count);
        characters.filter_map(char::from_u32).collect()
    };
    let mut patterns: Vec<String> = PATTERNS.map(str::to_owned).to_vec();
    patterns.extend(PATTERNS_OF_PIECES.map(str::to_owned));
    patterns.push(format!("/[{}]{{60}}/", class(600)));
    patterns.push(format!("/[{}]{{40}}/", class(2_500)));
    // As many words as an expression can have.
    let word = |at: usize| -> String {
        let letters = (0..5).map(|place| at / 26_usize.pow(place) % 26);
        letters
            .map(|letter| char::from(b"etaoinshrdlucmfwypvbgkjqxz"[letter]))
            .collect()
    };
    let words: Vec<String> = (0..43_000).map(word).collect();
    patterns.push(format!("/{}/", words.join("|")));
    let patterns = patterns
        .iter()
        .map(|pattern| format!("a matches {pattern}"));
    let mut conditions: Vec<String> = patterns.collect();
    let many = |piece: &str| piece.repeat(20_000);
    conditions.push(format!("a{} == 1", many("[0]")));
    conditions.push(format!("a{} == 1", many("[-1]")));
    conditions.push(format!("a == 1{}", many("+1")));
    conditions.push(format!("a in [1{}]", many(",1")));
    conditions.push(format!("a{} == 1", many(".b")));
    conditions.push(format!("json(a){} == 1", many(".b")));
    conditions.push(format!("any(a, $record{} == 1)", many(".b")));
    // Whole calls, over and over.
    let calls = |piece: &str| piece.repeat(4_000);
    conditions.push(format!("a == 1{}", calls(" or any(a,$record.b)")));
    conditions.push(format!("a == 1{}", calls("+sum(a,.)")));
    conditions.push(format!("a == 1{}", calls("+json(a)[0]")));
    conditions
}

#[test]
fn the_guess_is_near_the_real_memory() {
    let threads = thread::available_parallelism().map_or(1, usize::from);
    // With many more, a long condition without an expression takes some MB more than its
    // guess: too little to matter, and no measure of the guess.
    let threads = threads.saturating_sub(1).clamp(1, 15);
    if let Ok(at) = std::env::var(PATTERN) {
        let at: usize = at.parse().expect("a number");
        println!("real {}", real_bytes(&conditions()[at], threads));
        return;
    }
    let conditions = conditions();
    let next = AtomicUsize::new(0);
    let wrong = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                while let at = next.fetch_add(1, Ordering::Relaxed)
                    && let Some(condition) = conditions.get(at)
                {
                    let real = measured(at);
                    let guess = guessed_filter_bytes(&filter(condition, 0), threads) as f64;
                    let ratio = guess / real;
                    let name: String = condition.chars().take(50).collect();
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

/// What the process says that measures this one of the [`conditions`]. In its own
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
fn filter(condition: &str, copy: usize) -> String {
    format!("{condition} and b == {copy}")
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
fn real_bytes(condition: &str, threads: usize) -> f64 {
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
        .map(|copy| compile(&filter(condition, copy)).expect("it compiles"))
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
    let mut sets: Vec<Vec<String>> = vec![letters.map(String::from).collect()];
    for set in [
        "abcx",
        "ab",
        "abcdefghijklmnopqrstuvwxyz -",
        "0123456789-",
        "a漢é😀жαb ",
    ] {
        sets.push(set.chars().map(String::from).collect());
    }
    sets.extend(PIECES.map(|set| set.iter().copied().map(str::to_owned).collect()));
    let mut records = Vec::new();
    for (at, set) in sets.iter().enumerate() {
        // Few of pieces are enough, and searches in them are slow.
        let count = if at < sets.len() - PIECES.len() {
            10
        } else {
            3
        };
        for _ in 0..count {
            let pieces = (0..1_000).map(|_| set[below(set.len())].as_str());
            let pieces: Vec<&str> = pieces.collect();
            records.push(format!("{{\"a\":\"{}\"}}", pieces.concat()));
            // The same in lines.
            let length = 2 + below(40);
            let lines: Vec<String> = pieces.chunks(length).map(<[&str]>::concat).collect();
            records.push(format!("{{\"a\":\"{}\"}}", lines.join("\\n")));
        }
    }
    records
}
