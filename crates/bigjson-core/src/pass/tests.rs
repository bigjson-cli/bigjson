//! The order of the chunks, passes that begin and end, and what goes wrong.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak, mpsc};
use std::thread;
use std::time::Duration;

use bigjson_text::Text;
use proptest::prelude::*;

use super::state::Next;
use super::test_support::*;
use super::{Answered, Count, Filtered, Passes, RecordTest, Verdict};
use crate::cancel::Cancel;
use crate::container::{
    Chunk, Chunks, Container, Direction, End, Extent, Found, LongRecords, Progress, Query, Record,
    SyntaxError, Use, Walk, Walked,
};
use crate::doc::Containers;
use crate::doc::value::Sizes;
use crate::error::{Error, ErrorCode};
use crate::kind::ContainerKind;
use crate::limits::{DENSITY_PARTS, MIB};
use crate::record::RecordNumber;
use crate::save::Matching;
use crate::source::ReadAt;
use crate::truth::Truth;

fn starts(records: &[Record]) -> Vec<u64> {
    records.iter().map(|record| record.start).collect()
}

/// Asks a search until it has an end or enough, and gives what it found, in the
/// order of the file.
#[track_caller]
fn search(filtered: &Filtered, from: u64, direction: Direction, most: usize) -> (Vec<u64>, End) {
    let mut search = filtered.search(from, direction, true);
    let mut found: Vec<u64> = Vec::new();
    let mut end = End::Pending;
    wait_for("a search", || {
        let more = search.next(most - found.len(), &Cancel::new());
        let more = more.expect("it reads");
        match direction {
            Direction::Forward => found.extend(starts(&more.records)),
            Direction::Backward => found.splice(0..0, starts(&more.records)).for_each(drop),
        }
        end = more.end;
        end != End::Pending
    });
    (found, end)
}

/// Another pass runs from its start to its end. A thread that has nothing better
/// to do comes to it only then. At the end no thread holds its container any more:
/// one does for a moment after its last chunk was counted, and as long the result
/// counts as one of an open container.
#[track_caller]
fn another_pass_runs(passes: &Arc<Passes>) {
    let other = lines(numbered(3, |_| true));
    wait_until_done(&open(passes, &other, "another", starts_with_x()));
    wait_for("the threads to let go", || Arc::strong_count(&other) == 1);
}

#[test]
fn chunks_near_the_place_come_first() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(10, |_| false)), Gate::shut());
    let focus = 4 * CHUNK + 3;
    let filtered = passes.open(&dynamic(&file), "x", starts_with_x(), 0, focus, no_news());
    let _workers = workers(&passes, 1);
    file.gate.let_through(3);
    wait_for("the fourth chunk", || file.walked().len() == 4);
    filtered.focus(u64::MAX);
    file.gate.let_through(usize::MAX);
    wait_until_done(&filtered);
    assert_eq!(file.walked(), [4, 5, 3, 6, 9, 8, 7, 2, 1, 0]);
}

#[test]
fn a_wish_goes_before_the_count() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(10, |_| true)), Gate::shut());
    let filtered = open(&passes, &file, "x", starts_with_x());
    let _workers = workers(&passes, 1);
    wait_for("the first chunk", || file.walked() == [0]);
    let _search = filtered.search(u64::MAX, Direction::Backward, true);
    file.gate.let_through(usize::MAX);
    wait_until_done(&filtered);
    assert_eq!(file.walked(), [0, 9, 1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn a_search_waits_without_testing() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(10, |_| true)), Gate::open());
    let filtered = open(&passes, &file, "x", starts_with_x());
    let mut search = filtered.search(0, Direction::Forward, true);
    let found = search.next(5, &Cancel::new()).expect("it reads");
    assert_eq!((found.records.len(), found.end), (0, End::Pending));
    assert_eq!((search.checked(), file.walked()), (0, vec![]));
    let found = search.next(0, &Cancel::new()).expect("it reads");
    assert_eq!((found.records.len(), found.end), (0, End::More));
}

#[test]
fn a_search_goes_on_until_it_finds_one() {
    let passes = Passes::new();
    let text = numbered(50, |number| number == 397);
    let file = Spy::new("file", lines(text), Gate::shut());
    let filtered = open(&passes, &file, "x", starts_with_x());
    filtered.stop_counting();
    let mut search = filtered.search(0, Direction::Forward, true);
    let _workers = workers(&passes, 1);
    for chunk in 1..50 {
        let found = search.next(1, &Cancel::new()).expect("it reads");
        assert_eq!((found.records.len(), found.end), (0, End::Pending));
        file.gate.let_through(1);
        // The first chunk counts when `next` has looked at it.
        wait_for("the next chunk", || {
            let found = search.next(1, &Cancel::new()).expect("it reads");
            assert_eq!((found.records.len(), found.end), (0, End::Pending));
            assert!(search.checked() <= 8 * chunk);
            search.checked() == 8 * chunk
        });
    }
    file.gate.let_through(1);
    wait_for("the match", || {
        let found = search.next(1, &Cancel::new()).expect("it reads");
        assert!(found.records.is_empty() || starts(&found.records) == [397 * 8]);
        found.end == End::More
    });
    assert_eq!(search.checked(), 400);
}

#[test]
fn a_search_backwards_ends_at_the_start() {
    let passes = Passes::new();
    let file = lines(numbered(10, |number| number > 50));
    let filtered = open(&passes, &file, "x", starts_with_x());
    let _workers = workers(&passes, 2);
    let found = search(&filtered, 50 * 8, Direction::Backward, 3);
    assert_eq!(found, (vec![], End::End));
    let found = search(&filtered, 51 * 8, Direction::Backward, 3);
    assert_eq!(found, (vec![51 * 8], End::End));
    // Another question after the end gives the same.
    let mut search = filtered.search(0, Direction::Backward, true);
    for _ in 0..2 {
        let found = search.next(3, &Cancel::new()).expect("it reads");
        assert_eq!((found.records.len(), found.end), (0, End::End));
    }
}

/// Stops the reads of an index, which come from the threads of a pool.
struct HeldIndex {
    bytes: Vec<u8>,
    gate: Gate,
}

impl ReadAt for HeldIndex {
    fn size(&self) -> u64 {
        self.bytes.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        if rayon::current_thread_index().is_some() {
            self.gate.pass();
        }
        self.bytes.read_at(offset, buffer)
    }
}

#[test]
fn a_line_condition_waits_for_the_numbers() {
    let passes = Passes::new();
    let source = Arc::new(HeldIndex {
        bytes: numbered(10, |_| false),
        gate: Gate::shut(),
    });
    let file = Spy::new(
        "file",
        lines_of(Arc::clone(&source) as Arc<dyn ReadAt>),
        Gate::open(),
    );
    let test =
        Asks::with_number(|record, _| verdict(record.number.expect("the number is known") > 20));
    let index = {
        let file = Arc::clone(&file);
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build();
        let pool = pool.expect("it starts");
        thread::spawn(move || pool.install(|| file.index(&Cancel::new())))
    };
    wait_for("the index", || source.gate.waiting() == 1);
    let test: Arc<dyn RecordTest> = test;
    let filtered = passes.open(&dynamic(&file), "line", test, 0, u64::MAX, no_news());
    // A search does not change that.
    let mut search = filtered.search(u64::MAX, Direction::Backward, true);
    let _workers = workers(&passes, 2);
    // The index has the first chunk, and will not give it back.
    wait_for("the first chunk", || filtered.count().checked == 8);
    another_pass_runs(&passes);
    assert_eq!(file.walked(), [0]);
    assert!(!filtered.count().done);
    source.gate.let_through(usize::MAX);
    let count = wait_until_done(&filtered);
    assert_eq!((count.matched, count.checked), (60, 80));
    let found = search.next(1, &Cancel::new()).expect("it reads");
    assert_eq!(starts(&found.records), [79 * 8]);
    let mut walked = file.walked();
    walked.sort_unstable();
    assert_eq!(walked, (0..10).collect::<Vec<_>>());
    index.join().expect("no panic").expect("it reads");
}

#[test]
fn a_line_condition_needs_no_other_index() {
    let passes = Passes::new();
    let file = lines(numbered(10, |_| false));
    let filtered = open(&passes, &file, "line", ByCondition::of("$line > 70"));
    let _workers = workers(&passes, 3);
    assert_eq!(wait_until_done(&filtered).matched, 10);
}

#[test]
fn a_stopped_count_still_answers_windows() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(10, |_| true)), Gate::open());
    let filtered = open(&passes, &file, "x", starts_with_x());
    filtered.stop_counting();
    let _workers = workers(&passes, 1);
    let found = search(&filtered, 5 * CHUNK, Direction::Forward, 8);
    let expected: Vec<u64> = (40..48).map(|number| 8 * number).collect();
    assert_eq!(found, (expected, End::More));
    another_pass_runs(&passes);
    assert_eq!(file.walked(), [5]);
    let count = filtered.count();
    assert_eq!((count.checked, count.done), (8, false));
    assert!((count.share - 0.1).abs() < 1e-9);
}

#[test]
fn two_holds_share_a_pass() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(10, |_| true)), Gate::shut());
    let one = open(&passes, &file, "x", starts_with_x());
    let other = open(&passes, &file, "x", starts_with_x());
    let _workers = workers(&passes, 2);
    one.stop_counting();
    drop(one);
    file.gate.let_through(usize::MAX);
    assert_eq!(wait_until_done(&other).matched, 80);
    let again = open(&passes, &file, "x", starts_with_x());
    assert_eq!(again.count(), other.count());
    let mut walked = file.walked();
    walked.sort_unstable();
    assert_eq!(walked, (0..10).collect::<Vec<_>>());
}

/// A test that never ends unless it is cancelled. It says when it began, and
/// when it was stopped.
fn endless(began: &Arc<AtomicUsize>, stopped: &Arc<AtomicUsize>) -> Arc<dyn RecordTest> {
    let (began, stopped) = (Arc::clone(began), Arc::clone(stopped));
    Asks::new(move |_, cancel| {
        began.fetch_add(1, Ordering::SeqCst);
        wait_for("the signal", || cancel.is_cancelled());
        stopped.fetch_add(1, Ordering::SeqCst);
        Err(Error::Cancelled)
    })
}

#[test]
fn a_dropped_pass_stops() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(10, |_| true)), Gate::open());
    let (began, stopped) = (Arc::default(), Arc::default());
    let filtered = open(&passes, &file, "x", endless(&began, &stopped));
    let _workers = workers(&passes, 1);
    wait_for("the first record", || began.load(Ordering::SeqCst) == 1);
    drop(filtered);
    another_pass_runs(&passes);
    assert_eq!(stopped.load(Ordering::SeqCst), 1);
    assert_eq!(file.walked(), [0]);
    // Nothing was tested, so nothing is kept.
    assert_eq!(passes.state().passes.len(), 1);
}

#[test]
fn passes_take_turns() {
    let passes = Passes::new();
    let one = Spy::new("one", lines(numbered(10, |_| true)), Gate::open());
    let other = Arc::new(Spy {
        before: Box::new(|| ()),
        name: "other",
        walks: Arc::clone(&one.walks),
        gate: Gate::open(),
        asked: AtomicUsize::new(0),
        inner: lines(numbered(10, |_| true)),
    });
    let first = open(&passes, &one, "x", starts_with_x());
    let second = open(&passes, &other, "x", starts_with_x());
    let _workers = workers(&passes, 1);
    wait_until_done(&first);
    wait_until_done(&second);
    let walks = lock(&one.walks);
    assert_eq!(walks.len(), 20);
    for (at, (name, index)) in walks.iter().enumerate() {
        assert_eq!((*name, *index), (["one", "other"][at % 2], at as u64 / 2));
    }
}

#[test]
fn searches_take_turns() {
    let passes = Passes::new();
    let one = Spy::new("one", lines(numbered(10, |_| false)), Gate::shut());
    let other = Arc::new(Spy {
        before: Box::new(|| ()),
        name: "other",
        walks: Arc::clone(&one.walks),
        gate: Gate::open(),
        asked: AtomicUsize::new(0),
        inner: lines(numbered(10, |_| false)),
    });
    let first = open(&passes, &one, "x", starts_with_x());
    first.stop_counting();
    let _long = first.search(0, Direction::Forward, true);
    let _workers = workers(&passes, 1);
    one.gate.let_through(4);
    wait_for("the fifth chunk", || one.walked().len() == 5);
    let second = open(&passes, &other, "x", starts_with_x());
    second.stop_counting();
    let _short = second.search(0, Direction::Forward, true);
    one.gate.let_through(usize::MAX);
    wait_for("both", || lock(&one.walks).len() == 20);
    let walks = lock(&one.walks);
    let names: String = walks.iter().map(|(name, _)| &name[2..3]).collect();
    // `e` is the old one, `h` the new one. That does not get what the old one had
    // before it came: they take turns at once.
    assert_eq!(names, "eeeee".to_owned() + "eheheheheh" + "hhhhh");
}

#[test]
fn a_name_stands_for_its_test() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(10, |_| true)), Gate::open());
    let _workers = workers(&passes, 2);
    let first = open(&passes, &file, "x", starts_with_x());
    let never = Asks::new(|_, _| verdict(false));
    let same = open(
        &passes,
        &file,
        "x",
        Arc::clone(&never) as Arc<dyn RecordTest>,
    );
    assert_eq!(wait_until_done(&same).matched, 80);
    assert_eq!(first.count(), same.count());
    assert_eq!((never.calls(), Arc::strong_count(&never)), (0, 1));

    let other = open(
        &passes,
        &file,
        "y",
        Arc::clone(&never) as Arc<dyn RecordTest>,
    );
    assert_eq!(wait_until_done(&other).matched, 0);
    assert_eq!((never.calls(), file.walked().len()), (80, 20));
    // The same name on another container is a pass of its own too.
    let elsewhere = lines(numbered(2, |_| true));
    let elsewhere = open(&passes, &elsewhere, "x", starts_with_x());
    assert_eq!(wait_until_done(&elsewhere).matched, 16);
}

/// Finds texts of even length. It knows at once that those with a `!` are odd.
struct EvenLength;

impl RecordTest for EvenLength {
    fn test(&self, record: &super::Candidate<'_>, _cancel: &Cancel) -> Result<Verdict, Error> {
        let text = record.text.expect("they are small");
        assert!(!text.contains(&b'!'), "it was said that this cannot match");
        assert_eq!(text.len() as u64, record.bytes);
        verdict(text.len().is_multiple_of(2))
    }

    fn cannot_match(&self, text: &[u8]) -> bool {
        text.contains(&b'!')
    }

    fn needs_number(&self) -> bool {
        false
    }
}

#[test]
fn a_test_that_is_no_condition_works() {
    let texts: Vec<String> = (0..300)
        .map(|number| {
            let text = "z".repeat(number * 7 % 23);
            if text.len().is_multiple_of(2) || number % 3 > 0 {
                text
            } else {
                text[1..].to_owned() + "!"
            }
        })
        .collect();
    let mut expected = Vec::new();
    let mut at = 0;
    for text in &texts {
        if text.len().is_multiple_of(2) {
            expected.push(at);
        }
        at += text.len() as u64 + 1;
    }
    let passes = Passes::new();
    let file = lines(texts.join("\n") + "\n");
    let filtered = open(&passes, &file, "even", Arc::new(EvenLength));
    let _workers = workers(&passes, 3);
    let count = wait_until_done(&filtered);
    assert_eq!(count.matched, expected.len() as u64);
    assert_eq!(count.checked, 300);
    let found = search(&filtered, 0, Direction::Forward, 1_000);
    assert_eq!(found, (expected, End::End));
}

#[test]
fn a_record_that_cannot_match_is_never_a_match() {
    /// Calls every record a match, but says of those with an `x` that they are
    /// none.
    struct Contradicts;
    impl RecordTest for Contradicts {
        fn test(&self, _: &super::Candidate<'_>, _: &Cancel) -> Result<Verdict, Error> {
            verdict(true)
        }
        fn cannot_match(&self, text: &[u8]) -> bool {
            text[0] == b'x'
        }
        fn needs_number(&self) -> bool {
            false
        }
    }
    let passes = Passes::new();
    let file = lines(numbered(10, |number| number % 3 == 0));
    let filtered = open(&passes, &file, "all", Arc::new(Contradicts));
    let _workers = workers(&passes, 2);
    let count = wait_until_done(&filtered);
    assert_eq!((count.matched, count.checked), (53, 80));
}

/// A counting test, as a test of a pass and as itself.
macro_rules! counted {
    () => {{
        let test = Asks::new(|record, _| {
            verdict(record.text.is_some_and(|text| text.first() == Some(&b'x')))
        });
        (Arc::clone(&test) as Arc<dyn RecordTest>, test)
    }};
}

#[test]
fn a_kept_result_is_used_again() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(10, |n| n % 5 == 0)), Gate::open());
    let _workers = workers(&passes, 2);
    let first = open(&passes, &file, "a", starts_with_x());
    let count = wait_until_done(&first);
    let second = open(&passes, &file, "b", starts_with_x());
    drop(first);
    wait_until_done(&second);
    let (test, calls) = counted!();
    let again = open(&passes, &file, "a", test);
    drop(second);
    assert_eq!(again.count(), count);
    assert_eq!((count.matched, count.done), (16, true));
    assert_eq!(search(&again, 0, Direction::Forward, 100).0.len(), 16);
    assert_eq!((calls.calls(), file.walked().len()), (0, 20));
}

#[test]
fn a_change_makes_kept_results_useless() {
    let passes = Passes::new();
    let file = lines(numbered(10, |_| true));
    let _workers = workers(&passes, 2);
    wait_until_done(&open(&passes, &file, "a", starts_with_x()));
    assert!(passes.kept_bytes() > 0);
    let (test, calls) = counted!();
    let changed = passes.open(&dynamic(&file), "a", test, 1, 0, no_news());
    // The old one can never be used again.
    assert_eq!(passes.state().passes.len(), 1);
    wait_until_done(&changed);
    assert_eq!(calls.calls(), 80);
}

#[test]
fn two_earlier_results_are_kept() {
    let passes = Passes::new();
    let file = lines(numbered(10, |_| true));
    let _workers = workers(&passes, 2);
    let mut current = None;
    let mut calls = |name: &str| {
        let (test, calls) = counted!();
        let next = open(&passes, &file, name, test);
        wait_until_done(&next);
        // The new view opens before the old one closes.
        current = Some(next);
        calls.calls()
    };
    assert_eq!(["a", "b", "c", "d"].map(&mut calls), [80; 4]);
    assert_eq!(calls("a"), 80);
    assert_eq!(["d", "c"].map(&mut calls), [0, 0]);
}

#[test]
fn the_result_that_was_used_last_stays() {
    let passes = Passes::new();
    let file = lines(numbered(10, |_| true));
    let _workers = workers(&passes, 2);
    let mut current = None;
    let mut calls = |name: &str| {
        let (test, calls) = counted!();
        let next = open(&passes, &file, name, test);
        wait_until_done(&next);
        current = Some(next);
        calls.calls()
    };
    // `a` is older than `b`, but it was used after it.
    assert_eq!(
        ["a", "b", "a", "c", "d"].map(&mut calls),
        [80, 80, 0, 80, 80]
    );
    assert_eq!(["a", "b"].map(&mut calls), [0, 80]);
}

#[test]
fn kept_results_stay_within_their_limit() {
    const LIMIT: u64 = 2_000;
    let passes = Passes::with_limit(LIMIT);
    let _workers = workers(&passes, 1);
    // Each on a file of its own, so that only the limit counts.
    let files: Vec<_> = (0..12)
        .map(|_| lines(numbered(2, |n| n % 3 == 0)))
        .collect();
    let run = |at: usize| {
        let filtered = open(&passes, &files[at], "a", starts_with_x());
        wait_until_done(&filtered);
        filtered
    };
    let used = run(0);
    let each = passes.kept_bytes();
    assert!((100..LIMIT / 2).contains(&each), "{each}");
    for at in 1..12 {
        drop(run(at));
        assert!(passes.kept_bytes() <= LIMIT);
    }
    let fit = LIMIT / each;
    assert_eq!(passes.kept_bytes(), fit * each);
    // The one in use and the newest ones are there, and no other.
    let is_kept = |at: usize| {
        let state = passes.state();
        state
            .passes
            .values()
            .any(|pass| pass.is_for(&dynamic(&files[at])))
    };
    let kept: Vec<usize> = (0..12).filter(|&at| is_kept(at)).collect();
    let newest = 13 - usize::try_from(fit).expect("it is small");
    assert_eq!(kept, [0].into_iter().chain(newest..12).collect::<Vec<_>>());

    // Results in use stay, even if they alone are too large.
    let all: Vec<_> = (0..12).map(run).collect();
    assert_eq!(passes.kept_bytes(), 12 * each);
    assert!(all.iter().all(|filtered| filtered.count().done));
    drop((all, used));
    assert!(passes.kept_bytes() <= LIMIT);
}

/// Hundreds of files, each counted once: nobody asks for the bytes, and still the oldest results
/// go. [`Passes::kept_bytes`] would clean up by itself, so it is not asked here.
#[test]
fn the_limit_holds_over_many_files() {
    const LIMIT: u64 = 6_000;
    let passes = Passes::with_limit(LIMIT);
    let _workers = workers(&passes, 1);
    let files: Vec<_> = (0..200)
        .map(|_| lines(numbered(2, |n| n % 3 == 0)))
        .collect();
    for file in &files {
        let filtered = open(&passes, file, "a", starts_with_x());
        wait_until_done(&filtered);
        drop(filtered);
        let bytes = passes.state().bytes();
        assert!((1..=LIMIT).contains(&bytes), "{bytes}");
    }
}

/// The sum of the bytes is right whatever happens to the passes: [`Passes::kept_bytes`] and
/// each look at the limit compare it with the passes. And of what nobody uses the newest stays.
#[test]
fn the_sum_of_the_bytes_is_always_right() {
    const LIMIT: u64 = 6_000;
    let mut seed = 1_u64;
    let mut chance = |of: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(11);
        usize::try_from(seed >> 33).expect("it is small") % of
    };
    let passes = Passes::with_limit(LIMIT);
    let _workers = workers(&passes, 2);
    let new_file = |chunks: usize| lines(numbered(chunks as u64, |n| n % 3 == 0));
    let mut files: Vec<_> = (0..8).map(|at| new_file(1 + at % 4)).collect();
    let mut texts: Vec<Vec<u8>> = (0..8)
        .map(|at| numbered(1 + at % 4, |n| n % 3 == 0))
        .collect();
    let mut held: Vec<Filtered> = Vec::new();
    for _ in 0..1_500 {
        let at = chance(files.len());
        match chance(9) {
            0..=2 => {
                let name = ["a", "b", "c", "d"][chance(4)];
                held.push(open(&passes, &files[at], name, starts_with_x()));
            }
            3..=5 if !held.is_empty() => drop(held.swap_remove(chance(held.len()))),
            6 if !held.is_empty() => {
                let one = &held[chance(held.len())];
                wait_for("a pass", || one.count().done || one.failure().is_some());
            }
            7 => {
                texts[at].extend(numbered(1, |n| n % 2 == 0));
                grow(&files[at], texts[at].clone());
                passes.grown(&dynamic(&files[at]));
            }
            8 if chance(4) == 0 => {
                passes.forget(&dynamic(&files[at]));
                texts[at] = numbered(2, |n| n % 3 == 0);
                files[at] = new_file(2);
            }
            _ => {}
        }
        let state = passes.state();
        state.bytes();
        assert!(state.is_in_order());
    }
    held.clear();
    assert!(passes.kept_bytes() <= LIMIT);
    drop(files);
    wait_for("the last chunks", || passes.kept_bytes() == 0);
    assert!(passes.state().passes.is_empty());
}

#[test]
fn kinds_take_part_in_the_limit_of_memory() {
    const CHUNKS: u64 = 20;
    const KINDS: u32 = 1_000;
    // Each on a file of its own, so that only the limit counts.
    let files: Vec<_> = (0..4).map(|_| lines(numbered(CHUNKS, |_| false))).collect();
    let bytes_of = |passes: &Arc<Passes>, kinds| {
        let _workers = workers(passes, 2);
        let filtered = open(passes, &files[0], "a", Arc::new(ManyKinds(kinds)));
        wait_until_done(&filtered);
        passes.kept_bytes()
    };
    let without = bytes_of(&Passes::new(), 0);
    let with = bytes_of(&Passes::new(), KINDS);
    assert_eq!(with - without, 8 * u64::from(KINDS) * CHUNKS);

    // Two have room, and the third pushes out the oldest one.
    let passes = Passes::with_limit(2 * with + without);
    let _workers = workers(&passes, 2);
    for file in &files {
        wait_until_done(&open(&passes, file, "a", Arc::new(ManyKinds(KINDS))));
    }
    assert_eq!(passes.kept_bytes(), 2 * with);
    let state = passes.state();
    let is_kept = |file: &Arc<crate::jsonl::Lines>| {
        let mut passes = state.passes.values();
        passes.any(|pass| pass.is_for(&dynamic(file)))
    };
    let kept: Vec<bool> = files.iter().map(is_kept).collect();
    assert_eq!(kept, [false, false, true, true]);
}

#[test]
fn a_kept_result_holds_no_file_open() {
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let file = lines(numbered(3, |_| true));
    let gone: Weak<_> = Arc::downgrade(&file);
    wait_until_done(&open(&passes, &file, "a", starts_with_x()));
    assert!(passes.kept_bytes() > 0);
    drop(file);
    // The last thread may still hold what it has just tested.
    wait_for("the file to be closed", || gone.upgrade().is_none());
    another_pass_runs(&passes);
    assert_eq!(passes.state().passes.len(), 1);
}

/// The count of a new pass over the same bytes.
fn fresh(bytes: &[u8]) -> Count {
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let file = lines(bytes);
    wait_until_done(&open(&passes, &file, "x", starts_with_x()))
}

fn same_but_time(count: Count, other: &Count) -> Count {
    Count {
        elapsed: other.elapsed,
        ..count
    }
}

#[test]
fn a_grown_file_is_tested_on() {
    let passes = Passes::new();
    let mut text = numbered(3, |number| number % 2 == 0);
    text.extend(b"x1");
    let inner = lines(text.clone());
    let file = Spy::new("file", Arc::clone(&inner), Gate::open());
    // The last line is a match as it is now, and none when it has gone on.
    let test = Asks::new(|record, _| {
        let text = record.text.expect("it is small");
        verdict(text[0] == b'x' && !text.ends_with(b"!"))
    });
    let (told, news) = mpsc::channel();
    let told = Mutex::new(told);
    let news_of: super::News = Arc::new(move || {
        let _ = lock(&told).send(());
    });
    let filtered = passes.open(&dynamic(&file), "x", test, 0, 0, news_of);
    let _workers = workers(&passes, 2);
    let count = wait_until_done(&filtered);
    assert_eq!(
        (count.matched, count.checked, count.total),
        (13, 25, Some(25))
    );

    text.extend(b"23!\n");
    text.extend(numbered(20, |number| number % 4 == 0));
    file.gate.shut_again();
    let before = file.walked().len();
    grow(&inner, text.clone());
    while news.try_recv().is_ok() {}
    passes.grown(&dynamic(&file));
    news.recv_timeout(PATIENCE)
        .expect("there is something to ask");
    let count = filtered.count();
    assert_eq!((count.done, count.total), (false, None));
    file.gate.let_through(usize::MAX);
    let count = wait_until_done(&filtered);
    assert_eq!(
        (count.matched, count.checked, count.total),
        (52, 185, Some(185))
    );
    // The last old chunk again, and the new ones.
    let mut walked = file.walked().split_off(before);
    walked.sort_unstable();
    assert_eq!(walked, (3..24).collect::<Vec<_>>());
}

#[test]
fn a_long_last_line_that_goes_on_is_tested_again() {
    let passes = Passes::new();
    let mut text = numbered(2, |_| false);
    // It starts in the third chunk and ends in the sixth.
    text.extend([b"b", &[b'-'; 200][..]].concat());
    let inner = lines(text.clone());
    let file = Spy::new("file", Arc::clone(&inner), Gate::open());
    let ends_with_x =
        Asks::new(|record, _| verdict(record.text.is_some_and(|text| text.ends_with(b"x"))));
    let filtered = open(&passes, &file, "x", ends_with_x);
    let _workers = workers(&passes, 2);
    let count = wait_until_done(&filtered);
    assert_eq!((count.matched, count.checked), (0, 17));
    let before = file.walked().len();

    text.extend(b"x\nx\n");
    grow(&inner, text);
    passes.grown(&dynamic(&file));
    let count = wait_until_done(&filtered);
    assert_eq!((count.matched, count.checked), (2, 18));
    let mut walked = file.walked().split_off(before);
    walked.sort_unstable();
    assert_eq!(walked, [2, 5]);
}

#[test]
fn a_chunk_in_work_while_the_file_grows_is_tested_again() {
    let passes = Passes::new();
    let mut text = numbered(1, |_| true);
    text.extend(b"x1");
    let inner = lines(text.clone());
    let file = Spy::new("file", Arc::clone(&inner), Gate::open());
    // The test of the last line waits while the file grows.
    let (reached, go_on) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let test = {
        let (reached, go_on) = (Arc::clone(&reached), Arc::clone(&go_on));
        Asks::new(move |record, _| {
            let text = record.text.expect("it is small");
            if text == b"x1" {
                reached.store(true, Ordering::SeqCst);
                wait_for("the file to grow", || go_on.load(Ordering::SeqCst));
            }
            verdict(text[0] == b'x' && !text.ends_with(b"!"))
        })
    };
    let filtered = open(&passes, &file, "x", test);
    let _workers = workers(&passes, 1);
    wait_for("the last line", || reached.load(Ordering::SeqCst));
    text.extend(b"!\nx2\n");
    grow(&inner, text);
    passes.grown(&dynamic(&file));
    go_on.store(true, Ordering::SeqCst);
    let count = wait_until_done(&filtered);
    assert_eq!((count.matched, count.checked), (9, 10));
    assert_eq!(file.walked(), [0, 1, 1]);
}

#[test]
fn a_grown_file_does_not_wake_a_stopped_count() {
    let passes = Passes::new();
    let mut text = numbered(3, |_| true);
    let inner = lines(text.clone());
    let file = Spy::new("file", Arc::clone(&inner), Gate::open());
    let filtered = open(&passes, &file, "x", starts_with_x());
    let _workers = workers(&passes, 1);
    wait_until_done(&filtered);
    filtered.stop_counting();
    text.extend(numbered(3, |_| true));
    grow(&inner, text);
    passes.grown(&dynamic(&file));
    another_pass_runs(&passes);
    let count = filtered.count();
    assert_eq!((count.checked, count.done), (24, false));
    assert_eq!(file.walked(), [0, 1, 2]);
    let found = search(&filtered, 5 * CHUNK, Direction::Forward, 1);
    assert_eq!(found, (vec![5 * CHUNK], End::More));
    another_pass_runs(&passes);
    assert_eq!(file.walked(), [0, 1, 2, 5]);
}

#[test]
fn a_kept_result_grows_with_its_file() {
    let passes = Passes::new();
    let mut text = numbered(3, |_| true);
    let inner = lines(text.clone());
    let file = Spy::new("file", Arc::clone(&inner), Gate::open());
    let _workers = workers(&passes, 1);
    wait_until_done(&open(&passes, &file, "x", starts_with_x()));
    text.extend(b"x\na\nx");
    grow(&inner, text.clone());
    passes.grown(&dynamic(&file));
    file.gate.shut_again();
    let again = open(&passes, &file, "x", starts_with_x());
    assert!(!again.count().done);
    file.gate.let_through(usize::MAX);
    let count = wait_until_done(&again);
    assert_eq!(same_but_time(fresh(&text), &count), count);
    assert_eq!(file.walked(), [0, 1, 2, 3]);
}

#[test]
fn a_search_goes_on_into_the_new_part() {
    let passes = Passes::new();
    let mut text = b"x1\na\nx".to_vec();
    let file = lines(text.clone());
    let filtered = open(&passes, &file, "x", starts_with_x());
    let mut search = filtered.search(0, Direction::Forward, true);
    let _workers = workers(&passes, 1);
    let mut ask = |expected: &[u64], checked| {
        let mut found = Vec::new();
        wait_for("the end", || {
            let more = search.next(10, &Cancel::new()).expect("it reads");
            found.extend(starts(&more.records));
            more.end == End::End
        });
        assert_eq!(found, expected);
        // What is tested again counts once.
        assert_eq!(search.checked(), checked);
    };
    ask(&[0, 5], 3);
    text.extend(b"2\nb\nx3\n");
    text.extend([b'c'; 100]);
    text.extend(b"\nx4");
    grow(&file, text);
    passes.grown(&dynamic(&file));
    ask(&[10, 114], 7);
}

/// A thread that asks for all matches, and what came of it.
fn all_in_order(filtered: &Filtered) -> mpsc::Receiver<Result<Vec<u64>, Error>> {
    let mut matches = filtered.in_order();
    let (send, result) = mpsc::channel();
    thread::spawn(move || {
        let mut found = Vec::new();
        let ended = loop {
            match matches.next(&Cancel::new()) {
                Ok(Some(records)) => found.extend(starts(&records)),
                Ok(None) => break Ok(found),
                Err(error) => break Err(error),
            }
        };
        // It keeps the pass in use, and whoever gets the result may ask for that.
        drop(matches);
        send.send(ended)
    });
    result
}

#[test]
fn forget_ends_the_passes() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(10, |_| true)), Gate::shut());
    let _workers = workers(&passes, 1);
    let other = lines(numbered(1, |_| true));
    let kept = open(&passes, &other, "x", starts_with_x());
    wait_until_done(&kept);

    let told = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&told);
    let news: super::News = Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    let filtered = passes.open(&dynamic(&file), "x", starts_with_x(), 0, 0, news);
    let all = all_in_order(&filtered);
    file.gate.let_through(1);
    wait_for("the second chunk", || file.walked().len() == 2);
    let before = told.load(Ordering::SeqCst);
    passes.forget(&dynamic(&file));
    assert!(told.load(Ordering::SeqCst) > before);
    let ended = all.recv_timeout(PATIENCE).expect("it ends");
    assert_eq!(ended.expect_err("it is gone").code(), ErrorCode::Changed);
    for _ in 0..2 {
        let failure = filtered.failure().expect("it has failed");
        assert_eq!(failure.code(), ErrorCode::Changed);
    }
    let mut search = filtered.search(0, Direction::Forward, true);
    let error = search.next(1, &Cancel::new()).expect_err("it has failed");
    assert_eq!(error.code(), ErrorCode::Changed);
    file.gate.let_through(usize::MAX);
    another_pass_runs(&passes);
    assert_eq!(file.walked().len(), 2);
    assert!(!filtered.count().done);
    assert!(kept.failure().is_none());

    // What is kept is dropped at once.
    drop(kept);
    assert!(passes.kept_bytes() > 0);
    drop((search, filtered));
    passes.forget(&dynamic(&other));
    assert_eq!(passes.kept_bytes(), 0);
}

#[test]
fn a_chunk_that_ends_after_the_failure_does_not_count() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(1, |_| true)), Gate::open());
    let gate = Arc::new(Gate::shut());
    let inside = Arc::clone(&gate);
    // It does not notice the signal.
    let test = Asks::new(move |record, _| {
        if record.text.is_some_and(|text| text.ends_with(b"7")) {
            inside.pass();
        }
        verdict(true)
    });
    let filtered = open(&passes, &file, "x", test);
    let _workers = workers(&passes, 1);
    wait_for("the last record", || gate.waiting() == 1);
    passes.forget(&dynamic(&file));
    gate.let_through(1);
    another_pass_runs(&passes);
    let count = filtered.count();
    assert_eq!((count.matched, count.checked, count.done), (0, 0, false));
}

#[test]
fn a_failure_stops_the_other_threads() {
    let passes = Passes::new();
    let file = lines(numbered(2, |number| number < 8));
    let stopped = Arc::new(AtomicUsize::new(0));
    let (count, began) = (Arc::clone(&stopped), AtomicBool::new(false));
    let test = Asks::new(move |record, cancel| {
        if record.text.is_some_and(|text| text[0] == b'x') {
            began.store(true, Ordering::SeqCst);
            wait_for("the signal", || cancel.is_cancelled());
            count.fetch_add(1, Ordering::SeqCst);
            return Err(Error::Cancelled);
        }
        wait_for("the other thread", || began.load(Ordering::SeqCst));
        Err(Error::ContainerGone)
    });
    let filtered = open(&passes, &file, "x", test);
    let _workers = workers(&passes, 2);
    wait_for("the failure", || filtered.failure().is_some());
    wait_for("the other thread to stop", || {
        stopped.load(Ordering::SeqCst) == 1
    });
    let failure = filtered.failure().expect("it has failed");
    assert_eq!(failure.code(), ErrorCode::ContainerGone);
}

/// Bytes with a function that is called before each read.
struct Before<F>(Vec<u8>, F);

impl<F: Fn(u64) -> Result<(), Error> + Send + Sync> ReadAt for Before<F> {
    fn size(&self) -> u64 {
        self.0.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        (self.1)(offset)?;
        self.0.read_at(offset, buffer)
    }
}

/// Runs a pass that has to fail beside one that must not notice it.
#[track_caller]
fn fails_alone(file: &Arc<impl Container + 'static>, test: Arc<dyn RecordTest>) -> Error {
    let passes = Passes::new();
    let good = lines(numbered(10, |number| number % 2 == 0));
    let beside = open(&passes, &good, "x", starts_with_x());
    let failing = open(&passes, file, "x", test);
    let all = all_in_order(&failing);
    let _workers = workers(&passes, 2);
    wait_for("the failure", || failing.failure().is_some());
    assert_eq!(wait_until_done(&beside).matched, 40);
    let failure = failing.failure().expect("it has failed");
    for error in [
        failing.failure().expect("it has failed"),
        all.recv_timeout(PATIENCE)
            .expect("it ends")
            .expect_err("it fails"),
        failing
            .search(0, Direction::Forward, true)
            .next(1, &Cancel::new())
            .expect_err("it has failed"),
    ] {
        assert_eq!(error.code(), failure.code());
        assert_eq!(error.to_string(), failure.to_string());
    }
    assert!(!failing.count().done);
    // The threads live on.
    another_pass_runs(&passes);
    failure
}

#[test]
fn a_fault_ends_only_its_pass() {
    let source = Before(numbered(10, |_| true), |offset| {
        assert!(offset < 3 * CHUNK, "a fault that a test makes");
        Ok(())
    });
    let failure = fails_alone(&lines_of(Arc::new(source)), starts_with_x());
    assert_eq!(failure.code(), ErrorCode::Internal);
    assert_eq!(
        failure.to_string(),
        "Something went wrong inside bigjson. Try again."
    );
}

#[test]
fn a_read_error_ends_the_pass() {
    let source = Before(numbered(10, |_| true), |offset| {
        if offset < 3 * CHUNK {
            return Ok(());
        }
        let reason = io::Error::new(io::ErrorKind::PermissionDenied, "the disk is gone");
        Err(Error::Read(reason))
    });
    let failure = fails_alone(&lines_of(Arc::new(source)), starts_with_x());
    assert_eq!(
        failure.to_string(),
        "The file cannot be read: the disk is gone"
    );
    let Error::Read(reason) = failure else {
        panic!("{failure:?} is no error of the system")
    };
    assert_eq!(reason.kind(), io::ErrorKind::PermissionDenied);
}

#[test]
fn a_file_that_became_shorter_ends_the_pass() {
    /// Has lost its second half since it was opened.
    struct Shorter(Vec<u8>);
    impl ReadAt for Shorter {
        fn size(&self) -> u64 {
            2 * self.0.size()
        }
        fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
            self.0.read_at(offset, buffer)
        }
    }
    let file = lines_of(Arc::new(Shorter(numbered(5, |_| true))));
    let failure = fails_alone(&file, starts_with_x());
    assert_eq!(failure.code(), ErrorCode::Changed);
}

#[test]
fn a_test_that_fails_ends_the_pass() {
    let file = lines(numbered(10, |number| number == 42));
    let fails = |error: fn() -> Error| {
        Asks::new(move |record, _| {
            if record.text.is_some_and(|text| text[0] == b'x') {
                return Err(error());
            }
            verdict(true)
        })
    };
    let failure = fails_alone(&file, fails(|| Error::Changed));
    assert_eq!(failure.code(), ErrorCode::Changed);
    // Nobody has cancelled it, so it would only do it again.
    let failure = fails_alone(&file, fails(|| Error::Cancelled));
    assert_eq!(failure.code(), ErrorCode::Internal);
}

/// A build of an index is a test, and it says why it cannot go on.
#[test]
fn the_reason_of_a_failed_test_is_kept() {
    let errors: [(fn() -> Error, _, _); 3] = [
        (
            || Error::IndexRefused {
                reason: Text::data("The index on level would save too little."),
            },
            ErrorCode::IndexRefused,
            "The index on level would save too little.",
        ),
        (
            || Error::NoSpace {
                path: "indexes/level.data".into(),
            },
            ErrorCode::NoSpace,
            "There is not enough space for indexes/level.data",
        ),
        (
            || Error::Write {
                path: "indexes/level.data".into(),
                reason: io::Error::other("the disk is gone"),
            },
            ErrorCode::WriteFailed,
            "indexes/level.data cannot be written: the disk is gone",
        ),
    ];
    for (error, code, sentence) in errors {
        let file = lines(numbered(10, |number| number == 42));
        let test = Asks::new(move |record, _| {
            if record.text.is_some_and(|text| text[0] == b'x') {
                return Err(error());
            }
            verdict(false)
        });
        let failure = fails_alone(&file, test);
        assert_eq!(failure.code(), code);
        assert_eq!(failure.to_string(), sentence);
    }
}

#[test]
fn a_test_that_panics_ends_the_pass() {
    let file = lines(numbered(10, |number| number == 42));
    let test = Asks::new(|record, _| {
        let is_bad = record.text.is_some_and(|text| text[0] == b'x');
        assert!(!is_bad, "a fault that a test makes");
        verdict(true)
    });
    let failure = fails_alone(&file, test);
    assert_eq!(failure.code(), ErrorCode::Internal);
}

/// What a container can be asked by the passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Question {
    Walk,
    Chunk,
    Pick,
    Chunks,
    ChunkAt,
    Extent,
    Progress,
}

/// Lines whose container panics when it is asked one thing, for good.
struct Panicking {
    inner: Arc<crate::jsonl::Lines>,
    at: Question,
    /// How often it answers before.
    left: AtomicUsize,
}

impl Panicking {
    fn new(at: Question, left: usize) -> Arc<Self> {
        Arc::new(Self {
            inner: lines(numbered(10, |_| true)),
            at,
            left: AtomicUsize::new(left),
        })
    }

    fn asked(&self, question: Question) {
        if question == self.at {
            let less = |left: usize| left.checked_sub(1);
            let answers = self
                .left
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, less);
            assert!(answers.is_ok(), "a fault that a test makes");
        }
    }
}

impl Container for Panicking {
    fn kind(&self) -> ContainerKind {
        self.inner.kind()
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        self.inner.bytes()
    }

    fn extent(&self) -> Extent {
        self.asked(Question::Extent);
        self.inner.extent()
    }

    fn progress(&self) -> Progress {
        self.asked(Question::Progress);
        self.inner.progress()
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        None
    }

    fn focus(&self, _offset: u64) {}

    fn index(&self, _cancel: &Cancel) -> Result<(), Error> {
        Ok(())
    }

    fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error> {
        self.inner.records(query, cancel)
    }

    fn chunks(&self) -> Chunks {
        self.asked(Question::Chunks);
        self.inner.chunks()
    }

    fn chunk(&self, index: u64) -> Option<Chunk> {
        self.asked(Question::Chunk);
        self.inner.chunk(index)
    }

    fn chunk_at(&self, offset: u64) -> Option<u64> {
        self.asked(Question::ChunkAt);
        self.inner.chunk_at(offset)
    }

    fn walk(
        &self,
        chunk: &Chunk,
        how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        self.asked(Question::Walk);
        self.inner.walk(chunk, how, each)
    }

    fn pick(
        &self,
        chunk: &Chunk,
        positions: &[u32],
        cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        self.asked(Question::Pick);
        self.inner.pick(chunk, positions, cancel)
    }
}

/// A test that knows a chunk but for one record, which the pass then picks.
fn leaves_one_open(needs_number: bool) -> Arc<dyn RecordTest> {
    let records: Arc<dyn RecordTest> = if needs_number {
        // The numbers of a chunk are asked for before it is taken.
        Asks::with_number(|_, _| verdict(true))
    } else {
        starts_with_x()
    };
    ByChunk::new(records, |container, chunk, how| {
        answer(container, chunk, how, &*starts_with_x(), &|at| at == 3).map(Some)
    })
}

#[test]
fn a_panic_in_a_container_ends_one_pass() {
    let all = [
        Question::Walk,
        Question::Chunk,
        Question::Pick,
        Question::Chunks,
        Question::ChunkAt,
        Question::Extent,
        Question::Progress,
    ];
    for at in all {
        // At once, and after some answers, so that each place where it is asked has its turn.
        for (left, needs_number) in (0..10).flat_map(|left| [(left, false), (left, true)]) {
            let file = Panicking::new(at, left);
            let passes = Passes::new();
            let good = lines(numbered(10, |number| number % 2 == 0));
            let beside = open(&passes, &good, "x", starts_with_x());
            let told = Arc::new(AtomicUsize::new(0));
            let news: super::News = {
                let told = Arc::clone(&told);
                Arc::new(move || {
                    told.fetch_add(1, Ordering::SeqCst);
                })
            };
            let test = leaves_one_open(needs_number);
            let failing = passes.open(&dynamic(&file), "x", test, 0, 0, news);
            let mut threads = workers(&passes, 2);
            // Whoever asks for the count gets one, also when the container panics in it.
            wait_for("the failure", || {
                let _ = failing.count();
                failing.failure().is_some()
            });
            let failure = failing.failure().expect("it has failed");
            let what = format!("{at:?} after {left}");
            assert_eq!(
                failure.to_string(),
                "Something went wrong inside bigjson. Try again.",
                "{what}"
            );
            assert_eq!(failure.code(), ErrorCode::Internal, "{what}");
            wait_for("the news", || told.load(Ordering::SeqCst) > 0);
            let ended = failing
                .search(0, Direction::Forward, true)
                .next(1, &Cancel::new());
            assert_eq!(
                ended.expect_err("it has failed").code(),
                ErrorCode::Internal
            );
            // The threads live on, and so does the other pass.
            assert_eq!(wait_until_done(&beside).matched, 40, "{what}");
            another_pass_runs(&passes);
            assert!(
                passes.state().passes.values().all(|pass| pass.is_sound()),
                "{what}"
            );
            assert_eq!(threads.running(), 2, "{what}");
            passes.stop();
            threads.join();
            // Nobody is told twice, however often the container panics.
            let _ = failing.count();
            assert!(
                passes
                    .state()
                    .passes
                    .values()
                    .all(|pass| !pass.is_failure_new)
            );
        }
    }
}

/// The threads have nothing to do, and the container panics when somebody asks the pass.
#[test]
fn a_panic_in_a_container_is_told_to_all_who_hold_the_pass() {
    type Ask = fn(&Arc<Passes>, &Arc<Panicking>, &Filtered);
    let count: Ask = |_, _, filtered| {
        let _ = filtered.count();
    };
    let search: Ask = |_, _, filtered| {
        let mut search = filtered.search(0, Direction::Forward, true);
        let error = search.next(1, &Cancel::new()).expect_err("it has failed");
        assert_eq!(error.code(), ErrorCode::Internal);
    };
    // One that is there already when the container begins to panic.
    let search_on: Ask = |passes, file, filtered| {
        file.left.store(usize::MAX, Ordering::SeqCst);
        let mut search = filtered.search(0, Direction::Forward, true);
        search.next(1, &Cancel::new()).expect("it reads");
        settle(passes, 2);
        file.left.store(0, Ordering::SeqCst);
        let error = search.next(1, &Cancel::new()).expect_err("it fails");
        assert_eq!(error.code(), ErrorCode::Internal);
    };
    let tested: Ask = |_, _, filtered| {
        let chunk = lines(numbered(10, |_| true))
            .chunk(0)
            .expect("there is one");
        assert_eq!(filtered.tested(&chunk), None);
    };
    let grown: Ask = |passes, file, _| passes.grown(&dynamic(file));
    for (what, at, ask) in [
        ("count", Question::Progress, count),
        ("count", Question::Chunks, count),
        ("search", Question::Chunks, search),
        ("a search that was there", Question::Chunks, search_on),
        ("tested", Question::Chunk, tested),
        ("grown", Question::Chunk, grown),
    ] {
        let file = Panicking::new(at, usize::MAX);
        let passes = Passes::new();
        let _workers = workers(&passes, 2);
        let filtered = open(&passes, &file, "x", starts_with_x());
        wait_until_done(&filtered);
        let told = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&told);
        let news: super::News = Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        let _other = passes.open(&dynamic(&file), "x", starts_with_x(), 0, 0, news);
        settle(&passes, 2);
        told.store(0, Ordering::SeqCst);
        file.left.store(0, Ordering::SeqCst);
        ask(&passes, &file, &filtered);
        wait_for(what, || told.load(Ordering::SeqCst) > 0);
        let failure = filtered.failure().expect("it has failed");
        assert_eq!(failure.code(), ErrorCode::Internal, "{what}");
    }
}

/// A failure that a caller has met is an answer for whoever waits for one.
#[test]
fn a_panic_in_a_container_is_a_new_answer() {
    let passes = Passes::new();
    let file = Panicking::new(Question::Progress, 0);
    let filtered = open(&passes, &file, "x", starts_with_x());
    let _ = filtered.count();
    let before = passes.state().version;
    let (_, news) = passes.state().next();
    assert!(!news.is_empty());
    assert_eq!(passes.state().version, before + 1);
    // And none any more.
    let (_, news) = passes.state().next();
    assert!(news.is_empty());
    assert_eq!(passes.state().version, before + 1);
}

/// A pass uses the memory of its long lines again, from chunk to chunk, and has none left
/// when it has nothing to do.
#[test]
fn the_memory_of_long_lines_is_used_again() {
    let mut line = vec![b'x'; usize::try_from(5 * MIB).expect("it is in memory")];
    line.push(b'\n');
    let file: Arc<dyn Container> =
        Arc::new(crate::jsonl::Lines::new(Arc::new(line.repeat(6)), 0, None));
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    for filter in 1..=2 {
        let test = starts_with_x();
        let filtered = passes.open(&file, &filter.to_string(), test, 0, 0, no_news());
        assert_eq!(wait_until_done(&filtered).matched, 6);
        // One for the part of a line, and one for the long line.
        assert_eq!(passes.long.made.load(Ordering::SeqCst), 2 * filter);
        settle(&passes, 1);
        assert_eq!(passes.long.awake(), 0);
        assert_eq!(passes.long.kept().concat(), [0; 0]);
    }
}

/// The chunk that a thread was about to take is gone, so it looks for another one at once.
#[test]
fn a_panic_in_a_container_leaves_the_others_their_chunks() {
    let passes = Passes::new();
    let good = lines(numbered(10, |_| true));
    let beside = open(&passes, &good, "x", starts_with_x());
    let file = Panicking::new(Question::Chunk, 1);
    let failing = open(&passes, &file, "x", starts_with_x());
    // Nobody but a search wants its chunks, so its turn is first, and nobody is told.
    let search = failing.search(0, Direction::Forward, true);
    drop(failing);
    let next = || passes.state().next();
    let (first, _) = next();
    let first = matches!(first, Next::Test(job) if Arc::ptr_eq(&job.container, &dynamic(&file)));
    assert!(first);
    let (panicked, news) = next();
    assert!(news.is_empty());
    assert!(matches!(panicked, Next::Nothing { asks_again: true }));
    let (other, _) = next();
    let Next::Test(job) = other else {
        panic!("the other pass has chunks");
    };
    assert!(Arc::ptr_eq(&job.container, &dynamic(&good)));
    drop((search, beside));
}

/// A search asks the container itself. The pass is not broken by that.
#[test]
fn a_panic_in_a_container_ends_one_search() {
    for at in [Question::Pick, Question::Chunk] {
        let file = Panicking::new(at, usize::MAX);
        let passes = Passes::new();
        let _workers = workers(&passes, 1);
        let filtered = open(&passes, &file, "x", starts_with_x());
        wait_until_done(&filtered);
        let mut search = filtered.search(0, Direction::Forward, true);
        file.left.store(0, Ordering::SeqCst);
        let error = search.next(3, &Cancel::new()).expect_err("it panics");
        assert_eq!(error.code(), ErrorCode::Internal, "{at:?}");
        assert!(filtered.failure().is_none());
        // It is where it was before.
        file.left.store(usize::MAX, Ordering::SeqCst);
        let found = search.next(3, &Cancel::new()).expect("it reads");
        assert_eq!(starts(&found.records), [0, 8, 16], "{at:?}");
    }
}

#[test]
fn opening_again_after_a_fault_starts_anew() {
    let passes = Passes::new();
    let is_broken = Arc::new(AtomicBool::new(true));
    let broken = Arc::clone(&is_broken);
    let source = Before(numbered(10, |_| true), move |offset| {
        if offset > 5 * CHUNK && broken.load(Ordering::SeqCst) {
            return Err(Error::Read(io::Error::other("the disk is gone")));
        }
        Ok(())
    });
    let file = lines_of(Arc::new(source));
    let _workers = workers(&passes, 1);
    let failed = open(&passes, &file, "x", starts_with_x());
    wait_for("the failure", || failed.failure().is_some());
    is_broken.store(false, Ordering::SeqCst);
    let again = open(&passes, &file, "x", starts_with_x());
    assert_eq!(wait_until_done(&again).matched, 80);
    assert!(failed.failure().is_some());
    drop(failed);
    assert_eq!(passes.state().passes.len(), 1);
}

#[test]
fn records_too_large_are_counted_apart() {
    let long = "y".repeat(usize::try_from(65 * MIB).expect("it is in memory"));
    let text = format!("{{\"a\":1}}\n{{\"a\":1,\"b\":\"{long}\"}}\n{{\"a\":2}}\n");
    let file = Arc::new(crate::jsonl::Lines::new(
        Arc::new(text.into_bytes()),
        0,
        None,
    ));
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    for (condition, too_large, matched, large) in [
        ("a = 1", 1, 1, 0),
        ("$bytes > 7", 0, 1, 1),
        ("$bytes < 8", 0, 2, 0),
        ("$bytes > 0", 0, 3, 1),
        ("not (a = 1)", 1, 1, 0),
    ] {
        let filtered = open(&passes, &file, condition, ByCondition::of(condition));
        let count = wait_until_done(&filtered);
        assert_eq!(
            (count.too_large, count.matched, count.large),
            (too_large, matched, large),
            "{condition}"
        );
        assert_eq!((count.checked, count.broken), (3, 0));
    }
}

#[test]
fn broken_matches_are_counted() {
    let text = "{\"a\":\"x\"}\nx\n\"x\"\n{\"x\":\nbroken\n[\"x\"]\n1\n";
    let file = lines(text);
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let condition = "$raw contains \"x\"";
    let count = wait_until_done(&open(&passes, &file, condition, ByCondition::of(condition)));
    assert_eq!((count.matched, count.broken, count.checked), (5, 2, 7));
    // The same when the test had to know.
    let condition = "$raw contains \"x\" and ($valid or not $valid)";
    let count = wait_until_done(&open(&passes, &file, condition, ByCondition::of(condition)));
    assert_eq!((count.matched, count.broken, count.checked), (5, 2, 7));
}

#[test]
fn news_comes_without_a_lock() {
    let passes = Passes::new();
    let file = lines(numbered(20, |number| number % 7 == 0));
    let filtered: Arc<OnceLock<Filtered>> = Arc::default();
    let asked = Arc::new(AtomicUsize::new(0));
    let news: super::News = {
        let (filtered, asked) = (Arc::clone(&filtered), Arc::clone(&asked));
        Arc::new(move || {
            let Some(filtered) = filtered.get() else {
                return;
            };
            assert!(filtered.count().matched <= 23);
            let mut search = filtered.search(0, Direction::Forward, true);
            search.next(3, &Cancel::new()).expect("it reads");
            asked.fetch_add(1, Ordering::SeqCst);
        })
    };
    let opened = passes.open(&dynamic(&file), "x", starts_with_x(), 0, 0, news);
    assert!(filtered.set(opened).is_ok());
    let _workers = workers(&passes, 3);
    wait_until_done(filtered.get().expect("it is open"));
    wait_for("the last news", || asked.load(Ordering::SeqCst) >= 20);
    passes.grown(&dynamic(&file));
    passes.forget(&dynamic(&file));
}

#[test]
fn stop_ends_the_threads() {
    let passes = Passes::new();
    let file = lines(numbered(2, |_| true));
    let (began, stopped) = (Arc::default(), Arc::default());
    let filtered = open(&passes, &file, "x", endless(&began, &stopped));
    let all = all_in_order(&filtered);
    let mut workers = workers(&passes, 3);
    wait_for("two threads", || began.load(Ordering::SeqCst) == 2);
    passes.stop();
    workers.join();
    assert_eq!(stopped.load(Ordering::SeqCst), 2);
    let ended = all.recv_timeout(PATIENCE).expect("it ends");
    assert_eq!(
        ended.expect_err("it was stopped").code(),
        ErrorCode::Cancelled
    );
    // For good.
    passes.work();
    assert!(filtered.failure().is_none());
}

#[test]
fn a_dropped_search_does_not_repeat_its_chunk() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(10, |_| true)), Gate::shut());
    let filtered = open(&passes, &file, "x", starts_with_x());
    filtered.stop_counting();
    let search = filtered.search(7 * CHUNK, Direction::Forward, true);
    let _workers = workers(&passes, 1);
    wait_for("its chunk", || file.walked() == [7]);
    drop(search);
    file.gate.let_through(usize::MAX);
    another_pass_runs(&passes);
    assert_eq!(filtered.count().checked, 8);
    let again = open(&passes, &file, "x", starts_with_x());
    wait_until_done(&again);
    assert_eq!(file.walked().iter().filter(|&&index| index == 7).count(), 1);
}

#[test]
fn an_export_goes_on_without_its_view() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(10, |n| n % 3 == 0)), Gate::shut());
    let filtered = open(&passes, &file, "x", starts_with_x());
    let all = all_in_order(&filtered);
    let _workers = workers(&passes, 2);
    file.gate.let_through(2);
    wait_for("some chunks", || file.walked().len() >= 3);
    drop(filtered);
    file.gate.let_through(usize::MAX);
    let found = all
        .recv_timeout(PATIENCE)
        .expect("it ends")
        .expect("it reads");
    let expected: Vec<u64> = (0..80).filter(|n| n % 3 == 0).map(|n| 8 * n).collect();
    assert_eq!(found, expected);
}

#[test]
fn an_export_can_be_stopped() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(10, |_| true)), Gate::open());
    let filtered = open(&passes, &file, "x", starts_with_x());
    let mut matches = filtered.in_order();
    let cancel = Cancel::new();
    let signal = cancel.clone();
    let before = file.asked.load(Ordering::SeqCst);
    // Nobody works, so it waits until it is stopped.
    let (send, ended) = mpsc::channel();
    thread::spawn(move || send.send(matches.next(&signal).map(|_| ())));
    // It has looked once. After that it asks the signal only while it waits.
    wait_for("the search", || file.asked.load(Ordering::SeqCst) > before);
    cancel.cancel();
    let ended = ended.recv_timeout(PATIENCE).expect("it ends");
    assert_eq!(ended.expect_err("it stops").code(), ErrorCode::Cancelled);
}

#[test]
fn threads_work_together_for_a_search() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(10, |_| false)), Gate::shut());
    let filtered = open(&passes, &file, "x", starts_with_x());
    filtered.stop_counting();
    let _search = filtered.search(6 * CHUNK, Direction::Backward, true);
    let _workers = workers(&passes, 3);
    wait_for("three chunks", || file.gate.waiting() == 3);
    let mut walked = file.walked();
    walked.sort_unstable();
    assert_eq!(walked, [4, 5, 6]);
    file.gate.let_through(usize::MAX);
}

#[test]
fn only_the_time_of_work_counts() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(2, |_| true)), Gate::shut());
    let filtered = open(&passes, &file, "x", starts_with_x());
    assert_eq!(filtered.count().elapsed, Duration::ZERO);
    let _workers = workers(&passes, 1);
    wait_for("the first chunk", || file.gate.waiting() == 1);
    let first = filtered.count().elapsed;
    wait_for("time to pass", || filtered.count().elapsed > first);
    file.gate.let_through(usize::MAX);
    let elapsed = wait_until_done(&filtered).elapsed;
    assert!(elapsed > first);
    another_pass_runs(&passes);
    assert_eq!(filtered.count().elapsed, elapsed);
}

#[test]
fn a_place_in_a_chunk_divides_what_was_checked() {
    let passes = Passes::new();
    let file = lines(numbered(4, |_| false));
    let filtered = open(&passes, &file, "x", starts_with_x());
    let place = 8 * 19;
    let mut searches = [
        (Direction::Forward, true, 13),
        (Direction::Forward, false, 12),
        (Direction::Backward, true, 20),
        (Direction::Backward, false, 19),
    ]
    .map(|(direction, inclusive, checked)| (filtered.search(place, direction, inclusive), checked));
    let _workers = workers(&passes, 2);
    wait_until_done(&filtered);
    for (search, checked) in &mut searches {
        let found = search.next(1, &Cancel::new()).expect("it reads");
        assert_eq!((found.records.len(), found.end), (0, End::End));
        assert_eq!(search.checked(), *checked);
    }
    // One that begins now finds everything tested.
    let mut late = filtered.search(place, Direction::Forward, true);
    late.next(1, &Cancel::new()).expect("it reads");
    assert_eq!(late.checked(), 0);
}

#[test]
fn a_document_waits_for_its_index() {
    let items: Vec<String> = (0..2_000)
        .map(|number| format!("{}", number % 10))
        .collect();
    let text = format!("[{}]", items.join(", "));
    let sizes = Sizes {
        chunk_bytes: 500,
        read_bytes: 100,
    };
    let root = Containers::with_sizes(sizes).document(Arc::new(text.into_bytes()), 0);
    let root = root.expect("it opens");
    let passes = Passes::new();
    let told = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&told);
    let news: super::News = Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    let test = ByCondition::of(". == 3");
    let filtered = passes.open(&root, "3", test, 0, 0, news);
    let _workers = workers(&passes, 2);
    another_pass_runs(&passes);
    let count = filtered.count();
    assert_eq!((count.checked, count.done, count.total), (0, false, None));
    let mut search = filtered.search(0, Direction::Forward, true);
    let found = search.next(1, &Cancel::new()).expect("it reads");
    assert_eq!((found.records.len(), found.end), (0, End::Pending));
    assert_eq!(told.load(Ordering::SeqCst), 0);
    root.index(&Cancel::new()).expect("it reads");
    let count = wait_until_done(&filtered);
    assert_eq!(
        (count.matched, count.checked, count.total),
        (200, 2_000, Some(2_000))
    );
    drop(search);
    let last = filtered.search(u64::MAX, Direction::Backward, true);
    let found = last_of(last);
    assert_eq!(found, Some(RecordNumber::Exact(1_994)));
}

/// The number of the next match, which must be tested already.
fn last_of(mut search: super::Search) -> Option<RecordNumber> {
    let found = search.next(1, &Cancel::new()).expect("it reads");
    found.records.first().map(|record| record.number)
}

#[test]
fn the_end_of_an_index_is_news() {
    // No chunk and no record: only the end of the index tells that it is done.
    let root = Containers::new().document(Arc::new(b"[]".to_vec()), 0);
    let root = root.expect("it opens");
    let passes = Passes::new();
    let (send, news) = mpsc::channel();
    let send = Mutex::new(send);
    let tell: super::News = Arc::new(move || {
        let _ = lock(&send).send(());
    });
    let filtered = passes.open(&root, "x", starts_with_x(), 0, 0, tell);
    let _workers = workers(&passes, 1);
    assert!(!filtered.count().done);
    root.index(&Cancel::new()).expect("it reads");
    // Also when somebody has asked before the thread noticed it.
    assert!(filtered.count().done);
    news.recv_timeout(PATIENCE).expect("it is told");
    assert_eq!(
        search(&filtered, 0, Direction::Forward, 1),
        (vec![], End::End)
    );
}

#[test]
fn an_empty_file_is_done() {
    let passes = Passes::new();
    let file = lines("");
    let filtered = open(&passes, &file, "x", starts_with_x());
    let count = filtered.count();
    assert_eq!((count.checked, count.total, count.done), (0, Some(0), true));
    assert!((count.share - 1.0).abs() < 1e-9);
    assert_eq!(count.density, vec![0; DENSITY_PARTS]);
    for direction in [Direction::Forward, Direction::Backward] {
        assert_eq!(search(&filtered, 0, direction, 5), (vec![], End::End));
    }
    let _workers = workers(&passes, 1);
    grow(&file, "x\n");
    passes.grown(&dynamic(&file));
    assert_eq!(wait_until_done(&filtered).matched, 1);
}

#[test]
fn numbers_of_matches_become_exact() {
    let passes = Passes::new();
    let file = lines(numbered(10, |number| number == 77));
    let filtered = open(&passes, &file, "x", starts_with_x());
    filtered.stop_counting();
    let _workers = workers(&passes, 1);
    let find = || {
        let mut search = filtered.search(77 * 8, Direction::Forward, true);
        let mut number = None;
        wait_for("the match", || {
            let found = search.next(1, &Cancel::new()).expect("it reads");
            number = found.records.first().map(|record| record.number);
            number.is_some()
        });
        number.expect("it was found")
    };
    assert!(matches!(find(), RecordNumber::Estimate(_)));
    file.index(&Cancel::new()).expect("it reads");
    assert_eq!(find(), RecordNumber::Exact(78));
}

#[test]
fn density_is_of_the_bytes() {
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let file = lines(numbered(1_000, |number| number >= 4_000));
    let count = wait_until_done(&open(&passes, &file, "x", starts_with_x()));
    assert_eq!(count.density.len(), DENSITY_PARTS);
    assert_eq!(count.density[..512], [0; 512]);
    assert!(
        count.density[512..]
            .iter()
            .all(|&part| (7..=8).contains(&part))
    );
    assert_eq!(count.density.iter().sum::<u64>(), 4_000);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn density_keeps_its_sum(
        lengths in prop::collection::vec((0..150_usize, any::<bool>()), 0..300),
        cuts in prop::collection::vec(any::<prop::sample::Index>(), 0..5),
        returns in any::<bool>(),
    ) {
        let mut text = Vec::new();
        for (length, is_match) in lengths {
            text.push(if is_match { b'x' } else { b'a' });
            text.extend(vec![b'-'; length]);
            text.push(b'\n');
        }
        if !returns {
            text.pop();
        }
        let mut cuts: Vec<usize> = cuts.iter().map(|cut| cut.index(text.len() + 1)).collect();
        cuts.sort_unstable();
        cuts.push(text.len());
        let passes = Passes::new();
        let _workers = workers(&passes, 2);
        let file = lines(&text[..cuts[0]]);
        let filtered = open(&passes, &file, "x", starts_with_x());
        for cut in cuts {
            grow(&file, &text[..cut]);
            passes.grown(&dynamic(&file));
            // Also while it runs.
            let count = filtered.count();
            prop_assert_eq!(count.density.iter().sum::<u64>(), count.matched);
            prop_assert!(passes.state().passes.values().all(super::state::Pass::is_sound));
            let count = wait_until_done(&filtered);
            prop_assert!(passes.state().passes.values().all(super::state::Pass::is_sound));
            prop_assert_eq!(count.density.iter().sum::<u64>(), count.matched);
            prop_assert_eq!(same_but_time(fresh(&text[..cut]), &count), count);
        }
    }
}

#[test]
fn many_matches_take_little_memory() {
    // Every second record of a file with more cells than are kept.
    let passes = Passes::new();
    let _workers = workers(&passes, 4);
    let bytes = "x\na\n".repeat(200_000);
    let file = Arc::new(crate::jsonl::Lines::with_chunks(
        Arc::new(bytes.into_bytes()),
        0,
        4_096,
        4_096,
    ));
    let filtered = open(&passes, &file, "x", starts_with_x());
    let count = wait_until_done(&filtered);
    assert_eq!((count.matched, count.checked), (200_000, 400_000));
    assert!(
        count
            .density
            .iter()
            .all(|&part| (150..=250).contains(&part))
    );
    // A bit for each record, the density, and a head for each of 196 chunks.
    let limit = 400_000 / 8 + 16 * super::density::SPOTS_MAX as u64 + 196 * 200;
    let bytes = passes.kept_bytes();
    assert!(bytes <= limit, "{bytes} bytes, above {limit}");
}

#[test]
fn an_unknown_result_is_no_match() {
    let passes = Passes::new();
    let file = lines(numbered(2, |_| true));
    let test = Asks::new(|_, _| verdict(Truth::Unknown));
    let _workers = workers(&passes, 1);
    let count = wait_until_done(&open(&passes, &file, "x", test));
    assert_eq!((count.matched, count.checked, count.too_large), (0, 16, 0));
}

/// Something of the caller that asks the passes when it is dropped, as an object
/// of the program may do on its way out.
struct AsksAtItsEnd(Arc<Passes>);

impl Drop for AsksAtItsEnd {
    fn drop(&mut self) {
        self.0.kept_bytes();
    }
}

/// Runs all of a test on a thread of its own, so that a deadlock fails it. The
/// clean-up after a failure would wait for the same lock.
#[track_caller]
fn without_a_deadlock(action: impl FnOnce() + Send + 'static) {
    let (send, ended) = mpsc::channel();
    thread::spawn(move || {
        action();
        let _ = send.send(());
    });
    let ended = ended.recv_timeout(PATIENCE);
    assert!(ended.is_ok(), "it waits for a lock, or it panicked");
}

/// Hands out a `News` that owns what is put into the second value.
fn owning_news<T: Send + Sync + 'static>() -> (super::News, Arc<OnceLock<T>>) {
    let owned: Arc<OnceLock<T>> = Arc::default();
    let own = Arc::clone(&owned);
    let news = Arc::new(move || {
        let _ = own.get();
    });
    (news, owned)
}

#[test]
fn news_can_own_a_search_of_its_pass() {
    without_a_deadlock(|| {
        let passes = Passes::new();
        let file = lines(numbered(1, |_| true));
        let (news, owned) = owning_news();
        let filtered = passes.open(&dynamic(&file), "x", starts_with_x(), 0, 0, news);
        let search = Mutex::new(filtered.search(0, Direction::Forward, true));
        assert!(owned.set(search).is_ok());
        drop(owned);
        drop(filtered);
        assert!(passes.state().passes.is_empty());
    });
}

#[test]
fn news_can_own_another_hold() {
    without_a_deadlock(|| {
        let passes = Passes::new();
        let file = lines(numbered(1, |_| true));
        let (news, owned) = owning_news();
        let filtered = passes.open(&dynamic(&file), "x", starts_with_x(), 0, 0, news);
        let other = open(&passes, &file, "other", starts_with_x());
        assert!(owned.set(other).is_ok());
        drop(owned);
        drop(filtered);
        assert!(passes.state().passes.is_empty());
    });
}

/// A test that asks the passes whenever it is asked itself.
struct AsksBack(AsksAtItsEnd);

impl RecordTest for AsksBack {
    fn test(&self, _: &super::Candidate<'_>, _: &Cancel) -> Result<Verdict, Error> {
        self.0.0.kept_bytes();
        verdict(true)
    }

    fn needs_number(&self) -> bool {
        self.0.0.kept_bytes();
        false
    }
}

#[test]
fn a_test_can_ask_the_passes() {
    without_a_deadlock(|| {
        let passes = Passes::new();
        let file = lines(numbered(2, |_| true));
        let _workers = workers(&passes, 1);
        let test = || Arc::new(AsksBack(AsksAtItsEnd(Arc::clone(&passes))));
        let first = open(&passes, &file, "x", test());
        // This one is not needed.
        let second = open(&passes, &file, "x", test());
        assert_eq!(wait_until_done(&second).matched, 16);
        drop((first, second));
        passes.forget(&dynamic(&file));
        assert!(passes.state().passes.is_empty());
    });
}

#[test]
fn a_thread_can_be_the_last_to_hold_news() {
    without_a_deadlock(|| {
        let passes = Passes::new();
        let file = lines(numbered(1, |_| true));
        let own = AsksAtItsEnd(Arc::clone(&passes));
        let (called, is_called) = mpsc::channel();
        let called = Mutex::new(called);
        let is_dropped = Arc::new(AtomicBool::new(false));
        let go_on = Arc::clone(&is_dropped);
        // The first news are about the end of the index. Those about the chunk come
        // when it was tested.
        let tested = Arc::new(AtomicBool::new(false));
        let was_tested = Arc::clone(&tested);
        let test = Asks::new(move |_, _| {
            tested.store(true, Ordering::SeqCst);
            verdict(true)
        });
        let news: super::News = Arc::new(move || {
            let _ = &own;
            if was_tested.load(Ordering::SeqCst) {
                let _ = lock(&called).send(());
                wait_for("the hold to be dropped", || go_on.load(Ordering::SeqCst));
            }
        });
        let filtered = passes.open(&dynamic(&file), "x", test, 0, 0, news);
        let _workers = workers(&passes, 1);
        is_called.recv_timeout(PATIENCE).expect("it is told");
        drop(filtered);
        is_dropped.store(true, Ordering::SeqCst);
        another_pass_runs(&passes);
    });
}

/// The same when only the end of an index is told, and nothing is to be tested.
#[test]
fn a_thread_can_be_the_last_to_hold_news_of_an_index() {
    without_a_deadlock(|| {
        let passes = Passes::new();
        let root = Containers::new().document(Arc::new(b"[]".to_vec()), 0);
        let root = root.expect("it opens");
        let own = AsksAtItsEnd(Arc::clone(&passes));
        let (called, is_called) = mpsc::channel();
        let called = Mutex::new(called);
        let is_dropped = Arc::new(AtomicBool::new(false));
        let go_on = Arc::clone(&is_dropped);
        let news: super::News = Arc::new(move || {
            let _ = &own;
            let _ = lock(&called).send(());
            wait_for("the hold to be dropped", || go_on.load(Ordering::SeqCst));
        });
        let filtered = passes.open(&root, "x", starts_with_x(), 0, 0, news);
        let _workers = workers(&passes, 1);
        root.index(&Cancel::new()).expect("it reads");
        is_called.recv_timeout(PATIENCE).expect("it is told");
        drop(filtered);
        is_dropped.store(true, Ordering::SeqCst);
        another_pass_runs(&passes);
    });
}

/// The reason of a failed read, which asks the passes when it is shown or dropped.
#[derive(Clone)]
struct AsksAsAReason(Arc<AsksAtItsEnd>);

impl std::fmt::Debug for AsksAsAReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}

impl std::fmt::Display for AsksAsAReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.0.kept_bytes();
        f.write_str("the disk is gone")
    }
}

impl std::error::Error for AsksAsAReason {}

#[test]
fn the_reason_of_an_error_can_ask_the_passes() {
    without_a_deadlock(|| {
        let passes = Passes::new();
        let weak = Arc::downgrade(&passes);
        // Both threads fail, so that the second reason is not needed.
        let reading = Arc::new(AtomicUsize::new(0));
        let source = Before(numbered(2, |_| true), move |_| {
            reading.fetch_add(1, Ordering::SeqCst);
            wait_for("both threads", || reading.load(Ordering::SeqCst) >= 2);
            let passes = weak.upgrade().expect("they are there");
            let reason = AsksAsAReason(Arc::new(AsksAtItsEnd(passes)));
            Err(Error::Read(io::Error::other(reason)))
        });
        let file = lines_of(Arc::new(source));
        let filtered = open(&passes, &file, "x", starts_with_x());
        let _workers = workers(&passes, 2);
        wait_for("the failure", || filtered.failure().is_some());
        let failure = filtered.failure().expect("it has failed");
        assert_eq!(
            failure.to_string(),
            "The file cannot be read: the disk is gone"
        );
    });
}

#[test]
fn an_older_change_pushes_out_no_useful_result() {
    let passes = Passes::new();
    let file = lines(numbered(2, |_| true));
    let _workers = workers(&passes, 1);
    let at = |name: &str, rev| {
        let filtered = passes.open(&dynamic(&file), name, starts_with_x(), rev, 0, no_news());
        wait_until_done(&filtered);
        filtered
    };
    let old = [at("p", 0), at("q", 0)];
    drop(at("n", 1));
    let current = at("m", 1);
    drop(old);
    let (test, calls) = counted!();
    let again = passes.open(&dynamic(&file), "n", test, 1, 0, no_news());
    assert!(again.count().done);
    assert_eq!((calls.calls(), passes.state().passes.len()), (0, 2));
    drop(current);
}

/// The threads have gone to sleep, because the search had enough.
#[test]
fn a_search_that_wants_more_wakes_the_threads() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(3, |n| n % 8 == 0)), Gate::open());
    let filtered = open(&passes, &file, "x", starts_with_x());
    filtered.stop_counting();
    let mut search = filtered.search(0, Direction::Forward, true);
    let _workers = workers(&passes, 1);
    wait_for("the first chunk", || filtered.count().checked == 8);
    // With the lock held, a thread is either asleep or has yet to look.
    wait_for("the thread to sleep", || passes.state().sleeping == 1);
    let found = search.next(5, &Cancel::new()).expect("it reads");
    assert_eq!((starts(&found.records), found.end), (vec![0], End::Pending));
    wait_for("the other chunks", || filtered.count().done);
    let found = search.next(5, &Cancel::new()).expect("it reads");
    assert_eq!(
        (starts(&found.records), found.end),
        (vec![64, 128], End::End)
    );
}

/// Whoever begins a search can wait for the news before the first question.
#[test]
fn a_new_search_wakes_the_threads() {
    let passes = Passes::new();
    let file = Spy::new("file", lines(numbered(3, |_| true)), Gate::open());
    let filtered = open(&passes, &file, "x", starts_with_x());
    filtered.stop_counting();
    let _workers = workers(&passes, 1);
    wait_for("the thread to sleep", || passes.state().sleeping == 1);
    let _search = filtered.search(CHUNK, Direction::Forward, true);
    wait_for("its chunk", || filtered.count().checked == 8);
    assert_eq!(file.walked(), [1]);
}

/// A stream of searches takes no more than every second chunk from an export.
#[test]
fn an_export_goes_on_while_searches_keep_coming() {
    let passes = Passes::new();
    let export = Spy::new("export", lines(numbered(400, |_| false)), Gate::shut());
    let beside = |text| {
        Arc::new(Spy {
            before: Box::new(|| ()),
            name: "search",
            walks: Arc::clone(&export.walks),
            gate: Gate::open(),
            asked: AtomicUsize::new(0),
            inner: lines(text),
        })
    };
    let filtered = open(&passes, &export, "x", starts_with_x());
    filtered.stop_counting();
    let _all = filtered.in_order();
    let _workers = workers(&passes, 1);
    // It has had many chunks already.
    export.gate.let_through(99);
    wait_for("many chunks", || export.walked().len() == 100);

    // Long ones, and short ones that end with their first chunk.
    let (long, short) = (
        beside(numbered(20, |_| false)),
        beside(numbered(60, |_| true)),
    );
    let found = open(&passes, &short, "x", starts_with_x());
    found.stop_counting();
    let none = open(&passes, &long, "x", starts_with_x());
    none.stop_counting();
    let first = none.search(0, Direction::Forward, true);
    export.gate.let_through(usize::MAX);
    wait_for("the long search", || long.inner.progress().done);
    drop(first);
    for chunk in 0..60 {
        let from = chunk * CHUNK;
        assert_eq!(
            search(&found, from, Direction::Forward, 1),
            (vec![from], End::More)
        );
    }
    let walks = lock(&export.walks);
    let last = walks.iter().rposition(|(name, _)| *name == "search");
    let (mut exported, mut searched) = (0, 0);
    for (name, _) in &walks[100..last.expect("there are some")] {
        if *name == "search" {
            searched += 1;
        } else {
            exported += 1;
        }
        assert!(
            searched <= exported + 1,
            "{searched} for searches, {exported} for the export"
        );
    }
    assert_eq!(searched, 79);
}

/// A search that had enough for a long time does not make up for it.
#[test]
fn a_search_that_goes_on_makes_up_for_nothing() {
    let passes = Passes::new();
    let one = Spy::new("one", lines(numbered(40, |n| n == 0)), Gate::open());
    let other = Arc::new(Spy {
        before: Box::new(|| ()),
        name: "other",
        walks: Arc::clone(&one.walks),
        gate: Gate::shut(),
        asked: AtomicUsize::new(0),
        inner: lines(numbered(40, |_| false)),
    });
    let first = open(&passes, &one, "x", starts_with_x());
    first.stop_counting();
    let mut early = first.search(0, Direction::Forward, true);
    let _workers = workers(&passes, 1);
    wait_for("its first chunk", || one.walked() == [0]);
    let second = open(&passes, &other, "x", starts_with_x());
    second.stop_counting();
    let _long = second.search(0, Direction::Forward, true);
    other.gate.let_through(19);
    wait_for("many chunks", || other.walked().len() == 20);
    let found = early.next(5, &Cancel::new()).expect("it reads");
    assert_eq!((starts(&found.records), found.end), (vec![0], End::Pending));
    other.gate.let_through(usize::MAX);
    wait_for("both", || lock(&one.walks).len() == 80);
    let walks = lock(&one.walks);
    let names: String = walks[21..].iter().map(|(name, _)| &name[2..3]).collect();
    // `e` is the early one. It is also the older one, so it begins.
    assert_eq!(names, "eh".repeat(20) + &"e".repeat(19));
}

/// The signal does not depend on the test: it is asked before each record.
#[test]
fn a_test_that_ignores_the_signal_is_stopped() {
    let passes = Passes::new();
    // All of them are in one read.
    let text = "x\n".repeat(2_000);
    let file = Arc::new(crate::jsonl::Lines::with_chunks(
        Arc::new(text.into_bytes()),
        0,
        4_096,
        4_096,
    ));
    let began = Arc::new(AtomicBool::new(false));
    let own = Arc::clone(&began);
    let test = Asks::new(move |_, cancel| {
        own.store(true, Ordering::SeqCst);
        wait_for("the signal", || cancel.is_cancelled());
        verdict(true)
    });
    let filtered = open(
        &passes,
        &file,
        "x",
        Arc::clone(&test) as Arc<dyn RecordTest>,
    );
    let _workers = workers(&passes, 1);
    wait_for("the first record", || began.load(Ordering::SeqCst));
    drop(filtered);
    another_pass_runs(&passes);
    assert_eq!(test.calls(), 1);
}

#[test]
fn a_closed_container_does_not_count() {
    let passes = Passes::new();
    let file = lines(numbered(3, |_| true));
    {
        let _workers = workers(&passes, 1);
        wait_until_done(&open(&passes, &file, "a", starts_with_x()));
    }
    assert!(passes.kept_bytes() > 0);
    drop(file);
    // Nothing else happens in between.
    assert_eq!(passes.kept_bytes(), 0);
    assert!(passes.state().passes.is_empty());
}

fn asks_back(passes: &Arc<Passes>) -> Arc<dyn RecordTest> {
    Arc::new(AsksBack(AsksAtItsEnd(Arc::clone(passes))))
}

/// A kept result whose test asks the passes when it goes, and the file that keeps
/// it: without the file it is of no use.
fn kept_until_closed(passes: &Arc<Passes>) -> Arc<crate::jsonl::Lines> {
    let file = lines(numbered(1, |_| true));
    wait_until_done(&open(passes, &file, "kept", asks_back(passes)));
    wait_for("the threads to let go", || Arc::strong_count(&file) == 1);
    file
}

#[test]
fn a_hold_that_goes_drops_a_pass_without_a_lock() {
    without_a_deadlock(|| {
        let passes = Passes::new();
        let file = lines(numbered(1, |_| true));
        // Nothing was tested, so nothing is kept.
        drop(open(&passes, &file, "x", asks_back(&passes)));
        assert!(passes.state().passes.is_empty());
    });
}

#[test]
fn a_pass_that_begins_drops_another_without_a_lock() {
    without_a_deadlock(|| {
        let passes = Passes::new();
        let _workers = workers(&passes, 1);
        drop(kept_until_closed(&passes));
        let file = Spy::new("file", lines(numbered(1, |_| true)), Gate::shut());
        let _filtered = open(&passes, &file, "x", starts_with_x());
        assert_eq!(passes.state().passes.len(), 1);
        file.gate.let_through(1);
    });
}

#[test]
fn a_thread_drops_a_pass_without_a_lock() {
    without_a_deadlock(|| {
        let passes = Passes::new();
        let _workers = workers(&passes, 1);
        let kept = kept_until_closed(&passes);
        let file = Spy::new("file", lines(numbered(1, |_| true)), Gate::shut());
        let filtered = open(&passes, &file, "x", starts_with_x());
        wait_for("the chunk", || file.gate.waiting() == 1);
        drop(kept);
        assert_eq!(passes.state().passes.len(), 2);
        file.gate.let_through(1);
        wait_until_done(&filtered);
        assert_eq!(passes.state().passes.len(), 1);
    });
}

#[test]
fn asking_for_the_size_drops_a_pass_without_a_lock() {
    without_a_deadlock(|| {
        let passes = Passes::new();
        let _workers = workers(&passes, 1);
        drop(kept_until_closed(&passes));
        assert_eq!(passes.state().passes.len(), 1);
        assert_eq!(passes.kept_bytes(), 0);
    });
}

/// The reason of a failed read, which panics when it is shown, or when it goes.
#[derive(Debug)]
struct Panics {
    when_shown: bool,
}

impl std::fmt::Display for Panics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        assert!(!self.when_shown, "a fault that a test makes");
        f.write_str("the disk is gone")
    }
}

impl Drop for Panics {
    fn drop(&mut self) {
        // A second panic at once would end the process.
        assert!(self.when_shown, "a fault that a test makes");
    }
}

impl std::error::Error for Panics {}

#[test]
fn a_reason_that_panics_ends_only_its_pass() {
    for when_shown in [true, false] {
        let source = Before(numbered(3, |_| true), move |_| {
            Err(Error::Read(io::Error::other(Panics { when_shown })))
        });
        let failure = fails_alone(&lines_of(Arc::new(source)), starts_with_x());
        assert_eq!(failure.code(), ErrorCode::Internal);
    }
}

/// Something of the caller that panics when it goes.
struct PanicsAtItsEnd;

impl Drop for PanicsAtItsEnd {
    fn drop(&mut self) {
        assert!(thread::panicking(), "a fault that a test makes");
    }
}

/// Neither news, nor a test, nor what a panic carries can end a thread.
#[test]
fn what_panics_at_its_end_ends_no_thread() {
    let passes = Passes::new();
    let _workers = workers(&passes, 1);

    let (called, is_called) = mpsc::channel();
    let called = Mutex::new(called);
    let is_dropped = Arc::new(AtomicBool::new(false));
    let go_on = Arc::clone(&is_dropped);
    let own = PanicsAtItsEnd;
    let news: super::News = Arc::new(move || {
        let _ = &own;
        let _ = lock(&called).send(());
        wait_for("the hold to be dropped", || go_on.load(Ordering::SeqCst));
    });
    let file = lines(numbered(1, |_| true));
    let filtered = passes.open(&dynamic(&file), "x", starts_with_x(), 0, 0, news);
    is_called.recv_timeout(PATIENCE).expect("it is told");
    drop(filtered);
    is_dropped.store(true, Ordering::SeqCst);
    another_pass_runs(&passes);

    // The thread is the last to hold this test.
    let began = Arc::new(AtomicBool::new(false));
    let is_dropped = Arc::new(AtomicBool::new(false));
    let go_on = Arc::clone(&is_dropped);
    let (reached, own) = (Arc::clone(&began), PanicsAtItsEnd);
    let test = Asks::new(move |_, cancel| {
        let _ = &own;
        reached.store(true, Ordering::SeqCst);
        wait_for("the signal", || cancel.is_cancelled());
        wait_for("the hold to be dropped", || go_on.load(Ordering::SeqCst));
        Err(Error::Cancelled)
    });
    let filtered = open(&passes, &file, "y", test);
    wait_for("the first record", || began.load(Ordering::SeqCst));
    drop(filtered);
    is_dropped.store(true, Ordering::SeqCst);
    another_pass_runs(&passes);

    let test = Asks::new(|_, _| std::panic::panic_any(PanicsAtItsEnd));
    let filtered = open(&passes, &file, "z", test);
    wait_for("the failure", || filtered.failure().is_some());
    another_pass_runs(&passes);
}

/// Two files of 100 chunks that share a list of walks. The first one has a match
/// in its chunk 49.
fn two_files() -> (Arc<Spy<crate::jsonl::Lines>>, Arc<Spy<crate::jsonl::Lines>>) {
    let one = Spy::new("one", lines(numbered(100, |n| n == 392)), Gate::open());
    let other = Arc::new(Spy {
        before: Box::new(|| ()),
        name: "other",
        walks: Arc::clone(&one.walks),
        gate: Gate::shut(),
        asked: AtomicUsize::new(0),
        inner: lines(numbered(100, |_| false)),
    });
    (one, other)
}

/// After 50 chunks of the first file (`e`), the other one (`h`) has begun. From
/// there on they take turns, until the first one has had 50 more.
#[track_caller]
fn they_take_turns(walks: &Mutex<Vec<(&'static str, u64)>>) {
    wait_for("both", || lock(walks).len() == 200);
    let names: String = lock(walks)[50..]
        .iter()
        .map(|(name, _)| &name[2..3])
        .collect();
    assert_eq!(names, "h".to_owned() + &"eh".repeat(50) + &"h".repeat(49));
}

#[test]
fn an_export_that_begins_in_a_pause_gets_no_start() {
    let passes = Passes::new();
    let (one, other) = two_files();
    let first = open(&passes, &one, "x", starts_with_x());
    first.stop_counting();
    let mut early = first.search(0, Direction::Forward, true);
    let _workers = workers(&passes, 1);
    // It has what it wants, so nobody waits when the export begins.
    wait_for("the match", || {
        one.walked().len() == 50 && passes.state().sleeping == 1
    });
    let second = open(&passes, &other, "x", starts_with_x());
    second.stop_counting();
    let _all = second.in_order();
    wait_for("the export", || other.gate.waiting() == 1);
    let found = early.next(5, &Cancel::new()).expect("it reads");
    assert_eq!(
        (starts(&found.records), found.end),
        (vec![392 * 8], End::Pending)
    );
    other.gate.let_through(usize::MAX);
    they_take_turns(&one.walks);
}

#[test]
fn a_search_that_begins_while_an_export_waits_gets_no_start() {
    let passes = Passes::new();
    let (whole, other) = two_files();
    let text = numbered(100, |_| false);
    let one = Arc::new(Spy {
        before: Box::new(|| ()),
        name: "one",
        walks: Arc::clone(&whole.walks),
        gate: Gate::open(),
        asked: AtomicUsize::new(0),
        inner: lines(&text[..text.len() / 2]),
    });
    let first = open(&passes, &one, "x", starts_with_x());
    first.stop_counting();
    let _all = first.in_order();
    let _workers = workers(&passes, 1);
    wait_for("the end of the file", || {
        one.walked().len() == 50 && passes.state().sleeping == 1
    });
    let second = open(&passes, &other, "x", starts_with_x());
    second.stop_counting();
    let _long = second.search(0, Direction::Forward, true);
    wait_for("the search", || other.gate.waiting() == 1);
    grow(&one.inner, text);
    passes.grown(&dynamic(&one));
    other.gate.let_through(usize::MAX);
    they_take_turns(&one.walks);
}

/// As `an_export_goes_on_while_searches_keep_coming`, and the next search is there
/// each time before the thread looks for its next chunk.
#[test]
fn a_new_search_that_is_always_there_leaves_an_export_its_share() {
    let passes = Passes::new();
    let (export, searched) = two_files();
    let filtered = open(&passes, &export, "none", starts_with(b'z'));
    filtered.stop_counting();
    let _all = filtered.in_order();
    export.gate.shut_again();
    // Every record matches, so each search has enough after one chunk.
    let found = open(&passes, &searched, "all", starts_with(b'a'));
    found.stop_counting();
    let mut searches = Vec::new();
    let _workers = workers(&passes, 1);
    let mut names = String::new();
    for step in 1..=61 {
        wait_for("the next chunk", || {
            lock(&export.walks).len() == step
                && export.gate.waiting() + searched.gate.waiting() == 1
        });
        let name = lock(&export.walks)[step - 1].0;
        names += &name[2..3];
        // The last one has its chunk now, so another one comes.
        if name == "other" || searches.is_empty() {
            let from = searches.len() as u64 * CHUNK;
            searches.push(found.search(from, Direction::Forward, true));
        }
        let gate = if name == "other" {
            &searched.gate
        } else {
            &export.gate
        };
        gate.let_through(1);
    }
    assert_eq!(names, "e".to_owned() + &"eh".repeat(30));
    export.gate.let_through(usize::MAX);
    searched.gate.let_through(usize::MAX);
}

/// Everything that a pass says when it is done, but the time and the part that was
/// answered as a whole.
fn results(filtered: &Filtered) -> (Count, Vec<Vec<u64>>) {
    let count = Count {
        elapsed: Duration::ZERO,
        from_index: 0.0,
        ..wait_until_done(filtered)
    };
    let mut found = Vec::new();
    let all = all_in_order(filtered).recv_timeout(PATIENCE);
    found.push(all.expect("it ends").expect("it reads"));
    let end = filtered.container.extent().span.end;
    for from in [0, end / 3, end / 2, end] {
        for direction in [Direction::Forward, Direction::Backward] {
            found.push(search(filtered, from, direction, 5).0);
        }
    }
    (count, found)
}

/// Answers the chunks that `picks` names, and leaves the records open that `is_open`
/// names by chunk and position.
fn whole(
    test: Arc<dyn RecordTest>,
    picks: impl Fn(u64) -> bool + Send + Sync + 'static,
    is_open: impl Fn(u64, u32) -> bool + Send + Sync + 'static,
) -> Arc<dyn RecordTest> {
    let asks = Arc::clone(&test);
    ByChunk::new(test, move |container, chunk, how| {
        if !picks(chunk.index) {
            return Ok(None);
        }
        let is_open = |position| is_open(chunk.index, position);
        answer(container, chunk, how, &*asks, &is_open).map(Some)
    })
}

#[test]
fn a_whole_chunk_counts_like_its_records() {
    let line = |number: u64| match number % 11 {
        0 => format!("{{\"a\":{number}}}\n"),
        1 => "x broken\n".to_owned(),
        2 => format!("{{\"a\":[{number},\"x\"]}}\r\n"),
        3 => "\n".to_owned(),
        _ => format!("{{\"b\":{number}}}\n"),
    };
    let text: String = (0..2_000).map(line).collect();
    let file = lines(text.clone());
    let list: Vec<String> = (0..3_000).map(|number| format!("{}", number % 7)).collect();
    let list = format!("[{}]", list.join(" , "));
    let sizes = Sizes {
        chunk_bytes: 500,
        read_bytes: 100,
    };
    let root = Containers::with_sizes(sizes).document(Arc::new(list.into_bytes()), 0);
    let root = root.expect("it opens");
    root.index(&Cancel::new()).expect("it reads");

    let passes = Passes::new();
    let _workers = workers(&passes, 3);
    let files = [dynamic(&file), root];
    file.index(&Cancel::new()).expect("it reads");
    for (file, condition) in [
        (0, "a"),
        (0, "$raw contains \"x\""),
        (0, "not $valid"),
        (0, "$line % 3 == 1"),
        (0, "$bytes > 8"),
        (1, ". == 3"),
        (1, "$line > 100 and . > 2"),
        (1, "$line > 0"),
    ] {
        let test = ByCondition::of(condition);
        let one = |name: &str, test| {
            let filtered = passes.open(&files[file], name, test, 0, 0, no_news());
            let results = results(&filtered);
            (results, filtered.count().from_index)
        };
        let (expected, none) = one("records", Arc::clone(&test));
        assert_eq!(none, 0.0);
        assert!(expected.0.matched > 0, "{condition} finds something");
        let (found, part) = one(
            "chunks",
            whole(test.clone(), |at| at % 2 == 0, |_, _| false),
        );
        assert_eq!(found, expected, "{condition}");
        assert!(part > 0.3 && part < 0.7, "{part}");
        let (found, all) = one("all", whole(test, |_| true, |_, _| false));
        assert_eq!(found, expected, "{condition}");
        assert!((all - 1.0).abs() < 1e-9, "{all}");
        passes.forget(&files[file]);
    }
}

/// What a condition finds in a file with chunks and reads of so many bytes.
fn bytes_found(text: &str, condition: &str, is_document: bool, chunk_bytes: u64) -> (u64, u64) {
    let read_bytes = 4;
    let source = Arc::new(text.as_bytes().to_vec());
    let file: Arc<dyn Container> = if is_document {
        let sizes = Sizes {
            chunk_bytes,
            read_bytes,
        };
        let root = Containers::with_sizes(sizes).document(source, 0);
        root.expect("it opens")
    } else {
        Arc::new(crate::jsonl::Lines::with_chunks(
            source,
            0,
            chunk_bytes,
            read_bytes,
        ))
    };
    file.index(&Cancel::new()).expect("it reads");
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = ByCondition::of(condition);
    let count = wait_until_done(&passes.open(&file, "x", test, 0, 0, no_news()));
    (count.matched, count.matched_bytes)
}

#[test]
fn the_bytes_of_the_matches() {
    let lines = |text: &str, chunk| bytes_found(text, ". == 1", false, chunk);
    // With the line end, however it is written, but for the last one of the chunk.
    assert_eq!(lines("1\n2\n1\n2\n", 100), (2, 4));
    assert_eq!(lines("1\r\n2\r\n1\r\n2\r\n", 100), (2, 6));
    assert_eq!(lines("1\n2\n1\n", 100), (2, 3));
    assert_eq!(lines("1\n2\n1\r\n", 100), (2, 3));
    assert_eq!(lines("1\n2\n1", 100), (2, 3));
    // The blanks of a line are its text.
    assert_eq!(lines("2\n 1 \n", 100), (1, 3));
    assert_eq!(lines("2\n2\n", 100), (0, 0));
    assert_eq!(lines("", 100), (0, 0));

    let array = |text: &str| bytes_found(text, ". == 1", true, 100);
    // An item to the start of the next one, with the comma and the blanks between them.
    assert_eq!(array("[ 1 , 2 ,\n1  ]"), (2, 5));
    assert_eq!(array("[1,1]"), (2, 3));
    // A member begins with its name.
    assert_eq!(array("{\"a\": 1, \"b\": 2, \"c\": 1}"), (2, 14));

    // One that goes on over several chunks belongs to the first of them.
    let long = format!("[{}]", "7,".repeat(50));
    let text = format!("{long}\n2\n{long}\n2\n");
    let found = bytes_found(&text, "$bytes > 50", false, 10);
    assert_eq!(found, (2, 2 * long.len() as u64));
    // The same in chunks that hold both of its neighbours.
    let found = bytes_found(&text, "$bytes > 50", false, 1_000);
    assert_eq!(found, (2, 2 * (long.len() as u64 + 1)));
}

#[test]
fn every_record_is_the_whole_file() {
    let line = |number: u64| format!("{{\"a\":{number}}}\r\n");
    let text: String = (0..3_000).map(line).collect();
    // One chunk: no record goes over a border, and the last line end belongs to no record.
    let (matched, bytes) = bytes_found(&text, "a >= 0", false, 1 << 20);
    assert_eq!((matched, bytes), (3_000, text.len() as u64 - 2));
    let items: Vec<String> = (0..3_000).map(|number| number.to_string()).collect();
    let text = format!("[{} ]", items.join(" ,\n"));
    let (matched, bytes) = bytes_found(&text, ". >= 0", true, 1 << 20);
    assert_eq!((matched, bytes), (3_000, text.len() as u64 - 3));
}

/// The offset and the length of each read.
type Reads = Arc<Mutex<Vec<(u64, u64)>>>;

/// One chunk of 512 lines of 8 bytes, whose index is complete. It writes down what is
/// read of it.
fn one_chunk() -> (Arc<dyn Container>, Reads) {
    let reads = Reads::default();
    struct Noted(Vec<u8>, Reads);
    impl ReadAt for Noted {
        fn size(&self) -> u64 {
            self.0.size()
        }

        fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
            lock(&self.1).push((offset, buffer.len() as u64));
            self.0.read_at(offset, buffer)
        }
    }
    let source = Noted(numbered(64, |number| number % 2 == 0), Arc::clone(&reads));
    let file = crate::jsonl::Lines::with_chunks(Arc::new(source), 0, 4_096, 64);
    file.index(&Cancel::new()).expect("it reads");
    lock(&reads).clear();
    (Arc::new(file), reads)
}

#[test]
fn open_records_are_tested() {
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let (file, reads) = one_chunk();
    let has_x = || ByCondition::of("$raw contains \"x\"");
    let whole_file = results(&passes.open(&file, "x", has_x(), 0, 0, no_news()));
    assert_eq!((whole_file.0.matched, whole_file.0.broken), (256, 256));
    let chunk = file.chunk(0).expect("there is one");
    let alone = Mutex::new(());
    let how = Walk {
        cancel: &Cancel::new(),
        alone: &alone,
        long: &LongRecords::default(),
    };
    let run = |name: &str, open: Vec<u32>| {
        let is_open = |position: u32| open.contains(&position);
        let answered = answer(&*file, &chunk, how, &*has_x(), &is_open);
        let answered = answered.expect("it reads");
        // The answer comes from an index, so nothing is read for it.
        lock(&reads).clear();
        let inner = has_x();
        let asked = Asks::new(move |record, cancel| inner.test(record, cancel));
        let test = ByChunk::new(asked.clone(), move |_, _, _| Ok(Some(answered.clone())));
        let filtered = passes.open(&file, name, test, 0, 0, no_news());
        wait_until_done(&filtered);
        let read = lock(&reads).clone();
        assert_eq!(results(&filtered), whole_file, "{name}");
        (asked.calls(), read)
    };
    let (calls, read) = run("three", vec![5, 300, 511]);
    assert_eq!(calls, 3);
    for (offset, length) in read {
        // A line is found from the last one of 64 before it.
        let near = [(0, 6), (256, 301), (448, 512)].map(|(from, to)| (8 * from, 8 * to));
        let is_near = |&(from, to): &(u64, u64)| offset + 64 >= from && offset + length <= to + 64;
        assert!(
            near.iter().any(is_near),
            "{length} bytes at {offset} were read"
        );
    }
    assert_eq!(run("seventeen", (0..17).map(|at| at * 30).collect()).0, 17);
    // Up to 64 they are read one by one, and more in a walk.
    assert_eq!(run("sixty-four", (0..64).map(|at| at * 7).collect()).0, 64);
    assert_eq!(run("sixty-five", (0..65).map(|at| at * 7).collect()).0, 65);
    assert_eq!(run("all", (0..512).collect()).0, 512);
    assert_eq!(run("none", vec![]), (0, vec![]));
}

#[test]
fn large_open_records_are_tested() {
    // The records are above the limits for one at a time and for reading at all.
    let long = |mib: u64| "y".repeat(usize::try_from(mib * MIB).expect("it is in memory"));
    let small = "{\"a\":1}\n".repeat(50);
    let text = format!(
        "{small}{{\"a\":1,\"b\":\"{}\"}}\n{{\"a\":1,\"b\":\"{}\"}}\n{small}",
        long(17),
        long(65)
    );
    let file: Arc<dyn Container> = Arc::new(crate::jsonl::Lines::new(
        Arc::new(text.into_bytes()),
        0,
        None,
    ));
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    for (condition, matched, too_large) in [("a == 1", 101, 1), ("$bytes > 100", 2, 0)] {
        let large = 1 - too_large;
        let held = Arc::new(Mutex::new(Vec::new()));
        let test = ByCondition::of(condition);
        let (asks, seen) = (ByCondition::of(condition), Arc::clone(&held));
        // Whether the text of a record above 16 MiB is there alone, with a place among the
        // long ones.
        let watching: Arc<dyn RecordTest> = {
            let passes = Arc::downgrade(&passes);
            Asks::new(move |record, cancel| {
                let passes = passes.upgrade().expect("they are there");
                if record.bytes > MIB {
                    let is_held = passes.alone.try_lock().is_err();
                    assert_eq!(passes.long.taken(), usize::from(is_held));
                    lock(&seen).push((record.bytes / MIB, record.text.is_some(), is_held));
                }
                asks.test(record, cancel)
            })
        };
        for (name, first) in [("few", 48), ("all", 0)] {
            let calls = Arc::clone(&test);
            let whole = ByChunk::new(Arc::clone(&watching), move |container, chunk, how| {
                let is_open = |position| position >= first;
                answer(container, chunk, how, &*calls, &is_open).map(Some)
            });
            lock(&held).clear();
            let filtered = passes.open(&file, name, whole, 0, 0, no_news());
            let count = wait_until_done(&filtered);
            assert_eq!(
                (count.matched, count.too_large, count.checked, count.broken),
                (matched, too_large, 102, 0),
                "{condition}, {name}"
            );
            assert_eq!(count.large, large, "{condition}, {name}");
            assert_eq!(*lock(&held), [(17, true, true), (65, false, false)]);
            assert!((count.from_index - 1.0).abs() < 1e-9);
        }
        passes.forget(&file);
    }
}

/// The text of a long record that is picked is read into the memory of its place, and not
/// into that of the thread. Nothing else is read in these passes, so no piece comes back that
/// was only handed out.
#[test]
fn a_picked_record_has_the_memory_of_its_place() {
    for (mib, usage) in [(5, Use::Long), (17, Use::Large)] {
        let bytes = usize::try_from(mib * MIB).expect("it is in memory");
        let text = format!("1\n{}\n", "x".repeat(bytes));
        let file = crate::jsonl::Lines::new(Arc::new(text.into_bytes()), 0, None);
        file.index(&Cancel::new()).expect("it reads");
        let file: Arc<dyn Container> = Arc::new(file);
        let test = ByChunk::new(starts_with_x(), |_, chunk, _| {
            // The long line goes through the chunks behind the first one.
            let records = if chunk.index == 0 { 2 } else { 0 };
            Ok(Some(Answered {
                records,
                matches: vec![0; records.div_ceil(64) as usize],
                open: vec![0b10; records.div_ceil(64) as usize],
                valid: vec![0; records.div_ceil(64) as usize],
                starts: Vec::new(),
                is_open_ended: false,
            }))
        });
        let passes = Passes::new();
        let given: Arc<Mutex<Vec<(Use, usize)>>> = Arc::default();
        let log = Arc::clone(&given);
        let before = move |usage, bytes, _: &LongRecords| lock(&log).push((usage, bytes));
        assert!(passes.long.before_giving.0.set(Box::new(before)).is_ok());
        let _workers = workers(&passes, 1);
        let filtered = passes.open(&file, "x", test, 0, 0, no_news());
        assert_eq!(wait_until_done(&filtered).matched, 1);
        assert_eq!(*lock(&given), [(usage, bytes)]);
    }
}

#[test]
fn open_members_get_their_names() {
    let members: Vec<String> = (0..300)
        .map(|at| format!("\"m\\u0061{at}\":{at}"))
        .collect();
    let text = format!("{{{}}}", members.join(","));
    let sizes = Sizes {
        chunk_bytes: 700,
        read_bytes: 100,
    };
    let root = Containers::with_sizes(sizes).document(Arc::new(text.into_bytes()), 0);
    let root = root.expect("it opens");
    root.index(&Cancel::new()).expect("it reads");
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = ByCondition::of("$key endswith \"7\" and $key startswith \"ma\"");
    let expected = results(&passes.open(&root, "records", test.clone(), 0, 0, no_news()));
    assert_eq!(expected.0.matched, 30);
    for every in [1, 20] {
        let is_open = move |_, position| position % every == 0;
        let whole = whole(test.clone(), |_| true, is_open);
        let name = every.to_string();
        let filtered = passes.open(&root, &name, whole, 0, 0, no_news());
        assert_eq!(results(&filtered), expected);
        assert!((filtered.count().from_index - 1.0).abs() < 1e-9);
    }
}

#[test]
fn a_chunk_that_is_answered_wrongly_long_is_a_fault() {
    type Change = fn(&mut Answered);
    let changes: [(&str, Change); 19] = [
        ("too few matches", |answered| answered.matches.truncate(1)),
        ("no matches", |answered| answered.matches.clear()),
        ("too few open ones", |answered| answered.open.truncate(1)),
        ("too few valid ones", |answered| answered.valid.truncate(1)),
        ("too many matches", |answered| answered.matches.push(0)),
        ("a match behind the last", |answered| {
            set_bit(&mut answered.matches, 80)
        }),
        ("an open one behind the last", |answered| {
            set_bit(&mut answered.open, 80)
        }),
        ("a valid one behind the last", |answered| {
            set_bit(&mut answered.valid, 80)
        }),
        ("one in both", |answered| set_bit(&mut answered.open, 0)),
        ("too few starts", |answered| answered.starts.truncate(79)),
        ("no starts", |answered| answered.starts.clear()),
        ("starts that go down", |answered| answered.starts.swap(3, 4)),
        ("a start before the chunk", |answered| {
            answered.starts[0] -= 1
        }),
        ("a start behind the chunk", |answered| {
            answered.starts[79] = 1_300
        }),
        ("a record too many", |answered| {
            answered.records += 1;
            answered.starts.push(1_279);
            // More than are read one by one.
            answered.matches = vec![1, 0];
            answered.open = vec![u64::MAX << 1, (1 << 17) - 1];
        }),
        ("a record too many, and few open ones", |answered| {
            answered.records += 1;
            answered.starts.push(1_279);
            set_bit(&mut answered.open, 80);
        }),
        ("a wrong start, and few open ones", |answered| {
            set_bit(&mut answered.open, 3);
            answered.starts[3] += 1;
        }),
        ("a wrong start, and many open ones", |answered| {
            answered.matches.fill(0);
            answered.open = vec![u64::MAX, (1 << 16) - 1];
            answered.starts[3] += 1;
        }),
        ("only a record too many", |answered| {
            answered.records += 1;
            answered.matches.fill(0);
            answered.starts.clear();
            answered.open = vec![u64::MAX, (1 << 17) - 1];
        }),
    ];
    // Two chunks of 80 lines of 8 bytes.
    let file = Arc::new(crate::jsonl::Lines::with_chunks(
        Arc::new(numbered(20, |number| number % 2 == 0)),
        0,
        640,
        64,
    ));
    let mut wrong: Vec<(&str, Change)> = changes.to_vec();
    wrong.push(("a sound one", |_| ()));
    for (what, change) in wrong {
        let test = ByChunk::new(starts_with_x(), move |container, chunk, how| {
            if chunk.index == 0 {
                return Ok(None);
            }
            let mut answered = answer(container, chunk, how, &*starts_with_x(), &|_| false)?;
            change(&mut answered);
            Ok(Some(answered))
        });
        if what == "a sound one" {
            let passes = Passes::new();
            let _workers = workers(&passes, 1);
            assert_eq!(
                wait_until_done(&open(&passes, &file, "x", test)).matched,
                80
            );
        } else {
            let failure = fails_alone(&file, test);
            assert_eq!(failure.code(), ErrorCode::Internal, "{what}");
        }
    }
}

#[test]
fn an_answered_chunk_is_asked_again_after_growth() {
    // The last line starts in a full chunk and ends with the file.
    let mut text = numbered(2, |_| false);
    text.extend([b"b", &[b'-'; 200][..]].concat());
    let inner = lines(text.clone());
    let asked: Arc<Mutex<Vec<u64>>> = Arc::default();
    let test = || {
        let ends_with_x =
            Asks::new(|record, _| verdict(record.text.is_some_and(|text| text.ends_with(b"x"))));
        let (asked, asks) = (Arc::clone(&asked), ends_with_x.clone());
        ByChunk::new(ends_with_x, move |container, chunk, how| {
            lock(&asked).push(chunk.index);
            answer(container, chunk, how, &*asks, &|_| false).map(Some)
        })
    };
    let passes = Passes::new();
    let filtered = open(&passes, &inner, "x", test());
    let _workers = workers(&passes, 2);
    let again = || {
        let mut asked = std::mem::take(&mut *lock(&asked));
        asked.sort_unstable();
        asked
    };
    let count = wait_until_done(&filtered);
    assert_eq!((count.matched, count.checked), (0, 17));
    assert_eq!(again(), [0, 1, 2, 3, 4, 5]);

    text.extend(b"x\nx\n");
    grow(&inner, text.clone());
    passes.grown(&dynamic(&inner));
    let count = wait_until_done(&filtered);
    assert_eq!((count.matched, count.checked), (2, 18));
    assert_eq!(again(), [2, 5]);

    // Now the last line has a line end. Only the last chunk, which was not full.
    text.extend(numbered(3, |_| false));
    grow(&inner, text);
    passes.grown(&dynamic(&inner));
    let count = wait_until_done(&filtered);
    assert_eq!((count.matched, count.checked), (2, 42));
    assert_eq!(again(), [5, 6, 7, 8]);
    assert!((count.from_index - 1.0).abs() < 1e-9);
}

#[test]
fn a_build_is_not_kept() {
    let passes = Passes::new();
    let file = lines(numbered(10, |_| true));
    let _workers = workers(&passes, 1);
    let [a, b] = ["a", "b"].map(|name| open(&passes, &file, name, starts_with_x()));
    wait_until_done(&a);
    wait_until_done(&b);
    let nothing = |container: &dyn Container, chunk: &Chunk, how: Walk<'_>| {
        let records = container.walk(chunk, how, &mut |_| Ok(()))?;
        let none = vec![0; records.div_ceil(64) as usize];
        Ok(Some(Answered {
            records,
            matches: none.clone(),
            open: none.clone(),
            valid: none,
            ..Answered::default()
        }))
    };
    let build = Arc::new(ByChunk {
        records: starts_with_x(),
        whole: nothing,
        is_kept: false,
    });
    let build = open(&passes, &file, "build", build);
    let count = wait_until_done(&build);
    assert_eq!((count.matched, count.checked), (0, 80));
    drop((a, b));
    assert_eq!(passes.state().passes.len(), 3);
    drop(build);
    assert_eq!(passes.state().passes.len(), 2);
    // They need no thread to be there again.
    passes.stop();
    for name in ["a", "b"] {
        let count = open(&passes, &file, name, starts_with_x()).count();
        assert_eq!((count.matched, count.done), (80, true));
    }
}

#[test]
fn from_index_is_the_share_of_the_bytes() {
    let mut text = numbered(6, |_| true);
    // The last chunk is not full.
    text.extend(b"x1\nx2\n");
    let bytes = text.len() as f64;
    let file = Spy::new("file", lines(text), Gate::open());
    let passes = Passes::new();
    let test = whole(
        starts_with_x(),
        |at| at % 2 == 0,
        |_, position| position == 3,
    );
    let filtered = open(&passes, &file, "x", test);
    assert_eq!(filtered.count().from_index, 0.0);
    let _workers = workers(&passes, 2);
    let count = wait_until_done(&filtered);
    // The chunks 0, 2 and 4, and the last one.
    let part = (3 * CHUNK + 6) as f64 / bytes;
    assert!(
        (count.from_index - part).abs() < 1e-9,
        "{}",
        count.from_index
    );
    assert_eq!(count.matched, 50);

    let empty = lines(Vec::new());
    let test = whole(starts_with_x(), |_| true, |_, _| false);
    let count = wait_until_done(&open(&passes, &empty, "x", test));
    assert_eq!((count.from_index, count.done), (0.0, true));
}

#[test]
fn an_answer_can_be_stopped() {
    // One that says so itself, and one that gives an answer all the same.
    for says_so in [true, false] {
        let passes = Passes::new();
        let file = lines(numbered(10, |_| true));
        let (began, stopped) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let test = {
            let (began, stopped) = (Arc::clone(&began), Arc::clone(&stopped));
            ByChunk::new(starts_with_x(), move |container, chunk, how| {
                if chunk.index == 0 {
                    return Ok(None);
                }
                began.fetch_add(1, Ordering::SeqCst);
                wait_for("the signal", || how.cancel.is_cancelled());
                stopped.fetch_add(1, Ordering::SeqCst);
                if says_so {
                    return Err(Error::Cancelled);
                }
                let (cancel, alone) = (Cancel::new(), Mutex::new(()));
                let how = Walk {
                    cancel: &cancel,
                    alone: &alone,
                    long: &LongRecords::default(),
                };
                answer(container, chunk, how, &*starts_with_x(), &|_| false).map(Some)
            })
        };
        let filtered = open(&passes, &file, "x", test);
        let _workers = workers(&passes, 1);
        wait_for("the second chunk", || began.load(Ordering::SeqCst) == 1);
        drop(filtered);
        another_pass_runs(&passes);
        assert_eq!(
            (began.load(Ordering::SeqCst), stopped.load(Ordering::SeqCst)),
            (1, 1)
        );
        // Only the first chunk counts.
        let state = passes.state();
        let kept = state.passes.values().next().expect("it is kept");
        assert_eq!(kept.tally.checked, 8);
        drop(state);
    }
}

#[test]
fn a_whole_chunk_that_fails_ends_the_pass() {
    let file = lines(numbered(3, |_| true));
    let test = ByChunk::new(starts_with_x(), |_, _, _| {
        Err(Error::IndexRefused {
            reason: Text::data("It would be too large."),
        })
    });
    let failure = fails_alone(&file, test);
    assert_eq!(failure.code(), ErrorCode::IndexRefused);
    let test = ByChunk::new(starts_with_x(), |_, _, _| {
        panic!("a fault that a test makes")
    });
    assert_eq!(fails_alone(&file, test).code(), ErrorCode::Internal);
}

/// What a pass knows of a chunk: its records and the positions of its matches.
#[track_caller]
fn tested(filtered: &Filtered, file: &dyn Container, index: u64) -> Option<(u32, Vec<u32>)> {
    let chunk = file.chunk(index).expect("there is such a chunk");
    let tested = filtered.tested(&chunk)?;
    Some((tested.records, tested.matches))
}

#[test]
fn a_tested_chunk_tells_its_matches() {
    let passes = Passes::new();
    // None of the first chunk, some of the second, all of the third, and a fourth that
    // is not full: its last line has no line end.
    let mut text = numbered(4, |number| matches!(number, 9 | 14 | 16..=23));
    text.truncate(text.len() - 9);
    let file = lines(text.clone());
    let filtered = open(&passes, &file, "x", starts_with_x());
    assert_eq!(tested(&filtered, &*file, 0), None, "nobody has tested it");
    let mut threads = workers(&passes, 1);
    wait_until_done(&filtered);
    let known = || [0, 1, 2, 3].map(|index| tested(&filtered, &*file, index));
    let all = [
        Some((8, vec![])),
        Some((8, vec![1, 6])),
        Some((8, (0..8).collect())),
        Some((7, vec![])),
    ];
    assert_eq!(known(), all);
    filtered.stop_counting();
    assert_eq!(known(), all);

    // The end that the pass has not heard of yet, and then the one that it knows, but has
    // not tested.
    let old = file.chunk(3).expect("the last chunk");
    passes.stop();
    threads.join();
    text.extend(b"9\nx\n");
    grow(&file, text);
    assert_eq!(tested(&filtered, &*file, 3), None);
    assert_eq!(filtered.tested(&old), None);
    passes.grown(&dynamic(&file));
    assert_eq!(tested(&filtered, &*file, 3), None);
    assert_eq!(known()[..3], all[..3]);

    // The results of a file that was changed say nothing any more.
    passes.forget(&dynamic(&file));
    assert_eq!(known(), [const { None }; 4]);
}

#[test]
fn a_chunk_with_a_record_too_large_to_test_tells_nothing() {
    let passes = Passes::new();
    let mut text = b"x1\n".to_vec();
    text.resize(text.len() + 65 * MIB as usize, b'x');
    text.extend(b"\nx2\n");
    let file: Arc<dyn Container> = Arc::new(crate::jsonl::Lines::new(Arc::new(text), 0, None));
    let test = Asks::new(|record, _| {
        verdict(match record.text {
            Some(_) => Truth::True,
            None => Truth::Unknown,
        })
    });
    let filtered = passes.open(&file, "x", test, 0, 0, no_news());
    let _workers = workers(&passes, 1);
    assert_eq!(wait_until_done(&filtered).too_large, 1);
    assert_eq!(tested(&filtered, &*file, 0), None);
    let last = file.chunks().known - 1;
    assert_eq!(tested(&filtered, &*file, last), Some((1, vec![0])));
}
