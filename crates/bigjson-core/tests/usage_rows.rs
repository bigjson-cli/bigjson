//! How a caller uses `rows`: windows over the records with their pending changes, searches,
//! the rows of an export, and the texts of rows.

#[allow(dead_code, reason = "a part is enough here")]
mod ordered_support;
mod overlay_support;
mod pass_support;

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use Direction::{Backward, Forward};
use bigjson_core::cancel::Cancel;
use bigjson_core::container::{
    Chunk, Chunks, Container, Direction, End, Extent, Found, Place as At, Progress, Query, Record,
    SyntaxError, Walk, Walked,
};
use bigjson_core::doc::{Content, OutlinePart, draw};
use bigjson_core::error::{Error, ErrorCode};
use bigjson_core::kind::{ContainerKind, FileKind};
use bigjson_core::limits::{
    CHANGED_PATHS_MAX, COPY_MAX_BYTES, CURRENT_SPLICES_MAX, KIB, MIB, ONE_LINE_MAX_BYTES,
};
use bigjson_core::overlay::changes::{Action, NewChange, Overlay, Place};
use bigjson_core::overlay::{Frozen, Inserted, Laid, Look, Mark, Marks, Now};
use bigjson_core::pass::{Candidate, Filtered, Passes, Question, RecordTest, Verdict};
use bigjson_core::path::PathStep;
use bigjson_core::profile::profile_over;
use bigjson_core::record::RecordId;
use bigjson_core::rows::{
    DrawnRow, FoundRows, Row, RowOf, RowPlace, RowQuery, RowSearch, RowsInOrder, draw_row,
    every_row, matching_rows, read_row, rows,
};
use bigjson_core::save::{AsIs, Choice, Ordered, To, export_made};
use bigjson_core::scan::Validity;
use bigjson_core::source::ReadAt;
use bigjson_core::span::Span;
use bigjson_core::truth::Truth;
use overlay_support::{
    Opened, document, find, insert, item, key, lines, remove_all, rename, replace, set, set_all,
};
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
        let mut search =
            RowSearch::new(filtered, from, way.0, way.1, &Cancel::new()).expect("a place");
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

/// What was asked for. The sentence for the user does not name it.
fn gone_at(error: &Error) -> &str {
    match error {
        Error::BadId { place } => place,
        other => panic!("another error: {other:?}"),
    }
}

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
                assert!(gone_at(&error).contains(&id.to_string()), "{error:?}");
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
    let error = RowSearch::new(
        &filtered,
        RowPlace::New(gone),
        Forward,
        true,
        &Cancel::new(),
    )
    .err();
    assert_eq!(error.expect("it is gone").code(), ErrorCode::BadId);
    let mut search =
        RowSearch::new(&filtered, TOP, Forward, true, &Cancel::new()).expect("a place");
    let none = search.next(0, &Cancel::new()).expect("nothing is asked");
    assert_eq!((none.rows.len(), none.end), (0, End::More));
    let number = RowPlace::File(At::Number(1));
    let error = RowSearch::new(&filtered, number, Forward, true, &Cancel::new()).err();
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
        let search =
            RowSearch::new(&filtered, from, Backward, true, &Cancel::new()).expect("a place");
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

    let mut search =
        RowSearch::new(&filtered, TOP, Forward, true, &Cancel::new()).expect("a place");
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

    fn inserted(&self, cancel: &Cancel) -> Result<&[Inserted], Error> {
        self.laid.inserted(cancel)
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
                let mut search = RowSearch::new(&filtered, from, direction, true, &Cancel::new())
                    .expect("a place");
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

/// Bytes that count how often they are read.
struct Counted(Vec<u8>, AtomicUsize);

impl ReadAt for Counted {
    fn size(&self) -> u64 {
        self.0.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.read_at(offset, buffer)
    }
}

/// Bytes of which one read fails when it is said.
struct FailsOnce(Vec<u8>, AtomicBool);

impl ReadAt for FailsOnce {
    fn size(&self) -> u64 {
        self.0.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        if self.1.swap(false, Ordering::SeqCst) {
            return Err(Error::Changed);
        }
        self.0.read_at(offset, buffer)
    }
}

/// Whether a new record in a list is there hangs on the bulk change of the record around it.
/// When that cannot be read, nobody is told that there are no new records.
#[test]
fn new_records_that_cannot_be_read_are_an_error() {
    let text = "{\"list\":[1,2],\"n\":1}\n";
    let bytes = Arc::new(FailsOnce(text.into(), AtomicBool::new(false)));
    let mut open = overlay_support::lines_of(Arc::clone(&bytes) as Arc<dyn ReadAt>);
    let (root, list) = (open.root(), open.inside(0, &[key("list")]));
    let new = open.new_record(&list, None, insert("0"));
    open.bulk(&root, &[0], set_all("n", "2"));
    let (passes, _workers) = pass();
    let all = ["0+", "1", "2"];
    // Each moment looks once.
    let view = || {
        let view = View::of(&open, &list);
        bytes.1.store(true, Ordering::SeqCst);
        view
    };
    let is_error = |error: Error| assert_eq!(error.code(), ErrorCode::Changed);

    let now = view();
    is_error(now.ask(TOP, (Forward, true), 9).expect_err("one read"));
    assert_eq!(now.window(TOP, (Forward, true), 9).0, all);

    let now = view();
    let mut every = every_row(Arc::clone(&list.container), Arc::clone(&now.laid));
    is_error(every.next(&Cancel::new()).expect_err("one read"));
    assert_eq!(now.labels(&collected(&mut *every)), all);

    // What a filter lists and counts.
    let now = view();
    bytes.1.store(false, Ordering::SeqCst);
    let filtered = now.filter(&passes, b'0');
    wait_until_done(&filtered);
    assert_eq!(filtered.count().total, Some(3));
    let place = RowPlace::New(new);
    assert_eq!(now.found(&filtered, place, (Forward, true), 9), ["0+"]);

    // A signal ends it, too.
    let now = View::of(&open, &list);
    let cancel = Cancel::new();
    cancel.cancel();
    let error = now.laid.inserted(&cancel).expect_err("it was stopped");
    assert_eq!(error.code(), ErrorCode::Cancelled);
    assert_eq!(
        now.laid.inserted(&Cancel::new()).expect("it reads").len(),
        1
    );
}

/// Testing the new records can take more than a second. Whoever has asked may be gone.
#[test]
fn a_search_ends_before_it_has_tested_the_new_records() {
    let mut open = overlay_support::lines_of(Arc::new(b"{\"n\":1}\n".to_vec()));
    let root = open.root();
    open.new_record(&root, None, insert("0"));
    let view = View::of(&open, &root);
    // Nobody works for it, so they are tested on this thread.
    let passes = Passes::new();
    let filtered = view.filter(&passes, b'0');
    let cancel = Cancel::new();
    cancel.cancel();
    let begun = RowSearch::new(&filtered, TOP, Forward, true, &cancel);
    let code = begun.err().map(|error| error.code());
    assert_eq!(code, Some(ErrorCode::Cancelled));
    // The next one is not stopped with it.
    let mut search = RowSearch::new(&filtered, TOP, Forward, true, &Cancel::new());
    let search = search.as_mut().expect("a place");
    let found = search.next(1, &Cancel::new()).expect("it reads");
    assert_eq!(found.rows.len(), 1);
}

/// A pass that cannot read whether there are new records ends, and does not count without them.
#[test]
fn a_pass_needs_the_new_records() {
    let text = "{\"list\":[1,2],\"n\":1}\n";
    let bytes = Arc::new(FailsOnce(text.into(), AtomicBool::new(false)));
    let mut open = overlay_support::lines_of(Arc::clone(&bytes) as Arc<dyn ReadAt>);
    let (root, list) = (open.root(), open.inside(0, &[key("list")]));
    open.new_record(&list, None, insert("0"));
    open.bulk(&root, &[0], set_all("n", "2"));
    let view = View::of(&open, &list);
    // Nobody works for it, so all is read on this thread.
    let passes = Passes::new();
    let filtered = view.filter(&passes, b'0');
    for _ in 0..2 {
        bytes.1.store(true, Ordering::SeqCst);
        let begun = RowSearch::new(&filtered, TOP, Forward, true, &Cancel::new());
        assert_eq!(
            begun.err().map(|error| error.code()),
            Some(ErrorCode::Changed)
        );
        bytes.1.store(true, Ordering::SeqCst);
        let mut rows = matching_rows(&filtered);
        let error = rows.next(&Cancel::new()).expect_err("one read");
        assert_eq!(error.code(), ErrorCode::Changed);
    }
}

/// An export that cannot read whether there are new records fails, and a profile, too: a file
/// without them would look like a whole one.
#[test]
fn an_export_needs_the_new_records() {
    let text = "{\"list\":[1,2],\"n\":1}\n";
    let bytes = Arc::new(FailsOnce(text.into(), AtomicBool::new(false)));
    let mut open = overlay_support::lines_of(Arc::clone(&bytes) as Arc<dyn ReadAt>);
    let (root, list) = (open.root(), open.inside(0, &[key("list")]));
    open.new_record(&list, None, insert("0"));
    open.bulk(&root, &[0], set_all("n", "2"));
    let laid = View::of(&open, &list).laid;
    let export = || {
        let mut out = Vec::new();
        let work = Ordered {
            container: &list.container,
            laid: &laid,
            choice: Choice::Every,
            maker: &AsIs(FileKind::Jsonl),
            frame: &ordered_support::of_lines(),
            threads: NonZeroUsize::MIN,
            progress: &mut |_| (),
            before_finish: &mut || Ok(()),
        };
        let done = export_made(work, To::Stream(&mut out), &Cancel::new());
        done.map(|_| String::from_utf8(out).expect("UTF-8"))
    };
    let profile = || profile_over(&*list.container, &*laid, &Cancel::new());
    let code = |error: Error| error.code();
    bytes.1.store(true, Ordering::SeqCst);
    assert_eq!(export().map_err(code), Err(ErrorCode::Changed));
    bytes.1.store(true, Ordering::SeqCst);
    let refused = profile().map(|profile| profile.sampled);
    assert_eq!(refused.map_err(code), Err(ErrorCode::Changed));
    assert_eq!(export().map_err(code), Ok("0\n1\n2\n".to_owned()));
    assert_eq!(profile().expect("it reads").sampled, 3);

    // Without a record of the file nothing else is read before them.
    let bytes = Arc::new(FailsOnce(
        text.replace("1,2", "").into(),
        AtomicBool::new(false),
    ));
    let mut open = overlay_support::lines_of(Arc::clone(&bytes) as Arc<dyn ReadAt>);
    let (root, list) = (open.root(), open.inside(0, &[key("list")]));
    open.new_record(&list, None, insert("0"));
    open.bulk(&root, &[0], set_all("n", "2"));
    let laid = View::of(&open, &list).laid;
    bytes.1.store(true, Ordering::SeqCst);
    let refused = profile_over(&*list.container, &*laid, &Cancel::new());
    let refused = refused.map(|profile| profile.sampled);
    assert_eq!(refused.map_err(code), Err(ErrorCode::Changed));
}

/// Whoever asks for a count can hold a lock, and the disk can hang. So also the record around
/// a list is only read by the threads of the pass.
#[test]
fn a_count_reads_nothing() {
    let text = "{\"list\":[1,2,10],\"n\":1}\n";
    let bytes = Arc::new(Counted(text.into(), AtomicUsize::new(0)));
    let mut open = overlay_support::lines_of(Arc::clone(&bytes) as Arc<dyn ReadAt>);
    let (root, list) = (open.root(), open.inside(0, &[key("list")]));
    open.new_record(&list, None, insert("0"));
    open.bulk(&root, &[0], set_all("n", "2"));
    let before = open.changes.overlay();
    let second = u64::try_from(text.find("2,10").expect("it is there")).expect("a place");
    open.change(&list, second, NewChange::Delete);
    let after = open.changes.overlay();
    let read = || bytes.1.load(Ordering::SeqCst);

    let passes = Passes::new();
    let (first, next) = (View::over(&before, &list), View::over(&after, &list));
    let begun = read();
    let filtered = first.filter(&passes, b'0');
    let count = filtered.count();
    assert_eq!((count.total, count.done), (None, false));
    let differs = after.differs_from(&before, &list);
    let laid = Arc::clone(&next.laid);
    let changed = filtered.after_change(laid, differs, 1, false, Arc::new(|| ()));
    let count = changed.count();
    assert_eq!((count.total, count.done), (None, false));
    assert_eq!(read(), begun, "it was read on this thread");

    let _workers = workers(&passes, 2);
    for (filtered, total) in [(&filtered, 4), (&changed, 3)] {
        wait_until_done(filtered);
        let count = filtered.count();
        assert_eq!((count.total, count.checked), (Some(total), total));
        assert_eq!(count.matched, 2);
    }
}

#[test]
fn a_window_of_new_records_reads_nothing() {
    let bytes = Arc::new(Counted(b"1\n2\n3\n".to_vec(), AtomicUsize::new(0)));
    let mut open = overlay_support::lines_of(Arc::clone(&bytes) as Arc<dyn ReadAt>);
    let root = open.root();
    let mut ids = Vec::new();
    for _ in 0..10 {
        ids.push(open.new_record(&root, Some(RecordId::File(2)), insert("22")));
    }
    let view = View::of(&open, &root);
    let from = RowPlace::New(ids[4]);
    let before = bytes.1.load(Ordering::SeqCst);
    for direction in [Forward, Backward] {
        for count in 1..=5 {
            let (rows, end) = view.window(from, (direction, true), count);
            assert_eq!((rows.len(), end), (count, End::More));
        }
    }
    assert_eq!(bytes.1.load(Ordering::SeqCst), before);
}

/// The index of a document knows a record before it knows its chunk.
#[test]
fn a_large_record_is_marked_before_its_chunk_is_known() {
    let unknown = |root: &Place, laid: &Arc<dyn Laid>| {
        let cut = ordered_support::Cut::new(Arc::clone(&root.container), 1).knows(0, 0);
        let laid = Arc::clone(laid);
        let container = Arc::new(cut);
        let mut rows = View { container, laid }.first(9);
        rows.remove(0).mark
    };
    let mut open = document(&format!("[{}]", wide(65 * MIB)));
    let root = open.root();
    open.change(&root, 1, set(&[item(1)], "9"));
    let laid = open.changes.overlay().over(&root);
    assert_eq!(unknown(&root, &laid), Some(Mark::Edited));

    // More changes than a record that is opened can have, all behind its first MiB.
    let items = "1,".repeat(CURRENT_SPLICES_MAX);
    let head = "p".repeat(size(MIB));
    let mut open = document(&format!("[[\"{head}\",[{items}1]]]"));
    let root = open.root();
    let list = open.inside(1, &[item(1)]);
    open.try_bulk(&list, every(&list), set_all("", "2"))
        .expect("made");
    let laid = open.changes.overlay().over(&root);
    assert_eq!(unknown(&root, &laid), Some(Mark::Edited));
    assert_eq!(View::of(&open, &root).first(1)[0].mark, Some(Mark::Edited));
}

/// An answer of the file ends early when it covers many bytes. The new rows behind its last
/// record are still in it.
#[test]
fn a_window_ends_behind_a_large_record() {
    let large = |letter: &str| format!("\"{letter}{}\"", "-".repeat(5 << 20));
    let text = ["a", "b", "c"].map(large).join("\n");
    let mut open = lines(&text);
    let root = open.root();
    let starts: Vec<u64> = overlay_support::records(&root)
        .iter()
        .map(|one| one.start)
        .collect();
    for start in &starts {
        open.new_record(&root, Some(RecordId::File(*start)), insert("1"));
    }
    open.new_record(&root, None, insert("0"));
    let view = View::of(&open, &root);
    let short = |rows: Vec<String>| -> Vec<String> {
        rows.iter()
            .map(|row| row.chars().take(2).collect())
            .collect()
    };
    let (rows, end) = view.window(TOP, (Forward, true), 9);
    assert_eq!(
        (short(rows), end),
        (labels(&["0+", "\"a", "1+"]), End::More)
    );
    let (rows, end) = view.window(record(starts[2]), (Backward, true), 9);
    assert_eq!((short(rows), end), (labels(&["\"c"]), End::More));
    let all = ["0+", "\"a", "1+", "\"b", "1+", "\"c", "1+"];
    assert_eq!(short(view.chain(TOP, (Forward, true), 9)), all);
    assert_eq!(short(view.chain(BOTTOM, (Backward, true), 9)), all);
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
    let cancelled = Cancel::new();
    cancelled.cancel();
    let mut all = Vec::new();
    while let Some(part) = every.next(&Cancel::new()).expect("it reads") {
        assert!((1..=1_024).contains(&part.len()));
        // Also where it has all that it needs and reads nothing.
        let error = every.next(&cancelled).expect_err("it was stopped");
        assert_eq!(error.code(), ErrorCode::Cancelled);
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

/// What is wrong with a [`NotTheSame`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Wrong {
    /// A chunk that has not been counted has fewer records than its marks say.
    Fewer,
    /// The record from which the next ones are asked for is not there.
    Gone,
    /// There is no next record, and yet it is not the end.
    NoEnd(End),
}

/// A container that is not any more what its index says.
struct NotTheSame(Arc<dyn Container>, Wrong);

impl Container for NotTheSame {
    fn kind(&self) -> ContainerKind {
        self.0.kind()
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        self.0.bytes()
    }

    fn extent(&self) -> Extent {
        self.0.extent()
    }

    fn progress(&self) -> Progress {
        self.0.progress()
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        self.0.syntax_error()
    }

    fn focus(&self, offset: u64) {
        self.0.focus(offset);
    }

    fn index(&self, cancel: &Cancel) -> Result<(), Error> {
        self.0.index(cancel)
    }

    fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error> {
        match (self.1, query.from) {
            (Wrong::Gone, At::Record(start)) => Err(Error::BadId {
                place: start.to_string(),
            }),
            (Wrong::NoEnd(end), At::Record(_)) => Ok(Found {
                records: Vec::new(),
                end,
            }),
            _ => self.0.records(query, cancel),
        }
    }

    fn chunks(&self) -> Chunks {
        self.0.chunks()
    }

    fn chunk(&self, index: u64) -> Option<Chunk> {
        let chunk = self.0.chunk(index)?;
        let first = chunk.first.filter(|_| self.1 != Wrong::Fewer);
        Some(Chunk { first, ..chunk })
    }

    fn chunk_at(&self, offset: u64) -> Option<u64> {
        self.0.chunk_at(offset)
    }

    fn walk(
        &self,
        chunk: &Chunk,
        how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        self.0.walk(chunk, how, each)
    }

    fn pick(
        &self,
        chunk: &Chunk,
        positions: &[u32],
        cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        let mut records = self.0.pick(chunk, positions, cancel)?;
        if self.1 == Wrong::Fewer {
            records.pop();
        }
        Ok(records)
    }
}

/// It must not end as if that were all, nor take a changed record for one that is not.
#[test]
fn an_export_ends_when_the_file_is_another_one() {
    let mut open = lines("1\n2\n3\n");
    let root = open.root();
    open.change(&root, 2, replace("22"));
    open.change(&root, 4, replace("33"));
    let laid = View::of(&open, &root).laid;
    let wrong = [
        Wrong::Fewer,
        Wrong::Gone,
        Wrong::NoEnd(End::More),
        Wrong::NoEnd(End::Pending),
    ];
    for wrong in wrong {
        let container = Arc::new(NotTheSame(Arc::clone(&root.container), wrong));
        let mut rows = every_row(container, Arc::clone(&laid));
        let error = loop {
            match rows.next(&Cancel::new()) {
                Ok(Some(_)) => {}
                Ok(None) => panic!("it ends without a word: {wrong:?}"),
                Err(error) => break error,
            }
        };
        assert_eq!(error.code(), ErrorCode::Changed, "{wrong:?}");
    }
}

// ------------------------------------------------------------------ 2. texts

impl View {
    /// The rows from the first one on.
    #[track_caller]
    fn first(&self, count: usize) -> Vec<Row> {
        self.ask(TOP, (Forward, true), count)
            .expect("it reads")
            .rows
    }

    #[track_caller]
    fn draw(&self, row: &Row, whole: bool) -> DrawnRow {
        let drawn = draw_row(&*self.container, &*self.laid, row, whole, &Cancel::new());
        drawn.expect("it reads")
    }

    fn read(
        &self,
        row: &Row,
        path: &[PathStep],
        full: bool,
    ) -> Result<bigjson_core::doc::Opened, Error> {
        read_row(
            &*self.container,
            &*self.laid,
            row,
            path,
            full,
            &Cancel::new(),
        )
    }

    #[track_caller]
    fn text(&self, row: &Row, path: &[PathStep]) -> String {
        let opened = self.read(row, path, false).expect("it reads");
        let Content::Text(text) = opened.content else {
            panic!("it is no text: {opened:?}");
        };
        assert_eq!(opened.bytes, text.len() as u64);
        text
    }
}

fn size(bytes: u64) -> usize {
    usize::try_from(bytes).expect("it is in memory")
}

#[test]
fn a_row_shows_the_text_of_now() {
    let long = "p".repeat(size(2 * ONE_LINE_MAX_BYTES));
    let texts = [
        "{\"a\":1, \"b\":{\"c\":2}, \"a\":3}".to_owned(),
        format!("{{\"p\":\"{long}\",\"z\":1}}"),
        "{\"a\":7}".to_owned(),
        "[1,2".to_owned(),
    ];
    let mut open = lines(&texts.join("\n"));
    let root = open.root();
    let starts: Vec<u64> = overlay_support::records(&root)
        .iter()
        .map(|one| one.start)
        .collect();
    open.change(&root, starts[0], set(&[key("a")], "\"new\""));
    open.change(&root, starts[0], rename(&[key("b"), key("c")], "d"));
    open.change(&root, starts[1], set(&[key("z")], "22"));
    open.bulk(&root, &[0, 2], set_all("e", "[ 5 ]"));
    let view = View::of(&open, &root);
    let rows = view.first(4);
    let drawn: Vec<DrawnRow> = rows.iter().map(|row| view.draw(row, false)).collect();

    // Of the doubled names it is the last one. A new member is a change of its object.
    let first = "{\"a\":1, \"b\":{\"d\":2}, \"a\":\"new\", \"e\":[ 5 ]}";
    let one_line = "{\"a\":1,\"b\":{\"d\":2},\"a\":\"new\",\"e\":[5]}";
    assert_eq!(drawn[0].drawn.line.text, one_line);
    assert!(!drawn[0].drawn.line.cut);
    assert_eq!(drawn[0].drawn.bytes, Some(first.len() as u64));
    assert_eq!(drawn[0].drawn.validity, Validity::Valid);
    let changed = |row: &DrawnRow| row.changed.clone();
    let laid = overlay_support::now(
        &open.changes.overlay(),
        &root,
        &overlay_support::records(&root)[0],
    );
    assert_eq!(changed(&drawn[0]), laid.expect("it is edited").changed);
    assert!(changed(&drawn[0]).contains(&vec![key("a")]));
    assert!(changed(&drawn[0]).contains(&vec![key("b"), key("d")]));
    assert_eq!(view.draw(&rows[0], true).drawn.line.text, first);

    // A change that is not on the screen is told.
    let line = &drawn[1].drawn.line;
    assert!(line.cut);
    assert_eq!(line.text.len() as u64, ONE_LINE_MAX_BYTES);
    assert_eq!(drawn[1].drawn.bytes, Some(texts[1].len() as u64 + 1));
    assert_eq!(changed(&drawn[1]), [vec![key("z")]]);

    assert_eq!(drawn[2].drawn.line.text, "{\"a\":7,\"e\":[5]}");
    // One without changes is that of the file.
    assert_eq!(
        drawn[3].drawn,
        draw(&*root.container, &overlay_support::records(&root)[3], false).expect("it reads")
    );
    assert_eq!(changed(&drawn[3]), Vec::<Vec<PathStep>>::new());

    // With more ways than are told it is the whole record.
    for (items, ways) in [
        (CHANGED_PATHS_MAX, CHANGED_PATHS_MAX),
        (CHANGED_PATHS_MAX + 1, 1),
    ] {
        let mut open = document(&format!("[[{}1]]", "1,".repeat(items - 1)));
        let root = open.root();
        open.bulk(&root, &[0], set_all("[]", "2"));
        let view = View::of(&open, &root);
        let drawn = view.draw(&view.first(1)[0], false);
        assert_eq!(drawn.changed.len(), ways);
        assert_eq!(drawn.changed[0].is_empty(), ways == 1);
    }
}

#[test]
fn a_new_name_of_a_member() {
    let text = "{\"a\": 1, \"b\": {\"c\": 2}, \"d\": 3}";
    let mut open = document(text);
    let root = open.root();
    let long = "n".repeat(size(ONE_LINE_MAX_BYTES) + 1);
    open.change(&root, find(text, "\"a\""), rename(&[], "a \"new\" one"));
    open.change(&root, find(text, "\"b\""), set(&[key("c")], "22"));
    open.change(&root, find(text, "\"d\""), rename(&[], &long));
    open.change(&root, find(text, "\"d\""), NewChange::Delete);
    let view = View::of(&open, &root);
    let rows = view.first(3);
    let drawn: Vec<DrawnRow> = rows.iter().map(|row| view.draw(row, false)).collect();
    let keys: Vec<_> = drawn.iter().map(|row| row.drawn.key.as_deref()).collect();
    // Cut like one of the file.
    let cut = format!("{}…", &long[1..]);
    assert_eq!(keys, [Some("a \"new\" one"), Some("b"), Some(&*cut)]);
    let lines: Vec<_> = drawn.iter().map(|row| &*row.drawn.line.text).collect();
    assert_eq!(lines, ["1", "{\"c\":22}", "3"]);
    assert_eq!(view.text(&rows[0], &[]), "1");
    let marks: Vec<_> = rows.iter().map(|row| row.mark).collect();
    let expected = [Mark::Edited, Mark::Edited, Mark::Deleted];
    assert_eq!(marks, expected.map(Some));
}

#[test]
fn a_deleted_row_shows_what_was_there() {
    let mut open = lines("{\"a\":1}\n{\"a\":2}\n");
    let root = open.root();
    open.change(&root, 0, set(&[key("a")], "11"));
    open.change(&root, 0, NewChange::Delete);
    open.bulk(&root, &[1], Action::Delete);
    let view = View::of(&open, &root);
    let rows = view.first(2);
    for (row, text) in rows.iter().zip(["{\"a\":11}", "{\"a\":2}"]) {
        assert_eq!(row.mark, Some(Mark::Deleted));
        assert_eq!(view.draw(row, false).drawn.line.text, text);
        assert_eq!(view.text(row, &[]), text);
    }
}

#[test]
fn a_new_row_has_its_own_text() {
    let mut open = document("[{\"a\": 1}]");
    let root = open.root();
    open.new_record(
        &root,
        Some(RecordId::File(1)),
        insert("{\"b\": [1, {\"c\": 2}]}"),
    );
    let long = format!("\"{}\"", "p".repeat(size(ONE_LINE_MAX_BYTES)));
    open.new_record(&root, None, insert(&long));
    let view = View::of(&open, &root);
    let rows = view.first(3);
    let text = "{\"b\": [1, {\"c\": 2}]}";
    let drawn = view.draw(&rows[2], false);
    assert_eq!(drawn.drawn.line.text, "{\"b\":[1,{\"c\":2}]}");
    assert_eq!(drawn.drawn.bytes, Some(text.len() as u64));
    assert_eq!(
        (drawn.drawn.key, drawn.drawn.validity),
        (None, Validity::Valid)
    );
    // All of it is new, and its mark says so.
    assert_eq!(drawn.changed, Vec::<Vec<PathStep>>::new());
    assert_eq!(view.draw(&rows[2], true).drawn.line.text, text);
    assert!(view.draw(&rows[0], false).drawn.line.cut);
    assert_eq!(view.text(&rows[2], &[]), text);
    assert_eq!(view.text(&rows[2], &[key("b"), item(1), key("c")]), "2");
    let error = view
        .read(&rows[2], &[key("x")], false)
        .expect_err("it is not there");
    assert_eq!(error.code(), ErrorCode::BadId);
    assert!(
        gone_at(&error).contains(&rows[2].id().to_string()),
        "{error:?}"
    );
}

#[test]
fn a_value_is_read_from_the_text_of_now() {
    let mut open = lines("{\"a\":1,\"b\":{\"c\":2}}\n{\"a\":1}\n");
    let root = open.root();
    open.change(&root, 0, set(&[key("a")], "{\"new\":[7,8]}"));
    open.change(&root, 0, rename(&[key("b")], "e"));
    let view = View::of(&open, &root);
    let rows = view.first(2);
    assert_eq!(view.text(&rows[0], &[key("a"), key("new"), item(1)]), "8");
    assert_eq!(view.text(&rows[0], &[key("e")]), "{\"c\":2}");
    assert_eq!(view.text(&rows[1], &[key("a")]), "1");
    let error = view
        .read(&rows[0], &[key("b")], false)
        .expect_err("it has another name");
    assert_eq!(error.code(), ErrorCode::BadId);
    assert!(gone_at(&error).contains("0 → \"b\""), "{error:?}");

    // The size is that of now, whatever it is in the file.
    let most = size(COPY_MAX_BYTES);
    for (in_file, now, is_read) in [
        (most - 1, "22", true),
        (most, "22", false),
        (most, "2", true),
        (most + 1, "2", false),
    ] {
        let pad = "p".repeat(in_file - "{\"p\":\"\",\"n\":1}".len());
        let mut open = lines(&format!("{{\"p\":\"{pad}\",\"n\":1}}\n"));
        let root = open.root();
        open.change(&root, 0, set(&[key("n")], now));
        let view = View::of(&open, &root);
        let row = &view.first(1)[0];
        let bytes = (in_file + now.len() - 1) as u64;
        match view.read(row, &[], true) {
            Ok(opened) => {
                assert!(is_read, "{in_file} {now}");
                assert_eq!(opened.bytes, bytes);
                let Content::Text(text) = opened.content else {
                    panic!("it is no text");
                };
                assert!(text.ends_with(&format!("\"n\":{now}}}")));
            }
            Err(Error::TooLarge { bytes: told, limit }) => {
                assert!(!is_read, "{in_file} {now}");
                assert_eq!((told, limit), (bytes, COPY_MAX_BYTES));
            }
            Err(error) => panic!("{error}"),
        }
        let n = view.read(row, &[key("n")], true).expect("it is small");
        assert_eq!(n.content, Content::Text(now.to_owned()));
    }
    // It becomes small enough only by the change.
    let pad = "p".repeat(most);
    let mut open = lines(&format!("{{\"p\":\"{pad}\",\"n\":1}}\n"));
    let root = open.root();
    open.change(&root, 0, set(&[key("p")], "0"));
    let view = View::of(&open, &root);
    let opened = view
        .read(&view.first(1)[0], &[], true)
        .expect("it is small now");
    assert_eq!(
        opened.content,
        Content::Text("{\"p\":0,\"n\":1}".to_owned())
    );
}

/// The parts of what is opened, with each stub as its way.
fn outline(content: Content) -> Vec<String> {
    let Content::Outline(outline) = content else {
        panic!("it is no outline: {content:?}");
    };
    assert!(!outline.cut);
    let part = |part| match part {
        OutlinePart::Text(text) => text,
        OutlinePart::Stub(stub) => format!("{:?} {}", stub.path, stub.bytes),
    };
    outline.parts.into_iter().map(part).collect()
}

/// `a` lies in the first MiB and `b` in the last one.
fn seventy() -> String {
    format!(
        "{{\"a\":1,\"p\":\"{}\",\"b\":2}}",
        "p".repeat(size(70 * MIB))
    )
}

#[test]
fn a_large_record_with_changes() {
    if !alone("a_large_record_with_changes") {
        return;
    }
    let text = seventy();
    let mut open = lines(&format!("{text}\n1\n"));
    let root = open.root();
    open.change(&root, 0, set(&[key("a")], "11"));
    open.change(&root, 0, set(&[key("b")], "22"));
    // It is too large for this one.
    open.bulk(&root, &[0, 1], set_all("c", "3"));
    let view = View::of(&open, &root);
    let before = held_from_now();
    let row = &view.first(1)[0];
    assert_eq!(row.mark, Some(Mark::Edited));
    let drawn = view.draw(row, true);
    assert!(drawn.drawn.line.text.starts_with("{\"a\":11,\"p\":\"ppp"));
    assert!(drawn.drawn.line.cut);
    assert_eq!(drawn.drawn.validity, Validity::Unchecked);
    // Only its beginning was looked at, so the size is that in the file.
    assert_eq!(drawn.drawn.bytes, Some(text.len() as u64));
    assert_eq!(drawn.changed, [vec![key("a")]]);
    let drawn = held("VmHWM:").saturating_sub(before);

    let opened = view.read(row, &[], false).expect("it can be opened");
    assert_eq!(opened.bytes, text.len() as u64 + 2);
    assert_eq!(opened.validity, Validity::Valid);
    let stub = format!("[Key(\"p\")] {}", 70 * MIB + 2);
    let parts = ["{\"a\":11,\"p\":".to_owned(), stub, ",\"b\":22}".to_owned()];
    assert_eq!(outline(opened.content), parts);
    assert_eq!(view.text(row, &[key("b")]), "22");
    let error = view
        .read(row, &[], true)
        .expect_err("it is too large to copy");
    assert_eq!(error.code(), ErrorCode::TooLarge);
    let most = held("VmHWM:").saturating_sub(before);
    println!("a row held {drawn} bytes, with what was opened {most}");
    assert!(drawn <= 8 * MIB, "{drawn}");
    assert!(most <= 16 * MIB, "{most}");

    open.bulk(&root, &[0], Action::Delete);
    let view = View::of(&open, &root);
    let row = &view.first(1)[0];
    assert_eq!(row.mark, Some(Mark::Deleted));
    assert!(
        view.draw(row, false)
            .drawn
            .line
            .text
            .starts_with("{\"a\":11,")
    );
    assert_eq!(view.text(row, &[key("b")]), "22");
}

/// What a bulk change makes of long records is worked out for a few of them at a time.
#[test]
fn many_threads_draw_long_records() {
    const THREADS: usize = 8;
    if !alone("many_threads_draw_long_records") {
        return;
    }
    let line = format!("{{\"a\":1,\"p\":\"{}\"}}\n", "p".repeat(size(15 * MIB)));
    let mut open = lines(&line.repeat(THREADS));
    let root = open.root();
    let all: Vec<usize> = (0..THREADS).collect();
    open.bulk(&root, &all, set_all("a", "2"));
    let view = View::of(&open, &root);
    let before = held_from_now();
    thread::scope(|scope| {
        for at in all {
            let (view, start) = (&view, (at * line.len()) as u64);
            scope.spawn(move || {
                let found = view
                    .ask(record(start), (Forward, true), 1)
                    .expect("it reads");
                let row = &found.rows[0];
                let drawn = view.draw(row, false);
                assert!(drawn.drawn.line.text.starts_with("{\"a\":2,"));
                assert_eq!(view.text(row, &[key("a")]), "2");
            });
        }
    });
    let most = held("VmHWM:").saturating_sub(before);
    println!("{THREADS} threads held {most} bytes");
    // Each record is in memory a few times while it is worked out.
    assert!(most <= 250 * MIB, "{most}");
}

/// When the changes in the first MiB make the text shorter, what was behind it comes near.
/// The changes there are not known in a row, so it ends before.
#[test]
fn a_row_never_shows_an_old_value() {
    let head = "p".repeat(size(MIB));
    let rest = "r".repeat(size(65 * MIB));
    let text = format!("{{\"a\":\"{head}\",\"b\":1,\"c\":1,\"d\":\"{rest}\"}}\n");
    let mut open = lines(&text);
    let root = open.root();
    open.change(&root, 0, set(&[key("a")], "0"));
    open.change(&root, 0, set(&[key("b")], "2"));
    let view = View::of(&open, &root);
    let row = &view.first(1)[0];
    let drawn = view.draw(row, true).drawn;
    assert_eq!((&*drawn.line.text, drawn.line.cut), ("{\"a\":0", true));
    assert_eq!(drawn.validity, Validity::Unchecked);
    assert_eq!(drawn.bytes, Some(text.len() as u64 - 1));

    // The same in a record of less than 64 MiB with too many changes to open it.
    let items = "1,".repeat(CURRENT_SPLICES_MAX);
    let text = format!("{{\"a\":\"{head}\",\"b\":[{items}1]}}\n");
    let mut open = lines(&text);
    let root = open.root();
    let list = open.inside(0, &[key("b")]);
    open.change(&root, 0, set(&[key("a")], "0"));
    open.try_bulk(&list, every(&list), set_all("", "2"))
        .expect("made");
    let view = View::of(&open, &root);
    let row = &view.first(1)[0];
    assert_eq!(row.mark, Some(Mark::Edited));
    let drawn = view.draw(row, false).drawn;
    assert!(!drawn.line.text.contains('1'), "{}", drawn.line.text);
    assert!(drawn.line.text.starts_with("{\"a\":0") && drawn.line.cut);

    // When they make the text longer, a row needs none of those that are missing. But then its
    // size is not known.
    let text = format!("{{\"b\":[{items}1]}}\n");
    let mut open = lines(&text);
    let root = open.root();
    let list = open.inside(0, &[key("b")]);
    open.try_bulk(&list, every(&list), set_all("", "22"))
        .expect("made");
    let view = View::of(&open, &root);
    let drawn = view.draw(&view.first(1)[0], false).drawn;
    assert!(drawn.line.text.starts_with("{\"b\":[22,22,") && drawn.line.cut);
    assert_eq!(drawn.bytes, Some(text.len() as u64 - 1));

    // One that is known whole is shown whole, however much shorter it has got.
    let mut open = lines(&format!("{{\"a\":\"{head}\",\"b\":1}}\n"));
    let root = open.root();
    open.change(&root, 0, set(&[key("a")], "0"));
    let view = View::of(&open, &root);
    let row = &view.first(1)[0];
    let drawn = view.draw(row, false).drawn;
    assert_eq!(
        (&*drawn.line.text, drawn.line.cut),
        ("{\"a\":0,\"b\":1}", false)
    );
    assert_eq!((drawn.bytes, drawn.validity), (Some(13), Validity::Valid));
}

/// The size is the one of now, wherever in the record its changes are.
#[test]
fn a_row_of_a_large_record_has_its_size() {
    let long = "p".repeat(size(2 * MIB));
    let text = format!("{{\"a\":1,\"b\":\"{long}\",\"c\":1}}\n");
    for (names, more) in [(&["a"][..], 3), (&["c"], 3), (&["a", "c"], 6)] {
        let mut open = lines(&text);
        let root = open.root();
        for name in names {
            open.change(&root, 0, set(&[key(name)], "1000"));
        }
        let view = View::of(&open, &root);
        let drawn = view.draw(&view.first(1)[0], false).drawn;
        assert_eq!(drawn.bytes, Some(text.len() as u64 - 1 + more), "{names:?}");
    }
}

/// All records of a container. `set_of` is slow for so many.
fn every(at: &Place) -> Frozen {
    let chunks = overlay_support::chunks(at);
    let end = at.container.progress().records + 1;
    let first = |chunk: &Chunk| chunk.first.expect("known");
    let ends: Vec<u64> = chunks.iter().skip(1).map(first).chain([end]).collect();
    let all = chunks.iter().zip(ends).map(|(chunk, end)| {
        let count = u32::try_from(end - first(chunk)).expect("a chunk");
        (*chunk, count, (0..count).collect())
    });
    Frozen::from_positions(all.collect(), Vec::new())
}

#[test]
fn too_many_places() {
    for more in [0, 1] {
        let count = CURRENT_SPLICES_MAX + more;
        let mut open = document(&format!("[7,[{}1]]", "1,".repeat(count - 1)));
        let (root, list) = (open.root(), open.inside(3, &[]));
        open.try_bulk(&list, every(&list), set_all("", "2"))
            .expect("made");
        let view = View::of(&open, &root);
        let row = &view.first(2)[1];
        assert_eq!(row.mark, Some(Mark::Edited));
        let drawn = view.draw(row, false);
        assert!(drawn.drawn.line.text.starts_with("[2,2,2") && drawn.drawn.line.cut);
        assert_eq!(drawn.changed, [Vec::new()]);
        let opened = view.read(row, &[item(0)], false);
        if more == 0 {
            assert_eq!(
                opened.expect("it can be opened").content,
                Content::Text("2".to_owned())
            );
        } else {
            assert_eq!(
                opened.expect_err("it has too many").code(),
                ErrorCode::TooLarge
            );
        }
    }
}

/// The index has found where a member starts and not where it ends.
#[test]
fn a_member_that_goes_on_can_be_drawn() {
    let text = "{\"a\": {\"b\": 1, \"c\": 2}, \"d\": 3}";
    let mut open = document(text);
    let root = open.root();
    open.change(&root, 1, set(&[key("b")], "11"));
    let view = View::of(&open, &root);
    let mut row = view.first(1).remove(0);
    let RowOf::File(record) = &mut row.of else {
        panic!("it is in the file");
    };
    record.text_end = None;
    let drawn = view.draw(&row, false);
    assert_eq!(drawn.drawn.line.text, "{\"b\":11,\"c\":2}");
    assert_eq!((drawn.drawn.bytes, drawn.drawn.line.cut), (None, false));
    assert_eq!(drawn.drawn.key.as_deref(), Some("a"));
    assert_eq!(view.text(&row, &[]), "{\"b\": 11, \"c\": 2}");
    assert_eq!(view.text(&row, &[key("b")]), "11");
}

/// Runs only its own test, in a process of its own: other tests take memory, too.
fn alone(test: &str) -> bool {
    const ALONE: &str = "BIGJSON_TEST_ALONE";
    if std::env::var_os(ALONE).is_some() {
        return true;
    }
    let program = std::env::current_exe().expect("this program has a path");
    let output = std::process::Command::new(program)
        .args(["--exact", test, "--nocapture"])
        .env(ALONE, "1")
        .output()
        .expect("the test starts once more");
    let text = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{text}\n{errors}");
    assert!(text.contains("1 passed"), "{text}");
    print!("{text}");
    false
}

/// Bytes of memory of this process, from its status. 0 where nobody tells.
fn held(name: &str) -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find_map(|line| line.strip_prefix(name));
    let number = line.and_then(|line| line.split_whitespace().next());
    number
        .and_then(|number| number.parse::<u64>().ok())
        .unwrap_or(0)
        * KIB
}

/// Lets the peak begin at what is held now.
fn held_from_now() -> u64 {
    // Only Linux has it, and only there is it looked at.
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    held("VmHWM:")
}
