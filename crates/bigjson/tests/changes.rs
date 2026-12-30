//! The requests about pending changes (design spec, sections 10 and 12).

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use bigjson::server::testing::{Gate, Hooks, load};
use bigjson_core::limits::{
    CHANGE_LIST_MAX, CHANGE_TEXT_MAX_BYTES, CHANGE_TEXT_MAX_CHARS, CURRENT_SPLICES_MAX,
    DUPLICATE_MAX_BYTES, TOUCHED_IDS_MAX,
};
use bigjson_text::{Text, editing, files};
use serde_json::{Value, json};
use support::server::{OpenAtEnd, Place, Server, numbered_lines, wait_until};
use support::tab::{Tab, window};

/// Bytes that may wait for a tab before its next request is worked on.
const ROOM_BYTES: usize = 8 * 1024 * 1024;

/// A page with a file and a view on all of it. The numbers of its records are known.
struct Page {
    tab: Tab,
    file: Value,
}

impl Page {
    fn new(server: &Server, name: &str, content: impl AsRef<[u8]>) -> Self {
        let path = server.write(name, content);
        let mut tab = server.tab();
        let file = tab.open(&path);
        tab.indexed(&file);
        tab.view(&file);
        tab.settle();
        tab.waiting.clear();
        Self { tab, file }
    }

    fn of_file(&self) -> Value {
        json!({ "file": self.file["id"] })
    }

    fn add(&mut self, change: Value) -> Value {
        let fields = json!({ "file": self.file["id"], "change": change });
        self.tab.ask("change.add", fields)
    }

    /// The error of a change.
    fn refused(&mut self, change: Value) -> Value {
        let fields = json!({ "file": self.file["id"], "change": change });
        self.failure("change.add", fields)
    }

    fn failure(&mut self, op: &str, fields: Value) -> Value {
        let id = self.tab.send(op, fields);
        let error = self.tab.answer(id);
        assert_eq!(error["ev"], "error", "{op} did not fail: {error}");
        error
    }

    /// `change.undo` and the others that name only the file.
    fn step(&mut self, op: &str) {
        let fields = self.of_file();
        let answer = self.tab.ask(op, fields);
        assert_eq!(answer.as_object().map(serde_json::Map::len), Some(1));
    }

    fn list(&mut self) -> Value {
        let fields = self.of_file();
        self.tab.ask("change.list", fields)
    }

    fn updated(&mut self) -> Value {
        self.tab.event("changes.updated")
    }

    /// Waits for whatever the server is just telling all tabs: a step does that in one go, and
    /// this answer cannot come between.
    fn settle(&mut self) {
        self.tab.ask("hello", json!({}));
    }

    /// Opens a view on a list and waits for its index.
    fn view_in(&mut self, tab: Option<&mut Tab>, container: Value) {
        let tab = tab.unwrap_or(&mut self.tab);
        let view = tab.view_in(&self.file, container.clone());
        if view["end"].is_null() {
            tab.next_that("the end of an index", |message| {
                message["ev"] == "index.progress"
                    && message["container"] == container
                    && message["done"] == true
            });
        }
    }

    /// What the server has said until now and nobody has asked for. It is empty then.
    fn events(&mut self) -> Vec<Value> {
        self.settle();
        self.forget_profiles();
        self.tab.waiting.drain(..).collect()
    }

    /// The first profile comes when it likes, and says nothing of changes.
    fn forget_profiles(&mut self) {
        let is_other = |message: &Value| message["ev"] != "profile.ready";
        self.tab.waiting.retain(is_other);
    }
}

fn set(id: &str, path: Value, text: &str) -> Value {
    json!({ "kind": "set", "container": [], "id": id, "path": path, "text": text })
}

fn insert(after: Option<&str>, text: &str) -> Value {
    json!({ "kind": "insert", "container": [], "after": after, "text": text })
}

fn delete(id: &str) -> Value {
    json!({ "kind": "delete", "container": [], "id": id })
}

fn text_of(text: &Text) -> &str {
    text.as_str()
}

#[test]
fn each_kind_goes_round() {
    // A change, the id of the record that it makes, the records that it touches, and what the
    // list says of it, but for its number. At last the changes before it whose value or record
    // it takes away.
    type Case = (Value, Option<&'static str>, Value, Value, Vec<usize>);
    let lines: Vec<Case> = vec![
        (
            set("8", json!(["n"]), "5"),
            None,
            json!(["8"]),
            json!({ "kind": "set", "container": [], "id": "8", "number": 2, "path": ["n"],
                "before": "2", "after": "5" }),
            vec![],
        ),
        (
            json!({ "kind": "rename", "container": [], "id": "8", "path": ["n"], "to": "\"m" }),
            None,
            json!(["8"]),
            json!({ "kind": "rename", "container": [], "id": "8", "number": 2, "path": ["n"],
                "before": "n", "after": "\"m" }),
            vec![],
        ),
        (
            json!({ "kind": "replace", "container": [], "id": "0", "text": "[1, 2]" }),
            None,
            json!(["0"]),
            json!({ "kind": "replace", "container": [], "id": "0", "number": 1,
                "before": "{\"n\":1}", "after": "[1,2]" }),
            vec![],
        ),
        (
            insert(Some("0"), "7"),
            Some("0+1"),
            json!(["0+1"]),
            json!({ "kind": "insert", "container": [], "id": "0+1", "number": 1, "after": "7" }),
            vec![],
        ),
        (
            insert(None, "8"),
            Some("start+2"),
            json!(["start+2"]),
            json!({ "kind": "insert", "container": [], "id": "start+2", "number": null,
                "after": "8" }),
            vec![],
        ),
        (
            json!({ "kind": "duplicate", "container": [], "id": "8" }),
            Some("8+3"),
            json!(["8+3"]),
            json!({ "kind": "duplicate", "container": [], "id": "8+3", "number": 2,
                "after": "{\"\\\"m\":5}" }),
            vec![],
        ),
        // An empty way is the whole record.
        (
            set("8+3", json!([]), "true"),
            None,
            json!(["8+3"]),
            json!({ "kind": "replace", "container": [], "id": "8+3", "number": 2,
                "before": "{\"\\\"m\":5}", "after": "true" }),
            vec![],
        ),
        (
            delete("8"),
            None,
            json!(["8"]),
            json!({ "kind": "delete", "container": [], "id": "8", "number": 2 }),
            vec![1, 2],
        ),
    ];
    let document: Vec<Case> = vec![
        (
            set("1", json!(["n"]), "5"),
            None,
            json!(["1"]),
            json!({ "kind": "set", "container": [], "id": "1", "number": 1, "path": ["n"],
                "before": "1", "after": "5" }),
            vec![],
        ),
        (
            insert(Some("9"), "7"),
            Some("9+1"),
            json!(["9+1"]),
            json!({ "kind": "insert", "container": [], "id": "9+1", "number": 2, "after": "7" }),
            vec![],
        ),
        (
            delete("9"),
            None,
            json!(["9"]),
            json!({ "kind": "delete", "container": [], "id": "9", "number": 2 }),
            vec![],
        ),
    ];
    let object: Vec<Case> = vec![
        (
            json!({ "kind": "rename", "container": [], "id": "1", "path": [], "to": "c" }),
            None,
            json!(["1"]),
            json!({ "kind": "rename", "container": [], "id": "1", "number": 1, "path": [],
                "before": "a", "after": "c" }),
            vec![],
        ),
        (
            json!({ "kind": "set", "container": ["7", "b"], "id": "17", "path": ["x"],
                "text": "0" }),
            None,
            json!(["7"]),
            json!({ "kind": "set", "container": ["7", "b"], "id": "17", "number": 1,
                "path": ["x"], "before": "1", "after": "0" }),
            vec![],
        ),
        (
            json!({ "kind": "replace", "container": ["7"], "id": "12", "text": "1" }),
            None,
            json!(["7"]),
            json!({ "kind": "replace", "container": ["7"], "id": "12", "number": 1,
                "before": "[{\"x\":0}]", "after": "1" }),
            vec![2],
        ),
        (
            delete("7"),
            None,
            json!(["7"]),
            json!({ "kind": "delete", "container": [], "id": "7", "number": 2 }),
            vec![2, 3],
        ),
    ];
    let files = [
        ("a.jsonl", "{\"n\":1}\n{\"n\":2}\n", lines),
        ("a.json", "[{\"n\":1},{\"n\":2}]", document),
        // The offsets: 1 `"a"`, 7 `"o"`, 12 `"b"`, 17 `{"x"`.
        ("b.json", "{\"a\":1,\"o\":{\"b\":[{\"x\":1}]}}", object),
    ];
    let server = Server::new();
    for (name, content, cases) in files {
        let mut page = Page::new(&server, name, content);
        let mut entries: Vec<Value> = Vec::new();
        for (seq, (change, id, touched, entry, resting)) in (1..).zip(cases) {
            let answer = page.add(change.clone());
            assert_eq!(answer["seq"], seq, "{change}");
            assert_eq!(answer.get("id").and_then(Value::as_str), id, "{change}");
            let expected = json!({
                "ev": "changes.updated", "file": page.file["id"], "count": seq, "rev": seq,
                "touched": touched, "undoable": true, "redoable": false,
            });
            assert_eq!(page.updated(), expected, "{change}");
            if seq == 1 {
                let files = page.tab.event("files.updated");
                let files = files["files"].as_array().expect("a list");
                let shown = files.iter().find(|file| file["id"] == page.file["id"]);
                assert_eq!(shown.expect("it is open")["pending"], 1);
            }
            assert_eq!(page.events(), [Value::Null; 0], "{change}");
            for at in resting {
                entries[at - 1]["rests"] = true.into();
            }
            let mut entry = entry;
            entry["seq"] = seq.into();
            entries.push(entry);
            let mut list = page.list();
            list.as_object_mut().expect("an object").remove("re");
            let expected = json!({
                "changes": entries, "rev": seq, "undoable": true, "redoable": false,
            });
            assert_eq!(list, expected, "{change}");
        }
    }
}

#[test]
fn every_refusal_has_its_code() {
    let server = Server::new();
    // Of a file with a broken line, of an object, and of one single value.
    let lines = "{\"n\":1,\"m\":[1]}\n{\"n\":\n[1]\n";
    let mut page = Page::new(&server, "a.jsonl", lines);
    page.add(delete("22"));
    let large = format!("\"{}\"", "x".repeat(CHANGE_TEXT_MAX_BYTES as usize - 2));
    let too_large = format!("{large} ");
    let one_more = CHANGE_TEXT_MAX_BYTES + 1;
    let not_json = editing::not_json(&bigjson_text::json::INCOMPLETE);
    let bad_id = |place: &str| files::bad_id(place).as_str().to_owned();
    let cases = [
        (
            set("0", json!(["n"]), "["),
            "change_refused",
            text_of(&not_json).to_owned(),
        ),
        (
            json!({ "kind": "rename", "container": [], "id": "0", "path": ["n"], "to": "m" }),
            "exists",
            text_of(&editing::NAME_TAKEN).to_owned(),
        ),
        (
            set("22", json!([0]), "2"),
            "change_refused",
            text_of(&editing::IS_DELETED).to_owned(),
        ),
        (
            set("16", json!(["n"]), "2"),
            "change_refused",
            text_of(&editing::IS_BROKEN).to_owned(),
        ),
        // A single change adds no key, unlike a bulk change.
        (set("0", json!(["x"]), "2"), "bad_id", bad_id("x")),
        (delete("3"), "bad_id", bad_id("3")),
        (delete("0+7"), "bad_id", bad_id("0+7")),
        (delete("x"), "bad_id", bad_id("x")),
        (insert(Some("-1"), "1"), "bad_id", bad_id("-1")),
        (
            json!({ "kind": "delete", "container": ["0", "n"], "id": "5" }),
            "container_gone",
            text_of(&files::LIST_GONE).to_owned(),
        ),
        (
            json!({ "kind": "delete", "container": ["0+1"], "id": "5" }),
            "container_gone",
            text_of(&files::LIST_GONE).to_owned(),
        ),
        // The list is in a record that is marked deleted.
        (
            json!({ "kind": "delete", "container": ["22"], "id": "23" }),
            "change_refused",
            text_of(&editing::IS_DELETED).to_owned(),
        ),
        (
            set("0", json!(["n"]), &too_large),
            "too_large",
            files::too_large(one_more, CHANGE_TEXT_MAX_BYTES)
                .as_str()
                .to_owned(),
        ),
    ];
    page.events();
    for (change, code, sentence) in cases {
        let error = page.refused(change.clone());
        let said = (error["code"].as_str(), error["message"].as_str());
        assert_eq!(said, (Some(code), Some(&*sentence)));
        assert_eq!(page.events(), [Value::Null; 0]);
        let list = page.list();
        let seen = (&list["rev"], list["changes"].as_array().map(Vec::len));
        assert_eq!(seen, (&json!(1), Some(1)));
    }
    let revert = json!({ "file": page.file["id"], "seq": 7 });
    let error = page.failure("change.revert", revert);
    let sentence = text_of(&editing::NO_SUCH_CHANGE);
    assert_eq!(
        (&error["code"], &error["message"]),
        (&json!("change_refused"), &json!(sentence))
    );
    // The largest text is taken.
    assert_eq!(page.add(set("0", json!(["n"]), &large))["seq"], 2);

    let mut object = Page::new(&server, "a.json", "{\"a\":1}");
    let error = object.refused(insert(Some("1"), "1"));
    let said = (error["code"].as_str(), error["message"].as_str());
    assert_eq!(
        said,
        (Some("change_refused"), Some(text_of(&editing::IS_OBJECT)))
    );
    let mut single = Page::new(&server, "b.json", "7");
    let error = single.refused(json!({ "kind": "duplicate", "container": [], "id": "0" }));
    let said = (error["code"].as_str(), error["message"].as_str());
    assert_eq!(
        said,
        (
            Some("change_refused"),
            Some(text_of(&editing::IS_ONE_VALUE))
        )
    );

    let closed = json!({ "file": 99, "change": delete("0") });
    for (op, fields) in [
        ("change.add", closed),
        ("change.undo", json!({ "file": 99 })),
        ("change.redo", json!({ "file": 99 })),
        ("change.discard", json!({ "file": 99 })),
        ("change.revert", json!({ "file": 99, "seq": 1 })),
        ("change.list", json!({ "file": 99 })),
        (
            "container.find",
            json!({ "file": 99, "container": [], "record": "0", "path": [] }),
        ),
    ] {
        assert_eq!(page.tab.refused(op, fields), "not_open", "{op}");
    }
}

/// These limits are numbers of bytes, and the number of places is none.
#[test]
fn too_many_places_are_no_bytes() {
    let server = Server::new();
    let line = |count: usize| format!("{{{}\"b\":1}}\n", "\"a\":1,".repeat(count));
    let content = line(CURRENT_SPLICES_MAX + 1);
    let mut page = Page::new(&server, "a.jsonl", content);
    let rename = json!({ "kind": "rename", "container": [], "id": "0", "path": ["a"], "to": "c" });
    let error = page.refused(rename);
    let sentence = editing::too_many_places(CURRENT_SPLICES_MAX as u64);
    assert_eq!(
        (&error["code"], error["message"].as_str()),
        (&json!("too_large"), Some(text_of(&sentence)))
    );
    assert_eq!(
        text_of(&sentence),
        "This changes too many places at once. The limit is 1,000,000."
    );

    let large = format!("\"{}\"", "x".repeat(DUPLICATE_MAX_BYTES as usize - 1));
    let mut page = Page::new(&server, "b.jsonl", large);
    let error = page.refused(json!({ "kind": "duplicate", "container": [], "id": "0" }));
    let sentence = files::too_large(DUPLICATE_MAX_BYTES + 1, DUPLICATE_MAX_BYTES);
    assert_eq!(
        (&error["code"], error["message"].as_str()),
        (&json!("too_large"), Some(text_of(&sentence)))
    );
}

#[test]
fn the_answer_comes_before_the_events() {
    let server = Server::new();
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    let mut other = server.tab();
    let change = json!({ "file": page.file["id"], "change": delete("0") });
    for (op, fields, events) in [
        (
            "change.add",
            change,
            &["\"changes.updated\"", "\"files.updated\""][..],
        ),
        (
            "change.add",
            json!({ "file": page.file["id"], "change": delete("2") }),
            &["\"changes.updated\""],
        ),
        (
            "change.discard",
            page.of_file(),
            &["\"changes.updated\"", "\"files.updated\""],
        ),
        (
            "change.undo",
            page.of_file(),
            &["\"changes.updated\"", "\"files.updated\""],
        ),
    ] {
        let id = page.tab.send(op, fields);
        page.tab
            .next_that("the event", |message| message["ev"] == "changes.updated");
        page.forget_profiles();
        let names = page.tab.names();
        assert_eq!(names, [format!("answer {id}")], "{op}: before the event");
        page.tab.answer(id);
        page.settle();
        page.forget_profiles();
        assert_eq!(page.tab.names(), events[1..], "{op}: after it");
        page.tab.waiting.clear();
        // The others hear of it, too.
        assert_eq!(other.event("changes.updated")["file"], page.file["id"]);
    }
}

#[test]
fn undo_redo_revert_discard() {
    let server = Server::new();
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n3\n");
    // Nothing is there.
    for op in ["change.undo", "change.redo", "change.discard"] {
        page.step(op);
        assert_eq!(page.events(), [Value::Null; 0], "{op}");
    }
    for id in ["0", "2", "4"] {
        page.add(delete(id));
    }
    page.events();
    let mut rev = 3;
    let mut then = |page: &mut Page, op: &str, seq: Option<u64>, seqs: &[u64], flags, touched| {
        match seq {
            Some(seq) => {
                let fields = json!({ "file": page.file["id"], "seq": seq });
                page.tab.ask(op, fields);
            }
            None => page.step(op),
        }
        rev += 1;
        let (undoable, redoable): (bool, bool) = flags;
        let touched: &[&str] = touched;
        let expected = json!({
            "ev": "changes.updated", "file": page.file["id"], "count": seqs.len(), "rev": rev,
            "touched": touched, "undoable": undoable, "redoable": redoable,
        });
        assert_eq!(page.updated(), expected, "{op}");
        let list = page.list();
        let entries = list["changes"].as_array().expect("a list");
        let listed: Vec<_> = entries.iter().map(|entry| entry["seq"].clone()).collect();
        assert_eq!(listed, seqs, "{op}");
        let numbers = (&list["rev"], &list["undoable"], &list["redoable"]);
        let expected = (&json!(rev), &json!(undoable), &json!(redoable));
        assert_eq!(numbers, expected, "{op}");
        page.events();
    };
    let page = &mut page;
    then(page, "change.undo", None, &[1, 2], (true, true), &["4"]);
    then(page, "change.undo", None, &[1], (true, true), &["2"]);
    then(page, "change.redo", None, &[1, 2], (true, true), &["2"]);
    then(page, "change.revert", Some(1), &[2], (true, false), &["0"]);
    then(page, "change.discard", None, &[], (true, false), &["2"]);
    then(page, "change.undo", None, &[2], (true, true), &["2"]);
    then(page, "change.undo", None, &[1, 2], (true, true), &["0"]);
    then(page, "change.undo", None, &[1], (true, true), &["2"]);
    then(page, "change.undo", None, &[], (false, true), &["0"]);
    page.step("change.undo");
    page.step("change.discard");
    assert_eq!(page.events(), [Value::Null; 0]);
}

/// What a page takes back over several files is only its own.
#[test]
fn one_change_is_taken_back() {
    let server = Server::new();
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n3\n");
    let undo = |page: &Page, seq: &Value| json!({ "file": page.file["id"], "seq": seq });
    let bulk = |page: &mut Page| {
        let view = page.tab.filter(&page.file, ". > 1");
        page.tab.counted(&view);
        let change = json!({ "kind": "bulk", "view": view["id"], "action": { "op": "delete" } });
        page.add(change)["seq"].clone()
    };
    let seq = bulk(&mut page);
    page.tab.ask("change.undo", undo(&page, &seq));
    assert_eq!(page.list()["changes"], json!([]));

    let refused = |page: &mut Page, seq: &Value| {
        page.events();
        let state = |page: &mut Page| {
            let mut list = page.list();
            list["re"].take();
            list
        };
        let before = state(page);
        let fields = undo(page, seq);
        assert_eq!(page.tab.refused("change.undo", fields), "change_refused");
        assert_eq!(state(page), before);
        // A count of the view can still come.
        let is_told = |event: &Value| event["ev"] == "changes.updated";
        assert!(!page.events().iter().any(is_told), "nothing has changed");
    };
    // It is undone already.
    refused(&mut page, &seq);
    // Another tab has made a step since.
    let seq = bulk(&mut page);
    let mut other = server.tab();
    other.view(&page.file);
    let theirs = json!({ "file": page.file["id"], "change": delete("0") });
    let theirs = other.ask("change.add", theirs)["seq"].clone();
    refused(&mut page, &seq);
    page.tab.ask("change.undo", undo(&page, &theirs));
    // A change of the state before: the numbers go on, so none is used twice.
    let mut fields = page.of_file();
    fields["drop"] = page.list()["rev"].clone();
    page.tab.ask("file.reload", fields);
    page.tab.view(&page.file);
    refused(&mut page, &seq);
    let new = page.add(delete("0"))["seq"].clone();
    refused(&mut page, &seq);
    refused(&mut page, &json!(0));
    page.tab.ask("change.undo", undo(&page, &new));
    assert_eq!(page.list()["changes"], json!([]));
}

#[test]
fn only_spacing_changes_nothing() {
    let server = Server::new();
    let mut page = Page::new(&server, "a.jsonl", "{\"n\":[1,2]}\n");
    let answer = page.add(set("0", json!(["n"]), "[1,  2]"));
    assert_eq!((&answer["seq"], answer.get("id")), (&json!(0), None));
    let answer = page.add(set("0", json!([]), "{\"n\": [1, 2]}"));
    assert_eq!(answer["seq"], 0);
    assert_eq!(page.events(), [Value::Null; 0]);
    let list = page.list();
    assert_eq!((&list["rev"], &list["changes"]), (&json!(0), &json!([])));
    // The number was not used up.
    assert_eq!(page.add(set("0", json!(["n"]), "3"))["seq"], 1);
}

#[test]
fn the_list_is_cut_and_goes_on() {
    let server = Server::new();
    let mut page = Page::new(&server, "a.jsonl", "{\"n\":0}\n");
    let most = CHANGE_LIST_MAX as u64;
    let seqs = |list: &Value| -> Vec<u64> {
        let entries = list["changes"].as_array().expect("a list");
        let seqs = entries.iter().map(|entry| entry["seq"].as_u64());
        seqs.map(|seq| seq.expect("a number")).collect()
    };
    for n in 1..=most {
        page.add(set("0", json!(["n"]), &n.to_string()));
    }
    let list = page.list();
    assert_eq!(seqs(&list), (1..=most).collect::<Vec<_>>());
    assert_eq!(list.get("older"), None);
    page.add(set("0", json!(["n"]), "0"));
    let list = page.list();
    assert_eq!(seqs(&list), (2..=most + 1).collect::<Vec<_>>());
    assert_eq!(list["older"], 1);
    for (before, expected) in [
        (2, vec![1]),
        (1, vec![]),
        (0, vec![]),
        (4, vec![1, 2, 3]),
        (u64::from(u32::MAX), (2..=most + 1).collect()),
    ] {
        let fields = json!({ "file": page.file["id"], "before": before });
        let list = page.tab.ask("change.list", fields);
        assert_eq!(seqs(&list), expected, "before {before}");
        let older = (expected.first() == Some(&2)).then_some(json!(1));
        assert_eq!(list.get("older"), older.as_ref(), "before {before}");
    }
}

#[test]
fn an_answer_fits_a_message() {
    let hooks = Hooks {
        pending_max: Some(u64::MAX),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let mut page = Page::new(&server, "a.jsonl", "{\"n\":0}\n");
    let size = CHANGE_TEXT_MAX_BYTES as usize - 2;
    // One text in many copies would say nothing of the limit, and 1,000 of them take a
    // gigabyte. So few are large, and all are above the limit.
    for n in 0..CHANGE_LIST_MAX {
        let count = if n % 100 == 0 { size } else { 2_000 };
        let text = format!("\"{}\"", if n % 2 == 0 { "a" } else { "b" }.repeat(count));
        page.add(set("0", json!(["n"]), &text));
    }
    let id = page.tab.send("change.list", page.of_file());
    let list = page.tab.answer(id);
    assert!(
        list.to_string().len() < 2 << 20,
        "{}",
        list.to_string().len()
    );
    let entries = list["changes"].as_array().expect("a list");
    assert_eq!(entries.len(), CHANGE_LIST_MAX);
    for entry in &entries[1..] {
        for side in ["before", "after"] {
            let text = entry[side].as_str().expect("a text");
            assert_eq!(text.chars().count(), CHANGE_TEXT_MAX_CHARS + 1);
            assert!(text.ends_with('…'));
        }
    }
}

/// A way is not cut, or it would lead to another value.
#[test]
fn long_ways_fit_a_message() {
    let server = Server::new();
    let name = "k".repeat(6 << 20);
    let mut page = Page::new(&server, "a.jsonl", format!("{{\"{name}\":0}}\n"));
    for n in 1..=9 {
        page.add(set("0", json!([name]), &n.to_string()));
    }
    let list = page.list();
    let entries = list["changes"].as_array().expect("a list");
    assert!((1..9).contains(&entries.len()), "{}", entries.len());
    assert_eq!(entries.last().expect("one")["after"], "9");
    assert_eq!(entries[0]["path"][0].as_str(), Some(&*name));
    assert_eq!(list["older"], 9 - entries.len());
    let before = entries[0]["seq"].clone();
    let fields = json!({ "file": page.file["id"], "before": before });
    let rest = page.tab.ask("change.list", fields);
    let rest = rest["changes"].as_array().expect("a list");
    assert_eq!(rest.len() + entries.len(), 9);
}

/// Another tab reads the file again, and the records of the old state are not those of the new
/// one.
#[test]
fn a_change_needs_a_view_of_this_state() {
    let gate = Gate::new();
    gate.open();
    let held = gate.clone();
    let hooks = Hooks {
        before_request: Some(Arc::new(move |op| {
            if op == "view.open" {
                held.wait(&bigjson_core::cancel::Cancel::new());
            }
        })),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate.clone());
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    let mut other = server.tab();
    let id = page.file["id"].clone();
    page.add(delete("0"));
    page.events();
    let drop = json!({ "file": id, "drop": 1 });
    other.ask("file.reload", drop);
    // It is made here, and another one has its number.
    other.view(&page.file);
    let change = json!({ "file": id, "change": delete("2") });
    let seq = other.ask("change.add", change.clone())["seq"].clone();

    let revert = json!({ "file": id, "seq": seq });
    let find = json!({ "file": id, "container": [], "record": "0", "path": [] });
    let nowhere = json!({ "kind": "delete", "container": ["99"], "id": "0" });
    let nowhere = json!({ "file": id, "change": nowhere });
    let find_nowhere = json!({ "file": id, "container": ["99"], "record": "0", "path": [] });
    let requests = [
        ("change.add", change.clone()),
        ("change.revert", revert.clone()),
        ("container.find", find),
        // Before anybody looks whether the list is there.
        ("change.add", nowhere),
        ("container.find", find_nowhere),
    ];
    let sentence = text_of(&files::LIST_NOT_OPEN);
    let refuse = |page: &mut Page| {
        for (op, fields) in &requests {
            let error = page.failure(op, fields.clone());
            let said = (error["code"].as_str(), error["message"].as_str());
            assert_eq!(said, (Some("not_open"), Some(sentence)), "{op}");
        }
        assert_eq!(page.list()["changes"][0]["id"], "2");
    };
    refuse(&mut page);

    // The view is being opened: what the page sends now is about what it had before.
    gate.close();
    let fields = json!({ "file": id, "container": [], "spec": null });
    let view = page.tab.send("view.open", fields);
    wait_until("the view", || gate.waiting() == 1);
    refuse(&mut page);
    gate.open();
    page.tab.answer(view);
    page.events();
    page.add(delete("0"));
    page.tab.ask("change.revert", revert);
    assert_eq!(page.list()["changes"][0]["id"], "0");

    // A view on another file is none of this one.
    let path = server.write("b.jsonl", "1\n2\n");
    let file = page.tab.open(&path);
    let change = json!({ "file": file["id"], "change": delete("0") });
    assert_eq!(page.tab.refused("change.add", change.clone()), "not_open");
    // That of another tab neither.
    other.view(&file);
    assert_eq!(page.tab.refused("change.add", change), "not_open");
}

/// The page sends a change, and the view that it opens is there first: both requests were on
/// their way when the file was read again. The page had not seen a record of the view.
#[test]
fn a_change_from_before_the_answer_is_refused() {
    for is_view_first in [false, true] {
        let gates = ["view.open", "change.add"].map(|op| (op, Gate::new()));
        let held = gates.clone();
        let hooks = Hooks {
            before_request: Some(Arc::new(move |op| {
                if let Some((_, gate)) = held.iter().find(|(name, _)| *name == op) {
                    gate.wait(&bigjson_core::cancel::Cancel::new());
                }
            })),
            ..Hooks::default()
        };
        let server = Place::new().start_with(&[], hooks);
        let _opened = gates.clone().map(|(_, gate)| OpenAtEnd(gate));
        let path = server.write("a.jsonl", "1\n2\n");
        let mut tab = server.tab();
        let file = tab.open(&path);
        let view = json!({ "file": file["id"], "container": [], "spec": null });
        let change = json!({ "file": file["id"], "change": delete("0") });
        let (view, early) = if is_view_first {
            let view = tab.send("view.open", view);
            (view, tab.send("change.add", change.clone()))
        } else {
            let early = tab.send("change.add", change.clone());
            (tab.send("view.open", view), early)
        };
        let [(_, view_gate), (_, change_gate)] = &gates;
        // One that comes later than the answer cannot be told from one that rests on it.
        wait_until("both requests", || {
            view_gate.waiting() + change_gate.waiting() == 2
        });
        view_gate.open();
        assert_eq!(tab.answer(view).get("code"), None);
        change_gate.open();
        assert_eq!(tab.answer(early)["code"], "not_open", "{is_view_first}");
        assert_eq!(tab.ask("change.add", change)["seq"], 1);
    }
}

/// The page closes a view as soon as it has the next one, and sends what was typed just before.
/// What counts is what the page had seen when it sent the request.
#[test]
fn a_change_outlives_the_view_that_it_was_made_in() {
    let gate = Gate::new();
    let held = gate.clone();
    let hooks = Hooks {
        before_request: Some(Arc::new(move |op| {
            if op == "change.revert" || op == "container.find" || op == "change.add" {
                held.wait(&bigjson_core::cancel::Cancel::new());
            }
        })),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate.clone());
    let path = server.write("a.jsonl", "1\n2\n");
    let mut tab = server.tab();
    let file = tab.open(&path);
    let id = file["id"].clone();
    let add = json!({ "file": id, "change": delete("0") });
    let revert = json!({ "file": id, "seq": 1 });
    let find = json!({ "file": id, "container": [], "record": "2", "path": [] });
    for (op, fields, code) in [
        ("change.add", add.clone(), None),
        ("change.revert", revert, None),
        // It is asked, and b2 has not written the answer yet.
        ("container.find", find, Some("container_gone")),
    ] {
        gate.close();
        let view = tab.view(&file);
        let sent = tab.send(op, fields);
        wait_until(op, || gate.waiting() == 1);
        tab.ask("view.close", json!({ "view": view["id"] }));
        gate.open();
        let answer = tab.answer(sent);
        assert_eq!(
            answer.get("code").and_then(Value::as_str),
            code,
            "{op}: {answer}"
        );
    }
    // One that comes behind the end of the last view has none.
    assert_eq!(tab.refused("change.add", add), "not_open");
}

/// The same without a gate, as the page does it: whatever overtakes what, no edit is lost.
#[test]
fn no_edit_is_lost_when_its_view_closes() {
    let server = Server::new();
    let filter = |file: &Value| {
        json!({ "file": file["id"], "container": [],
            "spec": { "mode": "filter", "text": "n >= 0" } })
    };
    let is_made = |tab: &mut Tab, sent: Vec<u64>, what: &str| {
        for id in sent {
            let answer = tab.answer(id);
            assert_eq!(answer.get("code"), None, "{what}: {answer}");
        }
    };
    let mut tab = server.tab();
    let small = tab.open(&server.write("a.jsonl", numbered_lines(9)));
    let edit = |file: &Value, id: &str, value: u64| {
        let change = set(id, json!(["n"]), &value.to_string());
        json!({ "file": file["id"], "change": change })
    };
    for round in 0..60 {
        let view = tab.view(&small);
        let sent = tab.send("change.add", edit(&small, "0", 100 + round));
        tab.send("view.close", json!({ "view": view["id"] }));
        is_made(&mut tab, vec![sent], "closed at once");
    }
    let large = format!("{{\"n\":1,\"x\":\"{}\"}}\n", "x".repeat(8 << 20));
    let large = tab.open(&server.write("b.jsonl", large));
    for (file, edits, rounds) in [(&small, 5, 40), (&large, 1, 10)] {
        let mut view = tab.view(file);
        for round in 0..rounds {
            let sent = (0..edits)
                .map(|n| tab.send("change.add", edit(file, &(8 * n).to_string(), 1000 + round)))
                .collect();
            let next = tab.ask("view.open", filter(file))["view"].take();
            tab.send("view.close", json!({ "view": view["id"] }));
            view = next;
            is_made(&mut tab, sent, "closed behind the next one");
        }
    }
}

/// One change is a change of each list around it.
#[test]
fn other_lists_hear_of_a_change() {
    let server = Server::new();
    let content = "[1]\n{\"a\":[1,[2,3]],\"b\":[4]}\n";
    let mut page = Page::new(&server, "a.jsonl", content);
    let mut other = server.tab();
    // Where they start: `[1,` 9, `[2,3]` 12, `2` 13, `[4]` 24.
    page.view_in(Some(&mut other), json!(["4", "a"]));
    page.view_in(Some(&mut other), json!(["4", "b"]));
    page.events();
    let change = json!({ "kind": "delete", "container": ["4", "a", 1], "id": "13" });
    page.add(change);
    let touched = |event: &Value| {
        let mut ids = event["touched"].as_array().expect("a list").clone();
        ids.sort_by_key(Value::to_string);
        ids
    };
    for event in [page.updated(), other.event("changes.updated")] {
        assert_eq!(touched(&event), ["12", "4"]);
    }
    // All of a list has gone.
    page.add(set("4", json!(["a"]), "1"));
    assert_eq!(page.updated()["touched"], Value::Null);
}

/// The index of a list has not come to a record that has changed, so nobody can name it.
#[test]
fn of_a_list_that_is_being_indexed_any_record_is_touched() {
    let gate = Gate::new();
    gate.open();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate.clone());
    let mut page = Page::new(&server, "a.jsonl", "[1]\n{\"a\":[1,2]}\n");
    gate.close();
    let list = json!(["4", "a"]);
    let view = page.tab.view_in(&page.file, list.clone());
    assert_eq!(view["end"], Value::Null);
    page.add(set("4", json!(["a", 1]), "3"));
    assert_eq!(page.updated()["touched"], Value::Null);
    gate.open();
    page.tab.next_that("the end of the index", |message| {
        message["ev"] == "index.progress" && message["container"] == list && message["done"] == true
    });
    page.add(set("4", json!(["a", 1]), "4"));
    assert_eq!(page.updated()["touched"], json!(["4", "12"]));
}

/// Of lines every record is found, however far the index is.
#[test]
fn lines_are_named_without_their_index() {
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate);
    let path = server.write("a.jsonl", "1\n2\n");
    let mut tab = server.tab();
    let file = tab.open(&path);
    tab.view(&file);
    let change = json!({ "file": file["id"], "change": delete("2") });
    assert_eq!(tab.ask("change.add", change)["seq"], 1);
    assert_eq!(tab.event("changes.updated")["touched"], json!(["2"]));
    let list = tab.ask("change.list", json!({ "file": file["id"] }));
    assert_eq!(list["changes"][0]["number"], Value::Null);
}

/// More lists than are looked through: any record may be another one.
#[test]
fn with_many_lists_any_record_is_touched() {
    let server = Server::new();
    let content: String = (0..17).map(|n| format!("[{}]\n", n % 10)).collect();
    let mut page = Page::new(&server, "a.jsonl", content);
    // With that of the file these are 16.
    for n in 0..15 {
        page.view_in(None, json!([(4 * n).to_string()]));
    }
    page.add(delete("0"));
    assert_eq!(page.updated()["touched"], Value::Null, "its list is gone");
    page.add(delete("64"));
    assert_eq!(page.updated()["touched"], json!(["64"]));
    page.view_in(None, json!(["60"]));
    page.step("change.undo");
    assert_eq!(page.updated()["touched"], Value::Null);
}

/// After a save or a reload the page can name a record at once.
#[test]
fn a_record_ahead_of_the_index_is_waited_for() {
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate.clone());
    let path = server.write("a.json", "[1,2,3]");
    let mut tab = server.tab();
    let file = tab.open(&path);
    tab.view(&file);
    let add = |id: &str| json!({ "file": file["id"], "change": delete(id) });
    let waits = tab.send("change.add", add("5"));
    let stopped = tab.send("change.add", add("3"));
    tab.settle();
    assert!(tab.waiting.iter().all(|message| message["re"] != waits));
    // Nobody waits any more, and the index need not go on for that.
    tab.ask("cancel", json!({ "target": waits }));
    assert_eq!(tab.answer(waits)["code"], "cancelled");
    let goes_on = tab.send("change.add", add("5"));
    gate.open();
    for (id, seq) in [(stopped, 1), (goes_on, 2)] {
        assert_eq!(tab.answer(id)["seq"], seq);
    }
    assert_eq!(tab.refused("change.add", add("4")), "bad_id");
}

/// A new record at the start takes over what stands between the first two, and the way out of a
/// list begins at a record of it.
#[test]
fn the_first_record_of_a_list_is_waited_for() {
    let gate = Gate::new();
    let waits = Arc::new(AtomicUsize::new(0));
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        index_waits: Some(Arc::clone(&waits)),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate.clone());
    let path = server.write("a.json", "[[7], 2, 3]");
    let mut tab = server.tab();
    let file = tab.open(&path);
    tab.view(&file);
    let way = json!({ "file": file["id"], "container": [], "record": "1", "path": [] });
    // Each is waiting before the index goes on. One that does not wait never comes to that.
    let found = tab.send("container.find", way);
    wait_until("the way", || waits.load(Ordering::Relaxed) == 1);
    let change = json!({ "file": file["id"], "change": insert(None, "1") });
    let added = tab.send("change.add", change);
    wait_until("the new record", || waits.load(Ordering::Relaxed) == 2);
    gate.open();
    assert_eq!(tab.answer(found)["container"], json!(["1"]));
    assert_eq!(tab.answer(added)["seq"], 1);
    tab.ask("save", json!({ "file": file["id"] }));
    assert_eq!(
        std::fs::read_to_string(&path).expect("it is there"),
        "[1, [7], 2, 3]"
    );
}

#[test]
fn a_value_that_is_not_in_the_file_has_no_way() {
    let server = Server::new();
    let mut page = Page::new(&server, "a.jsonl", "{\"a\":{\"b\":[1]}}\n");
    page.add(set("0", json!(["a"]), "{\"b\":[2]}"));
    let find = |page: &mut Page, record: &str, path: Value| {
        let fields =
            json!({ "file": page.file["id"], "container": [], "record": record, "path": path });
        page.failure("container.find", fields)["code"].clone()
    };
    assert_eq!(find(&mut page, "0", json!(["a", "b"])), "container_gone");
    assert_eq!(find(&mut page, "x", json!([])), "bad_id");
}

#[test]
fn find_gives_the_path_in_the_file() {
    let server = Server::new();
    let mut page = Page::new(&server, "a.jsonl", "1\n{\"lines\":[0,[7]]}\n");
    page.add(insert(None, "0"));
    let rename =
        json!({ "kind": "rename", "container": [], "id": "2", "path": ["lines"], "to": "items" });
    page.add(rename);
    page.add(
        json!({ "kind": "insert", "container": ["2", "lines"], "after": null, "text": "[5]" }),
    );
    let find = |path: Value| json!({ "file": page.file["id"], "container": [], "record": "2", "path": path });
    for (path, found) in [
        (json!([]), json!(["2"])),
        (json!(["items"]), json!(["2", "lines"])),
        (json!(["items", 2]), json!(["2", "lines", 1])),
    ] {
        let answer = page.tab.ask("container.find", find(path));
        assert_eq!(answer["container"], found);
    }
    // The new one.
    let new = page
        .tab
        .refused("container.find", find(json!(["items", 0])));
    assert_eq!(new, "container_gone");
}

/// The clicked one of doubled names, by which of them it is; a member on the screen by its id.
#[test]
fn one_member_is_renamed() {
    let server = Server::new();
    let mut page = Page::new(&server, "a.jsonl", "{\"a\":1,\"a\":2,\"a\":3}\n");
    let rename = |nth: Value| {
        let mut change = json!({ "kind": "rename", "container": [], "id": "0", "path": ["a"],
            "to": "b" });
        if !nth.is_null() {
            change["nth"] = nth;
        }
        change
    };
    for nth in [0, 4] {
        assert_eq!(page.refused(rename(json!(nth)))["code"], "bad_id");
    }
    assert_eq!(page.refused(rename(json!(-1)))["code"], "bad_request");
    // A copy says how the record looks.
    let text = |page: &mut Page| {
        page.add(json!({ "kind": "duplicate", "container": [], "id": "0" }));
        let list = page.list();
        page.step("change.undo");
        let last = list["changes"].as_array().and_then(|all| all.last());
        last.expect("the copy")["after"].clone()
    };
    page.add(rename(json!(2)));
    assert_eq!(text(&mut page), "{\"a\":1,\"b\":2,\"a\":3}");
    page.step("change.undo");
    page.add(rename(Value::Null));
    assert_eq!(text(&mut page), "{\"b\":1,\"b\":2,\"b\":3}");

    let mut page = Page::new(&server, "a.json", "{\"a\":1,\"a\":2}");
    let rename = |id: &str, to: &str| json!({ "kind": "rename", "container": [], "id": id, "path": [], "to": to });
    page.add(rename("7", "b"));
    assert_eq!(page.refused(rename("1", "b"))["code"], "exists");
    page.add(rename("1", "c"));
    assert_eq!(page.list()["changes"][1]["before"], "a");
}

/// The page sends the number of the state in which it has seen the record. A step does not
/// matter; a state from before the file was read again does, also with a view of the new one.
#[test]
fn a_request_tells_what_the_page_has_seen() {
    let server = Server::new();
    let mut page = Page::new(&server, "a.jsonl", "[1]\n[2]\n");
    let id = page.file["id"].clone();
    let seen = page.list()["rev"].clone();
    let with = |rev: &Value, mut fields: Value| {
        fields["file"] = id.clone();
        if !rev.is_null() {
            fields["rev"] = rev.clone();
        }
        fields
    };
    let change = || json!({ "change": delete("0") });
    let find = || json!({ "container": [], "record": "4", "path": [] });
    let mut other = server.tab();
    other.view(&page.file);
    let theirs = with(&Value::Null, json!({ "change": insert(None, "7") }));
    let seq = other.ask("change.add", theirs)["seq"].clone();
    page.tab.ask("change.add", with(&seen, change()));
    page.tab.ask("container.find", with(&seen, find()));
    page.tab
        .ask("change.revert", with(&seen, json!({ "seq": seq })));

    let list = page.list();
    let (old, before) = (list["rev"].clone(), list["changes"][0]["seq"].clone());
    other.ask("file.reload", with(&Value::Null, json!({ "drop": old })));
    page.tab.view(&page.file);
    let now = page.list()["rev"].clone();
    assert!(now.as_u64() > old.as_u64());
    for rev in [&seen, &old] {
        for (op, fields) in [
            ("change.add", change()),
            ("container.find", find()),
            ("change.revert", json!({ "seq": before })),
            // Before anybody looks whether the list is there.
            (
                "container.find",
                json!({ "container": ["99"], "record": "0", "path": [] }),
            ),
        ] {
            let refused = page.tab.refused(op, with(rev, fields));
            assert_eq!(refused, "not_open", "{op} of {rev}");
        }
    }
    assert_eq!(page.list()["changes"], json!([]));
    // A page that does not say it is taken as before, and one that does can go on.
    page.tab.ask("container.find", with(&Value::Null, find()));
    page.tab.ask("container.find", with(&now, find()));
    page.tab.ask("change.add", with(&Value::Null, change()));
    page.tab.ask("change.undo", page.of_file());
    let seq = page.tab.ask("change.add", with(&now, change()))["seq"].clone();
    page.tab
        .ask("change.revert", with(&now, json!({ "seq": seq })));
}

/// Two tabs and lines of equal length: when one has the file read again, each id leads to
/// another record. What the other tab asks for reaches the record that it has seen, or none.
#[test]
fn nothing_reaches_another_record_over_a_reload() {
    const HISTORIES: u64 = 1_000;
    const LINE: u64 = 21;
    let server = Server::new();
    let line = |n: u64| format!("{{\"k\":{n},\"l\":[0]}}\n");
    let content = |first: u64| (0..4).map(|n| line(first + n)).collect::<String>();
    assert_eq!(line(100_000).len() as u64, LINE);
    let mut first = 100_000;
    let mut page = Page::new(&server, "a.jsonl", content(first));
    let id = page.file["id"].clone();
    let mut other = server.tab();
    other.view(&page.file);
    let (mut done, mut refused, mut reloads) = (0_u64, 0_u64, 0_u64);
    for seed in 1..=HISTORIES {
        let mut chance = Chance(0x9e37_79b9 * seed);
        // What this tab has seen: which record had an id, and which change was about it.
        let mut records: Vec<(String, u64, Value)> = Vec::new();
        let mut entries: Vec<(Value, u64, Value)> = Vec::new();
        for _ in 0..12 {
            match chance.below(10) {
                0 | 1 => {
                    let view = page.tab.view(&page.file);
                    let answer = page.tab.window(&view, json!({ "fraction": 0 }), 1, 100);
                    for record in answer["records"].as_array().expect("a list") {
                        let text = record["text"].as_str().expect("a text");
                        let text: Value = serde_json::from_str(text).expect("JSON");
                        let own = record["id"].as_str().expect("an id").to_owned();
                        let name = text["k"].as_u64().expect("its number");
                        records.push((own, name, answer["rev"].clone()));
                    }
                }
                2 => {
                    let list = page.list();
                    for entry in list["changes"].as_array().expect("a list") {
                        let at: u64 = entry["id"]
                            .as_str()
                            .and_then(|id| id.parse().ok())
                            .expect("a record of the file");
                        let name = first + at / LINE;
                        entries.push((entry["seq"].clone(), name, list["rev"].clone()));
                    }
                }
                3 | 4 => {
                    first = 100_000 + chance.below(1_000);
                    std::fs::write(server.path("a.jsonl"), content(first)).expect("written");
                    let rev = other.ask("change.list", page.of_file())["rev"].clone();
                    other.ask("file.reload", json!({ "file": id, "drop": rev }));
                    other.view(&page.file);
                    reloads += 1;
                }
                5 => {
                    let at = (LINE * chance.below(4)).to_string();
                    let change = set(&at, json!(["l"]), &chance.below(99).to_string());
                    other.ask("change.add", json!({ "file": id, "change": change }));
                }
                6 | 7 if !records.is_empty() => {
                    let at = chance.below(records.len() as u64) as usize;
                    let (own, name, rev) = records[at].clone();
                    let change = set(&own, json!(["l"]), &(100 + chance.below(99)).to_string());
                    let fields = json!({ "file": id, "change": change, "rev": rev });
                    let sent = page.tab.send("change.add", fields);
                    let answer = page.tab.answer(sent);
                    if answer.get("code").is_none() {
                        let there = first + own.parse::<u64>().expect("an offset") / LINE;
                        assert_eq!(there, name, "seed {seed}: an edit");
                        done += 1;
                    } else {
                        assert_eq!(answer["code"], "not_open", "seed {seed}");
                        refused += 1;
                    }
                }
                8 if !entries.is_empty() => {
                    let at = chance.below(entries.len() as u64) as usize;
                    let (seq, name, rev) = entries.swap_remove(at);
                    let before = page.list();
                    let fields = json!({ "file": id, "seq": seq, "rev": rev });
                    let sent = page.tab.send("change.revert", fields);
                    let answer = page.tab.answer(sent);
                    if answer.get("code").is_none() {
                        let all = before["changes"].as_array().expect("a list");
                        let own = all.iter().find(|entry| entry["seq"] == seq);
                        let own = own.expect("it was there")["id"].as_str();
                        let at: u64 = own.expect("an id").parse().expect("an offset");
                        assert_eq!(first + at / LINE, name, "seed {seed}: a revert");
                        done += 1;
                    } else {
                        // It can have been taken back already.
                        let code = answer["code"].as_str().expect("a code");
                        assert!(["not_open", "change_refused"].contains(&code), "{code}");
                        refused += 1;
                    }
                }
                _ if !records.is_empty() => {
                    let at = chance.below(records.len() as u64) as usize;
                    let (own, name, rev) = records[at].clone();
                    let fields = json!({ "file": id, "container": [], "record": own,
                        "path": [], "rev": rev });
                    let sent = page.tab.send("container.find", fields);
                    let answer = page.tab.answer(sent);
                    if answer.get("code").is_none() {
                        assert_eq!(answer["container"], json!([own]));
                        let there = first + own.parse::<u64>().expect("an offset") / LINE;
                        assert_eq!(there, name, "seed {seed}: a zoom");
                        done += 1;
                    } else {
                        assert_eq!(answer["code"], "not_open", "seed {seed}");
                        refused += 1;
                    }
                }
                _ => {}
            }
        }
        page.tab.waiting.clear();
        other.waiting.clear();
    }
    println!("{done} done, {refused} refused, {reloads} times read again");
    assert!(done > HISTORIES && refused > HISTORIES / 2 && reloads > HISTORIES);
}

/// The bytes that the changes were made for are not there any more.
#[test]
fn a_file_that_was_changed_in_place_takes_no_change() {
    let prepared = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&prepared);
    let hooks = Hooks {
        prepare: Some(Arc::new(move |_| {
            count.fetch_add(1, Ordering::Relaxed);
        })),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    page.add(delete("0"));
    page.updated();
    std::fs::write(server.path("a.jsonl"), "3\n").expect("it is written");
    assert_eq!(page.tab.event("file.changed")["what"], "changed");
    for (op, fields) in [
        (
            "change.add",
            json!({ "file": page.file["id"], "change": delete("2") }),
        ),
        ("change.undo", page.of_file()),
        (
            "change.revert",
            json!({ "file": page.file["id"], "seq": 1 }),
        ),
        ("change.discard", page.of_file()),
    ] {
        assert_eq!(page.tab.refused(op, fields), "changed", "{op}");
    }
    assert_eq!(prepared.load(Ordering::Relaxed), 1);
    // They can still be read, for "Export pending changes".
    assert_eq!(page.list()["changes"][0]["id"], "0");
}

/// A page that was away tells by this whether the file was read again or saved meanwhile, and
/// with it whether a draft still belongs to its record: each step and each new state raises
/// `rev`, a step brings one change at most that nobody has seen before, and no number comes
/// again. So since a new state there are never more changes than `rev` has gone up.
#[test]
fn a_page_can_tell_a_new_state_by_its_numbers() {
    let server = Server::new();
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n3\n");
    let mut chance = Chance(7);
    let mut known = std::collections::BTreeSet::new();
    let (mut rev, mut first) = (0, 0);
    let (mut reloads, mut brought_back) = (0, 0);
    let mut listed = 0;
    for _ in 0..400 {
        let kind = chance.below(12);
        let mut fields = page.of_file();
        let op = match kind {
            0..=4 => {
                fields["change"] = insert(Some("0"), "7");
                "change.add"
            }
            5 | 6 => "change.undo",
            7 => "change.redo",
            8 => {
                fields["seq"] = known.last().copied().unwrap_or(0).into();
                "change.revert"
            }
            9 | 10 => "change.discard",
            _ => {
                fields["drop"] = rev.into();
                "file.reload"
            }
        };
        let id = page.tab.send(op, fields);
        let answer = page.tab.answer(id);
        let list = page.list();
        let seqs: Vec<u64> = list["changes"]
            .as_array()
            .expect("a list")
            .iter()
            .map(|entry| entry["seq"].as_u64().expect("a number"))
            .collect();
        let now = list["rev"].as_u64().expect("a number");
        let new: Vec<_> = seqs.iter().filter(|seq| !known.contains(*seq)).collect();
        if op == "file.reload" {
            assert!(now > rev && seqs.is_empty(), "{op}: {now} after {rev}");
            page.tab.view(&page.file);
            (first, reloads) = (now, reloads + 1);
        } else {
            let events = page.events();
            let is_step = events.iter().any(|event| event["ev"] == "changes.updated");
            assert_eq!(now, rev + u64::from(is_step), "{op}: {answer}");
            let most = usize::from(op == "change.add");
            assert_eq!(new.len(), most, "{op}: {list}");
            brought_back += usize::from(op == "change.undo" && seqs.len() > listed + 1);
        }
        assert!(seqs.len() as u64 <= now - first, "{list}, since {first}");
        known.extend(&seqs);
        (rev, listed) = (now, seqs.len());
    }
    assert!(reloads > 5 && brought_back > 5, "{reloads}, {brought_back}");
}

/// `change.revert` and `before` take the numbers that the page was given.
#[test]
fn the_numbers_of_a_new_state_lead_to_its_changes() {
    let server = Server::new();
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    page.add(delete("0"));
    let mut fields = page.of_file();
    fields["drop"] = 1.into();
    page.tab.ask("file.reload", fields);
    page.tab.view(&page.file);
    let numbers = ["0", "2"].map(|id| page.add(delete(id))["seq"].as_u64().expect("a number"));
    assert!(1 < numbers[0] && numbers[0] < numbers[1], "{numbers:?}");
    let fields = json!({ "file": page.file["id"], "before": numbers[1] });
    let list = page.tab.ask("change.list", fields);
    let entries = list["changes"].as_array().expect("a list");
    assert_eq!((entries.len(), &entries[0]["id"]), (1, &json!("0")));
    assert_eq!(list.get("older"), None);
    for old in [0, 1, numbers[0] - 1] {
        let fields = json!({ "file": page.file["id"], "seq": old });
        assert_eq!(page.tab.refused("change.revert", fields), "change_refused");
    }
    let fields = json!({ "file": page.file["id"], "seq": numbers[0] });
    page.tab.ask("change.revert", fields);
    assert_eq!(page.list()["changes"][0]["id"], "2");
}

// ------------------------------------------------------- order, limits, slow pages

/// Waits until a tab that reads nothing has so much in line that none of its events is sent.
fn wait_until_stuck(server: &Server) {
    wait_until("a tab that is stuck", || {
        let now = load(server.running());
        now.working == 0 && now.unsent_bytes >= ROOM_BYTES
    });
}

#[test]
fn a_tab_that_reads_nothing() {
    let server = Server::new();
    let line = format!("\"{}\"\n", "x".repeat(1_000_000));
    let large = server.write("large.jsonl", line.repeat(4));
    let most = TOUCHED_IDS_MAX as u64;
    for (name, count) in [("a", 250), ("b", most), ("c", most + 1)] {
        let mut slow = server.tab();
        let file = slow.open(&large);
        let view = slow.view(&file);
        let mut fields = window(&view, json!({ "fraction": 0 }), 1, 4);
        fields["whole"] = true.into();
        let sent: Vec<u64> = (0..40)
            .map(|_| slow.send("view.window", fields.clone()))
            .collect();
        wait_until_stuck(&server);

        let lines = numbered_lines(count);
        let starts: Vec<usize> = std::iter::once(0)
            .chain(lines.match_indices('\n').map(|(at, _)| at + 1))
            .take(count as usize)
            .collect();
        let mut page = Page::new(&server, &format!("{name}.jsonl"), &lines);
        for start in &starts {
            page.add(delete(&start.to_string()));
        }
        assert_eq!(page.updated()["touched"], json!(["0"]), "it reads each");

        for id in sent {
            assert_eq!(slow.answer(id)["end"], "end");
        }
        slow.settle();
        let is_about = |message: &&Value| {
            message["ev"] == "changes.updated" && message["file"] == page.file["id"]
        };
        let told: Vec<Value> = slow.waiting.iter().filter(is_about).cloned().collect();
        assert_eq!(told.len(), 1, "{name}");
        let numbers = (&told[0]["count"], &told[0]["rev"], &told[0]["undoable"]);
        assert_eq!(numbers, (&json!(count), &json!(count), &json!(true)));
        let touched = if count <= most {
            let ids: Vec<String> = starts.iter().map(usize::to_string).collect();
            json!(ids)
        } else {
            Value::Null
        };
        assert!(told[0]["touched"] == touched, "{name}: other ids");
        page.tab.ask(
            "file.close",
            json!({ "file": page.file["id"], "drop": count }),
        );
    }
}

/// A text that takes a megabyte.
fn megabyte(letter: char) -> String {
    let count = CHANGE_TEXT_MAX_BYTES as usize - 2;
    format!("\"{}\"", letter.to_string().repeat(count))
}

const MEASURES: &str = "BIGJSON_TEST_MEASURES";

/// In a process of its own: memory that is free again is not given back.
#[test]
fn changes_at_the_limit_of_memory() {
    if std::env::var(MEASURES).is_ok() {
        at_the_limit_of_memory();
        return;
    }
    let program = std::env::current_exe().expect("this program");
    let output = std::process::Command::new(program)
        .args(["changes_at_the_limit_of_memory", "--exact", "--nocapture"])
        .env(MEASURES, "1")
        .output()
        .expect("it runs");
    let said = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    println!("{said}");
    assert!(output.status.success(), "{said}{errors}");
}

/// Only Linux tells a process its memory without `unsafe` code.
fn resident_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?;
    let kilobytes: u64 = line.split_whitespace().next()?.parse().ok()?;
    Some(kilobytes * 1024)
}

fn at_the_limit_of_memory() {
    const LIMIT: u64 = 8 << 20;
    let hooks = Hooks {
        pending_max: Some(LIMIT),
        no_watcher: true,
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let lines = "{\"n\":0}\n".repeat(400);
    let [mut one, mut two] = ["a.jsonl", "b.jsonl"].map(|name| Page::new(&server, name, &lines));
    let big = |n: usize| set(&(8 * n).to_string(), json!(["n"]), &megabyte('x'));
    let no_room = |page: &mut Page, n: usize| {
        let error = page.refused(big(n));
        let said = (error["code"].as_str(), error["message"].as_str());
        let sentence = text_of(&editing::NO_ROOM);
        assert_eq!(said, (Some("change_refused"), Some(sentence)));
    };
    // What the server needs once for a change of this size is not counted.
    one.add(big(0));
    one.step("change.undo");
    let before = resident_bytes();
    // The two share the room.
    for n in 0..3 {
        one.add(big(n));
        two.add(big(n));
    }
    one.add(big(3));
    no_room(&mut two, 3);
    // It holds however often a page tries.
    for n in 4..54 {
        no_room(&mut one, n);
        no_room(&mut two, n);
    }
    if let Some((before, now)) = before.zip(resident_bytes()) {
        let more = now.saturating_sub(before);
        println!("{} MiB for {} MiB of changes", more >> 20, LIMIT >> 20);
        assert!(more < 8 * LIMIT, "{more} bytes more");
    }
    for (page, count) in [(&mut one, 4), (&mut two, 3)] {
        let list = page.list();
        assert_eq!(list["changes"].as_array().map(Vec::len), Some(count));
    }

    // What was undone can be done again, so it still takes its room.
    one.step("change.undo");
    no_room(&mut two, 3);
    // The next change of the same file ends that, and takes its place.
    one.add(big(3));
    // To put a change back keeps what was made of the text.
    one.step("change.undo");
    one.step("change.redo");
    // Without room everything can be given up all the same.
    one.step("change.discard");
    assert_eq!(one.list()["changes"], json!([]));
    one.step("change.undo");
    no_room(&mut two, 3);
    let rev = one.list()["rev"].clone();
    let close = json!({ "file": one.file["id"], "drop": rev });
    two.tab.ask("file.close", close);
    for n in 3..7 {
        two.add(big(n));
    }
    no_room(&mut two, 7);
}

/// Holds steps that are being prepared, as long as `is_held`.
fn held_steps() -> (Hooks, Arc<AtomicBool>, Gate) {
    let (is_held, gate) = (Arc::new(AtomicBool::new(false)), Gate::new());
    let (held, wait) = (Arc::clone(&is_held), gate.clone());
    let hooks = Hooks {
        prepare: Some(Arc::new(move |cancel| {
            if held.load(Ordering::SeqCst) {
                wait.wait(cancel);
            }
        })),
        ..Hooks::default()
    };
    (hooks, is_held, gate)
}

#[test]
fn a_step_ends_with_its_tab() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum End {
        Tab,
        Cancel,
        File,
    }
    for end in [End::Tab, End::Cancel, End::File] {
        let (hooks, is_held, gate) = held_steps();
        let server = Place::new().start_with(&[], hooks);
        let _opened = OpenAtEnd(gate.clone());
        let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
        page.add(delete("0"));
        page.events();
        let mut other = server.tab();
        other.view(&page.file);
        is_held.store(true, Ordering::SeqCst);
        let change = json!({ "file": page.file["id"], "change": delete("2") });
        let id = page.tab.send("change.add", change.clone());
        wait_until("the step", || gate.waiting() == 1);
        // The next ones do not wait.
        is_held.store(false, Ordering::SeqCst);
        let of_file = page.of_file();
        match end {
            End::Tab => drop(page),
            End::Cancel => {
                page.tab.ask("cancel", json!({ "target": id }));
                assert_eq!(page.tab.answer(id)["code"], "cancelled");
            }
            End::File => {
                let mut close = of_file.clone();
                close["drop"] = 1.into();
                other.ask("file.close", close);
                assert_eq!(page.tab.answer(id)["code"], "cancelled");
                assert_eq!(page.tab.refused("change.list", of_file), "not_open");
                continue;
            }
        }
        let list = other.ask("change.list", of_file);
        let seen = (&list["rev"], list["changes"].as_array().map(Vec::len));
        assert_eq!(seen, (&json!(1), Some(1)), "{end:?}");
        assert_eq!(other.ask("change.add", change)["seq"], 2, "{end:?}");
    }
}

/// Which changes rest is worked out from the file, and that can take seconds.
#[test]
fn a_long_look_at_the_list_holds_up_no_step() {
    let gate = Gate::new();
    let hooks = Hooks {
        rests_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate.clone());
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    page.add(delete("0"));
    page.events();
    let mut other = server.tab();
    other.view(&page.file);

    let list = page.tab.send("change.list", page.of_file());
    wait_until("the look", || gate.waiting() == 1);
    // Another tab goes on, and this one, too.
    let change = json!({ "file": page.file["id"], "change": delete("2") });
    assert_eq!(other.ask("change.add", change)["seq"], 2);
    page.tab.ask("change.undo", page.of_file());
    page.tab.ask("change.undo", page.of_file());
    // Only one thread looks at a file, however many ask.
    let second = other.send("change.list", page.of_file());
    let summary = other.ask(
        "view.open",
        json!({ "file": page.file["id"], "container": [], "spec": null }),
    );
    assert_eq!(summary.get("code"), None);
    assert_eq!(gate.waiting(), 1);
    gate.open();
    // It is the list of the moment in which it was read, with the number of that moment.
    let list = page.tab.answer(list);
    assert_eq!(
        (&list["rev"], &list["undoable"], &list["redoable"]),
        (&1.into(), &true.into(), &false.into())
    );
    assert_eq!(list["changes"].as_array().map(Vec::len), Some(1));
    let second = other.answer(second);
    assert_eq!(
        (&second["rev"], &second["changes"]),
        (&4.into(), &json!([]))
    );

    // It ends with its tab, and the next one comes to its turn.
    gate.close();
    page.tab.send("change.list", page.of_file());
    wait_until("the look of the tab", || gate.waiting() == 1);
    drop(page);
    wait_until("its end", || gate.waiting() == 0);
}

#[test]
fn a_long_step_holds_up_no_reader() {
    let (hooks, is_held, gate) = held_steps();
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate.clone());
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    let mut free = Page::new(&server, "b.jsonl", "1\n2\n");
    let view = free.tab.view(&page.file);
    is_held.store(true, Ordering::SeqCst);
    let change = json!({ "file": page.file["id"], "change": delete("2") });
    let step = page.tab.send("change.add", change);
    wait_until("the step", || gate.waiting() == 1);
    is_held.store(false, Ordering::SeqCst);
    // More that wait for this file than there are threads for records.
    let mut others: Vec<Tab> = (0..9).map(|_| server.tab()).collect();
    let lists: Vec<Vec<u64>> = others
        .iter_mut()
        .map(|tab| {
            (0..8)
                .map(|_| tab.send("change.list", page.of_file()))
                .collect()
        })
        .collect();
    for tab in &mut others {
        tab.settle();
        assert!(tab.waiting.iter().all(|message| message["re"].is_null()));
    }
    let shown = free.tab.window(&view, json!({ "fraction": 0 }), 1, 2);
    assert_eq!(shown["records"].as_array().map(Vec::len), Some(2));
    let get = json!({ "file": page.file["id"], "container": [], "record": "2" });
    assert_eq!(free.tab.ask("record.get", get)["bytes"], 1);
    // The step of another file, too.
    assert_eq!(free.add(delete("0"))["seq"], 1);
    server.greeted_tab();
    gate.open();
    assert_eq!(page.tab.answer(step)["seq"], 1);
    for (tab, lists) in others.iter_mut().zip(lists) {
        for id in lists {
            assert_eq!(tab.answer(id)["rev"], 1);
        }
    }
}

/// A tab whose steps wait for those of another one still reads records.
#[test]
fn steps_that_wait_leave_room_for_records() {
    let (hooks, is_held, gate) = held_steps();
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate.clone());
    let (mut holder, mut tab) = (server.tab(), server.tab());
    // As many as one tab has at work of each kind.
    let files: Vec<Value> = (0..8)
        .map(|n| {
            let file = holder.open(&server.write(&format!("{n}.jsonl"), "1\n2\n"));
            holder.view(&file);
            tab.view(&file);
            file
        })
        .collect();
    for (op, of) in [
        ("change.add", json!({ "change": delete("0") })),
        ("change.undo", json!({})),
        ("change.revert", json!({ "seq": 99 })),
        ("change.list", json!({})),
    ] {
        let fields = |file: &Value| {
            let mut fields = of.clone();
            fields["file"] = file["id"].clone();
            fields
        };
        gate.close();
        is_held.store(true, Ordering::SeqCst);
        let undo = |file: &Value| json!({ "file": file["id"] });
        let holding: Vec<u64> = files
            .iter()
            .map(|file| holder.send("change.redo", undo(file)))
            .collect();
        wait_until("the steps", || gate.waiting() == 8);
        is_held.store(false, Ordering::SeqCst);
        let waiting: Vec<u64> = files
            .iter()
            .map(|file| tab.send(op, fields(file)))
            .collect();
        wait_until("the requests", || load(server.running()).working == 16);
        let get = json!({ "file": files[0]["id"], "container": [], "record": "2" });
        assert_eq!(tab.ask("record.get", get)["bytes"], 1, "{op}");
        gate.open();
        for id in holding {
            holder.answer(id);
        }
        for id in waiting {
            tab.answer(id);
        }
    }
}

/// Always the same numbers.
struct Chance(u64);

impl Chance {
    fn below(&mut self, count: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % count
    }
}

const RECORDS: u64 = 6;

/// Any request that a page can send about this file.
fn any_request(chance: &mut Chance, file: &Value, value: u64) -> (&'static str, Value) {
    let id = (8 * chance.below(RECORDS + 1)).to_string();
    let mut fields = json!({ "file": file["id"] });
    let op = match chance.below(20) {
        0..=9 => {
            fields["change"] = match chance.below(6) {
                0..=2 => set(&id, json!(["n"]), &value.to_string()),
                // Not a new text for the whole record: when that is taken back, the later
                // changes in it rest, and the list does not tell.
                3 => json!({ "kind": "duplicate", "container": [], "id": id }),
                4 => insert(Some(&id), &value.to_string()),
                _ => delete(&id),
            };
            "change.add"
        }
        10 | 11 => "change.undo",
        12 => "change.redo",
        13 | 14 => {
            fields["seq"] = chance.below(30).into();
            "change.revert"
        }
        15 => "change.list",
        16 if chance.below(4) == 0 => "change.discard",
        17 => {
            fields["drop"] = chance.below(40).into();
            "file.reload"
        }
        _ => {
            fields["container"] = json!([]);
            fields["spec"] = Value::Null;
            "view.open"
        }
    };
    (op, fields)
}

#[test]
fn requests_of_every_kind_at_once() {
    let mut made = 0;
    let mut anew = 0;
    for seed in 1..=12 {
        let server = Server::new();
        let content: String = (0..RECORDS).map(|n| format!("{{\"n\":{n}}}\n")).collect();
        let mut page = Page::new(&server, "a.jsonl", content);
        let closed = Page::new(&server, "b.jsonl", "1\n");
        let mut tabs: Vec<Tab> = (0..8)
            .map(|_| {
                let mut tab = server.tab();
                tab.view(&page.file);
                tab
            })
            .collect();
        let mut chance = Chance(0x9e37_79b9 * seed);
        let mut sent: Vec<Vec<(u64, &str)>> = vec![Vec::new(); tabs.len()];
        for n in 0..250 {
            let at = chance.below(tabs.len() as u64) as usize;
            let (op, fields) = if n % 25 == 24 {
                // It is there only for the first of them.
                (
                    "file.close",
                    json!({ "file": closed.file["id"], "drop": 0 }),
                )
            } else {
                any_request(&mut chance, &page.file, 100 + n)
            };
            sent[at].push((tabs[at].send(op, fields), op));
        }
        for (tab, sent) in tabs.iter_mut().zip(&sent) {
            for &(id, op) in sent {
                let answer = tab.answer(id);
                assert_ne!(answer["code"], "internal", "{op}: {answer}");
                let is_done = answer.get("code").is_none();
                made += u64::from(is_done && op == "change.add");
                anew += u64::from(is_done && op == "file.reload");
            }
            tab.settle();
            let second = tab.waiting.iter().find(|message| !message["re"].is_null());
            assert_eq!(second, None, "seed {seed}: a second answer");
        }

        page.tab.view(&page.file);
        page.settle();
        let mut last = page.tab.waiting.iter().rev();
        let last = last
            .find(|message| message["ev"] == "changes.updated")
            .cloned();
        let list = page.list();
        if let Some(last) = last.filter(|last| last["rev"] == list["rev"]) {
            let count = list["changes"].as_array().map(Vec::len);
            assert_eq!(last["count"], json!(count));
            assert_eq!(last["undoable"], list["undoable"]);
            assert_eq!(last["redoable"], list["redoable"]);
        }
        is_what_the_list_says(&mut page, &list, seed);
    }
    assert!(made > 100, "only {made} changes were made");
    assert!(anew > 0, "the file was never read again");
}

/// Changes each record once more, and looks what it was before.
fn is_what_the_list_says(page: &mut Page, list: &Value, seed: u64) {
    let number = |text: &Value| -> Value {
        let text = text.as_str().expect("a text");
        let value: Value = serde_json::from_str(text).expect("JSON");
        value.get("n").cloned().unwrap_or(value)
    };
    // `None`: it is marked deleted.
    let mut records: Vec<(String, Option<Value>)> = (0..RECORDS)
        .map(|n| ((8 * n).to_string(), Some(n.into())))
        .collect();
    let mut last = 0;
    for entry in list["changes"].as_array().expect("a list") {
        let seq = entry["seq"].as_u64().expect("a number");
        assert!(seq > last, "seed {seed}: {list}");
        last = seq;
        let id = entry["id"].as_str().expect("an id");
        if entry["kind"] == "insert" || entry["kind"] == "duplicate" {
            records.push((id.to_owned(), Some(number(&entry["after"]))));
            continue;
        }
        let record = records.iter_mut().find(|(known, _)| known == id);
        let (_, value) = record.expect("the record is there");
        *value = (entry["kind"] != "delete").then(|| number(&entry["after"]));
    }
    for (id, value) in records {
        let replace =
            json!({ "kind": "replace", "container": [], "id": id, "text": "\"looked at\"" });
        match value {
            Some(value) => {
                page.add(replace);
                let now = page.list();
                let last = now["changes"].as_array().and_then(|all| all.last());
                let before = number(&last.expect("just made")["before"]);
                assert_eq!(before, value, "seed {seed}, record {id}: {list}");
            }
            None => assert_eq!(page.refused(replace)["code"], "change_refused"),
        }
    }
}

/// Whatever a request names, the tab goes on and nothing has changed.
#[test]
fn a_page_can_name_anything() {
    let server = Server::new();
    let mut page = Page::new(&server, "a.jsonl", "{\"a\":[1]}\n");
    let mut other = server.tab();
    let other_view = other.view(&page.file);
    let second = server.write("b.jsonl", "1\n");
    let second = page.tab.open(&second);
    page.tab.indexed(&second);
    let view_on_second = page.tab.view(&second);
    page.events();
    let deep = Value::Array(vec![json!(0); 100_000]);
    let long = "9".repeat(1_000_000);
    let action = json!({ "op": "delete" });
    let bulk = |view: &Value| json!({ "kind": "bulk", "view": view["id"], "action": action });
    let cases = [
        (set("0", deep.clone(), "1"), "bad_id"),
        (delete(&long), "bad_id"),
        (delete("18446744073709551615"), "bad_id"),
        (delete("start+1"), "bad_id"),
        (delete("<img src=x onerror=alert(1)>\u{202e}\n"), "bad_id"),
        (
            json!({ "kind": "insert", "container": deep, "after": null, "text": "1" }),
            "container_gone",
        ),
        (
            json!({ "kind": "delete", "container": [long], "id": "0" }),
            "container_gone",
        ),
        (bulk(&other_view), "not_open"),
        (bulk(&view_on_second), "not_open"),
        (bulk(&json!({ "id": 999 })), "not_open"),
        (json!({ "kind": "no such kind" }), "bad_request"),
        (
            json!({ "kind": "insert", "container": [], "text": "1" }),
            "bad_request",
        ),
    ];
    for (change, code) in cases {
        let error = page.refused(change);
        let message = error["message"].as_str().expect("a sentence");
        assert_eq!(error["code"], code, "{message}");
        assert!(message.len() < 1_000, "{} bytes", message.len());
    }
    for (op, fields) in [
        (
            "change.revert",
            json!({ "file": page.file["id"], "seq": 0 }),
        ),
        (
            "change.revert",
            json!({ "file": page.file["id"], "seq": 1u64 << 60 }),
        ),
    ] {
        assert_eq!(page.tab.refused(op, fields), "change_refused");
    }
    assert_eq!(page.events(), [Value::Null; 0]);
    assert_eq!(page.list()["rev"], 0);
    // It counts nothing, so there is no set.
    let view = page.tab.view(&page.file);
    assert_eq!(page.refused(bulk(&view))["code"], "bad_request");
}

/// Each of two lists has fewer than the most, and both together more.
#[test]
fn the_ids_of_all_lists_are_counted() {
    let server = Server::new();
    let half = TOUCHED_IDS_MAX / 2;
    // Records of two bytes, and behind them a list with items of two.
    let list = vec!["1"; half + 1].join(",");
    let content = format!("{}[{list}]\n", "1\n".repeat(half + 1));
    let start = 2 * (half + 1);
    let mut page = Page::new(&server, "a.jsonl", content);
    page.view_in(None, json!([start.to_string()]));
    let item = |n: usize| {
        json!({ "kind": "delete", "container": [start.to_string()],
            "id": (start + 1 + 2 * n).to_string() })
    };
    // With the record around the list there are as many as may be.
    for n in 0..half {
        page.add(item(n));
    }
    for n in 0..half - 1 {
        page.add(delete(&(2 * n).to_string()));
    }
    page.events();
    page.step("change.discard");
    let touched = page.updated()["touched"].take();
    assert_eq!(touched.as_array().map(Vec::len), Some(TOUCHED_IDS_MAX));
    page.step("change.undo");
    page.updated();
    page.add(delete(&(2 * half).to_string()));
    page.updated();
    page.step("change.discard");
    assert_eq!(page.updated()["touched"], Value::Null);
}

/// Nobody else has looked at the disk. The step finds out, and then all tabs are told.
#[test]
fn a_step_notices_that_the_file_is_another_one() {
    let hooks = Hooks {
        no_watcher: true,
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let mut page = Page::new(&server, "a.jsonl", "{\"n\":1}\n{\"n\":2}\n");
    let mut other = server.tab();
    page.add(set("0", json!(["n"]), "5"));
    page.events();
    std::fs::write(server.path("a.jsonl"), "{\"n\":3}\n{\"n\":4}\n").expect("it is written");
    let again = page.refused(set("0", json!(["n"]), "6"));
    assert_eq!(again["code"], "changed");
    assert_eq!(other.event("file.changed")["what"], "changed");
}
