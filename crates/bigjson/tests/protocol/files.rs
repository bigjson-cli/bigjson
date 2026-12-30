//! `hello`, `prefs.*`, `fs.*`, `file.*` and `cancel`.

use bigjson::protocol::{
    Cancel, ClientRequest, Empty, FileClose, FileOpen, FileReload, FsComplete, FsList, FsLocate,
    FsRecent, Hello, HistoryEntry, PrefsGet, PrefsSet,
};
use serde_json::{Value, json};

use crate::{answer, refusal, request};

#[test]
fn hello() {
    answer::<Hello>(
        r#"{"re": 1, "version": "0.1.0", "run": "b7c1", "readOnly": false, "roots": [],
            "limits": {"windowRecords": 1, "openWhole": 2, "copy": 3, "rawEdit": 4,
                       "duplicate": 5, "keepIds": 6, "hash": 7, "message": 8},
            "files": []}"#,
    );
    let hello = answer::<Hello>(
        r#"{"re": 1, "version": "0.1.0", "run": "b7c1", "readOnly": true, "roots": ["/data"],
            "limits": {"windowRecords": 1, "openWhole": 2, "copy": 3, "rawEdit": 4,
                       "duplicate": 5, "keepIds": 6, "hash": 7, "message": 8},
            "files": [{"id": 1, "path": "/data/a.jsonl", "name": "a.jsonl", "kind": "jsonl", "holds": "list",
                       "size": 52, "pending": 0, "records": 4},
                      {"id": 2, "path": "/cache/7f", "name": "stdin", "kind": "jsonl", "holds": "list",
                       "size": 9, "pending": 0, "records": null, "input": "arriving"},
                      {"id": 3, "path": "/cache/7e", "name": "stdin", "kind": "json", "holds": "object",
                       "size": 9, "pending": 0, "records": 1, "input": "ended"}],
            "openDialog": "/data"}"#,
    );
    assert_eq!(hello.open_dialog.as_deref(), Some("/data"));
}

#[test]
fn prefs() {
    answer::<PrefsGet>(
        r#"{"re": 2, "theme": null, "wrap": false, "colours": true, "depth": 2,
            "stripFolded": false, "filterView": "tree", "history": [], "queries": []}"#,
    );
    answer::<PrefsGet>(
        r#"{"re": 2, "theme": "light", "wrap": true, "colours": false, "depth": null,
            "stripFolded": true, "filterView": "code", "history": [{"text": "a == 1", "starred": false}],
            "queries": [{"text": "$.map(r => r.id)", "starred": true}]}"#,
    );
    answer::<PrefsSet>(r#"{"re": 3}"#);
}

/// The names of preferences are written twice in the Rust types: as the fields
/// of `Prefs` and as the keys of `prefs.set`. They must agree. Only the two
/// histories are no preferences: they change in steps.
#[test]
fn every_preference_can_be_set() {
    let prefs = json!({
        "theme": "dark", "wrap": true, "colours": true, "depth": 1,
        "stripFolded": true, "filterView": "code", "history": [], "queries": [],
    });
    let read = answer::<PrefsGet>(&with(&prefs, "re", 1).to_string());
    let written = serde_json::to_value(read).expect("preferences can be written");
    assert_eq!(written, prefs);
    let preferences = prefs.as_object().expect("an object").iter();
    for (key, value) in
        preferences.filter(|(key, _)| !["history", "queries"].contains(&key.as_str()))
    {
        request(&json!({"id": 1, "op": "prefs.set", "key": key, "value": value}).to_string());
    }
}

#[test]
fn the_history_changes_in_steps() {
    let step = |text| {
        let ClientRequest::PrefsSet(step) = request(text) else {
            panic!("not a prefs.set: {text}");
        };
        step
    };
    assert_eq!(
        step(r#"{"id": 1, "op": "prefs.set", "key": "historyUse", "value": "level == \"error\""}"#),
        PrefsSet::HistoryUse("level == \"error\"".to_owned())
    );
    assert_eq!(
        step(
            r#"{"id": 1, "op": "prefs.set", "key": "historyStar",
                "value": {"text": "a == 1", "starred": true}}"#
        ),
        PrefsSet::HistoryStar(HistoryEntry {
            text: "a == 1".to_owned(),
            starred: true,
        })
    );
    assert_eq!(
        step(r#"{"id": 1, "op": "prefs.set", "key": "historyClear", "value": {}}"#),
        PrefsSet::HistoryClear(Empty {})
    );
}

/// Two tabs would overwrite each other's filters with it.
#[test]
fn the_whole_history_is_not_taken() {
    for key in ["history", "queries"] {
        let text = json!({"id": 1, "op": "prefs.set", "key": key, "value": []});
        let error = refusal(&text.to_string());
        assert!(error.contains(&format!("`{key}`")), "{error}");
    }
}

fn with(object: &Value, key: &str, value: u64) -> Value {
    let mut object = object.clone();
    object[key] = value.into();
    object
}

#[test]
fn file_browsing() {
    answer::<FsList>(
        r#"{"re": 10, "path": "/data", "parent": "/", "cut": true, "entries": [
            {"name": "exports", "kind": "folder", "size": null, "mtime": 1766448000000},
            {"name": "a.jsonl", "kind": "file", "size": 52, "mtime": null}]}"#,
    );
    answer::<FsList>(r#"{"re": 10, "path": "/", "parent": null, "cut": false, "entries": []}"#);
    answer::<FsComplete>(r#"{"re": 11, "paths": ["/data/exports/"]}"#);
    answer::<FsRecent>(
        r#"{"re": 12, "files": [
            {"path": "/data/a.jsonl", "name": "a.jsonl", "size": 52, "mtime": -1},
            {"path": "/gone/b.json", "name": "b.json", "size": null, "mtime": null}]}"#,
    );
    answer::<FsLocate>(r#"{"re": 13, "matches": [], "sure": false}"#);
    answer::<FsLocate>(r#"{"re": 14, "matches": [{"path": "/data/a.jsonl"}], "sure": true}"#);
}

#[test]
fn open_files() {
    let file = r#"{"re": 15, "file": {"id": 1, "path": "/data/a.json", "name": "a.json",
        "kind": "json", "holds": "object", "size": 9007199254740991, "pending": 3, "records": null}}"#;
    answer::<FileOpen>(file);
    answer::<FileReload>(file);
    answer::<FileClose>(r#"{"re": 17}"#);
    answer::<Cancel>(r#"{"re": 20}"#);
}
