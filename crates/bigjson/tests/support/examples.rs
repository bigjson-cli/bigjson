//! An example of every request, as JSON text: the table "Requests" in section 12 of the
//! design spec, by its parts. The tests of the protocol read them, and those of a running
//! server send them.
#![allow(dead_code)]

/// All of them.
pub fn all() -> Vec<&'static str> {
    [
        files::REQUESTS,
        views::REQUESTS,
        fields::REQUESTS,
        changes::REQUESTS,
        sessions::REQUESTS,
        indexes::REQUESTS,
        queries::REQUESTS,
        stages::REQUESTS,
    ]
    .concat()
}

pub mod files {
    pub const REQUESTS: &[&str] = &[
        r#"{"id": 1, "op": "hello"}"#,
        r#"{"id": 2, "op": "prefs.get"}"#,
        r#"{"id": 3, "op": "prefs.set", "key": "theme", "value": "dark"}"#,
        r#"{"id": 4, "op": "prefs.set", "key": "wrap", "value": true}"#,
        r#"{"id": 5, "op": "prefs.set", "key": "colours", "value": false}"#,
        r#"{"id": 6, "op": "prefs.set", "key": "depth", "value": 2}"#,
        r#"{"id": 7, "op": "prefs.set", "key": "depth", "value": null}"#,
        r#"{"id": 9, "op": "prefs.set", "key": "filterView", "value": "code"}"#,
        r#"{"id": 10, "op": "fs.list", "path": "/data", "all": false}"#,
        r#"{"id": 11, "op": "fs.complete", "prefix": "/data/ex"}"#,
        r#"{"id": 12, "op": "fs.recent"}"#,
        r#"{"id": 13, "op": "fs.locate", "name": "a.jsonl", "size": 52, "mtime": 1766448000123}"#,
        r#"{"id": 14, "op": "fs.locate", "name": "a.jsonl", "size": 52, "mtime": 1766448000123,
            "head": "9f86d0", "tail": "60303a"}"#,
        r#"{"id": 15, "op": "file.open", "path": "/data/a.jsonl"}"#,
        r#"{"id": 16, "op": "file.open", "path": "/data/a.jsonl", "as": "json"}"#,
        r#"{"id": 17, "op": "file.close", "file": 1}"#,
        r#"{"id": 27, "op": "file.close", "file": 1, "drop": 4}"#,
        r#"{"id": 18, "op": "file.reload", "file": 1}"#,
        r#"{"id": 28, "op": "file.reload", "file": 1, "drop": 4, "as": "jsonl"}"#,
        r#"{"id": 19, "op": "file.reload", "file": 1, "as": "jsonl"}"#,
        r#"{"id": 29, "op": "file.show", "file": 1}"#,
        r#"{"id": 20, "op": "cancel", "target": 7}"#,
        r#"{"id": 21, "op": "prefs.set", "key": "historyUse", "value": "level == \"error\""}"#,
        r#"{"id": 22, "op": "prefs.set", "key": "historyStar",
            "value": {"text": "level == \"error\"", "starred": true}}"#,
        r#"{"id": 23, "op": "prefs.set", "key": "historyClear", "value": {}}"#,
        r#"{"id": 24, "op": "prefs.set", "key": "queryUse", "value": "$.map(r => r.id)"}"#,
        r#"{"id": 25, "op": "prefs.set", "key": "queryStar",
            "value": {"text": "$.map(r => r.id)", "starred": false}}"#,
        r#"{"id": 26, "op": "prefs.set", "key": "queryClear", "value": {}}"#,
    ];
}

pub mod views {
    /// The first example of the "Transport" part of the spec.
    pub const WINDOW: &str = r#"{"id": 7, "op": "view.window", "view": 3, "from": {"id": "8421376"}, "dir": 1, "count": 200, "inclusive": true}"#;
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
        r#"{"id": 20, "op": "tally.open", "files": [{"file": 2}, {"file": 1, "schema": "{}"}],
            "spec": {"mode": "filter", "text": "a"}}"#,
        r#"{"id": 21, "op": "tally.close", "tally": 4}"#,
        r#"{"id": 18, "op": "record.get", "file": 1, "container": [], "record": "8421376"}"#,
        r#"{"id": 19, "op": "record.get", "file": 1, "container": ["0", "items"], "record": "52",
            "path": ["tags", 0], "full": true}"#,
    ];
}

pub mod fields {
    pub const REQUESTS: &[&str] = &[
        r#"{"id": 1, "op": "profile.get", "file": 1, "container": []}"#,
        r#"{"id": 2, "op": "analyze", "file": 1, "container": ["0", "items"], "text": "a > ",
            "cursor": 4}"#,
        r#"{"id": 4, "op": "profile.get", "file": 1, "container": [], "more": [2, 3]}"#,
        r#"{"id": 5, "op": "analyze", "file": 1, "container": [], "more": [2], "text": "a > ",
            "cursor": 4, "tree": true}"#,
        r#"{"id": 3, "op": "schema.infer", "file": 1, "container": []}"#,
    ];
}

pub mod changes {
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
        r#"{"id": 27, "op": "change.undo", "file": 1, "seq": 4}"#,
        r#"{"id": 13, "op": "change.redo", "file": 1}"#,
        r#"{"id": 14, "op": "change.discard", "file": 1}"#,
        r#"{"id": 15, "op": "change.revert", "file": 1, "seq": 4}"#,
        r#"{"id": 16, "op": "change.list", "file": 1}"#,
        r#"{"id": 25, "op": "change.list", "file": 1, "before": 1001}"#,
        r#"{"id": 17, "op": "changes.export", "file": 1}"#,
        r#"{"id": 18, "op": "bulk.preview", "view": 3, "action": {"op": "delete"}}"#,
        r#"{"id": 26, "op": "container.find", "file": 1, "container": [], "record": "120",
            "path": ["items"]}"#,
        r#"{"id": 29, "op": "container.named", "file": 1, "name": "orders"}"#,
        r#"{"id": 19, "op": "save", "file": 1}"#,
        r#"{"id": 24, "op": "save", "file": 1, "force": true}"#,
        r#"{"id": 20, "op": "save.as", "file": 1, "path": "/data/b.jsonl"}"#,
        r#"{"id": 21, "op": "save.as", "file": 1, "path": "/data/b.jsonl", "overwrite": true}"#,
        r#"{"id": 22, "op": "export", "view": 3, "format": "jsonl"}"#,
        r#"{"id": 28, "op": "export", "view": 3, "more": [5, 4], "format": "jsonl"}"#,
        r#"{"id": 23, "op": "export", "view": 3, "format": "json", "path": "/data/c.json",
            "overwrite": true}"#,
    ];
}

pub mod sessions {
    pub const LEAVE: &str = r#"{"id": 2, "op": "session.open", "session": null}"#;
    pub const FORCED: &str =
        r#"{"id": 4, "op": "session.open", "session": "a-12345678", "force": true}"#;
    pub const SAVE_OF_ONE: &str = r#"{"id": 14, "op": "session.save", "session": "a-12345678",
        "view": {"active": null, "places": []}}"#;
    pub const MEND_TWO: &str = r#"{"id": 11, "op": "session.mend",
        "files": ["/data/a.jsonl", "/data/b.json"], "how": "open"}"#;
    pub const MEND_MOVED: &str = r#"{"id": 12, "op": "session.mend", "files": ["/data/a.jsonl"],
        "how": "move", "path": "/archive/a.jsonl"}"#;
    pub const REQUESTS: &[&str] = &[
        r#"{"id": 1, "op": "session.list"}"#,
        LEAVE,
        r#"{"id": 3, "op": "session.open", "session": "a-12345678"}"#,
        FORCED,
        r#"{"id": 5, "op": "session.create", "name": "API errors", "files": "current"}"#,
        r#"{"id": 6, "op": "session.create", "name": "a", "files": "none", "force": true}"#,
        r#"{"id": 7, "op": "session.rename", "session": "a-12345678", "name": "b"}"#,
        r#"{"id": 8, "op": "session.duplicate", "session": "a-12345678", "name": "b"}"#,
        r#"{"id": 9, "op": "session.delete", "session": "a-12345678"}"#,
        r#"{"id": 10, "op": "session.save", "view": {"active": "/data/a.jsonl", "places": [
            {"file": "/data/a.jsonl", "container": ["8421376", "items"], "filter": "price > 1",
             "anchor": {"id": "8421400", "line": 3, "px": 7.5}, "fraction": 0.25}]}}"#,
        r#"{"id": 15, "op": "session.save", "view": {"active": "/data/a.jsonl",
            "places": [{"file": "/data/a.jsonl", "container": ["0"], "search": "é", "fraction": 0.0}],
            "chosen": ["/data/a.jsonl", "/data/b.json"], "wanted": {"search": "x"}}}"#,
        SAVE_OF_ONE,
        MEND_TWO,
        MEND_MOVED,
        r#"{"id": 13, "op": "session.mend", "files": [], "how": "remove"}"#,
    ];
}

pub mod indexes {
    pub const REQUESTS: &[&str] = &[
        r#"{"id": 1, "op": "index.list", "file": 1, "container": []}"#,
        r#"{"id": 2, "op": "index.create", "file": 1, "container": ["0", "orders"],
            "fields": ["level", "items[].price"]}"#,
        r#"{"id": 3, "op": "index.rebuild", "file": 1}"#,
        r#"{"id": 10, "op": "index.rebuild", "file": 1, "drop": 4}"#,
        r#"{"id": 4, "op": "index.stop", "file": 1, "container": []}"#,
        r#"{"id": 5, "op": "index.delete", "file": 1, "container": [], "fields": ["level"]}"#,
        r#"{"id": 6, "op": "storage.get"}"#,
        r#"{"id": 7, "op": "storage.clear", "what": "cache"}"#,
        r#"{"id": 8, "op": "storage.clear", "what": "copies"}"#,
        r#"{"id": 9, "op": "storage.clear", "what": "unused"}"#,
    ];
}

pub mod queries {
    pub const EXPORT_ALL: &str = r#"{"id": 9, "op": "export", "view": 3, "format": "csv",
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
}

pub mod stages {
    pub const GET: &str =
        r#"{"id": 1, "op": "stages.get", "file": 1, "container": ["0", "items"]}"#;
    pub const ADD: &str = r#"{"id": 2, "op": "stages.change", "file": 1, "container": [],
        "change": {"kind": "add", "text": "a"}}"#;
    pub const ADD_REST: &str = r#"{"id": 3, "op": "stages.change", "file": 1, "container": [],
        "change": {"kind": "add", "parent": 4, "text": "a", "rest": true}}"#;
    pub const EDIT: &str = r#"{"id": 4, "op": "stages.change", "file": 1, "container": [],
        "change": {"kind": "edit", "stage": 4, "text": "b"}}"#;
    pub const RENAME: &str = r#"{"id": 5, "op": "stages.change", "file": 1, "container": [],
        "change": {"kind": "rename", "stage": 4, "name": "errors"}}"#;
    pub const UNNAME: &str = r#"{"id": 6, "op": "stages.change", "file": 1, "container": [],
        "change": {"kind": "rename", "stage": 4}}"#;
    pub const DELETE: &str = r#"{"id": 7, "op": "stages.change", "file": 1, "container": [],
        "change": {"kind": "delete", "stage": 4}}"#;
    pub const TEXT: &str = r#"{"id": 8, "op": "stages.text",
        "within": [{"text": "a"}, {"text": "b", "rest": true}]}"#;
    pub const CHAIN: &str = r#"{"id": 9, "op": "view.open", "file": 1, "container": [],
        "spec": {"mode": "filter", "text": "", "within": [{"text": "a"}, {"text": "b", "rest": true}]}}"#;
    pub const SEARCH: &str = r#"{"id": 10, "op": "view.open", "file": 1, "container": [],
        "spec": {"mode": "filter", "text": "a", "within": [{"text": " a ", "search": true}]}}"#;
    pub const REQUESTS: &[&str] = &[
        GET, ADD, ADD_REST, EDIT, RENAME, UNNAME, DELETE, TEXT, CHAIN, SEARCH,
    ];
}
