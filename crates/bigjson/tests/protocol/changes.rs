//! `change.*`, `changes.export`, `bulk.preview`, `save`, `save.as` and `export`.

use bigjson::protocol::{
    BulkPreview, ChangeAdd, ChangeDiscard, ChangeList, ChangeRedo, ChangeRevert, ChangeUndo,
    ChangesExport, ClientRequest, Export, ExportTarget, Save, SaveAs,
};

use crate::{answer, refusal};

pub const REQUESTS: &[&str] = &[
    r#"{"id": 1, "op": "change.add", "file": 1, "change": {"kind": "set", "container": [],
        "id": "0", "path": ["user", "tags", 0], "text": "\"pro\""}}"#,
    r#"{"id": 2, "op": "change.add", "file": 1, "change": {"kind": "rename",
        "container": ["0"], "id": "12", "path": [], "to": "tier"}}"#,
    r#"{"id": 3, "op": "change.add", "file": 1, "change": {"kind": "replace", "container": [],
        "id": "0", "text": "{}"}}"#,
    r#"{"id": 4, "op": "change.add", "file": 1, "change": {"kind": "insert", "container": [],
        "after": "0", "text": "{}"}}"#,
    r#"{"id": 5, "op": "change.add", "file": 1, "change": {"kind": "insert", "container": [],
        "after": null, "text": "{}"}}"#,
    r#"{"id": 6, "op": "change.add", "file": 1, "change": {"kind": "duplicate",
        "container": [], "id": "0"}}"#,
    r#"{"id": 7, "op": "change.add", "file": 1, "change": {"kind": "delete", "container": [],
        "id": "0+1"}}"#,
    r#"{"id": 8, "op": "change.add", "file": 1, "change": {"kind": "bulk", "view": 3,
        "action": {"op": "set", "path": "items[].price", "text": "0"}}}"#,
    r#"{"id": 9, "op": "change.add", "file": 1, "change": {"kind": "bulk", "view": 3,
        "action": {"op": "remove", "path": "user.plan"}}}"#,
    r#"{"id": 10, "op": "change.add", "file": 1, "change": {"kind": "bulk", "view": 3,
        "action": {"op": "rename", "path": "user.plan", "to": "tier"}}}"#,
    r#"{"id": 11, "op": "change.add", "file": 1, "change": {"kind": "bulk", "view": 3,
        "action": {"op": "delete"}}}"#,
    r#"{"id": 12, "op": "change.undo", "file": 1}"#,
    r#"{"id": 13, "op": "change.redo", "file": 1}"#,
    r#"{"id": 14, "op": "change.discard", "file": 1}"#,
    r#"{"id": 15, "op": "change.revert", "file": 1, "seq": 4}"#,
    r#"{"id": 16, "op": "change.list", "file": 1}"#,
    r#"{"id": 17, "op": "changes.export", "file": 1}"#,
    r#"{"id": 18, "op": "bulk.preview", "view": 3, "action": {"op": "delete"}}"#,
    r#"{"id": 19, "op": "save", "file": 1}"#,
    r#"{"id": 20, "op": "save.as", "file": 1, "path": "/data/b.jsonl"}"#,
    r#"{"id": 21, "op": "save.as", "file": 1, "path": "/data/b.jsonl", "overwrite": true}"#,
    r#"{"id": 22, "op": "export", "view": 3, "format": "jsonl"}"#,
    r#"{"id": 23, "op": "export", "view": 3, "format": "json", "path": "/data/c.json",
        "overwrite": true}"#,
];

/// The table "Requests" in section 12 of the design spec, in its order.
#[test]
fn the_requests_are_those_of_the_spec() {
    let names = [
        "hello",
        "prefs.get",
        "prefs.set",
        "fs.list",
        "fs.complete",
        "fs.recent",
        "fs.locate",
        "file.open",
        "file.close",
        "file.reload",
        "view.open",
        "view.window",
        "view.hint",
        "view.close",
        "record.get",
        "profile.get",
        "analyze",
        "export",
        "query.analyze",
        "export.preview",
        "cancel",
        "session.list",
        "session.open",
        "session.create",
        "session.rename",
        "session.duplicate",
        "session.delete",
        "session.save",
        "session.mend",
        "index.list",
        "index.create",
        "index.rebuild",
        "index.stop",
        "index.delete",
        "stages.get",
        "stages.change",
        "stages.text",
        "storage.get",
        "storage.clear",
        "change.add",
        "change.undo",
        "change.redo",
        "change.discard",
        "change.revert",
        "change.list",
        "changes.export",
        "bulk.preview",
        "save",
        "save.as",
        "schema.infer",
    ];
    assert_eq!(ClientRequest::OPS, names);
}

#[test]
fn an_insert_must_say_where() {
    let error = refusal(
        r#"{"id": 1, "op": "change.add", "file": 1,
            "change": {"kind": "insert", "container": [], "text": "{}"}}"#,
    );
    assert!(error.contains("`after`"), "{error}");
}

#[test]
fn changes() {
    answer::<ChangeAdd>(r#"{"re": 1, "seq": 1}"#);
    answer::<ChangeAdd>(r#"{"re": 4, "seq": 2, "id": "0+1"}"#);
    answer::<ChangeUndo>(r#"{"re": 12}"#);
    answer::<ChangeRedo>(r#"{"re": 13}"#);
    answer::<ChangeDiscard>(r#"{"re": 14}"#);
    answer::<ChangeRevert>(r#"{"re": 15}"#);
    answer::<ChangesExport>(r#"{"re": 17, "download": "5f3c"}"#);
}

#[test]
fn the_list_of_changes() {
    let list = answer::<ChangeList>(
        r#"{"re": 16, "undoable": true, "redoable": false, "changes": [
            {"seq": 1, "kind": "set", "container": [], "id": "0", "number": 1,
             "path": ["user", 0], "before": "1", "after": "2"},
            {"seq": 2, "kind": "rename", "container": [], "id": "9", "number": null,
             "path": ["plan"], "before": "plan", "after": "tier"},
            {"seq": 3, "kind": "replace", "container": ["0"], "id": "9", "number": 2,
             "before": "{}", "after": "[]"},
            {"seq": 4, "kind": "insert", "container": [], "id": "start+1", "number": null,
             "after": "{}"},
            {"seq": 5, "kind": "duplicate", "container": [], "id": "9+2", "number": 2,
             "after": "{}"},
            {"seq": 6, "kind": "delete", "container": [], "id": "9", "number": 2},
            {"seq": 7, "kind": "bulk", "container": [], "count": 812,
             "action": {"op": "remove", "path": "user.plan"},
             "where": {"mode": "filter", "text": "a == 1"}},
            {"seq": 8, "kind": "bulk", "container": [], "count": 3, "action": {"op": "delete"},
             "where": {"mode": "schema", "show": "violations"}},
            {"seq": 9, "kind": "bulk", "container": [], "count": 3, "action": {"op": "delete"},
             "where": {"mode": "schema", "show": "violations", "kind": "a · type"}}]}"#,
    );
    assert_eq!(list.changes.len(), 9);
    answer::<ChangeList>(r#"{"re": 16, "undoable": false, "redoable": true, "changes": []}"#);
}

#[test]
fn bulk_previews() {
    answer::<BulkPreview>(
        r#"{"re": 18, "count": 812, "complete": false, "samples": [
            {"id": "0", "number": 1, "before": "\"pro\"", "after": null},
            {"id": "9+1", "number": null, "before": null, "after": "\"pro\""}]}"#,
    );
}

#[test]
fn saving() {
    answer::<Save>(
        r#"{"re": 19,
            "file": {"id": 1, "path": "/data/a.jsonl", "name": "a.jsonl", "kind": "jsonl",
                     "size": 60, "pending": 0, "records": 5},
            "identity": {"size": 60, "mtime": 1766448000123, "head": "9f86d0", "tail": "60303a"},
            "anchors": [
             {"view": 3, "container": [], "anchor": "12", "ids": {"9": "12", "9+1": "20"}},
             {"view": 4, "container": ["12", "items"], "anchor": "30", "ids": {}},
             {"view": 5, "container": null, "anchor": null, "ids": {}}]}"#,
    );
    answer::<SaveAs>(
        r#"{"re": 20, "file": {"id": 2, "path": "/data/b.jsonl", "name": "b.jsonl",
            "kind": "jsonl", "size": 60, "pending": 0, "records": null}}"#,
    );
}

#[test]
fn exporting() {
    let file = answer::<Export>(
        r#"{"re": 23, "records": 810, "skipped": 2, "failed": 0, "path": "/data/c.json"}"#,
    );
    assert_eq!(file.target, ExportTarget::Path("/data/c.json".to_owned()));
    let download = answer::<Export>(
        r#"{"re": 22, "records": 812, "skipped": 0, "failed": 0, "download": "5f3c"}"#,
    );
    assert_eq!(download.target, ExportTarget::Download("5f3c".to_owned()));
}
