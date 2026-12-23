//! Reading bytes in memory. The file on disk is tested in `usage_source.rs`.

use bigjson_core::error::Error;
use bigjson_core::source::ReadAt;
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
