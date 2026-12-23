//! How a caller uses `scan`: check a record, pick fields from it, walk through
//! its children, and make its one-line text.

use bigjson_core::kind::ValueKind;
use bigjson_core::path::PathStep;
use bigjson_core::scan::{
    JsonError, JsonFault, OneLine, Picker, Spacing, Value, children, decode_string, one_line,
    validate,
};
use bigjson_core::span::Span;

const RECORD: &[u8] = br#" {"a": {"b": [10, 20]}, "a": {"b": [30]}, "n\u0061me": "x\ty"} "#;

fn text_of(value: Value) -> &'static str {
    std::str::from_utf8(&RECORD[value.span.range()]).expect("the record is UTF-8")
}

#[test]
#[ignore = "package 1b"]
fn check_a_record() {
    let value = validate(RECORD).expect("it is valid");
    assert_eq!(
        value,
        Value {
            span: Span::new(1, 62),
            kind: ValueKind::Object
        }
    );

    let fault = |text: &[u8]| validate(text).expect_err("it is broken");
    assert_eq!(
        fault(b" \r"),
        JsonError {
            fault: JsonFault::Empty,
            offset: 2
        }
    );
    assert_eq!(
        fault(b"[1, 2"),
        JsonError {
            fault: JsonFault::Incomplete,
            offset: 5
        }
    );
    assert_eq!(
        fault(b"[1, x]"),
        JsonError {
            fault: JsonFault::Unexpected,
            offset: 4
        }
    );
    assert_eq!(
        fault(br#"["a\q"]"#),
        JsonError {
            fault: JsonFault::Escape,
            offset: 3
        }
    );
    assert_eq!(
        fault(b"[\"\xff\"]"),
        JsonError {
            fault: JsonFault::NotUtf8,
            offset: 2
        }
    );
    assert_eq!(
        fault(b"{} {}"),
        JsonError {
            fault: JsonFault::Trailing,
            offset: 3
        }
    );
    assert_eq!(fault(b"").to_string(), "empty line");
}

#[test]
#[ignore = "package 1b"]
fn pick_fields_in_one_pass() {
    let key = |name: &str| PathStep::Key(name.to_owned());
    let picker = Picker::new(&[
        vec![key("a"), key("b"), PathStep::Position(0)],
        vec![key("a"), key("b"), PathStep::Position(1)],
        vec![key("name")],
        vec![],
    ]);
    let mut found = Vec::new();
    picker.pick(RECORD, &mut found).expect("it is valid");
    // The last of two equal names counts, so position 1 leads to nothing.
    assert_eq!(found[0].map(text_of), Some("30"));
    assert_eq!(found[1], None);
    assert_eq!(found[2].map(text_of), Some(r#""x\ty""#));
    assert_eq!(found[3].map(|value| value.kind), Some(ValueKind::Object));
    assert_eq!(found.len(), 4);

    picker
        .pick(b"{\"a\": ", &mut found)
        .expect_err("it is broken");
    assert_eq!(found, []);
}

#[test]
#[ignore = "package 1b"]
fn walk_through_the_children() {
    let members: Vec<_> = children(RECORD)
        .collect::<Result<_, _>>()
        .expect("the record is valid");
    let names: Vec<_> = members
        .iter()
        .filter_map(|member| member.key)
        .map(|key| decode_string(&RECORD[key.range()]).into_owned())
        .collect();
    assert_eq!(names, ["a", "a", "name"]);
    assert_eq!(text_of(members[1].value), r#"{"b": [30]}"#);
    assert_eq!(
        decode_string(&RECORD[members[2].value.span.range()]),
        "x\ty"
    );

    assert_eq!(children(b"5").count(), 0);
    assert_eq!(children(b"[]").count(), 0);
    assert_eq!(decode_string(br#""\ud800!""#), "\u{fffd}!");
}

#[test]
#[ignore = "package 1b"]
fn make_the_one_line_text() {
    let whole = |text: &str| OneLine {
        text: text.to_owned(),
        cut: false,
    };
    assert_eq!(
        one_line(b"{\n  \"a b\": [1.0, 2]\n}", Spacing::Remove),
        whole(r#"{"a b":[1.0,2]}"#)
    );
    assert_eq!(
        one_line(b"ERROR at\r\n5 \xff", Spacing::Keep),
        whole("ERROR at 5 \u{fffd}")
    );

    let long = format!("\"{}\"", "é".repeat(4000));
    let line = one_line(long.as_bytes(), Spacing::Remove);
    // 1 byte for the quote and 2 for each letter: the last whole letter ends at 4,095.
    assert_eq!(line.text.len(), 4095);
    assert!(line.cut);
}
