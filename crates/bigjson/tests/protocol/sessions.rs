//! `session.*`, and what `hello` says of the open session.

use bigjson::protocol::{
    ClientRequest, ErrorCode, FileOpen, Held, Hello, MendHow, MissingFile, MissingWhy, OpenSession,
    SessionCreate, SessionDelete, SessionDuplicate, SessionId, SessionList, SessionMend,
    SessionOpen, SessionPlace, SessionRename, SessionSave, SessionState, SessionView,
};
use serde_json::{Value, json};

use crate::{answer, refusal, request, round_trip};

const LEAVE: &str = r#"{"id": 2, "op": "session.open", "session": null}"#;
const FORCED: &str = r#"{"id": 4, "op": "session.open", "session": "a-12345678", "force": true}"#;
const SAVE_OF_ONE: &str = r#"{"id": 14, "op": "session.save", "session": "a-12345678",
    "view": {"active": null, "places": []}}"#;
const MEND_TWO: &str = r#"{"id": 11, "op": "session.mend",
    "files": ["/data/a.jsonl", "/data/b.json"], "how": "open"}"#;
const MEND_MOVED: &str = r#"{"id": 12, "op": "session.mend", "files": ["/data/a.jsonl"],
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
    SAVE_OF_ONE,
    MEND_TWO,
    MEND_MOVED,
    r#"{"id": 13, "op": "session.mend", "files": [], "how": "remove"}"#,
];

/// `OpenSession` with neither view nor missing files.
const SESSION: &str = r#"{"id": "a-12345678", "name": "a",
    "view": {"active": null, "places": []}, "missing": []}"#;

#[test]
fn sessions_are_answered() {
    let list = answer::<SessionList>(
        r#"{"re": 1, "folder": "/data/sessions", "sessions": [
            {"id": "api-errors-3f9a61c2", "name": "API errors", "state": "open", "files": 4,
             "first": ["a.jsonl", "b.jsonl", "c.json"], "bytes": 5000, "usedAt": 1766448000123},
            {"id": "b-00000001", "name": "b", "state": "free", "files": 0, "first": [],
             "bytes": 0, "usedAt": -1},
            {"id": "c-00000002", "name": "c", "state": "elsewhere", "files": 1,
             "first": ["a.jsonl"], "bytes": 9, "usedAt": 0},
            {"id": "00000003", "name": "00000003", "state": "damaged", "files": 0, "first": [],
             "bytes": 9, "usedAt": 0}]}"#,
    );
    let states: Vec<_> = list.sessions.iter().map(|session| session.state).collect();
    assert_eq!(
        states,
        [
            SessionState::Open,
            SessionState::Free,
            SessionState::Elsewhere,
            SessionState::Damaged,
        ]
    );
    let opened = format!(r#"{{"re": 2, "session": {SESSION}}}"#);
    assert!(answer::<SessionOpen>(&opened).session.is_some());
    assert!(answer::<SessionCreate>(&opened).session.is_some());
    let left = answer::<SessionOpen>(r#"{"re": 2, "session": null}"#);
    assert_eq!(left.session, None);
    answer::<SessionRename>(r#"{"re": 7}"#);
    // An answer has no other `id`.
    let copy = answer::<SessionDuplicate>(r#"{"re": 8, "id": "a-87654321"}"#);
    assert_eq!(copy.id, SessionId("a-87654321".to_owned()));
    answer::<SessionDelete>(r#"{"re": 9}"#);
    answer::<SessionSave>(r#"{"re": 10}"#);
    answer::<SessionMend>(r#"{"re": 11}"#);
}

#[test]
fn mending_names_files_and_says_how() {
    let mend = |text| {
        let ClientRequest::SessionMend(mend) = request(text) else {
            panic!("not a session.mend: {text}");
        };
        mend
    };
    assert_eq!(
        mend(MEND_TWO),
        SessionMend {
            files: vec!["/data/a.jsonl".to_owned(), "/data/b.json".to_owned()],
            how: MendHow::Open,
            path: None,
        }
    );
    assert_eq!(
        mend(MEND_MOVED),
        SessionMend {
            files: vec!["/data/a.jsonl".to_owned()],
            how: MendHow::Move,
            path: Some("/archive/a.jsonl".to_owned()),
        }
    );
}

/// A tab can have missed that another session is open.
#[test]
fn a_view_names_its_session() {
    let named = |text| {
        let ClientRequest::SessionSave(save) = request(text) else {
            panic!("not a session.save: {text}");
        };
        save.session
    };
    assert_eq!(named(SAVE_OF_ONE), Some(SessionId("a-12345678".to_owned())));
    let without = r#"{"id": 10, "op": "session.save", "view": {"active": null, "places": []}}"#;
    assert_eq!(named(without), None);
    let save = |session| {
        let view = SessionView::default();
        serde_json::to_value(SessionSave { session, view }).expect("it can be written")
    };
    let view = json!({"active": null, "places": []});
    assert_eq!(save(None), json!({"view": view}));
    let id = SessionId("b-00000001".to_owned());
    assert_eq!(
        save(Some(id)),
        json!({"session": "b-00000001", "view": view})
    );
}

#[test]
fn a_session_is_left_with_null() {
    let ClientRequest::SessionOpen(open) = request(LEAVE) else {
        panic!("not a session.open");
    };
    assert_eq!(open.id, None);
    let error = refusal(r#"{"id": 2, "op": "session.open"}"#);
    assert!(error.contains("`session`"), "{error}");
}

/// The name of the session has a field of its own beside the number of the
/// request, in each request that names one.
#[test]
fn a_session_is_not_the_number_of_the_request() {
    let id = SessionId("a-12345678".to_owned());
    for op in ["open", "rename", "duplicate", "delete"] {
        let text = json!({"id": 7, "op": format!("session.{op}"), "session": id, "name": "b"});
        let message: bigjson::protocol::RequestMessage =
            serde_json::from_value(text).expect("a request");
        assert_eq!(message.id, 7);
        let named = match message.request {
            ClientRequest::SessionOpen(open) => open.id,
            ClientRequest::SessionRename(rename) => Some(rename.id),
            ClientRequest::SessionDuplicate(duplicate) => Some(duplicate.id),
            ClientRequest::SessionDelete(delete) => Some(delete.id),
            other => panic!("another request: {other:?}"),
        };
        assert_eq!(named.as_ref(), Some(&id), "{op}");
    }
}

#[test]
fn force_is_left_out_when_it_is_off() {
    let open = |force| {
        let open = SessionOpen { id: None, force };
        serde_json::to_value(open).expect("it can be written")
    };
    assert_eq!(open(false), json!({"session": null}));
    assert_eq!(open(true), json!({"session": null, "force": true}));
    let ClientRequest::SessionOpen(forced) = request(FORCED) else {
        panic!("not a session.open");
    };
    assert!(forced.force);
}

#[test]
fn a_missing_file_says_why() {
    let why = |why: &str| {
        let text =
            json!({"path": "/data/a.jsonl", "name": "a.jsonl", "why": why, "message": "No."});
        round_trip::<MissingFile>(&text.to_string()).why
    };
    assert_eq!(why("not_found"), MissingWhy::Failed(ErrorCode::NotFound));
    assert_eq!(why("held"), MissingWhy::Held(Held::Held));
    // The other way round, from the types.
    let text = |why| serde_json::to_value::<MissingWhy>(why).expect("it can be written");
    assert_eq!(text(MissingWhy::Failed(ErrorCode::NotFound)), "not_found");
    assert_eq!(text(MissingWhy::Held(Held::Held)), "held");
    // `held` would be read as a code if there were one of that name.
    assert!(serde_json::from_str::<ErrorCode>(r#""held""#).is_err());
}

#[test]
fn a_place_leaves_out_what_it_has_not() {
    let place: SessionPlace =
        round_trip(r#"{"file": "/data/a.jsonl", "container": [], "fraction": 0.5}"#);
    assert_eq!((place.filter, place.anchor), (None, None));
}

#[test]
fn hello_has_the_session() {
    let hello = |session: Option<&str>| {
        let mut text = json!({
            "re": 1, "version": "0.1.0", "run": "b7c1", "readOnly": false, "roots": [],
            "limits": {"windowRecords": 1, "openWhole": 2, "copy": 3, "rawEdit": 4,
                       "duplicate": 5, "keepIds": 6, "hash": 7, "message": 8},
            "files": [],
        });
        if let Some(session) = session {
            text["session"] = serde_json::from_str::<Value>(session).expect("it is JSON");
        }
        answer::<Hello>(&text.to_string()).session
    };
    assert_eq!(hello(None), None);
    let session = hello(Some(SESSION)).expect("a session");
    assert_eq!(session.folder, None);
    let session = hello(Some(
        r#"{"id": "a-12345678", "name": "a", "folder": "/work/sessions",
            "view": {"active": "/data/a.jsonl", "places": []},
            "missing": [{"path": "/data/b.json", "name": "b.json", "why": "outside_root",
                         "message": "It lies outside."}]}"#,
    ));
    let session = session.expect("a session");
    assert_eq!(session.folder.as_deref(), Some("/work/sessions"));
    assert_eq!(session.view.active.as_deref(), Some("/data/a.jsonl"));
    assert_eq!(session.missing.len(), 1);
}

/// The places in these can differ, and the page says so.
#[test]
fn a_session_names_the_files_that_changed() {
    let changed = |more: &str| {
        let text = format!(
            r#"{{"id": "a-12345678", "name": "a", "view": {{"active": null, "places": []}},
                "missing": []{more}}}"#
        );
        round_trip::<OpenSession>(&text).changed
    };
    assert_eq!(changed(""), [""; 0]);
    let named = changed(r#", "changed": ["/data/a.jsonl", "/data/b.json"]"#);
    assert_eq!(named, ["/data/a.jsonl", "/data/b.json"]);
}

#[test]
fn a_file_tells_what_its_indexes_take() {
    let indexes = |more: &str| {
        let text = format!(
            r#"{{"re": 15, "file": {{"id": 1, "path": "/data/a.jsonl", "name": "a.jsonl",
                "kind": "jsonl", "size": 52, "pending": 0, "records": 4{more}}}}}"#
        );
        answer::<FileOpen>(&text).file.indexes
    };
    assert_eq!(indexes(r#", "indexes": 1200"#), Some(1200));
    assert_eq!(indexes(""), None);
}
