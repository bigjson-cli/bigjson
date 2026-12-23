//! Spans, three-valued logic, kinds and the cancel signal.

use bigjson_core::cancel::Cancel;
use bigjson_core::kind::ValueKind;
use bigjson_core::span::Span;
use bigjson_core::truth::Truth::{self, False, True, Unknown};

#[test]
fn a_span_holds_its_start_but_not_its_end() {
    let span = Span::new(3, 5);
    assert_eq!(span.len(), 2);
    assert!(!span.contains(2));
    assert!(span.contains(3));
    assert!(span.contains(4));
    assert!(!span.contains(5));
}

#[test]
fn an_empty_span_holds_nothing() {
    let span = Span::new(3, 3);
    assert!(span.is_empty());
    assert_eq!(span.len(), 0);
    assert!(!span.contains(3));
}

#[test]
fn a_span_in_a_text_becomes_a_span_in_the_file() {
    let file = b"[10, 20]";
    let text = &file[4..];
    let span = Span::new(1, 3);
    assert_eq!(&text[span.range()], b"20");
    assert_eq!(span.moved(4), Span::new(5, 7));
    assert_eq!(&file[span.moved(4).range()], b"20");
}

#[test]
#[should_panic(expected = "a span cannot end before it starts: 5..3")]
fn a_span_that_ends_before_it_starts_is_refused() {
    let _ = Span::new(5, 3);
}

#[test]
fn logic_follows_the_tables_of_the_conditions_reference() {
    // Section 11: left, right, `and`, `or`.
    let table = [
        (True, True, True, True),
        (True, False, False, True),
        (True, Unknown, Unknown, True),
        (False, True, False, True),
        (False, False, False, False),
        (False, Unknown, False, Unknown),
        (Unknown, True, Unknown, True),
        (Unknown, False, False, Unknown),
        (Unknown, Unknown, Unknown, Unknown),
    ];
    for (left, right, both, either) in table {
        assert_eq!(left.and(right), both, "{left:?} and {right:?}");
        assert_eq!(left.or(right), either, "{left:?} or {right:?}");
    }
    assert_eq!(!True, False);
    assert_eq!(!False, True);
    assert_eq!(!Unknown, Unknown);
}

#[test]
fn a_record_matches_only_on_true() {
    assert!(Truth::from(true).is_true());
    assert!(!Truth::from(false).is_true());
    assert!(!Unknown.is_true());
}

#[test]
fn value_kinds_have_the_names_of_the_filter_language() {
    let kinds = [
        ValueKind::String,
        ValueKind::Number,
        ValueKind::Boolean,
        ValueKind::Null,
        ValueKind::Array,
        ValueKind::Object,
    ];
    assert_eq!(
        kinds.map(ValueKind::name),
        ["string", "number", "boolean", "null", "array", "object"]
    );
}

#[test]
fn a_clone_shares_the_cancel_signal_also_with_another_thread() {
    let signal = Cancel::new();
    let other = signal.clone();
    assert!(!signal.is_cancelled());
    std::thread::spawn(move || other.cancel())
        .join()
        .expect("the thread ends");
    assert!(signal.is_cancelled());
    assert!(!Cancel::new().is_cancelled());
}
