//! The requests about pending changes (design spec, sections 10 and 12).

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bigjson::server::testing::{Gate, Hooks};
use bigjson_core::limits::{
    CHANGE_LIST_MAX, CHANGE_TEXT_MAX_BYTES, CHANGE_TEXT_MAX_CHARS, CURRENT_SPLICES_MAX,
    DUPLICATE_MAX_BYTES,
};
use bigjson_text::{Text, editing, files};
use serde_json::{Value, json};
use support::server::{OpenAtEnd, Place, Server, wait_until};
use support::tab::Tab;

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

    /// What the server has said until now and nobody has asked for. It is empty then.
    fn events(&mut self) -> Vec<Value> {
        self.tab.settle();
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
    // list says of it, but for its number.
    type Case = (Value, Option<&'static str>, Value, Value);
    let lines: Vec<Case> = vec![
        (
            set("8", json!(["n"]), "5"),
            None,
            json!(["8"]),
            json!({ "kind": "set", "container": [], "id": "8", "number": 2, "path": ["n"],
                "before": "2", "after": "5" }),
        ),
        (
            json!({ "kind": "rename", "container": [], "id": "8", "path": ["n"], "to": "\"m" }),
            None,
            json!(["8"]),
            json!({ "kind": "rename", "container": [], "id": "8", "number": 2, "path": ["n"],
                "before": "n", "after": "\"m" }),
        ),
        (
            json!({ "kind": "replace", "container": [], "id": "0", "text": "[1, 2]" }),
            None,
            json!(["0"]),
            json!({ "kind": "replace", "container": [], "id": "0", "number": 1,
                "before": "{\"n\":1}", "after": "[1,2]" }),
        ),
        (
            insert(Some("0"), "7"),
            Some("0+1"),
            json!(["0+1"]),
            json!({ "kind": "insert", "container": [], "id": "0+1", "number": 1, "after": "7" }),
        ),
        (
            insert(None, "8"),
            Some("start+2"),
            json!(["start+2"]),
            json!({ "kind": "insert", "container": [], "id": "start+2", "number": null,
                "after": "8" }),
        ),
        (
            json!({ "kind": "duplicate", "container": [], "id": "8" }),
            Some("8+3"),
            json!(["8+3"]),
            json!({ "kind": "duplicate", "container": [], "id": "8+3", "number": 2,
                "after": "{\"\\\"m\":5}" }),
        ),
        // An empty way is the whole record.
        (
            set("8+3", json!([]), "true"),
            None,
            json!(["8+3"]),
            json!({ "kind": "replace", "container": [], "id": "8+3", "number": 2,
                "before": "{\"\\\"m\":5}", "after": "true" }),
        ),
        (
            delete("8"),
            None,
            json!(["8"]),
            json!({ "kind": "delete", "container": [], "id": "8", "number": 2 }),
        ),
    ];
    let document: Vec<Case> = vec![
        (
            set("1", json!(["n"]), "5"),
            None,
            json!(["1"]),
            json!({ "kind": "set", "container": [], "id": "1", "number": 1, "path": ["n"],
                "before": "1", "after": "5" }),
        ),
        (
            insert(Some("9"), "7"),
            Some("9+1"),
            json!(["9+1"]),
            json!({ "kind": "insert", "container": [], "id": "9+1", "number": 2, "after": "7" }),
        ),
        (
            delete("9"),
            None,
            json!(["9"]),
            json!({ "kind": "delete", "container": [], "id": "9", "number": 2 }),
        ),
    ];
    let object: Vec<Case> = vec![
        (
            json!({ "kind": "rename", "container": [], "id": "1", "path": [], "to": "c" }),
            None,
            json!(["1"]),
            json!({ "kind": "rename", "container": [], "id": "1", "number": 1, "path": [],
                "before": "a", "after": "c" }),
        ),
        (
            json!({ "kind": "set", "container": ["7", "b"], "id": "17", "path": ["x"],
                "text": "0" }),
            None,
            json!(["7"]),
            json!({ "kind": "set", "container": ["7", "b"], "id": "17", "number": 1,
                "path": ["x"], "before": "1", "after": "0" }),
        ),
        (
            json!({ "kind": "replace", "container": ["7"], "id": "12", "text": "1" }),
            None,
            json!(["7"]),
            json!({ "kind": "replace", "container": ["7"], "id": "12", "number": 1,
                "before": "[{\"x\":0}]", "after": "1" }),
        ),
        (
            delete("7"),
            None,
            json!(["7"]),
            json!({ "kind": "delete", "container": [], "id": "7", "number": 2 }),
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
        let mut entries = Vec::new();
        for (seq, (change, id, touched, entry)) in (1..).zip(cases) {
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
        page.tab.settle();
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
    assert_eq!(other.ask("change.add", change.clone())["seq"], 1);

    let revert = json!({ "file": id, "seq": 1 });
    let find = json!({ "file": id, "container": [], "record": "0", "path": [] });
    let requests = [
        ("change.add", change.clone()),
        ("change.revert", revert.clone()),
        ("container.find", find),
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
    assert_eq!(page.add(delete("0"))["seq"], 2);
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

/// One change is a change of each list around it.
#[test]
fn other_lists_hear_of_a_change() {
    let server = Server::new();
    let content = "[1]\n{\"a\":[1,[2,3]],\"b\":[4]}\n";
    let mut page = Page::new(&server, "a.jsonl", content);
    let mut other = server.tab();
    // Where they start: `[1,` 9, `[2,3]` 12, `2` 13, `[4]` 24.
    other.view_in(&page.file, json!(["4", "a"]));
    other.view_in(&page.file, json!(["4", "b"]));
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

/// More lists than are looked through: any record may be another one.
#[test]
fn with_many_lists_any_record_is_touched() {
    let server = Server::new();
    let content: String = (0..17).map(|n| format!("[{}]\n", n % 10)).collect();
    let mut page = Page::new(&server, "a.jsonl", content);
    // With that of the file these are 16.
    for n in 0..15 {
        page.tab.view_in(&page.file, json!([(4 * n).to_string()]));
    }
    page.add(delete("0"));
    assert_eq!(page.updated()["touched"], Value::Null, "its list is gone");
    page.add(delete("64"));
    assert_eq!(page.updated()["touched"], json!(["64"]));
    page.tab.view_in(&page.file, json!(["60"]));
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
#[ignore = "package b2 writes `Overlay::path_in_file`: take this line out when it is on `main`"]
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
    let gone = page.tab.refused("container.find", find(json!(["x"])));
    assert_eq!(gone, "bad_id");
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
