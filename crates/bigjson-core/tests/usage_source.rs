//! How a caller uses `source`: open a file, read it, and later learn what
//! happened to it on disk.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use bigjson_core::error::ErrorCode;
use bigjson_core::kind::FileKind;
use bigjson_core::source::{DiskState, ReadAt, SourceFile, compare, first_record_offset};
use bigjson_core::span::Span;

#[test]
#[ignore = "package 1a"]
fn open_read_and_compare() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("small.jsonl");
    fs::write(&path, "\u{feff}{\"a\":1}\n").expect("the file is written");

    let file = SourceFile::open(&path).expect("it opens");
    assert_eq!(file.size(), 11);
    assert_eq!(file.identity().size, 11);
    // A file below 64 KiB is hashed whole, twice.
    assert_eq!(file.identity().head, file.identity().tail);
    assert_eq!(first_record_offset(&file).expect("it is UTF-8"), 3);
    assert_eq!(
        file.read_span(Span::new(3, 10)).expect("it reads"),
        b"{\"a\":1}"
    );

    let state = compare(&path, file.identity(), FileKind::Jsonl).expect("it compares");
    assert!(matches!(state, DiskState::Same));

    let mut appender = OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("it opens");
    appender.write_all(b"{\"a\":2}\n").expect("it writes");
    drop(appender);
    let state = compare(&path, file.identity(), FileKind::Json).expect("it compares");
    assert!(
        matches!(state, DiskState::Changed),
        "a document that grew has changed"
    );
    let state = compare(&path, file.identity(), FileKind::Jsonl).expect("it compares");
    let DiskState::Grown(grown) = state else {
        panic!("a JSONL file that grew has grown")
    };
    assert_eq!(grown.size(), 19);
    assert_eq!(
        file.size(),
        11,
        "the first source still ends where it ended"
    );
    assert!(
        !file.is_intact().expect("it reads"),
        "the file was changed in place"
    );

    fs::remove_file(&path).expect("the file is deleted");
    let state = compare(&path, grown.identity(), FileKind::Jsonl).expect("it compares");
    assert!(matches!(state, DiskState::Gone));
    assert!(
        grown.is_intact().expect("it reads"),
        "the open handle still reads the old bytes"
    );
}

#[test]
#[ignore = "package 1a"]
fn refuse_what_cannot_be_read() {
    let folder = tempfile::tempdir().expect("a folder");
    let code = |path: &Path| SourceFile::open(path).err().map(|error| error.code());
    assert_eq!(code(&folder.path().join("none")), Some(ErrorCode::NotFound));
    assert_eq!(code(folder.path()), Some(ErrorCode::IsFolder));

    let refused = |bytes: &[u8]| {
        first_record_offset(&bytes.to_vec())
            .expect_err("it is refused")
            .to_string()
    };
    assert_eq!(
        refused(b"\xff\xfe{\0"),
        "This file is UTF-16. bigjson reads UTF-8 only."
    );
    assert_eq!(
        refused(b"\xff\xfe\0\0{\0\0\0"),
        "This file is UTF-32. bigjson reads UTF-8 only."
    );
    assert_eq!(
        refused(b"{\0\"\0"),
        "This file is UTF-16. bigjson reads UTF-8 only."
    );
    assert_eq!(
        refused(b"ab\0c"),
        "This file is not text. bigjson reads UTF-8 only."
    );
    assert_eq!(
        first_record_offset(&Vec::new()).expect("an empty file is fine"),
        0
    );
}
