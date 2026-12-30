//! A pass over pending changes, and what the next one takes over: what only the inside
//! tells. `tests/pass_changes.rs` has the rest.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use proptest::prelude::*;

use super::property_tests::{conditions, document_file, lines_file, records_of_cases};
use super::state::Next;
use super::test_support::*;
use super::{Answered, Candidate, Count, Filtered, Notes, Passes, Question, RecordTest, Verdict};
use crate as base;
use crate::cancel::Cancel;
use crate::container::{Chunk, Container, Direction, End, Walk};
use crate::doc::Containers;
use crate::doc::value::Sizes;
use crate::error::Error;
use crate::jsonl::Lines;
use crate::overlay::Differs;
use crate::record::RecordId;
use crate::save::Matching;
use crate::span::Span;

#[path = "../../tests/pass_support/changes.rs"]
#[allow(dead_code, reason = "tests/pass_changes.rs uses the rest")]
mod changes;

use changes::{Act, Odd, Once, Shown, World, assert_counts, follow, follow_with, in_steps, plans};

/// What a view lists of the file, asked in steps of `most`.
fn listed(filtered: &Filtered, direction: Direction, most: usize) -> Vec<(u64, bool)> {
    let from = match direction {
        Direction::Forward => 0,
        Direction::Backward => u64::MAX,
    };
    let mut search = filtered.search(from, direction, true);
    in_steps(direction, || {
        let found = search.next(most, &Cancel::new()).expect("it reads");
        let rows = found.records.iter();
        let rows = rows.map(|record| (record.start, search.is_kept(record)));
        (rows.collect(), found.end)
    })
}

fn counted(filtered: &Filtered) -> Vec<u64> {
    let mut all = filtered.in_order();
    let mut found = Vec::new();
    while let Some(records) = all.next(&Cancel::new()).expect("it reads") {
        found.extend(records.iter().map(|record| record.start));
    }
    found
}

fn new_rows(filtered: &Filtered) -> Vec<(RecordId, bool)> {
    filtered.new_rows(&Cancel::new()).expect("it is tested")
}

fn question(world: &World, test: &Arc<dyn RecordTest>) -> Question<'static> {
    Question {
        name: "the test",
        test: Arc::clone(test),
        laid: world.laid(),
        rev: world.rev,
        focus: 0,
    }
}

fn open_over(passes: &Arc<Passes>, world: &World, test: &Arc<dyn RecordTest>) -> Filtered {
    passes.open_over(&world.container, question(world, test), no_news())
}

/// Only from what is counted already.
fn go_on_over(passes: &Arc<Passes>, world: &World, test: &Arc<dyn RecordTest>) -> Option<Filtered> {
    passes.go_on_over(&world.container, question(world, test), no_news())
}

/// Every pass has the sums of its chunks.
#[track_caller]
fn assert_sound(passes: &Passes) {
    let state = passes.state();
    assert!(state.passes.values().all(|pass| pass.is_sound()));
}

/// 100 chunks of lines, and the test that finds an `x` at the start.
fn hundred_chunks() -> (Arc<Lines>, World) {
    let file = lines(numbered(100, |number| number % 5 == 0));
    file.index(&Cancel::new()).expect("it reads");
    let world = World::new(&dynamic(&file));
    (file, world)
}

/// That test says that each record is valid JSON.
fn counted_as_valid(shown: Shown) -> Shown {
    Shown { broken: 0, ..shown }
}

fn set(record: usize, is_match: bool) -> Act {
    let text: &[u8] = if is_match { b"x" } else { b"a" };
    Act::Set(record, text.to_vec())
}

#[test]
fn a_hundred_steps_in_a_row() {
    let (_, mut world) = hundred_chunks();
    let passes = Passes::new();
    let _workers = workers(&passes, 3);
    let test = starts_with_x();
    let mut view = open_over(&passes, &world, &test);
    let mut once = Once::default();
    for step in 0..100 {
        let act = match step % 4 {
            0 => Act::Insert(Some(step), b"x".to_vec()),
            1 => Act::Delete(7 * step),
            _ => set(7 * step + 1, step % 3 == 0),
        };
        view = follow(&view, &world.act([act]));
        let state = passes.state();
        // The old one is gone with its view, also when a thread has a chunk of it.
        assert_eq!(state.passes.len(), 1);
        drop(state);
        if step == 50 {
            assert_sound(&passes);
        }
    }
    let count = wait_until_done(&view);
    let shown = counted_as_valid(world.shown(&*test, &mut once));
    assert_counts(&count, &shown, world.container.extent().span);
    assert_sound(&passes);
    // Nothing holds the moments in between.
    let state = passes.state();
    let pass = state.passes.values().next().expect("there is one");
    assert_eq!(pass.earlier(), (0, 0));
}

/// So many records differ that it takes several jobs. A stopped count is late until the last
/// one, and right after that. The threads are this one.
#[test]
fn a_stopped_count_is_late_until_it_is_right() {
    let (_, mut world) = hundred_chunks();
    let passes = Passes::new();
    let test = starts_with_x();
    let run_one = || {
        let next = passes.state().next().0;
        let Next::Test(job) = next else { return false };
        passes.run(job);
        true
    };
    let view = open_over(&passes, &world, &test);
    while run_one() {}
    assert!(!view.is_late());
    view.stop_counting();
    let next = follow(&view, &world.act((0..100).map(|record| set(record, true))));
    drop(view);
    let shown = world.shown(&*test, &mut Once::default());
    let mut jobs = 0;
    while next.is_late() {
        assert!(run_one(), "nobody puts it right");
        jobs += 1;
    }
    assert!(jobs > 1, "one job was enough");
    assert_eq!(next.count().matched, shown.matched);

    // Stopped before anything was counted: a new record is late, too.
    let (_, mut world) = hundred_chunks();
    let view = open_over(&passes, &world, &test);
    view.stop_counting();
    let next = follow(&view, &world.act([Act::Insert(None, b"x".to_vec())]));
    drop(view);
    assert!(next.is_late());
    while next.is_late() {
        assert!(run_one(), "nobody looks at it");
    }
    assert_eq!(next.count().matched, 1);
}

/// A pass that has failed is no start: to open again is to try again, from the beginning.
#[test]
fn nobody_goes_on_from_a_pass_that_has_failed() {
    let (_, world) = hundred_chunks();
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let test = starts_with_x();
    let view = open_over(&passes, &world, &test);
    wait_until_done(&view);
    assert!(go_on_over(&passes, &world, &test).is_some());
    // It is in use, so it stays, and has counted all.
    passes.forget(&world.container);
    assert!(matches!(view.failure(), Some(Error::Changed)));
    assert!(go_on_over(&passes, &world, &test).is_none());
}

/// What was counted before a change says nothing about the records after it.
#[test]
fn nobody_goes_on_from_another_moment() {
    let (_, mut world) = hundred_chunks();
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let test = starts_with_x();
    let view = open_over(&passes, &world, &test);
    wait_until_done(&view);
    let change = world.act([set(1, true)]);
    assert!(go_on_over(&passes, &world, &test).is_none());
    let next = follow(&view, &change);
    assert!(go_on_over(&passes, &world, &test).is_some());
    drop(next);
}

/// Whoever goes on drops nothing, because he can hold a lock. When the file is closed then,
/// nothing of it stays: neither its changes nor the container, which holds the file open.
#[test]
fn a_closed_file_is_let_go_after_going_on() {
    for is_forgotten_first in [false, true] {
        let (file, mut world) = hundred_chunks();
        let passes = Passes::new();
        let workers = workers(&passes, 1);
        let test = starts_with_x();
        let asked = question(&world, &test);
        let mut moments = vec![Arc::downgrade(&asked.laid)];
        let first = passes.open_over(&world.container, asked, no_news());
        wait_until_done(&first);
        let change = world.act([set(1, true)]);
        moments.push(Arc::downgrade(&change.laid));
        let second = follow(&first, &change);
        drop((first, change));
        wait_until_done(&second);
        settle(&passes, workers.running());
        let asked = question(&world, &test);
        moments.push(Arc::downgrade(&asked.laid));
        let third = passes.go_on_over(&world.container, asked, no_news());
        let third = third.expect("it is counted");
        let container = Arc::downgrade(&world.container);
        let views = (second, third);
        if is_forgotten_first {
            passes.forget(&world.container);
            drop(views);
        } else {
            drop(views);
            passes.forget(&world.container);
        }
        drop((file, world));
        settle(&passes, workers.running());
        let held = moments.iter().filter(|laid| laid.strong_count() > 0);
        assert_eq!((held.count(), container.strong_count()), (0, 0));
    }
}

/// Only the moments that a chunk needs are held, however many steps there were.
#[test]
fn the_moments_go() {
    let (_, mut world) = hundred_chunks();
    let passes = Passes::new();
    let test = starts_with_x();
    let laid = world.laid();
    let applied = Arc::downgrade(&laid);
    let question = Question {
        name: "the test",
        test: Arc::clone(&test),
        laid,
        rev: 0,
        focus: 0,
    };
    let mut view = passes.open_over(&world.container, question, no_news());
    // Only what a window needs: the first ten chunks have 16 matches.
    view.stop_counting();
    let _workers = workers(&passes, 1);
    let mut window = view.search(0, Direction::Forward, true);
    wait_for("ten chunks", || {
        let found = window.next(16, &Cancel::new()).expect("it reads");
        if found.end != End::More {
            window = view.search(0, Direction::Forward, true);
        }
        found.end == End::More
    });
    drop(window);
    assert_eq!(view.count().checked, 80);
    let mut between = Vec::new();
    for step in 0..20 {
        let change = world.act([set(step, step % 2 == 0)]);
        between.push(Arc::downgrade(&change.laid));
        view = follow(&view, &change);
        drop(change);
        // What was counted is put right each time.
        let shown = world.shown(&*test, &mut Once::default());
        let first = shown.counted.iter().filter(|&&start| start < 10 * CHUNK);
        let first = first.count() as u64;
        wait_for("the edit", || view.count().matched == first);
    }
    // A thread lets them go a moment after it has told what it found.
    wait_for("only the last one to be held", || {
        let held = between.iter().filter(|laid| laid.strong_count() > 0);
        held.count() <= 1
    });
    assert!(applied.strong_count() > 0, "it tells what is kept");
    let mut all = view.search(0, Direction::Forward, true);
    wait_for("the rest", || {
        let found = all.next(1_000, &Cancel::new()).expect("it reads");
        found.end == End::End
    });
    assert!(view.count().done);
    wait_for("the end of the first moment", || {
        applied.strong_count() == 0
    });
}

/// The index of a document comes to a chunk after the record was edited.
#[test]
fn a_chunk_that_is_found_later_knows_what_is_kept() {
    let text = format!("[{}]", vec!["\"x\""; 2_000].join(","));
    let sizes = Sizes {
        chunk_bytes: 100,
        read_bytes: 40,
    };
    let open = || {
        let bytes = Arc::new(text.clone().into_bytes());
        let root = Containers::with_sizes(sizes).document(bytes, 0);
        root.expect("it opens")
    };
    let indexed = open();
    indexed.index(&Cancel::new()).expect("it reads");
    let mut world = World::new(&indexed);
    world.container = open();
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Asks::new(|record, _| verdict(record.text.is_some_and(|text| text.contains(&b'x'))));
    let test: Arc<dyn RecordTest> = test;
    let first = open_over(&passes, &world, &test);
    let mut second = follow(&first, &world.act([Act::Set(1_500, b"1".to_vec())]));
    second = follow(&second, &world.act([Act::Set(1_600, b"1".to_vec())]));
    drop(first);
    world.container.index(&Cancel::new()).expect("it reads");
    assert_eq!(wait_until_done(&second).matched, 1_998);
    let kept = listed(&second, Direction::Forward, 1_000);
    let kept: Vec<u64> = kept.iter().filter(|one| one.1).map(|one| one.0).collect();
    assert_eq!(kept, [world.starts[1_500], world.starts[1_600]]);
    let state = passes.state();
    let pass = state.passes.values().next().expect("there is one");
    assert_eq!(pass.earlier(), (0, 0));
}

/// The view goes while a thread looks at the change, and comes back.
#[test]
fn what_was_stopped_goes_on_later() {
    let (_, mut world) = hundred_chunks();
    let gate = Arc::new(Gate::open());
    let test: Arc<dyn RecordTest> = {
        let gate = Arc::clone(&gate);
        Asks::new(move |record, cancel| {
            gate.pass();
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            verdict(record.text.is_some_and(|text| text.first() == Some(&b'x')))
        })
    };
    let passes = Passes::new();
    let workers = workers(&passes, 1);
    let first = open_over(&passes, &world, &test);
    wait_until_done(&first);
    gate.shut_again();
    let change = world.act([
        set(5, false),
        Act::Insert(None, b"x".to_vec()),
        set(6, true),
    ]);
    let second = follow(&first, &change);
    wait_for("the thread", || gate.waiting() == 1);
    // On this thread meanwhile, because a window needs them now.
    let seen = std::thread::scope(|scope| {
        let rows = scope.spawn(|| new_rows(&second));
        wait_for("this thread", || gate.waiting() == 2);
        gate.let_through(usize::MAX);
        rows.join().expect("no panic")
    });
    assert_eq!(seen, [(world.state.new[0].id, false)]);
    gate.shut_again();
    drop(second);
    gate.let_through(usize::MAX);
    settle(&passes, workers.running());
    assert_sound(&passes);
    let again = open_over(&passes, &world, &test);
    let count = wait_until_done(&again);
    let shown = counted_as_valid(world.shown(&*starts_with_x(), &mut Once::default()));
    assert_counts(&count, &shown, world.container.extent().span);
    let listed = listed(&again, Direction::Forward, 1_000);
    assert_eq!(listed, shown.listed);
}

/// The filter is applied again, and the next change comes before anybody has looked: what is
/// kept begins with the moment at which it was applied, for new records too.
#[test]
fn new_records_are_kept_from_when_the_filter_was_applied() {
    let (_, mut world) = hundred_chunks();
    let passes = Passes::new();
    let test = starts_with_x();
    let insert = |text: &[u8]| Act::Insert(None, text.to_vec());
    world.act([insert(b"x"), insert(b"x"), insert(b"a")]);
    let first = open_over(&passes, &world, &test);
    let ids: Vec<RecordId> = world.state.new.iter().map(|new| new.id).collect();
    let second = {
        // Nobody works for the passes yet, so this thread tests them.
        let second = follow(&first, &world.act([Act::SetNew(0, b"a".to_vec())]));
        assert_eq!(new_rows(&second), [(ids[0], true), (ids[1], false)]);
        let _workers = workers(&passes, 1);
        wait_until_done(&second);
        second
    };
    // The threads are gone.
    passes.state().is_stopped = false;
    let again = open_over(&passes, &world, &test);
    assert_eq!(new_rows(&again), [(ids[1], false)]);
    let change = world.act([Act::SetNew(1, b"a".to_vec()), Act::SetNew(2, b"x".to_vec())]);
    let views = [second, again].map(|view| follow(&view, &change));
    let kept = |view| {
        let rows = new_rows(view);
        rows.iter().map(|one| one.0).collect::<Vec<_>>()
    };
    assert_eq!(kept(&views[0]), ids);
    assert_eq!(kept(&views[1]), ids[1..]);
    let _workers = workers(&passes, 1);
    for (view, expected) in views.iter().zip([&ids[..], &ids[1..]]) {
        wait_until_done(view);
        assert_eq!(kept(view), expected);
    }
}

/// Does something once, when it is asked about the first chunk.
struct Meanwhile<F> {
    inner: Arc<dyn Differs>,
    act: F,
    is_done: AtomicBool,
}

impl<F: Fn() + Send + Sync> Differs for Meanwhile<F> {
    fn in_chunk(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Arc<Vec<u64>>>, Error> {
        if !self.is_done.swap(true, Ordering::SeqCst) {
            (self.act)();
        }
        self.inner.in_chunk(chunk, cancel)
    }
}

/// So many lines in one chunk that is not full. Every fifth one matches.
fn part_of_a_chunk(lines: u64) -> Vec<u8> {
    numbered(lines / 8, |number| number % 5 == 0)
}

fn one_chunk_of(lines: u64) -> (Arc<Lines>, World) {
    let file = Lines::with_chunks(Arc::new(part_of_a_chunk(lines)), 0, 100_000, 50);
    let file = Arc::new(file);
    file.index(&Cancel::new()).expect("it reads");
    let world = World::new(&dynamic(&file));
    (file, world)
}

/// Threads can work for the passes again after others were stopped.
fn workers_again(passes: &Arc<Passes>, count: usize) -> Workers {
    passes.state().is_stopped = false;
    workers(passes, count)
}

/// Nothing differs in the chunk, and while a thread finds that out, the file grows into it.
#[test]
fn growth_while_nothing_differs() {
    let (file, mut world) = one_chunk_of(80);
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let test = starts_with_x();
    let first = open_over(&passes, &world, &test);
    assert_eq!(wait_until_done(&first).matched, 16);
    let mut change = world.act([]);
    let (passes_too, container) = (Arc::clone(&passes), Arc::clone(&world.container));
    change.differs = Arc::new(Meanwhile {
        inner: change.differs,
        act: move || {
            grow(&file, part_of_a_chunk(160));
            passes_too.grown(&container);
        },
        is_done: AtomicBool::new(false),
    });
    let second = follow(&first, &change);
    let count = wait_until_done(&second);
    assert_eq!((count.matched, count.checked), (32, 160));
    assert_sound(&passes);
}

/// All changes are dropped, and the file grows before a thread has looked. The chunk is
/// tested as a whole then, and what was kept in it is forgotten all the same.
#[test]
fn growth_after_a_discard_keeps_nothing() {
    let (file, mut world) = one_chunk_of(80);
    let start = world.state.clone();
    let passes = Passes::new();
    let test = starts_with_x();
    let second = {
        let _workers = workers(&passes, 1);
        let first = open_over(&passes, &world, &test);
        wait_until_done(&first);
        // It has matched for a while, and does not in the file.
        let second = follow(&first, &world.act([set(1, true)]));
        wait_until_done(&second);
        let second = follow(&second, &world.act([set(1, false)]));
        wait_until_done(&second);
        let kept = listed(&second, Direction::Forward, 100);
        assert!(kept.contains(&(world.starts[1], true)));
        second
    };
    let settled = follow_with(&second, &world.go_to(start), true, no_news());
    grow(&file, part_of_a_chunk(160));
    passes.grown(&world.container);
    world.look_again();
    let _workers = workers_again(&passes, 1);
    assert_eq!(wait_until_done(&settled).matched, 32);
    let shown = world.shown(&*test, &mut Once::default());
    assert_eq!(listed(&settled, Direction::Forward, 100), shown.listed);
}

/// So much differs that the chunk is walked, and it has more records by then. The passes
/// hear of that only later.
#[test]
fn growth_before_a_walk_to_the_changes_is_no_fault() {
    let (file, mut world) = one_chunk_of(200);
    let passes = Passes::new();
    let test = starts_with_x();
    let first = {
        let _workers = workers(&passes, 1);
        let first = open_over(&passes, &world, &test);
        wait_until_done(&first);
        first
    };
    // The first job says that so much differs. Before the only thread goes on with the walk,
    // it tells that.
    let has_grown = AtomicBool::new(false);
    let news = Arc::new(move || {
        if !has_grown.swap(true, Ordering::SeqCst) {
            grow(&file, part_of_a_chunk(400));
        }
    });
    let change = world.act((20..120).map(|number| set(number, true)));
    let second = follow_with(&first, &change, false, news);
    let _workers = workers_again(&passes, 1);
    wait_for("the walk", || {
        let count = second.count();
        count.checked == 400 || second.failure().is_some()
    });
    assert!(second.failure().is_none(), "{:?}", second.failure());
    passes.grown(&world.container);
    world.look_again();
    let count = wait_until_done(&second);
    let shown = counted_as_valid(world.shown(&*test, &mut Once::default()));
    assert_counts(&count, &shown, world.container.extent().span);
    assert_sound(&passes);
}

/// The file grows while a thread walks to the records that differ.
#[test]
fn growth_during_a_walk_to_the_changes() {
    let bytes = |lines: u64| numbered(lines / 8, |number| number % 5 == 0);
    let file = Arc::new(Lines::with_chunks(Arc::new(bytes(200)), 0, 100_000, 50));
    file.index(&Cancel::new()).expect("it reads");
    let is_now = Arc::new(AtomicBool::new(false));
    let mut spy = Spy::with("e", Arc::clone(&file), Gate::open());
    let (grows, is_time) = (Arc::clone(&file), Arc::clone(&is_now));
    spy.before = Box::new(move || {
        if is_time.swap(false, Ordering::SeqCst) {
            grow(&grows, bytes(400));
        }
    });
    let container = dynamic(&Arc::new(spy));
    let mut world = World::new(&container);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = starts_with_x();
    let first = open_over(&passes, &world, &test);
    wait_until_done(&first);
    is_now.store(true, Ordering::SeqCst);
    let second = follow(
        &first,
        &world.act((20..120).map(|number| set(number, true))),
    );
    wait_for("the walk", || !is_now.load(Ordering::SeqCst));
    passes.grown(&container);
    container.index(&Cancel::new()).expect("it reads");
    world.look_again();
    let count = wait_until_done(&second);
    let shown = counted_as_valid(world.shown(&*test, &mut Once::default()));
    assert_counts(&count, &shown, container.extent().span);
    assert_sound(&passes);
}

/// Two passes have the same chunks, and the cells of the marks grow in one of them.
#[test]
fn marks_get_coarser_in_one_pass_alone() {
    // So many that they do not fit without those of the chunks that both have.
    let all = 8 * 2_150;
    let file = lines(numbered(2_150, |number| number < 16_376));
    file.index(&Cancel::new()).expect("it reads");
    let mut world = World::new(&dynamic(&file));
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = starts_with_x();
    let first = open_over(&passes, &world, &test);
    let before = wait_until_done(&first);
    let second = follow(
        &first,
        &world.act((16_376..all).map(|number| set(number, true))),
    );
    let count = wait_until_done(&second);
    assert_eq!((before.matched, count.matched), (16_376, all as u64));
    assert_eq!(count.density.iter().sum::<u64>(), all as u64);
    assert_eq!(first.count().density, before.density);
    assert_sound(&passes);
    let state = passes.state();
    let spots = state.passes.values().map(|pass| {
        let spots = pass.densities().map(|density| density.spots().len());
        spots.sum::<usize>()
    });
    let spots: Vec<usize> = spots.collect();
    assert_eq!(spots[0], 16_376);
    assert!(spots[1] <= super::density::SPOTS_MAX, "{spots:?}");
}

/// The container panics while the passes look at what a thread has found out about a
/// change. That pass has failed, and no other one.
#[test]
fn a_panic_after_a_change_ends_one_pass() {
    let (file, mut world) = hundred_chunks();
    let mut spy = Spy::with("e", file, Gate::open());
    let panics = Arc::new(AtomicBool::new(false));
    let is_on = Arc::clone(&panics);
    // It is asked for the records that differ.
    spy.before = Box::new(move || {
        assert!(!is_on.load(Ordering::SeqCst), "a fault");
    });
    world.container = dynamic(&Arc::new(spy));
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = starts_with_x();
    let first = open_over(&passes, &world, &test);
    let before = wait_until_done(&first).matched;
    panics.store(true, Ordering::SeqCst);
    let second = follow(&first, &world.act([set(1, true)]));
    wait_for("the failure", || second.failure().is_some());
    panics.store(false, Ordering::SeqCst);
    assert!(new_rows_fail(&second));
    assert_sound(&passes);
    assert!(first.failure().is_none());
    assert_eq!(first.count().matched, before);
}

fn new_rows_fail(filtered: &Filtered) -> bool {
    filtered.new_rows(&Cancel::new()).is_err()
}

/// Matches of each kind, and what no set may have.
#[test]
fn a_set_is_what_is_counted() {
    let (_, mut world) = hundred_chunks();
    let test = Asks::new(|record, _| {
        let text = record.text.expect("it is read");
        match text.first() {
            Some(b'x') => verdict(true),
            // It says itself that it is broken.
            Some(b'b') => Ok(super::Verdict {
                truth: true.into(),
                valid: Some(false),
            }),
            _ => verdict(false),
        }
    });
    let test: Arc<dyn RecordTest> = test;
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let first = open_over(&passes, &world, &test);
    wait_until_done(&first);
    let change = world.act([
        // Kept, deleted, new, broken.
        set(0, false),
        Act::Delete(5),
        Act::Delete(6),
        set(6, true),
        set(9, true),
        Act::Set(11, b"b".to_vec()),
        Act::Insert(Some(11), b"x".to_vec()),
        Act::Insert(Some(11), b"a".to_vec()),
        Act::Insert(None, b"b".to_vec()),
    ]);
    let second = follow(&first, &change);
    // The state in between was counted, so its new matches are kept later.
    let count = wait_until_done(&second);
    let set = second.freeze().expect("the count is done");
    assert_eq!(set.count(), count.matched);
    let ids: Vec<u64> = set
        .chunks
        .iter()
        .flat_map(|(chunk, matches)| {
            let first = 8 * chunk.index;
            matches.from(0).map(move |at| first + u64::from(at))
        })
        .collect();
    let expected = (0..800).filter(|number| number % 5 == 0 && ![0, 5].contains(number));
    let mut expected: Vec<u64> = expected.chain([9, 11]).collect();
    expected.sort_unstable();
    assert_eq!(ids, expected);
    let new = &world.state.new;
    assert_eq!(set.inserted, [new[0].id, new[1].id]);
    assert_eq!(count.matched, expected.len() as u64 + 2);
    assert_eq!(count.broken, 2);
    let third = follow(&second, &world.act([Act::SetNew(1, b"a".to_vec())]));
    wait_until_done(&third);
    let new = &world.state.new;
    assert_eq!(new_rows(&third), [(new[0].id, false), (new[1].id, true)]);
    assert_eq!(third.freeze().expect("it is done").inserted, [new[0].id]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    /// After each step a view says what a loop over all records says, whatever it has taken
    /// over from the one before. The chunks have a few bytes, the file grows in between, and
    /// a second view applies the filter later.
    #[test]
    fn adjusted_counts_equal_a_loop(
        file in prop_oneof![lines_file(), document_file()],
        condition in prop::sample::select(conditions()),
        chunk_bytes in prop_oneof![1..200_u64, 1..20_000_u64],
        steps in plans(prop::sample::select(records_of_cases()).prop_map(String::into_bytes), 1..8),
        threads in prop::sample::select(vec![1_usize, 4]),
        answered in prop::option::of(any::<u64>()),
        grows_at in prop::option::of(0..8_usize),
        waits_first in any::<bool>(),
        names_too_much in any::<bool>(),
        most in 1..9_usize,
        second_at in 0..8_usize,
    ) {
        let bytes = file.bytes;
        let mut size = bytes.len();
        let (container, lines) = if file.is_document {
            let sizes = Sizes { chunk_bytes, read_bytes: 40 };
            let root = Containers::with_sizes(sizes).document(Arc::new(bytes.clone()), 0);
            (root.expect("it opens"), None)
        } else {
            // It ends with a whole line: what is pending does not fit another last one.
            if grows_at.is_some() {
                let half = &bytes[..size / 2];
                size = half.iter().rposition(|&byte| byte == b'\n').map_or(0, |at| at + 1);
            }
            let source = Arc::new(bytes[..size].to_vec());
            let lines = Arc::new(Lines::with_chunks(source, 0, chunk_bytes, 40));
            (dynamic(&lines), Some(lines))
        };
        container.index(&Cancel::new()).expect("it reads");
        let mut test = ByCondition::of(&condition);
        let plain = Arc::clone(&test);
        if let Some(seed) = answered {
            let asks = Arc::clone(&test);
            test = ByChunk::new(Arc::clone(&test), move |container, chunk, how| {
                if (seed ^ chunk.index).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 62 == 0 {
                    return Ok(None);
                }
                let is_open = |position| (seed >> 8 ^ u64::from(position)) % 5 == 0;
                answer(container, chunk, how, &*asks, &is_open).map(Some)
            });
        }
        let mut world = World::new(&container);
        if names_too_much {
            world.named_too = world.starts.iter().copied().step_by(3).collect();
        }
        let passes = Passes::new();
        let _workers = workers(&passes, threads);
        let mut views = vec![(open_over(&passes, &world, &test), Once::default(), Once::default())];
        // What was surely seen, and what may have been.
        world.shown(&*plain, &mut views[0].1);
        if waits_first {
            wait_until_done(&views[0].0);
        }
        let mut earlier = vec![world.state.clone()];
        for (at, step) in steps.iter().enumerate() {
            if grows_at == Some(at) && let Some(lines) = &lines {
                size = bytes.len();
                grow(lines, &bytes[..size]);
                passes.grown(&container);
                container.index(&Cancel::new()).expect("it reads");
                world.look_again();
                // What came with it can match before the next step.
                for (_, _, maybe) in &mut views {
                    world.shown(&*plain, maybe);
                }
            }
            if second_at == at {
                let view = open_over(&passes, &world, &test);
                let mut once = Once::default();
                world.shown(&*plain, &mut once);
                views.push((view, once, Once::default()));
            }
            let (change, is_settled) = world.follow_plan(step, &earlier);
            earlier.push(world.state.clone());
            for (view, sure, maybe) in &mut views {
                *view = follow_with(view, &change, is_settled, no_news());
                if is_settled {
                    *sure = Once::default();
                    *maybe = Once::default();
                    world.shown(&*plain, sure);
                }
                if !step.waits && at + 1 < steps.len() {
                    world.shown(&*plain, maybe);
                    continue;
                }
                let count = wait_until_done(view);
                let mut most_kept = sure.clone();
                most_kept.file.extend(&maybe.file);
                most_kept.new.extend(maybe.new.iter().cloned());
                let least = world.shown(&*plain, sure);
                let greatest = world.shown(&*plain, &mut most_kept);
                assert_counts(&count, &least, container.extent().span);
                let forward = listed(view, Direction::Forward, most);
                prop_assert_eq!(&forward, &listed(view, Direction::Backward, most));
                let new = new_rows(view);
                prop_assert!(least.listed.iter().all(|one| forward.contains(one)),
                    "{:?} of {:?}", forward, least.listed);
                prop_assert!(forward.iter().all(|one| greatest.listed.contains(one)),
                    "{:?} not in {:?}", forward, greatest.listed);
                prop_assert!(least.new.iter().all(|one| new.contains(one)));
                prop_assert!(new.iter().all(|one| greatest.new.contains(one)));
                prop_assert!(forward.windows(2).all(|two| two[0].0 < two[1].0));
                prop_assert_eq!(counted(view), least.counted.clone());
                let set = view.freeze().expect("the count is done");
                prop_assert_eq!(set.count(), count.matched);
                // From now on it is known what is kept.
                sure.file.extend(forward.iter().map(|one| one.0));
                sure.new.extend(new.iter().map(|one| one.0.to_string()));
                // But not of those that are gone at the moment.
                let edits = &world.state.edits;
                (maybe.file).retain(|start| edits.get(start).is_some_and(|edit| edit.is_deleted));
                let there: Vec<String> =
                    world.state.new.iter().map(|new| new.id.to_string()).collect();
                maybe.new.retain(|id| !there.contains(id));
            }
            assert_sound(&passes);
        }
        let state = passes.state();
        prop_assert!(state.passes.len() <= views.len());
    }
}

#[test]
fn kinds_of_new_records_take_memory_too() {
    const KINDS: u32 = 1_000;
    let file = lines(numbered(1, |_| false));
    let mut world = World::new(&dynamic(&file));
    world.act((0..5).map(|_| Act::Insert(None, b"a".to_vec())));
    let bytes_of = |kinds| {
        let passes = Passes::new();
        let _workers = workers(&passes, 1);
        let test: Arc<dyn RecordTest> = Arc::new(ManyKinds(kinds));
        let view = open_over(&passes, &world, &test);
        assert_eq!(wait_until_done(&view).kinds.len(), kinds as usize);
        passes.kept_bytes()
    };
    // Those of the chunk, and those of the new ones, which are one list.
    assert_eq!(bytes_of(KINDS) - bytes_of(0), 2 * 8 * u64::from(KINDS));
}

/// Notes a kind of each record, and does not listen to the signal.
struct Deaf {
    gate: Gate,
    calls: AtomicUsize,
}

impl RecordTest for Deaf {
    fn test(&self, _: &Candidate<'_>, _: &Cancel) -> Result<Verdict, Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.gate.pass();
        verdict(true)
    }

    fn test_noting(
        &self,
        record: &Candidate<'_>,
        cancel: &Cancel,
        notes: &mut Notes,
    ) -> Result<Verdict, Error> {
        notes.add_kind(1);
        self.test(record, cancel)
    }

    fn needs_number(&self) -> bool {
        false
    }
}

/// Between two new records the signal is asked for, also between those that are gone and
/// whose kinds are taken off.
#[test]
fn a_look_at_new_records_stops_at_the_signal() {
    let file = lines(b"a\n".to_vec());
    let mut world = World::new(&dynamic(&file));
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let deaf = Arc::new(Deaf {
        gate: Gate::open(),
        calls: AtomicUsize::new(0),
    });
    let test: Arc<dyn RecordTest> = Arc::clone(&deaf) as Arc<dyn RecordTest>;
    let empty = open_over(&passes, &world, &test);
    assert_eq!(wait_until_done(&empty).kinds, [(1, 1)]);
    let stops_at_the_first = |before: &Filtered, change: &changes::Change| {
        settle(&passes, 1);
        deaf.gate.shut_again();
        deaf.calls.store(0, Ordering::SeqCst);
        let view = follow(before, change);
        wait_for("one at the gate", || deaf.gate.waiting() == 1);
        drop(view);
        deaf.gate.let_through(usize::MAX);
        settle(&passes, 1);
        assert_eq!(deaf.calls.load(Ordering::SeqCst), 1);
    };
    let change = world.act((0..10).map(|_| Act::Insert(None, b"a".to_vec())));
    stops_at_the_first(&empty, &change);
    let ten = follow(&empty, &change);
    assert_eq!(wait_until_done(&ten).kinds, [(1, 11)]);
    // One stays as it is, and nine are gone.
    let change = world.act((0..9).map(|_| Act::DropNew(0)));
    stops_at_the_first(&ten, &change);
    assert_eq!(wait_until_done(&follow(&ten, &change)).kinds, [(1, 2)]);
}

/// [`Odd`] with an index, which leaves open what it notes something about.
struct Indexed {
    seed: u64,
}

impl RecordTest for Indexed {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        Odd.test(record, cancel)
    }

    fn test_noting(
        &self,
        record: &Candidate<'_>,
        cancel: &Cancel,
        notes: &mut Notes,
    ) -> Result<Verdict, Error> {
        Odd.test_noting(record, cancel, notes)
    }

    fn cannot_match(&self, text: &[u8]) -> bool {
        Odd.cannot_match(text)
    }

    fn needs_number(&self) -> bool {
        false
    }

    fn whole_chunk(
        &self,
        container: &dyn Container,
        chunk: &Chunk,
        how: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        if (self.seed ^ chunk.index).is_multiple_of(4) {
            return Ok(None);
        }
        let mut noted = BTreeSet::new();
        container.walk(chunk, how, &mut |walked| {
            let said = Odd::of(&Candidate {
                text: walked.text,
                bytes: walked.record.text().map_or(0, Span::len),
                number: None,
                key: walked.key.as_deref(),
            });
            if said.is_untested || !said.kinds.is_empty() {
                noted.insert(walked.position);
            }
            Ok(())
        })?;
        let is_open = |position| noted.contains(&position);
        answer(container, chunk, how, &Odd, &is_open).map(Some)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// The kinds that a view has noted are those of a loop over all records, and of a pass
    /// from the start, whatever was taken over, was grown or was cancelled on the way.
    #[test]
    fn kinds_equal_those_of_a_plain_loop(
        file in prop_oneof![lines_file(), document_file()],
        chunk_bytes in prop_oneof![1..200_u64, 1..20_000_u64],
        steps in plans(prop::sample::select(records_of_cases()).prop_map(String::into_bytes), 1..8),
        threads in prop::sample::select(vec![1_usize, 4]),
        index in prop::option::of(any::<u64>()),
        grows_at in prop::option::of(0..8_usize),
        // The view is closed and opened again there, and its work is cancelled.
        cancels_at in prop::option::of(0..8_usize),
        waits_first in any::<bool>(),
        names_too_much in any::<bool>(),
    ) {
        let bytes = file.bytes;
        let mut size = bytes.len();
        let (container, lines) = if file.is_document {
            let sizes = Sizes { chunk_bytes, read_bytes: 40 };
            let root = Containers::with_sizes(sizes).document(Arc::new(bytes.clone()), 0);
            (root.expect("it opens"), None)
        } else {
            if grows_at.is_some() {
                let half = &bytes[..size / 2];
                size = half.iter().rposition(|&byte| byte == b'\n').map_or(0, |at| at + 1);
            }
            let source = Arc::new(bytes[..size].to_vec());
            let lines = Arc::new(Lines::with_chunks(source, 0, chunk_bytes, 40));
            (dynamic(&lines), Some(lines))
        };
        container.index(&Cancel::new()).expect("it reads");
        let test: Arc<dyn RecordTest> = match index {
            Some(seed) => Arc::new(Indexed { seed }),
            None => Arc::new(Odd),
        };
        let mut world = World::new(&container);
        if names_too_much {
            world.named_too = world.starts.iter().copied().step_by(3).collect();
        }
        let passes = Passes::new();
        let _workers = workers(&passes, threads);
        let mut view = open_over(&passes, &world, &test);
        if waits_first {
            prop_assert_eq!(wait_until_done(&view).kinds, world.kinds(Odd::counted));
        }
        let mut earlier = vec![world.state.clone()];
        for (at, step) in steps.iter().enumerate() {
            if grows_at == Some(at) && let Some(lines) = &lines {
                size = bytes.len();
                grow(lines, &bytes[..size]);
                passes.grown(&container);
                container.index(&Cancel::new()).expect("it reads");
                world.look_again();
            }
            if cancels_at == Some(at) {
                drop(view);
                view = open_over(&passes, &world, &test);
            }
            let (change, is_settled) = world.follow_plan(step, &earlier);
            earlier.push(world.state.clone());
            view = follow_with(&view, &change, is_settled, no_news());
            // The sums are those of the chunks that are counted, also in the middle.
            assert_sound(&passes);
            if !step.waits && at + 1 < steps.len() {
                continue;
            }
            let count = wait_until_done(&view);
            assert_sound(&passes);
            prop_assert_eq!(&count.kinds, &world.kinds(Odd::counted));
            let fresh = Passes::new();
            let _workers = workers(&fresh, threads);
            let from_start = wait_until_done(&open_over(&fresh, &world, &test));
            prop_assert_eq!(&count.kinds, &from_start.kinds);
            let numbers = |count: &Count| (count.matched, count.too_large, count.checked);
            prop_assert_eq!(numbers(&count), numbers(&from_start));
        }
    }
}
