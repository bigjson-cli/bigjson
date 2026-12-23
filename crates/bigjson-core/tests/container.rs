//! The parts of `container` that are not left to a later package.

use bigjson_core::container::{Extent, Record};
use bigjson_core::record::{RecordId, RecordNumber};
use bigjson_core::span::Span;

#[test]
fn a_fraction_is_a_place_in_the_bytes_of_the_container() {
    let extent = Extent {
        span: Span::new(100, 300),
        end_known: true,
    };
    assert_eq!(extent.at(0.0), 100);
    assert_eq!(extent.at(0.5), 200);
    assert_eq!(extent.at(0.999), 299);
    assert_eq!(extent.at(1.0), 300);
}

#[test]
fn a_fraction_outside_the_container_counts_as_its_end() {
    let extent = Extent {
        span: Span::new(100, 300),
        end_known: false,
    };
    assert_eq!(extent.at(-1.0), 100);
    assert_eq!(extent.at(f64::NAN), 100);
    assert_eq!(extent.at(7.0), 300);
    let empty = Extent {
        span: Span::new(100, 100),
        end_known: true,
    };
    assert_eq!(empty.at(0.5), 100);
}

#[test]
fn a_record_has_an_id_and_sometimes_an_end() {
    let member = Record {
        start: 10,
        number: RecordNumber::Exact(1),
        key: Some(Span::new(10, 18)),
        text_start: 20,
        text_end: None,
    };
    assert_eq!(member.id(), RecordId::File(10));
    assert_eq!(member.text(), None);
    let finished = Record {
        text_end: Some(25),
        ..member
    };
    assert_eq!(finished.text(), Some(Span::new(20, 25)));
}
