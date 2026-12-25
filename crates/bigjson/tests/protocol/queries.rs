//! `export` with its fields of phase 2y, `export.preview` and `query.analyze`.

use bigjson::protocol::{
    ClientRequest, Empty, ErrorCode, Export, ExportFormat, ExportPreview, ExportTarget,
    HistoryEntry, MissingValue, PrefsSet, PreviewEnd, QueryAnalyze, SessionPlace,
};
use serde_json::{Value, json};

use crate::{answer, request, round_trip};

const EXPORT_ALL: &str = r#"{"id": 9, "op": "export", "view": 3, "format": "csv",
    "query": "$.map(r => ({id: r.id}))", "missing": {"value": "null"}, "guard": false,
    "excel": true, "path": "/tmp/a.csv", "overwrite": true}"#;

pub const REQUESTS: &[&str] = &[
    r#"{"id": 9, "op": "export", "view": 3, "format": "csv",
        "query": "$.map(r => ({id: r.id}))", "missing": {"value": "null"}, "excel": true,
        "path": "/tmp/a.csv"}"#,
    EXPORT_ALL,
    r#"{"id": 10, "op": "export.preview", "view": 3, "format": "jsonl",
        "query": "$.map(r => r.id)", "missing": "omit"}"#,
    r#"{"id": 11, "op": "export.preview", "view": 3, "format": "tsv", "guard": false}"#,
    r#"{"id": 12, "op": "query.analyze", "file": 1, "container": ["0", "items"],
        "text": "$.map(", "cursor": 6}"#,
    r#"{"id": 13, "op": "query.analyze", "file": 1, "container": [], "text": "$",
        "cursor": 1, "format": "csv"}"#,
];

fn export(text: &str) -> Export {
    match request(text) {
        ClientRequest::Export(export) => export,
        other => panic!("not an export: {other:?}"),
    }
}

fn written(value: &impl serde::Serialize) -> Value {
    serde_json::to_value(value).expect("it can be written")
}

#[test]
fn an_export_of_phase_2_is_as_before() {
    let text = r#"{"id": 1, "op": "export", "view": 3, "format": "jsonl"}"#;
    let read = export(text);
    let plain = Export {
        view: read.view,
        format: ExportFormat::Jsonl,
        path: None,
        overwrite: false,
        query: None,
        missing: None,
        guard: None,
        excel: false,
    };
    assert_eq!(read, plain);
    assert_eq!(written(&plain), json!({"view": 3, "format": "jsonl"}));
}

#[test]
fn an_export_with_a_query() {
    let read = export(EXPORT_ALL);
    let all = Export {
        view: read.view,
        format: ExportFormat::Csv,
        path: Some("/tmp/a.csv".to_owned()),
        overwrite: true,
        query: Some("$.map(r => ({id: r.id}))".to_owned()),
        missing: Some(MissingValue::Value("null".to_owned())),
        guard: Some(false),
        excel: true,
    };
    assert_eq!(read, all);
}

#[test]
fn the_guard_is_on_when_nothing_is_said() {
    for (field, guard) in [
        ("", None),
        (r#", "guard": true"#, Some(true)),
        (r#", "guard": false"#, Some(false)),
    ] {
        // The round trip shows that it is written only when it was there.
        let text = format!(r#"{{"id": 1, "op": "export", "view": 3, "format": "csv"{field}}}"#);
        assert_eq!(export(&text).guard, guard);
        let text = text.replace(r#""export""#, r#""export.preview""#);
        let ClientRequest::ExportPreview(preview) = request(&text) else {
            panic!("not a preview: {text}");
        };
        assert_eq!(preview.guard, guard);
    }
}

#[test]
fn what_is_not_there_has_two_forms() {
    assert_eq!(round_trip::<MissingValue>(r#""omit""#), MissingValue::Omit);
    // As text, so that a number keeps its digits.
    assert_eq!(
        round_trip::<MissingValue>(r#"{"value": "1.0"}"#),
        MissingValue::Value("1.0".to_owned())
    );
    for text in [r#""other""#, r#"{"value": 1}"#] {
        assert!(
            serde_json::from_str::<MissingValue>(text).is_err(),
            "{text}"
        );
    }
}

#[test]
fn an_answer_tells_what_failed() {
    let none = answer::<Export>(
        r#"{"re": 9, "records": 2, "skipped": 0, "failed": 0, "path": "/tmp/a.csv"}"#,
    );
    assert_eq!((none.failed, none.first_failed), (0, None));
    let one = answer::<Export>(
        r#"{"re": 9, "records": 1204, "skipped": 3, "failed": 1, "firstFailed": 17,
            "path": "/tmp/a.csv"}"#,
    );
    assert_eq!((one.failed, one.first_failed), (1, Some(17)));
    assert_eq!(one.target, ExportTarget::Path("/tmp/a.csv".to_owned()));
}

#[test]
fn a_table_format_is_a_word() {
    for (word, format) in [
        ("jsonl", ExportFormat::Jsonl),
        ("json", ExportFormat::Json),
        ("csv", ExportFormat::Csv),
        ("tsv", ExportFormat::Tsv),
    ] {
        assert_eq!(round_trip::<ExportFormat>(&format!("{word:?}")), format);
    }
}

#[test]
fn a_query_is_analysed_for_a_table() {
    let format = |field: &str| {
        let text = format!(
            r#"{{"id": 1, "op": "query.analyze", "file": 1, "container": [], "text": "$",
                "cursor": 1{field}}}"#
        );
        let ClientRequest::QueryAnalyze(analyze) = request(&text) else {
            panic!("not a query.analyze: {text}");
        };
        analyze.format
    };
    assert_eq!(format(r#", "format": "csv""#), Some(ExportFormat::Csv));
    assert_eq!(format(""), None);
    let columns = |field: &str| {
        let answer = answer::<QueryAnalyze>(&format!(
            r#"{{"re": 1, "tokens": [{{"start": 0, "end": 1, "type": "meta"}}],
                "error": {{"start": 1, "end": 1, "message": "No."}},
                "completions": [{{"label": "map", "kind": "method", "detail": "", "insert": "map(",
                    "from": 2, "to": 2}}]{field}, "whole": true}}"#
        ));
        assert!(answer.whole);
        answer.columns
    };
    let names = vec!["id".to_owned(), "who.id".to_owned()];
    assert_eq!(columns(r#", "columns": ["id", "who.id"]"#), Some(names));
    assert_eq!(columns(r#", "columns": []"#), Some(Vec::new()));
    assert_eq!(columns(""), None);
}

#[test]
fn a_preview_has_no_path() {
    let text = r#"{"view": 3, "format": "json", "path": "/tmp/a.json"}"#;
    let preview: ExportPreview = serde_json::from_str(text).expect("it is read");
    assert_eq!(written(&preview), json!({"view": 3, "format": "json"}));
}

#[test]
fn a_preview_tells_why_it_ends() {
    for (word, end) in [
        ("all", PreviewEnd::All),
        ("limit", PreviewEnd::Limit),
        ("time", PreviewEnd::Time),
    ] {
        let answer = answer::<ExportPreview>(&format!(
            r#"{{"re": 10, "text": "1\n2\n", "outputs": 2, "looked": 3, "skipped": 1, "failed": 0,
                "end": {word:?}}}"#
        ));
        assert_eq!(answer.end, end);
        assert_eq!((answer.outputs, answer.looked), (2, 3));
    }
}

#[test]
fn the_history_of_queries_has_its_keys() {
    let entry = HistoryEntry {
        text: "$.map(r => r.id)".to_owned(),
        starred: true,
    };
    for (change, text) in [
        (
            PrefsSet::QueryUse("$.map(r => r.id)".to_owned()),
            r#"{"key": "queryUse", "value": "$.map(r => r.id)"}"#,
        ),
        (
            PrefsSet::QueryStar(entry),
            r#"{"key": "queryStar", "value": {"text": "$.map(r => r.id)", "starred": true}}"#,
        ),
        (
            PrefsSet::QueryClear(Empty {}),
            r#"{"key": "queryClear", "value": {}}"#,
        ),
    ] {
        assert_eq!(round_trip::<PrefsSet>(text), change);
    }
}

#[test]
fn a_place_remembers_a_query() {
    let query = |field: &str| {
        let text =
            format!(r#"{{"file": "/data/a.jsonl", "container": []{field}, "fraction": 0.5}}"#);
        round_trip::<SessionPlace>(&text).query
    };
    let text = "$.map(r => r.id)";
    assert_eq!(
        query(&format!(r#", "query": {text:?}"#)).as_deref(),
        Some(text)
    );
    assert_eq!(query(""), None);
}

#[test]
fn the_code_of_a_query_is_query() {
    assert_eq!(round_trip::<ErrorCode>(r#""query""#), ErrorCode::Query);
}
