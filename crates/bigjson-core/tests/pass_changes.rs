//! A pass over records with pending changes, and what the next pass takes over of it
//! (design spec, section 8, "The pass", and section 10).
//!
//! The changes are a map of texts, so nothing here depends on the list of changes.

#[allow(dead_code, reason = "a part is enough here")]
mod ordered_support;
mod pass_support;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use std::{env, fs, thread};

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{Link, SearchIn, compile_chain};
use bigjson_core::container::{Chunk, Container, Direction, End, Place, Record, Walk};
use bigjson_core::error::{Error, ErrorCode};
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::FileKind;
use bigjson_core::limits::{
    LONG_RECORD_ABOVE_BYTES, LONG_RECORDS_AT_ONCE, MIB, TESTED_RECORD_MAX_BYTES,
};
use bigjson_core::overlay::changes::{self, Changes, NewChange, Step};
use bigjson_core::overlay::{Inserted, Laid, Look, Marks, Now};
use bigjson_core::pass::{
    Answered, Candidate, Count, Filtered, Notes as Noted, Passes, Question, RecordTest, Verdict,
};
use bigjson_core::path::{ContainerPath, PathStep};
use bigjson_core::record::RecordId;
use bigjson_core::rows::{RowOf, RowPlace, RowSearch};
use bigjson_core::save::Matching;
use bigjson_core::source::{Identity, ReadAt};
use bigjson_core::truth::Truth;
use ordered_support::{Cut, Whole, document, lines, lock, mixed};
use pass_support::changes::{
    Act, Change, Once, State, World, all_records, assert_counts, follow, follow_with,
};
use pass_support::{ByCondition, PATIENCE, wait_until_done, wait_until_done_within, workers};

const IN_A_CHUNK: usize = 8;

// ------------------------------------------------------------------ the tools

/// How long a thread stands before a shut gate. Clearly longer than a test waits for what
/// the thread keeps from happening: a gate that gives up first would let it happen.
const GATE_PATIENCE: Duration = Duration::from_secs(3 * PATIENCE.as_secs());

/// Finds the texts with an `x`, and writes down each text that it gets.
#[derive(Default)]
struct Notes {
    texts: Mutex<Vec<String>>,
    /// Shut: who comes with a text waits.
    is_shut: Mutex<bool>,
    /// So many go through all the same.
    let_through: AtomicUsize,
    opened: Condvar,
    waiting: AtomicUsize,
    /// What `cannot_match` says.
    passes_over: AtomicBool,
}

impl Notes {
    fn take(&self) -> Vec<String> {
        let mut texts = std::mem::take(&mut *lock(&self.texts));
        texts.sort_unstable();
        texts
    }

    fn shut(&self) {
        *lock(&self.is_shut) = true;
    }

    fn open(&self) {
        *lock(&self.is_shut) = false;
        self.opened.notify_all();
    }

    fn let_through(&self, count: usize) {
        let _is_shut = lock(&self.is_shut);
        self.let_through.store(count, Ordering::SeqCst);
        self.opened.notify_all();
    }

    fn wait_for_one(&self) {
        wait_until("one before the gate", || {
            self.waiting.load(Ordering::SeqCst) > 0
        });
    }
}

impl RecordTest for Notes {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        let text = record.text.expect("it is small");
        let is_shut = lock(&self.is_shut);
        self.waiting.fetch_add(1, Ordering::SeqCst);
        let waited = (self.opened).wait_timeout_while(is_shut, GATE_PATIENCE, |is_shut| {
            let one_less = |left: usize| left.checked_sub(1);
            let order = Ordering::SeqCst;
            *is_shut
                && self
                    .let_through
                    .fetch_update(order, order, one_less)
                    .is_err()
        });
        let (is_shut, waited) = waited.unwrap_or_else(PoisonError::into_inner);
        drop(is_shut);
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        assert!(!waited.timed_out(), "nobody opened the gate");
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        lock(&self.texts).push(String::from_utf8_lossy(text).into_owned());
        Ok(Verdict {
            truth: text.contains(&b'x').into(),
            valid: None,
        })
    }

    fn cannot_match(&self, _: &[u8]) -> bool {
        self.passes_over.load(Ordering::SeqCst)
    }

    fn needs_number(&self) -> bool {
        false
    }
}

/// Bytes that write down where they are read.
#[derive(Clone, Default)]
struct Reads(Arc<Vec<u8>>, Arc<Mutex<Vec<(u64, usize)>>>);

impl Reads {
    fn take(&self) -> Vec<(u64, usize)> {
        let mut reads = std::mem::take(&mut *lock(&self.1));
        reads.sort_unstable();
        reads
    }
}

impl ReadAt for Reads {
    fn size(&self) -> u64 {
        self.0.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        lock(&self.1).push((offset, buffer.len()));
        self.0.read_at(offset, buffer)
    }
}

#[track_caller]
fn wait_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < PATIENCE, "waited too long for: {what}");
        thread::sleep(Duration::from_millis(1));
    }
}

/// `"x7"` when it matches, `"a7"` when not.
fn text(is_match: bool, number: usize) -> String {
    format!("\"{}{number}\"", if is_match { 'x' } else { 'a' })
}

/// So many records on lines, in chunks of [`IN_A_CHUNK`].
fn file(records: usize, matches: impl Fn(usize) -> bool) -> (Arc<Cut>, Reads) {
    let all = (0..records).map(|number| text(matches(number), number) + "\n");
    let bytes = all.collect::<String>().into_bytes();
    let reads = Reads(Arc::new(bytes.clone()), Arc::default());
    let cut = Cut::new(lines(bytes), IN_A_CHUNK).reads(reads.clone());
    (Arc::new(cut), reads)
}

fn world(cut: &Arc<Cut>) -> World {
    World::new(&(Arc::clone(cut) as Arc<dyn Container>))
}

fn open_over(
    passes: &Arc<Passes>,
    world: &World,
    test: &Arc<impl RecordTest + 'static>,
) -> Filtered {
    open_laid(passes, world, test, world.laid())
}

fn open_laid(
    passes: &Arc<Passes>,
    world: &World,
    test: &Arc<impl RecordTest + 'static>,
    laid: Arc<dyn Laid>,
) -> Filtered {
    let question = Question {
        name: "the test",
        test: Arc::clone(test) as Arc<dyn RecordTest>,
        laid,
        rev: world.rev,
        focus: 0,
    };
    passes.open_over(&world.container, question, Arc::new(|| ()))
}

/// The numbers of the records of the file that a view lists, and whether each is only kept.
fn listed(filtered: &Filtered, world: &World) -> Vec<(usize, bool)> {
    let from = RowPlace::File(Place::Offset(0));
    let search = RowSearch::new(filtered, from, Direction::Forward, true, &Cancel::new());
    let mut search = search.expect("a place in the file");
    let started = Instant::now();
    let mut all = Vec::new();
    loop {
        let found = search.next(1_000, &Cancel::new()).expect("it reads");
        for row in found.rows {
            if let RowOf::File(record) = row.of {
                all.push((number_of(world, &record), row.is_kept));
            }
        }
        match found.end {
            End::End => return all,
            End::More => {}
            End::Pending => thread::sleep(Duration::from_millis(1)),
        }
        assert!(started.elapsed() < PATIENCE, "the search does not end");
    }
}

fn number_of(world: &World, record: &Record) -> usize {
    let at = world.starts.binary_search(&record.start);
    at.expect("a record starts there")
}

/// The numbers of those that an export writes.
fn in_order(filtered: &Filtered, world: &World) -> Vec<usize> {
    let mut all = filtered.in_order();
    let mut found = Vec::new();
    while let Some(records) = all.next(&Cancel::new()).expect("it reads") {
        found.extend(records.iter().map(|record| number_of(world, record)));
    }
    found
}

fn numbers(count: &Count) -> (u64, u64, Option<u64>) {
    (count.matched, count.checked, count.total)
}

/// Compares a count with a loop over all records.
#[track_caller]
fn assert_model(filtered: &Filtered, world: &World, test: &dyn RecordTest) {
    let count = wait_until_done(filtered);
    let shown = world.shown(test, &mut Once::default());
    assert_counts(&count, &shown, world.container.extent().span);
}

fn set(number: usize, is_match: bool) -> Act {
    Act::Set(number, text(is_match, 1_000 + number).into_bytes())
}

// ----------------------------------------------------- 1. a pass over changes

#[test]
fn touched_records_are_tested_as_they_look() {
    let (cut, _) = file(20, |number| [2, 5, 9].contains(&number));
    let mut world = world(&cut);
    world.act([
        set(3, true),
        set(5, false),
        Act::Delete(2),
        Act::Delete(7),
        Act::Insert(Some(0), b"\"x\"".to_vec()),
        Act::Insert(None, b"\"a\"".to_vec()),
        // A broken one that matches.
        Act::Insert(Some(19), b"{x".to_vec()),
        Act::Set(17, b"[x".to_vec()),
    ]);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(Notes::default());
    let filtered = open_over(&passes, &world, &test);
    let count = wait_until_done(&filtered);
    // 3, 9, 17 and two new ones. 20 records, 2 deleted, 3 new.
    assert_eq!(numbers(&count), (5, 21, Some(21)));
    assert_eq!((count.broken, count.too_large), (2, 0));
    assert!((count.share - 1.0).abs() < 1e-9);
    // The filter was applied after the changes, so nothing is kept.
    let expected = [2, 3, 9, 17].map(|number| (number, false));
    assert_eq!(listed(&filtered, &world), expected);
    assert_eq!(in_order(&filtered, &world), [3, 9, 17]);
    assert_model(&filtered, &world, &Notes::default());
}

/// The skipping of texts knows only the file.
#[test]
fn skipping_never_hides_an_edit() {
    let (cut, _) = file(40, |_| false);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(ByCondition(
        bigjson_core::cond::compile("\"needle\"").expect("it compiles"),
    ));
    let notes = Arc::new(Notes::default());
    // Whatever it says of the text, an edited record is tested.
    notes.passes_over.store(true, Ordering::SeqCst);
    let before = (
        open_over(&passes, &world, &test),
        Passes::new(),
        world.laid(),
    );
    assert_eq!(wait_until_done(&before.0).matched, 0);
    let change = world.act([Act::Set(11, b"\"the needle x\"".to_vec())]);
    // By a new pass, and by one that goes on.
    let _more = workers(&before.1, 1);
    for filtered in [
        follow(&before.0, &change),
        open_over(&before.1, &world, &notes),
    ] {
        assert_eq!(wait_until_done(&filtered).matched, 1);
        assert_eq!(listed(&filtered, &world), [(11, false)]);
    }
    assert_eq!(notes.take(), ["\"the needle x\""]);
}

/// Knows what each record of the file is without reading it.
struct FromAnIndex {
    test: Arc<Notes>,
    starts: Arc<Vec<u64>>,
    matches: fn(usize) -> bool,
}

impl RecordTest for FromAnIndex {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.test.test(record, cancel)
    }

    fn needs_number(&self) -> bool {
        false
    }

    fn whole_chunk(
        &self,
        _: &dyn Container,
        chunk: &Chunk,
        _: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        let mut answered = Answered::default();
        let (mut matches, mut all) = (0, 0);
        for (number, &start) in self.starts.iter().enumerate() {
            if chunk.span.contains(start) {
                let bit = 1 << answered.starts.len();
                all |= bit;
                matches |= if (self.matches)(number) { bit } else { 0 };
                answered.starts.push(start);
            }
        }
        answered.records = answered.starts.len() as u32;
        answered.matches = vec![matches];
        answered.open = vec![0];
        answered.valid = vec![all];
        Ok(Some(answered))
    }
}

#[test]
fn an_index_answers_for_the_rest() {
    let matches = |number: usize| number.is_multiple_of(3);
    let (cut, reads) = file(200, matches);
    let mut world = world(&cut);
    // Their texts are those of the file, so they are read there. One matches.
    let touched = [30, 31, 150];
    world.act(touched.map(Act::Delete));
    world.act([Act::Insert(Some(4), b"\"x\"".to_vec())]);
    let test = Arc::new(FromAnIndex {
        test: Arc::default(),
        starts: Arc::clone(&world.starts),
        matches,
    });
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    reads.take();
    let with = open_over(&passes, &world, &test);
    let found = wait_until_done(&with);
    let expected: Vec<(u64, usize)> = touched
        .map(|number| (world.starts[number], text(false, number).len()))
        .into();
    assert_eq!(reads.take(), expected);
    assert!((found.from_index - 1.0).abs() < 1e-9);
    let plain = Passes::new();
    let _more = workers(&plain, 2);
    let without = open_over(&plain, &world, &Arc::new(Notes::default()));
    let mut expected = wait_until_done(&without);
    (expected.elapsed, expected.from_index) = (found.elapsed, found.from_index);
    assert_eq!(found, expected);
    assert_eq!(listed(&with, &world), listed(&without, &world));
    // An edit does not ask the index again, and reads one more.
    reads.take();
    let change = world.act([Act::Delete(60)]);
    let after = follow(&with, &change);
    let count = wait_until_done(&after);
    assert_eq!(count.matched, found.matched - 1);
    assert!((count.from_index - 1.0).abs() < 1e-9);
    let read = (world.starts[60], text(true, 60).len());
    assert_eq!(reads.take(), [read]);
}

/// The filter is applied over an edit that matches, and the edit is taken back before a
/// thread works. An index knows the record as it is in the file, and not that it is kept.
#[test]
fn an_index_does_not_hide_what_is_kept() {
    let matches = |number: usize| number.is_multiple_of(10);
    let (cut, _) = file(80, matches);
    let mut world = world(&cut);
    let start = world.state.clone();
    world.act([set(33, true)]);
    let test = Arc::new(FromAnIndex {
        test: Arc::default(),
        starts: Arc::clone(&world.starts),
        matches,
    });
    let passes = Passes::new();
    let first = open_over(&passes, &world, &test);
    let second = follow(&first, &world.go_to(start));
    let _workers = workers(&passes, 2);
    assert_eq!(wait_until_done(&second).matched, 8);
    let expected = [0, 10, 20, 30, 33, 40, 50, 60, 70].map(|number| (number, number == 33));
    assert_eq!(listed(&second, &world), expected);
}

#[test]
fn every_record_is_asked_in_one_place() {
    let (cut, _) = file(16, |_| true);
    let mut world = world(&cut);
    world.act([
        set(3, false),
        Act::Delete(4),
        Act::Insert(Some(7), b"\"new\"".to_vec()),
    ]);
    let passes = Passes::new();
    let test = Arc::new(Notes::default());
    let mut all: Vec<String> = (0..16).map(|number| text(true, number)).collect();
    all[3] = text(false, 1_003);
    all.push("\"new\"".to_owned());
    let sorted = |all: &[String]| {
        let mut all = all.to_vec();
        all.sort_unstable();
        all
    };
    let first = open_over(&passes, &world, &test);
    // Nobody has tested anything when this change comes. The old text tells whether the
    // record is kept, so the next pass gives it as well.
    let change = world.act([set(9, false)]);
    let second = follow(&first, &change);
    drop(first);
    let _workers = workers(&passes, 2);
    wait_until_done(&second);
    let old = std::mem::replace(&mut all[9], text(false, 1_009));
    assert_eq!(test.take(), sorted(&[all.clone(), vec![old]].concat()));
    // And then only what is edited.
    let change = world.act([set(10, true), Act::SetNew(0, b"\"newer\"".to_vec())]);
    let third = follow(&second, &change);
    wait_until_done(&third);
    assert_eq!(test.take(), ["\"newer\"".to_owned(), text(true, 1_010)]);
    assert_model(&third, &world, &Notes::default());
}

/// Steps come faster than the pass. What is taken out of the numbers is what was put in, and
/// not what stood there just before.
#[test]
fn the_old_text_is_the_one_that_was_counted() {
    // More broken matches in the chunk than places are kept for, so the text must tell.
    let broken = |number: usize| if number < 10 { "x\n" } else { "\"x\"\n" };
    let bytes: String = (0..12).map(broken).collect();
    let cut = Arc::new(Cut::new(lines(bytes), 12));
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(Notes::default());
    let mut view = open_over(&passes, &world, &test);
    let count = wait_until_done(&view);
    assert_eq!((count.matched, count.broken), (12, 10));
    test.take();
    world.take_asked();
    test.shut();
    for step in [
        vec![Act::Set(3, b"\"x one\"".to_vec())],
        vec![
            Act::Set(5, b"\"a\"".to_vec()),
            Act::Set(3, b"x two".to_vec()),
        ],
        vec![Act::Set(3, b"\"x three\"".to_vec())],
    ] {
        let change = world.act(step);
        view = follow(&view, &change);
        test.wait_for_one();
    }
    // The records of the first moment are in the numbers until then.
    let count = view.count();
    assert!(!count.done);
    assert_eq!((count.matched, count.broken), (12, 10));
    world.take_asked();
    test.open();
    let count = wait_until_done(&view);
    assert_eq!((count.matched, count.broken), (11, 8));
    assert_eq!(test.take(), ["\"a\"", "\"x three\""]);
    assert_model(&view, &world, &Notes::default());
    let asked = world.take_asked();
    let of_old = |number: usize| asked.contains(&(0, world.starts[number]));
    assert!(of_old(5), "{asked:?}");
    let between = asked.iter().filter(|(rev, _)| [1, 2].contains(rev));
    assert_eq!(between.count(), 0, "{asked:?}");
}

#[test]
fn a_deleted_match_is_listed_and_not_counted() {
    let (cut, _) = file(30, |number| number % 10 == 1);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let test = Arc::new(Notes::default());
    let before = open_over(&passes, &world, &test);
    wait_until_done(&before);
    let after = follow(&before, &world.act([Act::Delete(11), Act::Delete(12)]));
    assert_eq!(numbers(&wait_until_done(&after)), (2, 28, Some(28)));
    let expected = [1, 11, 21].map(|number| (number, false));
    assert_eq!(listed(&after, &world), expected);
    assert_eq!(in_order(&after, &world), [1, 21]);
}

/// Inserted and deleted records before it do not move the number of a line.
#[test]
fn the_number_of_a_changed_line_is_known() {
    let (cut, _) = file(40, |_| false);
    let mut world = world(&cut);
    world.act([
        Act::Insert(None, b"1".to_vec()),
        Act::Delete(0),
        set(17, true),
    ]);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(ByCondition(
        bigjson_core::cond::compile("$line == 18 or $line == 30").expect("it compiles"),
    ));
    let first = open_over(&passes, &world, &test);
    wait_until_done(&first);
    assert_eq!(listed(&first, &world), [(17, false), (29, false)]);
    // A new one has none, so it cannot match.
    let change = world.act([
        set(29, true),
        set(18, true),
        Act::Insert(Some(3), b"1".to_vec()),
    ]);
    let second = follow(&first, &change);
    assert_eq!(numbers(&wait_until_done(&second)), (2, 41, Some(41)));
    assert_eq!(listed(&second, &world), [(17, false), (29, false)]);
}

#[test]
fn a_renamed_member_has_its_new_name() {
    let members = (0..40).map(|number| format!("\"k\\u0065y{number}\": {number}"));
    let text = format!("{{{}}}", members.collect::<Vec<_>>().join(", "));
    let cut = Arc::new(Cut::new(document(text), IN_A_CHUNK));
    let mut world = world(&cut);
    world.act([Act::Rename(3, "other".to_owned())]);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let condition = "$key == \"key7\" or $key == \"other\" or . == 100";
    let test = Arc::new(ByCondition(
        bigjson_core::cond::compile(condition).expect("it compiles"),
    ));
    let first = open_over(&passes, &world, &test);
    wait_until_done(&first);
    assert_eq!(listed(&first, &world), [(3, false), (7, false)]);
    // One by one, and so many that the chunk is walked. The value of 7 is another one, and
    // it has its name still.
    let few = world.act([
        Act::Set(7, b"1".to_vec()),
        Act::Rename(3, "third".to_owned()),
        Act::Rename(20, "other".to_owned()),
    ]);
    let second = follow(&first, &few);
    wait_until_done(&second);
    let expected = [(3, true), (7, false), (20, false)];
    assert_eq!(listed(&second, &world), expected);
}

/// The search of the page as a test of a pass.
fn search_for(text: &str) -> Arc<ByCondition> {
    let link = Link {
        text,
        is_rest: false,
        is_search: true,
        search_in: None,
    };
    Arc::new(ByCondition(compile_chain(&[link]).expect("it compiles")))
}

/// `{"meta": {…}, "records": [ … ]}` with a large list is a usual file. A pending name counts
/// as that in the file does, also for a value that nobody reads.
#[test]
fn a_search_finds_a_member_by_its_key() {
    let large = "7".repeat((TESTED_RECORD_MAX_BYTES + 1) as usize);
    let text = format!(
        r#"{{"meta": {{"by": "records"}}, "r\u0065cords": {large}, "": "x", "Others": {large}, "last": 1}}"#
    );
    let mut world = World::new(&document(text));
    // What matches, how many of them are too large to read, and how many nobody can tell.
    let check = |world: &World, of_name: &str, expected: &[(&str, &[usize], u64, u64)]| {
        for &(text, matches, large, too_large) in expected {
            let name = format!("{text} {of_name}");
            let passes = Passes::new();
            let _workers = workers(&passes, 2);
            let view = open_over(&passes, world, &search_for(text));
            let count = wait_until_done(&view);
            assert_eq!(
                (count.matched, count.large, count.too_large),
                (matches.len() as u64, large, too_large),
                "{name}"
            );
            let found: Vec<usize> = listed(&view, world).iter().map(|one| one.0).collect();
            assert_eq!(found, matches, "{name}");
        }
    };
    check(
        &world,
        "in the file",
        &[
            ("RECORDS", &[0, 1], 1, 1),
            ("others", &[3], 1, 1),
            ("LAST", &[4], 0, 2),
            ("x", &[2], 0, 2),
            ("nowhere", &[], 0, 2),
        ],
    );
    world.act([
        Act::Rename(1, "Lines".to_owned()),
        Act::Rename(4, "lines too".to_owned()),
    ]);
    check(
        &world,
        "with new names",
        &[
            ("RECORDS", &[0], 0, 2),
            ("LINES", &[1, 4], 1, 1),
            ("last", &[], 0, 2),
        ],
    );
}

/// A member that a search names by its key, before and after a new name.
#[test]
fn a_search_in_one_member_follows_the_changes() {
    let mut world = World::new(&document(
        r#"{"a": {"x": "red"}, "b": {"x": "red"}, "a": {"y": "RED"}, "c": 1}"#.to_owned(),
    ));
    let found = |world: &World, search_in, text| {
        let link = Link {
            text,
            is_rest: false,
            is_search: true,
            search_in: Some(search_in),
        };
        let test = Arc::new(ByCondition(compile_chain(&[link]).expect("it compiles")));
        let passes = Passes::new();
        let _workers = workers(&passes, 2);
        let view = open_over(&passes, world, &test);
        wait_until_done(&view);
        let listed = listed(&view, world);
        listed.iter().map(|one| one.0).collect::<Vec<_>>()
    };
    let (a, b) = (SearchIn::Key("a"), SearchIn::Key("b"));
    let x = SearchIn::Path("x");
    // Both members with the name.
    assert_eq!(found(&world, a, "red"), [0, 2]);
    assert_eq!(found(&world, b, "red"), [1]);
    assert_eq!(found(&world, x, "red"), [0, 1]);
    world.act([Act::Rename(1, "a".to_owned())]);
    assert_eq!(found(&world, a, "red"), [0, 1, 2]);
    assert_eq!(found(&world, b, "red"), [0; 0]);
    assert_eq!(found(&world, x, "red"), [0, 1]);
}

/// More than 64 records of one chunk are read in one walk.
#[test]
fn a_chunk_with_many_changes_is_walked() {
    for is_object in [false, true] {
        let value = |number: usize| text(number.is_multiple_of(2), number);
        let text = if is_object {
            let members = (0..300).map(|number| format!("\"key{number}\":{}", value(number)));
            format!("{{{}}}", members.collect::<Vec<_>>().join(","))
        } else {
            format!("[{}]", (0..300).map(value).collect::<Vec<_>>().join(","))
        };
        let cut = Arc::new(Cut::new(document(text), 150));
        let mut world = world(&cut);
        let passes = Passes::new();
        let _workers = workers(&passes, 2);
        let test = Arc::new(Notes::default());
        let first = open_over(&passes, &world, &test);
        wait_until_done(&first);
        lock(&cut.walked).clear();
        test.take();
        let change = world.act((10..110).map(|number| set(number, number.is_multiple_of(3))));
        let second = follow(&first, &change);
        wait_until_done(&second);
        assert_eq!(*lock(&cut.walked), [0]);
        assert_eq!(test.take().len(), 100);
        assert_model(&second, &world, &Notes::default());
        let is_listed = |&number: &usize| {
            number.is_multiple_of(2) || ((10..110).contains(&number) && number.is_multiple_of(3))
        };
        let expected: Vec<usize> = (0..300).filter(is_listed).collect();
        let found = listed(&second, &world);
        assert!(found.iter().map(|one| one.0).eq(expected));
        let is_kept = |number: usize| (10..110).contains(&number) && !number.is_multiple_of(3);
        assert!(found.iter().all(|&(number, kept)| kept == is_kept(number)));
    }
}

/// A member whose name is above 16 MiB is not read, whatever its value is by now.
#[test]
fn a_member_with_a_long_name_is_not_read() {
    let name = "n".repeat((16 * MIB) as usize + 1);
    let container = document(format!("{{\"{name}\":1,\"b\":2}}"));
    let mut world = World::new(&container);
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let test = Arc::new(ByCondition(
        bigjson_core::cond::compile(". == 5").expect("it compiles"),
    ));
    let first = open_over(&passes, &world, &test);
    let count = wait_until_done(&first);
    assert_eq!((count.matched, count.too_large), (0, 1));
    let second = follow(&first, &world.act([Act::Set(0, b"5".to_vec())]));
    let new = Passes::new();
    let _more = workers(&new, 1);
    for view in [&second, &open_over(&new, &world, &test)] {
        let count = wait_until_done(view);
        assert_eq!((count.matched, count.too_large), (0, 1));
    }
    // With a short one it is read like any other.
    let third = follow(&second, &world.act([Act::Rename(0, "a".to_owned())]));
    let count = wait_until_done(&third);
    assert_eq!((count.matched, count.too_large), (1, 0));
}

/// Edits can make a new record so large, although it was inserted small.
#[test]
fn a_new_record_above_the_limit_is_too_large() {
    let (cut, _) = file(4, |_| false);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let test = Arc::new(ByCondition(
        bigjson_core::cond::compile(". is string").expect("it compiles"),
    ));
    let mut view = open_over(&passes, &world, &test);
    let text = |bytes: u64| format!("\"{}\"", "n".repeat(bytes as usize - 2)).into_bytes();
    for (act, expected) in [
        (Act::Insert(None, text(TESTED_RECORD_MAX_BYTES)), (5, 0)),
        (Act::SetNew(0, text(TESTED_RECORD_MAX_BYTES + 1)), (4, 1)),
    ] {
        view = follow(&view, &world.act([act]));
        let count = wait_until_done(&view);
        assert_eq!((count.matched, count.too_large), expected);
    }
}

/// The matches that are too large to be read are counted as they look now.
#[test]
fn matches_above_the_limit_are_counted() {
    let (cut, _) = file(4, |_| false);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let test = Arc::new(ByCondition(
        bigjson_core::cond::compile("$bytes > 20").expect("it compiles"),
    ));
    let mut view = open_over(&passes, &world, &test);
    let text = |bytes: u64| format!("\"{}\"", "n".repeat(bytes as usize - 2)).into_bytes();
    let (fits, above) = (TESTED_RECORD_MAX_BYTES, TESTED_RECORD_MAX_BYTES + 1);
    for (acts, expected) in [
        (vec![Act::Set(1, text(fits))], (1, 0)),
        (vec![Act::Set(2, text(above))], (2, 1)),
        (vec![Act::Set(1, text(above))], (2, 2)),
        (vec![Act::Set(2, text(30))], (2, 1)),
        (vec![Act::Delete(1)], (1, 0)),
        (vec![Act::Restore(1)], (2, 1)),
        (vec![Act::Insert(None, text(above))], (3, 2)),
        (vec![Act::SetNew(0, text(fits)), Act::Revert(1)], (2, 0)),
    ] {
        view = follow(&view, &world.act(acts));
        let count = wait_until_done(&view);
        assert_eq!((count.matched, count.large), expected);
        let new = Passes::new();
        let _more = workers(&new, 1);
        let count = wait_until_done(&open_over(&new, &world, &test));
        assert_eq!((count.matched, count.large), expected, "a new pass");
    }
}

/// Pending changes with one fault.
struct Faulty {
    inner: Arc<dyn Laid>,
    fault: fn(Look) -> Option<Error>,
}

impl Laid for Faulty {
    fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    fn marks(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
        self.inner.marks(chunk, cancel)
    }

    fn now(&self, record: &Record, look: Look, cancel: &Cancel) -> Result<Option<Now>, Error> {
        let now = self.inner.now(record, look, cancel)?;
        match (self.fault)(look).filter(|_| now.is_some()) {
            Some(error) => Err(error),
            None => Ok(now),
        }
    }

    fn inserted(&self, cancel: &Cancel) -> Result<&[Inserted], Error> {
        self.inner.inserted(cancel)
    }

    fn deleted(&self) -> u64 {
        self.inner.deleted()
    }
}

#[test]
fn a_record_with_too_many_changes_is_too_large() {
    let (cut, _) = file(20, |number| number == 4);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(ByCondition(
        bigjson_core::cond::compile(". contains \"x\" or $bytes == 9").expect("it compiles"),
    ));
    let first = open_over(&passes, &world, &test);
    assert_eq!(wait_until_done(&first).matched, 1);
    let mut change = world.act([
        Act::Set(4, b"\"x\"".to_vec()),
        Act::Set(5, b"\"1234567\"".to_vec()),
    ]);
    change.laid = Arc::new(Faulty {
        inner: change.laid,
        fault: |look| {
            let error = Error::TooLarge { bytes: 2, limit: 1 };
            (look == Look::Whole).then_some(error)
        },
    });
    let new = Passes::new();
    let _more = workers(&new, 1);
    let second = follow(&first, &change);
    for filtered in [
        &second,
        &open_laid(&new, &world, &test, Arc::clone(&change.laid)),
    ] {
        let count = wait_until_done(filtered);
        // The size of the second one is known.
        assert_eq!((count.matched, count.too_large), (1, 1));
        assert_eq!(filtered.freeze().expect("it is done").count(), 1);
    }
    // It was only a state in between.
    let third = follow(&second, &world.act([Act::Revert(4), Act::Revert(5)]));
    let count = wait_until_done(&third);
    assert_eq!((count.matched, count.too_large), (1, 0));
}

#[test]
fn a_change_that_cannot_be_read_ends_the_pass() {
    let (cut, _) = file(20, |_| false);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let first = open_over(&passes, &world, &Arc::new(Notes::default()));
    wait_until_done(&first);
    let mut change = world.act([set(4, true)]);
    change.laid = Arc::new(Faulty {
        inner: change.laid,
        fault: |_| Some(Error::Changed),
    });
    let second = follow(&first, &change);
    wait_until("the failure", || second.failure().is_some());
    // The next one does not know what the records are either.
    let third = follow(&second, &world.act([set(4, false)]));
    for failed in [&second, &third] {
        let failure = failed.failure().expect("it has failed");
        assert_eq!(failure.code(), ErrorCode::Changed);
        assert!(!failed.count().done);
        assert!(failed.freeze().is_none());
    }
    assert!(first.failure().is_none());
}

/// Counts who has a long text in memory, and holds them until nobody comes any more.
#[derive(Default)]
struct LongOnes {
    inside: AtomicUsize,
    most: AtomicUsize,
}

impl RecordTest for LongOnes {
    fn test(&self, record: &Candidate<'_>, _: &Cancel) -> Result<Verdict, Error> {
        let text = record.text.expect("it is read");
        if text.len() as u64 > MIB {
            let now = self.inside.fetch_add(1, Ordering::SeqCst) + 1;
            self.most.fetch_max(now, Ordering::SeqCst);
            // Longer than a thread needs to come with the next one.
            thread::sleep(Duration::from_millis(30));
            self.inside.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(Verdict {
            truth: (text.get(1) == Some(&b'x')).into(),
            valid: Some(true),
        })
    }

    fn needs_number(&self) -> bool {
        false
    }
}

/// Changed texts are among the few long ones, in whatever way they come: from a long record,
/// from a short one, when a chunk is walked and when a record is picked.
#[test]
fn long_changed_records_have_a_place() {
    let text = |letter: char, mib: u64, more: u64| {
        let length = mib * MIB + more;
        format!("\"{}\"", String::from(letter).repeat(length as usize)).into_bytes()
    };
    for in_file in [10, 3 * MIB, LONG_RECORD_ABOVE_BYTES + 10] {
        let mut bytes = Vec::new();
        for _ in 0..8 {
            bytes.extend(text('a', 0, in_file));
            bytes.push(b'\n');
        }
        let container: Arc<dyn Container> = if in_file == 10 {
            Arc::new(Cut::new(lines(bytes), 1))
        } else {
            lines(bytes)
        };
        let mut world = World::new(&container);
        let change =
            world.act((0..8).map(|at| Act::Set(at, text('x', 1 + 4 * (at as u64 % 2), 9))));
        let new = Passes::new();
        let old = Passes::new();
        let test = Arc::new(LongOnes::default());
        let _workers = (workers(&new, 8), workers(&old, 8));
        let walked = open_over(&new, &world, &test);
        assert_eq!(wait_until_done(&walked).matched, 8);
        let most = test.most.swap(0, Ordering::SeqCst);
        assert!((1..=LONG_RECORDS_AT_ONCE).contains(&most), "{most} at once");
        let mut before = World::new(&container);
        let first = open_over(&old, &before, &test);
        assert_eq!(wait_until_done(&first).matched, 0);
        test.most.store(0, Ordering::SeqCst);
        before.act([]);
        assert_eq!(wait_until_done(&follow(&first, &change)).matched, 8);
        let most = test.most.load(Ordering::SeqCst);
        assert!((1..=LONG_RECORDS_AT_ONCE).contains(&most), "{most} at once");
    }
}

/// An index answers for the chunks, and the changed members in them are walked to.
#[test]
fn long_changed_members_have_a_place() {
    let text = |letter: &str| {
        let length = LONG_RECORD_ABOVE_BYTES as usize + 10;
        format!("\"{}\"", letter.repeat(length))
    };
    // So few members are one chunk, so there are as many files as threads.
    let seed = (0..).find(|&seed| !mixed(seed, 0).is_multiple_of(4));
    let seed = seed.expect("one that answers the only chunk");
    let test = Arc::new(LongOnes::default());
    let passes = Passes::new();
    let views: Vec<Filtered> = (0..8)
        .map(|_| {
            let container = document(format!("{{\"a\":{},\"b\":1}}", text("a")));
            assert_eq!(container.chunks().known, 1);
            let mut world = World::new(&container);
            world.act([Act::Set(0, text("x").into_bytes())]);
            let index = Arc::new(Whole {
                test: Arc::clone(&test) as Arc<dyn RecordTest>,
                seed,
            });
            open_over(&passes, &world, &index)
        })
        .collect();
    let _workers = workers(&passes, 8);
    for view in &views {
        let count = wait_until_done(view);
        assert_eq!(count.matched, 1);
        assert!((count.from_index - 1.0).abs() < 1e-9);
    }
    let most = test.most.load(Ordering::SeqCst);
    assert!((1..=LONG_RECORDS_AT_ONCE).contains(&most), "{most} at once");
}

/// Those who look at a long record wait for each other, up to a limit.
struct Meeting {
    inner: Arc<dyn Laid>,
    long: Vec<u64>,
    there: Arc<(Mutex<usize>, Condvar)>,
}

impl Laid for Meeting {
    fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    fn marks(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
        self.inner.marks(chunk, cancel)
    }

    fn now(&self, record: &Record, look: Look, cancel: &Cancel) -> Result<Option<Now>, Error> {
        if self.long.contains(&record.start) {
            let (there, changed) = &*self.there;
            let mut there = lock(there);
            *there += 1;
            changed.notify_all();
            // When fewer come, the test still ends.
            let limit = Duration::from_secs(5);
            let is_alone = |there: &mut usize| *there < LONG_RECORDS_AT_ONCE;
            drop(changed.wait_timeout_while(there, limit, is_alone));
        }
        self.inner.now(record, look, cancel)
    }

    fn inserted(&self, cancel: &Cancel) -> Result<&[Inserted], Error> {
        self.inner.inserted(cancel)
    }

    fn deleted(&self) -> u64 {
        self.inner.deleted()
    }
}

/// So much differs in each chunk that it is walked, and the walk has a place while it shows
/// the long line. As many threads as there are places come to such a line at one time: if
/// they asked for another place then, all of them would wait for ever.
#[test]
fn a_walk_to_long_changes_asks_for_no_second_place() {
    const SHORT: usize = 100;
    let long = |letter: &str| {
        let length = LONG_RECORD_ABOVE_BYTES as usize + MIB as usize;
        format!("\"{}\"", letter.repeat(length))
    };
    let group = format!("{}{}\n", "\"a\"\n".repeat(SHORT), long("a"));
    let container = lines(group.repeat(8));
    let mut world = World::new(&container);
    let is_long = |number: usize| number % (SHORT + 1) == SHORT;
    let records = world.starts.len();
    let all = |letter: &str| {
        let (short, long) = (format!("\"{letter}\""), long(letter));
        let text = move |number| if is_long(number) { &long } else { &short }.clone();
        (0..records)
            .map(|number| Act::Set(number, text(number).into_bytes()))
            .collect::<Vec<_>>()
    };
    let passes = Passes::new();
    let _workers = workers(&passes, 8);
    let test = Arc::new(LongOnes::default());
    let mut view = open_over(&passes, &world, &test);
    assert_eq!(wait_until_done(&view).matched, 0);
    for (letter, matched) in [("b", 0), ("x", records as u64)] {
        let mut change = world.act(all(letter));
        change.laid = Arc::new(Meeting {
            inner: change.laid,
            long: (0..records)
                .filter(|&number| is_long(number))
                .map(|number| world.starts[number])
                .collect(),
            there: Arc::default(),
        });
        view = follow(&view, &change);
        assert_eq!(wait_until_done(&view).matched, matched);
    }
}

/// A long line whose text has changed is looked at behind the others. Its size is its own all
/// the same, also when it matches no more.
#[test]
fn a_long_change_has_its_own_size() {
    let long = "a".repeat(LONG_RECORD_ABOVE_BYTES as usize / 4 * 3);
    let few = "\"a\"\n".repeat(100);
    let bytes = format!("{few}\"{long}\"\n{few}\"end\"");
    let whole = bytes.len() as u64;
    let container = lines(bytes);
    container.index(&Cancel::new()).expect("it reads");
    let mut world = World::new(&container);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(Notes::default());
    let mut view = open_over(&passes, &world, &test);
    assert_eq!(wait_until_done(&view).matched_bytes, 0);
    let others = whole - long.len() as u64 - 3;
    let long_one = 100;
    for (matches, bytes) in [
        ((0..202).collect::<Vec<_>>(), whole),
        (
            (0..202).filter(|&number| number != long_one).collect(),
            others,
        ),
        (vec![long_one], long.len() as u64 + 3),
        (vec![], 0),
    ] {
        let acts = (0..202).map(|number| set(number, matches.contains(&number)));
        view = follow(&view, &world.act(acts));
        assert_eq!(wait_until_done(&view).matched_bytes, bytes);
        // The same for a pass that has not seen the text before.
        let fresh = Passes::new();
        let _workers = workers(&fresh, 2);
        let scratch = open_over(&fresh, &world, &test);
        assert_eq!(wait_until_done(&scratch).matched_bytes, bytes);
    }
}

// ---------------------------------------------------------- 2. after a change

#[test]
fn one_edit_reads_one_record() {
    let (cut, reads) = file(8_000, |number| number.is_multiple_of(5));
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 3);
    let test = Arc::new(Notes::default());
    let mut view = open_over(&passes, &world, &test);
    let before = wait_until_done(&view);
    assert_eq!(before.matched, 1_600);
    test.take();
    for (act, matched, tested) in [
        (set(4_001, true), 1_601, text(true, 5_001)),
        (Act::Delete(5), 1_600, text(true, 5)),
        (
            Act::Insert(Some(70), b"\"new x\"".to_vec()),
            1_601,
            "\"new x\"".to_owned(),
        ),
    ] {
        reads.take();
        let change = world.act([act]);
        // Whoever asks when there is news gets a count that is done.
        let (next, told) = (Arc::new(OnceLock::new()), Arc::new(Mutex::new(Vec::new())));
        let news = {
            let (next, told) = (Arc::clone(&next), Arc::clone(&told));
            move || {
                let is_done = next.get().map(|next: &Filtered| next.count().done);
                lock(&told).push(is_done);
            }
        };
        let shut = lock(&test.is_shut);
        let after = follow_with(&view, &change, false, Arc::new(news));
        assert!(next.set(after).is_ok());
        let after = next.get().expect("it is there");
        // Meanwhile the numbers are those of before.
        let count = after.count();
        assert!(!count.done && count.share < 1.0);
        drop(shut);
        wait_until("the news", || !lock(&told).is_empty());
        let count = after.count();
        assert!(count.done);
        assert_eq!(count.matched, matched);
        assert!(lock(&told).iter().all(|told| *told == Some(true)));
        assert_eq!(test.take(), [tested]);
        let in_file = reads.take();
        assert!(in_file.len() <= 1, "{in_file:?}");
        assert_model(after, &world, &Notes::default());
        reads.take();
        view = follow(after, &world.act([]));
        wait_until_done(&view);
        assert_eq!((test.take().len(), reads.take().len()), (0, 0));
    }
}

/// Until a thread has looked at a change, the numbers are those of before it. A share of more
/// than all would make no sense.
#[test]
fn no_more_is_checked_than_there_is() {
    let (cut, _) = file(16, |_| true);
    let mut world = world(&cut);
    let passes = Passes::new();
    let workers = workers(&passes, 1);
    let test = Arc::new(Notes::default());
    let first = open_over(&passes, &world, &test);
    wait_until_done(&first);
    // Nobody looks at anything from here on.
    drop(workers);
    let second = follow(&first, &world.act([Act::Delete(1), Act::Delete(9)]));
    let count = second.count();
    assert_eq!(
        (count.checked, count.total, count.done),
        (14, Some(14), false)
    );
}

#[test]
fn one_edit_after_a_large_one() {
    const RECORDS: usize = 100_000;
    let (cut, _) = file(RECORDS, |number| number.is_multiple_of(2));
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 3);
    let test = Arc::new(Notes::default());
    let first = open_over(&passes, &world, &test);
    wait_until_done(&first);
    test.take();
    let all = world.act((0..RECORDS).map(|number| set(number, number.is_multiple_of(4))));
    let bulk = follow(&first, &all);
    let count = wait_until_done(&bulk);
    assert_eq!(count.matched, RECORDS as u64 / 4);
    assert_eq!(test.take().len(), RECORDS);
    let state = world.state.clone();
    let one = follow(&bulk, &world.act([set(777, true)]));
    assert_eq!(wait_until_done(&one).matched, count.matched + 1);
    assert_eq!(test.take(), [text(true, 1_777)]);
    let undone = follow(&one, &world.go_to(state));
    assert_eq!(wait_until_done(&undone).matched, count.matched);
    assert_eq!(test.take(), [text(false, 1_777)]);
}

#[test]
fn an_edit_while_counting() {
    let (cut, _) = file(8_000, |number| number.is_multiple_of(5));
    cut.set_known(10);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 3);
    let test = Arc::new(Notes::default());
    let first = open_over(&passes, &world, &test);
    wait_until("ten chunks", || first.count().checked == 80);
    // One of the first ten chunks, and two later ones. The last one was a match.
    let change = world.act([set(33, true), set(4_001, true), set(6_000, false)]);
    let second = follow(&first, &change);
    drop(first);
    wait_until("the first edit", || second.count().matched == 17);
    cut.set_known(1_000);
    assert_model(&second, &world, &Notes::default());
    let texts = test.take();
    let mut expected: Vec<String> = (0..8_000_usize)
        .map(|number| text(number.is_multiple_of(5), number))
        .collect();
    expected[4_001] = text(true, 5_001);
    // Whether it is kept is told by its old text.
    expected.extend([text(true, 1_033), text(false, 7_000)]);
    expected.sort_unstable();
    assert_eq!(texts, expected);
    assert!(listed(&second, &world).contains(&(6_000, true)));
}

#[test]
fn a_bulk_change_reads_its_set() {
    let (cut, _) = file(8_000, |number| number.is_multiple_of(5));
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 3);
    let test = Arc::new(Notes::default());
    let first = open_over(&passes, &world, &test);
    wait_until_done(&first);
    test.take();
    lock(&cut.walked).clear();
    let chunks = (3..1_000).step_by(10);
    let records = |chunk: usize| 8 * chunk..8 * chunk + 8;
    let change = world.act(chunks.clone().flat_map(records).map(|at| set(at, true)));
    let second = follow(&first, &change);
    assert_model(&second, &world, &Notes::default());
    let looked: BTreeSet<u64> = [&cut.walked, &cut.picked]
        .into_iter()
        .flat_map(|chunks| std::mem::take(&mut *lock(chunks)))
        .collect();
    assert!(looked.into_iter().eq(chunks.map(|chunk| chunk as u64)));
    assert_eq!(test.take().len(), 800);
}

/// An export wants every chunk, and what searches want goes before a count. An edit does not
/// wait for its end.
#[test]
fn an_edit_does_not_wait_for_an_export() {
    let (cut, _) = file(800, |number| number == 0);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let view = open_over(&passes, &world, &Arc::new(Notes::default()));
    wait_until_done(&view);
    let slow = Arc::new(Notes::default());
    slow.shut();
    let (container, news) = (&world.container, Arc::new(|| ()));
    let other = passes.open(container, "slow", slow.clone(), 0, 0, news);
    let _export = other.in_order();
    slow.wait_for_one();
    let view = follow(&view, &world.act([set(1, true)]));
    // The end of the chunk that the only thread has in work, and no more.
    slow.let_through(IN_A_CHUNK);
    assert_eq!(wait_until_done(&view).matched, 2);
    assert_eq!(other.count().checked, 8);
    slow.open();
}

/// One thread catches up with a small change. With a large one all of them have work.
#[test]
fn a_bulk_change_is_work_for_all_threads() {
    let (cut, _) = file(800, |_| false);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 3);
    let test = Arc::new(Notes::default());
    let first = open_over(&passes, &world, &test);
    wait_until_done(&first);
    test.shut();
    // Fewer in each chunk than are read one by one.
    let second = follow(&first, &world.act((0..800).map(|number| set(number, true))));
    test.wait_for_one();
    // The first one has a few of them to do before it leaves the rest to the others.
    test.let_through(100);
    wait_until("all threads at the gate", || {
        test.waiting.load(Ordering::SeqCst) == 3
    });
    test.open();
    assert_eq!(wait_until_done(&second).matched, 800);
}

#[test]
fn what_was_listed_stays() {
    let (cut, _) = file(80, |number| number.is_multiple_of(4));
    // Nobody has looked at the last chunks when the changes come.
    cut.set_known(5);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(Notes::default());
    let first = open_over(&passes, &world, &test);
    wait_until("five chunks", || first.count().checked == 40);
    let second = follow(
        &first,
        &world.act([set(4, false), set(5, false), set(72, false)]),
    );
    let many = (8..32).chain(41..50).map(|number| set(number, false));
    let third = follow(&second, &world.act(many));
    drop((first, second));
    cut.set_known(10);
    let count = wait_until_done(&third);
    let kept: Vec<usize> = listed(&third, &world)
        .iter()
        .filter(|one| one.1)
        .map(|one| one.0)
        .collect();
    assert_eq!(kept, [4, 8, 12, 16, 20, 24, 28, 44, 48, 72]);
    assert_eq!(count.matched, 10);
    assert_model(&third, &world, &Notes::default());
    // The export has none of them.
    assert_eq!(in_order(&third, &world).len(), 10);
}

#[test]
fn kept_ends() {
    let (cut, _) = file(40, |number| number.is_multiple_of(4));
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(Notes::default());
    let first = open_over(&passes, &world, &test);
    wait_until_done(&first);
    let start = world.state.clone();
    let kept = |view: &Filtered, world: &World| -> Vec<usize> {
        wait_until_done(view);
        let listed = listed(view, world);
        listed.iter().filter(|one| one.1).map(|one| one.0).collect()
    };
    let second = follow(
        &first,
        &world.act([set(4, false), set(8, false), set(9, true)]),
    );
    assert_eq!(kept(&second, &world), [4, 8]);
    // It matches again.
    let third = follow(&second, &world.act([set(4, true), set(9, false)]));
    assert_eq!(kept(&third, &world), [8, 9]);
    test.take();
    // Applied again. Nothing is tested again for that.
    let new = open_over(&passes, &world, &test);
    assert!(kept(&new, &world).is_empty());
    assert_eq!(numbers(&new.count()), numbers(&third.count()));
    assert_eq!(kept(&third, &world), [8, 9]);
    assert_eq!(test.take(), Vec::<String>::new());
    // All changes are dropped: 9 is what it was, and not kept.
    let settled = follow_with(&third, &world.go_to(start), true, Arc::new(|| ()));
    assert!(kept(&settled, &world).is_empty());
    assert_model(&settled, &world, &Notes::default());
    // From there on it begins anew.
    let last = follow(&settled, &world.act([set(12, false)]));
    assert_eq!(kept(&last, &world), [12]);
}

/// All changes were dropped, and the next one came before anybody looked.
#[test]
fn what_is_kept_begins_with_the_discard() {
    let (cut, _) = file(40, |number| number.is_multiple_of(4));
    let mut world = world(&cut);
    let passes = Passes::new();
    let start = world.state.clone();
    let gate = Arc::new(Notes::default());
    let _workers = workers(&passes, 1);
    let first = open_over(&passes, &world, &gate);
    wait_until_done(&first);
    let second = follow(
        &first,
        &world.act([set(4, false), set(5, true), set(8, false)]),
    );
    wait_until_done(&second);
    gate.shut();
    let settled = follow_with(&second, &world.go_to(start), true, Arc::new(|| ()));
    gate.wait_for_one();
    // 4 matched after the discard, 5 did not, and 9 never has.
    let last = follow(
        &settled,
        &world.act([set(4, false), set(5, false), set(9, false)]),
    );
    drop((second, settled));
    gate.open();
    wait_until_done(&last);
    let kept = listed(&last, &world);
    let kept: Vec<_> = kept.iter().filter(|one| one.1).map(|one| one.0).collect();
    assert_eq!(kept, [4]);
    assert_model(&last, &world, &Notes::default());
}

#[test]
fn a_deleted_record_is_never_kept() {
    let (cut, _) = file(16, |number| number == 3);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let test = Arc::new(Notes::default());
    let mut view = open_over(&passes, &world, &test);
    wait_until_done(&view);
    for (act, expected) in [
        (set(3, false), vec![(3, true)]),
        (Act::Delete(3), vec![]),
        (set(9, false), vec![]),
        (Act::Restore(3), vec![(3, true)]),
        (Act::Delete(3), vec![]),
        // Deleted, and its text matches again.
        (set(3, true), vec![(3, false)]),
        (Act::Restore(3), vec![(3, false)]),
    ] {
        view = follow(&view, &world.act([act.clone()]));
        wait_until_done(&view);
        assert_eq!(listed(&view, &world), expected, "after {act:?}");
    }
}

#[test]
fn an_export_goes_on_over_the_old_state() {
    let (cut, _) = file(6_000, |_| true);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(Notes::default());
    let laid = world.laid();
    let old_state = Arc::downgrade(&laid);
    let first = open_laid(&passes, &world, &test, laid);
    let mut export = first.in_order();
    let next = |export: &mut bigjson_core::pass::InOrder| {
        let part = export.next(&Cancel::new()).expect("it reads");
        part.map_or(0, |records| records.len())
    };
    let mut count = next(&mut export);
    assert!((1..6_000).contains(&count));
    // One ahead of it stops matching, and one is deleted.
    let second = follow(&first, &world.act([set(5_000, false), Act::Delete(5_001)]));
    drop(first);
    assert_eq!(wait_until_done(&second).matched, 5_998);
    assert!(old_state.upgrade().is_some());
    loop {
        match next(&mut export) {
            0 => break,
            more => count += more,
        }
    }
    assert_eq!(count, 6_000);
    drop(export);
    wait_until("the end of the old pass", || old_state.upgrade().is_none());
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

#[test]
fn growth_and_an_edit() {
    // The last chunk is not full, and what comes goes into it and behind it.
    let line = |number: usize| format!("\"{}{number:01000}\"\n", ["x", "a"][number % 2]);
    let all: Vec<String> = (0..12_000).map(line).collect();
    let bytes = |records: usize| all[..records].concat().into_bytes();
    for edits_first in [true, false] {
        let lines = Arc::new(Lines::new(Arc::new(bytes(6_000)), 0, None));
        let container = Arc::clone(&lines) as Arc<dyn Container>;
        container.index(&Cancel::new()).expect("it reads");
        let mut world = World::new(&container);
        let passes = Passes::new();
        let _workers = workers(&passes, 2);
        let test = Arc::new(Notes::default());
        let mut view = open_over(&passes, &world, &test);
        wait_until_done(&view);
        let mut has_grown = false;
        for grows in [!edits_first, edits_first] {
            if grows {
                grow(&lines, bytes(12_000));
                passes.grown(&container);
                container.index(&Cancel::new()).expect("it reads");
                world.look_again();
                has_grown = true;
            } else {
                let mut acts = vec![set(5_998, false), Act::Delete(5_996), set(1, true)];
                if has_grown {
                    acts.push(set(6_000, false));
                }
                view = follow(&view, &world.act(acts));
            }
            assert_model(&view, &world, &Notes::default());
        }
        let kept: Vec<usize> = listed(&view, &world)
            .iter()
            .filter(|one| one.1)
            .map(|one| one.0)
            .collect();
        let expected: &[usize] = if edits_first {
            &[5_998]
        } else {
            &[5_998, 6_000]
        };
        assert_eq!(kept, expected);
    }
}

/// The file grows while a thread looks at an edit in its last chunk. That one is tested as a
/// whole then, and what is kept is known from before.
#[test]
fn growth_while_an_edit_is_looked_at() {
    let lines = Arc::new(Lines::new(Arc::new(b"\"x0\"\n\"a1\"\n".to_vec()), 0, None));
    let container = Arc::clone(&lines) as Arc<dyn Container>;
    container.index(&Cancel::new()).expect("it reads");
    let mut world = World::new(&container);
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let test = Arc::new(Notes::default());
    let first = open_over(&passes, &world, &test);
    wait_until_done(&first);
    test.take();
    test.shut();
    let second = follow(&first, &world.act([Act::Set(0, b"\"a\"".to_vec())]));
    drop(first);
    test.wait_for_one();
    grow(&lines, b"\"x0\"\n\"a1\"\n\"x2\"\n".to_vec());
    passes.grown(&container);
    test.open();
    container.index(&Cancel::new()).expect("it reads");
    world.look_again();
    assert_model(&second, &world, &Notes::default());
    assert_eq!(listed(&second, &world), [(0, true), (2, false)]);
    assert_eq!(test.take(), ["\"a\"", "\"a\"", "\"a1\"", "\"x2\""]);
}

#[test]
fn two_views_share_a_pass() {
    let (cut, _) = file(80, |number| number.is_multiple_of(4));
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(Notes::default());
    let views = [(); 2].map(|()| open_over(&passes, &world, &test));
    views.iter().for_each(|view| {
        wait_until_done(view);
    });
    assert_eq!(test.take().len(), 80);
    let change = world.act([set(4, false), Act::Insert(Some(1), b"\"x\"".to_vec())]);
    let views = views.map(|view| follow(&view, &change));
    for view in &views {
        assert_model(view, &world, &Notes::default());
    }
    assert_eq!(test.take(), [text(false, 1_004), "\"x\"".to_owned()]);
}

#[test]
fn what_is_kept_belongs_to_the_view() {
    let (cut, _) = file(80, |number| number.is_multiple_of(4));
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(Notes::default());
    let one = open_over(&passes, &world, &test);
    wait_until_done(&one);
    let one = follow(&one, &world.act([set(4, false)]));
    let two = open_over(&passes, &world, &test);
    let change = world.act([set(8, false)]);
    let (one, two) = (follow(&one, &change), follow(&two, &change));
    let kept = |view: &Filtered| {
        assert_model(view, &world, &Notes::default());
        let listed = listed(view, &world);
        let kept = listed.iter().filter(|one| one.1).map(|one| one.0);
        kept.collect::<Vec<_>>()
    };
    assert_eq!((kept(&one), kept(&two)), (vec![4, 8], vec![8]));
}

#[test]
fn a_stopped_count_stays_stopped() {
    let (cut, _) = file(800, |number| number.is_multiple_of(4));
    cut.set_known(10);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(Notes::default());
    let first = open_over(&passes, &world, &test);
    wait_until("ten chunks", || first.count().checked == 80);
    first.stop_counting();
    cut.set_known(100);
    let mut view = follow(&first, &world.act([set(4, false)]));
    // What was counted is put right, one by one and when much differs.
    wait_until("the edit", || view.count().matched == 19);
    view = follow(&view, &world.act((0..80).map(|number| set(number, true))));
    wait_until("the bulk change", || view.count().matched == 80);
    let count = view.count();
    assert_eq!((count.checked, count.done), (80, false));
    assert!(view.freeze().is_none());
    // Another count begins only now, so the threads had time for a chunk of the first.
    let other = passes.open(
        &world.container,
        "another",
        Arc::new(Notes::default()),
        0,
        0,
        Arc::new(|| ()),
    );
    wait_until_done(&other);
    assert_eq!(view.count().checked, 80);
    // A window still finds its records.
    assert_eq!(listed(&view, &world).len(), 80 + 180);
}

#[test]
fn new_records_are_not_tested_twice() {
    let (cut, _) = file(8, |_| false);
    let mut world = world(&cut);
    let new = |number: usize| format!("\"new x{number:03}\"").into_bytes();
    world.act((0..100).map(|number| Act::Insert(Some(3), new(number))));
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let test = Arc::new(Notes::default());
    let first = open_over(&passes, &world, &test);
    assert_eq!(numbers(&wait_until_done(&first)), (100, 108, Some(108)));
    assert_eq!(test.take().len(), 108);
    let second = follow(
        &first,
        &world.act([Act::SetNew(5, b"\"other\"".to_vec()), Act::DropNew(6)]),
    );
    let count = wait_until_done(&second);
    assert_eq!(numbers(&count), (98, 107, Some(107)));
    assert_eq!(count.density.iter().sum::<u64>(), 98);
    assert_eq!(test.take(), ["\"other\""]);
}

/// The same with the list of changes in the place of the map: single changes, undo, redo and
/// a discard, over lines of which one is longer than a chunk.
#[test]
fn the_list_of_changes_leads_a_view() {
    let line = |number: usize| {
        let filler = if number == 900 { 5 << 20 } else { 2_000 };
        let letter = if number.is_multiple_of(3) { "x" } else { "a" };
        let filler = "-".repeat(filler);
        format!("{{\"k\":\"{letter}\",\"n\":{number},\"long\":\"{filler}\"}}\n")
    };
    let bytes = (0..2_500).map(line).collect::<String>().into_bytes();
    let file: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(bytes), 0, None));
    file.index(&Cancel::new()).expect("it reads");
    assert!(file.chunks().known > 2);
    let place = changes::Place {
        path: ContainerPath::File,
        container: Arc::clone(&file),
    };
    let starts: Vec<u64> = all_records(&*file).iter().map(|one| one.start).collect();
    let mut list = Changes::new(Arc::clone(&file), FileKind::Jsonl);
    let passes = Passes::new();
    let _workers = workers(&passes, 3);
    let test = ByCondition::of("k == \"x\"");
    let question = |rev, laid| Question {
        name: "the test",
        test: Arc::clone(&test),
        laid,
        rev,
        focus: 0,
    };
    let news = || Arc::new(|| ()) as Arc<dyn Fn() + Send + Sync>;
    let laid = list.overlay().over(&place);
    let mut view = passes.open_over(&file, question(0, laid), news());
    wait_until_done(&view);
    let set = |text: &str| NewChange::Set {
        path: vec![PathStep::Key("k".to_owned())],
        text: format!("\"{text}\""),
    };
    let mut steps = Vec::new();
    // The records around the long one, and the ones at the ends.
    for (at, number) in [899, 900, 901, 0, 2_499, 1_700, 902]
        .into_iter()
        .enumerate()
    {
        let new = [set("x"), set("a"), NewChange::Delete, NewChange::Duplicate];
        let insert = NewChange::Insert {
            text: "{\"k\":\"x\"}".to_owned(),
        };
        steps.extend([(number, new[at % 4].clone()), (number + 3, insert)]);
        steps.push((number + 1, new[(at + 1) % 4].clone()));
    }
    let mut steps: Vec<Step> = steps
        .into_iter()
        .map(|(number, change)| Step::Add {
            at: place.clone(),
            record: Some(RecordId::File(starts[number % starts.len()])),
            change,
        })
        .collect();
    steps.extend([Step::Undo, Step::Undo, Step::Redo, Step::Revert(3)]);
    steps.extend([Step::Discard, Step::Undo, Step::Redo]);
    let mut refused = 0;
    for (step, rev) in steps.into_iter().zip(1..) {
        let before = list.overlay();
        let is_settled = matches!(step, Step::Discard);
        match list.prepare(step, &Cancel::new()) {
            Ok(prepared) => drop(list.apply(prepared)),
            // A record that was deleted is not edited.
            Err(_) => refused += 1,
        }
        let now = list.overlay();
        let differs = now.differs_from(&before, &place);
        let laid = now.over(&place);
        view = view.after_change(Arc::clone(&laid), differs, rev, is_settled, news());
        let found = wait_until_done(&view);
        let fresh = Passes::new();
        let _workers = workers(&fresh, 3);
        let scratch = fresh.open_over(&file, question(rev, laid), news());
        let expected = wait_until_done(&scratch);
        let expected = Count {
            elapsed: found.elapsed,
            ..expected
        };
        assert_eq!(found, expected, "after step {rev}");
        let set = view.freeze().expect("the count is done");
        assert_eq!(Some(set), scratch.freeze());
    }
    assert!(refused < 4, "{refused} steps were refused");
}

// ------------------------------------------------------------ 3. frozen sets

/// Matches exactly when a condition does not say true, as the rest of a stage.
struct Rest(ByCondition);

impl RecordTest for Rest {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        let verdict = self.0.test(record, cancel)?;
        Ok(Verdict {
            truth: (!verdict.truth.is_true()).into(),
            ..verdict
        })
    }

    fn needs_number(&self) -> bool {
        self.0.needs_number()
    }
}

/// Fits as a kind of violation would: it says for each record what no condition says.
struct OddLength;

impl RecordTest for OddLength {
    fn test(&self, record: &Candidate<'_>, _: &Cancel) -> Result<Verdict, Error> {
        Ok(Verdict {
            truth: match record.text {
                Some(text) => (text.len() % 2 == 1).into(),
                None => Truth::Unknown,
            },
            valid: None,
        })
    }

    fn needs_number(&self) -> bool {
        false
    }
}

#[test]
fn a_set_of_any_test() {
    let (cut, _) = file(100, |number| number.is_multiple_of(3));
    let mut world = world(&cut);
    let condition = |text| ByCondition(bigjson_core::cond::compile(text).expect("it compiles"));
    let tests: [Arc<dyn RecordTest>; 4] = [
        Arc::new(OddLength),
        Arc::new(condition(". contains \"x\"")),
        Arc::new(condition(". contains \"x\" and $line > 50")),
        Arc::new(Rest(condition(". contains \"x\""))),
    ];
    let change = world.act([
        set(3, false),
        set(4, true),
        Act::Delete(6),
        Act::Delete(7),
        Act::Set(20, b"{".to_vec()),
        Act::Insert(Some(9), b"\"x\"".to_vec()),
        Act::Insert(Some(9), b"\"aa\"".to_vec()),
    ]);
    drop(change);
    for (test, name) in tests.into_iter().zip(["odd", "condition", "stage", "rest"]) {
        let passes = Passes::new();
        let _workers = workers(&passes, 2);
        let question = Question {
            name,
            test: Arc::clone(&test),
            laid: world.laid(),
            rev: 1,
            focus: 0,
        };
        let view = passes.open_over(&world.container, question, Arc::new(|| ()));
        let count = wait_until_done(&view);
        assert!(count.matched > 0);
        let set = view.freeze().expect("the count is done");
        assert_eq!(set.count(), count.matched, "{name}");
        assert_model(&view, &world, &*test);
    }
}

/// The file has grown, and nobody has told the passes yet.
#[test]
fn a_set_is_of_the_file_that_was_counted() {
    let lines = Arc::new(Lines::new(Arc::new(b"\"x\"\n".to_vec()), 0, None));
    let container = Arc::clone(&lines) as Arc<dyn Container>;
    let world = World::new(&container);
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let view = open_over(&passes, &world, &Arc::new(Notes::default()));
    wait_until_done(&view);
    assert!(view.freeze().is_some());
    grow(&lines, b"\"x\"\n\"x\"\n".to_vec());
    assert!(view.freeze().is_none());
    passes.grown(&container);
    wait_until_done(&view);
    assert_eq!(view.freeze().expect("it is done").count(), 2);
}

#[test]
fn a_set_waits_for_the_count() {
    let (cut, _) = file(80, |_| true);
    cut.set_known(9);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(Notes::default());
    let view = open_over(&passes, &world, &test);
    wait_until("nine chunks", || view.count().checked == 72);
    assert!(view.freeze().is_none(), "one chunk is missing");
    view.stop_counting();
    cut.set_known(10);
    assert!(!view.count().done);
    assert!(view.freeze().is_none(), "the count was stopped");
    let view = open_over(&passes, &world, &test);
    wait_until_done(&view);
    assert_eq!(view.freeze().expect("it is done").count(), 80);
    // Nobody has looked at the change.
    test.shut();
    let next = follow(&view, &world.act([set(1, false)]));
    test.wait_for_one();
    assert!(next.freeze().is_none(), "a change is not looked at");
    test.open();
    wait_until_done(&next);
    assert_eq!(next.freeze().expect("it is done").count(), 79);
    // The one before is about another moment, and it still knows it.
    assert_eq!(view.freeze().expect("it is done").count(), 80);
    passes.forget(&world.container);
    assert!(next.freeze().is_none(), "the pass has failed");
}

/// A value of this process in bytes. Only Linux tells it in this way.
fn memory(name: &str) -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with(name))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(1_024 * kib)
}

/// 3,000,000 matches of 3,000,000 take less than 1 MiB. The memory is that of a process of
/// its own: the other tests take and give back theirs at any time.
#[test]
fn a_set_is_small() {
    const ALONE: &str = "BIGJSON_TEST_ALONE";
    const RECORDS: u64 = 3_000_000;
    const SETS: u64 = 64;
    if env::var_os(ALONE).is_none() {
        let own = env::current_exe().expect("this program");
        let mut own = std::process::Command::new(own);
        let own = own.args(["--exact", "a_set_is_small"]).env(ALONE, "1");
        let output = own.output().expect("it runs");
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{said}");
        assert!(said.contains("1 passed"), "{said}");
        return;
    }
    // All of them, and every second one, for which one bit each is needed.
    for (text, bits) in [("1\n1\n", 0), ("1\n2\n", RECORDS / 8)] {
        let bytes = text.repeat(RECORDS as usize / 2).into_bytes();
        let container: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(bytes), 0, None));
        let passes = Passes::new();
        let _workers = workers(&passes, 3);
        let view = pass_support::open(&passes, &container, ". == 1");
        // Beside many other tests this many records take their time.
        let count = wait_until_done_within(&view, 10 * PATIENCE);
        assert_eq!(count.checked, RECORDS);
        let before = memory("VmRSS:");
        let sets: Vec<_> = (0..SETS)
            .map(|_| view.freeze().expect("the count is done"))
            .collect();
        for set in &sets {
            assert_eq!(set.count(), count.matched);
            assert!(
                (bits..bits + 1_024).contains(&set.bytes()),
                "{}",
                set.bytes()
            );
        }
        if let (Some(before), Some(after)) = (before, memory("VmRSS:")) {
            let each = after.saturating_sub(before) / SETS;
            assert!(each < MIB, "{each} bytes each");
            assert!(each >= bits / 2, "{each} bytes each: this measures nothing");
        }
    }
}

/// The steps of a world are what a view is told, so the tests can be believed.
#[test]
fn a_step_names_what_it_changes() {
    let (cut, _) = file(20, |_| false);
    let mut world = world(&cut);
    let Change { laid, differs, rev } = world.act([set(9, true), Act::Delete(10)]);
    let chunk = cut.chunk(1).expect("it is known");
    let cancel = Cancel::new();
    let bits = differs.in_chunk(&chunk, &cancel).expect("it reads nothing");
    assert_eq!(bits.expect("two").as_slice(), [0b110]);
    let marks = laid.marks(&chunk, &cancel).expect("it reads nothing");
    let marks = marks.expect("two");
    assert_eq!((marks.touched[0], marks.deleted[0], rev), (0b110, 0b100, 1));
}

// ------------------------------------------------------------------- 6. kinds

/// The kind of a text is its first digit, and that of one with an `x` is 100, too.
fn kinds_of(text: &[u8]) -> Vec<u32> {
    let digit = text.iter().find(|byte| byte.is_ascii_digit());
    let digit = digit.map(|byte| u32::from(byte - b'0'));
    let is_x = text.contains(&b'x').then_some(100);
    digit.into_iter().chain(is_x).collect()
}

/// [`Notes`] that notes them, too. A signal can come when half of them are noted.
struct WithKinds {
    notes: Notes,
    /// What it makes of a kind.
    turn: Mutex<fn(u32) -> u32>,
}

impl Default for WithKinds {
    fn default() -> Self {
        Self {
            notes: Notes::default(),
            turn: Mutex::new(|kind| kind),
        }
    }
}

impl RecordTest for WithKinds {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.test_noting(record, cancel, &mut Noted::default())
    }

    fn test_noting(
        &self,
        record: &Candidate<'_>,
        cancel: &Cancel,
        notes: &mut Noted,
    ) -> Result<Verdict, Error> {
        let turn = *lock(&self.turn);
        let kinds = kinds_of(record.text.expect("it is small"));
        let mut kinds = kinds.into_iter().map(turn);
        kinds
            .next()
            .into_iter()
            .for_each(|kind| notes.add_kind(kind));
        let verdict = self.notes.test(record, cancel)?;
        kinds.for_each(|kind| notes.add_kind(kind));
        Ok(verdict)
    }

    fn needs_number(&self) -> bool {
        false
    }
}

/// After a step a view has the kinds of a loop, and of a pass from the start.
#[track_caller]
fn assert_kinds(view: &Filtered, world: &World, expected: &[(u32, u64)]) {
    let kinds = wait_until_done(view).kinds;
    assert_eq!(kinds, expected);
    let of = |record: &Candidate<'_>| kinds_of(record.text.expect("it is small"));
    assert_eq!(kinds, world.kinds(of), "a loop");
    let new = Passes::new();
    let _workers = workers(&new, 1);
    let test = Arc::new(WithKinds::default());
    let count = wait_until_done(&open_over(&new, world, &test));
    assert_eq!(kinds, count.kinds, "a new pass");
}

#[test]
fn kinds_of_every_kind_of_record_are_counted() {
    // The numbers 0 to 9.
    let (cut, _) = file(10, |_| false);
    let mut world = world(&cut);
    world.act([
        Act::Set(1, b"\"x3\"".to_vec()),
        Act::Insert(Some(4), b"\"x8\"".to_vec()),
        Act::Delete(9),
        // One that matches is on the screen, and does not count either.
        Act::Set(5, b"\"x5\"".to_vec()),
        Act::Delete(5),
    ]);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let view = open_over(&passes, &world, &Arc::new(WithKinds::default()));
    let expected = [
        (0, 1),
        (2, 1),
        (3, 2),
        (4, 1),
        (6, 1),
        (7, 1),
        (8, 2),
        (100, 2),
    ];
    assert_kinds(&view, &world, &expected);
}

#[test]
fn kinds_follow_a_change() {
    // Two chunks: 0 to 7, and 8 to 15, of which most begin with a 1.
    let (cut, _) = file(16, |_| false);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let view = open_over(&passes, &world, &Arc::new(WithKinds::default()));
    let start = world.state.clone();
    let of_file: BTreeMap<u32, u64> = (0..10)
        .map(|kind| (kind, if kind == 1 { 7 } else { 1 }))
        .collect();
    // Those of the file, but for these. One without records is not in the list.
    let but = |others: &[(u32, u64)]| {
        let mut kinds = of_file.clone();
        kinds.extend(others.iter().copied());
        kinds.retain(|_, records| *records > 0);
        kinds.into_iter().collect::<Vec<_>>()
    };
    assert_kinds(&view, &world, &but(&[]));
    let text = |text: &str| format!("\"{text}\"").into_bytes();

    // An edit, and its undo.
    let change = world.act([Act::Set(2, text("x3"))]);
    let view = follow(&view, &change);
    assert_kinds(&view, &world, &but(&[(2, 0), (3, 2), (100, 1)]));
    let view = follow(&view, &world.go_to(start));
    assert_kinds(&view, &world, &but(&[]));
    // A deleted record has none, and gets them back.
    let view = follow(&view, &world.act([Act::Delete(9)]));
    assert_kinds(&view, &world, &but(&[(9, 0)]));
    let view = follow(&view, &world.act([Act::Restore(9)]));
    assert_kinds(&view, &world, &but(&[]));
    let view = follow(&view, &world.act([Act::Delete(9)]));
    // A new one, its edit beside another one, and its end.
    let view = follow(&view, &world.act([Act::Insert(Some(3), text("a9"))]));
    assert_kinds(&view, &world, &but(&[(9, 1)]));
    let acts = [Act::SetNew(0, text("x8")), Act::Insert(Some(4), text("a4"))];
    let view = follow(&view, &world.act(acts));
    assert_kinds(&view, &world, &but(&[(4, 2), (8, 2), (9, 0), (100, 1)]));
    let view = follow(&view, &world.act([Act::DropNew(0)]));
    assert_kinds(&view, &world, &but(&[(4, 2), (9, 0)]));
    // A bulk change.
    let bulk = (10..16).map(|record| Act::Set(record, text("x7")));
    let view = follow(&view, &world.act(bulk));
    let expected = but(&[(1, 1), (4, 2), (7, 7), (9, 0), (100, 6)]);
    assert_kinds(&view, &world, &expected);
    // All of it is discarded.
    let change = world.go_to(State::default());
    let view = follow_with(&view, &change, true, Arc::new(|| ()));
    assert_kinds(&view, &world, &but(&[]));
}

#[test]
fn an_old_text_is_asked_once() {
    let (cut, _) = file(40, |_| false);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let test = Arc::new(WithKinds::default());
    let first = open_over(&passes, &world, &test);
    wait_until_done(&first);
    let asked = || test.notes.take();
    asked();
    let second = follow(&first, &world.act([set(9, true)]));
    wait_until_done(&second);
    assert_eq!(asked(), [text(false, 9), text(true, 1_009)]);
    // Of one that is not in the file, too.
    let new = |number: usize| Act::Insert(Some(3), text(false, number).into_bytes());
    let third = follow(&second, &world.act((60..70).map(new)));
    wait_until_done(&third);
    assert_eq!(asked().len(), 10);
    let acts = [Act::SetNew(5, b"\"b1\"".to_vec()), Act::DropNew(6)];
    let gone = [5, 6].map(|at: usize| world.state.new[at].text.to_vec());
    let fourth = follow(&third, &world.act(acts));
    wait_until_done(&fourth);
    let gone = gone.map(|text| String::from_utf8(text).expect("a text"));
    let mut expected = [gone.as_slice(), &["\"b1\"".to_owned()]].concat();
    expected.sort_unstable();
    assert_eq!(asked(), expected);
    // A chunk in which nothing has a kind has nothing to take off.
    let plain = Arc::new(Notes::default());
    let other = Passes::new();
    let _more = workers(&other, 2);
    let first = open_over(&other, &world, &plain);
    wait_until_done(&first);
    plain.take();
    wait_until_done(&follow(&first, &world.act([set(9, false)])));
    assert_eq!(plain.take(), [text(false, 1_009)]);
}

/// The step after it does not wait, and the kinds that are half counted go with the work that
/// is cancelled.
#[test]
fn a_cancelled_test_leaves_no_half_of_its_kinds() {
    let (cut, _) = file(16, |_| true);
    let mut world = world(&cut);
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    let test = Arc::new(WithKinds::default());
    let mut view = open_over(&passes, &world, &test);
    let before = wait_until_done(&view).kinds;
    test.notes.shut();
    // The old text of the first change, then the new one, and those of the second.
    for go_on in 0..4 {
        let old = follow(&view, &world.act([set(3, false), set(12, false)]));
        test.notes.let_through(go_on);
        test.notes.wait_for_one();
        assert_eq!(old.count().kinds, before);
        assert!(!old.count().done);
        // Nobody holds the one in work any more.
        view = follow(&old, &world.go_to(State::default()));
        drop(old);
        assert_eq!(view.count().kinds, before);
    }
    test.notes.open();
    assert_eq!(wait_until_done(&view).kinds, before);
    let of = |record: &Candidate<'_>| kinds_of(record.text.expect("it is small"));
    assert_eq!(before, world.kinds(of));
}

/// The same text always has the same kinds. With others the file is not what was counted.
#[test]
fn kinds_that_were_never_counted_end_the_pass() {
    let new = |text: &str| Act::Insert(Some(3), text.as_bytes().to_vec());
    let plain = |record: usize| Act::Set(record, b"\"\"".to_vec());
    let gone = |at: usize| Act::SetNew(at, b"\"\"".to_vec());
    // One that nobody had, and one that only one record had.
    let turns: [fn(u32) -> u32; 2] = [|kind| kind + 50, |_| 3];
    for turn in turns {
        for acts in [[plain(6), plain(7)], [gone(0), gone(1)]] {
            let (cut, _) = file(16, |_| false);
            let mut world = world(&cut);
            world.act([new("\"a5\""), new("\"a3\""), new("\"a8\"")]);
            let passes = Passes::new();
            let _workers = workers(&passes, 2);
            let test = Arc::new(WithKinds::default());
            let first = open_over(&passes, &world, &test);
            let before = wait_until_done(&first).kinds;
            *lock(&test.turn) = turn;
            // The new texts have no digit, so they have no kind.
            let second = follow(&first, &world.act(acts));
            wait_until("the failure", || second.failure().is_some());
            let failure = second.failure().expect("it has failed");
            assert_eq!(failure.code(), ErrorCode::Changed);
            assert!(!second.count().done);
            assert_eq!(first.count().kinds, before);
        }
    }
}
