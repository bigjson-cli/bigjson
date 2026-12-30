//! The events, and the error codes.

use bigjson::protocol::{ErrorCode, ServerEvent, TextRange};

use crate::round_trip;

/// The table "Events" in section 12 of the design spec: each event with and
/// without its optional fields.
const EVENTS: &[&str] = &[
    r#"{"ev": "index.progress", "file": 1, "container": ["0", "items"], "bytes": 4096,
        "records": 51, "done": false}"#,
    r#"{"ev": "profile.ready", "file": 1, "container": []}"#,
    // The numbers of the third example of the "Transport" part, with every field
    // that the table requires.
    r#"{"ev": "view.count", "view": 3, "matched": 812, "checked": 90000, "done": false,
        "total": null, "share": 0.25, "skipped": 0, "broken": 0, "elapsed": 1200,
        "ticks": [0, 800, 12]}"#,
    r#"{"ev": "view.count", "view": 3, "matched": 812, "checked": 90000, "done": false,
        "total": 100000, "share": 0.9, "cancelled": true, "skipped": 2, "broken": 5,
        "elapsed": 1200, "ticks": [], "kinds": [{"kind": "user.email · format", "count": 9},
                                                {"kind": null, "count": 3}]}"#,
    r#"{"ev": "view.count", "view": 3, "matched": 0, "checked": 0, "done": false,
        "total": null, "share": 0.0, "skipped": 0, "broken": 0, "elapsed": 0, "ticks": [],
        "kinds": []}"#,
    r#"{"ev": "tally.counts", "tally": 2, "done": false, "counts": [
        {"file": 1, "rev": 4, "matched": 9, "bytes": 512, "checked": 100, "done": true},
        {"file": 2, "rev": 0, "matched": 0, "bytes": 0, "checked": 0, "done": true,
         "failed": true}]}"#,
    r#"{"ev": "tally.counts", "tally": 2, "done": true, "counts": []}"#,
    r#"{"ev": "view.records", "view": 3, "re": 7, "end": null, "checked": 51300, "rev": 12,
        "records": [{"id": "0", "at": 0, "number": 1, "bytes": 2, "valid": true, "text": "{}"}]}"#,
    r#"{"ev": "view.records", "view": 3, "re": 7, "end": "end", "checked": 51300, "rev": 12,
        "records": [], "syntaxError": {"offset": 90, "reason": "unexpected end", "context": ""}}"#,
    r#"{"ev": "changes.updated", "file": 1, "count": 2, "rev": 13, "touched": ["0", "0+1"],
        "undoable": true, "redoable": false}"#,
    r#"{"ev": "changes.updated", "file": 1, "count": 0, "rev": 14, "touched": null,
        "undoable": false, "redoable": true}"#,
    r#"{"ev": "files.updated", "files": []}"#,
    r#"{"ev": "files.updated", "files": [{"id": 1, "path": "/data/a.jsonl", "name": "a.jsonl",
        "kind": "jsonl", "holds": "list", "size": 52, "pending": 0, "records": null}]}"#,
    r#"{"ev": "file.changed", "file": 1, "what": "grown", "added": 20, "canSaveAs": true}"#,
    r#"{"ev": "file.changed", "file": 1, "what": "changed", "canSaveAs": false}"#,
    r#"{"ev": "file.changed", "file": 1, "what": "gone", "canSaveAs": true}"#,
    r#"{"ev": "save.progress", "file": 1, "written": 10, "total": 60, "done": false}"#,
    r#"{"ev": "save.progress", "file": 1, "written": 60, "total": 60, "done": true,
        "anchors": [{"view": 3, "container": [], "anchor": "12", "ids": {"9": "12"}}]}"#,
    r#"{"ev": "save.progress", "file": 1, "written": 40, "total": 60, "done": true,
        "failed": true}"#,
    r#"{"ev": "save.late", "file": 1}"#,
    r#"{"ev": "session.updated", "session": null}"#,
    r#"{"ev": "session.updated", "session": {"id": "a-12345678", "name": "a",
        "folder": "/work/sessions", "view": {"active": "/data/a.jsonl", "places": [
            {"file": "/data/a.jsonl", "container": [], "fraction": 0.5}]},
        "missing": [{"path": "/data/b.json", "name": "b.json", "why": "held",
                     "message": "Not opened: somebody else made this session"}]}}"#,
    r#"{"ev": "index.updated", "file": 1, "container": [],
        "records": {"state": "building", "share": 0.5, "bytes": 0, "builtAt": null},
        "fields": [{"path": "level", "state": "ready", "share": 1.0, "bytes": 9, "builtAt": 3}],
        "refused": "session"}"#,
    r#"{"ev": "stages.updated", "file": 1, "container": ["0"], "stages": [
        {"id": 1, "text": "a"}, {"id": 2, "parent": 1, "name": "n", "text": "b", "rest": true}]}"#,
    r#"{"ev": "stages.updated", "file": 1, "container": [], "stages": []}"#,
    r#"{"ev": "error", "code": "internal", "message": "Something went wrong."}"#,
    r#"{"ev": "error", "re": 7, "code": "not_found", "message": "No file at `/a`", "view": 3,
        "file": 1}"#,
];

/// The name of an event. A new event makes this fail to compile: add it here, to
/// the texts above and to the list below.
fn name(event: &ServerEvent) -> &'static str {
    match event {
        ServerEvent::IndexProgress(_) => "index.progress",
        ServerEvent::ProfileReady(_) => "profile.ready",
        ServerEvent::ViewCount(_) => "view.count",
        ServerEvent::TallyCounts(_) => "tally.counts",
        ServerEvent::ViewRecords(_) => "view.records",
        ServerEvent::ChangesUpdated(_) => "changes.updated",
        ServerEvent::FilesUpdated(_) => "files.updated",
        ServerEvent::FileChanged(_) => "file.changed",
        ServerEvent::SaveProgress(_) => "save.progress",
        ServerEvent::SaveLate(_) => "save.late",
        ServerEvent::SessionUpdated(_) => "session.updated",
        ServerEvent::IndexUpdated(_) => "index.updated",
        ServerEvent::StagesUpdated(_) => "stages.updated",
        ServerEvent::Error(_) => "error",
    }
}

#[test]
fn every_event_survives_a_round_trip() {
    let mut names: Vec<&str> = EVENTS
        .iter()
        .map(|text| name(&round_trip::<ServerEvent>(text)))
        .collect();
    names.dedup();
    assert_eq!(
        names,
        [
            "index.progress",
            "profile.ready",
            "view.count",
            "tally.counts",
            "view.records",
            "changes.updated",
            "files.updated",
            "file.changed",
            "save.progress",
            "save.late",
            "session.updated",
            "index.updated",
            "stages.updated",
            "error",
        ]
    );
}

/// The codes in section 17 of the design spec, and `cancelled` from section 12.
#[test]
fn the_error_codes_are_those_of_the_spec() {
    let codes = r#"["not_found", "no_permission", "is_folder", "encoding", "bad_id",
        "container_gone", "filter", "regex", "query", "schema", "schema_ref", "counting", "too_large",
        "changed", "no_space", "cannot_replace", "locked", "write_failed", "exists", "upload",
        "internal", "outside_root", "read_only", "saving", "bad_request", "not_open", "read_failed",
        "cancelled", "session_busy", "session_damaged", "no_session", "busy", "bad_name",
        "index_refused", "stage_refused", "change_refused", "unsaved"]"#;
    round_trip::<Vec<ErrorCode>>(codes);
}

#[test]
fn the_new_codes_are_written_as_in_the_spec() {
    for (code, text) in [
        (ErrorCode::SessionBusy, "session_busy"),
        (ErrorCode::SessionDamaged, "session_damaged"),
        (ErrorCode::NoSession, "no_session"),
        (ErrorCode::Busy, "busy"),
        (ErrorCode::BadName, "bad_name"),
        (ErrorCode::IndexRefused, "index_refused"),
        (ErrorCode::StageRefused, "stage_refused"),
        (ErrorCode::ChangeRefused, "change_refused"),
        (ErrorCode::Unsaved, "unsaved"),
    ] {
        assert_eq!(serde_json::to_value(code).expect("it can be written"), text);
        assert_eq!(round_trip::<ErrorCode>(&format!("{text:?}")), code);
    }
}

#[test]
fn a_count_tells_what_indexes_answered() {
    let from_index = |more: &str| {
        let text = format!(
            r#"{{"ev": "view.count", "view": 3, "matched": 0, "checked": 9, "done": true,
                "total": 9, "share": 1.0, "skipped": 0, "broken": 0, "elapsed": 0,
                "ticks": []{more}}}"#
        );
        let ServerEvent::ViewCount(count) = round_trip(&text) else {
            panic!("not a count: {text}");
        };
        count.from_index
    };
    assert_eq!(from_index(r#", "fromIndex": 0.75"#), Some(0.75));
    assert_eq!(from_index(""), None);
}

#[test]
fn an_error_of_a_filter_has_a_span() {
    let span = |text| {
        let ServerEvent::Error(report) = round_trip(text) else {
            panic!("not an error: {text}");
        };
        report.span
    };
    let marked = r#"{"ev": "error", "re": 7, "code": "filter", "message": "Expected a value",
        "span": {"start": 3, "end": 7}}"#;
    assert_eq!(span(marked), Some(TextRange { start: 3, end: 7 }));
    let plain = r#"{"ev": "error", "re": 7, "code": "not_open", "message": "It is not open"}"#;
    assert_eq!(span(plain), None);
}

#[test]
fn an_index_tells_its_size() {
    let size = |text| {
        let ServerEvent::IndexProgress(progress) = round_trip(text) else {
            panic!("not the progress of an index: {text}");
        };
        progress.size
    };
    let known = r#"{"ev": "index.progress", "file": 1, "container": ["0"], "bytes": 40,
        "records": 5, "done": false, "size": 90}"#;
    assert_eq!(size(known), Some(90));
    let unknown = r#"{"ev": "index.progress", "file": 1, "container": ["0"], "bytes": 40,
        "records": 5, "done": false}"#;
    assert_eq!(size(unknown), None);
}
