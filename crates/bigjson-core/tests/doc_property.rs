//! `doc` against parsed values, and at the borders that the design spec names.

mod generated;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{
    Container, Direction, End, Extent, Found, Place, Progress, Query, Record, SyntaxError,
};
use bigjson_core::doc::Containers;
use bigjson_core::error::{Error, ErrorCode};
use bigjson_core::kind::ContainerKind;
use bigjson_core::limits::{CHUNK_BYTES, NESTED_INDEX_ABOVE_BYTES};
use bigjson_core::path::{ContainerPath, PathStep};
use bigjson_core::record::RecordNumber;
use bigjson_core::scan::{JsonFault, children, decode_string, validate};
use bigjson_core::source::ReadAt;
use bigjson_core::span::Span;
use generated::{Json, container, decoded, json, spaces, without_repeated_names};
use proptest::prelude::*;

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

/// Runs the index on a thread of its own, up to the gate, then `check`, then
/// the rest of the index.
fn while_reading(gate: &Arc<Gate>, records: u64, check: impl FnOnce(&Containers, &dyn Container)) {
    let containers = Containers::new();
    let root = containers
        .document(Arc::clone(gate) as Arc<dyn ReadAt>, 0)
        .expect("it opens");
    std::thread::scope(|scope| {
        let index = scope.spawn(|| root.index(&Cancel::new()));
        while root.progress().records < records {
            std::thread::sleep(Duration::from_millis(1));
        }
        check(&containers, &*root);
        assert!(!root.progress().done);
        gate.lift();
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
