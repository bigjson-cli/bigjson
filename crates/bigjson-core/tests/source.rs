//! Reading bytes in memory, and whether a file has only grown. Everything else about a file
//! on disk is tested in `usage_source.rs`.

use std::fs;

use bigjson_core::error::Error;
use bigjson_core::kind::FileKind;
use bigjson_core::limits::IDENTITY_PART_BYTES;
use bigjson_core::source::{DiskState, ReadAt, SourceFile, compare};
use bigjson_core::span::Span;

#[test]
fn bytes_in_memory_are_read_at_an_offset() {
    let bytes = b"0123456789".to_vec();
    assert_eq!(bytes.size(), 10);
    let mut buffer = [0; 4];
    assert_eq!(bytes.read_at(3, &mut buffer).expect("it reads"), 4);
    assert_eq!(&buffer, b"3456");
}

#[test]
fn a_read_at_the_end_is_short() {
    let bytes = b"0123456789".to_vec();
    let mut buffer = [b'x'; 4];
    assert_eq!(bytes.read_at(8, &mut buffer).expect("it reads"), 2);
    assert_eq!(&buffer, b"89xx");
    assert_eq!(bytes.read_at(10, &mut buffer).expect("it reads"), 0);
    assert_eq!(bytes.read_at(u64::MAX, &mut buffer).expect("it reads"), 0);
}

#[test]
fn a_span_is_read_whole_or_not_at_all() {
    let bytes = b"0123456789".to_vec();
    assert_eq!(bytes.read_span(Span::new(7, 10)).expect("it reads"), b"789");
    assert_eq!(bytes.read_span(Span::new(10, 10)).expect("it reads"), b"");
    assert!(matches!(
        bytes.read_span(Span::new(7, 11)),
        Err(Error::Changed)
    ));
}

#[test]
fn a_source_can_be_shared_by_threads() {
    let bytes: std::sync::Arc<dyn ReadAt> = std::sync::Arc::new(b"0123456789".to_vec());
    let other = std::sync::Arc::clone(&bytes);
    let size = std::thread::spawn(move || other.size())
        .join()
        .expect("the thread ends");
    assert_eq!(size, bytes.size());
}

/// The first and the last 64 KiB are compared. A shorter file has all of its bytes in both
/// parts, and a longer one has two parts that say different things.
#[test]
fn a_file_shorter_than_the_part_has_grown() {
    let part = usize::try_from(IDENTITY_PART_BYTES).expect("it fits");
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("a.jsonl");
    for size in [10 << 10, part, 3 * part] {
        let old = b"{\"a\":1}\n".repeat(size.div_ceil(8));
        let old = &old[..size];
        for (what, changed_at, has_grown) in [
            ("nothing", None, true),
            ("the first bytes", Some(5), false),
            ("the old end", Some(size - 3), false),
        ] {
            fs::write(&path, old).expect("a file");
            let source = SourceFile::open(&path).expect("it opens");
            let mut new = [old, b"\n{\"b\":2}\n"].concat();
            if let Some(at) = changed_at {
                new[at] ^= 1;
            }
            // In place: the handle is that of the same file.
            fs::write(&path, new).expect("a file");
            let answer = source.has_grown().expect("it reads");
            assert_eq!(answer, has_grown, "{size} bytes, changed: {what}");
            let state = compare(&path, source.identity(), FileKind::Jsonl);
            let is_grown = matches!(state, Ok(DiskState::Grown(_)));
            assert_eq!(is_grown, has_grown, "{size} bytes, changed: {what}");
        }
    }
}
