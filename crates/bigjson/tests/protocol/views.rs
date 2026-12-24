//! `view.*` and `record.get`.

use bigjson::protocol::{
    ClientRequest, Direction, Highlight, PathStep, RecordContent, RecordGet, ViewClose, ViewHint,
    ViewOpen, ViewWindow, WindowEnd, WindowFrom,
};

use crate::{answer, refusal, request};

/// The first example of the "Transport" part of the spec.
const WINDOW: &str = r#"{"id": 7, "op": "view.window", "view": 3, "from": {"id": "8421376"}, "dir": 1, "count": 200, "inclusive": true}"#;

/// The second example of the "Transport" part of the spec.
const WINDOW_ANSWER: &str =
    r#"{"re": 7, "rev": 12, "records": [], "end": "pending", "checked": 51200}"#;

pub const REQUESTS: &[&str] = &[
    WINDOW,
    r#"{"id": 8, "op": "view.window", "view": 3, "from": {"fraction": 0.25}, "dir": -1,
        "count": 50, "inclusive": false, "whole": true}"#,
    r#"{"id": 9, "op": "view.window", "view": 3, "from": {"number": 1204331}, "dir": 1,
        "count": 50, "inclusive": true}"#,
    r#"{"id": 10, "op": "view.open", "file": 1, "container": [], "spec": null}"#,
    r#"{"id": 11, "op": "view.open", "file": 1, "container": ["8421376", "items", 3],
        "spec": {"mode": "filter", "text": "level == \"error\""}}"#,
    r#"{"id": 12, "op": "view.open", "file": 1, "container": [],
        "spec": {"mode": "schema", "schema": "{}", "show": "matches"}}"#,
    r#"{"id": 13, "op": "view.open", "file": 1, "container": [],
        "spec": {"mode": "schema", "schema": "{}", "show": "violations",
                 "kind": "user.email · format"}}"#,
    r#"{"id": 14, "op": "view.hint", "view": 3, "anchor": "8421376"}"#,
    r#"{"id": 15, "op": "view.hint", "view": 3, "anchor": null, "keep": [], "focus": true}"#,
    r#"{"id": 16, "op": "view.hint", "view": 3, "anchor": "0", "keep": ["0", "start+1"]}"#,
    r#"{"id": 17, "op": "view.close", "view": 3}"#,
    r#"{"id": 18, "op": "record.get", "file": 1, "container": [], "record": "8421376"}"#,
    r#"{"id": 19, "op": "record.get", "file": 1, "container": ["0", "items"], "record": "52",
        "path": ["tags", 0], "full": true}"#,
];

#[test]
fn a_window_request_is_read_as_written_in_the_spec() {
    let ClientRequest::ViewWindow(window) = request(WINDOW) else {
        panic!("not a view.window");
    };
    assert_eq!(window.dir, Direction::Forward);
    assert!(matches!(window.from, WindowFrom::Id(id) if id.0 == "8421376"));
    assert!(!window.whole);
}

#[test]
fn steps_of_a_path_are_keys_or_positions() {
    let ClientRequest::ViewOpen(open) = request(
        r#"{"id": 1, "op": "view.open", "file": 1, "container": ["84", "3", 3], "spec": null}"#,
    ) else {
        panic!("not a view.open");
    };
    let steps = [
        PathStep::Key("84".to_owned()),
        PathStep::Key("3".to_owned()),
        PathStep::Position(3),
    ];
    assert_eq!(open.container.0, steps);
}

#[test]
fn a_whole_fraction_needs_no_decimal_point() {
    // JavaScript writes 1.0 as 1.
    let text = r#"{"id": 1, "op": "view.window", "view": 3, "from": {"fraction": 1}, "dir": 1,
        "count": 9, "inclusive": true}"#;
    let message: bigjson::protocol::RequestMessage = serde_json::from_str(text).expect("a request");
    let ClientRequest::ViewWindow(window) = message.request else {
        panic!("not a view.window");
    };
    assert_eq!(window.from, WindowFrom::Fraction(1.0));
}

#[test]
fn wrong_requests_are_refused() {
    let error = refusal(
        r#"{"id": 1, "op": "view.window", "view": 3, "from": {"id": "0"}, "dir": 0,
            "count": 9, "inclusive": true}"#,
    );
    assert!(error.contains("`dir` is 1 or -1, not 0"), "{error}");
    // A field that may be null must still be there.
    let error = refusal(r#"{"id": 1, "op": "view.open", "file": 1, "container": []}"#);
    assert!(error.contains("`spec`"), "{error}");
    let error = refusal(r#"{"id": 1, "op": "view.hint", "view": 1}"#);
    assert!(error.contains("`anchor`"), "{error}");
}

#[test]
fn views() {
    answer::<ViewOpen>(
        r#"{"re": 10, "view": {"id": 3, "kind": "list", "records": null, "start": 0,
            "end": null}}"#,
    );
    answer::<ViewOpen>(
        r#"{"re": 10, "view": {"id": 4, "kind": "object", "records": 7, "start": 12,
            "end": 90}}"#,
    );
    answer::<ViewHint>(r#"{"re": 14}"#);
    answer::<ViewClose>(r#"{"re": 17}"#);
}

#[test]
fn windows() {
    let window = answer::<ViewWindow>(WINDOW_ANSWER);
    assert_eq!(window.end, Some(WindowEnd::Pending));
    answer::<ViewWindow>(r#"{"re": 7, "rev": 0, "records": [], "end": "end", "checked": 0}"#);
    let window = answer::<ViewWindow>(
        r#"{"re": 7, "rev": 12, "end": null, "checked": 3, "records": [
            {"id": "0", "at": 0, "number": 1, "bytes": 8, "valid": true, "text": "{\"a\":1}"},
            {"id": "9", "at": 9, "number": null, "estimate": 2, "key": "user", "bytes": 5000,
             "valid": false, "reason": "not valid JSON", "text": "{\"a\"", "cut": true,
             "violations": [{"path": [], "message": "not valid JSON"},
                            {"path": ["items", 0], "message": "expected string, got number"}],
             "kinds": ["not valid JSON", "items · type"], "state": "edited", "kept": true,
             "changed": [["a"], ["items", 0]]},
            {"id": "9+1", "at": 9, "number": null, "bytes": 2, "valid": null, "state": "inserted",
             "text": "{}"},
            {"id": "5009", "at": 5009, "number": 3, "bytes": 2, "valid": true, "state": "deleted",
             "text": "{}"}]}"#,
    );
    assert!(window.records[1].cut && window.records[1].kept);
    assert!(!window.records[0].cut && !window.records[0].kept);
}

/// In `{"orders": [ … ]}` the member `orders` is listed while the index is still
/// inside it.
#[test]
fn a_record_whose_end_is_not_known_has_no_size() {
    let window = answer::<ViewWindow>(
        r#"{"re": 7, "rev": 0, "end": "pending", "checked": 1, "records": [
            {"id": "1", "at": 1, "number": 1, "key": "orders", "bytes": null, "valid": null,
             "text": "[{\"id\":1}", "cut": true}]}"#,
    );
    assert_eq!(window.records[0].bytes, None);
}

#[test]
fn a_syntax_error_ends_a_document() {
    answer::<ViewWindow>(
        r#"{"re": 7, "rev": 0, "records": [], "end": "end", "checked": 0,
            "syntaxError": {"offset": 8421376, "reason": "expected a comma",
                            "context": "} {\"id\": �"}}"#,
    );
}

#[test]
fn records() {
    let whole = answer::<RecordGet>(
        r#"{"re": 18, "rev": 12, "bytes": 8, "valid": true, "text": "{\"a\": 1}"}"#,
    );
    assert_eq!(whole.content, RecordContent::Text(r#"{"a": 1}"#.to_owned()));
    assert!(!whole.cut);
    // The start of a broken record that is too large to send whole.
    let start = answer::<RecordGet>(
        r#"{"re": 18, "rev": 12, "bytes": 3000000, "cut": true, "valid": false,
            "reason": "not valid JSON", "text": "{\"a\": "}"#,
    );
    assert!(start.cut);
    answer::<RecordGet>(
        r#"{"re": 18, "rev": 12, "bytes": 900030, "valid": null, "outline": {"cut": false, "parts": [
            "{\"items\": ",
            {"path": ["items"], "kind": "array", "bytes": 300000, "children": 4100},
            ", \"by\": ",
            {"path": ["by"], "kind": "object", "bytes": 300000, "children": 2},
            ", \"note\": ",
            {"path": ["note"], "kind": "string", "bytes": 300000, "children": null},
            "}"]}}"#,
    );
}

#[test]
fn a_view_names_the_texts_to_mark() {
    let marked = answer::<ViewOpen>(
        r#"{"re": 11, "view": {"id": 3, "kind": "list", "records": null, "start": 0, "end": null,
            "highlights": [{"kind": "text", "text": "a", "ignoreCase": true},
                           {"kind": "pattern", "pattern": "a+", "flags": "i"}]}}"#,
    );
    assert_eq!(
        marked.view.highlights,
        [
            Highlight::Text {
                text: "a".to_owned(),
                ignore_case: true,
            },
            Highlight::Pattern {
                pattern: "a+".to_owned(),
                flags: "i".to_owned(),
            },
        ]
    );
    let plain = answer::<ViewOpen>(
        r#"{"re": 11, "view": {"id": 3, "kind": "list", "records": 4, "start": 0, "end": 52}}"#,
    );
    assert!(plain.view.highlights.is_empty());
}

#[test]
fn a_view_names_what_could_be_indexed() {
    let named = answer::<ViewOpen>(
        r#"{"re": 11, "view": {"id": 3, "kind": "list", "records": 4, "start": 0, "end": 52,
            "unindexed": ["level", "user.id"]}}"#,
    );
    assert_eq!(named.view.unindexed, ["level", "user.id"]);
    let none = answer::<ViewOpen>(
        r#"{"re": 11, "view": {"id": 3, "kind": "list", "records": 4, "start": 0, "end": 52}}"#,
    );
    assert!(none.view.unindexed.is_empty());
}
