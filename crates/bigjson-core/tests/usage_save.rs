//! How a caller uses `save::export`: records of a container become a new file,
//! as lines or as an array.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Place, Query, Record};
use bigjson_core::doc::Containers;
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::FileKind;
use bigjson_core::limits::{GIB, MIB};
use bigjson_core::record::RecordNumber;
use bigjson_core::save::{Exported, Matching, export};
use bigjson_core::source::ReadAt;
use proptest::prelude::*;
use serde_json::Value;
use tempfile::TempDir;

mod generated;

/// What [`List`] does before each answer. It gets the number of the question,
/// from 1.
type Before<'a> = Box<dyn FnMut(usize) -> Result<(), Error> + 'a>;

/// Stands in for a pass: a list of records, some at a time.
struct List<'a> {
    batches: VecDeque<Vec<Record>>,
    asked: usize,
    before: Before<'a>,
}

impl<'a> List<'a> {
    fn new(records: &[Record], at_a_time: usize) -> Self {
        Self {
            batches: records.chunks(at_a_time).map(<[_]>::to_vec).collect(),
            asked: 0,
            before: Box::new(|_| Ok(())),
        }
    }
}

impl Matching for List<'_> {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        self.asked += 1;
        (self.before)(self.asked)?;
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(self.batches.pop_front())
    }
}

/// A folder of its own for the target.
struct Folder {
    folder: TempDir,
}

impl Folder {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().expect("a temporary folder"),
        }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }
}

fn lines(bytes: impl ReadAt + 'static) -> Arc<dyn Container> {
    Arc::new(Lines::new(Arc::new(bytes), 0, None))
}

fn document(text: &[u8]) -> Arc<dyn Container> {
    let root = Containers::new()
        .document(Arc::new(text.to_vec()), 0)
        .expect("it opens");
    root.index(&Cancel::new()).expect("it reads");
    root
}

/// All records of a container.
fn all(container: &dyn Container) -> Vec<Record> {
    let cancel = Cancel::new();
    let mut records: Vec<Record> = Vec::new();
    loop {
        let last = records.last().map(|record| record.start);
        let found = container
            .records(
                &Query {
                    from: last.map_or(Place::Offset(0), Place::Record),
                    direction: Direction::Forward,
                    count: 1_000,
                    inclusive: last.is_none(),
                },
                &cancel,
            )
            .expect("it reads");
        records.extend(found.records);
        match found.end {
            End::More => {}
            End::End => return records,
            End::Pending => panic!("the index is complete"),
        }
    }
}

/// Exports all records and gives the bytes of the new file.
fn exported(container: &dyn Container, format: FileKind) -> (Exported, Vec<u8>) {
    let folder = Folder::new();
    let target = folder.at("out");
    let mut matches = List::new(&all(container), 3);
    let done = export(
        container,
        &mut matches,
        format,
        &target,
        false,
        &Cancel::new(),
    );
    let done = done.expect("it is written");
    (done, fs::read(&target).expect("the file is there"))
}

const FIVE: &[u8] = b"{\"a\": 1}\r\n[2]\r\n{\"broken\r\n\"4\"\r\n5";

#[test]
fn write_lines() {
    let (done, bytes) = exported(&*lines(FIVE.to_vec()), FileKind::Jsonl);
    assert_eq!(
        String::from_utf8_lossy(&bytes),
        "{\"a\": 1}\n[2]\n{\"broken\n\"4\"\n5\n"
    );
    let expected = Exported {
        records: 5,
        skipped: 0,
    };
    assert_eq!(done, expected);
}

#[test]
fn write_an_array() {
    let (done, bytes) = exported(&*lines(FIVE.to_vec()), FileKind::Json);
    assert_eq!(
        String::from_utf8_lossy(&bytes),
        "[\n{\"a\": 1},\n[2],\n\"4\",\n5\n]\n"
    );
    let items: Value = serde_json::from_slice(&bytes).expect("it is valid");
    assert_eq!(items, serde_json::json!([{ "a": 1 }, [2], "4", 5]));
    let expected = Exported {
        records: 4,
        skipped: 1,
    };
    assert_eq!(done, expected);
}

#[test]
fn an_empty_export() {
    let nothing = lines(Vec::new());
    let none = Exported {
        records: 0,
        skipped: 0,
    };
    assert_eq!(exported(&*nothing, FileKind::Jsonl), (none, b"".to_vec()));
    assert_eq!(
        exported(&*nothing, FileKind::Json),
        (none, b"[]\n".to_vec())
    );
    // Nothing that is left is as good as nothing that was given.
    let broken = lines(b"{\n]\n".to_vec());
    let skipped = Exported {
        records: 0,
        skipped: 2,
    };
    assert_eq!(
        exported(&*broken, FileKind::Json),
        (skipped, b"[]\n".to_vec())
    );
}

#[test]
fn records_over_several_lines_get_one() {
    let value = serde_json::json!([
        { "a": [1, 2, { "b": "x\ny" }], "c": null },
        [],
        [[1], [2, 3]],
        "text",
    ]);
    for line_end in ["\n", "\r\n"] {
        let text = serde_json::to_string_pretty(&value).expect("a text");
        let list = document(text.replace('\n', line_end).as_bytes());
        let (done, bytes) = exported(&*list, FileKind::Jsonl);
        let text = String::from_utf8(bytes).expect("UTF-8");
        let read: Vec<Value> = text
            .strip_suffix('\n')
            .expect("a line end")
            .split('\n')
            .map(|line| serde_json::from_str(line).expect("one record"))
            .collect();
        assert_eq!(Value::from(read), value);
        assert_eq!(done.records, 4);
    }
    // The members of an object are their values, without the names.
    let object = document(b"{\"a\": [1,\n2], \"b\": 3}");
    assert_eq!(exported(&*object, FileKind::Jsonl).1, b"[1, 2]\n3\n");
    assert_eq!(exported(&*object, FileKind::Json).1, b"[\n[1,\n2],\n3\n]\n");
}

#[test]
fn a_broken_member_of_a_document_stays_one_line() {
    let object = document(b"{\"a\": [\n\"x\xffy\"\n], \"b\": 1}");
    let (done, bytes) = exported(&*object, FileKind::Jsonl);
    assert_eq!(bytes, b"[ \"x\xffy\" ]\n1\n");
    assert_eq!((done.records, done.skipped), (2, 0));
    let (done, bytes) = exported(&*object, FileKind::Json);
    assert_eq!(bytes, b"[\n1\n]\n");
    assert_eq!((done.records, done.skipped), (1, 1));
}

#[test]
fn a_large_broken_record_leaves_no_trace() {
    let large = |end: &str| {
        let items = "1234567,".repeat(700_000);
        format!("[{items}\"ä\",{end}")
    };
    // A character of two bytes and an escape can lie at the end of a piece.
    let texts = format!("[{}0]", "\"ää\\u00e4\",".repeat(400_000));
    assert!(texts.len() as u64 > 4 * MIB);
    let source = [
        "1",
        &large("}"),
        "2",
        &large("8]"),
        &large("\"cut"),
        &texts,
        "3",
    ]
    .join("\n");
    let container = lines(source.into_bytes());
    let (done, bytes) = exported(&*container, FileKind::Json);
    let expected = ["1", "2", &large("8]"), &texts, "3"].join(",\n");
    assert!(bytes == format!("[\n{expected}\n]\n").into_bytes());
    assert_eq!((done.records, done.skipped), (5, 2));

    // As lines everything stays.
    let (done, bytes) = exported(&*container, FileKind::Jsonl);
    assert_eq!(bytes.iter().filter(|&&byte| byte == b'\n').count(), 7);
    assert_eq!((done.records, done.skipped), (7, 0));
}

#[test]
fn a_record_without_an_end_is_a_fault() {
    let container = lines(FIVE.to_vec());
    let mut records = all(&*container);
    records[1].text_end = None;
    let folder = Folder::new();
    let result = export(
        &*container,
        &mut List::new(&records, 10),
        FileKind::Jsonl,
        &folder.at("out"),
        false,
        &Cancel::new(),
    );
    assert!(matches!(result, Err(Error::Fault)), "{result:?}");
}

/// A text of one long string, made when it is read.
struct Long {
    size: u64,
    largest_read: Arc<AtomicUsize>,
}

impl ReadAt for Long {
    fn size(&self) -> u64 {
        self.size
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        self.largest_read.fetch_max(buffer.len(), Ordering::Relaxed);
        let left = usize::try_from(self.size - offset).unwrap_or(usize::MAX);
        let count = buffer.len().min(left);
        buffer[..count].fill(b'a');
        if offset == 0 && count > 0 {
            buffer[0] = b'"';
        }
        if count == left && count > 0 {
            buffer[count - 1] = b'"';
        }
        Ok(count)
    }
}

/// A number of `/proc/self/status` in bytes. Only Linux tells it.
fn memory(name: &str) -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix(name))?;
    let kib = line.trim_start_matches(':').trim().strip_suffix(" kB")?;
    Some(kib.parse::<u64>().expect("a number") * 1024)
}

/// Set in the process that writes the large record.
const ALONE: &str = "BIGJSON_TEST_ALONE";

#[test]
fn a_record_of_a_gigabyte_is_not_held() {
    if std::env::var_os(ALONE).is_some() {
        return write_a_record_of_a_gigabyte();
    }
    // In a process of its own, so that no other test counts.
    let output = Command::new(std::env::current_exe().expect("this program"))
        .args(["--exact", "a_record_of_a_gigabyte_is_not_held"])
        .env(ALONE, "1")
        .output()
        .expect("it starts");
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("1 passed"), "{said}");
}

fn write_a_record_of_a_gigabyte() {
    let largest_read = Arc::new(AtomicUsize::new(0));
    let container = lines(Long {
        size: GIB,
        largest_read: Arc::clone(&largest_read),
    });
    let record = Record {
        start: 0,
        number: RecordNumber::Exact(1),
        key: None,
        text_start: 0,
        text_end: Some(GIB),
    };
    let folder = Folder::new();
    let target = folder.at("out");
    let before = memory("VmRSS");
    let done = export(
        &*container,
        &mut List::new(&[record], 1),
        FileKind::Json,
        &target,
        false,
        &Cancel::new(),
    );
    assert_eq!(done.expect("it is written").records, 1);
    let size = fs::metadata(&target).expect("the file is there").len();
    assert_eq!(size, GIB + 5);
    let most = 64 * MIB;
    assert!((largest_read.load(Ordering::Relaxed) as u64) < most);
    // The most that this process ever held.
    if let (Some(before), Some(peak)) = (before, memory("VmHWM")) {
        assert!(peak - before < most, "{before} {peak}");
    }
}

/// Lines and what each stands for, `None` for a broken one.
fn some_lines() -> impl Strategy<Value = Vec<(String, Option<Value>)>> {
    let valid = generated::json().prop_map(|json| (json.compact(), Some(json.parsed())));
    let broken = "[a-z{\\[\"]{0,10}x".prop_map(|text| (text, None));
    prop::collection::vec(prop_oneof![4 => valid, 1 => broken], 0..12)
}

proptest! {
    #[test]
    fn an_export_equals_its_source(given in some_lines(), at_a_time in 1_usize..5) {
        let texts: Vec<&str> = given.iter().map(|(text, _)| text.as_str()).collect();
        let values: Vec<&Value> = given.iter().filter_map(|(_, value)| value.as_ref()).collect();
        let container = lines(texts.join("\n").into_bytes());
        let records = all(&*container);
        prop_assert_eq!(records.len(), given.len());
        let folder = Folder::new();
        for (format, name) in [(FileKind::Jsonl, "lines"), (FileKind::Json, "array")] {
            let target = folder.at(name);
            let mut matches = List::new(&records, at_a_time);
            let done = export(&*container, &mut matches, format, &target, false, &Cancel::new())
                .expect("it is written");
            prop_assert_eq!(done.records + done.skipped, given.len() as u64);
            let text = read_text(&target);
            if format == FileKind::Jsonl {
                let read: Vec<&str> = text.split_terminator('\n').collect();
                prop_assert_eq!(&read, &texts);
            } else {
                let read: Vec<Value> = serde_json::from_str(&text).expect("it is valid");
                prop_assert_eq!(done.records, read.len() as u64);
                prop_assert_eq!(read.iter().collect::<Vec<_>>(), values.clone());
            }
        }
    }

    /// The items of a document, with white space of every kind between tokens.
    #[test]
    fn an_exported_document_equals_its_source(
        items in prop::collection::vec(generated::json(), 0..8),
        spaces in generated::spaces(),
    ) {
        let list = generated::Json::List(items);
        let container = document(list.spaced(&spaces).as_bytes());
        let (done, bytes) = exported(&*container, FileKind::Jsonl);
        let text = String::from_utf8(bytes).expect("UTF-8");
        let read: Vec<Value> = text
            .split_terminator('\n')
            .map(|line| serde_json::from_str(line).expect("one record"))
            .collect();
        prop_assert_eq!(done.records, read.len() as u64);
        prop_assert_eq!(Value::from(read), list.parsed());
        let (_, bytes) = exported(&*container, FileKind::Json);
        prop_assert_eq!(serde_json::from_slice::<Value>(&bytes).expect("it is valid"), list.parsed());
    }
}

fn read_text(path: &Path) -> String {
    fs::read_to_string(path).expect("the file is there")
}
