//! `change.*`, `changes.export`, `bulk.preview`, `save`, `save.as` and `export`.

use bigjson::protocol::{
    BulkPreview, BulkWhere, ChangeAdd, ChangeDiscard, ChangeList, ChangeListAnswer, ChangeRedo,
    ChangeRevert, ChangeUndo, ChangesExport, ClientRequest, ContainerFind, ContainerNamed, Export,
    ExportTarget, FileId, PathStep, Save, SaveAs, SaveProgress, SchemaShow, ServerEvent,
};
use serde_json::{Value, json};

use crate::{answer, refusal, request, round_trip};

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
        "file.show",
        "view.open",
        "view.window",
        "view.hint",
        "view.close",
        "tally.open",
        "tally.close",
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
        "container.find",
        "container.named",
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
        r#"{"re": 16, "older": 4, "rev": 20, "undoable": true, "redoable": false, "changes": [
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
            {"seq": 6, "rests": true, "kind": "delete", "container": [], "id": "9", "number": 2},
            {"seq": 7, "kind": "bulk", "container": [], "count": 812,
             "action": {"op": "remove", "path": "user.plan"},
             "where": {"mode": "filter", "text": "a == 1"}},
            {"seq": 8, "kind": "bulk", "container": [], "count": 3, "action": {"op": "delete"},
             "where": {"mode": "schema", "show": "violations"}},
            {"seq": 9, "kind": "bulk", "container": [], "count": 3, "action": {"op": "delete"},
             "where": {"mode": "schema", "show": "violations", "kind": "a · type"}},
            {"seq": 10, "kind": "bulk", "container": [], "count": 3, "action": {"op": "delete"},
             "where": {"mode": "filter", "text": "b", "within": [
                {"text": "a"}, {"text": "c", "rest": true}]}},
            {"seq": 11, "kind": "bulk", "container": [], "count": 3, "action": {"op": "delete"},
             "where": {"mode": "schema", "show": "matches", "within": [{"text": "a"}]}}]}"#,
    );
    assert_eq!(list.changes.len(), 11);
    assert_eq!((list.older, list.rev), (Some(4), 20));
    answer::<ChangeList>(
        r#"{"re": 16, "rev": 0, "undoable": false, "redoable": true, "changes": []}"#,
    );
}

#[test]
fn bulk_previews() {
    answer::<BulkPreview>(
        r#"{"re": 18, "count": 812, "complete": false, "samples": [
            {"id": "0", "number": 1, "before": "\"pro\"", "after": null},
            {"id": "9+1", "number": null, "before": null, "after": "\"pro\""}]}"#,
    );
    answer::<BulkPreview>(
        r#"{"re": 18, "count": 4, "complete": true, "tooLarge": 2, "samples": []}"#,
    );
}

#[test]
fn saving() {
    answer::<Save>(
        r#"{"re": 19,
            "file": {"id": 1, "path": "/data/a.jsonl", "name": "a.jsonl", "kind": "jsonl", "holds": "list",
                     "size": 60, "pending": 0, "records": 5},
            "identity": {"size": 60, "mtime": 1766448000123, "head": "9f86d0", "tail": "60303a"},
            "anchors": [
             {"view": 3, "container": [], "anchor": "12", "ids": {"9": "12", "9+1": "20"}},
             {"view": 4, "container": ["12", "items"], "anchor": "30", "ids": {}},
             {"view": 5, "container": null, "anchor": null, "ids": {}}]}"#,
    );
    answer::<SaveAs>(
        r#"{"re": 20, "file": {"id": 2, "path": "/data/b.jsonl", "name": "b.jsonl",
            "kind": "jsonl", "holds": "list", "size": 60, "pending": 0, "records": null}}"#,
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

/// A page of the version before knows nothing of what may be lost, and of no stages.
#[test]
fn older_messages_are_read() {
    let ClientRequest::FileClose(close) = request(r#"{"id": 1, "op": "file.close", "file": 1}"#)
    else {
        panic!("not a file.close");
    };
    assert_eq!(close.drop, None);
    let reload = request(r#"{"id": 1, "op": "file.reload", "file": 1, "as": "json"}"#);
    let ClientRequest::FileReload(reload) = reload else {
        panic!("not a file.reload");
    };
    assert_eq!(reload.drop, None);
    let rebuild = request(r#"{"id": 1, "op": "index.rebuild", "file": 1}"#);
    let ClientRequest::IndexRebuild(rebuild) = rebuild else {
        panic!("not an index.rebuild");
    };
    assert_eq!(rebuild.drop, None);
    let ClientRequest::Save(save) = request(r#"{"id": 1, "op": "save", "file": 1}"#) else {
        panic!("not a save");
    };
    assert!(!save.force);
    let ClientRequest::ChangeList(list) = request(r#"{"id": 1, "op": "change.list", "file": 1}"#)
    else {
        panic!("not a change.list");
    };
    assert_eq!(list.before, None);

    let filter: BulkWhere = round_trip(r#"{"mode": "filter", "text": "a == 1"}"#);
    let text = "a == 1".to_owned();
    let within = Vec::new();
    assert_eq!(filter, BulkWhere::Filter { text, within });
    let schema: BulkWhere = round_trip(r#"{"mode": "schema", "show": "violations"}"#);
    let expected = BulkWhere::Schema {
        show: SchemaShow::Violations,
        kind: None,
        within: Vec::new(),
    };
    assert_eq!(schema, expected);
}

fn written(value: &impl serde::Serialize) -> Value {
    serde_json::to_value(value).expect("it can be written")
}

#[test]
fn absent_fields_are_not_written() {
    let list = ChangeListAnswer {
        changes: Vec::new(),
        older: None,
        rev: 3,
        undoable: false,
        redoable: false,
    };
    assert_eq!(
        written(&list),
        json!({ "changes": [], "rev": 3, "undoable": false, "redoable": false })
    );
    let progress = ServerEvent::SaveProgress(SaveProgress {
        file: FileId(1),
        written: 1,
        total: 2,
        done: false,
        failed: false,
        anchors: None,
    });
    assert_eq!(
        written(&progress),
        json!({ "ev": "save.progress", "file": 1, "written": 1, "total": 2, "done": false })
    );
}

/// `lines` was renamed to `items`: the page asks where that list is in the file.
#[test]
fn container_find_goes_round() {
    let asked = request(
        r#"{"id": 7, "op": "container.find", "file": 1, "container": [], "record": "120",
            "path": ["items"]}"#,
    );
    let ClientRequest::ContainerFind(find) = asked else {
        panic!("not a container.find");
    };
    assert_eq!(find.record.0, "120");
    assert_eq!(find.path.0, [PathStep::Key("items".to_owned())]);
    let found = answer::<ContainerFind>(r#"{"re": 7, "container": ["120", "lines"]}"#);
    assert_eq!(found.container.0.len(), 2);
}

/// The file was read again: the page asks where the list with this name is now.
#[test]
fn container_named_goes_round() {
    let asked = request(r#"{"id": 7, "op": "container.named", "file": 1, "name": "orders"}"#);
    let ClientRequest::ContainerNamed(named) = asked else {
        panic!("not a container.named");
    };
    assert_eq!((named.file, named.name.as_str()), (FileId(1), "orders"));
    let found = answer::<ContainerNamed>(r#"{"re": 7, "container": ["57"]}"#);
    assert_eq!(found.container.0, [PathStep::Key("57".to_owned())]);
}
