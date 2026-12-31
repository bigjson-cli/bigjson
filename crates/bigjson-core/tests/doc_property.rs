//! `doc` against parsed values, and at the borders that the design spec names.

mod generated;

use std::borrow::Cow;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant, SystemTime};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{
    Chunk, Chunks, Container, Direction, End, Extent, Found, LongRecords, Place, Progress, Query,
    Record, SyntaxError, Walk, Walked,
};
use bigjson_core::doc::{Containers, Content, Opened, Outline, OutlinePart, draw, read_value};
use bigjson_core::error::{Error, ErrorCode};
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::ContainerKind;
use bigjson_core::limits::{
    BEGINNING_BYTES, CHUNK_BYTES, COPY_MAX_BYTES, DRAW_CHECK_MAX_BYTES, NESTED_INDEX_ABOVE_BYTES,
    ONE_LINE_MAX_BYTES, OUTLINE_MAX_BYTES, STUB_ABOVE_BYTES, WHOLE_TEXT_MAX_BYTES,
};
use bigjson_core::path::{ContainerPath, PathStep};
use bigjson_core::record::RecordNumber;
use bigjson_core::saved::{IndexFolder, Seal};
use bigjson_core::scan::{JsonError, JsonFault, Validity, children, decode_string, validate};
use bigjson_core::source::{Identity, ReadAt};
use bigjson_core::span::Span;
use generated::{Json, container, decoded, json, spaces, without_repeated_names};
use proptest::prelude::*;

/// How long a test waits for another thread before it fails.
const PATIENCE: Duration = Duration::from_secs(60);

/// Gives at most 7 bytes for each read.
struct Trickle(Vec<u8>);

impl ReadAt for Trickle {
    fn size(&self) -> u64 {
        self.0.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let count = buffer.len().min(7);
        self.0.read_at(offset, &mut buffer[..count])
    }
}

/// A read that needs a byte from `open` on waits until the gate is lifted.
struct Gate {
    bytes: Vec<u8>,
    open: Mutex<u64>,
    lifted: Condvar,
}

impl Gate {
    fn new(bytes: Vec<u8>, open: u64) -> Arc<Self> {
        Arc::new(Self {
            bytes,
            open: Mutex::new(open),
            lifted: Condvar::new(),
        })
    }

    fn lift(&self) {
        *self.open.lock().expect("no panic") = u64::MAX;
        self.lifted.notify_all();
    }
}

impl ReadAt for Gate {
    fn size(&self) -> u64 {
        self.bytes.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let end = self.size().min(offset + buffer.len() as u64);
        let open = self.open.lock().expect("no panic");
        drop(self.lifted.wait_while(open, |open| end > *open));
        self.bytes.read_at(offset, buffer)
    }
}

/// Counts the bytes that are read, and sets a signal after a number of them.
struct Counter<R> {
    bytes: R,
    read: AtomicU64,
    cancel_after: u64,
    cancel: Cancel,
}

impl<R: ReadAt> Counter<R> {
    fn new(bytes: R) -> Arc<Self> {
        Self::cancelling(bytes, u64::MAX, Cancel::new())
    }

    fn cancelling(bytes: R, cancel_after: u64, cancel: Cancel) -> Arc<Self> {
        Arc::new(Self {
            bytes,
            read: AtomicU64::new(0),
            cancel_after,
            cancel,
        })
    }

    fn read(&self) -> u64 {
        self.read.load(Ordering::Relaxed)
    }
}

impl<R: ReadAt> ReadAt for Counter<R> {
    fn size(&self) -> u64 {
        self.bytes.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let count = self.bytes.read_at(offset, buffer)?;
        let before = self.read.fetch_add(count as u64, Ordering::Relaxed);
        if before + count as u64 > self.cancel_after {
            self.cancel.cancel();
        }
        Ok(count)
    }
}

fn open(bytes: impl ReadAt + 'static) -> Arc<dyn Container> {
    Containers::new()
        .document(Arc::new(bytes), 0)
        .expect("it opens")
}

fn indexed(bytes: impl ReadAt + 'static) -> Arc<dyn Container> {
    let root = open(bytes);
    root.index(&Cancel::new()).expect("it reads");
    root
}

fn ask(container: &dyn Container, from: Place, direction: Direction, count: usize) -> Found {
    let query = Query {
        from,
        direction,
        count,
        inclusive: true,
    };
    container.records(&query, &Cancel::new()).expect("it reads")
}

fn all(container: &dyn Container) -> Vec<Record> {
    let mut records = ask(container, Place::Number(1), Direction::Forward, usize::MAX).records;
    while let Some(last) = records.last() {
        let query = Query {
            from: Place::Record(last.start),
            direction: Direction::Forward,
            count: usize::MAX,
            inclusive: false,
        };
        let more = container.records(&query, &Cancel::new()).expect("it reads");
        if more.records.is_empty() {
            assert_eq!(more.end, End::End);
            break;
        }
        records.extend(more.records);
    }
    records
}

/// The records that a container in memory has, by `scan`.
fn expected(text: &[u8]) -> Vec<Record> {
    children(text)
        .map(|child| child.expect("it is valid"))
        .zip(1..)
        .map(|(child, number)| Record {
            start: child.key.unwrap_or(child.value.span).start,
            number: RecordNumber::Exact(number),
            key: child.key,
            text_start: child.value.span.start,
            text_end: Some(child.value.span.end),
        })
        .collect()
}

/// A container with enough records for several places in the index.
fn long_container() -> impl Strategy<Value = Json> {
    prop_oneof![
        8 => container(),
        1 => prop::collection::vec(json(), 60..150).prop_map(Json::List),
        1 => prop::collection::vec(json(), 60..150).prop_map(|items| {
            let name = |at: usize| format!("\"m{at}\"");
            Json::Object(items.into_iter().enumerate().map(|(at, item)| (name(at), item)).collect())
        }),
    ]
}

/// What a question for the neighbours of `records[at]` has to give.
fn answer(
    records: &[Record],
    at: usize,
    direction: Direction,
    inclusive: bool,
    count: usize,
) -> Found {
    let covered = |low: usize, high: usize| {
        records[high].text().expect("the end is known").end - records[low].start
    };
    let (range, more) = match direction {
        Direction::Forward => {
            let low = at + usize::from(!inclusive);
            let mut high = low;
            while high < records.len()
                && high - low < count
                && (high == low || covered(low, high - 1) <= CHUNK_BYTES)
            {
                high += 1;
            }
            (low..high, high < records.len())
        }
        Direction::Backward => {
            let high = at + usize::from(inclusive);
            let mut low = high;
            while low > 0
                && high - low < count
                && (high == low || covered(low, high - 1) <= CHUNK_BYTES)
            {
                low -= 1;
            }
            (low..high, low > 0)
        }
    };
    Found {
        records: records[range].to_vec(),
        end: if more { End::More } else { End::End },
    }
}

/// Asks for the neighbours of every `step`th record, in every way.
fn check_questions(root: &dyn Container, records: &[Record], count: usize, step: usize) {
    for (at, record) in records.iter().enumerate().step_by(step) {
        let before = at
            .checked_sub(1)
            .map_or(0, |before| records[before].start + 1);
        for direction in [Direction::Forward, Direction::Backward] {
            for inclusive in [true, false] {
                let expected = answer(records, at, direction, inclusive, count);
                for from in [
                    Place::Record(record.start),
                    Place::Number(at as u64 + 1),
                    Place::Offset(record.start),
                    Place::Offset(before),
                ] {
                    let query = Query {
                        from,
                        direction,
                        count,
                        inclusive,
                    };
                    let found = root.records(&query, &Cancel::new()).expect("it reads");
                    assert_eq!(found, expected, "{query:?}");
                }
            }
        }
    }
    let last = records.last().copied().into_iter().collect::<Vec<_>>();
    for from in [Place::Number(u64::MAX), Place::Offset(u64::MAX)] {
        let found = ask(root, from, Direction::Forward, 3);
        assert_eq!((&found.records, found.end), (&last, End::End));
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

    #[test]
    fn a_document_equals_its_parsed_value(
        value in long_container().prop_map(without_repeated_names),
        spaces in spaces(),
        count in 1usize..70,
    ) {
        let text = value.spaced(&spaces);
        let root = indexed(Trickle(text.clone().into_bytes()));
        prop_assert!(root.syntax_error().is_none());
        let records = all(&*root);
        prop_assert_eq!(&records, &expected(text.as_bytes()));
        let progress = root.progress();
        prop_assert!(progress.done);
        prop_assert_eq!(progress.records, records.len() as u64);
        let extent = root.extent();
        prop_assert!(extent.end_known);
        prop_assert_eq!(&text[extent.span.range()], text.trim_matches([' ', '\t', '\r', '\n']));
        prop_assert_eq!(progress.bytes, extent.span.len());

        let read = |record: &Record| {
            let span = record.text().expect("the end is known");
            serde_json::from_str::<serde_json::Value>(&text[span.range()]).expect("it is valid")
        };
        match value.parsed() {
            serde_json::Value::Array(items) => {
                prop_assert_eq!(root.kind(), ContainerKind::List);
                prop_assert_eq!(records.iter().map(read).collect::<Vec<_>>(), items);
            }
            serde_json::Value::Object(members) => {
                prop_assert_eq!(root.kind(), ContainerKind::Object);
                let found: serde_json::Map<_, _> = records
                    .iter()
                    .map(|record| {
                        let key = record.key.expect("a member has a key");
                        (decode_string(&text.as_bytes()[key.range()]).into_owned(), read(record))
                    })
                    .collect();
                prop_assert_eq!(records.len(), members.len());
                prop_assert_eq!(found, members);
            }
            _ => unreachable!("it is a container"),
        }
        check_questions(&*root, &records, count, 7);
        check_questions(&*indexed(text.into_bytes()), &records, count, 1);
    }

    #[test]
    fn every_error_ends_after_the_records_before_it(
        items in prop::collection::vec(json(), 1..90),
        spaces in spaces(),
        at in any::<prop::sample::Index>(),
    ) {
        let text = Json::List(items).spaced(&spaces);
        let whole = expected(text.as_bytes());
        let cut = &text.as_bytes()[..at.index(text.len())];
        // Without the closing bracket. White space after it does not count.
        prop_assume!(validate(cut).is_err());
        let root = indexed(cut.to_vec());
        let error = root.syntax_error().expect("the text is cut");
        prop_assert_eq!(Err(error.error), validate(cut));
        prop_assert!(root.progress().done);
        // Everything between the end of an item and the next one is white space
        // and a comma.
        let with_comma = whole
            .iter()
            .zip(whole.iter().skip(1))
            .take_while(|(record, next)| {
                let end = record.text().expect("the end is known").range().end;
                let next = next.range_start();
                cut.get(end..next.min(cut.len())).is_some_and(|between| between.contains(&b','))
            })
            .count();
        let records = all(&*root);
        prop_assert_eq!(&records[..with_comma], &whole[..with_comma]);
        // One more can be complete, with no comma after it.
        prop_assert!(records.len() <= with_comma + 1);
    }
}

trait RangeStart {
    fn range_start(&self) -> usize;
}

impl RangeStart for Record {
    fn range_start(&self) -> usize {
        usize::try_from(self.start).expect("it is in memory")
    }
}

/// Lifts the gate at the end, also when a check fails: otherwise the index would
/// wait for ever, and the test with it.
struct Lift<'a>(&'a Gate);

impl Drop for Lift<'_> {
    fn drop(&mut self) {
        self.0.lift();
    }
}

/// Runs the index on a thread of its own, up to the gate, then `check`, then
/// the rest of the index.
fn while_reading(gate: &Arc<Gate>, records: u64, check: impl FnOnce(&Containers, &dyn Container)) {
    let containers = Containers::new();
    let root = containers
        .document(Arc::clone(gate) as Arc<dyn ReadAt>, 0)
        .expect("it opens");
    std::thread::scope(|scope| {
        let lift = Lift(gate);
        let index = scope.spawn(|| root.index(&Cancel::new()));
        while root.progress().records < records {
            std::thread::sleep(Duration::from_millis(1));
        }
        check(&containers, &*root);
        assert!(!root.progress().done);
        drop(lift);
        index.join().expect("no panic").expect("it reads");
    });
    assert!(root.progress().done);
}

#[test]
fn records_are_there_before_the_end() {
    let item = format!("\"{}\"", "x".repeat(300));
    let text = format!("[{}]", vec![item; 1_000].join(","));
    let gate = Gate::new(text.into_bytes(), 100 * 1024);
    while_reading(&gate, 10, |_, root| {
        let first = ask(root, Place::Offset(0), Direction::Forward, 10);
        assert_eq!(first.records.len(), 10);
        assert_eq!(first.end, End::More);
        let reach = root.progress().reach;
        assert!(!root.extent().end_known);
        assert_eq!(root.extent().span.end, gate.size());
        let behind = ask(root, Place::Offset(reach + 1), Direction::Forward, 10);
        assert_eq!(behind.end, End::Pending);
        assert_eq!(behind.records.len(), 1);
        let far = ask(root, Place::Number(999), Direction::Forward, 10);
        assert_eq!((far.records.len(), far.end), (0, End::Pending));
        let query = Query {
            from: Place::Record(first.records[9].start + 1),
            direction: Direction::Forward,
            count: 1,
            inclusive: true,
        };
        let error = root
            .records(&query, &Cancel::new())
            .expect_err("no record starts there");
        assert_eq!(error.code(), ErrorCode::BadId);
    });
}

#[test]
fn the_member_that_is_being_read_is_listed() {
    let text = format!(
        "{{\"v\": 2, \"orders\": [{}7]}}",
        "{\"id\": 1}, ".repeat(100_000)
    );
    let gate = Gate::new(text.into_bytes(), 100 * 1024);
    while_reading(&gate, 2, |_, root| {
        let found = ask(root, Place::Number(1), Direction::Forward, 10);
        assert_eq!((found.records.len(), found.end), (2, End::Pending));
        let orders = found.records[1];
        assert_eq!((orders.start, orders.text_start), (9, 19));
        assert_eq!(orders.text_end, None);
        let again = ask(root, Place::Record(9), Direction::Backward, 10);
        assert_eq!((again.records, again.end), (found.records, End::End));
    });
}

#[test]
fn text_after_the_root_is_an_error() {
    let root = indexed(b"[1] x".to_vec());
    assert_eq!(all(&*root).len(), 1);
    let error = root.syntax_error().expect("there is one");
    assert_eq!(
        (error.error.fault, error.error.offset),
        (JsonFault::Trailing, 4)
    );
    assert_eq!(error.context, "x");
}

#[test]
fn a_scalar_root_is_one_record() {
    for text in ["42", " \"a b\"\n", "null"] {
        let root = indexed(text.as_bytes().to_vec());
        assert_eq!(root.kind(), ContainerKind::List);
        assert_eq!(root.syntax_error(), None);
        let records = all(&*root);
        assert_eq!(records.len(), 1);
        let span = records[0].text().expect("the end is known");
        assert_eq!(&text[span.range()], text.trim());
        assert_eq!(root.extent().span, span);
        check_questions(&*root, &records, 2, 1);
    }
}

#[test]
fn a_document_without_a_value_has_no_records() {
    for (text, fault, offset) in [
        ("", JsonFault::Empty, 0),
        (" \n", JsonFault::Empty, 2),
        ("  abc", JsonFault::Unexpected, 2),
        ("tru", JsonFault::Incomplete, 3),
    ] {
        let root = indexed(text.as_bytes().to_vec());
        assert_eq!(root.kind(), ContainerKind::List);
        let found = ask(&*root, Place::Offset(0), Direction::Forward, 5);
        assert_eq!((found.records.len(), found.end), (0, End::End), "{text:?}");
        let error = root.syntax_error().expect("there is one").error;
        assert_eq!((error.fault, error.offset), (fault, offset), "{text:?}");
    }
}

#[test]
fn a_byte_that_is_not_utf_8_outside_a_string_ends_the_document() {
    let root = indexed(b"[1, 2, \xff, 3]".to_vec());
    assert_eq!(all(&*root).len(), 2);
    let error = root.syntax_error().expect("there is one");
    assert_eq!(
        (error.error.fault, error.error.offset),
        (JsonFault::NotUtf8, 7)
    );
    assert_eq!(error.context, "\u{fffd}, 3]");
}

/// A list of strings, each of which takes `each` bytes with its comma.
fn list_of_strings(count: usize, each: usize) -> Vec<u8> {
    let item = format!("\"{}\"", "x".repeat(each - 3));
    format!("[{}]", vec![item; count].join(",")).into_bytes()
}

#[test]
fn an_index_goes_on_after_a_cancel() {
    let text = list_of_strings(60_000, 100);
    let whole = expected(&text);
    let cancel = Cancel::new();
    let root = Containers::new()
        .document(Counter::cancelling(text, 3_000_000, cancel.clone()), 0)
        .expect("it opens");
    let error = root.index(&cancel).expect_err("it is cancelled");
    assert_eq!(error.code(), ErrorCode::Cancelled);
    let before = root.progress();
    assert!(!before.done && before.records > 10_000, "{before:?}");
    root.index(&Cancel::new()).expect("it reads");
    assert_eq!(root.progress().records, 60_000);
    assert_eq!(all(&*root), whole);
}

#[test]
fn two_threads_can_wait_for_one_index() {
    let text = list_of_strings(60_000, 100);
    let read = Counter::new(text);
    let size = read.size();
    let root = Containers::new()
        .document(Arc::clone(&read) as Arc<dyn ReadAt>, 0)
        .expect("it opens");
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                root.index(&Cancel::new()).expect("it reads");
                assert!(root.progress().done);
            });
        }
    });
    assert!(read.read() < size + size / 2, "it is read once");
}

#[test]
fn an_answer_stops_after_a_chunk() {
    let mib = 1024 * 1024;
    let root = indexed(list_of_strings(10, mib));
    for (direction, from) in [(Direction::Forward, 1), (Direction::Backward, 10)] {
        let found = ask(&*root, Place::Number(from), direction, 10);
        assert_eq!(found.end, End::More);
        assert_eq!(found.records.len() as u64, CHUNK_BYTES / mib as u64 + 1);
        let last = found.records.last().expect("there are records").number;
        assert_eq!(last, RecordNumber::Exact(if from == 1 { 5 } else { 10 }));
    }
}

#[test]
fn records_of_all_sizes_are_found() {
    // Small ones, some that together fill more than a mark's distance, and some
    // that are left out when the file is read again.
    let sizes = [10, 40_000, 30, 300_000, 20];
    let items: Vec<_> = (0..200)
        .map(|at| "x".repeat(sizes[at % sizes.len()] + at))
        .collect();
    let list = format!(
        "[{}]",
        items
            .iter()
            .map(|item| format!("\"{item}\""))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let members = items
        .iter()
        .enumerate()
        .map(|(at, item)| format!("\"{at}\" : [\"{item}\"]"));
    let object = format!("{{{}}}", members.collect::<Vec<_>>().join(" ,"));
    for text in [list, object] {
        let records = expected(text.as_bytes());
        let root = indexed(text.into_bytes());
        assert_eq!(all(&*root), records);
        check_questions(&*root, &records, 40, 9);
    }
}

#[test]
fn a_document_of_brackets_is_indexed() {
    let depth = 1_000_000;
    let mut text = vec![b'['; depth];
    text.resize(2 * depth, b']');
    let root = indexed(text);
    assert_eq!(root.progress().records, 1);
    assert_eq!(root.syntax_error(), None);
}

fn key(name: &str) -> PathStep {
    PathStep::Key(name.to_owned())
}

fn inside(record: u64, steps: Vec<PathStep>) -> ContainerPath {
    ContainerPath::Inside { record, steps }
}

/// The values one step inside a value, with their steps.
fn inner(value: &Json) -> Vec<(PathStep, &Json)> {
    match value {
        Json::Scalar(_) => Vec::new(),
        Json::List(items) => (0..).map(PathStep::Position).zip(items).collect(),
        Json::Object(members) => members
            .iter()
            .map(|(name, value)| (key(&decoded(name)), value))
            .collect(),
    }
}

/// Every array and object inside a value, itself included, with its path.
fn containers_in<'a>(
    value: &'a Json,
    path: &mut Vec<PathStep>,
    found: &mut Vec<(Vec<PathStep>, &'a Json)>,
) {
    if !matches!(value, Json::Scalar(_)) {
        found.push((path.clone(), value));
    }
    for (step, value) in inner(value) {
        path.push(step);
        containers_in(value, path, found);
        path.pop();
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

    #[test]
    fn every_path_leads_to_its_value(
        value in container().prop_map(without_repeated_names),
        spaces in spaces(),
    ) {
        let text = value.spaced(&spaces);
        let containers = Containers::new();
        let root = containers
            .document(Arc::new(Trickle(text.clone().into_bytes())), 0)
            .expect("it opens");
        root.index(&Cancel::new()).expect("it reads");
        for (record, (_, value)) in all(&*root).iter().zip(inner(&value)) {
            let mut found = Vec::new();
            containers_in(value, &mut Vec::new(), &mut found);
            for (steps, value) in found {
                let path = inside(record.start, steps);
                let opened = containers.open(&*root, &path, &Cancel::new()).expect("it opens");
                opened.index(&Cancel::new()).expect("it reads");
                prop_assert_eq!(opened.syntax_error(), None);
                let read = |span: Span| {
                    serde_json::from_str::<serde_json::Value>(&text[span.range()])
                        .expect("it is valid")
                };
                prop_assert_eq!(read(opened.extent().span), value.parsed());
                let records = all(&*opened);
                let inner = inner(value);
                prop_assert_eq!(records.len(), inner.len());
                for (record, (step, value)) in records.iter().zip(inner) {
                    prop_assert_eq!(read(record.text().expect("the end is known")), value.parsed());
                    if let PathStep::Key(name) = step {
                        let key = record.key.expect("a member has a key");
                        prop_assert_eq!(decoded(&text[key.range()]), name);
                    }
                }
            }
        }
    }
}

fn error_of(containers: &Containers, file: &dyn Container, path: &ContainerPath) -> ErrorCode {
    let opened = containers.open(file, path, &Cancel::new());
    opened.err().expect("it does not open").code()
}

#[test]
fn a_path_to_nothing_is_gone() {
    let containers = Containers::new();
    let text = br#"[{"a": 1, "b": [2]}, 5]"#.to_vec();
    let root = containers.document(Arc::new(text), 0).expect("it opens");
    root.index(&Cancel::new()).expect("it reads");
    for path in [
        inside(1, vec![key("no")]),
        inside(1, vec![key("a")]),
        inside(1, vec![PathStep::Position(0)]),
        inside(1, vec![key("b"), PathStep::Position(1)]),
        inside(1, vec![key("b"), key("b")]),
        inside(21, vec![]),
        ContainerPath::File,
    ] {
        assert_eq!(
            error_of(&containers, &*root, &path),
            ErrorCode::ContainerGone,
            "{path:?}"
        );
    }
}

#[test]
fn an_unknown_record_is_a_bad_id() {
    let containers = Containers::new();
    let root = containers
        .document(Arc::new(b"[[1], [2]]".to_vec()), 0)
        .expect("it opens");
    // Nothing is indexed: no record is known.
    assert_eq!(
        error_of(&containers, &*root, &inside(1, vec![])),
        ErrorCode::BadId
    );
    root.index(&Cancel::new()).expect("it reads");
    assert!(
        containers
            .open(&*root, &inside(1, vec![]), &Cancel::new())
            .is_ok()
    );
    for record in [0, 2, 5, 9, 10, 99] {
        let path = inside(record, vec![]);
        assert_eq!(
            error_of(&containers, &*root, &path),
            ErrorCode::BadId,
            "{record}"
        );
    }
}

#[test]
fn the_same_container_is_shared() {
    let containers = Containers::new();
    let root = containers
        .document(Arc::new(br#"[{"a": [1, 2]}]"#.to_vec()), 0)
        .expect("it opens");
    root.index(&Cancel::new()).expect("it reads");
    let path = inside(1, vec![key("a")]);
    let open = || {
        containers
            .open(&*root, &path, &Cancel::new())
            .expect("it opens")
    };
    let (first, second) = (open(), open());
    assert!(Arc::ptr_eq(&first, &second));
    first.index(&Cancel::new()).expect("it reads");
    assert!(second.progress().done);
    let weak = Arc::downgrade(&first);
    drop((first, second));
    assert!(weak.upgrade().is_none());
    let third = open();
    assert!(!Weak::ptr_eq(&weak, &Arc::downgrade(&third)));
    assert!(!third.progress().done);
}

/// `before`, then one item over and over again, then `after`. Its bytes are
/// made when they are read.
struct Repeated {
    before: Vec<u8>,
    item: Vec<u8>,
    count: u64,
    after: Vec<u8>,
}

impl ReadAt for Repeated {
    fn size(&self) -> u64 {
        self.before.size() + self.item.size() * self.count + self.after.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let items = self.before.size();
        let after = items + self.item.size() * self.count;
        let mut filled = 0;
        while filled < buffer.len() {
            let at = offset + filled as u64;
            let rest = &mut buffer[filled..];
            let read = if at < items {
                self.before.read_at(at, rest)?
            } else if at < after {
                let count = rest
                    .len()
                    .min(usize::try_from(after - at).unwrap_or(usize::MAX));
                self.item
                    .read_at((at - items) % self.item.size(), &mut rest[..count])?
            } else {
                self.after.read_at(at - after, rest)?
            };
            if read == 0 {
                break;
            }
            filled += read;
        }
        Ok(filled)
    }
}

/// `{"v":1,"list":[ … ],"last":[7]}` with a list of lists that is above
/// [`NESTED_INDEX_ABOVE_BYTES`].
fn large_inner_list() -> Repeated {
    let item = format!("[\"{}\"],", "x".repeat(4_091)).into_bytes();
    Repeated {
        count: NESTED_INDEX_ABOVE_BYTES / item.size() + 100,
        before: br#"{"v":1,"list":["#.to_vec(),
        item,
        after: br#"[]],"last":[7]}"#.to_vec(),
    }
}

#[test]
fn a_large_inner_list_is_indexed_on_the_way() {
    let bytes = Counter::new(large_inner_list());
    let count = bytes.bytes.count + 1;
    let containers = Containers::new();
    let root = containers
        .document(Arc::clone(&bytes) as Arc<dyn ReadAt>, 0)
        .expect("it opens");
    root.index(&Cancel::new()).expect("it reads");

    let before = bytes.read();
    let list = containers
        .open(&*root, &inside(7, vec![]), &Cancel::new())
        .expect("it opens");
    let progress = list.progress();
    assert!(progress.done);
    assert_eq!(progress.records, count);
    list.index(&Cancel::new()).expect("there is nothing to do");
    assert_eq!(bytes.read(), before);
    // It has its chunks at once: 1,024 records of 4 KiB each.
    let chunks = list.chunks();
    assert_eq!(
        (chunks.known, chunks.complete),
        (count.div_ceil(1_024), true)
    );
    let second = list.chunk(1).expect("it is known");
    assert_eq!(second.first, Some(1_025));
    assert_eq!(walked_in(&*list, &second).len(), 1_024);
    let before = bytes.read();

    // A record of it, and a list inside it, are found without reading it all.
    let far = count - 10;
    let record = ask(&*list, Place::Number(far), Direction::Forward, 1).records[0];
    let steps = vec![PathStep::Position(far - 1)];
    let item = containers
        .open(&*root, &inside(7, steps), &Cancel::new())
        .expect("it opens");
    assert_eq!(item.extent().span.start, record.start);
    assert!(bytes.read() - before < 4 * CHUNK_BYTES);
}

#[test]
fn a_member_behind_a_large_one_is_found_without_reading_it() {
    let mut bytes = large_inner_list();
    bytes.before.splice(0..0, *b"[");
    bytes.after.push(b']');
    let bytes = Counter::new(bytes);
    let containers = Containers::new();
    let root = containers
        .document(Arc::clone(&bytes) as Arc<dyn ReadAt>, 0)
        .expect("it opens");
    root.index(&Cancel::new()).expect("it reads");
    let before = bytes.read();
    let last = containers
        .open(&*root, &inside(1, vec![key("last")]), &Cancel::new())
        .expect("it opens");
    last.index(&Cancel::new()).expect("it reads");
    assert_eq!(last.progress().records, 1);
    assert!(bytes.read() - before < CHUNK_BYTES);
}

#[test]
fn a_member_that_is_being_read_can_be_opened() {
    let text = format!(
        "{{\"v\": 2, \"orders\": [{}7]}}",
        "{\"id\": 1}, ".repeat(100_000)
    );
    let gate = Gate::new(text.into_bytes(), 100 * 1024);
    while_reading(&gate, 2, |containers, root| {
        let orders = containers
            .open(root, &inside(9, vec![]), &Cancel::new())
            .expect("it opens");
        assert_eq!(orders.extent().span.start, 19);
        assert!(!orders.extent().end_known);
        let item = containers
            .open(
                root,
                &inside(9, vec![PathStep::Position(3)]),
                &Cancel::new(),
            )
            .expect("it opens");
        assert_eq!(item.kind(), ContainerKind::Object);
    });
}

/// The lines of a text, for a file of the kind that package 1a reads.
struct TestLines {
    bytes: Arc<Vec<u8>>,
}

impl Container for TestLines {
    fn kind(&self) -> ContainerKind {
        ContainerKind::List
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        Arc::clone(&self.bytes) as Arc<dyn ReadAt>
    }

    fn extent(&self) -> Extent {
        Extent {
            span: Span::new(0, self.bytes.size()),
            end_known: true,
        }
    }

    fn progress(&self) -> Progress {
        unimplemented!("nothing here asks for it")
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        None
    }

    fn focus(&self, _offset: u64) {}

    fn index(&self, _cancel: &Cancel) -> Result<(), Error> {
        Ok(())
    }

    /// Answers every question with the line at the offset.
    fn records(&self, query: &Query, _cancel: &Cancel) -> Result<Found, Error> {
        let Place::Record(start) = query.from else {
            unimplemented!("only records are asked for")
        };
        let rest = &self.bytes[usize::try_from(start).expect("it is in memory")..];
        let length = rest
            .iter()
            .position(|&byte| byte == b'\n')
            .unwrap_or(rest.len());
        Ok(Found {
            records: vec![Record {
                start,
                number: RecordNumber::Unknown,
                key: None,
                text_start: start,
                text_end: Some(start + length as u64),
            }],
            end: End::More,
        })
    }

    // Nothing here asks for chunks.
    fn chunks(&self) -> Chunks {
        Chunks {
            known: 0,
            complete: true,
        }
    }

    fn chunk(&self, _index: u64) -> Option<Chunk> {
        None
    }

    fn chunk_at(&self, _offset: u64) -> Option<u64> {
        None
    }

    fn walk(
        &self,
        _chunk: &Chunk,
        _how: Walk<'_>,
        _each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        unimplemented!("there are no chunks")
    }

    fn pick(
        &self,
        _chunk: &Chunk,
        _positions: &[u32],
        _cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        unimplemented!("there are no chunks")
    }
}

fn lines(text: &str) -> TestLines {
    TestLines {
        bytes: Arc::new(text.as_bytes().to_vec()),
    }
}

#[test]
fn a_container_in_a_line_ends_with_the_line() {
    // The line ends inside the list. The next line would go on with it.
    let file = lines("  {\"a\": [1, 2\n, 3]}\n");
    let containers = Containers::new();
    let list = containers
        .open(&file, &inside(0, vec![key("a")]), &Cancel::new())
        .expect("it opens");
    list.index(&Cancel::new()).expect("it reads");
    assert_eq!(all(&*list).len(), 2);
    let error = list.syntax_error().expect("the line is broken").error;
    assert_eq!((error.fault, error.offset), (JsonFault::Incomplete, 13));

    // Text behind the value of the line is no error of the container.
    let file = lines("[[1], [2]] x");
    let list = Containers::new()
        .open(&file, &inside(0, vec![]), &Cancel::new())
        .expect("it opens");
    list.index(&Cancel::new()).expect("it reads");
    assert_eq!((list.progress().records, list.syntax_error()), (2, None));
}

#[test]
fn a_line_that_grew_is_opened_again() {
    let containers = Containers::new();
    let path = inside(0, vec![]);
    let open = |text: &str| {
        let list = containers
            .open(&lines(text), &path, &Cancel::new())
            .expect("it opens");
        list.index(&Cancel::new()).expect("it reads");
        list
    };
    let before = open("[1, 2");
    assert!(before.syntax_error().is_some());
    let after = open("[1, 2, 3]");
    assert_eq!((after.progress().records, after.syntax_error()), (3, None));
}

#[test]
fn a_name_in_a_broken_object_leads_to_the_last_one_before_the_fault() {
    let file = lines(r#"{"a": [1], "a": [2, 3], x, "a": [4]}"#);
    let list = Containers::new()
        .open(&file, &inside(0, vec![key("a")]), &Cancel::new())
        .expect("it opens");
    assert_eq!(list.extent().span.start, 16);
    let path = inside(0, vec![key("b")]);
    assert_eq!(
        error_of(&Containers::new(), &file, &path),
        ErrorCode::ContainerGone
    );
}

/// One record that is all of a source, for texts that are not a document.
struct TestRecord {
    bytes: Arc<dyn ReadAt>,
    record: Record,
}

impl TestRecord {
    fn new(bytes: Arc<dyn ReadAt>) -> Self {
        let record = Record {
            start: 0,
            number: RecordNumber::Exact(1),
            key: None,
            text_start: 0,
            text_end: Some(bytes.size()),
        };
        Self { bytes, record }
    }

    fn of(text: impl Into<Vec<u8>>) -> Self {
        Self::new(Arc::new(text.into()))
    }

    fn read(&self, path: &[PathStep], full: bool) -> Result<Opened, Error> {
        read_value(self, &self.record, path, full, &Cancel::new())
    }

    fn outline(&self, path: &[PathStep]) -> Outline {
        match self.read(path, false).expect("it is there").content {
            Content::Outline(outline) => outline,
            other => panic!("not an outline: {:.60}", format!("{other:?}")),
        }
    }
}

impl Container for TestRecord {
    fn kind(&self) -> ContainerKind {
        ContainerKind::List
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        Arc::clone(&self.bytes)
    }

    fn extent(&self) -> Extent {
        Extent {
            span: Span::new(0, self.bytes.size()),
            end_known: true,
        }
    }

    fn progress(&self) -> Progress {
        Progress {
            bytes: self.bytes.size(),
            records: 1,
            done: true,
            reach: self.bytes.size(),
        }
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        None
    }

    fn focus(&self, _offset: u64) {}

    fn index(&self, _cancel: &Cancel) -> Result<(), Error> {
        Ok(())
    }

    fn records(&self, _query: &Query, _cancel: &Cancel) -> Result<Found, Error> {
        Ok(Found {
            records: vec![self.record],
            end: End::End,
        })
    }

    // Nothing here asks for chunks.
    fn chunks(&self) -> Chunks {
        Chunks {
            known: 0,
            complete: true,
        }
    }

    fn chunk(&self, _index: u64) -> Option<Chunk> {
        None
    }

    fn chunk_at(&self, _offset: u64) -> Option<u64> {
        None
    }

    fn walk(
        &self,
        _chunk: &Chunk,
        _how: Walk<'_>,
        _each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        unimplemented!("there are no chunks")
    }

    fn pick(
        &self,
        _chunk: &Chunk,
        _positions: &[u32],
        _cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        unimplemented!("there are no chunks")
    }
}

#[test]
fn a_bad_byte_in_a_string_breaks_one_record() {
    let root = indexed(b"[\"a\", \"\xFF\", \"b\"]".to_vec());
    assert_eq!(root.syntax_error(), None);
    let records = all(&*root);
    let drawn: Vec<_> = records
        .iter()
        .map(|record| draw(&*root, record, false).expect("it reads"))
        .collect();
    assert_eq!(drawn.len(), 3);
    assert_eq!(
        (drawn[0].validity, drawn[2].validity),
        (Validity::Valid, Validity::Valid)
    );
    let error = JsonError {
        fault: JsonFault::NotUtf8,
        offset: 1,
    };
    assert_eq!(drawn[1].validity, Validity::Broken(error));
    assert_eq!(drawn[1].line.text, "\"\u{fffd}\"");
}

#[test]
fn a_bad_byte_in_a_member_name_breaks_nothing() {
    let root = indexed(b"{\"a\xFF\":1,\"b\":2}".to_vec());
    assert_eq!(root.syntax_error(), None);
    let records = all(&*root);
    assert_eq!(records.len(), 2);
    let drawn = draw(&*root, &records[0], false).expect("it reads");
    assert_eq!(drawn.key.as_deref(), Some("a\u{fffd}"));
    for record in &records {
        assert_eq!(
            draw(&*root, record, false).expect("it reads").validity,
            Validity::Valid
        );
    }
}

#[test]
fn a_long_name_is_cut() {
    let limit = usize::try_from(ONE_LINE_MAX_BYTES).expect("it is small");
    for (name, shown) in [
        ("x".repeat(limit), "x".repeat(limit)),
        ("x".repeat(5_000), format!("{}…", "x".repeat(limit))),
        // Written with 6 bytes for each letter.
        ("\\u0061".repeat(200_000), format!("{}…", "a".repeat(limit))),
        // The last letter does not fit whole.
        (
            format!("x{}", "é".repeat(3_000)),
            format!("x{}…", "é".repeat(limit / 2 - 1)),
        ),
    ] {
        let root = indexed(format!("{{\"{name}\": 1}}").into_bytes());
        let record = all(&*root)[0];
        let drawn = draw(&*root, &record, false).expect("it reads");
        assert_eq!(drawn.key, Some(shown));
    }
}

#[test]
fn a_broken_line_keeps_its_spaces() {
    let line = |text: &[u8]| {
        let container = TestRecord::of(text);
        let drawn = draw(&container, &container.record, false).expect("it reads");
        (drawn.line.text, drawn.validity)
    };
    let (text, validity) = line(b"ERROR at  5");
    assert_eq!(text, "ERROR at  5");
    assert!(matches!(validity, Validity::Broken(error) if error.fault == JsonFault::Unexpected));
    // These two may be JSON whose end or whose text is damaged.
    assert_eq!(line(b"{\"a\": 1, ").0, "{\"a\":1,");
    assert_eq!(line(b"{\"a\": \"\xff\"}").0, "{\"a\":\"\u{fffd}\"}");
}

#[test]
fn drawing_reads_at_most_1_mib() {
    let item = format!("\"{}\", ", "é".repeat(510)).into_bytes();
    let bytes = Counter::new(Repeated {
        before: b"[ ".to_vec(),
        count: 100 * 1024 * 1024 / item.size(),
        item,
        after: b"1]".to_vec(),
    });
    let container = TestRecord::new(Arc::clone(&bytes) as Arc<dyn ReadAt>);
    for whole in [false, true] {
        let before = bytes.read();
        let drawn = draw(&container, &container.record, whole).expect("it reads");
        assert!(bytes.read() - before <= DRAW_CHECK_MAX_BYTES);
        assert_eq!(drawn.validity, Validity::Unchecked);
        assert_eq!(drawn.bytes, Some(bytes.size()));
        assert!(drawn.line.cut);
        assert!(drawn.line.text.starts_with("[\"é"));
        assert!(drawn.line.text.len() as u64 <= ONE_LINE_MAX_BYTES);
    }
}

#[test]
fn a_record_without_a_known_end_is_drawn_and_read() {
    let text = br#"[{"a": [1, 2]}, 3]"#;
    let mut container = TestRecord::of(&text[..]);
    container.record.text_start = 1;
    container.record.text_end = None;
    let drawn = draw(&container, &container.record, false).expect("it reads");
    assert_eq!((drawn.bytes, drawn.validity), (None, Validity::Unchecked));
    // What follows the record is not shown.
    assert_eq!(drawn.line.text, r#"{"a":[1,2]}"#);
    let opened = container.read(&[], false).expect("it is there");
    assert_eq!((opened.bytes, opened.validity), (13, Validity::Valid));
    assert_eq!(opened.content, Content::Text(r#"{"a": [1, 2]}"#.to_owned()));
}

#[test]
fn a_value_in_a_broken_record_is_read_when_it_is_whole() {
    let container = TestRecord::of(r#"{"a": [1, 2], "b": [3, x], "c": 4}"#);
    let opened = container.read(&[key("a")], false).expect("it is there");
    assert_eq!(opened.content, Content::Text("[1, 2]".to_owned()));
    assert!(matches!(opened.validity, Validity::Broken(error) if error.offset == 23));
    for name in ["b", "c"] {
        let error = container
            .read(&[key(name)], false)
            .expect_err("it is broken");
        assert_eq!(error.code(), ErrorCode::BadId, "{name}");
    }
}

/// A value of about `size` bytes: a string, a list or an object.
fn filler(kind: u8, size: usize) -> String {
    match kind % 3 {
        0 => format!("\"{}\"", "é".repeat(size / 2 - 1)),
        1 => format!("[ {}0]", "\"some text\", ".repeat(size / 13)),
        _ => {
            let count = size / 20;
            let members: Vec<_> = (0..count)
                .map(|at| format!("\"m{at:07}\": {:7}", at))
                .collect();
            format!("{{{}}}", members.join(","))
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    #[test]
    fn an_outline_joined_is_the_text(
        values in prop::collection::vec(
            (any::<u8>(), prop_oneof![
                STUB_ABOVE_BYTES as usize - 40..STUB_ABOVE_BYTES as usize + 40,
                100usize..60_000,
                600_000usize..700_000,
            ]),
            4..9,
        ),
        object in any::<bool>(),
        space in prop::sample::select(vec!["", " ", "\n  "]),
    ) {
        let children: Vec<_> = values.iter().enumerate().map(|(at, &(kind, size))| {
            let value = filler(kind, size);
            if object { format!("{space}\"k\\n{at}\"{space}:{space}{value}{space}") } else { format!("{space}{value}{space}") }
        }).collect();
        let children = children.join(",");
        let text = if object { format!("{space}{{{children}}}{space}") } else { format!("{space}[{children}]{space}") };
        prop_assume!(text.len() as u64 > WHOLE_TEXT_MAX_BYTES && text.len() < 3 << 20);

        let container = TestRecord::of(text.clone());
        let outline = container.outline(&[]);
        let mut joined = String::new();
        let mut texts = 0;
        for part in &outline.parts {
            match part {
                OutlinePart::Text(part) => {
                    texts += part.len() as u64;
                    joined.push_str(part);
                }
                OutlinePart::Stub(stub) => {
                    prop_assert!(stub.bytes > STUB_ABOVE_BYTES);
                    let value = container.read(&stub.path, true).expect("it is there");
                    prop_assert_eq!(value.bytes, stub.bytes);
                    let Content::Text(value) = value.content else { panic!("it is below 16 MiB") };
                    prop_assert_eq!(validate(value.as_bytes()).map(|value| value.kind), Ok(stub.kind));
                    prop_assert_eq!(count_children(&value), stub.children);
                    joined.push_str(&value);
                }
            }
        }
        let side_by_side = outline.parts.windows(2).any(|two| {
            matches!(two, [OutlinePart::Text(_), OutlinePart::Text(_)])
        });
        prop_assert!(!side_by_side);
        prop_assert!(texts <= OUTLINE_MAX_BYTES);
        if outline.cut {
            prop_assert!(text.starts_with(&joined));
            let rest = text[joined.len()..].trim_start();
            prop_assert!(rest.starts_with([',', ']', '}']), "{:.40}", rest);
        } else {
            prop_assert!(joined == text);
        }
    }
}

fn count_children(text: &str) -> u64 {
    children(text.as_bytes()).count() as u64
}

#[test]
fn an_outline_is_cut_after_a_member() {
    let members: Vec<_> = (0..300_000).map(|at| format!("\"m{at}\": {at}")).collect();
    let text = format!("{{{}}}", members.join(", "));
    let outline = TestRecord::of(text.clone()).outline(&[]);
    assert!(outline.cut);
    let [OutlinePart::Text(part)] = &outline.parts[..] else {
        panic!("small members are no stubs")
    };
    assert!(part.len() as u64 <= OUTLINE_MAX_BYTES);
    // One more member would not fit.
    assert!(part.len() as u64 > OUTLINE_MAX_BYTES - 40);
    assert!(text.starts_with(part.as_str()));
    assert!(text[part.len()..].starts_with(", \"m"));
    assert!(validate(format!("{part}}}").as_bytes()).is_ok());
}

#[test]
fn stubs_name_the_way_from_the_record() {
    let long = "x".repeat(600_000);
    let text = format!(r#"{{"a": [0, {{"\u0062": "{long}", "c": ["{long}"], "d": 1}}]}}"#);
    let container = TestRecord::of(text);
    let around = [key("a"), PathStep::Position(1)];
    let outline = container.outline(&around);
    let paths: Vec<_> = outline
        .parts
        .iter()
        .filter_map(|part| match part {
            OutlinePart::Stub(stub) => Some((stub.path.clone(), stub.children)),
            OutlinePart::Text(_) => None,
        })
        .collect();
    let path = |name: &str| [&around[..], &[key(name)]].concat();
    assert_eq!(paths, [(path("b"), 0), (path("c"), 1)]);
    assert!(!outline.cut);
}

#[test]
fn copying_has_a_limit() {
    for (more, fits) in [(0, true), (1, false)] {
        let size = COPY_MAX_BYTES + more;
        let fill = usize::try_from(size).expect("it fits in memory") - 2;
        let text = format!("\"{}\"", "x".repeat(fill));
        let list = TestRecord::of(format!("[{text}]"));
        let record = TestRecord::of(text.clone());
        for result in [
            list.read(&[PathStep::Position(0)], true),
            record.read(&[], true),
        ] {
            match result {
                Ok(opened) => {
                    assert!(fits);
                    assert_eq!(opened.bytes, size);
                    assert!(opened.content == Content::Text(text.clone()));
                }
                Err(Error::TooLarge { bytes, limit }) => {
                    assert!(!fits);
                    assert_eq!((bytes, limit), (size, COPY_MAX_BYTES));
                }
                Err(other) => panic!("{other}"),
            }
        }
    }
}

#[test]
fn a_large_broken_record_shows_its_beginning() {
    let text = format!("{{\"a\": \"{}\", x", "é".repeat(1 << 20));
    let opened = TestRecord::of(text.clone())
        .read(&[], false)
        .expect("it reads");
    assert_eq!(opened.bytes, text.len() as u64);
    let error = validate(text.as_bytes()).expect_err("it is broken");
    assert_eq!(opened.validity, Validity::Broken(error));
    let Content::Beginning(beginning) = opened.content else {
        panic!("it has no parts")
    };
    assert!(beginning.len() as u64 <= BEGINNING_BYTES);
    assert!(beginning.len() as u64 > BEGINNING_BYTES - 4);
    assert!(text.starts_with(&beginning));
}

#[test]
fn reading_can_be_cancelled() {
    let item = format!("\"{}\",", "x".repeat(1_021)).into_bytes();
    let cancel = Cancel::new();
    let source = Repeated {
        before: b"[".to_vec(),
        count: 1 << 20,
        item,
        after: b"1]".to_vec(),
    };
    let after = 8 * CHUNK_BYTES;
    let bytes = Counter::cancelling(source, after, cancel.clone());
    let container = TestRecord::new(Arc::clone(&bytes) as Arc<dyn ReadAt>);
    let error = read_value(&container, &container.record, &[], false, &cancel)
        .expect_err("it is cancelled");
    assert_eq!(error.code(), ErrorCode::Cancelled);
    assert!(bytes.read() <= after + CHUNK_BYTES);
}

proptest! {
    #[test]
    fn a_path_takes_the_last_member_with_a_name(value in container(), spaces in spaces()) {
        let text = value.spaced(&spaces);
        let record = TestRecord::of(text);
        let mut found = Vec::new();
        containers_in(&value, &mut Vec::new(), &mut found);
        let parsed = value.parsed();
        for (path, _) in found {
            let expected = path.iter().try_fold(&parsed, |value, step| match step {
                PathStep::Key(name) => value.get(name),
                PathStep::Position(position) => value.get(usize::try_from(*position).ok()?),
            });
            match (record.read(&path, false), expected) {
                (Ok(opened), Some(expected)) => {
                    let Content::Text(text) = opened.content else { panic!("it is small") };
                    let read: serde_json::Value = serde_json::from_str(&text).expect("it is valid");
                    prop_assert_eq!(&read, expected);
                }
                (Err(error), None) => prop_assert_eq!(error.code(), ErrorCode::BadId),
                (read, expected) => prop_assert!(false, "{read:?} is not {expected:?}"),
            }
        }
    }
}

#[test]
fn a_name_behind_the_limit_leads_to_its_first_member() {
    let item = format!("\"x\":\"{}\",", "x".repeat(4_089)).into_bytes();
    let source = || Repeated {
        before: b"{".to_vec(),
        count: NESTED_INDEX_ABOVE_BYTES / item.size() + 10,
        item: item.clone(),
        after: br#""n":[1],"n":[2]}"#.to_vec(),
    };
    let record = TestRecord::new(Arc::new(source()));
    let opened = record.read(&[key("n")], false).expect("it is there");
    assert_eq!(opened.content, Content::Text("[1]".to_owned()));
    let list = Containers::new()
        .open(&record, &inside(0, vec![key("n")]), &Cancel::new())
        .expect("it opens");
    list.index(&Cancel::new()).expect("it reads");
    let text = record.bytes.read_span(list.extent().span);
    assert_eq!(text.expect("it reads"), b"[1]");
}

#[test]
fn questions_are_answered_while_an_index_completes() {
    // The last number ends with the file, so only the end of the text tells
    // that it is complete.
    for _ in 0..20_000 {
        let root = open(b"[1, 2".to_vec());
        std::thread::scope(|scope| {
            scope.spawn(|| root.index(&Cancel::new()).expect("it reads"));
            while !root.progress().done {
                let found = ask(&*root, Place::Number(2), Direction::Forward, 1);
                assert!(found.records.len() <= 1);
            }
        });
    }
}

#[test]
fn a_record_that_ends_where_the_index_has_come_is_found() {
    // The first piece of the file ends inside the `é`, directly behind the last
    // value. The index then knows that the value has ended, but has read
    // nothing behind it.
    let piece = 64 * 1024;
    for last in ["12", "true"] {
        let ones = (piece - 2 - last.len()) / 2;
        let text = format!("[{}{last}é, 1]", "1,".repeat(ones));
        assert_eq!(text.find('é'), Some(piece - 1));
        let gate = Gate::new(text.into_bytes(), piece as u64);
        let count = ones as u64 + 1;
        while_reading(&gate, count, |_, root| {
            assert_eq!(root.progress().reach, piece as u64 - 1);
            let found = ask(root, Place::Number(count), Direction::Backward, 3);
            assert_eq!(found.records.len(), 3);
            let end = found.records[2].text_end;
            assert_eq!(end, Some(piece as u64 - 1), "{last}");
        });
    }
}

/// A gibibyte of blanks. The third read sets the signal.
struct Blanks {
    reads: AtomicU64,
    cancel: Cancel,
}

impl ReadAt for Blanks {
    fn size(&self) -> u64 {
        bigjson_core::limits::GIB
    }

    fn read_at(&self, _offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        if self.reads.fetch_add(1, Ordering::Relaxed) == 2 {
            self.cancel.cancel();
        }
        buffer.fill(b' ');
        Ok(buffer.len())
    }
}

#[test]
fn opening_over_white_space_can_be_stopped() {
    let cancel = Cancel::new();
    let bytes = Arc::new(Blanks {
        reads: AtomicU64::new(0),
        cancel: cancel.clone(),
    });
    let opened =
        Containers::new().document_until(Arc::clone(&bytes) as Arc<dyn ReadAt>, 0, &cancel);
    let error = opened.err().expect("it stops");
    assert_eq!(error.code(), ErrorCode::Cancelled);
    assert!(bytes.reads.load(Ordering::Relaxed) <= 6);
}

/// Keeps the end of the read that went furthest.
struct Furthest {
    bytes: Vec<u8>,
    end: AtomicU64,
}

impl Furthest {
    fn new(text: impl Into<Vec<u8>>) -> Arc<Self> {
        Arc::new(Self {
            bytes: text.into(),
            end: AtomicU64::new(0),
        })
    }
}

impl ReadAt for Furthest {
    fn size(&self) -> u64 {
        self.bytes.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let end = offset + buffer.len() as u64;
        self.end.fetch_max(end, Ordering::Relaxed);
        self.bytes.read_at(offset, buffer)
    }
}

/// The first line of a file, as a record of its container.
fn first_line(bytes: &Arc<Furthest>) -> (Lines, Record) {
    let lines = Lines::new(Arc::clone(bytes) as Arc<dyn ReadAt>, 0, None);
    let record = ask(&lines, Place::Record(0), Direction::Forward, 1).records[0];
    bytes.end.store(0, Ordering::Relaxed);
    (lines, record)
}

#[test]
fn a_broken_line_ends_where_it_ends() {
    let bytes = Furthest::new("{\"a\":\n1}\n");
    let (lines, line) = first_line(&bytes);
    let broken = Validity::Broken(JsonError {
        fault: JsonFault::Incomplete,
        offset: 5,
    });
    let drawn = draw(&lines, &line, false).expect("it reads");
    assert_eq!(
        (drawn.line.text.as_str(), drawn.validity),
        ("{\"a\":", broken)
    );
    let opened = read_value(&lines, &line, &[], false, &Cancel::new()).expect("it reads");
    assert_eq!(opened.content, Content::Text("{\"a\":".to_owned()));
    assert_eq!(opened.validity, broken);
    assert_eq!(bytes.end.load(Ordering::Relaxed), 5);
}

#[test]
fn an_outline_reads_only_its_record() {
    let long = "x".repeat(2_000_000);
    let first = format!("{{\"a\":{{\"b\":[1,2],\"c\":\"{long}\",\"d\":3}},\"e\":4}}");
    let bytes = Furthest::new(format!("{first}\n{{\"f\":5}}\n"));
    let (lines, line) = first_line(&bytes);
    for path in [vec![], vec![key("a")]] {
        let opened = read_value(&lines, &line, &path, false, &Cancel::new()).expect("it reads");
        assert!(matches!(opened.content, Content::Outline(_)));
    }
    assert_eq!(bytes.end.load(Ordering::Relaxed), first.len() as u64);
}

/// All records of a container that `walk` gives, with their names and texts.
fn walked(container: &dyn Container) -> Vec<(Record, Option<String>, Option<Vec<u8>>)> {
    let chunks = container.chunks();
    assert!(chunks.complete);
    assert_eq!(container.chunk(chunks.known), None);
    let mut found = Vec::new();
    let mut end = None;
    for index in 0..chunks.known {
        let chunk = container.chunk(index).expect("it is known");
        assert_eq!(chunk.index, index);
        assert_eq!(chunk.first, Some(found.len() as u64 + 1));
        assert!(end.is_none_or(|end| end == chunk.span.start));
        end = Some(chunk.span.end);
        found.extend(walked_in(container, &chunk));
    }
    if let Some(end) = end {
        let extent = container.extent().span;
        assert_eq!(
            container.chunk(0).map(|chunk| chunk.span.start),
            Some(extent.start)
        );
        assert_eq!(end, extent.end);
    }
    found
}

fn walked_in(
    container: &dyn Container,
    chunk: &Chunk,
) -> Vec<(Record, Option<String>, Option<Vec<u8>>)> {
    let alone = Mutex::new(());
    let how = Walk {
        cancel: &Cancel::new(),
        alone: &alone,
        long: &LongRecords::default(),
    };
    let mut found = Vec::new();
    let count = container
        .walk(chunk, how, &mut |walked| {
            assert_eq!(walked.position as usize, found.len());
            assert!(chunk.span.contains(walked.record.start));
            let text = walked.text.map(<[u8]>::to_vec);
            found.push((walked.record, walked.key.map(Cow::into_owned), text));
            Ok(())
        })
        .expect("it reads");
    assert_eq!(count as usize, found.len());
    found
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

    #[test]
    fn walks_equal_records(value in long_container(), spaces in spaces()) {
        let text = value.spaced(&spaces);
        let root = indexed(Trickle(text.clone().into_bytes()));
        let walked = walked(&*root);
        let records: Vec<_> = walked.iter().map(|(record, ..)| *record).collect();
        prop_assert_eq!(records, expected(text.as_bytes()));
        for (record, name, read) in walked {
            let span = record.text().expect("the end is known");
            prop_assert_eq!(read.as_deref(), Some(&text.as_bytes()[span.range()]));
            let key = record.key.map(|key| decoded(&text[key.range()]));
            prop_assert_eq!(name, key);
        }
    }
}

/// Some chunks of numbers as texts of 1,000 bytes.
fn chunks_of_texts(chunks: u64) -> Vec<u8> {
    let item = format!("\"{}\"", "x".repeat(998));
    let count = usize::try_from(chunks * CHUNK_BYTES / 1_000).expect("it is in memory");
    format!("[{}]", vec![item; count].join(",\n")).into_bytes()
}

#[test]
fn chunks_of_a_document_appear_while_it_is_indexed() {
    let text = chunks_of_texts(4);
    let gate = Gate::new(text.clone(), 2 * CHUNK_BYTES + CHUNK_BYTES / 2);
    let root = open_gate(&gate);
    assert_eq!((root.chunks().known, root.chunks().complete), (0, false));
    assert_eq!(root.chunk_at(0), None);
    std::thread::scope(|scope| {
        let lift = Lift(&gate);
        let index = scope.spawn(|| root.index(&Cancel::new()));
        let started = Instant::now();
        while root.chunks().known < 2 {
            assert!(started.elapsed() < PATIENCE, "two chunks are indexed");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!((root.chunks().known, root.chunks().complete), (2, false));
        let first = root.chunk(0).expect("it is known");
        let second = root.chunk(1).expect("it is known");
        assert_eq!(first.span.start, 0);
        assert!(first.span.len() >= CHUNK_BYTES);
        // Whole steps of the index, and no more of them than needed.
        let count = walked_in(&*root, &first).len();
        assert_eq!((count % 64, count), (0, 4_224));
        assert_eq!(second.first, Some(count as u64 + 1));
        assert_eq!(root.chunk_at(second.span.end - 1), Some(1));
        assert_eq!(root.chunk_at(second.span.end), None);
        assert_eq!(root.chunk_at(u64::MAX), None);
        assert_eq!(root.chunk(2), None);
        drop(lift);
        index.join().expect("no panic").expect("it reads");
    });
    let chunks = root.chunks();
    assert_eq!((chunks.known, chunks.complete), (4, true));
    assert_eq!(root.chunk_at(u64::MAX), Some(3));
    assert_eq!(walked(&*root).len(), root.progress().records as usize);
}

fn open_gate(gate: &Arc<Gate>) -> Arc<dyn Container> {
    Containers::new()
        .document(Arc::clone(gate) as Arc<dyn ReadAt>, 0)
        .expect("it opens")
}

#[test]
fn a_walk_over_a_document_can_be_stopped() {
    let bytes = Counter::new(chunks_of_texts(2));
    let root = Containers::new()
        .document(Arc::clone(&bytes) as Arc<dyn ReadAt>, 0)
        .expect("it opens");
    root.index(&Cancel::new()).expect("it reads");
    let chunk = root.chunk(1).expect("it is known");
    let (cancel, alone) = (Cancel::new(), Mutex::new(()));
    let how = Walk {
        cancel: &cancel,
        alone: &alone,
        long: &LongRecords::default(),
    };
    let before = bytes.read();
    let result = root.walk(&chunk, how, &mut |_| {
        cancel.cancel();
        Ok(())
    });
    assert_eq!(result.expect_err("it stops").code(), ErrorCode::Cancelled);
    assert!(bytes.read() - before < CHUNK_BYTES / 4);
}

/// Bytes that a test changes, or cuts, after the index was built.
struct Changing(Mutex<Vec<u8>>, u64);

impl ReadAt for Changing {
    fn size(&self) -> u64 {
        self.1
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        self.0.lock().expect("no panic").read_at(offset, buffer)
    }
}

#[test]
fn a_walk_over_a_document_that_changed_ends() {
    let text = format!("[{}8]", "[1, 2],".repeat(100)).into_bytes();
    let broken = [&text[..300], &b"}".repeat(text.len() - 300)].concat();
    let longer = [b"[\"", &b"x".repeat(text.len() - 3)[..], b"]"].concat();
    for changed in [text[..300].to_vec(), broken, longer, b"[1]".to_vec()] {
        let bytes = Arc::new(Changing(Mutex::new(text.clone()), text.size()));
        let root = Containers::new()
            .document(Arc::clone(&bytes) as Arc<dyn ReadAt>, 0)
            .expect("it opens");
        root.index(&Cancel::new()).expect("it reads");
        assert_eq!(walked(&*root).len(), 101);
        *bytes.0.lock().expect("no panic") = changed;
        let chunk = root.chunk(0).expect("it is known");
        let how = Walk {
            cancel: &Cancel::new(),
            alone: &Mutex::new(()),
            long: &LongRecords::default(),
        };
        let error = root.walk(&chunk, how, &mut |_| Ok(()));
        assert_eq!(error.expect_err("it changed").code(), ErrorCode::Changed);
    }
}

#[test]
fn members_have_their_names() {
    let root = indexed(br#"{"a": 1, "\u0062\n" : [2] , "c\"": {"d":3}, "": "\u0061"}"#.to_vec());
    let found: Vec<_> = walked(&*root)
        .into_iter()
        .map(|(_, name, text)| {
            let text = String::from_utf8(text.expect("it is small")).expect("it is UTF-8");
            (name.expect("a member has a name"), text)
        })
        .collect();
    let expected = [
        ("a", "1"),
        ("b\n", "[2]"),
        ("c\"", "{\"d\":3}"),
        ("", "\"\\u0061\""),
    ];
    assert_eq!(
        found,
        expected.map(|(name, text)| (name.to_owned(), text.to_owned()))
    );
}

#[test]
fn a_document_that_breaks_ends_its_chunks() {
    let good = "[1],".repeat(100);
    for end in ["x", "[2", "", "2:", "3 x"] {
        let root = indexed(format!("[{good}{end}").into_bytes());
        assert!(root.syntax_error().is_some());
        let records = root.progress().records;
        assert_eq!(records, 100 + u64::from(end.starts_with(['2', '3'])));
        assert_eq!(root.chunks().known, 1);
        assert_eq!(walked(&*root).len() as u64, records, "{end}");
    }
    let nothing = indexed(b"[]".to_vec());
    assert_eq!((nothing.chunks().known, nothing.chunk_at(1)), (0, None));
}

/// The containers of a file of so many bytes, as a new run of the program opens it
/// with what the last one has saved.
fn saved_in(place: &tempfile::TempDir, bytes: u64) -> Containers {
    let folder = IndexFolder::new(place.path().join("9c1e5b0a77d2f413"), Seal::new([1; 32]));
    let identity = Identity {
        size: bytes,
        modified: SystemTime::UNIX_EPOCH,
        head: [1; 32],
        tail: [2; 32],
    };
    Containers::saved_in(folder, identity)
}

#[test]
fn a_large_list_is_saved_on_the_way() {
    let place = tempfile::tempdir().expect("a folder");
    let bytes = Counter::new(large_inner_list());
    let count = bytes.bytes.count + 1;
    let open = || {
        let containers = saved_in(&place, bytes.size());
        let root = containers.document(Arc::clone(&bytes) as Arc<dyn ReadAt>, 0);
        (containers, root.expect("it opens"))
    };
    let (_, root) = open();
    root.index(&Cancel::new()).expect("it reads");

    let before = bytes.read();
    let (containers, root) = open();
    assert!(root.progress().done);
    let list = containers.open(&*root, &inside(7, vec![]), &Cancel::new());
    let progress = list.expect("it opens").progress();
    assert_eq!((progress.done, progress.records), (true, count));
    // A name behind it is found without reading it, because its end is known.
    let found = containers.find(&*root, &["last".to_owned()], &Cancel::new());
    assert!(matches!(found, Ok(ContainerPath::Inside { .. })));
    assert!(bytes.read() - before < CHUNK_BYTES);
}

/// Everything that a container says about its chunks and records.
type Answers = (
    ContainerKind,
    Extent,
    Progress,
    Option<SyntaxError>,
    Vec<(Chunk, Vec<Known>)>,
    Vec<Record>,
);

/// A record with its name and its text.
type Known = (Record, Option<String>, Option<Vec<u8>>);

fn every_answer(container: &dyn Container) -> Answers {
    let chunks = container.chunks();
    assert!(chunks.complete);
    let chunks = (0..chunks.known).map(|index| {
        let chunk = container.chunk(index).expect("it is known");
        let walked = walked_in(container, &chunk);
        let positions: Vec<u32> = (0..walked.len() as u32).step_by(5).collect();
        let picked = container.pick(&chunk, &positions, &Cancel::new());
        let same = walked.iter().step_by(5).map(|(record, ..)| record);
        assert!(picked.expect("it reads").iter().eq(same));
        (chunk, walked)
    });
    (
        container.kind(),
        container.extent(),
        container.progress(),
        container.syntax_error(),
        chunks.collect(),
        all(container),
    )
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// Small documents have no index in a session, so something large lies among the
    /// records. `src/doc/saved.rs` does the same with small chunks.
    #[test]
    fn saved_equals_new(
        value in long_container(),
        spaces in spaces(),
        place in any::<prop::sample::Index>(),
        large in prop::sample::select(vec![(1, 1_100_000), (6, 200_000), (40_000, 30)]),
    ) {
        let mut value = value;
        let filler = |_| Json::Scalar(format!("\"{}\"", "x".repeat(large.1)));
        match &mut value {
            Json::List(items) => {
                let at = place.index(items.len() + 1);
                items.splice(at..at, (0..large.0).map(filler));
            }
            Json::Object(members) => {
                let at = place.index(members.len() + 1);
                let filler = |at| ("\"filler\"".to_owned(), filler(at));
                members.splice(at..at, (0..large.0).map(filler));
            }
            Json::Scalar(_) => unreachable!("it is a container"),
        }
        let text = value.spaced(&spaces).into_bytes();
        let folder = tempfile::tempdir().expect("a folder");
        let open = || {
            let containers = saved_in(&folder, text.size());
            containers.document(Arc::new(text.clone()), 0).expect("it opens")
        };
        let new = open();
        prop_assert!(!new.progress().done);
        new.index(&Cancel::new()).expect("it reads");
        let saved = open();
        prop_assert!(saved.progress().done);
        prop_assert_eq!(every_answer(&*saved), every_answer(&*new));
    }
}
