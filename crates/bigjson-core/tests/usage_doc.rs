//! How a caller uses `doc`: decide the kind of a file, open a document, zoom
//! into a container, draw rows, and open a record.

use std::path::Path;
use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Found, Place, Query, Record};
use bigjson_core::doc::{Containers, Content, OutlinePart, Stub, detect_kind, draw, read_value};
use bigjson_core::error::ErrorCode;
use bigjson_core::kind::{ContainerKind, FileKind, ValueKind};
use bigjson_core::limits::NESTED_INDEX_ABOVE_BYTES;
use bigjson_core::path::{ContainerPath, PathStep};
use bigjson_core::record::RecordNumber;
use bigjson_core::scan::{JsonFault, Validity};
use bigjson_core::span::Span;

/// `"v"` starts at 1 and `"orders"` at 9. The list is at 19, its items at 20, 31
/// and 41.
const DOCUMENT: &str = "{\"v\": 2,\n\"orders\": [{\"id\": 1}, {\"id\":2}, 7]}\n";

fn all(container: &dyn Container) -> Found {
    let query = Query {
        from: Place::Offset(0),
        direction: Direction::Forward,
        count: 100,
        inclusive: true,
    };
    container.records(&query, &Cancel::new()).expect("it reads")
}

fn document(text: &str) -> Arc<dyn Container> {
    let root = Containers::new()
        .document(Arc::new(text.as_bytes().to_vec()), 0)
        .expect("it opens");
    root.index(&Cancel::new()).expect("it reads");
    root
}

fn key(name: &str) -> PathStep {
    PathStep::Key(name.to_owned())
}

#[test]
#[ignore = "package 1b"]
fn decide_the_kind_of_a_file() {
    let kind = |text: &str, path: &str| {
        detect_kind(&text.as_bytes().to_vec(), 0, Path::new(path), None).expect("it reads")
    };
    assert_eq!(kind("{\"a\":1}\n{\"a\":2}\n", "a.json"), FileKind::Jsonl);
    assert_eq!(kind("{\"a\":1}\n", "a.json"), FileKind::Json);
    assert_eq!(kind("{\"a\":1}\n", "a.JSONL"), FileKind::Jsonl);
    assert_eq!(kind("broken\n{\"a\":2}\n", "a.ndjson"), FileKind::Jsonl);
    assert_eq!(kind("[\n1]", "a.txt"), FileKind::Json);
    assert_eq!(kind("", "a.json"), FileKind::Jsonl);
    let bytes = b"{\"a\":1}\n{\"a\":2}\n".to_vec();
    let wanted = detect_kind(&bytes, 0, Path::new("a.jsonl"), Some(FileKind::Json));
    assert_eq!(wanted.expect("it reads"), FileKind::Json);
}

#[test]
#[ignore = "package 1b"]
fn open_a_document_and_zoom() {
    let containers = Containers::new();
    let bytes = Arc::new(DOCUMENT.as_bytes().to_vec());
    let root = containers.document(bytes, 0).expect("it opens");
    assert_eq!(root.kind(), ContainerKind::Object);
    root.index(&Cancel::new()).expect("it reads");
    assert!(root.progress().done);
    assert_eq!(root.progress().records, 2);
    assert_eq!(root.extent().span, Span::new(0, 44));
    assert_eq!(root.syntax_error(), None);

    let members = all(&*root);
    assert_eq!(members.end, End::End);
    assert_eq!(
        members.records[1],
        Record {
            start: 9,
            number: RecordNumber::Exact(2),
            key: Some(Span::new(9, 17)),
            text_start: 19,
            text_end: Some(43),
        }
    );

    let path = ContainerPath::inside(members.records[1].id(), vec![]).expect("it is in the file");
    let orders = containers
        .open(&*root, &path, &Cancel::new())
        .expect("it opens");
    assert_eq!(orders.kind(), ContainerKind::List);
    orders.index(&Cancel::new()).expect("it reads");
    assert_eq!(orders.extent().span, Span::new(19, 43));
    let starts: Vec<_> = all(&*orders)
        .records
        .iter()
        .map(|record| record.start)
        .collect();
    assert_eq!(starts, [20, 31, 41]);

    let gone = |steps| {
        let path = ContainerPath::Inside { record: 9, steps };
        containers
            .open(&*root, &path, &Cancel::new())
            .err()
            .map(|error| error.code())
    };
    assert_eq!(gone(vec![PathStep::Position(0)]), None);
    assert_eq!(
        gone(vec![PathStep::Position(2)]),
        Some(ErrorCode::ContainerGone)
    );
    assert_eq!(gone(vec![key("x")]), Some(ErrorCode::ContainerGone));
    let path = ContainerPath::Inside {
        record: 2,
        steps: vec![],
    };
    let error = containers
        .open(&*root, &path, &Cancel::new())
        .err()
        .expect("no record at 2");
    assert_eq!(error.code(), ErrorCode::BadId);
}

#[test]
#[ignore = "package 1b"]
fn draw_rows() {
    let root = document(DOCUMENT);
    let orders = draw(&*root, &all(&*root).records[1], false).expect("it reads");
    assert_eq!(orders.key.as_deref(), Some("orders"));
    assert_eq!(orders.bytes, Some(24));
    assert_eq!(orders.validity, Validity::Valid);
    assert_eq!(orders.line.text, r#"[{"id":1},{"id":2},7]"#);
    assert!(!orders.line.cut);
    let whole = draw(&*root, &all(&*root).records[1], true).expect("it reads");
    assert_eq!(whole.line.text, r#"[{"id": 1}, {"id":2}, 7]"#);
}

#[test]
#[ignore = "package 1b"]
fn a_syntax_error_ends_the_document() {
    let root = document("[1, 2, x, 4]");
    let found = all(&*root);
    assert_eq!((found.records.len(), found.end), (2, End::End));
    let error = root.syntax_error().expect("there is one");
    assert_eq!(
        (error.error.fault, error.error.offset),
        (JsonFault::Unexpected, 7)
    );
    assert_eq!(error.context, "x, 4]");
}

#[test]
#[ignore = "package 1b"]
fn open_a_record_or_a_value_inside_it() {
    let root = document(DOCUMENT);
    let orders = all(&*root).records[1];
    let read = |path: &[PathStep]| read_value(&*root, &orders, path, false, &Cancel::new());
    let first = read(&[PathStep::Position(0)]).expect("it is there");
    assert_eq!(first.content, Content::Text("{\"id\": 1}".to_owned()));
    assert_eq!(first.validity, Validity::Valid);
    assert_eq!(first.bytes, 9);
    let error = read(&[PathStep::Position(9)]).expect_err("there is no such item");
    assert_eq!(error.code(), ErrorCode::BadId);
}

#[test]
#[ignore = "package 1b"]
fn open_a_large_record_in_parts() {
    // The string is above 1 MiB, so its record is an outline with one stub.
    let long = format!("\"{}\"", "x".repeat(2_000_000));
    let root = document(&format!("[{{\"a\": 1, \"b\": {long}}}]"));
    let record = all(&*root).records[0];
    let read = |path: &[PathStep], full| read_value(&*root, &record, path, full, &Cancel::new());

    let whole = read(&[], false).expect("it is there");
    // `{"a": 1, "b": ` and `}` around the string.
    assert_eq!(whole.bytes, 2_000_017);
    let Content::Outline(outline) = whole.content else {
        panic!("a large record is an outline")
    };
    assert!(!outline.cut);
    let stub = Stub {
        path: vec![key("b")],
        kind: ValueKind::String,
        bytes: 2_000_002,
        children: 0,
    };
    assert_eq!(
        outline.parts,
        [
            OutlinePart::Text("{\"a\": 1, \"b\": ".to_owned()),
            OutlinePart::Stub(stub),
            OutlinePart::Text("}".to_owned()),
        ]
    );

    let value = read(&[key("b")], false).expect("it is there");
    assert_eq!(value.bytes, 2_000_002);
    let Content::Beginning(text) = value.content else {
        panic!("a large text shows its beginning")
    };
    assert_eq!(text.len(), 4096);
    let copy = read(&[key("b")], true).expect("it is below 16 MiB").content;
    assert_eq!(copy, Content::Text(long));
}

#[test]
#[ignore = "package 1b"]
fn a_name_that_occurs_twice_depends_on_the_size_of_the_object() {
    let limit = usize::try_from(NESTED_INDEX_ABOVE_BYTES).expect("it fits in memory");
    for (size, expected) in [(limit, "[2]"), (limit + 1, "[1]")] {
        let (before, after) = (r#"{"n":[1],"x":""#, r#"","n":[2]}"#);
        let fill = "x".repeat(size - before.len() - after.len());
        let text = format!("{{\"a\":{before}{fill}{after}}}");
        let containers = Containers::new();
        let root = containers
            .document(Arc::new(text.into_bytes()), 0)
            .expect("it opens");
        let path = ContainerPath::Inside {
            record: 1,
            steps: vec![key("n")],
        };
        root.index(&Cancel::new()).expect("it reads");
        let record = all(&*root).records[0];
        assert_eq!(record.text().map(Span::len), Some(size as u64));

        let opened = containers
            .open(&*root, &path, &Cancel::new())
            .expect("it opens");
        let list = root
            .bytes()
            .read_span(opened.extent().span)
            .expect("it reads");
        assert_eq!(list, expected.as_bytes(), "zoom, {size} bytes");
        let value = read_value(&*root, &record, &[key("n")], false, &Cancel::new());
        let content = value.expect("it is there").content;
        assert_eq!(
            content,
            Content::Text(expected.to_owned()),
            "read, {size} bytes"
        );
    }
}

#[test]
#[ignore = "package 1b"]
fn the_size_of_an_opened_record_is_its_size_in_the_file() {
    let bytes = b"[{\"a\":\"\xff\"}, 2]".to_vec();
    let root = Containers::new()
        .document(Arc::new(bytes), 0)
        .expect("it opens");
    root.index(&Cancel::new()).expect("it reads");
    // A byte that is not UTF-8 breaks its record, not the document.
    assert_eq!(root.syntax_error(), None);
    let records = all(&*root).records;
    assert_eq!(records.len(), 2);

    let opened = read_value(&*root, &records[0], &[], false, &Cancel::new()).expect("it reads");
    assert!(matches!(opened.validity, Validity::Broken(_)));
    // The replacement character takes three bytes, the byte in the file is one.
    assert_eq!(
        opened.content,
        Content::Text("{\"a\":\"\u{fffd}\"}".to_owned())
    );
    assert_eq!(opened.bytes, 9);
}
