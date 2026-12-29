//! How a caller uses `rows`: windows over the records with their pending changes, searches,
//! the rows of an export, and the texts of rows.

mod overlay_support;
mod pass_support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use Direction::{Backward, Forward};
use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Chunk, Container, Direction, End, Place as At, Record};
use bigjson_core::error::{Error, ErrorCode};
use bigjson_core::limits::MIB;
use bigjson_core::overlay::changes::{NewChange, Overlay, Place};
use bigjson_core::overlay::{Inserted, Laid, Look, Mark, Marks, Now};
use bigjson_core::pass::{Candidate, Filtered, Passes, Question, RecordTest, Verdict};
use bigjson_core::record::RecordId;
use bigjson_core::rows::{
    FoundRows, Row, RowOf, RowPlace, RowQuery, RowSearch, RowsInOrder, every_row, matching_rows,
    rows,
};
use bigjson_core::span::Span;
use bigjson_core::truth::Truth;
use overlay_support::{Opened, document, find, insert, item, key, lines, remove_all, replace, set};
use pass_support::{PATIENCE, Workers, wait_until_done, workers};

// ------------------------------------------------------------------ the tools

/// What stands on the screen: the text of the record in the file or that of a new one, and
/// behind it `+` for a new one, `~` for an edited one, `-` for a deleted one, `?` for one that
/// is only kept.
fn label(container: &dyn Container, row: &Row) -> String {
    let text = match &row.of {
        RowOf::File(record) => {
            let text = record.text().expect("it has an end");
            let text = Span::new(text.start, text.end.min(text.start + 40));
            container.bytes().read_span(text).expect("it reads")
        }
        RowOf::New(new) => new.text.to_vec(),
    };
    let mark = match row.mark {
        None => "",
        Some(Mark::Edited) => "~",
        Some(Mark::Inserted) => "+",
        Some(Mark::Deleted) => "-",
    };
    let kept = if row.is_kept { "?" } else { "" };
    let text = String::from_utf8(text).expect("it is UTF-8");
    format!("{text}{mark}{kept}")
}

/// The changes of an open file over one of its containers.
struct View {
    container: Arc<dyn Container>,
    laid: Arc<dyn Laid>,
}

impl View {
    fn of(open: &Opened, at: &Place) -> Self {
        Self::over(&open.changes.overlay(), at)
    }

    fn over(overlay: &Arc<Overlay>, at: &Place) -> Self {
        Self {
            container: Arc::clone(&at.container),
            laid: overlay.over(at),
        }
    }

    fn ask(
        &self,
        from: RowPlace,
        way: (Direction, bool),
        count: usize,
    ) -> Result<FoundRows, Error> {
        let (direction, inclusive) = way;
        let query = RowQuery {
            from,
            direction,
            count,
            inclusive,
        };
        rows(&*self.container, &*self.laid, &query, &Cancel::new())
    }

    #[track_caller]
    fn window(&self, from: RowPlace, way: (Direction, bool), count: usize) -> (Vec<String>, End) {
        let found = self.ask(from, way, count).expect("it reads");
        (self.labels(&found.rows), found.end)
    }

    fn labels(&self, rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|row| label(&*self.container, row))
            .collect()
    }

    /// All rows that way, asked for in windows of `count`. In the order on the screen.
    #[track_caller]
    fn chain(&self, from: RowPlace, way: (Direction, bool), count: usize) -> Vec<String> {
        let (direction, inclusive) = way;
        in_windows(from, (direction, inclusive), |from, inclusive| {
            let found = self
                .ask(from, (direction, inclusive), count)
                .expect("it reads");
            assert!(found.rows.len() <= count);
            found
        })
        .iter()
        .map(|row| label(&*self.container, row))
        .collect()
    }

    /// A pass over the records as they look now, for texts with a letter in them.
    fn filter(&self, passes: &Arc<Passes>, letter: u8) -> Filtered {
        let question = Question {
            name: "a letter",
            test: Arc::new(Has(letter)),
            laid: Arc::clone(&self.laid),
            rev: 0,
            focus: 0,
        };
        passes.open_over(&self.container, question, Arc::new(|| ()))
    }

    /// All that a search finds, in calls for `most` rows.
    #[track_caller]
    fn found(
        &self,
        filtered: &Filtered,
        from: RowPlace,
        way: (Direction, bool),
        most: usize,
    ) -> Vec<String> {
        let mut search = RowSearch::new(filtered, from, way.0, way.1).expect("a place");
        let rows = in_windows(from, way, |_, _| {
            let found = search.next(most, &Cancel::new()).expect("it reads");
            assert!(found.rows.len() <= most);
            found
        });
        self.labels(&rows)
    }
}

/// Goes on behind the last row until nothing follows.
#[track_caller]
fn in_windows(
    mut from: RowPlace,
    (direction, mut inclusive): (Direction, bool),
    mut ask: impl FnMut(RowPlace, bool) -> FoundRows,
) -> Vec<Row> {
    let mut all: Vec<Row> = Vec::new();
    for _ in 0..1_000 {
        let found = ask(from, inclusive);
        let (last, parts) = match direction {
            Forward => (found.rows.last(), (all, found.rows.clone())),
            Backward => (found.rows.first(), (found.rows.clone(), all)),
        };
        if let Some(last) = last {
            (from, inclusive) = (place_of(last.id()), false);
        }
        all = [parts.0, parts.1].concat();
        match found.end {
            End::End => return all,
            End::More => {}
            End::Pending => panic!("all is known"),
        }
    }
    panic!("the windows do not end");
}

fn place_of(id: RecordId) -> RowPlace {
    match id {
        RecordId::File(offset) => RowPlace::File(At::Record(offset)),
        RecordId::Inserted { .. } => RowPlace::New(id),
    }
}

fn record(offset: u64) -> RowPlace {
    RowPlace::File(At::Record(offset))
}

fn offset(offset: u64) -> RowPlace {
    RowPlace::File(At::Offset(offset))
}

/// The start: the first row, going forward.
const TOP: RowPlace = RowPlace::File(At::Offset(0));
const BOTTOM: RowPlace = RowPlace::File(At::Offset(u64::MAX));

struct Has(u8);

impl RecordTest for Has {
    fn test(&self, record: &Candidate<'_>, _: &Cancel) -> Result<Verdict, Error> {
        let text = record.text;
        Ok(Verdict {
            truth: text.map_or(Truth::Unknown, |text| text.contains(&self.0).into()),
            valid: None,
        })
    }

    fn needs_number(&self) -> bool {
        false
    }
}

fn pass() -> (Arc<Passes>, Workers) {
    let passes = Passes::new();
    let threads = workers(&passes, 2);
    (passes, threads)
}

/// Lines `1` to `5`, with new ones at the start, behind the third and behind the last. All of
/// them were put in right behind the record of the file, so the newest comes first.
fn with_new_ones() -> (Opened, Vec<RecordId>) {
    let mut open = lines("1\n2\n3\n4\n5\n");
    let root = open.root();
    let mut ids = Vec::new();
    for (after, text) in [
        (None, "11"),
        (Some(4), "32"),
        (Some(4), "31"),
        (Some(8), "51"),
    ] {
        ids.push(open.new_record(&root, after.map(RecordId::File), insert(text)));
    }
    (open, ids)
}

const ALL: [&str; 9] = ["11+", "1", "2", "3", "31+", "32+", "4", "5", "51+"];

// ---------------------------------------------------------------- 1. windows

#[test]
fn new_records_stand_between_the_others() {
    let (open, _) = with_new_ones();
    let view = View::of(&open, &open.root());
    assert_eq!(
        view.window(TOP, (Forward, true), 100),
        (ALL.map(str::to_owned).to_vec(), End::End)
    );
    assert_eq!(
        view.window(BOTTOM, (Backward, true), 100),
        (ALL.map(str::to_owned).to_vec(), End::End)
    );
    // The same in a list, with a new one behind a new one.
    let text = "[1, 2, 3]";
    let mut open = document(text);
    let root = open.root();
    let first = open.new_record(&root, Some(RecordId::File(find(text, "2"))), insert("21"));
    open.new_record(&root, Some(first), insert("22"));
    let view = View::of(&open, &root);
    for count in [1, 2, 100] {
        assert_eq!(
            view.chain(TOP, (Forward, true), count),
            ["1", "2", "21+", "22+", "3"]
        );
        assert_eq!(
            view.chain(BOTTOM, (Backward, true), count),
            ["1", "2", "21+", "22+", "3"]
        );
    }
}

#[test]
fn a_window_starts_at_a_new_record() {
    let (mut open, ids) = with_new_ones();
    let root = open.root();
    let view = View::of(&open, &root);
    // The place of each in ALL.
    for (id, at) in ids.iter().zip([0, 5, 4, 8]) {
        let from = RowPlace::New(*id);
        for count in [1, 2, 3, 100] {
            assert_eq!(view.chain(from, (Forward, true), count), ALL[at..]);
            assert_eq!(view.chain(from, (Forward, false), count), ALL[at + 1..]);
            assert_eq!(view.chain(from, (Backward, true), count), ALL[..=at]);
            assert_eq!(view.chain(from, (Backward, false), count), ALL[..at]);
        }
    }
    // One that is gone, one that never was, and one that names another record.
    open.step(bigjson_core::overlay::changes::Step::Undo)
        .expect("undone");
    let view = View::of(&open, &root);
    let never = RecordId::Inserted {
        after: Some(4),
        sequence: 99,
    };
    let RecordId::Inserted { sequence, .. } = ids[1] else {
        panic!("it is new");
    };
    let elsewhere = RecordId::Inserted {
        after: Some(2),
        sequence,
    };
    for id in [ids[3], never, elsewhere, RecordId::File(4)] {
        for direction in [Forward, Backward] {
            for count in [0, 5] {
                let error = view.ask(RowPlace::New(id), (direction, true), count);
                let error = error.expect_err("it is not there");
                assert_eq!(error.code(), ErrorCode::BadId);
                assert!(error.to_string().contains(&id.to_string()), "{error}");
            }
        }
    }
    let error = view
        .ask(record(3), (Forward, false), 5)
        .expect_err("no record starts there");
    assert_eq!(error.code(), ErrorCode::BadId);
}

#[test]
fn a_window_ends_between_two_new_records() {
    let (open, _) = with_new_ones();
    let view = View::of(&open, &open.root());
    for count in 1..=5 {
        for start in 0..5 {
            let place = 2 * start;
            let at = ALL
                .iter()
                .position(|label| *label == (start + 1).to_string());
            let at = at.expect("it is there");
            assert_eq!(view.chain(record(place), (Forward, true), count), ALL[at..]);
            assert_eq!(
                view.chain(record(place), (Forward, false), count),
                ALL[at + 1..]
            );
            assert_eq!(
                view.chain(record(place), (Backward, true), count),
                ALL[..=at]
            );
            assert_eq!(
                view.chain(record(place), (Backward, false), count),
                ALL[..at]
            );
        }
    }
    // Something follows, so it is not the end; nothing does, so it can be.
    let end = |from, way, count| view.window(from, way, count);
    assert_eq!(
        end(record(4), (Forward, true), 2),
        (labels(&["3", "31+"]), End::More)
    );
    assert_eq!(
        end(record(8), (Forward, true), 1),
        (labels(&["5"]), End::More)
    );
    assert_eq!(
        end(record(8), (Forward, true), 2),
        (labels(&["5", "51+"]), End::End)
    );
    assert_eq!(
        end(record(0), (Backward, true), 1),
        (labels(&["1"]), End::More)
    );
    assert_eq!(
        end(record(0), (Backward, true), 2),
        (labels(&["11+", "1"]), End::End)
    );
    assert_eq!(
        end(record(6), (Backward, false), 1),
        (labels(&["32+"]), End::More)
    );
    assert_eq!(end(record(6), (Forward, true), 0), (Vec::new(), End::More));
}

fn labels(all: &[&str]) -> Vec<String> {
    all.iter().map(|label| (*label).to_owned()).collect()
}

#[test]
fn an_empty_container_can_have_new_records() {
    let empty = [lines(""), document("[]"), document(" [ \n ] ")];
    for mut open in empty {
        let root = open.root();
        let second = open.new_record(&root, None, insert("2"));
        open.new_record(&root, None, insert("1"));
        open.new_record(&root, Some(second), insert("3"));
        let view = View::of(&open, &root);
        for fraction in [0.0, 0.3, 0.5, 1.0] {
            let from = offset(root.container.extent().at(fraction));
            for count in [1, 2, 3, 100] {
                assert_eq!(view.chain(from, (Forward, true), count), ["1+", "2+", "3+"]);
            }
            // Asked in both directions, each comes once.
            assert_eq!(
                view.window(from, (Backward, true), 9),
                (labels(&["1+"]), End::End)
            );
            assert_eq!(
                view.window(from, (Backward, false), 9),
                (Vec::new(), End::End)
            );
        }
        let from = RowPlace::File(At::Number(1));
        assert_eq!(view.chain(from, (Forward, true), 2), ["1+", "2+", "3+"]);
    }
    // Without new ones it is as in the container.
    let open = document("[]");
    let view = View::of(&open, &open.root());
    assert_eq!(view.window(TOP, (Forward, true), 5), (Vec::new(), End::End));
}

#[test]
fn offsets_and_numbers_lead_to_rows() {
    let (open, _) = with_new_ones();
    let view = View::of(&open, &open.root());
    let at = |place| {
        let (row, _) = view.window(place, (Forward, true), 1);
        let (same, _) = view.window(place, (Backward, true), 1);
        assert_eq!(row, same, "{place:?}");
        row.concat()
    };
    let offsets = [0, 1, 2, 3, 4, 5, 7, 8, 9, 10, u64::MAX];
    let expected = [
        "11+", "2", "2", "3", "3", "4", "5", "5", "51+", "51+", "51+",
    ];
    assert_eq!(offsets.map(|place| at(offset(place))), expected);
    let numbers = [0, 1, 3, 5, 6, u64::MAX].map(|number| at(RowPlace::File(At::Number(number))));
    assert_eq!(numbers, ["1", "1", "3", "5", "5", "5"]);
    // What stands around a number.
    let third = RowPlace::File(At::Number(3));
    assert_eq!(view.chain(third, (Forward, false), 2), ALL[4..]);
    assert_eq!(view.chain(third, (Backward, false), 2), ALL[..3]);
    assert_eq!(view.chain(offset(9), (Backward, false), 2), ALL[..8]);
    assert_eq!(view.chain(offset(0), (Forward, false), 2), ALL[1..]);
}

/// The rows of a container whose index has not come to its end.
#[test]
fn what_is_not_known_yet_is_pending() {
    let mut open = document("[1, 2, 3]");
    let root = open.root();
    open.new_record(&root, None, insert("0"));
    open.new_record(&root, Some(RecordId::File(1)), insert("11"));
    let laid = open.changes.overlay().over(&root);
    // The same document, of which nothing is known.
    let containers = bigjson_core::doc::Containers::new();
    let container = containers.document(open.file.bytes(), 0).expect("it opens");
    let view = View { container, laid };
    assert_eq!(
        view.window(TOP, (Forward, true), 5),
        (labels(&["0+"]), End::Pending)
    );
    assert_eq!(
        view.window(offset(5), (Forward, true), 5),
        (Vec::new(), End::Pending)
    );
    let second = RowPlace::File(At::Number(2));
    for way in [(Forward, true), (Backward, false)] {
        assert_eq!(view.window(second, way, 5), (Vec::new(), End::Pending));
    }
}

/// `x` matches, `a` does not.
#[test]
fn a_search_gives_what_is_listed() {
    let text = "\"x1\"\n\"a2\"\n\"x3\"\n\"x4\"\n\"a5\"\n\"x6\"\n";
    let mut open = lines(text);
    let root = open.root();
    let first = open.new_record(&root, Some(RecordId::File(0)), insert("\"x11\""));
    let second = open.new_record(&root, Some(RecordId::File(10)), insert("\"x31\""));
    open.new_record(&root, None, insert("\"a0\""));
    let last = open.new_record(&root, Some(RecordId::File(25)), insert("\"x61\""));
    let before = open.changes.overlay();
    let (passes, _workers) = pass();
    let filtered = View::over(&before, &root).filter(&passes, b'x');
    wait_until_done(&filtered);

    // Deleted, no match any more, a match now, and a new one that does not match any more.
    open.change(&root, 15, NewChange::Delete);
    open.change(&root, 10, replace("\"a3\""));
    open.change(&root, 5, replace("\"x2\""));
    open.add(&root, Some(second), replace("\"a31\""))
        .expect("it is changed");
    let after = open.changes.overlay();
    let view = View::over(&after, &root);
    let differs = after.differs_from(&before, &root);
    let news = Arc::new(|| ());
    let filtered = filtered.after_change(Arc::clone(&view.laid), differs, 1, false, news);
    wait_until_done(&filtered);

    let all = [
        "\"x1\"",
        "\"x11\"+",
        "\"a2\"~",
        "\"x3\"~?",
        "\"a31\"+?",
        "\"x4\"-",
        "\"x6\"",
        "\"x61\"+",
    ];
    for most in [1, 2, 3, 7, 100] {
        assert_eq!(view.found(&filtered, TOP, (Forward, true), most), all);
        assert_eq!(view.found(&filtered, BOTTOM, (Backward, true), most), all);
    }
    // From each place, also from rows that are not listed.
    let places = [
        (record(0), 0, true),
        (RowPlace::New(first), 1, true),
        (record(5), 2, true),
        (record(10), 3, true),
        (RowPlace::New(second), 4, true),
        (record(15), 5, true),
        (record(20), 6, false),
        (record(25), 6, true),
        (RowPlace::New(last), 7, true),
    ];
    for (from, at, is_listed) in places {
        let behind = at + usize::from(is_listed);
        for most in [1, 3, 100] {
            let found = |way| view.found(&filtered, from, way, most);
            assert_eq!(found((Forward, true)), all[at..], "{from:?}");
            assert_eq!(found((Forward, false)), all[behind..], "{from:?}");
            assert_eq!(found((Backward, true)), all[..behind], "{from:?}");
            assert_eq!(found((Backward, false)), all[..at], "{from:?}");
        }
    }
    // Between two records, and exactly at one whose new ones stand behind it.
    assert_eq!(
        view.found(&filtered, offset(7), (Forward, true), 9),
        all[3..]
    );
    assert_eq!(
        view.found(&filtered, offset(7), (Backward, true), 9),
        all[..3]
    );
    assert_eq!(
        view.found(&filtered, offset(0), (Backward, true), 9),
        all[..1]
    );

    let gone = RecordId::Inserted {
        after: Some(0),
        sequence: 99,
    };
    let error = RowSearch::new(&filtered, RowPlace::New(gone), Forward, true).err();
    assert_eq!(error.expect("it is gone").code(), ErrorCode::BadId);
    let mut search = RowSearch::new(&filtered, TOP, Forward, true).expect("a place");
    let none = search.next(0, &Cancel::new()).expect("nothing is asked");
    assert_eq!((none.rows.len(), none.end), (0, End::More));
    let number = RowPlace::File(At::Number(1));
    let error = RowSearch::new(&filtered, number, Forward, true).err();
    assert_eq!(
        error.expect("it takes no number").code(),
        ErrorCode::Internal
    );
}

#[test]
fn a_search_finds_new_records_at_the_start() {
    for mut open in [lines("\"x1\"\n\"a2\"\n"), document("[\"x1\", \"a2\"]")] {
        let root = open.root();
        let second = open.new_record(&root, None, insert("\"x02\""));
        let first = open.new_record(&root, None, insert("\"x01\""));
        let view = View::of(&open, &root);
        let (passes, _workers) = pass();
        let filtered = view.filter(&passes, b'x');
        wait_until_done(&filtered);
        let all = ["\"x01\"+", "\"x02\"+", "\"x1\""];
        let top = offset(root.container.extent().span.start);
        for most in [1, 2, 9] {
            assert_eq!(view.found(&filtered, top, (Forward, true), most), all);
            assert_eq!(view.found(&filtered, BOTTOM, (Backward, true), most), all);
            for (id, at) in [(first, 0), (second, 1)] {
                let from = RowPlace::New(id);
                assert_eq!(
                    view.found(&filtered, from, (Forward, true), most),
                    all[at..]
                );
                assert_eq!(
                    view.found(&filtered, from, (Backward, true), most),
                    all[..=at]
                );
                assert_eq!(
                    view.found(&filtered, from, (Backward, false), most),
                    all[..at]
                );
            }
        }
        // They stand before the first record, so whoever starts at that does not get them.
        let first = overlay_support::records(&root)[0].start;
        assert_eq!(
            view.found(&filtered, record(first), (Forward, true), 9),
            all[2..]
        );
        // Nothing of the file lies before them, so nothing is tested for it.
        let from = RowPlace::New(second);
        let search = RowSearch::new(&filtered, from, Backward, true).expect("a place");
        assert_eq!(search.checked(), 0);
    }
}

/// Stops the test of texts with a `9` until it is opened.
#[derive(Default)]
struct Gate(Mutex<bool>, Condvar);

impl Gate {
    fn open(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.1.notify_all();
    }
}

struct AtGate(Arc<Gate>);

impl RecordTest for AtGate {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        let text = record.text.unwrap_or_default();
        if text.starts_with(b"\"9") {
            let is_open = self.0.0.lock().unwrap_or_else(PoisonError::into_inner);
            let patience = 2 * PATIENCE;
            let waited = self.0.1.wait_timeout_while(is_open, patience, |is_open| {
                !*is_open && !cancel.is_cancelled()
            });
            drop(waited);
        }
        Ok(Verdict {
            truth: text.starts_with(b"\"x").into(),
            valid: Some(true),
        })
    }

    fn needs_number(&self) -> bool {
        false
    }
}

#[test]
fn a_new_row_waits_for_the_records_before_it() {
    // Three chunks. The gate is in the second one, before a match.
    let filler = format!("\"a{}\"\n", "-".repeat(1 << 20));
    let first = format!("\"x1\"\n{}", filler.repeat(4));
    let second = format!("\"9\"\n\"x2\"\n{}", filler.repeat(4));
    let text = format!("{first}{second}\"x3\"\n");
    let mut open = lines(&text);
    let root = open.root();
    let starts = [0, find(&text, "\"x2"), find(&text, "\"x3")];
    for (start, new) in starts.into_iter().zip(["\"x11\"", "\"x21\"", "\"x31\""]) {
        open.new_record(&root, Some(RecordId::File(start)), insert(new));
    }
    let view = View::of(&open, &root);
    let gate = Arc::new(Gate::default());
    let (passes, _workers) = pass();
    let question = Question {
        name: "at a gate",
        test: Arc::new(AtGate(Arc::clone(&gate))),
        laid: Arc::clone(&view.laid),
        rev: 0,
        focus: 0,
    };
    let filtered = passes.open_over(&root.container, question, Arc::new(|| ()));
    /// Also when the test fails, so that no thread is left at it.
    struct Opens(Arc<Gate>);
    impl Drop for Opens {
        fn drop(&mut self) {
            self.0.open();
        }
    }
    let opens = Opens(gate);

    let mut search = RowSearch::new(&filtered, TOP, Forward, true).expect("a place");
    let started = Instant::now();
    let mut found = Vec::new();
    let mut next = |search: &mut RowSearch, is_enough: &dyn Fn(&[String], End) -> bool| {
        loop {
            let part = search.next(9, &Cancel::new()).expect("it reads");
            found.extend(view.labels(&part.rows));
            if is_enough(&found, part.end) {
                return found.clone();
            }
            assert!(started.elapsed() < PATIENCE, "it does not come: {found:?}");
            thread::sleep(Duration::from_millis(1));
        }
    };
    // The one directly behind a match comes with it, and the others wait.
    let is_two = |found: &[String], _| found.len() >= 2;
    assert_eq!(next(&mut search, &is_two), ["\"x1\"", "\"x11\"+"]);
    // The third chunk is tested by the other thread.
    let last = root.container.chunks().known - 1;
    let last = root.container.chunk(last).expect("a chunk");
    while filtered.tested(&last).is_none() {
        assert!(started.elapsed() < PATIENCE, "the last chunk is not tested");
        thread::sleep(Duration::from_millis(1));
    }
    let part = search.next(9, &Cancel::new()).expect("it reads");
    assert_eq!((part.rows.len(), part.end), (0, End::Pending));
    drop(opens);
    let is_end = |_: &[String], end| end == End::End;
    let all = [
        "\"x1\"", "\"x11\"+", "\"x2\"", "\"x21\"+", "\"x3\"", "\"x31\"+",
    ];
    assert_eq!(next(&mut search, &is_end), all);
}

/// Changes that cannot be read when they are asked for this time.
struct Failing {
    laid: Arc<dyn Laid>,
    asked: AtomicUsize,
    fails: AtomicUsize,
}

impl Laid for Failing {
    fn is_empty(&self) -> bool {
        self.laid.is_empty()
    }

    fn marks(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
        self.laid.marks(chunk, cancel)
    }

    fn now(&self, record: &Record, look: Look, cancel: &Cancel) -> Result<Option<Now>, Error> {
        if self.asked.fetch_add(1, Ordering::SeqCst) == self.fails.load(Ordering::SeqCst) {
            return Err(Error::Changed);
        }
        self.laid.now(record, look, cancel)
    }

    fn inserted(&self) -> &[Inserted] {
        self.laid.inserted()
    }

    fn deleted(&self) -> u64 {
        self.laid.deleted()
    }
}

#[test]
fn a_search_goes_on_after_an_error() {
    let (mut open, _) = with_new_ones();
    let root = open.root();
    open.change(&root, 6, NewChange::Delete);
    let failing = Arc::new(Failing {
        laid: open.changes.overlay().over(&root),
        asked: AtomicUsize::new(0),
        fails: AtomicUsize::new(usize::MAX),
    });
    let view = View {
        container: Arc::clone(&root.container),
        laid: Arc::clone(&failing) as Arc<dyn Laid>,
    };
    let passes = Passes::new();
    let question = Question {
        name: "all",
        test: Arc::new(All),
        laid: Arc::clone(&view.laid),
        rev: 0,
        focus: 0,
    };
    let _workers = workers(&passes, 1);
    let filtered = passes.open_over(&root.container, question, Arc::new(|| ()));
    wait_until_done(&filtered);
    let mut expected = ALL.map(str::to_owned);
    expected[6] = "4-".to_owned();
    for direction in [Forward, Backward] {
        let from = if direction == Forward { TOP } else { BOTTOM };
        for most in [2, 3, 9] {
            for fails in 0..5 {
                failing.asked.store(0, Ordering::SeqCst);
                failing.fails.store(fails, Ordering::SeqCst);
                let mut errors = 0;
                let mut search = RowSearch::new(&filtered, from, direction, true).expect("a place");
                let rows = in_windows(from, (direction, true), |_, _| {
                    search.next(most, &Cancel::new()).unwrap_or_else(|error| {
                        assert_eq!(error.code(), ErrorCode::Changed);
                        errors += 1;
                        search.next(most, &Cancel::new()).expect("it reads now")
                    })
                });
                assert_eq!(view.labels(&rows), expected, "{direction:?} {most} {fails}");
                assert_eq!(errors, 1);
            }
        }
    }
    let fails = |fails| {
        failing.asked.store(0, Ordering::SeqCst);
        failing.fails.store(fails, Ordering::SeqCst);
        view.ask(TOP, (Forward, true), 100).map(|_| ())
    };
    assert_eq!(fails(3).expect_err("it fails").code(), ErrorCode::Changed);
    fails(usize::MAX).expect("it reads");
}

/// Every record matches.
struct All;

impl RecordTest for All {
    fn test(&self, _: &Candidate<'_>, _: &Cancel) -> Result<Verdict, Error> {
        Ok(Verdict {
            truth: Truth::True,
            valid: Some(true),
        })
    }

    fn needs_number(&self) -> bool {
        false
    }
}

/// An array with a number, white space of so many bytes, and a number.
fn wide(bytes: u64) -> String {
    let space = " ".repeat(usize::try_from(bytes).expect("it is in memory"));
    format!("[7,{space}8]")
}

#[test]
fn a_change_far_inside_a_large_record_marks_it() {
    let text = format!("1\n{}\n3\n{}\n5\n", wide(65 * MIB), wide(65 * MIB));
    let mut open = lines(&text);
    let root = open.root();
    let large = overlay_support::records(&root)[1].start;
    open.change(&root, large, set(&[item(1)], "9"));
    let view = View::of(&open, &root);
    let marks = |rows: &[Row]| rows.iter().map(|row| row.mark).collect::<Vec<_>>();
    let expected = [None, Some(Mark::Edited), None, None, None];
    let found = view.ask(TOP, (Forward, true), 9).expect("it reads");
    let mut all = marks(&found.rows);
    // An answer ends behind a large record.
    while all.len() < 5 {
        let last = overlay_support::records(&root)[all.len() - 1].start;
        let found = view
            .ask(record(last), (Forward, false), 9)
            .expect("it reads");
        all.extend(marks(&found.rows));
    }
    assert_eq!(all, expected);
    let mut every = every_row(Arc::clone(&root.container), Arc::clone(&view.laid));
    assert_eq!(marks(&collected(&mut *every)), expected);

    // In a list, where many records start in a chunk, and with a walk to find them.
    let text = format!("[1, {}, 3]", wide(2 * MIB));
    let mut open = document(&text);
    let root = open.root();
    open.change(&root, 4, set(&[item(1)], "9"));
    let view = View::of(&open, &root);
    let found = view.ask(TOP, (Forward, true), 9).expect("it reads");
    assert_eq!(marks(&found.rows), [None, Some(Mark::Edited), None]);
}

fn collected(rows: &mut dyn RowsInOrder) -> Vec<Row> {
    let mut all = Vec::new();
    while let Some(part) = rows.next(&Cancel::new()).expect("it reads") {
        assert!(!part.is_empty(), "there is at least one");
        all.extend(part);
    }
    assert!(rows.next(&Cancel::new()).expect("it reads").is_none());
    all
}

#[test]
fn an_export_gets_the_rows_that_count() {
    let text = "{\"x\":1}\n{\"x\":2}\n{\"a\":3}\n{\"x\":4}\n{\"x\":5,\"b\":5}\n";
    let mut open = lines(text);
    let root = open.root();
    let start = |part: &str| find(text, part);
    let (second, third) = (start("{\"x\":2"), start("{\"a\":3"));
    let new = open.new_record(&root, Some(RecordId::File(second)), insert("{\"x\":21}"));
    open.new_record(&root, None, insert("{\"x\":0}"));
    open.new_record(&root, None, insert("{\"a\":0}"));
    open.new_record(
        &root,
        Some(RecordId::File(start("{\"x\":5"))),
        insert("{\"x\":51}"),
    );
    let before = open.changes.overlay();
    let (passes, _workers) = pass();
    let filtered = View::over(&before, &root).filter(&passes, b'x');
    wait_until_done(&filtered);
    open.change(&root, second, NewChange::Delete);
    open.change(&root, start("{\"x\":4"), set(&[key("x")], "44"));
    open.change(&root, start("{\"x\":1"), replace("{\"a\":1}"));
    open.bulk(&root, &[4], remove_all("b"));
    open.add(&root, Some(new), replace("{\"a\":21}"))
        .expect("it is changed");
    let after = open.changes.overlay();
    let view = View::over(&after, &root);
    let differs = after.differs_from(&before, &root);
    let filtered =
        filtered.after_change(Arc::clone(&view.laid), differs, 1, false, Arc::new(|| ()));

    let every = collected(&mut *every_row(
        Arc::clone(&root.container),
        Arc::clone(&view.laid),
    ));
    let expected = [
        "{\"a\":0}+",
        "{\"x\":0}+",
        "{\"x\":1}~",
        "{\"a\":21}+",
        "{\"a\":3}",
        "{\"x\":4}~",
        "{\"x\":5,\"b\":5}~",
        "{\"x\":51}+",
    ];
    assert_eq!(view.labels(&every), expected);
    assert!(third > second);
    // It waits for the pass by itself.
    let matching = collected(&mut *matching_rows(&filtered));
    let expected = [
        "{\"x\":0}+",
        "{\"x\":4}~",
        "{\"x\":5,\"b\":5}~",
        "{\"x\":51}+",
    ];
    assert_eq!(view.labels(&matching), expected);

    // Nothing at all, and a signal that is set.
    let empty = lines("");
    let view = View::of(&empty, &empty.root());
    let mut every = every_row(Arc::clone(&view.container), Arc::clone(&view.laid));
    assert_eq!(collected(&mut *every), []);
    let cancelled = Cancel::new();
    cancelled.cancel();
    let mut every = every_row(
        Arc::clone(&root.container),
        open.changes.overlay().over(&root),
    );
    let error = every.next(&cancelled).expect_err("it was stopped");
    assert_eq!(error.code(), ErrorCode::Cancelled);
    // It goes on where it was.
    assert_eq!(collected(&mut *every).len(), 8);
}

/// More rows than one part has, and more new ones at one place.
#[test]
fn a_long_export_comes_in_parts() {
    let text: String = (0..5_000).map(|number| format!("{number}\n")).collect();
    let mut open = lines(&text);
    let root = open.root();
    let mut last = None;
    for number in 0..3_000 {
        let after = last.unwrap_or(RecordId::File(0));
        last = Some(open.new_record(&root, Some(after), insert(&format!("-{number}"))));
    }
    let view = View::of(&open, &root);
    let news = (0..3_000).map(|number| format!("-{number}+"));
    let rest = (1..5_000).map(|number| number.to_string());
    let expected: Vec<String> = std::iter::once("0".to_owned())
        .chain(news)
        .chain(rest)
        .collect();
    let mut every = every_row(Arc::clone(&root.container), Arc::clone(&view.laid));
    let mut all = Vec::new();
    while let Some(part) = every.next(&Cancel::new()).expect("it reads") {
        assert!((1..=1_024).contains(&part.len()));
        all.extend(view.labels(&part));
    }
    assert_eq!(all, expected);
    let (passes, _workers) = pass();
    let filtered = view.filter(&passes, b'7');
    let expected: Vec<String> = expected
        .into_iter()
        .filter(|text| text.contains('7'))
        .collect();
    let matching = collected(&mut *matching_rows(&filtered));
    assert_eq!(view.labels(&matching), expected);
}

/// The caller of an export hears why the pass has ended.
#[test]
fn an_export_ends_with_its_pass() {
    let (open, _) = with_new_ones();
    let root = open.root();
    let view = View::of(&open, &root);
    let (passes, _workers) = pass();
    let filtered = view.filter(&passes, b'x');
    passes.forget(&root.container);
    let mut rows = matching_rows(&filtered);
    for _ in 0..2 {
        let error = rows.next(&Cancel::new()).expect_err("the pass has ended");
        assert_eq!(error.code(), ErrorCode::Changed);
    }
}
