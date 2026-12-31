//! Views show the records as they look now, with the right count, after every step (design
//! spec, section 10, "Rules approved in the preview").

mod support;

use std::collections::{BTreeMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use bigjson::server::testing::{Gate, Hooks, PassGate, load};
use bigjson_core::limits::{WINDOW_MAX_RECORDS, WINDOW_MAX_TEXT_BYTES};
use bigjson_core::profile::Profile;
use serde_json::{Value, json};
#[cfg(target_os = "linux")]
use support::counts::late_count_that;
use support::indexes::{field_files, index, logs, pass_threads, with_logs};
#[cfg(target_os = "linux")]
use support::program::Program;
use support::server::{
    OpenAtEnd, OpenPassesAtEnd, Place, Server, chunks_of_lines, numbered_lines, wait_until,
};
use support::tab::{Tab, each, window, with_filter};

/// A page with a file.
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
        Self { tab, file }
    }

    /// Another tab with the same file.
    fn beside(&self, server: &Server) -> Self {
        Self {
            tab: server.tab(),
            file: self.file.clone(),
        }
    }

    /// A view of all records. The index of the list is done then.
    fn view(&mut self, container: Value) -> Value {
        let view = self.tab.view_in(&self.file, container.clone());
        if view["end"].is_null() {
            self.tab.next_that("the index of a list", |message| {
                message["ev"] == "index.progress"
                    && message["container"] == container
                    && message["done"] == true
            });
        }
        view
    }

    fn filter(&mut self, text: &str) -> Value {
        self.tab.filter(&self.file, text)
    }

    fn add(&mut self, change: Value) -> Value {
        let fields = json!({ "file": self.file["id"], "change": change });
        self.tab.ask("change.add", fields)
    }

    fn refused(&mut self, change: Value) -> Value {
        let fields = json!({ "file": self.file["id"], "change": change });
        let id = self.tab.send("change.add", fields);
        let error = self.tab.answer(id);
        assert_eq!(error["ev"], "error", "it did not fail: {error}");
        error
    }

    fn step(&mut self, op: &str) {
        self.tab.ask(op, json!({ "file": self.file["id"] }));
    }

    /// Everything that a view lists, and the `rev` of it.
    fn rows(&mut self, view: &Value) -> (Vec<Value>, u64) {
        self.rows_from(view, json!({ "fraction": 0 }), 1)
    }

    fn rows_from(&mut self, view: &Value, from: Value, dir: i32) -> (Vec<Value>, u64) {
        self.found(window(view, from, dir, 200))
    }

    /// All parts of a window. None of them names another state than the others.
    fn found(&mut self, fields: Value) -> (Vec<Value>, u64) {
        let is_forward = fields["dir"] == 1;
        let id = self.tab.send("view.window", fields);
        let mut part = self.tab.answer(id);
        assert_ne!(part["ev"], "error", "{part}");
        let rev = part["rev"].as_u64().expect("a number");
        let mut all = Vec::new();
        loop {
            assert_eq!(part["rev"], rev, "two states in one window");
            let records = part["records"].as_array().expect("a list").clone();
            if is_forward {
                all.extend(records);
            } else {
                all.splice(0..0, records);
            }
            if part["end"] != "pending" {
                return (all, rev);
            }
            part = self.tab.late(id);
        }
    }

    /// The next count that is done.
    fn counted(&mut self, view: &Value) -> Value {
        self.tab.counted(view)
    }

    /// The same on a very large file.
    #[cfg(target_os = "linux")]
    fn counted_at_last(&mut self, view: &Value) -> Value {
        late_count_that(&mut self.tab, view, |count| count["done"] == true)
    }

    fn get(&mut self, container: Value, record: &str, path: Value) -> Value {
        let fields = json!({
            "file": self.file["id"], "container": container, "record": record, "path": path,
        });
        self.tab.ask("record.get", fields)
    }
}

fn without_profile(hooks: Hooks) -> Hooks {
    Hooks {
        profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
        ..hooks
    }
}

fn server(hooks: Hooks) -> Server {
    Place::new().start_with(&[], without_profile(hooks))
}

fn set(id: &str, path: Value, text: &str) -> Value {
    set_in(json!([]), id, path, text)
}

fn set_in(container: Value, id: &str, path: Value, text: &str) -> Value {
    json!({ "kind": "set", "container": container, "id": id, "path": path, "text": text })
}

fn insert(after: Option<&str>, text: &str) -> Value {
    json!({ "kind": "insert", "container": [], "after": after, "text": text })
}

fn delete(id: &str) -> Value {
    json!({ "kind": "delete", "container": [], "id": id })
}

fn bulk(view: &Value, action: Value) -> Value {
    json!({ "kind": "bulk", "view": view["id"], "action": action })
}

fn texts(rows: &[Value]) -> Vec<&str> {
    rows.iter()
        .map(|row| row["text"].as_str().expect("a text"))
        .collect()
}

/// The records without those that are only kept.
fn matching(rows: Vec<Value>) -> Vec<Value> {
    let is_match = |row: &Value| row["kept"] != true;
    rows.into_iter().filter(is_match).collect()
}

fn names(tab: &Tab) -> Vec<String> {
    let of_views = ["changes.updated", "view.count", "files.updated"];
    // The tab gives them in quotes.
    let names = tab.names().into_iter();
    let names = names.map(|name| name.trim_matches('"').to_owned());
    names
        .filter(|name| of_views.contains(&name.as_str()))
        .collect()
}

// --------------------------------------------------------------------- windows, counts

/// What every view shows after one change of each kind, in a list, an object and a document.
#[test]
fn each_kind_is_seen() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", "{\"n\":1}\n{\"n\":2}\n{\"n\":3}\n");
    let all = page.view(json!([]));
    let high = page.filter("n > 1");
    assert_eq!(page.counted(&high)["matched"], 2);

    page.add(set("0", json!(["n"]), "7"));
    page.add(json!({
        "kind": "rename", "container": [], "id": "8", "path": ["n"], "to": "m",
    }));
    page.add(json!({ "kind": "replace", "container": [], "id": "16", "text": "{\"n\": 30}" }));
    let new = page.add(insert(None, "{\"n\":0}"))["id"].clone();
    let copy = page.add(json!({ "kind": "duplicate", "container": [], "id": "0" }))["id"].clone();
    page.add(delete("0"));

    let (rows, rev) = page.rows(&all);
    assert_eq!(rev, 6);
    let seen: Vec<_> = rows
        .iter()
        .map(|row| {
            let of = |name: &str| row[name].clone();
            (of("id"), of("text"), of("state"), of("changed"), of("at"))
        })
        .collect();
    let none = Value::Null;
    assert_eq!(
        seen,
        [
            (
                new.clone(),
                json!("{\"n\":0}"),
                json!("inserted"),
                none.clone(),
                json!(0)
            ),
            (
                json!("0"),
                json!("{\"n\":7}"),
                json!("deleted"),
                json!([["n"]]),
                json!(0)
            ),
            (
                copy.clone(),
                json!("{\"n\":7}"),
                json!("inserted"),
                none.clone(),
                json!(0)
            ),
            (
                json!("8"),
                json!("{\"m\":2}"),
                json!("edited"),
                json!([["m"]]),
                json!(8)
            ),
            (
                json!("16"),
                json!("{\"n\":30}"),
                json!("edited"),
                json!([[]]),
                json!(16)
            ),
        ]
    );
    let numbers: Vec<_> = rows.iter().map(|row| row["number"].clone()).collect();
    assert_eq!(json!(numbers), json!([null, 1, null, 2, 3]));
    assert!(rows.iter().all(|row| row.get("estimate").is_none()));

    let (rows, rev) = page.rows(&high);
    assert_eq!(rev, 6);
    let seen: Vec<_> = rows
        .iter()
        .map(|row| (row["id"].clone(), row["state"].clone(), row["kept"].clone()))
        .collect();
    let deleted = json!("deleted");
    assert_eq!(
        seen,
        [
            (json!("0"), deleted, none.clone()),
            (copy.clone(), json!("inserted"), none.clone()),
            // It was listed, and `n` is gone.
            (json!("8"), json!("edited"), json!(true)),
            (json!("16"), json!("edited"), none.clone()),
        ]
    );
    let count = loop {
        let count = page.counted(&high);
        if count["matched"] == 2 && count["total"] == 4 {
            break count;
        }
    };
    assert_eq!(
        (&count["checked"], &count["share"]),
        (&json!(4), &json!(1.0))
    );

    // A member of a document, with another name, and an item of a list in it.
    let mut page = Page::new(&server, "b.json", "{\"a\":[1,2],\"b\":3}");
    let all = page.view(json!([]));
    let list = page.view(json!(["1",]));
    page.add(json!({ "kind": "rename", "container": [], "id": "11", "path": [], "to": "c" }));
    page.add(set_in(json!(["1"]), "8", json!([]), "[4]"));
    let (rows, _) = page.rows(&all);
    assert_eq!(texts(&rows), ["[1,[4]]", "3"]);
    assert_eq!(each(&json!({ "records": rows }), "key"), ["a", "c"]);
    assert_eq!(rows[0]["changed"], json!([[1]]));
    let (rows, _) = page.rows(&list);
    assert_eq!(texts(&rows), ["1", "[4]"]);
}

/// The text of a record and the way into it are those of now, as in the row.
#[test]
fn a_record_is_opened_as_it_looks_now() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", "{\"a\":{\"b\":1}}\n2\n");
    page.view(json!([]));
    page.add(set("0", json!(["a", "b"]), "[5,6]"));
    let answer = page.get(json!([]), "0", json!([]));
    assert_eq!(
        (&answer["text"], &answer["rev"]),
        (&json!("{\"a\":{\"b\":[5,6]}}"), &json!(1))
    );
    let answer = page.get(json!([]), "0", json!(["a", "b", 1]));
    assert_eq!(answer["text"], "6");
    let new = page.add(insert(Some("0"), "{\"x\":[7]}"))["id"].clone();
    let new = new.as_str().expect("an id");
    assert_eq!(page.get(json!([]), new, json!(["x", 0]))["text"], "7");
    page.step("change.undo");
    let gone = json!({ "file": page.file["id"], "container": [], "record": new });
    assert_eq!(page.tab.refused("record.get", gone), "bad_id");
}

/// **Acceptance 2.** Two tabs, two filters, two containers.
#[test]
fn two_tabs_see_the_same_records() {
    let server = server(Hooks::default());
    let content = "{\"n\":1,\"l\":[1,2,3]}\n{\"n\":2}\n{\"n\":3}\n";
    let mut one = Page::new(&server, "a.jsonl", content);
    let mut two = one.beside(&server);
    let low = one.filter("n < 3");
    let list = json!(["0", "l"]);
    let high = two.filter("n >= 2");
    let items = two.view(list.clone());
    // The first item of the list starts at 12.
    let steps = [
        set("20", json!(["n"]), "9"),
        set_in(list.clone(), "14", json!([]), "7"),
        insert(Some("20"), "{\"n\":2}"),
        delete("28"),
    ];
    for (step, rev) in steps.into_iter().zip(1..) {
        let (asks, other) = if rev % 2 == 0 {
            (&mut one, &mut two)
        } else {
            (&mut two, &mut one)
        };
        asks.add(step);
        for page in [asks, other] {
            assert_eq!(page.tab.event("changes.updated")["rev"], rev);
        }
        for (page, view, text) in [(&mut one, &low, "n < 3"), (&mut two, &high, "n >= 2")] {
            let (rows, of) = page.rows(view);
            assert_eq!(of, rev);
            let anew = page.filter(text);
            let (fresh, of) = page.rows(&anew);
            assert_eq!(of, rev);
            assert_eq!(matching(rows), fresh, "{text} at {rev}");
            page.tab.ask("view.close", json!({ "view": anew["id"] }));
        }
        let (rows, _) = two.rows(&items);
        let anew = two.view(list.clone());
        assert_eq!(rows, two.rows(&anew).0);
        assert_eq!(texts(&rows)[1], if rev > 1 { "7" } else { "2" });
    }
}

/// A search under way, and then a change ahead of it: all of its records are of one state,
/// which each part names.
#[test]
fn a_window_that_waits_goes_on() {
    for is_stopped in [false, true] {
        a_window_that_waits(is_stopped);
    }
}

/// `is_stopped`: nobody counts, so nobody but the window waits for the pass.
fn a_window_that_waits(is_stopped: bool) {
    let gate = PassGate::new();
    let hooks = Hooks {
        pass_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let server = server(hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let chunks = pass_threads() + 4;
    let mut page = Page::new(&server, "a.jsonl", chunks_of_lines(chunks));
    let open = page
        .tab
        .send("view.open", with_filter(&page.file, json!([]), "n > 0"));
    let view = page.tab.answer(open)["view"].clone();
    if is_stopped {
        page.tab.ask("cancel", json!({ "target": open }));
    }
    // On a computer with many cores there are more than a window shows.
    let shown = (8 * chunks).min(WINDOW_MAX_RECORDS) as u64;
    let id = page.tab.send(
        "view.window",
        window(&view, json!({ "fraction": 0 }), 1, 200),
    );
    let first = page.tab.answer(id);
    assert_eq!(
        (&first["end"], &first["rev"]),
        (&json!("pending"), &json!(0))
    );
    // The last record of the window.
    let last = ((shown - 1) * (4 << 20) / 8).to_string();
    page.add(set(&last, json!(["n"]), "\"changed\""));
    // The view goes on to the new state without it.
    let next = window(&view, json!({ "fraction": 0 }), 1, 1);
    let next = page.tab.send("view.window", next);
    assert_eq!(page.tab.answer(next)["rev"], 1);
    gate.open();
    let mut rows = first["records"].as_array().expect("a list").clone();
    loop {
        let part = page.tab.late(id);
        assert_eq!(part["rev"], 0, "two states in one window");
        rows.extend(part["records"].as_array().expect("a list").clone());
        if part["end"] != "pending" {
            break;
        }
    }
    assert_eq!(rows.len() as u64, shown);
    assert!(texts(&rows)[rows.len() - 1].contains(&shown.to_string()));
    // The next one is of the new state.
    let (rows, rev) = page.rows(&view);
    assert_eq!((rows.len() as u64, rev), (shown, 1), "{is_stopped}");
    assert_eq!(rows[rows.len() - 1]["kept"], true);
}

/// The tab hears of the step, and then one count, which is done.
#[test]
fn one_edit_never_restarts_a_count() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(5_000));
    let view = page.filter("n > 10");
    page.counted(&view);
    for (step, matched) in [(1, 4_991), (2, 4_992), (3, 4_993)] {
        page.tab.settle();
        page.tab.waiting.clear();
        let id = (8 * (step - 1)).to_string();
        page.add(set(&id, json!(["n"]), "100"));
        // The first one that comes, whatever it says.
        let count = page.tab.count_that(&view, "a count", |_| true);
        assert_eq!(count["done"], true, "it begins again: {count}");
        assert_eq!(
            (&count["matched"], &count["total"]),
            (&json!(matched), &json!(5_000))
        );
        page.tab.settle();
        assert!(names(&page.tab).iter().all(|name| name != "view.count"));
    }
    // Also a change that no count shows is told once, so that a page knows that it is seen.
    page.tab.waiting.clear();
    page.add(set("81", json!(["n"]), "101"));
    page.tab.event("changes.updated");
    let count = page.tab.event("view.count");
    assert_eq!(
        (&count["done"], &count["matched"]),
        (&json!(true), &json!(4_993))
    );
}

#[test]
fn a_stage_and_its_rest_follow() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(9));
    let mut stage = |rest: bool| {
        let spec = json!({
            "mode": "filter", "text": "n < 8", "within": [{ "text": "n > 4", "rest": rest }],
        });
        let fields = json!({ "file": page.file["id"], "container": [], "spec": spec });
        let view = page.tab.ask("view.open", fields)["view"].take();
        page.tab.counted(&view);
        view
    };
    let (view, rest) = (stage(false), stage(true));
    page.tab.waiting.clear();
    // From the rest into the stage.
    page.add(set("0", json!(["n"]), "6"));
    assert_eq!(page.counted(&view)["matched"], 4);
    assert_eq!(page.counted(&rest)["matched"], 3);
    let ids = |rows: Vec<Value>| -> Vec<(Value, Value)> {
        rows.iter()
            .map(|row| (row["id"].clone(), row["kept"].clone()))
            .collect()
    };
    assert_eq!(ids(page.rows(&view).0)[0], (json!("0"), Value::Null));
    assert_eq!(ids(page.rows(&rest).0)[0], (json!("0"), json!(true)));
}

/// The index answers for all records but those that are touched, and no edit changes it.
#[test]
fn an_index_still_answers() {
    let (server, tab, file) = with_logs(&logs(3), support::indexes::any_size(Hooks::default()));
    let mut page = Page { tab, file };
    index(&mut page.tab, &page.file, &["level"]);
    support::indexes::ready(&mut page.tab, &page.file, &json!([]));
    let sessions = server.place.folders().sessions;
    let bytes = |folder: &std::path::Path| -> Vec<(std::path::PathBuf, Vec<u8>)> {
        let files = support::session::all_in(folder).into_iter();
        let files = files.flat_map(|session| field_files(&session));
        files
            .map(|(path, _)| (path.clone(), std::fs::read(path).expect("a file")))
            .collect()
    };
    let before = bytes(&sessions);
    assert!(!before.is_empty(), "nothing is indexed");
    let indexed = page.filter("level == \"error\"");
    // The same without an index, which has no whole text.
    let read = page.filter(r#"$raw contains "\"level\":\"error\"""#);
    let first = page.counted(&indexed);
    assert!(
        first["fromIndex"].as_f64().is_some_and(|part| part > 0.0),
        "{first}"
    );
    assert_eq!(first["matched"], page.counted(&read)["matched"]);
    let (rows, _) = page.rows(&indexed);
    let id = |at: usize| rows[at]["id"].as_str().expect("an id").to_owned();
    let steps = [
        set(&id(0), json!(["level"]), "\"info\""),
        set("0", json!(["level"]), "\"error\""),
        delete(&id(2)),
        insert(Some(&id(1)), "{\"level\":\"error\"}"),
    ];
    let compare = |page: &mut Page, rev: u64| {
        let (one, of) = page.rows(&indexed);
        let (other, _) = page.rows(&read);
        assert_eq!(of, rev);
        assert_eq!(one, other, "at {rev}");
        let last = |page: &mut Page, view: &Value| {
            page.tab.settle();
            page.counted(view)["matched"].clone()
        };
        assert_eq!(last(page, &indexed), last(page, &read), "at {rev}");
    };
    let mut rev = 0;
    for step in steps {
        page.add(step);
        rev += 1;
        compare(&mut page, rev);
    }
    for _ in 0..2 {
        page.step("change.undo");
        rev += 1;
        compare(&mut page, rev);
    }
    assert_eq!(bytes(&sessions), before, "an edit has changed an index");
}

fn append(server: &Server, name: &str, text: &str) {
    let file = OpenOptions::new().append(true).open(server.path(name));
    let written = file.expect("the file is there").write_all(text.as_bytes());
    written.expect("it is written");
}

/// New lines are there with the changes, unless these need the last line and it goes on.
#[test]
fn growth_with_changes() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(3));
    let view = page.filter("n > 1");
    page.counted(&view);
    // With a line end, also the last record.
    page.add(set("16", json!(["n"]), "0"));
    page.add(insert(Some("16"), "{\"n\":50}"));
    append(&server, "a.jsonl", "{\"n\":4}\n{\"n\":1}\n");
    let grown = page.tab.event("file.changed");
    assert_eq!(
        (&grown["what"], &grown["added"]),
        (&json!("grown"), &json!(2))
    );
    let count = page
        .tab
        .count_that(&view, "the count of the new lines", |count| {
            count["done"] == true && count["total"] == 6
        });
    assert_eq!(count["matched"], 3);
    let (rows, _) = page.rows(&view);
    let kept: Vec<_> = rows.iter().map(|row| row["kept"] == true).collect();
    assert_eq!(
        texts(&rows),
        ["{\"n\":2}", "{\"n\":0}", "{\"n\":50}", "{\"n\":4}"]
    );
    assert_eq!(kept, [false, true, false, false]);

    // Without a line end: a change elsewhere does no harm, one of the last record does.
    for (name, id, what) in [("b.jsonl", "0", "grown"), ("c.jsonl", "8", "changed")] {
        let mut page = Page::new(&server, name, "{\"n\":1}\n{\"n\":2}");
        let view = page.filter("n > 0");
        page.counted(&view);
        page.add(set(id, json!(["n"]), "5"));
        append(&server, name, "\n{\"n\":3}\n");
        let changed = page.tab.event("file.changed");
        assert_eq!(
            (&changed["what"], &changed["canSaveAs"]),
            (&json!(what), &json!(what == "grown"))
        );
        if what == "grown" {
            page.tab
                .count_that(&view, "the new line", |count| count["matched"] == 3);
            assert_eq!(texts(&page.rows(&view).0)[0], "{\"n\":5}");
        } else {
            // The changes are still there, and no further one is taken.
            let list = page
                .tab
                .ask("change.list", json!({ "file": page.file["id"] }));
            assert_eq!(list["changes"].as_array().map(Vec::len), Some(1));
            assert_eq!(page.refused(delete("0"))["code"], "changed");
        }
    }
}

// ------------------------------------------------------------------ places

fn ids(rows: &[Value]) -> Vec<String> {
    let id = |row: &Value| row["id"].as_str().expect("an id").to_owned();
    rows.iter().map(id).collect()
}

/// Ids of new records, fractions and numbers lead to rows, with a filter and without one.
#[test]
fn a_window_starts_at_a_new_record() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(4));
    let all = page.view(json!([]));
    let some = page.filter("n != 2");
    page.counted(&some);
    let top = page.add(insert(None, "{\"n\":10}"))["id"].clone();
    let end = page.add(insert(Some("24"), "{\"n\":11}"))["id"].clone();
    let mid = page.add(insert(Some("8"), "{\"n\":12}"))["id"].clone();
    let name = |id: &Value| id.as_str().expect("an id").to_owned();
    let (top, end, mid) = (name(&top), name(&end), name(&mid));
    let every = [&*top, "0", "8", &*mid, "16", "24", &*end].map(str::to_owned);
    // The record with 2 does not match.
    let listed = [&*top, "0", &*mid, "16", "24", &*end].map(str::to_owned);
    for (view, listed) in [(&all, &every[..]), (&some, &listed[..])] {
        let (rows, _) = page.rows(view);
        assert_eq!(ids(&rows), listed);
        // The place of a new record is that of the one before it.
        let last = rows.last().expect("a row");
        assert_eq!((&last["at"], &rows[0]["at"]), (&json!(24), &json!(0)));
        let starts = [
            (json!({ "id": top }), &*top),
            (json!({ "id": mid }), &*mid),
            (json!({ "id": end }), &*end),
            (json!({ "id": "16" }), "16"),
            (json!({ "fraction": 0 }), &*top),
            (json!({ "fraction": 1 }), &*end),
            (json!({ "fraction": 0.5 }), "16"),
            (json!({ "number": 1 }), "0"),
            (json!({ "number": 3 }), "16"),
            (json!({ "number": 9 }), "24"),
        ];
        for (from, id) in starts {
            let at = listed
                .iter()
                .position(|one| one == id)
                .expect("it is listed");
            for inclusive in [true, false] {
                let mut fields = window(view, from.clone(), 1, 200);
                fields["inclusive"] = inclusive.into();
                let down = ids(&page.found(fields.clone()).0);
                assert_eq!(
                    down,
                    listed[at + usize::from(!inclusive)..],
                    "{from} {inclusive}"
                );
                fields["dir"] = json!(-1);
                let up = ids(&page.found(fields).0);
                assert_eq!(
                    up,
                    listed[..at + usize::from(inclusive)],
                    "{from} {inclusive}"
                );
            }
        }
    }
}

/// The thumb goes through a list that has nothing but new records.
#[test]
fn the_thumb_goes_through_new_records() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", "[]\n");
    let list = json!(["0"]);
    let all = page.view(list.clone());
    let insert = |page: &mut Page, number: usize| {
        let text = number.to_string();
        page.add(json!({ "kind": "insert", "container": list, "after": null, "text": text }));
    };
    for number in (0..10).rev() {
        insert(&mut page, number);
    }
    let fields = json!({
        "file": page.file["id"], "container": list, "spec": { "mode": "filter", "text": ". != 9" },
    });
    let some = page.tab.ask("view.open", fields)["view"].take();
    page.counted(&some);
    for (view, last) in [(&all, 9), (&some, 8)] {
        for (fraction, at) in [(0.0, 0), (0.5, 5), (0.99, 9), (1.0, 9)] {
            let mut texts = |dir: i32| -> Vec<u64> {
                let (rows, _) = page.rows_from(view, json!({ "fraction": fraction }), dir);
                let text = |row: &Value| row["text"].as_str().and_then(|text| text.parse().ok());
                rows.iter()
                    .map(|row| text(row).expect("a number"))
                    .collect()
            };
            assert_eq!(texts(1), (at..=last).collect::<Vec<_>>(), "{fraction}");
            assert_eq!(
                texts(-1),
                (0..=at.min(last)).collect::<Vec<_>>(),
                "{fraction}"
            );
        }
    }
}

/// Another tab takes a new record back from which this one scrolls on.
#[test]
fn a_row_that_is_gone_leads_to_its_neighbour() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(3));
    let all = page.view(json!([]));
    let some = page.filter("n > 0");
    page.counted(&some);
    let mid = page.add(insert(Some("8"), "{\"n\":5}"))["id"].clone();
    page.step("change.undo");
    let top = page.add(insert(None, "{\"n\":6}"))["id"].clone();
    page.step("change.undo");
    for view in [&all, &some] {
        for (id, dir, inclusive, rows) in [
            (&mid, 1, true, &["16"][..]),
            (&mid, 1, false, &["16"]),
            (&mid, -1, true, &["0", "8"]),
            (&mid, -1, false, &["0", "8"]),
            (&top, 1, true, &["0", "8", "16"]),
            (&top, 1, false, &["0", "8", "16"]),
            (&top, -1, true, &[]),
            (&top, -1, false, &[]),
        ] {
            let mut fields = window(view, json!({ "id": id }), dir, 200);
            fields["inclusive"] = inclusive.into();
            let (found, _) = page.found(fields);
            assert_eq!(ids(&found), rows, "{id} {dir} {inclusive}");
        }
        // No record of the file starts there.
        let nowhere = window(view, json!({ "id": "9+1" }), 1, 1);
        assert_eq!(page.tab.refused("view.window", nowhere), "bad_id");
    }
}

/// A change that replaces or deletes a value closes the lists in it, and undo opens them again.
#[test]
fn a_list_in_a_value_that_is_gone_closes() {
    let server = server(Hooks::default());
    let content = "{\"a\":[1,2]}\n{\"a\":[3]}\n";
    let mut page = Page::new(&server, "a.jsonl", content);
    let (list, root) = (json!(["0", "a"]), page.view(json!([])));
    let file = page.file["id"].clone();
    let spec = json!({ "mode": "filter", "text": "$line > 0" });
    let open = json!({ "file": file, "container": list, "spec": spec });
    let filtered = page.tab.ask("view.open", open)["view"].clone();
    let views = [page.view(list.clone()), filtered];
    let matching = page.filter("$line == 1");
    page.counted(&matching);
    let delete = json!({ "kind": "delete", "container": [], "id": "0" });
    let bulk = json!({ "kind": "bulk", "view": matching["id"], "action": { "op": "delete" } });
    let replace = json!({ "kind": "replace", "container": [], "id": "0", "text": "7" });
    for change in [delete, bulk, replace] {
        page.add(change);
        for view in &views {
            let from = window(view, json!({ "fraction": 0 }), 1, 10);
            assert_eq!(page.tab.refused("view.window", from), "container_gone");
        }
        for spec in [&Value::Null, &spec] {
            let open = json!({ "file": file, "container": list, "spec": spec });
            assert_eq!(page.tab.refused("view.open", open), "container_gone");
        }
        let get = json!({ "file": file, "container": list, "record": "6" });
        assert_eq!(page.tab.refused("record.get", get), "container_gone");
        let whole = window(&root, json!({ "fraction": 0 }), 1, 10);
        assert_eq!(ids(&page.found(whole).0), ["0", "12"]);
        page.step("change.undo");
        for view in &views {
            let from = window(view, json!({ "fraction": 0 }), 1, 10);
            assert_eq!(ids(&page.found(from).0), ["6", "8"]);
        }
    }
}

/// An export of such a list is refused as its preview is, and the file at its path stays.
#[test]
fn a_list_that_is_gone_is_not_exported() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", "{\"a\":[1,2]}\n{\"a\":[3]}\n");
    let list = json!(["0", "a"]);
    let open = json!({
        "file": page.file["id"],
        "container": list,
        "spec": { "mode": "filter", "text": "$line > 0" },
    });
    let filtered = page.tab.ask("view.open", open)["view"].clone();
    let views = [page.view(list), filtered];
    let target = server.write("in/out.jsonl", "old");
    let target = target.as_str();
    let export = |view: &Value, query: Option<&str>, path: Option<&str>| {
        let mut export = json!({ "view": view["id"], "format": "jsonl" });
        if let Some(query) = query {
            export["query"] = query.into();
        }
        if let Some(path) = path {
            export["path"] = path.into();
            export["overwrite"] = true.into();
        }
        export
    };
    page.add(json!({ "kind": "delete", "container": [], "id": "0" }));
    for view in &views {
        for query in [None, Some("$")] {
            for path in [None, Some(target)] {
                let refused = page.tab.refused("export", export(view, query, path));
                assert_eq!(refused, "container_gone", "{query:?} {path:?}");
            }
        }
        let preview = json!({ "view": view["id"], "format": "jsonl", "query": "$" });
        assert_eq!(
            page.tab.refused("export.preview", preview),
            "container_gone"
        );
    }
    assert_eq!(std::fs::read_to_string(target).expect("it is there"), "old");
    page.step("change.undo");
    for view in &views {
        let answer = page.tab.ask("export", export(view, None, Some(target)));
        assert_eq!(answer["records"], 2);
        let written = std::fs::read_to_string(target).expect("it is there");
        assert_eq!(written, "1\n2\n");
    }
}

/// The ways to what was changed count, too: a page can make them very long.
#[test]
fn long_ways_fit_into_a_window() {
    let server = server(Hooks::default());
    let long = "k".repeat(400_000);
    let line = format!("{{\"{long}\":[1,2,3,4]}}\n");
    let mut page = Page::new(&server, "a.jsonl", line.repeat(12));
    let view = page.view(json!([]));
    for at in 0..12 {
        for item in 0..2 {
            let id = (at * line.len()).to_string();
            page.add(set(&id, json!([long, item]), "0"));
        }
    }
    let answer = page.tab.window(&view, json!({ "fraction": 0 }), 1, 200);
    let records = answer["records"].as_array().expect("a list");
    assert!((1..12).contains(&records.len()), "{}", records.len());
    assert_eq!(answer["end"], Value::Null);
    let bytes = answer.to_string().len() as u64;
    assert!(bytes < 2 * WINDOW_MAX_TEXT_BYTES, "{bytes}");
}

// --------------------------------------------------------------------- what is kept

#[test]
fn what_is_kept_ends_with_discard() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(3));
    let mut other = page.beside(&server);
    let view = page.filter("n > 1");
    page.counted(&view);
    let kept = |page: &mut Page, view: &Value| -> Vec<String> {
        let rows = page.rows(view).0;
        let rows: Vec<Value> = rows.into_iter().filter(|row| row["kept"] == true).collect();
        ids(&rows)
    };
    // To take back the only step is no discard: what it had listed stays.
    page.add(set("0", json!(["n"]), "9"));
    assert_eq!(ids(&page.rows(&view).0), ["0", "8", "16"]);
    page.step("change.undo");
    assert_eq!(kept(&mut page, &view), ["0"]);
    page.step("change.redo");
    page.step("change.discard");
    assert_eq!(ids(&page.rows(&view).0), ["8", "16"]);

    page.add(set("8", json!(["n"]), "0"));
    assert_eq!(kept(&mut page, &view), ["8"]);
    // It belongs to the view: this one has never listed it.
    let late = other.filter("n > 1");
    assert_eq!(ids(&other.rows(&late).0), ["16"]);
    // Listed by one step, and not by the next.
    page.add(set("0", json!(["n"]), "9"));
    assert_eq!(ids(&page.rows(&view).0), ["0", "8", "16"]);
    page.step("change.undo");
    assert_eq!(kept(&mut page, &view), ["0", "8"]);
    // A discard and the next step can come together, before anybody has looked.
    page.step("change.discard");
    page.add(set("16", json!(["n"]), "1"));
    assert_eq!(kept(&mut page, &view), ["16"]);
    assert_eq!(ids(&page.rows(&view).0), ["8", "16"]);
    // Undo of the discard does not bring them back.
    page.step("change.undo");
    page.step("change.undo");
    assert_eq!(ids(&page.rows(&view).0), ["8", "16"]);
}

/// The pass of a view is opened for one state, and the view is answered at the next one.
#[test]
fn a_step_while_a_view_is_opened() {
    let gate = Gate::new();
    let holds = Arc::new(AtomicBool::new(false));
    let hook = {
        let (gate, holds) = (gate.clone(), Arc::clone(&holds));
        move |op: &str| {
            if op == "view.open" && holds.load(Ordering::Acquire) {
                gate.wait(&bigjson_core::cancel::Cancel::new());
            }
        }
    };
    let hooks = Hooks {
        before_request: Some(Arc::new(hook)),
        ..Hooks::default()
    };
    let server = server(hooks);
    let _open = OpenAtEnd(gate.clone());
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(5));
    page.view(json!([]));
    holds.store(true, Ordering::Release);
    let id = page
        .tab
        .send("view.open", with_filter(&page.file, json!([]), "n > 2"));
    page.add(set("24", json!(["n"]), "0"));
    gate.open();
    let view = page.tab.answer(id)["view"].clone();
    let (rows, rev) = page.rows(&view);
    assert_eq!(
        (ids(&rows), rev),
        (vec!["16".to_owned(), "32".to_owned()], 1)
    );
    assert_eq!(page.counted(&view)["matched"], 2);
}

/// Nobody goes on with it, but what was counted stays right.
#[test]
fn a_stopped_count_is_put_right() {
    let gate = PassGate::new();
    let hooks = Hooks {
        pass_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let server = server(hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let chunks = pass_threads() + 6;
    let mut page = Page::new(&server, "a.jsonl", chunks_of_lines(chunks));
    let id = page
        .tab
        .send("view.open", with_filter(&page.file, json!([]), "n > 0"));
    let view = page.tab.answer(id)["view"].clone();
    gate.let_through(1);
    let before = page
        .tab
        .count_that(&view, "the first chunk", |count| count["checked"] == 8);
    assert_eq!(before["done"], false);
    page.tab.ask("cancel", json!({ "target": id }));
    page.tab.count_that(&view, "the end of the count", |count| {
        count["cancelled"] == true
    });
    // Whichever chunk it was, one of these is in it.
    let line = (4_u64 << 20) / 8;
    for chunk in 0..chunks as u64 {
        page.add(set(&(8 * chunk * line).to_string(), json!(["n"]), "0"));
    }
    let count = page
        .tab
        .count_that(&view, "the count without it", |count| count["matched"] == 7);
    assert_eq!(
        (&count["cancelled"], &count["done"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(count["checked"], 8);
}

// ------------------------------------------------------------ random histories

/// Numbers without any order, the same ones in each run.
struct Chance(u64);

impl Chance {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % below as u64) as usize
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    id: String,
    n: Value,
    state: Option<&'static str>,
}

type State = Vec<Row>;

const LINES: u64 = 60;

/// What the file has, from `{"n":100}` on: all lines are of one length.
fn first_state() -> State {
    let row = |at: u64| Row {
        id: (10 * at).to_string(),
        n: (100 + at).into(),
        state: None,
    };
    (0..LINES).map(row).collect()
}

fn content_of(state: &State) -> String {
    state
        .iter()
        .map(|row| format!("{{\"n\":{}}}\n", row.n))
        .collect()
}

/// The states of a file by their `rev`, and the way back and forward.
struct Model {
    states: BTreeMap<u64, State>,
    /// With whether the step was a "Discard all".
    done: Vec<(State, bool)>,
    undone: Vec<(State, bool)>,
    now: State,
    rev: u64,
    /// With these all changes were discarded, for the first time or once more.
    discards: Vec<u64>,
}

impl Model {
    fn new() -> Self {
        let now = first_state();
        Self {
            states: BTreeMap::from([(0, now.clone())]),
            done: Vec::new(),
            undone: Vec::new(),
            now,
            rev: 0,
            discards: Vec::new(),
        }
    }

    fn is_now(&mut self, state: State) {
        self.rev += 1;
        self.states.insert(self.rev, state.clone());
        self.now = state;
    }

    fn changed(&mut self, state: State) {
        self.done.push((self.now.clone(), false));
        self.undone.clear();
        self.is_now(state);
    }

    fn discarded(&mut self) {
        self.done.push((self.now.clone(), true));
        self.undone.clear();
        self.is_now(first_state());
        self.discards.push(self.rev);
    }

    /// Makes a random step through a page. Nothing else changes the file.
    fn step(&mut self, page: &mut Page, chance: &mut Chance, bulk_on: Option<(&Value, &Asked)>) {
        let mut next = self.now.clone();
        let alive: Vec<usize> = (0..next.len())
            .filter(|&at| next[at].state != Some("deleted"))
            .collect();
        let kind = if alive.is_empty() {
            // All are marked deleted.
            7
        } else {
            chance.next(12)
        };
        let at = alive.get(chance.next(alive.len().max(1)));
        let at = at.copied().unwrap_or_default();
        let value = |chance: &mut Chance| -> Value {
            match chance.next(8) {
                0 => json!("text"),
                _ => json!(100 + chance.next(LINES as usize)),
            }
        };
        match kind {
            0..=3 => {
                let new = value(chance);
                page.add(set(&next[at].id, json!(["n"]), &new.to_string()));
                if new == next[at].n {
                    // The core takes it all the same, or it does not. The page is told.
                    let seen = page
                        .tab
                        .ask("change.list", json!({ "file": page.file["id"] }));
                    if seen["rev"] == self.rev {
                        return;
                    }
                }
                next[at].n = new;
                next[at].state.get_or_insert("edited");
                self.changed(next);
            }
            4..=5 => {
                let new = value(chance);
                let is_top = chance.next(8) == 0;
                let after = (!is_top).then(|| next[at].id.clone());
                let answer = page.add(insert(after.as_deref(), &format!("{{\"n\":{new}}}")));
                let row = Row {
                    id: answer["id"].as_str().expect("an id").to_owned(),
                    n: new,
                    state: Some("inserted"),
                };
                next.insert(if is_top { 0 } else { at + 1 }, row);
                self.changed(next);
            }
            6 => {
                page.add(delete(&next[at].id));
                // A new one was in no file, so nothing of it stays.
                if next[at].state == Some("inserted") {
                    next.remove(at);
                } else {
                    next[at].state = Some("deleted");
                }
                self.changed(next);
            }
            7..=8 => {
                page.step("change.undo");
                if let Some((before, is_discard)) = self.done.pop() {
                    self.undone.push((self.now.clone(), is_discard));
                    self.is_now(before);
                }
            }
            9 => {
                page.step("change.redo");
                if let Some((after, is_discard)) = self.undone.pop() {
                    self.done.push((self.now.clone(), is_discard));
                    self.is_now(after);
                    if is_discard {
                        self.discards.push(self.rev);
                    }
                }
            }
            10 if chance.next(4) == 0 => {
                page.step("change.discard");
                // Whether there was something to discard, the list knows.
                let list = page
                    .tab
                    .ask("change.list", json!({ "file": page.file["id"] }));
                if list["rev"] != self.rev {
                    self.discarded();
                }
            }
            _ => {
                let Some((view, asked)) = bulk_on else {
                    return;
                };
                let new = value(chance);
                let action = match chance.next(3) {
                    0 => json!({ "op": "delete" }),
                    _ => json!({ "op": "set", "path": "n", "text": new.to_string() }),
                };
                let answer = page.add(bulk(view, action.clone()));
                let mut is_any = false;
                let is_new = |row: &Row| row.state == Some("inserted") && asked.holds(&row.n);
                if action["op"] == "delete" {
                    is_any = next.iter().any(is_new);
                    next.retain(|row| !is_new(row));
                }
                for row in &mut next {
                    if row.state == Some("deleted") || !asked.holds(&row.n) {
                        continue;
                    }
                    is_any = true;
                    if action["op"] == "delete" {
                        row.state = Some("deleted");
                    } else if row.n != new {
                        row.n = new.clone();
                        row.state.get_or_insert("edited");
                    }
                }
                assert_eq!(answer["seq"] != 0, is_any, "a change of nothing");
                if is_any {
                    self.changed(next);
                }
            }
        }
    }
}

/// A filter that the model can answer.
#[derive(Clone, Copy, Debug)]
struct Asked {
    text: &'static str,
    /// The stage above.
    within: Option<(&'static str, bool)>,
    holds: fn(Option<u64>) -> bool,
}

impl Asked {
    fn holds(&self, n: &Value) -> bool {
        (self.holds)(n.as_u64())
    }

    fn open(&self, page: &mut Page) -> Value {
        let within: Vec<Value> = self
            .within
            .iter()
            .map(|(text, rest)| json!({ "text": text, "rest": rest }))
            .collect();
        let spec = json!({ "mode": "filter", "text": self.text, "within": within });
        let fields = json!({ "file": page.file["id"], "container": [], "spec": spec });
        page.tab.ask("view.open", fields)["view"].take()
    }

    /// What it counts: matched, checked.
    fn count(&self, state: &State) -> (usize, usize) {
        let alive = state.iter().filter(|row| row.state != Some("deleted"));
        let all: Vec<bool> = alive.map(|row| self.holds(&row.n)).collect();
        (all.iter().filter(|holds| **holds).count(), all.len())
    }
}

const HIGH: Asked = Asked {
    text: "n >= 130",
    within: None,
    holds: |n| n.is_some_and(|n| n >= 130),
};

const ASKED: [Asked; 4] = [
    HIGH,
    Asked {
        text: "n < 150",
        within: Some(("n >= 110", false)),
        holds: |n| n.is_some_and(|n| (110..150).contains(&n)),
    },
    // A text is not a number, so nobody knows: it is in the rest.
    Asked {
        text: "",
        within: Some(("n >= 110", true)),
        holds: |n| n.is_none_or(|n| n < 110),
    },
    Asked {
        text: "n is integer",
        within: None,
        holds: |n| n.is_some(),
    },
];

/// Compares what a window has shown with the state that it names. `asked` is `None` for a
/// view of all records.
fn is_right(rows: &[Value], state: &State, asked: Option<&Asked>, what: &str) {
    let mut shown = Vec::new();
    for row in rows {
        let text: Value =
            serde_json::from_str(row["text"].as_str().expect("a text")).expect("JSON");
        let seen = Row {
            id: row["id"].as_str().expect("an id").to_owned(),
            n: text["n"].clone(),
            state: match row["state"].as_str() {
                None => None,
                Some("edited") => Some("edited"),
                Some("inserted") => Some("inserted"),
                Some("deleted") => Some("deleted"),
                other => panic!("{other:?}"),
            },
        };
        let is_kept = row["kept"] == true;
        if let Some(asked) = asked {
            let is_match = asked.holds(&seen.n);
            assert_eq!(is_kept, !is_match, "{what}: {seen:?}");
            assert!(
                !is_kept || seen.state != Some("deleted"),
                "{what}: {seen:?}"
            );
        } else {
            assert!(!is_kept, "{what}: {seen:?}");
        }
        // What is kept is one of the records, too, at its place.
        shown.push((seen, is_kept));
    }
    let places: Vec<usize> = shown
        .iter()
        .map(|(seen, _)| {
            let at = state.iter().position(|row| is_same(row, seen));
            at.unwrap_or_else(|| panic!("{what}: {seen:?} is not in {state:?}"))
        })
        .collect();
    assert!(
        places.is_sorted_by(|one, next| one < next),
        "{what}: {places:?}"
    );
    let shown: Vec<&Row> = shown
        .iter()
        .filter(|(_, is_kept)| !is_kept)
        .map(|(row, _)| row)
        .collect();
    let wanted: Vec<&Row> = state
        .iter()
        .filter(|row| asked.is_none_or(|asked| asked.holds(&row.n)))
        .collect();
    let missing: Vec<&&Row> = wanted
        .iter()
        .filter(|row| !shown.iter().any(|seen| seen.id == row.id))
        .collect();
    assert!(missing.is_empty(), "{what}: {missing:?} are missing");
    assert_eq!(shown.len(), wanted.len(), "{what}");
}

/// A record that was edited back to what it was may have a mark or none.
fn is_same(one: &Row, other: &Row) -> bool {
    let is_edited = |row: &Row| row.state.filter(|state| *state != "edited");
    one.id == other.id && one.n == other.n && is_edited(one) == is_edited(other)
}

/// Others for whoever looks for a rare fault: `20..40`.
fn seeds() -> std::ops::Range<u64> {
    let Ok(given) = std::env::var("BIGJSON_TEST_SEEDS") else {
        return 0..4;
    };
    let (from, to) = given.split_once("..").expect("two numbers");
    from.parse().expect("a number")..to.parse().expect("a number")
}

/// Several tabs look at a file while another one changes it. Every window, whenever it comes,
/// is that of the state which it names. When it is quiet, each view equals one that is opened
/// anew, and the counts are those of the model. What a view has listed stays listed until all
/// is discarded.
#[test]
fn windows_equal_those_of_a_new_view() {
    for seed in seeds() {
        let server = server(Hooks::default());
        let mut page = Page::new(&server, "a.jsonl", content_of(&first_state()));
        let high = HIGH.open(&mut page);
        page.counted(&high);
        let (is_over, windows) = (AtomicBool::new(false), AtomicUsize::new(0));
        let mut model = Model::new();
        let mut watchers: Vec<Page> = (0..3).map(|_| page.beside(&server)).collect();
        let seen: Vec<_> = std::thread::scope(|scope| {
            let watching: Vec<_> = watchers
                .iter_mut()
                .zip(0..)
                .map(|(watcher, number)| {
                    let (is_over, windows) = (&is_over, &windows);
                    let mut chance = Chance(100 * seed + number);
                    scope.spawn(move || watch(watcher, &mut chance, (is_over, windows)))
                })
                .collect();
            let stop = OverAtEnd(&is_over);
            let mut chance = Chance(seed);
            for step in 0..120 {
                model.step(&mut page, &mut chance, Some((&high, &HIGH)));
                // However slow the others are, they see some of the states between.
                wait_until("windows between the steps", || {
                    3 * windows.load(Ordering::Acquire) >= step
                });
            }
            drop(stop);
            let ended = watching
                .into_iter()
                .map(|one| one.join().expect("it watches"));
            ended.collect()
        });
        for (views, windows) in &seen {
            let mut listed: BTreeMap<usize, (u64, HashSet<Value>)> = BTreeMap::new();
            for (at, rows, rev, is_shown) in windows {
                let state = model.states.get(rev);
                let state = state.unwrap_or_else(|| panic!("nobody knows the state {rev}"));
                let asked = views[*at].1;
                let what = format!("seed {seed}, {rev}, {asked:?}");
                is_right(rows, state, asked.as_ref(), &what);
                let ids: HashSet<Value> = rows.iter().map(|row| row["id"].clone()).collect();
                let (since, before) = listed.get(at).cloned().unwrap_or_default();
                if *is_shown {
                    listed.insert(*at, (*rev, ids.clone()));
                }
                if (model.discards.iter()).any(|discard| (since + 1..=*rev).contains(discard)) {
                    continue;
                }
                // What is marked deleted is never only kept.
                let is_there = |id: &&Value| {
                    let row = state.iter().find(|row| row.id == **id);
                    // A new one that was gone in between has begun again.
                    let is_always = (since..=*rev)
                        .all(|rev| model.states[&rev].iter().any(|row| row.id == **id));
                    is_always && row.is_some_and(|row| row.state != Some("deleted"))
                };
                for id in before.iter().filter(is_there) {
                    assert!(ids.contains(id), "{what}: {id} was listed at {since}");
                }
            }
        }
        for (watcher, (views, _)) in watchers.iter_mut().zip(&seen) {
            for (view, asked) in views {
                let what = format!("seed {seed}, at the end, {asked:?}");
                let (rows, rev) = watcher.rows(view);
                assert_eq!(rev, model.rev);
                is_right(&rows, &model.now, asked.as_ref(), &what);
                let Some(asked) = asked else { continue };
                let anew = asked.open(watcher);
                assert_eq!(matching(rows), watcher.rows(&anew).0, "{what}");
                let of_new = watcher.counted(&anew);
                let (matched, checked) = asked.count(&model.now);
                let facts = |count: &Value| {
                    let facts = ["matched", "checked", "total", "ticks", "broken", "share"];
                    facts.map(|name| count[name].clone())
                };
                assert_eq!(
                    facts(&of_new)[..2],
                    [json!(matched), json!(checked)],
                    "{what}"
                );
                // The last count that came for the view that has followed all the steps.
                watcher.tab.settle();
                let of_view = |message: &Value| {
                    message["ev"] == "view.count" && message["view"] == view["id"]
                };
                let last = watcher
                    .tab
                    .waiting
                    .iter()
                    .rfind(|message| of_view(message))
                    .cloned();
                let mut last = last.unwrap_or(Value::Null);
                while last["done"] != true || facts(&last) != facts(&of_new) {
                    last = watcher.counted(view);
                }
            }
        }
    }
}

struct OverAtEnd<'a>(&'a AtomicBool);

impl Drop for OverAtEnd<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// Which view, what it has listed, the state, and whether a page would show it: a page drops
/// an answer that is older than the last step of which it has heard.
type Window = (usize, Vec<Value>, u64, bool);

type Watched = (Vec<(Value, Option<Asked>)>, Vec<Window>);

/// Opens one view of each kind and asks for all that they list, until the steps are over.
fn watch(
    page: &mut Page,
    chance: &mut Chance,
    (is_over, count): (&AtomicBool, &AtomicUsize),
) -> Watched {
    let mut views = vec![(page.view(json!([])), None)];
    for asked in ASKED {
        views.push((asked.open(page), Some(asked)));
    }
    let mut windows = Vec::new();
    let mut last = 0;
    while !is_over.load(Ordering::Acquire) {
        let at = chance.next(views.len());
        let (from, dir) = match chance.next(2) {
            0 => (json!({ "fraction": 0 }), 1),
            _ => (json!({ "fraction": 1 }), -1),
        };
        let (rows, rev) = page.rows_from(&views[at].0, from, dir);
        assert!(rev >= last, "{rev} after {last}");
        last = rev;
        let steps = page
            .tab
            .waiting
            .iter()
            .filter(|message| message["ev"] == "changes.updated");
        let heard = steps.filter_map(|step| step["rev"].as_u64()).max();
        // No answer names a state of which the tab has not been told.
        assert!(
            heard.is_none_or(|heard| rev <= heard),
            "{rev} and not {heard:?}"
        );
        windows.push((at, rows, rev, heard.is_none_or(|heard| rev >= heard)));
        count.fetch_add(1, Ordering::AcqRel);
    }
    (views, windows)
}

// ------------------------------------------------------------------ bulk changes

/// The set is what the count counts, so all has to be counted.
#[test]
fn a_bulk_change_needs_the_whole_count() {
    let gate = PassGate::new();
    let hooks = Hooks {
        pass_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let server = server(hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let chunks = pass_threads() + 4;
    let mut page = Page::new(&server, "a.jsonl", chunks_of_lines(chunks));
    let delete = json!({ "op": "delete" });
    let id = page
        .tab
        .send("view.open", with_filter(&page.file, json!([]), "n > 8"));
    let view = page.tab.answer(id)["view"].clone();
    gate.let_through(1);
    page.tab
        .count_that(&view, "the first chunk", |count| count["checked"] == 8);
    let refused = page.refused(bulk(&view, delete.clone()));
    assert_eq!(refused["code"], "counting");
    assert_eq!(refused["message"], "Still counting");
    // Also when nobody goes on with it.
    page.tab.ask("cancel", json!({ "target": id }));
    assert_eq!(
        page.refused(bulk(&view, delete.clone()))["code"],
        "counting"
    );
    let all = page.view(json!([]));
    assert_eq!(
        page.refused(bulk(&all, delete.clone()))["code"],
        "bad_request"
    );
    assert_eq!(page.rows(&all).1, 0, "something was changed");

    gate.open();
    let view = page.filter("n > 8");
    page.counted(&view);
    assert_eq!(page.add(bulk(&view, delete.clone()))["seq"], 1);
    page.tab
        .count_that(&view, "the count without them", |count| {
            count["matched"] == 0 && count["total"] == 8 && count["done"] == true
        });
    let (rows, rev) = page.rows(&view);
    // All of them, or as many as a window shows.
    let shown = (8 * chunks - 8).min(WINDOW_MAX_RECORDS);
    assert_eq!((rows.len(), rev), (shown, 1));
    assert!(rows.iter().all(|row| row["state"] == "deleted"));
    // Nothing is left that it could change.
    assert_eq!(page.add(bulk(&view, delete))["seq"], 0);
}

/// One tab changes the file, and another one adds a bulk change before it can know.
#[test]
fn a_view_that_is_behind_cannot_bulk() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(1_000));
    let mut other = page.beside(&server);
    page.view(json!([]));
    let view = other.filter("n <= 500");
    other.counted(&view);
    for round in 0..20_u64 {
        // One goes out of the set, and a new one comes into it.
        let id = numbered_lines(round).len().to_string();
        page.add(set(&id, json!(["n"]), "5000"));
        page.add(insert(None, "{\"n\":7}"));
        let action = json!({ "op": "set", "path": "m", "text": round.to_string() });
        // The bulk change before it can still be looked at.
        let fields = json!({ "file": other.file["id"], "change": bulk(&view, action) });
        loop {
            let id = other.tab.send("change.add", fields.clone());
            let answer = other.tab.answer(id);
            if answer["code"] != "counting" {
                assert!(
                    answer["seq"].as_u64().is_some_and(|seq| seq > 0),
                    "{answer}"
                );
                break;
            }
            other.counted(&view);
        }
        let list = other
            .tab
            .ask("change.list", json!({ "file": other.file["id"] }));
        let changes = list["changes"].as_array().expect("a list");
        let last = &changes[changes.len() - 1];
        assert_eq!(
            (&last["kind"], &last["count"]),
            (&json!("bulk"), &json!(500))
        );
    }
    let last = |count: &Value| count["done"] == true && count["total"] == 1_020;
    assert_eq!(
        other.tab.count_that(&view, "the last count", last)["matched"],
        500
    );
    let (rows, rev) = other.rows(&view);
    assert_eq!(rev, 60);
    assert_eq!(rows[0]["text"], "{\"n\":7,\"m\":19}");
}

/// What the list says of it, and what no page sends.
#[test]
fn a_bulk_change_says_where() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(20));
    let within = json!([{ "text": "n > 4", "rest": true }]);
    let spec = json!({ "mode": "filter", "text": " n > 2 ", "within": within });
    let fields = json!({ "file": page.file["id"], "container": [], "spec": spec });
    let view = page.tab.ask("view.open", fields)["view"].take();
    page.counted(&view);
    let action = json!({ "op": "rename", "path": "n", "to": "k" });
    page.add(bulk(&view, action.clone()));
    let list = page
        .tab
        .ask("change.list", json!({ "file": page.file["id"] }));
    let change = &list["changes"][0];
    assert_eq!((&change["where"], &change["action"]), (&spec, &action));
    assert_eq!(
        (&change["count"], &change["container"]),
        (&json!(2), &json!([]))
    );

    let view = page.filter("n > 9");
    page.counted(&view);
    let long = "k".repeat((1 << 20) + 1);
    let deep = "a.".repeat(500_000) + "a";
    let set = |path: &str, text: &str| json!({ "op": "set", "path": path, "text": text });
    for (action, code) in [
        (set("n ==", "1"), "change_refused"),
        (set("n", "{"), "change_refused"),
        (set("n", &format!("\"{long}\"")), "too_large"),
        (json!({ "op": "remove", "path": long }), "too_large"),
        (
            json!({ "op": "rename", "path": "n", "to": long }),
            "too_large",
        ),
    ] {
        let error = page.refused(bulk(&view, action));
        let message = error["message"].as_str().expect("a sentence");
        assert_eq!(
            error["code"],
            code,
            "{}",
            &message[..message.len().min(200)]
        );
        assert!(message.len() < 1_000);
    }
    // It ends, whatever it says.
    page.tab.send(
        "change.add",
        json!({
            "file": page.file["id"], "change": bulk(&view, json!({ "op": "remove", "path": deep })),
        }),
    );
    page.tab.settle();
    assert_eq!(page.rows(&view).0.len(), 11);
}

/// A number from what the system knows of a program.
#[cfg(target_os = "linux")]
fn system_number(program: &Program, file: &str, name: &str) -> u64 {
    let path = format!("/proc/{}/{file}", program.child.borrow().id());
    let facts = std::fs::read_to_string(path).expect("it runs");
    let line = facts.lines().find_map(|line| line.strip_prefix(name));
    let number = line.expect("the fact").split_whitespace().next();
    number.expect("a number").parse().expect("a number")
}

/// The program with a file of a million lines of 32 bytes, `{"n":1}` with blanks behind it.
#[cfg(target_os = "linux")]
fn with_a_million_lines() -> (Program, Page) {
    let place = Place::new();
    let line = format!("{:<31}\n", "{\"n\":1}");
    let path = place.write("a.jsonl", line.repeat(LINES_OF_MILLION as usize));
    let program = Program::start(place, &[]);
    let (mut tab, _) = program.greeted_tab();
    // One count of them takes long in a debug build, and longer beside other tests.
    tab.patience = 5 * support::PATIENCE;
    let file = tab.open(&path);
    tab.indexed(&file);
    (program, Page { tab, file })
}

#[cfg(target_os = "linux")]
const LINES_OF_MILLION: u64 = 1_000_000;

/// **Acceptance 3**, without the save. In the program itself, so that nothing but it is
/// measured.
#[cfg(target_os = "linux")]
#[test]
fn a_million_records_change_at_once() {
    const LINES: u64 = LINES_OF_MILLION;
    let (program, mut page) = with_a_million_lines();
    let view = page.filter("n > 0");
    assert_eq!(page.counted_at_last(&view)["matched"], LINES);
    let before = system_number(&program, "status", "VmRSS:") << 10;
    let counts = |page: &mut Page, matched: u64| {
        let count = page.counted_at_last(&view);
        let seen = [
            &count["matched"],
            &count["checked"],
            &count["total"],
            &count["skipped"],
        ];
        assert_eq!(
            seen,
            [&json!(matched), &json!(LINES), &json!(LINES), &json!(0)]
        );
    };
    page.add(bulk(
        &view,
        json!({ "op": "set", "path": "n", "text": "0" }),
    ));
    counts(&mut page, 0);
    // All of them were listed, and stay.
    let rows = page.rows(&view).0;
    assert_eq!(rows.len(), 200);
    assert!(
        rows.iter()
            .all(|row| row["kept"] == true && row["text"] == "{\"n\":0}")
    );
    page.step("change.undo");
    counts(&mut page, LINES);
    page.step("change.redo");
    counts(&mut page, 0);
    page.tab.ask(
        "change.revert",
        json!({ "file": page.file["id"], "seq": 1 }),
    );
    counts(&mut page, LINES);
    // The most that it ever had, also between two looks.
    let most = system_number(&program, "status", "VmHWM:") << 10;
    let more = most.saturating_sub(before);
    println!("{} MiB more", more >> 20);
    // Each thread keeps what it needs for a chunk of the file, on a computer with many cores
    // as well.
    let most_allowed = 100.max(16 * pass_threads() as u64) << 20;
    assert!(more < most_allowed, "{more} bytes more");
}

/// However many records are touched, one edit is one record for each view.
#[cfg(target_os = "linux")]
#[test]
fn one_edit_after_a_bulk_change() {
    let (program, mut page) = with_a_million_lines();
    // One that is not in the set, and can be edited.
    page.view(json!([]));
    page.add(set("0", json!(["n"]), "0"));
    let views = ["n > 0", "n < 5", "n == 1", "n != 7"].map(|text| {
        let view = page.filter(text);
        page.counted_at_last(&view);
        view
    });
    // To mark records deleted takes no look at them, so this is quick.
    page.add(bulk(&views[0], json!({ "op": "delete" })));
    for view in &views {
        let last = |count: &Value| count["done"] == true && count["total"] == 1;
        late_count_that(&mut page.tab, view, last);
    }
    page.tab.settle();
    let read = || system_number(&program, "io", "rchar:");
    let mut least = u64::MAX;
    for n in 0..4 {
        page.tab.waiting.clear();
        let before = read();
        page.add(set("0", json!(["n"]), &(100 + n).to_string()));
        for _ in &views {
            let count = page.tab.event("view.count");
            assert_eq!((&count["done"], &count["total"]), (&json!(true), &json!(1)));
        }
        least = least.min(read() - before);
    }
    println!("{least} bytes read");
    // Lines are read in pieces of half a megabyte, and the file has 32.
    assert!(least < 6 << 20, "{least} bytes for one edit");
}

/// Bulk changes, single ones on top of them, undo and discard: after each step the count of
/// each view is that of a model, and each set is what was counted.
#[test]
fn bulk_changes_count_what_a_model_counts() {
    for seed in seeds().step_by(2) {
        let server = server(Hooks::default());
        let mut page = Page::new(&server, "a.jsonl", content_of(&first_state()));
        let views = ASKED.map(|asked| (asked.open(&mut page), asked));
        // What the page knows last of each view.
        let mut last = views.each_ref().map(|(view, _)| page.counted(view));
        let (mut model, mut chance) = (Model::new(), Chance(seed + 50));
        for step in 0..50 {
            let (view, asked) = &views[chance.next(views.len())];
            model.step(&mut page, &mut chance, Some((view, asked)));
            for ((view, asked), last) in views.iter().zip(&mut last) {
                let (rows, rev) = page.rows(view);
                assert_eq!(rev, model.rev);
                is_right(
                    &rows,
                    &model.now,
                    Some(asked),
                    &format!("seed {seed}, {step}"),
                );
                let (matched, checked) = asked.count(&model.now);
                let wanted = [json!(matched), json!(checked), json!(checked), json!(true)];
                let is_it = |count: &Value| {
                    ["matched", "checked", "total", "done"].map(|name| count[name].clone())
                        == wanted
                };
                page.tab.settle();
                let is_of_view = |message: &Value| {
                    message["ev"] == "view.count" && message["view"] == view["id"]
                };
                while page.tab.waiting.iter().any(is_of_view) {
                    *last = page.tab.next_that("a count", is_of_view);
                }
                if !is_it(last) {
                    let what = format!("seed {seed}, {step}: {asked:?} with {wanted:?}");
                    *last = page.tab.count_that(view, &what, is_it);
                }
            }
        }
    }
}

// ------------------------------------------------------------------ many steps, many tabs

/// Somebody holds the key for undo while a large file is counted. Each step alone would begin
/// the chunks in work anew.
#[test]
fn a_burst_of_steps_starves_no_count() {
    let server = server(Hooks::default());
    // A chunk takes longer than the time between two steps.
    let line = format!(
        "{{\"n\":1,\"text\":\"{}\"}}\n",
        "something to read ".repeat(20)
    );
    let chunks = 3 * pass_threads();
    let content = line.repeat(chunks * (4 << 20) / line.len());
    let mut page = Page::new(&server, "a.jsonl", content);
    let mut other = page.beside(&server);
    page.view(json!([]));
    let view = other.filter("text matches /(some|any)thing .*read/ and n > 0");
    let is_done = AtomicBool::new(false);
    let steps = std::thread::scope(|scope| {
        let stepping = scope.spawn(|| {
            let mut steps = 0_u64;
            // The last one comes behind the whole count, so that one more count is told.
            let mut is_last = false;
            while !is_last {
                is_last = steps >= 1_000 && is_done.load(Ordering::Acquire);
                let op = match steps {
                    0 => None,
                    n if n % 2 == 1 => Some("change.undo"),
                    _ => Some("change.redo"),
                };
                match op {
                    None => drop(page.add(set("0", json!(["n"]), "0"))),
                    Some(op) => page.step(op),
                }
                steps += 1;
                page.tab.waiting.clear();
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            steps
        });
        let stop = OverAtEnd(&is_done);
        // While the steps go on. What is counted is not lost with a step.
        let last = std::cell::Cell::new(0);
        let begun = std::time::Instant::now();
        other.tab.count_that(&view, "the whole count", |count| {
            let checked = count["checked"].as_u64().expect("a number");
            assert!(
                begun.elapsed() < 3 * support::PATIENCE,
                "it gets nowhere: {checked}"
            );
            assert!(checked >= last.replace(checked), "{count}");
            count["checked"] == count["total"]
        });
        drop(stop);
        stepping.join().expect("the steps")
    });
    let count = other.counted(&view);
    assert_eq!(count["checked"], count["total"]);
    // The last one is right, and names the last state.
    let (rows, rev) = other.rows(&view);
    assert_eq!(rev, steps);
    let is_edited = rows[0]["state"] == "edited";
    assert_eq!(is_edited, steps % 2 == 1, "{}", rows[0]);
}

/// The steps come without a pause, so no count is ever that of the newest state. All the same
/// the page sees that something goes on.
#[test]
fn a_count_is_told_between_steps() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(100));
    let mut other = page.beside(&server);
    page.view(json!([]));
    let view = other.filter("n > 0");
    other.counted(&view);
    let is_over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            page.add(set("0", json!(["n"]), "0"));
            while !is_over.load(Ordering::Acquire) {
                page.step("change.undo");
                page.step("change.redo");
                page.tab.waiting.clear();
            }
        });
        let _over = OverAtEnd(&is_over);
        for _ in 0..2 {
            other
                .tab
                .count_that(&view, "a count between the steps", |_| true);
        }
    });
    page.add(delete("8"));
    let count = other.tab.count_that(&view, "the last count", |count| {
        count["done"] == true && count["total"] == 99
    });
    assert_eq!(count["matched"], 98);
}

/// 250 tabs have a view each, and 100 steps come in a row. Meanwhile views are closed and
/// opened. Every view that is left comes to the last state, and the passes keep nothing.
#[test]
fn hostile_views() {
    const TABS: usize = 250;
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(2_000));
    page.view(json!([]));
    let mut tabs: Vec<(Page, Value)> = (0..TABS)
        .map(|number| {
            let mut other = page.beside(&server);
            // Ten different filters.
            let view = other.filter(&format!("n > {}", number % 10));
            (other, view)
        })
        .collect();
    for step in 0..100_usize {
        let id = numbered_lines(step as u64 % 50).len().to_string();
        page.add(set(&id, json!(["n"]), &(step % 7).to_string()));
        let (other, view) = &mut tabs[(7 * step) % TABS];
        // Its answer is not waited for: the next step comes meanwhile.
        other.tab.send("view.close", json!({ "view": view["id"] }));
        let filter = with_filter(&other.file, json!([]), &format!("n > {}", step % 10));
        let id = other.tab.send("view.open", filter);
        if step % 3 == 0 {
            other.tab.send("cancel", json!({ "target": id }));
        }
        let id = other
            .tab
            .send("view.open", with_filter(&other.file, json!([]), "n > 3"));
        *view = json!({ "open": id });
    }
    for (other, view) in &mut tabs {
        if let Some(id) = view["open"].as_u64() {
            *view = other.tab.answer(id)["view"].clone();
        }
        let (rows, rev) = other.rows(view);
        assert_eq!((rows.len(), rev), (200, 100));
        let last = other.tab.count_that(view, "the last count", |count| {
            count["done"] == true && count["total"] == 2_000 && count["checked"] == 2_000
        });
        assert!(
            last["matched"]
                .as_u64()
                .is_some_and(|matched| matched > 1_900),
            "{last}"
        );
    }
    drop(tabs);
    wait_until("the end of the passes", || {
        load(server.running()).passes == 0
    });
}

/// Tabs change a file, look at it, open and close views and the file itself, all at once.
/// Every request has its answer.
#[test]
fn nothing_hangs() {
    for seed in 0..3 {
        let server = server(Hooks::default());
        let mut first = Page::new(&server, "a.jsonl", numbered_lines(300));
        let path = server.write("a.jsonl", numbered_lines(300));
        first.view(json!([]));
        let mut tabs: Vec<Page> = (0..8).map(|_| first.beside(&server)).collect();
        std::thread::scope(|scope| {
            for (page, number) in tabs.iter_mut().zip(0..) {
                let path = &path;
                scope.spawn(move || {
                    let mut chance = Chance(1_000 * seed + number);
                    let mut views: Vec<Value> = Vec::new();
                    for _ in 0..80 {
                        anything(page, &mut views, &mut chance, path);
                    }
                    page.tab.settle();
                });
            }
        });
        drop(tabs);
        // And nothing is left at work.
        wait_until("the end of the passes", || {
            load(server.running()).passes == 0
        });
    }
}

/// Sends some requests at once, and waits for all answers. They may be errors.
fn anything(page: &mut Page, views: &mut Vec<Value>, chance: &mut Chance, path: &str) {
    let mut sent = Vec::new();
    let file = page.file["id"].clone();
    for _ in 0..=chance.next(4) {
        let view = views
            .get(chance.next(views.len().max(1)))
            .cloned()
            .unwrap_or(json!({ "id": 0 }));
        let id = numbered_lines(chance.next(300) as u64).len().to_string();
        let change = match chance.next(4) {
            0 => insert(Some(&id), "{\"n\":5}"),
            1 => delete(&id),
            2 => bulk(&view, json!({ "op": "set", "path": "n", "text": "7" })),
            _ => set(&id, json!(["n"]), &chance.next(300).to_string()),
        };
        let of_file = json!({ "file": file });
        let (op, fields) = match chance.next(24) {
            0..=5 => ("change.add", json!({ "file": file, "change": change })),
            6..=7 => ("change.undo", of_file),
            8 => ("change.redo", of_file),
            9 => ("change.discard", of_file),
            10..=14 => {
                let from = json!({ "fraction": chance.next(3) as f64 / 2.0 });
                ("view.window", window(&view, from, 1, 200))
            }
            15..=18 => {
                let text = format!("n > {}", chance.next(4));
                ("view.open", with_filter(&page.file, json!([]), &text))
            }
            19..=20 => ("view.close", json!({ "view": view["id"] })),
            21 => (
                "cancel",
                json!({ "target": sent.last().copied().unwrap_or(1) }),
            ),
            22 => (
                "file.reload",
                json!({ "file": file, "drop": chance.next(400) }),
            ),
            _ => ("file.open", json!({ "path": path })),
        };
        sent.push(page.tab.send(op, fields));
    }
    for id in sent {
        let mut answer = page.tab.answer(id);
        if answer["view"].is_object() {
            views.push(answer["view"].clone());
        }
        while answer["end"] == "pending" {
            answer = page.tab.late(id);
        }
    }
    page.tab.waiting.clear();
}
