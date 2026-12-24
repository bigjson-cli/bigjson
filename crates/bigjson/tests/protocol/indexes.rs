//! `index.*` and `storage.*`.

use bigjson::protocol::{
    ContainerIndexes, FieldIndexInfo, IndexCreate, IndexDelete, IndexInfo, IndexList, IndexRebuild,
    IndexRefused, IndexState, IndexStop, StorageClear, StorageGet,
};
use serde_json::{Value, json};

use crate::{answer, round_trip};

pub const REQUESTS: &[&str] = &[
    r#"{"id": 1, "op": "index.list", "file": 1, "container": []}"#,
    r#"{"id": 2, "op": "index.create", "file": 1, "container": ["0", "orders"],
        "fields": ["level", "items[].price"]}"#,
    r#"{"id": 3, "op": "index.rebuild", "file": 1}"#,
    r#"{"id": 4, "op": "index.stop", "file": 1, "container": []}"#,
    r#"{"id": 5, "op": "index.delete", "file": 1, "container": [], "fields": ["level"]}"#,
    r#"{"id": 6, "op": "storage.get"}"#,
    r#"{"id": 7, "op": "storage.clear", "what": "cache"}"#,
    r#"{"id": 8, "op": "storage.clear", "what": "copies"}"#,
    r#"{"id": 9, "op": "storage.clear", "what": "unused"}"#,
];

#[test]
fn indexes_are_answered() {
    let list = answer::<IndexList>(
        r#"{"re": 1, "file": 1, "container": [],
            "records": {"state": "ready", "share": 1.0, "bytes": 900, "builtAt": 1766448000123},
            "fields": [
                {"path": "level", "state": "building", "share": 0.4, "bytes": 5, "builtAt": null},
                {"path": "ts", "state": "stopped", "share": 0.2, "bytes": 5, "builtAt": null},
                {"path": "msg", "state": "failed", "share": 0.1, "bytes": 0, "builtAt": null,
                 "message": "The disk is full."}]}"#,
    );
    let states: Vec<_> = list.fields.iter().map(|field| field.index.state).collect();
    assert_eq!(
        states,
        [
            IndexState::Building,
            IndexState::Stopped,
            IndexState::Failed
        ]
    );
    assert_eq!(list.records.state, IndexState::Ready);
    answer::<IndexCreate>(r#"{"re": 2}"#);
    answer::<IndexRebuild>(r#"{"re": 3}"#);
    answer::<IndexStop>(r#"{"re": 4}"#);
    answer::<IndexDelete>(r#"{"re": 5}"#);
}

#[test]
fn storage_is_answered() {
    let storage = answer::<StorageGet>(
        r#"{"re": 6, "folder": "/data/sessions", "cache": 1, "copies": 2,
            "sessions": [{"id": "a-12345678", "name": "a", "state": "free", "usedAt": 3,
                          "recordIndexes": 4, "fieldIndexes": 5, "copies": 6}],
            "fieldIndexes": 5, "fieldIndexesMax": 50000000000, "unused": 7}"#,
    );
    assert_eq!(storage.sessions[0].record_indexes, 4);
    assert_eq!(storage.unused, 7);
    assert_eq!(answer::<StorageClear>(r#"{"re": 7, "freed": 9}"#).freed, 9);
}

#[test]
fn a_field_index_is_flat() {
    let index = FieldIndexInfo {
        path: "user.id".to_owned(),
        index: IndexInfo {
            state: IndexState::Ready,
            share: 1.0,
            bytes: 900,
            built_at: Some(1_766_448_000_123),
            message: None,
        },
    };
    let text = json!({"path": "user.id", "state": "ready", "share": 1.0, "bytes": 900,
                      "builtAt": 1_766_448_000_123_i64});
    assert_eq!(
        serde_json::to_value(&index).expect("it can be written"),
        text
    );
    assert_eq!(round_trip::<FieldIndexInfo>(&text.to_string()), index);
}

#[test]
fn why_no_field_can_be_indexed() {
    let refused = |why: Value| {
        let mut text = json!({
            "file": 1, "container": [], "fields": [],
            "records": {"state": "ready", "share": 1.0, "bytes": 0, "builtAt": null},
        });
        if !why.is_null() {
            text["refused"] = why;
        }
        round_trip::<ContainerIndexes>(&text.to_string()).refused
    };
    assert_eq!(refused(json!("session")), Some(IndexRefused::Session));
    assert_eq!(refused(json!("small")), Some(IndexRefused::Small));
    assert_eq!(refused(json!("inside")), Some(IndexRefused::Inside));
    assert_eq!(refused(Value::Null), None);
}
