//! What runs while a save puts the new file in the place of the old one: counts, exports,
//! previews and profiles (design spec, sections 7, 10 and 11).

mod support;

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bigjson::server::testing::{Clock, Gate, Hooks, PassGate, running_previews};
use bigjson_core::cancel::Cancel;
use bigjson_core::profile::{Profile, profile};
use serde_json::{Value, json};
use support::server::{
    LINES_PER_CHUNK, OpenAtEnd, OpenPassesAtEnd, Place, Server, chunks_of_lines, numbered_lines,
    wait_until,
};
use support::tab::{Tab, each};

/// The time of a preview.
const TIME: Duration = Duration::from_secs(2);

/// Both ways to save: in its place, and under another name.
const WAYS: [&str; 2] = ["save", "save.as"];

fn server(hooks: Hooks) -> Server {
    let hooks = Hooks {
        no_watcher: true,
        ..hooks
    };
    Place::new().start_with(&[], hooks)
}

fn add(tab: &mut Tab, file: &Value, change: Value) {
    let fields = json!({ "file": file["id"], "change": change });
    tab.ask("change.add", fields);
}

fn set(id: &str, name: &str, text: &str) -> Value {
    json!({ "kind": "set", "container": [], "id": id, "path": [name], "text": text })
}

/// The first record, as a whole.
fn first(text: &str) -> Value {
    json!({ "kind": "replace", "container": [], "id": "0", "text": text })
}

fn bulk(view: &Value, action: &Value) -> Value {
    json!({ "kind": "bulk", "view": view["id"], "action": action })
}

fn send_save(server: &Server, tab: &mut Tab, file: &Value, way: &str) -> u64 {
    let mut fields = json!({ "file": file["id"] });
    if way == "save.as" {
        fields["path"] = json!(server.path("new.jsonl"));
        fields["overwrite"] = false.into();
    }
    tab.send(way, fields)
}

fn save(server: &Server, tab: &mut Tab, file: &Value, way: &str) {
    let id = send_save(server, tab, file, way);
    let answer = tab.answer(id);
    assert_eq!(answer.get("ev"), None, "{way}: {answer}");
}

fn saved_name(way: &str) -> &'static str {
    if way == "save" {
        "a.jsonl"
    } else {
        "new.jsonl"
    }
}

fn read(server: &Server, name: &str) -> String {
    fs::read_to_string(server.path(name)).expect("a file")
}

/// The list of changes is empty, and the file is the saved one.
fn is_saved(tab: &mut Tab, file: &Value, way: &str) {
    let list = tab.ask("change.list", json!({ "file": file["id"] }));
    assert_eq!(list["changes"], json!([]), "{way}");
    let hello = tab.ask("hello", json!({}));
    let known = &hello["files"][0];
    assert_eq!(
        (&known["id"], &known["name"], &known["pending"]),
        (&file["id"], &json!(saved_name(way)), &json!(0))
    );
}

/// The names of the fields that `profile.get` gives.
fn fields_of(tab: &mut Tab, file: &Value) -> Vec<Value> {
    let profile = tab.ask(
        "profile.get",
        json!({ "file": file["id"], "container": [] }),
    );
    let fields = profile["fields"].as_array().expect("a list");
    fields.iter().map(|field| field["path"].clone()).collect()
}

fn samples_before(answer: &Value) -> Vec<Value> {
    let all = answer["samples"].as_array().expect("a list");
    all.iter().map(|one| one["before"].clone()).collect()
}

// --------------------------------------------------------------- windows and counts

/// Both tabs count when the file is swapped. The counts of the old file end with their views,
/// and those of the saved one are right.
#[test]
fn a_view_that_counts_while_the_file_is_swapped() {
    const CHUNKS: usize = 6;
    for way in WAYS {
        let gate = PassGate::new();
        let server = server(Hooks {
            pass_gate: Some(gate.clone()),
            profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
            ..Hooks::default()
        });
        let _open = OpenPassesAtEnd(gate.clone());
        let path = server.write("a.jsonl", chunks_of_lines(CHUNKS));
        let mut tabs = [server.tab(), server.tab()];
        let file = tabs[0].open(&path);
        tabs[0].indexed(&file);
        let all = CHUNKS * LINES_PER_CHUNK;
        let filter = format!("n > {}", all - 1);
        let old = tabs.each_mut().map(|tab| tab.filter(&file, &filter));
        // The first record comes into the set, and one more is behind it.
        add(&mut tabs[0], &file, set("0", "n", &(all + 1).to_string()));
        let new = json!({ "kind": "insert", "container": [], "after": "0",
            "text": format!("{{\"n\":{}}}", all + 2) });
        add(&mut tabs[0], &file, new);
        wait_until("a count", || gate.waiting() > 0);
        gate.let_through(1);
        wait_until("a part of it", || gate.read() == 1);

        save(&server, &mut tabs[0], &file, way);
        for (tab, old) in tabs.iter_mut().zip(&old) {
            tab.next_that("the end of the save", |message| {
                message["ev"] == "save.progress" && message["done"] == true
            });
            tab.waiting.clear();
            let window = json!({ "view": old["id"], "from": { "fraction": 0 }, "dir": 1,
                "count": 9, "inclusive": true });
            assert_eq!(tab.refused("view.window", window), "not_open", "{way}");
        }
        gate.open();
        for (tab, old) in tabs.iter_mut().zip(&old) {
            is_saved(tab, &file, way);
            let view = tab.filter(&file, &filter);
            let count = tab.counted(&view);
            assert_eq!(
                (&count["matched"], &count["total"]),
                (&json!(3), &json!(all + 1)),
                "{way}: {count}"
            );
            let rows = tab.window(&view, json!({ "fraction": 0 }), 1, 9);
            assert_eq!(each(&rows, "text").len(), 3, "{way}: {rows}");
            let late =
                |message: &Value| message["ev"] == "view.count" && message["view"] == old["id"];
            assert!(
                !tab.waiting.iter().any(late),
                "{way}: a count of the old file"
            );
            let whole = tab.view(&file);
            let rows = tab.window(&whole, json!({ "fraction": 0 }), 1, 2);
            let states = each(&rows, "state");
            assert_eq!(states, [Value::Null, Value::Null], "{way}");
        }
    }
}

// ------------------------------------------------------------------------- exports

/// One has its records from a filter that is still tested when the file is swapped, and one
/// makes a table whose columns are looked for then. Both write the state of their beginning,
/// also the changes that were undone before the save.
#[test]
fn an_export_with_changes_goes_on_over_a_save() {
    for way in WAYS {
        let (gate, sample) = (PassGate::new(), Gate::new());
        let hold = sample.clone();
        let server = server(Hooks {
            pass_gate: Some(gate.clone()),
            // As it reads the file, without the changes.
            profile: Some(Arc::new(move |container, cancel| {
                hold.wait(cancel);
                profile(container, cancel)
            })),
            ..Hooks::default()
        });
        let _open = (OpenPassesAtEnd(gate.clone()), OpenAtEnd(sample.clone()));
        let path = server.write("a.jsonl", numbered_lines(9));
        let mut tab = server.tab();
        let file = tab.open(&path);
        tab.indexed(&file);
        let all = tab.view(&file);
        add(&mut tab, &file, set("0", "n", "70"));
        add(
            &mut tab,
            &file,
            json!({ "kind": "delete", "container": [], "id": "56" }),
        );
        let new = json!({ "kind": "insert", "container": [], "after": "64", "text": "{\"n\":80}" });
        add(&mut tab, &file, new);
        let some = tab.filter(&file, "n > 5");
        let to = |view: &Value, format: &str| {
            let path = server.path(&format!("out.{format}"));
            json!({ "view": view["id"], "format": format, "path": path })
        };
        let lines = tab.send("export", to(&some, "jsonl"));
        let table = tab.send("export", to(&all, "csv"));
        wait_until("the filter", || gate.waiting() > 0);
        wait_until("the sample of the file, and that of the table", || {
            sample.waiting() == 2
        });
        // They know nothing of what comes now.
        tab.ask("change.undo", json!({ "file": file["id"] }));
        add(&mut tab, &file, set("8", "n", "90"));
        save(&server, &mut tab, &file, way);
        let old: String = [70, 90, 3, 4, 5, 6, 7, 9]
            .map(|n| format!("{{\"n\":{n}}}\n"))
            .concat();
        assert_eq!(read(&server, saved_name(way)), old);
        // One more on the saved file.
        tab.view(&file);
        add(&mut tab, &file, set("0", "n", "1000"));
        gate.open();
        sample.open();
        let answer = tab.answer(lines);
        assert_eq!(answer["records"], 5, "{way}: {answer}");
        let written = [70, 6, 7, 9, 80].map(|n| format!("{{\"n\":{n}}}\n"));
        assert_eq!(read(&server, "out.jsonl"), written.concat(), "{way}");
        let answer = tab.answer(table);
        assert_eq!(answer["records"], 9, "{way}: {answer}");
        assert_eq!(
            read(&server, "out.csv"),
            "n\r\n70\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n9\r\n80\r\n",
            "{way}"
        );
    }
}

// ------------------------------------------------------------------------ previews

/// Both previews hang at a record when the file is swapped. They are refused at once, and what
/// they had begun is told to nobody. The next ones are of the saved file.
#[test]
fn a_preview_over_a_save_is_refused() {
    for way in WAYS {
        let gate = PassGate::new();
        let server = server(Hooks {
            preview_gate: Some(gate.clone()),
            clock: Some(Clock::new()),
            profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
            ..Hooks::default()
        });
        let _open = OpenPassesAtEnd(gate.clone());
        let path = server.write("a.jsonl", numbered_lines(9));
        let mut tabs = [server.tab(), server.tab()];
        let file = tabs[0].open(&path);
        tabs[0].indexed(&file);
        let action = json!({ "op": "remove", "path": "n" });
        let ask = |tab: &mut Tab, view: &Value, op: &str| {
            let fields = if op == "bulk.preview" {
                json!({ "view": view["id"], "action": action })
            } else {
                json!({ "view": view["id"], "format": "jsonl", "query": "$" })
            };
            tab.send(op, fields)
        };
        let ops = ["bulk.preview", "export.preview"];
        let views = tabs.each_mut().map(|tab| {
            let view = tab.filter(&file, "n > 0");
            tab.counted(&view);
            view
        });
        add(&mut tabs[0], &file, set("0", "n", "50"));
        let mut asked = Vec::new();
        for ((tab, view), op) in tabs.iter_mut().zip(&views).zip(ops) {
            asked.push(ask(tab, view, op));
        }
        wait_until("both", || gate.waiting() == 2);
        gate.let_through(2);
        wait_until("their next records", || {
            gate.read() == 2 && gate.waiting() == 2
        });
        save(&server, &mut tabs[0], &file, way);
        for (tab, id) in tabs.iter_mut().zip(&asked) {
            assert_eq!(tab.answer(*id)["code"], "not_open", "{way}");
        }
        gate.open();
        wait_until("the end of their threads", || {
            running_previews(server.running()) == 0
        });
        for ((tab, view), op) in tabs.iter_mut().zip(&views).zip(ops) {
            let id = ask(tab, view, op);
            assert_eq!(tab.answer(id)["code"], "not_open", "{way}");
            let view = tab.filter(&file, "n > 0");
            tab.counted(&view);
            let id = ask(tab, &view, op);
            let answer = tab.answer(id);
            if op == "bulk.preview" {
                assert_eq!(samples_before(&answer), ["50", "2", "3"], "{way}");
                assert_eq!(answer["count"], 9, "{way}");
            } else {
                let text = answer["text"].as_str().expect("a text");
                assert!(text.starts_with("{\"n\":50}\n{\"n\":2}\n"), "{way}: {text}");
            }
        }
    }
}

/// Previews are asked without a pause while the file is swapped: each is of one state, or says
/// that its list is gone. The old file has the name of the new one for a moment before that.
#[test]
fn a_preview_beside_a_save_is_of_one_state() {
    let renamed = Gate::new();
    let hold = renamed.clone();
    let server = server(Hooks {
        swap: Some(Arc::new(move |is_done| {
            if !is_done {
                hold.wait(&Cancel::new());
            }
        })),
        profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
        ..Hooks::default()
    });
    let _open = OpenAtEnd(renamed.clone());
    let content: String = (0..400)
        .map(|n| format!("{{\"n\":{n},\"k\":0}}\n"))
        .collect();
    let path = server.write("a.jsonl", content);
    let (mut tab, mut other) = (server.tab(), server.tab());
    let file = tab.open(&path);
    tab.indexed(&file);
    for round in 1..=12 {
        let view = tab.filter(&file, "n > 300");
        tab.counted(&view);
        let all = other.filter(&file, "n >= 0");
        other.counted(&all);
        add(
            &mut other,
            &file,
            bulk(
                &all,
                &json!({ "op": "set", "path": "k", "text": round.to_string() }),
            ),
        );
        let action = json!({ "op": "set", "path": "k", "text": "-1" });
        let bulk = json!({ "view": view["id"], "action": action });
        let text = json!({ "view": view["id"], "format": "jsonl", "query": "$.map(r => r.k)" });
        let check = |answer: &Value, may_be_gone: bool| {
            if answer["ev"] == "error" {
                assert!(may_be_gone, "{round}: {answer}");
                assert_eq!(answer["code"], "not_open", "{answer}");
                return;
            }
            // Every record has the value of the last step.
            let values = if answer.get("samples").is_some() {
                assert_eq!(answer["count"], 99, "{answer}");
                samples_before(answer)
            } else {
                let text = answer["text"].as_str().expect("a text");
                text.lines().map(Value::from).collect()
            };
            assert!(!values.is_empty(), "{round}: {answer}");
            let expected = json!(round.to_string());
            assert!(values.iter().all(|value| *value == expected), "{answer}");
        };
        renamed.close();
        let save = send_save(&server, &mut other, &file, "save");
        wait_until("the new name", || renamed.waiting() == 1);
        for (op, fields) in [("bulk.preview", &bulk), ("export.preview", &text)] {
            let id = tab.send(op, fields.clone());
            check(&tab.answer(id), false);
        }
        let op = ["bulk.preview", "export.preview"][round % 2];
        let fields = if round % 2 == 0 { &bulk } else { &text };
        let id = tab.send(op, fields.clone());
        renamed.open();
        check(&tab.answer(id), true);
        assert_eq!(other.answer(save).get("ev"), None);
        // Nobody was told that the file is another one on the disk.
        let list = tab.ask("hello", json!({}));
        assert_eq!(list["files"][0].get("disk"), None, "{list}");
    }
}

// ------------------------------------------------------------------------ profiles

/// The fields and the columns are those of the saved file: one was renamed, one is new, and
/// what is changed after the save counts, too.
#[test]
fn the_fields_after_a_save_are_those_of_the_saved_file() {
    for way in WAYS {
        let server = server(Hooks::default());
        let content: String = (1..=5)
            .map(|n| format!("{{\"a\":{n},\"b\":0}}\n"))
            .collect();
        let path = server.write("a.jsonl", content);
        let mut tab = server.tab();
        let file = tab.open(&path);
        tab.indexed(&file);
        assert_eq!(fields_of(&mut tab, &file), ["a", "b"]);
        let view = tab.filter(&file, "a > 0");
        tab.counted(&view);
        add(
            &mut tab,
            &file,
            bulk(&view, &json!({ "op": "rename", "path": "b", "to": "c" })),
        );
        add(&mut tab, &file, first("{\"a\":1,\"c\":0,\"d\":1}"));
        save(&server, &mut tab, &file, way);
        assert_eq!(fields_of(&mut tab, &file), ["a", "c", "d"], "{way}");
        let columns = |tab: &mut Tab| {
            let view = tab.view(&file);
            let fields = json!({ "view": view["id"], "format": "csv" });
            let answer = tab.ask("export.preview", fields);
            let text = answer["text"].as_str().expect("a text").to_owned();
            text.lines().next().expect("the names").to_owned()
        };
        assert_eq!(columns(&mut tab), "a,c,d", "{way}");
        // The steps of the saved file are counted on from there, and none is taken for one of
        // the old file.
        let view = tab.view(&file);
        let window = tab.window(&view, json!({ "fraction": 0 }), 1, 1);
        assert_eq!(
            each(&window, "text"),
            ["{\"a\":1,\"c\":0,\"d\":1}"],
            "{way}"
        );
        add(&mut tab, &file, first("{\"a\":1,\"c\":0,\"d\":1,\"e\":1}"));
        assert_eq!(columns(&mut tab), "a,c,d,e", "{way}");
        tab.ask("change.undo", json!({ "file": file["id"] }));
        assert_eq!(columns(&mut tab), "a,c,d", "{way}");
        // A bulk change of the saved file is a reason to take its profile again.
        let view = tab.filter(&file, "a > 0");
        tab.counted(&view);
        let action = json!({ "op": "rename", "path": "c", "to": "x" });
        add(&mut tab, &file, bulk(&view, &action));
        let tab = std::cell::RefCell::new(tab);
        wait_until("its new field", || {
            fields_of(&mut tab.borrow_mut(), &file) == ["a", "x", "d"]
        });
    }
}

/// The preview of a table has given up, and its sample is still being taken when the file is
/// swapped. The save does not wait for it, what comes of it reaches nobody, and it ends when
/// nobody holds the old file any more.
#[test]
fn a_sample_of_the_old_file_holds_no_save_up() {
    for way in WAYS {
        let (gate, clock) = (Gate::new(), Clock::new());
        let begun = Arc::new(AtomicUsize::new(0));
        let (hold, count) = (gate.clone(), Arc::clone(&begun));
        let server = server(Hooks {
            clock: Some(clock.clone()),
            profile: Some(Arc::new(move |container, cancel| {
                // The first is that of the file, the second that of the table.
                if count.fetch_add(1, Ordering::SeqCst) == 1 {
                    hold.wait(cancel);
                }
                profile(container, cancel)
            })),
            ..Hooks::default()
        });
        let _open = OpenAtEnd(gate.clone());
        let path = server.write("a.jsonl", "{\"a\":1}\n{\"a\":2}\n");
        let mut tab = server.tab();
        let file = tab.open(&path);
        tab.indexed(&file);
        assert_eq!(fields_of(&mut tab, &file), ["a"]);
        let view = tab.view(&file);
        add(&mut tab, &file, first("{\"a\":1,\"b\":1}"));
        let table = |view: &Value| json!({ "view": view["id"], "format": "csv" });
        let id = tab.send("export.preview", table(&view));
        wait_until("the sample", || gate.waiting() == 1);
        clock.advance(TIME);
        assert_eq!(tab.answer(id)["end"], "time", "{way}");
        assert_eq!(gate.waiting(), 1);
        save(&server, &mut tab, &file, way);
        // After a Save as nobody holds the old file, so its sample can have ended by now.
        if way == "save" {
            assert_eq!(gate.waiting(), 1, "it was waited for");
        }
        assert_eq!(fields_of(&mut tab, &file), ["a", "b"], "{way}");
        let view = tab.view(&file);
        let answer = tab.ask("export.preview", table(&view));
        assert_eq!(answer["text"], "a,b\r\n1,1\r\n2,\r\n", "{way}");
        if way == "save" {
            // The old file is looked at once more. After a Save as nobody holds it.
            wait_until("the last look", || clock.is_awaited());
            clock.advance(Duration::from_secs(10));
        }
        wait_until("the end of the sample", || gate.waiting() == 0);
        assert_eq!(fields_of(&mut tab, &file), ["a", "b"], "{way}");
    }
}
