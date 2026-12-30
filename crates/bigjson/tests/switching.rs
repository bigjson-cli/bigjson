//! Sessions in the page: the list of them, switching, and a session from open files
//! (design spec, section 14a).

mod support;

use std::fs;
use std::io::{PipeWriter, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bigjson::browse::shown_path;
use bigjson::server::testing::{
    Clock, Gate, Hooks, PassGate, PipedInput, indexed_chunks, lists_at_work, lists_in_use,
};
use bigjson_core::cancel::Cancel;
use bigjson_core::save::{SaveStep, SaveWatch};
use bigjson_text::{Text, copies, editing, indexes, quitting, sessions};
use serde_json::{Value, json};
use support::indexes::{
    LOGS_PER_CHUNK, errors_in, field_files, fields, gated, index, listed as listed_indexes, logs,
    ready,
};
use support::program::Program;
use support::server::{
    OpenAtEnd, OpenPassesAtEnd, Place, Server, is_empty, numbered_lines, wait_until,
};
use support::session::{
    all_in, forge, hello_that, id_of, indexed, listed, names_in, open, place_in, save, state_in,
    state_of, states, wait_gone,
};
use support::tab::{Tab, window};

/// Arguments for a session in a folder that several servers can use.
fn in_folder<'a>(folder: &'a str, name: &'a str) -> [&'a str; 4] {
    ["--session-dir", folder, "--session", name]
}

fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut rows: Vec<_> = rows
        .iter()
        .map(|(name, state)| ((*name).to_owned(), (*state).to_owned()))
        .collect();
    rows.sort();
    rows
}

fn sorted(mut rows: Vec<(String, String)>) -> Vec<(String, String)> {
    rows.sort();
    rows
}

// ------------------------------------------------------------ the list of them

#[test]
fn a_page_manages_sessions() {
    let place = Place::new();
    let sessions = place.path("p/sessions");
    let folder = sessions.to_str().expect("a path").to_owned();
    for name in ["a.json", "b.json", "c.json", "d.json"] {
        place.write(name, "[1]");
    }
    let place = place
        .start(&[&in_folder(&folder, "shut")[..], &["a.json"]].concat())
        .stop();
    let other = Place::new().start(&in_folder(&folder, "there"));
    let broken = sessions.join("broken-12345678");
    fs::create_dir(&broken).expect("a folder");
    fs::write(broken.join("session.jsonl"), "no JSON").expect("a file");
    let args = [
        &in_folder(&folder, "here")[..],
        &["a.json", "b.json", "c.json", "d.json"],
    ];
    let server = place.start(&args.concat());
    let mut tab = server.tab();

    let answer = tab.ask("session.list", json!({}));
    assert_eq!(
        answer["folder"],
        shown_path(&fs::canonicalize(&sessions).expect("the folder"))
    );
    // The one that was used last comes first.
    let rows = answer["sessions"].as_array().expect("a list");
    let first = &rows[0];
    assert_eq!(
        (&first["name"], &first["files"]),
        (&json!("here"), &json!(4))
    );
    assert_eq!(first["first"], json!(["a.json", "b.json", "c.json"]));
    assert!(first["bytes"].as_u64() > Some(0));
    assert!(first["usedAt"].as_i64() > Some(1_700_000_000_000));
    let all = [
        ("broken-12345678", "damaged"),
        ("here", "open"),
        ("shut", "free"),
        ("there", "elsewhere"),
    ];
    assert_eq!(sorted(states(&mut tab)), pairs(&all));
    let id = |name: &str| {
        let row = rows.iter().find(|row| row["name"] == name);
        row.expect("it is listed")["id"].clone()
    };
    let ids = ["here", "shut", "there", "broken-12345678"].map(id);
    let named = |id: &Value, name: &str| json!({ "session": id, "name": name });
    let of = |id: &Value| json!({ "session": id });

    // Renaming.
    let codes = [None, None, Some("session_busy"), Some("session_damaged")];
    let names = ["new here", "new shut", "x", "y"];
    for ((id, name), code) in ids.iter().zip(names).zip(codes) {
        match code {
            None => drop(tab.ask("session.rename", named(id, name))),
            Some(code) => assert_eq!(tab.refused("session.rename", named(id, name)), code),
        }
    }
    for (name, code) in [
        ("a/b", "bad_name"),
        ("", "bad_name"),
        ("NEW HERE", "exists"),
    ] {
        assert_eq!(tab.refused("session.rename", named(&ids[1], name)), code);
        assert_eq!(tab.refused("session.duplicate", named(&ids[1], name)), code);
    }

    // Duplicating. Of the open one, what is in memory counts.
    let path = server.path("a.json");
    let shown = shown_path(&path);
    let seen = place_in(&shown, &json!([]), 0.5);
    save(&mut tab, &shown, &[seen]);
    let copy = tab.ask("session.duplicate", named(&ids[0], "copy"))["id"].clone();
    let state = state_in(&sessions.join(copy.as_str().expect("an id")));
    assert_eq!(state["view"]["places"][0]["fraction"], 0.5);
    assert_eq!(state["files"].as_array().map(Vec::len), Some(4));
    tab.ask("session.duplicate", named(&ids[1], "copy of shut"));
    assert_eq!(
        tab.refused("session.duplicate", named(&ids[2], "z")),
        "session_busy"
    );
    assert_eq!(
        tab.refused("session.duplicate", named(&ids[3], "z")),
        "session_damaged"
    );
    // A duplicate counts as used now.
    assert_eq!(listed(&mut tab)[0]["name"], "copy of shut");

    // Deleting.
    assert_eq!(tab.refused("session.delete", of(&ids[0])), "busy");
    assert_eq!(tab.refused("session.delete", of(&ids[2])), "session_busy");
    tab.ask("session.delete", of(&ids[1]));
    tab.ask("session.delete", of(&ids[3]));
    assert_eq!(tab.refused("session.delete", of(&ids[1])), "not_found");
    let copy = id_of(&mut tab, "copy of shut");
    tab.ask("session.delete", of(&copy));
    assert!(path.exists(), "a file of the user is gone");
    let left = [
        ("copy", "free"),
        ("new here", "open"),
        ("there", "elsewhere"),
    ];
    assert_eq!(sorted(states(&mut tab)), pairs(&left));
    drop(other);
    let left = [("copy", "free"), ("new here", "open"), ("there", "free")];
    assert_eq!(sorted(states(&mut tab)), pairs(&left));
}

#[test]
fn a_rename_reaches_every_tab() {
    let place = Place::new();
    place.write("a.json", "[1]");
    let server = place.start(&["--session", "a", "a.json"]);
    let (mut one, mut two) = (server.tab(), server.tab());
    let id = id_of(&mut one, "a");
    let request = one.send("session.rename", json!({ "session": id, "name": " b " }));
    let first = one.next_that("anything", is_other);
    assert_eq!(first["re"], request, "the answer comes first: {first}");
    for tab in [&mut one, &mut two] {
        let session = tab.event("session.updated")["session"].take();
        assert_eq!((&session["name"], &session["id"]), (&json!("b"), &id));
        tab.settle();
        // No file has changed.
        assert!(!tab.waiting.iter().any(is_other), "{:?}", tab.names());
    }
    // One that is not open is nobody's business.
    let copy = json!({ "session": id, "name": "c" });
    let copy = one.ask("session.duplicate", copy)["id"].clone();
    one.ask("session.rename", json!({ "session": copy, "name": "d" }));
    two.settle();
    assert!(!two.waiting.iter().any(is_other), "{:?}", two.names());
}

// ------------------------------------------------------------------ switching

const LINES: u64 = 1_000;

/// The session `b` with `b.json`, and then a server with the open session `a`, which has
/// `a.jsonl` and `c.json`.
fn two_sessions(hooks: Hooks) -> Server {
    let place = Place::new();
    place.write("a.jsonl", numbered_lines(LINES));
    let path = place.write("b.json", "{\"list\":[1,2,3]}");
    place.write("c.json", "[1]");
    let server = place.start(&["--session", "b", "b.json"]);
    let mut tab = server.tab();
    save(&mut tab, &path, &[place_in(&path, &json!([]), 0.5)]);
    drop(tab);
    let args = ["--session", "a", "a.jsonl", "c.json"];
    server.stop().start_with(&args, hooks)
}

fn to(id: &Value) -> Value {
    json!({ "session": id })
}

fn by_force(id: &Value) -> Value {
    json!({ "session": id, "force": true })
}

/// The folder of the session with this name.
fn folder_of(place: &Place, name: &str) -> PathBuf {
    let all = all_in(&place.folders().sessions);
    let found = all.iter().find(|folder| state_in(folder)["name"] == name);
    found.expect("it is there").clone()
}

/// Whether a message is no news about an index, which can come at any moment.
fn is_other(message: &Value) -> bool {
    let name = message["ev"].as_str();
    !matches!(name, Some("index.progress" | "profile.ready"))
}

/// What came before the next `session.updated`, and that event.
fn before_the_session(tab: &mut Tab) -> (Vec<Value>, Value) {
    let event = tab.event("session.updated");
    (tab.waiting.drain(..).filter(is_other).collect(), event)
}

#[test]
fn switching_moves_every_tab() {
    let server = two_sessions(Hooks::default());
    let (mut one, mut two) = (server.tab(), server.tab());
    let hello = indexed(&server);
    let views = [&mut one, &mut two].map(|tab| tab.view(&hello["files"][0]));
    let b = id_of(&mut one, "b");
    let request = one.send("session.open", to(&b));
    for (tab, view) in [&mut one, &mut two].into_iter().zip(&views) {
        let (before, event) = before_the_session(tab);
        let is_asker = before.len() == 2;
        if is_asker {
            assert_eq!(before[0]["re"], request);
            assert_eq!(before[0]["session"], event["session"]);
        }
        let files = before.last().expect("the list comes first");
        assert_eq!(files["ev"], "files.updated", "{before:?}");
        assert_eq!(open(files), ["b.json"]);
        let session = &event["session"];
        assert_eq!((&session["id"], &session["name"]), (&b, &json!("b")));
        assert_eq!(session["view"]["places"][0]["fraction"], 0.5);
        // The files of before are closed, and their views with them.
        let window = window(view, json!({ "number": 1 }), 1, 1);
        assert_eq!(tab.refused("view.window", window), "not_open");
        let fields = json!({ "file": hello["files"][0]["id"], "container": [], "spec": null });
        assert_eq!(tab.refused("view.open", fields), "not_open");
        let view = tab.view(&files["files"][0]);
        assert_eq!(view["kind"], "object");
    }
    assert!(two.names().iter().all(|name| !name.starts_with("answer")));
    let all = [("a", "free"), ("b", "open")];
    assert_eq!(sorted(states(&mut one)), pairs(&all));
    // The files that are opened now belong to the new one.
    one.open(&shown_path(&server.path("c.json")));
    drop((one, two));
    let place = server.stop();
    let names = |name: &str| names_in(&state_in(&folder_of(&place, name)));
    assert_eq!(names("a"), ["a.jsonl", "c.json"]);
    assert_eq!(names("b"), ["b.json", "c.json"]);
}

#[test]
fn a_refused_switch_changes_nothing() {
    let place = Place::new();
    let sessions = place.path("p/sessions");
    let folder = sessions.to_str().expect("a path").to_owned();
    place.write("a.jsonl", numbered_lines(LINES));
    let _other = Place::new().start(&in_folder(&folder, "there"));
    let broken = sessions.join("broken-12345678");
    fs::create_dir(&broken).expect("a folder");
    fs::write(broken.join("session.jsonl"), "no JSON").expect("a file");
    let gate = PassGate::new();
    let _open = OpenPassesAtEnd(gate.clone());
    let hooks = Hooks {
        pass_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let args = [&in_folder(&folder, "a")[..], &["a.jsonl"]].concat();
    let server = place.start_with(&args, hooks);
    let hello = indexed(&server);
    let mut tab = server.tab();
    let view = tab.filter(&hello["files"][0], "n > 500");
    let there = id_of(&mut tab, "there");
    for (id, code) in [
        (there, "session_busy"),
        ("broken-12345678".into(), "session_damaged"),
        ("gone-12345678".into(), "not_found"),
    ] {
        for fields in [to(&id), by_force(&id)] {
            assert_eq!(tab.refused("session.open", fields), code);
        }
    }
    let now = tab.ask("hello", json!({}));
    assert_eq!(
        (&now["files"], &now["session"]),
        (&hello["files"], &hello["session"])
    );
    // The count was held all the time.
    gate.open();
    assert_eq!(tab.counted(&view)["matched"], 500);
    let window = tab.window(&view, json!({ "number": 1 }), 1, 1);
    assert_eq!(window["records"][0]["text"], "{\"n\":501}");
    assert!(!tab.names().iter().any(|name| name.contains("updated")));
}

/// The files in a folder of copies: all of them, and the only one without an extension.
fn copy_in(folder: &std::path::Path) -> (usize, PathBuf) {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let paths: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
    let copy = paths.iter().find(|path| path.extension().is_none());
    (paths.len(), copy.cloned().unwrap_or_default())
}

#[test]
fn standard_input_is_a_reason_to_ask() {
    for in_session in [false, true] {
        for has_ended in [false, true] {
            let place = Place::new();
            place.write("b.json", "[1]");
            let place = Arc::new(place.start(&["--session", "b", "b.json"]).stop());
            let session: &[&str] = if in_session { &["--session", "a"] } else { &[] };
            let args = [&["--port", "0", "--from-pipe"], session].concat();
            let (program, mut input) = Program::piped(Arc::clone(&place), &args);
            input.write_all(b"1\n2\n").expect("somebody reads");
            let input = (!has_ended).then_some(input);
            let (mut tab, _) = program.greeted_tab();
            let word = if has_ended { "ended" } else { "arriving" };
            hello_that(&mut tab, "the input", |hello| {
                let file = &hello["files"][0];
                file["input"] == word && file["records"] == 2
            });
            let b = id_of(&mut tab, "b");
            let folder = if in_session {
                folder_of(&place, "a").join("copies")
            } else {
                place.folders().copies
            };
            let (count, copy) = copy_in(&folder);
            assert_eq!(count, if in_session { 2 } else { 3 });
            // Only in a session, and when all of it is here, nothing is lost.
            if !(in_session && has_ended) {
                assert_eq!(tab.refused("session.open", to(&b)), "busy");
                let new = json!({ "name": "x", "files": "none" });
                assert_eq!(tab.refused("session.create", new), "busy");
                assert_eq!(states(&mut tab).len(), 1 + usize::from(in_session));
                let hello = tab.ask("hello", json!({}));
                assert_eq!(open(&hello), [copies::STDIN_NAME.as_str()]);
                tab.ask("session.open", by_force(&b));
            } else {
                tab.ask("session.open", to(&b));
            }
            let hello = tab.ask("hello", json!({}));
            assert_eq!(open(&hello), ["b.json"]);
            if in_session {
                assert_eq!(fs::read(&copy).expect("the copy"), b"1\n2\n");
                assert_eq!(copy_in(&folder).0, 2);
                // It is an old one from now on, and nothing is lost any more.
                let a = id_of(&mut tab, "a");
                let session = tab.ask("session.open", to(&a))["session"].take();
                assert_eq!(session["name"], "a");
                let hello = tab.ask("hello", json!({}));
                assert_eq!(hello["files"][0]["input"], "ended");
                tab.ask("session.open", to(&b));
            } else {
                assert!(is_empty(&folder));
            }
            drop(input);
        }
    }
}

#[test]
fn an_export_is_a_reason_to_ask() {
    let gate = PassGate::new();
    let _open = OpenPassesAtEnd(gate.clone());
    let server = two_sessions(Hooks {
        pass_gate: Some(gate.clone()),
        ..Hooks::default()
    });
    let hello = indexed(&server);
    let (mut tab, mut other) = (server.tab(), server.tab());
    let view = tab.filter(&hello["files"][0], "n > 5");
    let target = server.path("out/x.jsonl");
    fs::create_dir(server.path("out")).expect("a folder");
    let fields = json!({ "view": view["id"], "format": "jsonl", "path": shown_path(&target) });
    let export = tab.send("export", fields);
    let b = id_of(&mut other, "b");
    // Once the request has found its view.
    wait_until("the export", || {
        server
            .tab()
            .refused("session.create", json!({ "name": "x", "files": "none" }))
            == "busy"
    });
    for id in [&b, &Value::Null] {
        assert_eq!(other.refused("session.open", to(id)), "busy");
    }
    // What cannot be opened at all is no reason to stop it.
    let gone = to(&"gone-12345678".into());
    assert_eq!(other.refused("session.open", gone), "not_found");
    let taken = json!({ "name": "B", "files": "none" });
    assert_eq!(other.refused("session.create", taken), "exists");
    assert_eq!(states(&mut other).len(), 2);
    other.ask("session.open", by_force(&b));
    let error = tab.answer(export);
    assert_eq!(error["code"], "cancelled", "{error}");
    wait_until("the end of the export", || is_empty(&server.path("out")));
}

#[test]
fn leaving_opens_nothing() {
    let place = Place::new();
    place.write("a.json", "[1]");
    let server = place.start(&[]);
    let filter = |text: &str| json!({ "key": "historyUse", "value": text });
    server.tab().ask("prefs.set", filter("own"));
    let server = server.stop().start(&["--session", "a", "a.json"]);
    let mut tab = server.tab();
    let mut history = |change: Option<Value>| {
        if let Some(change) = change {
            tab.ask("prefs.set", change);
        }
        let history = tab.ask("prefs.get", json!({}))["history"].take();
        history[0]["text"].clone()
    };
    assert_eq!(history(Some(filter("of the session"))), "of the session");
    let mut tab = server.tab();
    let answer = tab.ask("session.open", to(&Value::Null));
    assert_eq!(answer["session"], Value::Null);
    let (before, event) = before_the_session(&mut tab);
    assert_eq!(before[0]["files"], json!([]));
    assert_eq!(event["session"], Value::Null);
    assert_eq!(history(None), "own");
    let hello = tab.ask("hello", json!({}));
    assert_eq!(
        (hello["files"].clone(), hello.get("session")),
        (json!([]), None)
    );
    // It was written when it was let go, and can be opened by somebody else.
    let state = state_in(&folder_of(&server.place, "a"));
    assert_eq!(names_in(&state), ["a.json"]);
    assert_eq!(state["history"][0]["text"], "of the session");
    // There is nothing to leave.
    let file = tab.open(&shown_path(&server.path("a.json")));
    tab.ask("session.open", to(&Value::Null));
    assert_eq!(tab.ask("hello", json!({}))["files"][0]["id"], file["id"]);
    assert_eq!(state_in(&folder_of(&server.place, "a")), state);
}

#[test]
fn a_close_just_before_a_switch() {
    let gate = Gate::new();
    let server = two_sessions(Hooks {
        list_gate: Some(gate.clone()),
        ..Hooks::default()
    });
    // Dropped before the server, which waits for its threads.
    let _open = OpenAtEnd(gate.clone());
    let (mut tab, hello) = server.greeted_tab();
    let b = id_of(&mut tab, "b");
    let close = json!({ "file": hello["files"][0]["id"] });
    let requests = [
        tab.send("file.close", close),
        tab.send("session.open", to(&b)),
    ];
    wait_until("the list after the close", || gate.waiting() == 1);
    for request in requests {
        assert_eq!(tab.answer(request).get("ev"), None);
    }
    let (before, _) = before_the_session(&mut tab);
    assert_eq!(before.len(), 1, "{before:?}");
    assert_eq!(open(&before[0]), ["b.json"]);
    gate.open();
    // The late one tells what is open now.
    assert_eq!(open(&tab.event("files.updated")), ["b.json"]);
    tab.settle();
    assert!(!tab.names().iter().any(|name| name.contains("files")));
    let state = state_in(&folder_of(&server.place, "a"));
    assert_eq!(names_in(&state), ["c.json"]);
}

/// The list after a close can also fall into the middle of a switch.
#[test]
fn a_list_during_a_switch_is_not_told() {
    let lists = Gate::new();
    let (hooks, gate, _open) = opening();
    let server = two_sessions(Hooks {
        list_gate: Some(lists.clone()),
        ..hooks
    });
    // Dropped before the server, which waits for its threads.
    let _open_lists = OpenAtEnd(lists.clone());
    let (mut tab, hello) = server.greeted_tab();
    let b = id_of(&mut tab, "b");
    tab.ask("file.close", json!({ "file": hello["files"][0]["id"] }));
    wait_until("the list after the close", || lists.waiting() == 1);
    gate.close();
    let request = tab.send("session.open", to(&b));
    wait_until("the file of the other session", || gate.waiting() == 1);
    lists.open();
    wait_until("the late list", || lists.waiting() == 0);
    // Whatever it had to say is in line after these.
    tab.settle();
    server.tab().settle();
    gate.open();
    assert_eq!(tab.answer(request)["session"]["name"], "b");
    let (before, _) = before_the_session(&mut tab);
    assert_eq!(before.len(), 1, "{before:?}");
    assert_eq!(open(&before[0]), ["b.json"]);
}

#[test]
fn the_same_session_again_does_nothing() {
    let server = two_sessions(Hooks::default());
    let hello = indexed(&server);
    let mut tab = server.tab();
    let view = tab.view(&hello["files"][0]);
    let a = id_of(&mut tab, "a");
    for fields in [to(&a), by_force(&a)] {
        assert_eq!(tab.ask("session.open", fields)["session"]["id"], a);
    }
    tab.settle();
    assert!(!tab.names().iter().any(|name| name.contains("updated")));
    let window = tab.window(&view, json!({ "number": 7 }), 1, 1);
    assert_eq!(window["records"][0]["text"], "{\"n\":7}");
}

#[test]
fn two_switches_at_once() {
    let place = Place::new();
    let sessions = shown_path(&place.path("p/sessions"));
    for name in ["a.json", "b.json", "c.json"] {
        place.write(name, "[1]");
    }
    let mut place = place;
    for name in ["b", "c"] {
        let file = format!("{name}.json");
        let args = [&in_folder(&sessions, name)[..], &[&file]].concat();
        place = place.start(&args).stop();
    }
    let args = [&in_folder(&sessions, "a")[..], &["a.json"]].concat();
    let server = place.start(&args);
    // It sees the locks as another program does.
    let watcher = Place::new().start(&["--session-dir", &sessions]);
    let mut watcher = watcher.tab();
    let (mut one, mut two) = (server.tab(), server.tab());
    let ids = [id_of(&mut one, "b"), id_of(&mut one, "c")];
    for _ in 0..5 {
        let requests = [
            one.send("session.open", to(&ids[0])),
            two.send("session.open", to(&ids[1])),
        ];
        assert_eq!(one.answer(requests[0])["session"]["name"], "b");
        assert_eq!(two.answer(requests[1])["session"]["name"], "c");
        let hello = server.greeted_tab().1;
        let name = hello["session"]["name"]
            .as_str()
            .expect("a name")
            .to_owned();
        assert_eq!(open(&hello), [format!("{name}.json")]);
        for tab in [&mut one, &mut two] {
            let last = tab.next_that("the last session", |message| {
                message["ev"] == "session.updated" && message["session"]["name"] == name
            });
            assert_eq!(last["session"], hello["session"]);
        }
        let held = |tab: &mut Tab| -> Vec<String> {
            let all = states(tab).into_iter();
            let held = all.filter(|(_, state)| state == "elsewhere");
            held.map(|(name, _)| name).collect()
        };
        let until = std::time::Instant::now() + support::PATIENCE;
        while held(&mut watcher) != [name.as_str()] {
            assert!(std::time::Instant::now() < until, "a lock is left behind");
        }
    }
}

#[test]
fn a_new_session_can_be_empty() {
    let server = two_sessions(Hooks::default());
    let mut tab = server.tab();
    for (text, starred) in [("plain", false), ("marked", true)] {
        let value = json!({ "key": "historyUse", "value": text });
        tab.ask("prefs.set", value);
        if starred {
            let value = json!({ "text": text, "starred": true });
            tab.ask("prefs.set", json!({ "key": "historyStar", "value": value }));
        }
    }
    let answer = tab.ask(
        "session.create",
        json!({ "name": " new ", "files": "none" }),
    );
    assert_eq!(answer["session"]["name"], "new");
    let (before, event) = before_the_session(&mut tab);
    assert_eq!(before[0]["files"], json!([]));
    assert_eq!(event["session"], answer["session"]);
    let history = tab.ask("prefs.get", json!({}))["history"].take();
    assert_eq!(history, json!([{ "text": "marked", "starred": true }]));
    for (name, code) in [("a/b", "bad_name"), ("NEW", "exists")] {
        let fields = json!({ "name": name, "files": "none" });
        assert_eq!(tab.refused("session.create", fields), code);
    }
    assert_eq!(states(&mut tab).len(), 3);
}

/// Hooks with a gate that holds the opening of files. It is open at first.
fn opening() -> (Hooks, Gate, OpenAtEnd) {
    let gate = Gate::new();
    gate.open();
    let hooks = Hooks {
        open_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    (hooks, gate.clone(), OpenAtEnd(gate))
}

#[test]
fn a_file_that_is_being_opened_stays_out_of_the_other_session() {
    let (hooks, gate, _open) = opening();
    let server = two_sessions(hooks);
    let (mut tab, mut other) = (server.tab(), server.tab());
    let path = server.write("x.json", "[1]");
    gate.close();
    let request = other.send("file.open", json!({ "path": path }));
    wait_until("the file", || gate.waiting() == 1);
    // Without files, so nothing else waits.
    tab.ask("session.create", json!({ "name": "new", "files": "none" }));
    gate.open();
    assert_eq!(other.answer(request)["code"], "cancelled");
    assert_eq!(tab.ask("hello", json!({}))["files"], json!([]));
    drop((tab, other));
    let place = server.stop();
    for (name, files) in [("a", vec!["a.jsonl", "c.json"]), ("new", vec![])] {
        assert_eq!(names_in(&state_in(&folder_of(&place, name))), files);
    }
}

/// The file is handed over to the new session while it is read again for the old one.
#[test]
fn a_file_that_is_being_read_again_goes_on_in_the_new_session() {
    let (hooks, gate, _open) = opening();
    let server = two_sessions(hooks);
    let (mut tab, mut other) = (server.tab(), server.tab());
    let hello = indexed(&server);
    gate.close();
    let file = &hello["files"][0];
    let request = other.send("file.reload", json!({ "file": file["id"] }));
    wait_until("the file", || gate.waiting() == 1);
    let new = tab.ask("session.create", from_open("new"))["session"]["id"].take();
    // The one before is let go after the answer, and this waits for that.
    tab.ask("session.open", to(&new));
    gate.open();
    let answer = other.answer(request);
    assert_eq!(answer["file"]["id"], file["id"], "{answer}");
    drop((tab, other));
    let place = server.stop();
    for name in ["a", "new"] {
        let folder = folder_of(&place, name);
        let state = state_in(&folder);
        assert_eq!(names_in(&state), ["a.jsonl", "c.json"]);
        assert_eq!(kept_in(&folder), keys_in(&state), "{name}");
    }
}

/// The same with the opening of a file that the session before knows.
#[test]
fn a_file_that_is_being_opened_goes_on_in_the_new_session() {
    let (hooks, gate, _open) = opening();
    let place = Place::new();
    place.write("b.json", "[1]");
    let path = place.write("x.json", "[1]");
    let place = place.start(&["--session", "a", "x.json"]).stop();
    let away = place.path("away.json");
    fs::rename(place.path("x.json"), &away).expect("it goes");
    let server = place.start_with(&["--session", "a", "b.json"], hooks);
    let (mut tab, mut other) = (server.tab(), server.tab());
    fs::rename(&away, server.path("x.json")).expect("it comes back");
    gate.close();
    let request = other.send("file.open", json!({ "path": path }));
    wait_until("the file", || gate.waiting() == 1);
    let new = tab.ask("session.create", from_open("new"))["session"]["id"].take();
    // The one before is let go after the answer, and this waits for that.
    tab.ask("session.open", to(&new));
    gate.open();
    let answer = other.answer(request);
    assert_eq!(answer["file"]["name"], "x.json", "{answer}");
    let hello = tab.ask("hello", json!({}));
    assert_eq!(open(&hello), ["b.json", "x.json"]);
    assert_eq!(hello["session"]["missing"], json!([]));
}

/// The keys of the files in a state.
fn keys_in(state: &Value) -> Vec<String> {
    let files = state["files"].as_array().expect("a list").iter();
    let mut keys: Vec<_> = files
        .map(|file| file["key"].as_str().expect("a key").to_owned())
        .collect();
    keys.sort();
    keys
}

/// The keys of the files that have a folder of indexes in a session.
fn kept_in(session: &std::path::Path) -> Vec<String> {
    let entries = fs::read_dir(session.join("indexes")).into_iter().flatten();
    let names = entries.flatten().map(|entry| entry.file_name());
    let mut names: Vec<_> = names
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// A request that has begun before the switch still holds the session. Who opens it again
/// waits for that, and is not told that another bigjson has it.
#[test]
fn a_session_that_is_still_held_can_be_opened_again() {
    let (hooks, gate, _open) = opening();
    let server = two_sessions(hooks);
    let (mut tab, mut other) = (server.tab(), server.tab());
    let path = server.write("x.json", "[1]");
    let a = id_of(&mut tab, "a");
    gate.close();
    let file = other.send("file.open", json!({ "path": path }));
    wait_until("the file", || gate.waiting() == 1);
    tab.ask("session.create", json!({ "name": "new", "files": "none" }));
    assert_eq!(states(&mut tab).len(), 3);
    let again = tab.send("session.open", to(&a));
    for _ in 0..3 {
        // It is free for the user all the time.
        let all = states(&mut other);
        assert!(
            all.contains(&("a".to_owned(), "free".to_owned())),
            "{all:?}"
        );
    }
    gate.open();
    assert_eq!(tab.answer(again)["session"]["name"], "a");
    assert_eq!(other.answer(file)["code"], "cancelled");
    let hello = tab.ask("hello", json!({}));
    assert_eq!(open(&hello), ["a.jsonl", "c.json"]);
}

/// The end of bigjson waits until the session that is being left is on the disk.
#[test]
fn an_end_during_the_last_writing_loses_nothing() {
    let gate = Gate::new();
    gate.open();
    let server = two_sessions(Hooks {
        disk_gate: Some(gate.clone()),
        // Nothing is written by itself.
        clock: Some(Clock::new()),
        ..Hooks::default()
    });
    // Dropped before the server, which waits for its threads.
    let _open = OpenAtEnd(gate.clone());
    let mut tab = server.tab();
    let b = id_of(&mut tab, "b");
    let folder = folder_of(&server.place, "a");
    tab.open(&server.write("x.json", "[1]"));
    gate.close();
    tab.send("session.open", to(&b));
    wait_until("the writing", || gate.waiting() == 1);
    let opener = std::thread::spawn(move || {
        // The end has begun.
        let is_closed = tab.is_closed();
        gate.open();
        is_closed
    });
    let _place = server.stop();
    assert_eq!(
        names_in(&state_in(&folder)),
        ["a.jsonl", "c.json", "x.json"]
    );
    assert!(opener.join().expect("no panic"), "the end did not begin");
}

#[test]
fn a_new_tab_during_a_switch_sees_no_mixture() {
    let (hooks, gate, _open) = opening();
    let server = two_sessions(hooks);
    let mut tab = server.tab();
    let b = id_of(&mut tab, "b");
    gate.close();
    let request = tab.send("session.open", to(&b));
    wait_until("the file of the other session", || gate.waiting() == 1);
    let (mut new, hello) = server.greeted_tab();
    assert_eq!((&hello["files"], hello.get("session")), (&json!([]), None));
    let path = shown_path(&server.path("c.json"));
    assert_eq!(
        new.refused("file.open", json!({ "path": path })),
        "cancelled"
    );
    gate.open();
    assert_eq!(tab.answer(request)["session"]["name"], "b");
    let (before, event) = before_the_session(&mut new);
    assert_eq!(
        (before.len(), open(&before[0])),
        (1, vec!["b.json".to_owned()])
    );
    assert_eq!(event["session"]["name"], "b");
}

#[test]
fn an_end_during_a_switch_loses_nothing() {
    let (hooks, gate, _open) = opening();
    let server = two_sessions(hooks);
    let mut tab = server.tab();
    let b = id_of(&mut tab, "b");
    let folders = ["a", "b"].map(|name| folder_of(&server.place, name));
    let before = state_in(&folders[1]);
    gate.close();
    tab.send("session.open", to(&b));
    wait_until("the file of the other session", || gate.waiting() == 1);
    let place = server.stop();
    assert_eq!(names_in(&state_in(&folders[0])), ["a.jsonl", "c.json"]);
    let after = state_in(&folders[1]);
    assert_eq!(
        (&after["files"], &after["view"]),
        (&before["files"], &before["view"])
    );
    let server = place.start(&["--session", "b"]);
    let mut tab = server.tab();
    let all = [("a", "free"), ("b", "open")];
    assert_eq!(sorted(states(&mut tab)), pairs(&all));
}

/// Who opens a session again finds everything of it let go.
#[test]
fn back_and_forth() {
    let place = Place::new();
    place.write("a.jsonl", numbered_lines(400_000));
    place.write("b.jsonl", numbered_lines(300_000));
    let place = place.start(&["--session", "b", "b.jsonl"]).stop();
    let server = place.start(&["--session", "a", "a.jsonl"]);
    let mut tab = server.tab();
    let ids = [id_of(&mut tab, "a"), id_of(&mut tab, "b")];
    for round in 0..10 {
        for (id, name) in [(&ids[1], "b"), (&ids[0], "a")] {
            tab.ask("session.open", to(id));
            let hello = tab.ask("hello", json!({}));
            assert_eq!(open(&hello), [format!("{name}.jsonl")], "round {round}");
            let missing = &hello["session"]["missing"];
            assert_eq!(missing, &json!([]), "round {round}");
        }
    }
    assert_eq!(indexed(&server)["files"][0]["records"], 400_000);
}

// -------------------------------------------------- a session from open files

fn from_open(name: &str) -> Value {
    json!({ "name": name, "files": "current" })
}

/// Hooks with a gate that holds every index.
fn no_indexing() -> (Hooks, Gate, OpenAtEnd) {
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    (hooks, gate.clone(), OpenAtEnd(gate))
}

const NUMBERS: usize = 300_000;

/// A document whose list `orders` is large enough for a saved index.
fn with_orders() -> String {
    format!("{{\"orders\":[{}1]}}", "12345678,".repeat(NUMBERS - 1))
}

/// Opens a view on `orders`. Its only member starts at the offset 1.
fn orders(tab: &mut Tab, file: &Value) -> Value {
    tab.view_in(file, json!(["1"]))
}

/// Waits until the list of a view is indexed.
fn orders_indexed(tab: &mut Tab, view: &Value) {
    if view["records"].is_null() {
        tab.next_that("the end of the inner index", |message| {
            message["ev"] == "index.progress"
                && message["container"] == json!(["1"])
                && message["done"] == true
        });
    }
}

#[test]
fn a_session_from_open_files_opens_indexed() {
    let place = Place::new();
    place.write("a.jsonl", numbered_lines(1_500_000));
    place.write("b.json", with_orders());
    let server = place.start(&["a.jsonl", "b.json"]);
    let hello = indexed(&server);
    let (mut tab, mut other) = (server.tab(), server.tab());
    let view = orders(&mut tab, &hello["files"][1]);
    orders_indexed(&mut tab, &view);
    let answer = tab.ask("session.create", from_open("mine"));
    assert_eq!(answer["session"]["name"], "mine");
    assert_eq!(answer["session"]["missing"], json!([]));
    // The list comes first, also when it has not changed.
    for tab in [&mut tab, &mut other] {
        let (before, event) = before_the_session(tab);
        assert_eq!(before.len(), 1, "{before:?}");
        assert_eq!(before[0]["files"], hello["files"]);
        assert_eq!(event["session"], answer["session"]);
    }
    // Nothing was closed.
    let window = tab.window(&view, json!({ "number": 3 }), 1, 1);
    assert_eq!(window["records"][0]["text"], "12345678");
    drop((tab, other));

    let place = server.stop();
    let state = state_in(&folder_of(&place, "mine"));
    assert_eq!(names_in(&state), ["a.jsonl", "b.json"]);
    let (hooks, _, _open) = no_indexing();
    let server = place.start_with(&["--session", "mine"], hooks);
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(hello["files"][0]["records"], 1_500_000);
    let view = orders(&mut tab, &hello["files"][1]);
    assert_eq!(view["records"], NUMBERS);
}

/// The view on a list is closed before the list was saved. Nobody else holds its index.
#[test]
fn a_list_that_is_closed_at_once_is_saved_too() {
    let place = Place::new();
    place.write("b.json", with_orders());
    let gate = Gate::new();
    let hooks = Hooks {
        disk_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let server = place.start_with(&["b.json"], hooks);
    // Dropped before the server, which waits for its threads.
    let _open = OpenAtEnd(gate.clone());
    // The list is found only when the index of the document has come to it.
    let hello = indexed(&server);
    let mut tab = server.tab();
    let view = orders(&mut tab, &hello["files"][0]);
    orders_indexed(&mut tab, &view);
    tab.ask("session.create", from_open("mine"));
    // The files are handed over, and their indexes wait for the state.
    wait_until("the state", || gate.waiting() == 1);
    tab.ask("view.close", json!({ "view": view["id"] }));
    gate.open();
    drop(tab);
    let (hooks, _, _open) = no_indexing();
    let server = server.stop().start_with(&["--session", "mine"], hooks);
    let (mut tab, hello) = server.greeted_tab();
    let view = orders(&mut tab, &hello["files"][0]);
    assert_eq!(view["records"], NUMBERS);
}

/// A list that is opened when the session is there already, and closed before its state is on
/// the disk.
#[test]
fn a_list_that_is_opened_before_the_state_is_written_is_saved_too() {
    let place = Place::new();
    place.write("b.json", with_orders());
    let gate = Gate::new();
    let hooks = Hooks {
        disk_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let server = place.start_with(&["b.json"], hooks);
    // Dropped before the server, which waits for its threads.
    let _open = OpenAtEnd(gate.clone());
    let hello = indexed(&server);
    let mut tab = server.tab();
    tab.ask("session.create", from_open("mine"));
    wait_until("the state", || gate.waiting() == 1);
    let view = orders(&mut tab, &hello["files"][0]);
    orders_indexed(&mut tab, &view);
    // Else the thread of its index, or the end of the view, can hold the index long enough.
    wait_until("the end of its index", || {
        lists_at_work(server.running()) == 0
    });
    tab.ask("view.close", json!({ "view": view["id"] }));
    wait_until("the end of its use", || lists_in_use(server.running()) == 0);
    gate.open();
    drop(tab);
    let (hooks, _, _open) = no_indexing();
    let server = server.stop().start_with(&["--session", "mine"], hooks);
    let (mut tab, hello) = server.greeted_tab();
    let view = orders(&mut tab, &hello["files"][0]);
    assert_eq!(view["records"], NUMBERS);
}

#[test]
fn an_index_that_runs_is_saved_too() {
    let place = Place::new();
    place.write("a.jsonl", numbered_lines(400_000));
    place.write("b.json", with_orders());
    let (hooks, gate, _open) = no_indexing();
    let server = place.start_with(&["a.jsonl", "b.json"], hooks);
    let (mut tab, hello) = server.greeted_tab();
    let view = tab.view(&hello["files"][0]);
    tab.ask("session.create", from_open("mine"));
    let now = tab.ask("hello", json!({}));
    assert_eq!(now["files"][0]["records"], Value::Null);
    gate.open();
    assert_eq!(tab.indexed(&hello["files"][0])["records"], 400_000);
    let window = tab.window(&view, json!({ "number": 400_000 }), 1, 1);
    assert_eq!(window["records"][0]["text"], "{\"n\":400000}");
    tab.indexed(&hello["files"][1]);
    let inner = orders(&mut tab, &hello["files"][1]);
    orders_indexed(&mut tab, &inner);
    drop(tab);
    let (hooks, _, _open) = no_indexing();
    let server = server.stop().start_with(&["--session", "mine"], hooks);
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(hello["files"][0]["records"], 400_000);
    let inner = orders(&mut tab, &hello["files"][1]);
    assert_eq!(inner["records"], NUMBERS);
}

/// Drops a file into the page and opens the copy.
fn drop_file(server: &Server, tab: &mut Tab, name: &str, content: &str) -> Value {
    let answer = server.upload(name, content.as_bytes());
    let answer: Value = serde_json::from_str(&answer.text()).expect("an answer");
    let file = tab.open(answer["path"].as_str().expect("a path"));
    if file["records"].is_null() {
        tab.indexed(&file);
    }
    file
}

/// The names of the files in a session's folder of copies, without the random part.
fn copies_in(session: &std::path::Path) -> Vec<String> {
    let entries = fs::read_dir(session.join("copies")).into_iter().flatten();
    let names = entries.flatten().map(|entry| entry.file_name());
    let mut names: Vec<String> = names
        .map(|name| name.to_string_lossy()[32..].to_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_copy_goes_into_the_session() {
    let server = Place::new().start(&[]);
    let mut tab = server.tab();
    let file = drop_file(&server, &mut tab, "events.jsonl", &numbered_lines(200_000));
    let view = tab.view(&file);
    tab.ask("session.create", from_open("mine"));
    let window = tab.window(&view, json!({ "number": 9 }), 1, 1);
    assert_eq!(window["records"][0]["number"], 9);
    let hello = tab.ask("hello", json!({}));
    assert_eq!(hello["files"][0]["path"], file["path"]);
    let folder = folder_of(&server.place, "mine");
    assert_eq!(copies_in(&folder), [".jsonl", ".jsonl.name"]);
    drop(tab);
    let place = server.stop();
    fs::remove_dir_all(place.data().join("cache")).expect("the cache");
    let (hooks, _, _open) = no_indexing();
    let server = place.start_with(&["--session", "mine"], hooks);
    let hello = server.greeted_tab().1;
    let now = &hello["files"][0];
    assert_eq!(
        (&now["name"], &now["records"]),
        (&json!("events.jsonl"), &json!(200_000))
    );
    let state = state_in(&folder);
    assert_eq!(state["files"][0]["origin"]["from"], "dropped");
    // It is no name of the cache.
    let path = now["path"].as_str().expect("a path");
    assert!(PathBuf::from(path).starts_with(&folder));
}

#[test]
fn a_view_of_a_copy_is_remembered() {
    let server = Place::new().start(&[]);
    let mut tab = server.tab();
    let file = drop_file(&server, &mut tab, "events.jsonl", &numbered_lines(100));
    let answer = tab.ask("session.create", from_open("mine"));
    // The page knows only the one that is open.
    let path = file["path"].as_str().expect("a path");
    let mut seen = place_in(path, &json!([]), 0.25);
    seen["filter"] = "n > 7".into();
    let view = json!({ "active": path, "places": [seen] });
    let save = json!({ "session": answer["session"]["id"], "view": view });
    tab.ask("session.save", save);
    let hello = tab.ask("hello", json!({}));
    assert_eq!(hello["session"]["view"], view);
    // Reading it again leads to the one of the session.
    let read = tab.ask("file.reload", json!({ "file": file["id"] }))["file"].take();
    let new = read["path"].as_str().expect("a path").to_owned();
    assert_ne!(new, path);
    assert_eq!((&read["id"], &read["name"]), (&file["id"], &file["name"]));
    // The answer of a reload comes just before the session knows it.
    hello_that(&mut tab, "the place in the new file", |hello| {
        let view = &hello["session"]["view"];
        view["active"] == new && view["places"][0]["file"] == new
    });
    drop(tab);
    let server = server.stop().start(&["--session", "mine"]);
    let session = server.greeted_tab().1["session"].take();
    seen["file"] = new.as_str().into();
    assert_eq!(session["view"], json!({ "active": new, "places": [seen] }));
}

/// The program with standard input, and what it shows of it.
fn piped(args: &[&str], text: &str, has_ended: bool) -> (Program, Option<impl Write>, Tab, Value) {
    let args = [&["--port", "0", "--from-pipe"], args].concat();
    let (program, mut input) = Program::piped(Place::new(), &args);
    input.write_all(text.as_bytes()).expect("somebody reads");
    let input = (!has_ended).then_some(input);
    let (mut tab, _) = program.greeted_tab();
    let word = if has_ended { "ended" } else { "arriving" };
    let hello = hello_that(&mut tab, "the input", |hello| {
        let file = &hello["files"][0];
        file["input"] == word && !file["records"].is_null()
    });
    (program, input, tab, hello)
}

#[test]
fn a_pipe_that_still_runs() {
    let (program, input, mut tab, hello) = piped(&[], "1\n2\n", false);
    let view = tab.view(&hello["files"][0]);
    assert_eq!(tab.refused("session.create", from_open("mine")), "busy");
    assert_eq!(states(&mut tab), []);
    let mut fields = from_open("mine");
    fields["force"] = true.into();
    tab.ask("session.create", fields);
    // It is open, and not in the session.
    let hello = tab.ask("hello", json!({}));
    assert_eq!(hello["files"][0]["input"], "arriving");
    assert_eq!(hello["session"]["name"], "mine");
    let window = tab.window(&view, json!({ "number": 2 }), 1, 1);
    assert_eq!(window["records"][0]["text"], "2");
    let state = state_in(&folder_of(&program.place, "mine"));
    assert_eq!(state["files"], json!([]));
    // So leaving would lose it.
    assert_eq!(tab.refused("session.open", to(&Value::Null)), "busy");
    // When it has ended, a further session can have it.
    drop(input);
    hello_that(&mut tab, "the end of the input", |hello| {
        hello["files"][0]["input"] == "ended"
    });
    assert_eq!(tab.refused("session.open", to(&Value::Null)), "busy");
    tab.ask("session.create", from_open("two"));
    let state = state_in(&folder_of(&program.place, "two"));
    assert_eq!(names_in(&state), ["copy"]);
    // Nothing is lost any more.
    tab.ask("session.open", to(&Value::Null));
    assert!(is_empty(&program.place.folders().copies));
}

/// Saved without it, what still arrives stays with the session before.
#[test]
fn a_pipe_that_still_runs_stays_in_the_earlier_session() {
    let (program, input, mut tab, _) = piped(&["--session", "one"], "1\n2\n", false);
    assert_eq!(tab.refused("session.create", from_open("two")), "busy");
    let mut fields = from_open("two");
    fields["force"] = true.into();
    tab.ask("session.create", fields);
    let folders = ["one", "two"].map(|name| folder_of(&program.place, name));
    let mut input = input.expect("it is open");
    input.write_all(b"3\n").expect("somebody reads");
    drop(input);
    hello_that(&mut tab, "the end of the input", |hello| {
        let file = &hello["files"][0];
        file["input"] == "ended" && file["records"] == 3
    });
    let names = folders.each_ref().map(|folder| names_in(&state_in(folder)));
    assert_eq!(names, [vec!["copy".to_owned()], vec![]]);
    // A session has it, so nothing is lost and nobody is asked.
    tab.ask("session.open", to(&Value::Null));
    assert_eq!(copies_in(&folders[0]), ["", ".name"]);
    let one = id_of(&mut tab, "one");
    tab.ask("session.open", to(&one));
    let hello = hello_that(&mut tab, "the index", |hello| {
        hello["files"][0]["records"] == 3
    });
    assert_eq!(hello["files"][0]["input"], "ended");
}

#[test]
fn a_pipe_that_has_ended_goes_into_the_session() {
    let long = numbered_lines(200_000);
    for (text, args, kind, records) in [
        (long.as_str(), &[][..], "jsonl", 200_000),
        ("Starting server\n{\"a\":1}\n", &[], "jsonl", 2),
        ("{\"a\":1}", &["--as", "jsonl"], "jsonl", 1),
        ("[1,2,3]", &[], "json", 3),
    ] {
        let (program, _, mut tab, _) = piped(args, text, true);
        tab.ask("session.create", from_open("mine"));
        let folder = folder_of(&program.place, "mine");
        // It needs no lock: that of the session is enough.
        assert_eq!(copies_in(&folder), ["", ".name"]);
        let state = state_in(&folder);
        assert_eq!(state["files"][0]["origin"]["from"], "pipe");
        assert_eq!(state["files"][0]["kind"], kind);
        drop(tab);
        // An index that is large enough is saved right after the answer.
        let is_saved = || {
            let folders = fs::read_dir(folder.join("indexes")).into_iter().flatten();
            let files = folders.flatten().map(|entry| fs::read_dir(entry.path()));
            let names = files.flatten().flatten().flatten();
            let mut names = names.map(|entry| entry.file_name().to_string_lossy().into_owned());
            names.any(|name| name.ends_with(".index"))
        };
        if text.len() > 1_000 {
            wait_until("the index", is_saved);
        }
        let place = Arc::clone(&program.place);
        // Killed: the rest is on the disk already.
        drop(program);
        let place = Arc::into_inner(place).expect("nobody else has it");
        let _ = fs::remove_dir_all(place.data().join("cache"));
        let (hooks, gate, _open) = no_indexing();
        if text.len() < 1_000 {
            gate.open();
        }
        let server = place.start_with(&["--session", "mine"], hooks);
        let hello = if text.len() < 1_000 {
            indexed(&server)
        } else {
            server.greeted_tab().1
        };
        let file = &hello["files"][0];
        assert_eq!(
            json!([file["name"], file["input"], file["kind"], file["records"]]),
            json!([copies::STDIN_NAME.as_str(), "ended", kind, records])
        );
    }
}

#[test]
fn a_copy_of_an_earlier_session_stays_there() {
    let place = Place::new();
    fs::create_dir(place.path("in")).expect("a folder");
    let root = shown_path(&place.path("in"));
    let server = place.start(&["--session", "one", "--root", &root]);
    let mut tab = server.tab();
    let file = drop_file(&server, &mut tab, "x.jsonl", &numbered_lines(100));
    let view = tab.view(&file);
    tab.ask("session.create", from_open("two"));
    let folders = ["one", "two"].map(|name| folder_of(&server.place, name));
    for folder in &folders {
        assert_eq!(copies_in(folder), [".jsonl", ".jsonl.name"]);
    }
    let window = tab.window(&view, json!({ "number": 5 }), 1, 1);
    assert_eq!(window["records"][0]["text"], "{\"n\":5}");
    let old = PathBuf::from(file["path"].as_str().expect("a path"));
    assert!(old.starts_with(&folders[0]));
    // Its folder is allowed as long as the file is open.
    assert_eq!(tab.open(&shown_path(&old))["id"], file["id"]);
    let read = tab.ask("file.reload", json!({ "file": file["id"] }))["file"].take();
    let new = PathBuf::from(read["path"].as_str().expect("a path"));
    assert!(new.starts_with(&folders[1]));
    let again = json!({ "path": shown_path(&old) });
    assert_eq!(tab.refused("file.open", again), "outside_root");
    // Closing takes it out of the open session only.
    tab.ask("file.close", json!({ "file": file["id"] }));
    wait_gone(&new);
    assert!(old.exists());
    let one = id_of(&mut tab, "one");
    tab.ask("session.open", to(&one));
    let hello = tab.ask("hello", json!({}));
    assert_eq!(open(&hello), ["x.jsonl"]);
    assert_eq!(hello["files"][0]["path"], shown_path(&old));
}

#[test]
fn a_session_from_a_session() {
    let place = Place::new();
    for (name, text) in [("p/a.jsonl", "{\"n\":1}\n"), ("p/b.json", "{\"list\":[1]}")] {
        place.write(name, text.repeat(if name == "p/a.jsonl" { 100 } else { 1 }));
    }
    let sessions = place.path("p/sessions");
    let mut state = state_of("one", &["./a.jsonl", "./gone.json", "./b.json"]);
    state["files"][0]["indexed"] = json!([{ "container": [], "fields": ["n"] }]);
    state["files"][0]["origin"] = json!({ "from": "folder", "path": "." });
    let mut inside = place_in("./b.json", &json!(["1"]), 0.0);
    inside["filter"] = "n > 1".into();
    let gone = place_in("./gone.json", &json!([]), 0.75);
    state["view"] = json!({ "active": "./b.json", "places": [inside, gone] });
    state["named"] =
        json!([{ "file": format!("{:016x}", 3), "container": ["1"], "names": ["list"] }]);
    state["history"] = json!([
        { "text": "n == 1", "starred": false }, { "text": "n == 2", "starred": true },
    ]);
    forge(&sessions, "one-12345678", &state);
    // An index on a field, which only its own session has.
    let field = sessions.join("one-12345678/indexes/0000000000000001/00000000000000aa");
    let folder = sessions.to_str().expect("a path").to_owned();
    let server = place.start(&in_folder(&folder, "one"));
    fs::create_dir_all(&field).expect("a folder");
    let hello = indexed(&server);
    let mut tab = server.tab();
    let view = tab.view(&hello["files"][0]);
    let session = tab.ask("session.create", from_open("two"))["session"].take();
    // Everything is as it was.
    for field in ["view", "missing"] {
        assert_eq!(session[field], hello["session"][field], "{field}");
        assert_ne!(session[field], json!([]), "{field}");
    }
    assert_eq!(session["view"]["places"].as_array().map(Vec::len), Some(2));
    assert_eq!(tab.ask("hello", json!({}))["files"], hello["files"]);
    tab.window(&view, json!({ "number": 1 }), 1, 1);
    let history = tab.ask("prefs.get", json!({}))["history"].take();
    assert_eq!(history, json!([{ "text": "n == 2", "starred": true }]));
    let all = [("one", "free"), ("two", "open")];
    assert_eq!(sorted(states(&mut tab)), pairs(&all));

    let old = state_in(&sessions.join("one-12345678"));
    assert_eq!(names_in(&old), ["a.jsonl", "gone.json", "b.json"]);
    assert_eq!(old["history"], state["history"]);
    let id = session["id"].as_str().expect("an id");
    let new = state_in(&sessions.join(id));
    assert_eq!(names_in(&new), names_in(&old));
    for at in 0..3 {
        let (one, two) = (&old["files"][at], &new["files"][at]);
        assert_ne!(one["key"], two["key"]);
        for field in ["path", "origin", "indexed"] {
            assert_eq!(one.get(field), two.get(field), "{field} of file {at}");
        }
    }
    assert_eq!(new["view"], old["view"]);
    assert_eq!(new["named"][0]["file"], new["files"][2]["key"]);
    assert!(field.exists());
    let indexes = sessions.join(id).join("indexes");
    // The states of the two open files follow the answer, and nothing else does.
    let names = || {
        let folders = fs::read_dir(&indexes).into_iter().flatten().flatten();
        let files = folders.map(|folder| fs::read_dir(folder.path()));
        let files = files.flatten().flatten().flatten();
        let names = files.map(|entry| entry.file_name().to_string_lossy().into_owned());
        names.collect::<Vec<_>>()
    };
    wait_until("the states of the files", || {
        names() == ["identity", "identity"]
    });
    // The missing file can be mended here.
    fs::write(server.path("p/gone.json"), "[1]").expect("it is written");
    let path = session["missing"][0]["path"].clone();
    tab.ask("session.mend", json!({ "files": [path], "how": "open" }));
    let hello = tab.ask("hello", json!({}));
    assert_eq!(open(&hello).len(), 3);
}

#[test]
fn a_refused_name_makes_nothing() {
    let server = two_sessions(Hooks::default());
    let (mut tab, hello) = server.greeted_tab();
    let before = states(&mut tab);
    for (name, code) in [
        ("a/b", "bad_name"),
        ("", "bad_name"),
        ("A", "exists"),
        ("b", "exists"),
    ] {
        assert_eq!(tab.refused("session.create", from_open(name)), code);
    }
    assert_eq!(states(&mut tab), before);
    let now = tab.ask("hello", json!({}));
    assert_eq!(now["session"]["id"], hello["session"]["id"]);
    assert_eq!(open(&now), open(&hello));
    assert!(!tab.names().iter().any(|name| name.contains("updated")));
}

/// Without permission, which root would not notice.
#[cfg(unix)]
#[test]
fn a_session_that_cannot_be_written_makes_nothing() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;

    const NOBODY: u32 = 65_534;
    let place = Place::new();
    place.write("a.json", "[1]");
    let place = place.start(&["--session", "a", "a.json"]).stop();
    let mut command = Program::command();
    let top = place.data().parent().expect("a folder").to_owned();
    if fs::metadata(&top).expect("the folder").uid() == 0 {
        // The other user need not be able to enter the folder of the program.
        let program = top.join("bigjson");
        fs::copy(command.get_program(), &program).expect("the program");
        command = std::process::Command::new(program);
        let mut waiting = vec![top];
        while let Some(path) = waiting.pop() {
            chown(&path, Some(NOBODY), Some(NOBODY)).expect("another owner");
            if path.is_dir() {
                let entries = fs::read_dir(&path).expect("a folder").flatten();
                waiting.extend(entries.map(|entry| entry.path()));
            }
        }
        command.uid(NOBODY).gid(NOBODY);
    }
    let sessions = place.folders().sessions;
    let args = ["--port", "0", "--session", "a"];
    let program = Program::spawn(place, &args, &mut command, Stdio::null());
    let (mut tab, hello) = program.greeted_tab();
    let set = |mode| fs::set_permissions(&sessions, fs::Permissions::from_mode(mode));
    set(0o500).expect("other bits");
    let code = tab.refused("session.create", from_open("b"));
    set(0o700).expect("other bits");
    assert_eq!(code, "write_failed");
    let now = tab.ask("hello", json!({}));
    assert_eq!(now["session"], hello["session"]);
    assert_eq!(open(&now), ["a.json"]);
    let left = fs::read_dir(&sessions).expect("the folder").count();
    assert_eq!(left, 1, "something is left of the new session");
    tab.ask("session.create", from_open("b"));
}

/// Copying can take long. It ends with the tab that has asked for it.
#[test]
fn a_copying_that_is_cut_off_leaves_nothing() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let place = Place::new();
    place.write("a.json", "[1]");
    let server = place.start_with(
        &["--session", "one", "a.json"],
        Hooks {
            copy_gate: Some(gate.clone()),
            ..Hooks::default()
        },
    );
    let mut tab = server.tab();
    let file = drop_file(&server, &mut tab, "x.jsonl", "1\n2\n");
    let mut asker = server.tab();
    asker.send("session.create", from_open("two"));
    wait_until("the copying", || gate.waiting() == 1);
    // The others work on, and close the file that is being copied.
    let view = tab.view(&file);
    tab.window(&view, json!({ "number": 1 }), 1, 1);
    drop(asker);
    wait_until("the end of the new session", || {
        all_in(&server.place.folders().sessions).len() == 1
    });
    assert_eq!(gate.waiting(), 0);
    let hello = tab.ask("hello", json!({}));
    assert_eq!(hello["session"]["name"], "one");
    assert_eq!(open(&hello), ["a.json", "x.jsonl"]);
    // The next one goes through, with a file less.
    let request = tab.send("session.create", from_open("two"));
    wait_until("the copying", || gate.waiting() == 1);
    let mut other = server.tab();
    other.ask("file.close", json!({ "file": file["id"] }));
    let path = shown_path(&server.path("late.json"));
    fs::write(server.path("late.json"), "[1]").expect("it is written");
    other.open(&path);
    gate.open();
    assert_eq!(tab.answer(request)["session"]["name"], "two");
    let state = state_in(&folder_of(&server.place, "two"));
    assert_eq!(names_in(&state), ["a.json", "late.json"]);
    let hello = tab.ask("hello", json!({}));
    assert_eq!(open(&hello), ["a.json", "late.json"]);
}

/// The clean-up fails, too, and that is not what the user hears.
#[test]
fn the_first_reason_is_told() {
    let gate = Gate::new();
    let hooks = Hooks {
        copy_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let _open = OpenAtEnd(gate.clone());
    let mut tab = server.tab();
    drop_file(&server, &mut tab, "x.jsonl", "1\n2\n");
    let request = tab.send("session.create", from_open("mine"));
    wait_until("the copying", || gate.waiting() == 1);
    let folder = folder_of(&server.place, "mine");
    fs::remove_dir_all(&folder).expect("somebody deletes it");
    fs::write(&folder, "").expect("a file");
    gate.open();
    let error = tab.answer(request);
    assert_eq!(error["code"], "write_failed", "{error}");
}

// --------------------------------------------------- a session that is not saved

/// The sessions `a` and `b`, and `late.json` in `a`, which cannot be written any more, by
/// no user. Nothing is written by itself.
fn unsaved() -> (Server, PathBuf) {
    unsaved_with(Hooks::default())
}

fn unsaved_with(hooks: Hooks) -> (Server, PathBuf) {
    let server = two_sessions(Hooks {
        clock: Some(Clock::new()),
        ..hooks
    });
    let in_the_way = folder_of(&server.place, "a").join("session.jsonl.new");
    fs::create_dir(&in_the_way).expect("a folder");
    let late = server.write("late.json", "[1]");
    server.tab().open(&late);
    (server, in_the_way)
}

#[test]
fn what_cannot_be_saved_is_not_left_without_a_question() {
    let (server, in_the_way) = unsaved();
    let (mut tab, hello) = server.greeted_tab();
    let b = id_of(&mut tab, "b");
    let all = ["a.jsonl", "c.json", "late.json"];
    let new = |files: &str| json!({ "name": "new", "files": files });
    // Asked again, it says so again.
    for _ in 0..2 {
        for (name, fields) in [
            ("session.open", to(&b)),
            ("session.open", to(&Value::Null)),
            ("session.create", new("none")),
            ("session.create", new("current")),
        ] {
            let request = tab.send(name, fields);
            let error = tab.answer(request);
            assert_eq!(error["code"], "unsaved", "{error}");
            let message = error["message"].as_str().expect("text");
            assert!(
                message.starts_with(&asked_alone("a")) && message.ends_with(&lose_changed()),
                "{message}"
            );
        }
    }
    // Nothing has changed, and nobody was told anything.
    let now = tab.ask("hello", json!({}));
    assert_eq!(open(&now), all);
    assert_eq!(now["session"]["id"], hello["session"]["id"]);
    assert_eq!(
        sorted(states(&mut tab)),
        pairs(&[("a", "open"), ("b", "free")])
    );
    tab.settle();
    assert!(!tab.waiting.iter().any(is_other), "{:?}", tab.names());
    // When there is room again, nothing is lost.
    fs::remove_dir(&in_the_way).expect("it goes");
    tab.ask("session.open", to(&b));
    let state = state_in(&folder_of(&server.place, "a"));
    assert_eq!(names_in(&state), all);
}

#[test]
fn what_cannot_be_saved_is_left_by_force() {
    for name in ["session.open", "session.create"] {
        let (server, _) = unsaved();
        let mut tab = server.tab();
        let b = id_of(&mut tab, "b");
        let fields = if name == "session.open" {
            by_force(&b)
        } else {
            json!({ "name": "new", "files": "current", "force": true })
        };
        tab.ask(name, fields);
        // It was not told before.
        let error = tab.event("error");
        assert_eq!(error["code"], "write_failed", "{error}");
        let state = state_in(&folder_of(&server.place, "a"));
        assert_eq!(names_in(&state), ["a.jsonl", "c.json"]);
    }
}

/// `force` answers all questions, so the user has to know all of them.
#[test]
fn both_reasons_are_told_at_once() {
    let gate = PassGate::new();
    let _open = OpenPassesAtEnd(gate.clone());
    let (server, _) = unsaved_with(Hooks {
        pass_gate: Some(gate.clone()),
        ..Hooks::default()
    });
    let hello = indexed(&server);
    let (mut tab, mut other) = (server.tab(), server.tab());
    let view = tab.filter(&hello["files"][0], "n > 5");
    let target = shown_path(&server.path("x.jsonl"));
    let fields = json!({ "view": view["id"], "format": "jsonl", "path": target });
    tab.send("export", fields);
    let new = json!({ "name": "new", "files": "none" });
    let mut message = |name: &str, fields: Value| {
        let request = other.send(name, fields);
        let error = other.answer(request);
        assert_eq!(error["code"], "unsaved", "{error}");
        error["message"].as_str().expect("text").to_owned()
    };
    let until = Instant::now() + Duration::from_secs(20);
    while message("session.create", new.clone()).starts_with(&asked_alone("a")) {
        assert!(Instant::now() < until, "the export does not begin");
    }
    for (name, fields) in [("session.open", to(&Value::Null)), ("session.create", new)] {
        let message = message(name, fields);
        assert!(
            is_both(&message, &quitting::EXPORT_RUNS, "a", &sessions::LOSE_BOTH),
            "{message}"
        );
    }
}

#[test]
fn a_pipe_and_an_unsaved_session_are_told_at_once() {
    let (program, _input, mut tab, hello) = piped(&["--session", "one"], "1\n2\n", false);
    let folder = folder_of(&program.place, "one");
    fs::create_dir(folder.join("session.jsonl.new")).expect("a folder");
    let path = hello["files"][0]["path"].as_str().expect("a path");
    save(&mut tab, path, &[place_in(path, &json!([]), 0.5)]);
    for (name, fields, reason, question) in [
        (
            "session.open",
            to(&Value::Null),
            &quitting::DATA_COMES,
            &sessions::LOSE_BOTH,
        ),
        (
            "session.create",
            from_open("two"),
            &quitting::DATA_COMES,
            &sessions::GO_ON_AND_LOSE,
        ),
    ] {
        let request = tab.send(name, fields);
        let error = tab.answer(request);
        assert_eq!(error["code"], "unsaved", "{error}");
        let message = error["message"].as_str().expect("text");
        assert!(is_both(message, reason, "one", question), "{message}");
    }
}

// -------------------------------------------------------------- pending changes

/// Holds a save before it writes, as a slow disk does: nobody can stop it there.
struct SlowDisk(Gate);

impl SaveWatch for SlowDisk {
    fn before(&self, step: SaveStep) -> std::io::Result<()> {
        if step == SaveStep::Write(0) {
            self.0.wait(&Cancel::new());
        }
        Ok(())
    }
}

/// Puts a new record before the first one.
fn change(tab: &mut Tab, file: &Value) {
    let request = send_change(tab, file);
    let answer = tab.answer(request);
    assert_eq!(answer.get("ev"), None, "{answer}");
}

fn send_change(tab: &mut Tab, file: &Value) -> u64 {
    tab.view(file);
    let insert = json!({ "kind": "insert", "container": [], "after": null, "text": "7" });
    tab.send(
        "change.add",
        json!({ "file": file["id"], "change": insert }),
    )
}

/// The code and the sentence of a request that fails.
fn told(tab: &mut Tab, op: &str, fields: Value) -> (String, String) {
    let request = tab.send(op, fields);
    let error = tab.answer(request);
    let text = |field: &str| error[field].as_str().unwrap_or_default().to_owned();
    (text("code"), text("message"))
}

fn busy(question: impl std::fmt::Display) -> (String, String) {
    ("busy".to_owned(), question.to_string())
}

fn empty(force: bool) -> Value {
    json!({ "name": "new", "files": "none", "force": force })
}

/// The numbers of changes of the open files.
fn pending(tab: &mut Tab) -> Vec<Value> {
    let hello = tab.ask("hello", json!({}));
    let files = hello["files"].as_array().expect("a list");
    files.iter().map(|file| file["pending"].clone()).collect()
}

/// Sends an export that will wait at the gate of the passes.
fn begin_export(server: &Server, tab: &mut Tab, file: &Value) -> u64 {
    let view = tab.filter(file, "n > 5");
    let target = shown_path(&server.path("x.jsonl"));
    let fields = json!({ "view": view["id"], "format": "jsonl", "path": target });
    tab.send("export", fields)
}

#[test]
fn leaving_asks_for_pending_changes() {
    for count in [1, 3] {
        for way in ["open", "leave", "make"] {
            let server = two_sessions(Hooks::default());
            let mut tab = server.tab();
            tab.open(&server.write("d.jsonl", "1\n"));
            let hello = tab.ask("hello", json!({}));
            let files = hello["files"].as_array().expect("a list");
            for file in &files[..count] {
                change(&mut tab, file);
            }
            let question = if count == 1 {
                editing::discard_and_switch("a.jsonl")
            } else {
                editing::discard_all_and_switch("a.jsonl", 2)
            };
            let b = id_of(&mut tab, "b");
            let (op, fields, forced) = match way {
                "open" => ("session.open", to(&b), by_force(&b)),
                "leave" => ("session.open", to(&Value::Null), by_force(&Value::Null)),
                _ => ("session.create", empty(false), empty(true)),
            };
            // Without a yes it is asked as often as it is tried.
            for _ in 0..2 {
                assert_eq!(told(&mut tab, op, fields.clone()), busy(&question));
            }
            // One that is open is not deleted at all.
            let a = id_of(&mut tab, "a");
            assert_eq!(tab.refused("session.delete", to(&a)), "busy");
            let left = pending(&mut tab);
            assert_eq!(left.iter().filter(|left| **left == 1).count(), count);
            assert_eq!(states(&mut tab).len(), 2);
            tab.ask(op, forced);
            let names: &[&str] = if way == "open" { &["b.json"] } else { &[] };
            assert_eq!(open(&tab.ask("hello", json!({}))), names);
            let content = fs::read_to_string(server.path("a.jsonl")).expect("the file");
            assert_eq!(content, numbered_lines(LINES));
        }
    }
}

/// With the open files nothing is closed, so nothing is asked and nothing is lost.
#[test]
fn a_session_from_open_files_keeps_the_changes() {
    let server = two_sessions(Hooks::default());
    let (mut tab, hello) = server.greeted_tab();
    change(&mut tab, &hello["files"][0]);
    tab.ask("session.create", from_open("mine"));
    assert_eq!(pending(&mut tab), [json!(1), json!(0)]);
}

#[test]
fn a_name_with_a_full_stop() {
    let (server, _) = unsaved();
    let mut tab = server.tab();
    let file = tab.open(&server.write("a. b.jsonl", "1\n"));
    change(&mut tab, &file);
    let (code, message) = told(&mut tab, "session.open", to(&Value::Null));
    assert_eq!(code, "unsaved");
    let fact = quitting::has_changes("a. b.jsonl");
    let begins = format!("{fact}, and the {}", not_saved_of("a"));
    assert!(message.starts_with(&begins), "{message}");
    assert!(message.ends_with(sessions::LOSE_BOTH.as_str()), "{message}");
}

#[test]
fn leaving_while_saving() {
    let gate = Gate::new();
    let server = two_sessions(Hooks {
        save_watch: Some(Arc::new(SlowDisk(gate.clone()))),
        ..Hooks::default()
    });
    let _open = OpenAtEnd(gate.clone());
    let (mut tab, hello) = server.greeted_tab();
    let mut other = server.tab();
    let file = &hello["files"][0];
    change(&mut other, file);
    // It was asked about the changes, and not about a save.
    let changes = editing::discard_and_switch("a.jsonl");
    let leave = |tab: &mut Tab, force: bool| {
        let fields = json!({ "session": null, "force": force });
        told(tab, "session.open", fields)
    };
    assert_eq!(leave(&mut tab, false), busy(&changes));
    let save = other.send("save", json!({ "file": file["id"] }));
    wait_until("the save", || gate.waiting() == 1);
    let question = editing::stop_save_and_switch("a.jsonl");
    assert_eq!(leave(&mut tab, true), busy(&question));
    assert_eq!(leave(&mut tab, false), busy(&question));
    // Nothing was stopped by the questions.
    assert_eq!(gate.waiting(), 1);
    assert_eq!(leave(&mut tab, true), (String::new(), String::new()));
    assert_eq!(open(&tab.ask("hello", json!({}))), [""; 0]);
    let error = other.answer(save);
    assert_eq!(error["code"], "not_open", "{error}");
    gate.open();
    let folder = server.path("a.jsonl");
    let folder = folder.parent().expect("a folder");
    wait_until("the end of the save", || {
        fs::read_dir(folder).expect("the folder").count() == 3
    });
    let content = fs::read_to_string(server.path("a.jsonl")).expect("the file");
    assert_eq!(content, numbered_lines(LINES));
}

/// The save has ended before the user says yes: nothing would be lost any more.
#[test]
fn a_save_that_is_done_is_no_question() {
    let gate = Gate::new();
    let server = two_sessions(Hooks {
        save_watch: Some(Arc::new(SlowDisk(gate.clone()))),
        ..Hooks::default()
    });
    let _open = OpenAtEnd(gate.clone());
    let (mut tab, hello) = server.greeted_tab();
    change(&mut tab, &hello["files"][0]);
    let save = tab.send("save", json!({ "file": hello["files"][0]["id"] }));
    wait_until("the save", || gate.waiting() == 1);
    assert_eq!(tab.refused("session.open", to(&Value::Null)), "busy");
    gate.open();
    assert_eq!(tab.answer(save).get("ev"), None);
    tab.ask("session.open", to(&Value::Null));
    let content = fs::read_to_string(server.path("a.jsonl")).expect("the file");
    assert!(content.starts_with("7\n{\"n\":1}\n"));
}

/// A server whose exports wait, with `a.jsonl` indexed and in two tabs.
fn with_waiting_exports(hooks: Hooks) -> (Server, OpenPassesAtEnd, Value) {
    let gate = PassGate::new();
    let open = OpenPassesAtEnd(gate.clone());
    let (server, in_the_way) = unsaved_with(Hooks {
        pass_gate: Some(gate),
        ..hooks
    });
    fs::remove_dir(in_the_way).expect("it goes");
    let file = indexed(&server)["files"][0].clone();
    (server, open, file)
}

/// Waits until `export` counts as one that runs, by asking.
fn export_runs(server: &Server) {
    let mut tab = server.tab();
    wait_until_asked(&mut tab, sessions::EXPORT_RUNNING.as_str());
}

fn wait_until_asked(tab: &mut Tab, question: &str) {
    let until = Instant::now() + Duration::from_secs(20);
    while told(tab, "session.create", empty(false)).1 != question {
        assert!(Instant::now() < until, "not asked in time: {question}");
        assert_eq!(states(tab).len(), 2, "the session was left");
    }
}

#[test]
fn an_export_and_changes_are_told_together() {
    let (server, _open, file) = with_waiting_exports(Hooks::default());
    let (mut tab, mut other) = (server.tab(), server.tab());
    change(&mut other, &file);
    begin_export(&server, &mut other, &file);
    let both = "a.jsonl has pending changes, and an export is running. Switch, and lose both?";
    wait_until_asked(&mut tab, both);
    assert_eq!(told(&mut tab, "session.open", to(&Value::Null)), busy(both));
    tab.ask("session.open", by_force(&Value::Null));
}

/// The export has the changes in it, or those that a save has written since: then only the
/// export would be lost. A yes stops it, and nothing of it stays beside the files.
#[test]
fn a_yes_stops_an_export_with_changes() {
    let both = "a.jsonl has pending changes, and an export is running. Switch, and lose both?";
    let only = sessions::EXPORT_RUNNING.as_str();
    for (is_saved, question) in [(false, both), (true, only)] {
        let (server, open, file) = with_waiting_exports(Hooks::default());
        let names = || {
            let folder = server.path("a.jsonl");
            let entries = fs::read_dir(folder.parent().expect("a folder")).expect("the folder");
            let names = entries.map(|entry| entry.expect("an entry").file_name());
            let mut names: Vec<_> = names.collect();
            names.sort();
            names
        };
        let before = names();
        let (mut tab, mut other) = (server.tab(), server.tab());
        change(&mut other, &file);
        let export = begin_export(&server, &mut other, &file);
        wait_until("its temporary file", || names().len() == before.len() + 1);
        if is_saved {
            other.ask("save", json!({ "file": file["id"] }));
        }
        let content = fs::read(server.path("a.jsonl")).expect("the file");
        assert_eq!(content.starts_with(b"7\n"), is_saved);
        wait_until_asked(&mut tab, question);
        assert!(!other.waiting.iter().any(|message| message["re"] == export));
        // The yes is for the question of a switch.
        let asked = told(&mut tab, "session.open", to(&Value::Null));
        assert_eq!(asked, busy(question));
        tab.ask("session.open", by_force(&Value::Null));
        assert_eq!(other.answer(export)["code"], "cancelled", "{is_saved}");
        drop(open);
        wait_until("the end of its file", || names() == before);
        assert_eq!(fs::read(server.path("a.jsonl")).expect("the file"), content);
    }
}

#[test]
fn a_yes_is_for_the_question_that_was_asked() {
    let (server, _open, file) = with_waiting_exports(Hooks::default());
    let (mut tab, mut other) = (server.tab(), server.tab());
    let export = begin_export(&server, &mut other, &file);
    export_runs(&server);
    let asked = told(&mut tab, "session.open", to(&Value::Null));
    assert_eq!(asked, busy(&sessions::EXPORT_RUNNING));
    change(&mut other, &file);
    let both = "a.jsonl has pending changes, and an export is running. Switch, and lose both?";
    let forced = by_force(&Value::Null);
    assert_eq!(told(&mut tab, "session.open", forced.clone()), busy(both));
    assert_eq!(pending(&mut tab)[0], 1);
    // A question of another tab is none of this one.
    let mut third = server.tab();
    assert_eq!(told(&mut third, "session.open", forced.clone()), busy(both));
    // More of a file that it was asked about.
    change(&mut other, &file);
    assert_eq!(told(&mut tab, "session.open", forced.clone()), busy(both));
    assert_eq!(pending(&mut tab)[0], 2);
    assert!(!other.waiting.iter().any(|message| message["re"] == export));
    tab.ask("session.open", forced);
    assert_eq!(other.answer(export)["code"], "cancelled");
    assert_eq!(pending(&mut tab), [Value::Null; 0]);
}

/// The other way round: the yes was for the changes, and then an export began.
#[test]
fn a_yes_to_changes_stops_no_export() {
    let (server, _open, file) = with_waiting_exports(Hooks::default());
    let (mut tab, mut other) = (server.tab(), server.tab());
    change(&mut other, &file);
    assert_eq!(
        told(&mut tab, "session.open", to(&Value::Null)),
        busy(editing::discard_and_switch("a.jsonl"))
    );
    begin_export(&server, &mut other, &file);
    let both = "a.jsonl has pending changes, and an export is running. Switch, and lose both?";
    let mut third = server.tab();
    wait_until_asked(&mut third, both);
    let forced = by_force(&Value::Null);
    assert_eq!(told(&mut tab, "session.open", forced.clone()), busy(both));
    tab.ask("session.open", forced);
}

/// What the tab was asked is about files that another tab has closed since.
#[test]
fn a_question_of_before_the_switch() {
    let (server, _open, file) = with_waiting_exports(Hooks::default());
    let (mut tab, mut other) = (server.tab(), server.tab());
    begin_export(&server, &mut other, &file);
    export_runs(&server);
    assert_eq!(tab.refused("session.open", to(&Value::Null)), "busy");
    let a = id_of(&mut tab, "a");
    let b = id_of(&mut tab, "b");
    // The other tab was asked nothing, and nothing but the export is there.
    other.ask("session.open", by_force(&b));
    other.ask("session.open", to(&a));
    let file = indexed(&server)["files"][0].clone();
    begin_export(&server, &mut other, &file);
    export_runs(&server);
    let forced = by_force(&Value::Null);
    assert_eq!(tab.refused("session.open", forced.clone()), "busy");
    tab.ask("session.open", forced);
}

#[test]
fn a_force_without_a_question() {
    let server = two_sessions(Hooks::default());
    let (mut tab, hello) = server.greeted_tab();
    let b = id_of(&mut tab, "b");
    change(&mut tab, &hello["files"][0]);
    let question = busy(editing::discard_and_switch("a.jsonl"));
    assert_eq!(told(&mut tab, "session.open", by_force(&b)), question);
    assert_eq!(pending(&mut tab), [json!(1), json!(0)]);
    assert_eq!(told(&mut tab, "session.create", empty(true)).0, "");
    // Nothing is pending, and the answer of before is used up.
    tab.ask("session.open", by_force(&b));
    let file = tab.ask("hello", json!({}))["files"][0].take();
    assert_eq!(file["name"], "b.json");
}

/// A yes is good for one switch only.
#[test]
fn a_yes_is_used_up() {
    let server = two_sessions(Hooks::default());
    let (mut tab, hello) = server.greeted_tab();
    let (a, b) = (id_of(&mut tab, "a"), id_of(&mut tab, "b"));
    change(&mut tab, &hello["files"][0]);
    assert_eq!(tab.refused("session.open", to(&b)), "busy");
    tab.ask("session.open", by_force(&b));
    tab.ask("session.open", to(&a));
    let file = tab.ask("hello", json!({}))["files"][0].take();
    change(&mut tab, &file);
    assert_eq!(tab.refused("session.open", by_force(&b)), "busy");
}

#[test]
fn a_session_that_cannot_be_written() {
    let gate = PassGate::new();
    let _open = OpenPassesAtEnd(gate.clone());
    let (server, _) = unsaved_with(Hooks {
        pass_gate: Some(gate.clone()),
        ..Hooks::default()
    });
    let file = indexed(&server)["files"][0].clone();
    let (mut tab, mut other) = (server.tab(), server.tab());
    let leave = |tab: &mut Tab, force: bool| {
        let fields = json!({ "session": null, "force": force });
        let (code, message) = told(tab, "session.open", fields);
        assert_eq!(code, "unsaved", "{message}");
        message
    };
    let message = leave(&mut tab, false);
    assert!(message.starts_with(&asked_alone("a")), "{message}");
    // The yes to that is none to the changes that have come since.
    change(&mut other, &file);
    let session = not_saved_of("a");
    let message = leave(&mut tab, true);
    let begins = format!("a.jsonl has pending changes, and the {session}");
    assert!(message.starts_with(&begins), "{message}");
    assert!(message.ends_with("Switch, and lose both?"), "{message}");
    begin_export(&server, &mut other, &file);
    let begins = format!("a.jsonl has pending changes, an export is running, and the {session}");
    let until = Instant::now() + Duration::from_secs(20);
    let message = loop {
        let message = leave(&mut tab, false);
        if message.starts_with(&begins) {
            break message;
        }
        assert!(Instant::now() < until, "{message}");
    };
    assert!(
        message.ends_with("Switch, and lose all of it?"),
        "{message}"
    );
    tab.ask("session.open", by_force(&Value::Null));
}

/// What was piped in goes with its file when no session has it, also while more is coming. A yes
/// to the end of the reading alone would not say so.
#[test]
fn open_input_does_not_hide_that_no_session_has_the_data() {
    let both = "Piped data is still arriving, and it is in no session. Switch, and lose both?";
    for is_beside_a_session in [false, true] {
        let (program, _input, mut tab, _) = piped(&[], "1\n2\n", false);
        if is_beside_a_session {
            assert_eq!(tab.refused("session.create", from_open("mine")), "busy");
            let fields = json!({ "name": "mine", "files": "current", "force": true });
            tab.ask("session.create", fields);
        }
        assert_eq!(told(&mut tab, "session.create", empty(false)), busy(both));
        if is_beside_a_session {
            // Without a session there is none to be left.
            assert_eq!(told(&mut tab, "session.open", to(&Value::Null)), busy(both));
        }
        let copies = program.place.folders().copies;
        assert!(!is_empty(&copies));
        tab.ask("session.create", empty(true));
        wait_until("the end of the copy", || is_empty(&copies));
    }
}

/// Another tab has made a session from the open files since. That one cannot be written either,
/// and nobody was asked about it.
#[test]
fn a_yes_about_one_session_is_none_about_the_next() {
    let (server, _) = unsaved();
    let (mut tab, mut other) = (server.tab(), server.tab());
    let (code, message) = told(&mut tab, "session.open", to(&Value::Null));
    assert_eq!(code, "unsaved");
    assert!(message.starts_with(&asked_alone("a")), "{message}");
    assert_eq!(other.refused("session.create", from_open("yy")), "unsaved");
    let fields = json!({ "name": "yy", "files": "current", "force": true });
    other.ask("session.create", fields);
    let folder = folder_of(&server.place, "yy");
    fs::create_dir(folder.join("session.jsonl.new")).expect("a folder");
    other.open(&server.write("d.jsonl", "1\n"));
    let forced = by_force(&Value::Null);
    let (code, message) = told(&mut tab, "session.open", forced.clone());
    assert_eq!(code, "unsaved", "{message}");
    assert!(message.starts_with(&asked_alone("yy")), "{message}");
    assert_eq!(pending(&mut tab).len(), 4);
    tab.ask("session.open", forced);
}

/// A step takes its time between the request and the moment in which its change is seen.
#[test]
fn a_change_on_its_way_is_not_lost() {
    let gate = Gate::new();
    gate.open();
    let server = two_sessions(Hooks {
        step_gate: Some(gate.clone()),
        ..Hooks::default()
    });
    let _open = OpenAtEnd(gate.clone());
    let (mut tab, hello) = server.greeted_tab();
    let file = &hello["files"][0];
    let changes = busy(editing::discard_and_switch("a.jsonl"));
    // One behind the other, as a page can send them.
    for round in 1..=20 {
        let step = send_change(&mut tab, file);
        assert_eq!(told(&mut tab, "session.open", to(&Value::Null)), changes);
        assert_eq!(tab.answer(step).get("ev"), None);
        assert_eq!(pending(&mut tab)[0], round);
    }
    tab.ask("change.discard", json!({ "file": file["id"] }));

    // One that takes long is a question of its own, for another tab too.
    let mut other = server.tab();
    let runs = busy(&quitting::STOP_CHANGE_AND_SWITCH);
    gate.close();
    let step = send_change(&mut tab, file);
    wait_until("the step", || gate.waiting() == 1);
    let forced = by_force(&Value::Null);
    assert_eq!(told(&mut other, "session.open", to(&Value::Null)), runs);
    assert_eq!(gate.waiting(), 1);
    // It is made before the yes: that is a change with a name now.
    gate.open();
    assert_eq!(tab.answer(step).get("ev"), None);
    assert_eq!(told(&mut other, "session.open", forced.clone()), changes);
    assert_eq!(pending(&mut tab)[0], 1);

    // On a disk that hangs, a yes leaves all the same.
    gate.close();
    let step = send_change(&mut tab, file);
    wait_until("the step", || gate.waiting() == 1);
    let both = "a.jsonl has pending changes, and a change is being made. Switch, and lose both?";
    assert_eq!(told(&mut other, "session.open", forced.clone()), busy(both));
    other.ask("session.open", forced);
    assert_eq!(tab.answer(step)["code"], "not_open");
    gate.open();
    let content = fs::read_to_string(server.path("a.jsonl")).expect("the file");
    assert_eq!(content, numbered_lines(LINES));
}

/// A change and a switch without a yes in the same moment. Either the switch sees the change and
/// asks, or the change is refused. Never is it made and gone.
#[test]
fn a_switch_and_a_change_at_once() {
    let server = two_sessions(Hooks::default());
    let (mut one, mut two) = (server.tab(), server.tab());
    let (a, b) = (id_of(&mut one, "a"), id_of(&mut one, "b"));
    for round in 0..60 {
        let file = one.ask("hello", json!({}))["files"][0].take();
        one.view(&file);
        two.settle();
        let insert = json!({ "kind": "insert", "container": [], "after": null, "text": "7" });
        let fields = json!({ "file": file["id"], "change": insert });
        let (first, second) = if round % 2 == 0 {
            let change = one.send("change.add", fields);
            (change, two.send("session.open", to(&b)))
        } else {
            let switch = two.send("session.open", to(&b));
            (one.send("change.add", fields), switch)
        };
        let is_made = one.answer(first).get("ev").is_none();
        let is_left = two.answer(second).get("ev").is_none();
        assert_ne!(is_made, is_left, "round {round}");
        if is_made {
            assert_eq!(pending(&mut one)[0], 1, "round {round}");
            two.ask("session.open", by_force(&b));
        }
        one.ask("session.open", to(&a));
    }
}

/// Many tabs change a file while another one tries to leave. Without a yes nobody loses one.
#[test]
fn no_change_is_lost_in_a_crowd() {
    let server = two_sessions(Hooks::default());
    let hello = server.greeted_tab().1;
    let file = &hello["files"][0];
    let made = std::sync::atomic::AtomicU64::new(0);
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                let mut tab = server.tab();
                for _ in 0..30 {
                    let request = send_change(&mut tab, file);
                    let answer = tab.answer(request);
                    if answer.get("ev").is_none() {
                        made.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    } else {
                        // Never because its file was closed.
                        assert_ne!(answer["code"], "not_open", "{answer}");
                    }
                }
            });
        }
        scope.spawn(|| {
            let mut tab = server.tab();
            // The first change can come after the first of these.
            wait_until("a change", || {
                made.load(std::sync::atomic::Ordering::SeqCst) > 0
            });
            for _ in 0..100 {
                assert_eq!(tab.refused("session.open", to(&Value::Null)), "busy");
            }
        });
    });
    let mut tab = server.tab();
    let made = made.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(pending(&mut tab)[0], made);
}

/// How the sentence of a session `name` that cannot be saved begins in a question.
fn not_saved_of(name: &str) -> String {
    format!("session {name} cannot be saved: ")
}

/// The same in the question about the session alone.
fn asked_alone(name: &str) -> String {
    format!("The {}", not_saved_of(name))
}

/// What stands behind the reason of the system.
fn lose_changed() -> String {
    ". Switch and lose what changed?".to_owned()
}

/// Whether `message` asks about something that `begins` it and about the session `name` at once.
fn is_both(message: &str, begins: &Text, name: &str, question: &Text) -> bool {
    message.starts_with(&format!("{begins}, and the {}", not_saved_of(name)))
        && message.ends_with(&format!(". {question}"))
}

/// The thread of an index does not notice that its file was closed, because the disk does
/// not answer. It could still write into the session.
#[test]
fn a_session_is_kept_until_its_indexes_have_ended() {
    let gate = Gate::new();
    let server = two_sessions(Hooks {
        index_end_gate: Some(gate.clone()),
        let_go_max: Some(Duration::from_millis(50)),
        ..Hooks::default()
    });
    let _open = OpenAtEnd(gate.clone());
    let mut tab = server.tab();
    let (a, b) = (id_of(&mut tab, "a"), id_of(&mut tab, "b"));
    wait_until("the indexes", || gate.waiting() == 2);
    tab.ask("session.open", to(&b));
    let request = tab.send("session.open", to(&a));
    let error = tab.answer(request);
    // No other bigjson has it.
    assert_eq!(error["code"], "read_failed", "{error}");
    let message = error["message"].as_str().expect("text");
    assert!(message.contains("was open here just now"), "{message}");
    let hello = tab.ask("hello", json!({}));
    assert_eq!(hello["session"]["id"], b);
    gate.open();
    wait_until("the session", || {
        let mut tab = server.tab();
        let request = tab.send("session.open", to(&a));
        tab.answer(request)["session"]["id"] == a
    });
}

// ------------------------------------------------- copies that lie in the cache

/// Sends a file without opening it.
fn upload(server: &Server, name: &str, content: &[u8]) -> PathBuf {
    let answer = server.upload(name, content);
    let answer: Value = serde_json::from_str(&answer.text()).expect("an answer");
    PathBuf::from(answer["path"].as_str().expect("a path"))
}

/// A session was opened after the file was sent and before the page has opened it. The
/// same happens with one from the list of recent files.
#[test]
fn a_copy_in_the_cache_is_copied_into_the_open_session() {
    let server = Place::new().start(&[]);
    let mut tab = server.tab();
    let sent = upload(&server, "events.jsonl", b"1\n2\n");
    let broken = upload(&server, "broken.json", b"\xff\xfe{\0}\0");
    tab.ask("session.create", json!({ "name": "mine", "files": "none" }));
    let folder = folder_of(&server.place, "mine");
    let file = tab.open(&shown_path(&sent));
    assert_eq!(file["name"], "events.jsonl");
    let path = PathBuf::from(file["path"].as_str().expect("a path"));
    assert!(path.starts_with(&folder), "{path:?}");
    // What does not open leaves nothing.
    let fields = json!({ "path": shown_path(&broken) });
    assert_eq!(tab.refused("file.open", fields), "encoding");
    assert_eq!(copies_in(&folder), [".jsonl", ".jsonl.name"]);
    // Clearing the others takes nothing from it.
    tab.ask("storage.clear", json!({ "what": "copies" }));
    assert!(!sent.exists());
    drop(tab);
    let place = server.stop();
    let state = state_in(&folder);
    assert_eq!(state["files"][0]["origin"]["from"], "dropped");
    let server = place.start(&["--session", "mine"]);
    let hello = server.greeted_tab().1;
    assert_eq!(open(&hello), ["events.jsonl"]);
    assert_eq!(hello["session"]["missing"], json!([]));
}

/// A copy in the cache, and a server with the open session `a`, in which nothing is copied
/// yet.
fn copy_in_the_cache(gate: &Gate) -> (Server, PathBuf) {
    let server = Place::new().start(&[]);
    let sent = upload(&server, "events.jsonl", b"1\n2\n");
    let hooks = Hooks {
        copy_gate: Some(gate.clone()),
        let_go_max: Some(Duration::from_secs(1)),
        ..Hooks::default()
    };
    let server = server.stop().start_with(&["--session", "a"], hooks);
    (server, sent)
}

/// Going back does not wait until a long copying is over.
#[test]
fn a_copying_ends_with_its_session() {
    let gate = Gate::new();
    let (server, sent) = copy_in_the_cache(&gate);
    let _open = OpenAtEnd(gate.clone());
    let (mut tab, mut other) = (server.tab(), server.tab());
    let a = id_of(&mut tab, "a");
    let fields = json!({ "path": shown_path(&sent) });
    let request = other.send("file.open", fields.clone());
    wait_until("the copying", || gate.waiting() == 1);
    tab.ask("session.create", json!({ "name": "b", "files": "none" }));
    // The gate is still closed.
    tab.ask("session.open", to(&a));
    let error = other.answer(request);
    assert_eq!(error["code"], "cancelled", "{error}");
    let message = error["message"].as_str().expect("text");
    assert!(
        message.starts_with(sessions::ANOTHER_OPENED.as_str()),
        "{message}"
    );
    assert!(copies_in(&folder_of(&server.place, "a")).is_empty());
    // With a session from the open files, the copying begins anew in that one.
    let request = other.send("file.open", fields);
    wait_until("the copying", || gate.waiting() == 1);
    let c = tab.ask("session.create", from_open("c"))["session"]["id"].take();
    // The one before is let go after the answer, and this waits for that.
    tab.ask("session.open", to(&c));
    gate.open();
    let path = other.answer(request)["file"]["path"].take();
    let path = PathBuf::from(path.as_str().expect("it is open"));
    assert!(path.starts_with(folder_of(&server.place, "c")), "{path:?}");
}

/// Nothing is wrong with the session.
#[test]
fn a_copy_that_cannot_be_copied_is_told_as_that() {
    let gate = Gate::new();
    let (server, sent) = copy_in_the_cache(&gate);
    let _open = OpenAtEnd(gate.clone());
    let mut tab = server.tab();
    let request = tab.send("file.open", json!({ "path": shown_path(&sent) }));
    wait_until("the copying", || gate.waiting() == 1);
    fs::remove_file(&sent).expect("somebody deletes it");
    gate.open();
    let error = tab.answer(request);
    assert_eq!(error["code"], "write_failed", "{error}");
    let message = error["message"].as_str().expect("text");
    assert!(
        message.starts_with(copies::file_not_copied("").as_str()),
        "{message}"
    );
}

/// A session can name a copy in the cache by its path.
#[test]
fn a_new_session_gets_a_copy_of_what_lies_in_the_cache() {
    let place = Place::new();
    let given = place.write("given.jsonl", "1\n2\n");
    let server = place.start(&["--session", "one", "given.jsonl"]);
    let place = server.stop().start(&[]);
    let sent = upload(&place, "events.jsonl", b"1\n2\n");
    let place = place.stop();
    let one = folder_of(&place, "one");
    let state = fs::read_to_string(one.join("session.jsonl")).expect("a state");
    // Without the quotes: on Windows the whole path has something in front.
    let text = |path: &str| json!(path).to_string().trim_matches('"').to_owned();
    let sent = shown_path(&sent);
    assert!(state.contains(&text(&given)), "{state}");
    let state = state.replace(&text(&given), &text(&sent));
    fs::write(one.join("session.jsonl"), state).expect("it is written");

    let server = place.start(&["--session", "one"]);
    let mut tab = server.tab();
    // It counts as a state that somebody else has written.
    tab.ask("session.mend", json!({ "files": [sent], "how": "open" }));
    let hello = tab.ask("hello", json!({}));
    assert_eq!(hello["files"][0]["path"], sent, "{hello}");
    tab.ask("session.create", from_open("two"));
    let folder = folder_of(&server.place, "two");
    assert_eq!(copies_in(&folder), [".jsonl", ".jsonl.name"]);
    let state = state_in(&folder);
    assert_eq!(state["files"][0]["origin"]["from"], "dropped");
    drop(tab);
    let place = server.stop();
    fs::remove_dir_all(place.data().join("cache")).expect("the cache");
    let server = place.start(&["--session", "two"]);
    let hello = server.greeted_tab().1;
    assert_eq!(open(&hello), ["events.jsonl"]);
}

// ------------------------------------------------------------- indexes on fields

/// A tab and the file of the session `a`, which is large enough for indexes. The session
/// `b` has none.
fn with_indexes(chunks: u64, hooks: Hooks) -> (Server, Tab, Value) {
    let place = Place::new();
    place.write("b.json", "[1]");
    place.write("a.jsonl", logs(chunks));
    let place = place.start(&["--session", "b", "b.json"]).stop();
    let server = place.start_with(&["--session", "a", "a.jsonl"], hooks);
    let file = indexed(&server)["files"][0].clone();
    let tab = server.tab();
    (server, tab, file)
}

/// The files below a folder that this process has open.
#[cfg(target_os = "linux")]
fn open_below(folder: &std::path::Path) -> Vec<PathBuf> {
    let handles = fs::read_dir("/proc/self/fd")
        .expect("the handles")
        .flatten();
    let files = handles.filter_map(|handle| fs::read_link(handle.path()).ok());
    files.filter(|path| path.starts_with(folder)).collect()
}

/// Whether nobody holds the lock of a session any more.
fn is_given_back(session: &std::path::Path) -> bool {
    let lock = fs::File::open(session.join("lock")).expect("the lock");
    // Closing alone would leave the lock to a program that another test starts in this instant.
    lock.try_lock().is_ok() && lock.unlock().is_ok()
}

#[test]
fn a_switch_ends_the_builds() {
    const CHUNKS: usize = 10;
    let (hooks, gate) = gated();
    let (server, mut tab, file) = with_indexes(CHUNKS as u64, hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let root = json!([]);
    tab.ask("index.create", fields(&file, &root, &["level"]));
    let id = file["id"].as_u64().expect("a number");
    gate.let_through(4);
    wait_until("four chunks", || {
        indexed_chunks(server.running(), id, "level") == Some(4)
    });
    let session = folder_of(&server.place, "a");
    let b = id_of(&mut tab, "b");
    tab.ask("session.open", to(&b));
    #[cfg(target_os = "linux")]
    {
        let session = fs::canonicalize(&session).expect("the folder");
        // The lock goes last, a moment after the answer.
        let left = open_below(&session);
        assert!(left.iter().all(|path| path.ends_with("lock")), "{left:?}");
    }
    wait_until("the lock", || is_given_back(&session));
    let kept = field_files(&session);
    assert!(!kept.is_empty());
    assert_eq!(
        sorted(states(&mut tab)),
        pairs(&[("a", "free"), ("b", "open")])
    );
    let read = gate.read();
    gate.open();
    wait_until("the end of the pass", || gate.waiting() == 0);
    assert_eq!(field_files(&session), kept);
    assert_eq!(gate.read(), read);

    let a = id_of(&mut tab, "a");
    tab.ask("session.open", to(&a));
    let file = tab.ask("hello", json!({}))["files"][0].take();
    assert!(file["indexes"].as_u64() > Some(0), "{file}");
    ready(&mut tab, &file, &root);
    assert_eq!(gate.read() - read, CHUNKS - 1 - 4);
}

#[test]
fn a_session_from_a_session_builds_its_fields() {
    const CHUNKS: usize = 10;
    let (hooks, gate) = gated();
    let (server, mut tab, file) = with_indexes(CHUNKS as u64, hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let root = json!([]);
    gate.open();
    index(&mut tab, &file, &["level"]);
    gate.close();
    let mut read = gate.read();
    tab.ask("index.create", fields(&file, &root, &["ts"]));
    let id = file["id"].as_u64().expect("a number");
    gate.let_through(3);
    wait_until("three chunks", || {
        indexed_chunks(server.running(), id, "ts") == Some(3)
    });
    // It reads both, and stays open all the time.
    let text = "level == \"error\" and ts < 2027-01-01";
    let errors = errors_in(CHUNKS as u64 * LOGS_PER_CHUNK);
    let before = tab.filter(&file, "level == \"error\"");
    let during = tab.filter(&file, text);
    let old = folder_of(&server.place, "a");
    let session = tab.ask("session.create", from_open("two"))["session"].take();
    assert_eq!(session["name"], "two");
    let (before_it, _) = before_the_session(&mut tab);
    let told = &before_it.last().expect("the list comes first")["files"][0];
    assert_eq!(told["id"], file["id"]);
    assert_eq!(told.get("indexes"), None, "those of the other session");
    // The lock of the old one is given back after its builds have ended.
    wait_until("the lock", || is_given_back(&old));
    #[cfg(target_os = "linux")]
    {
        let old = fs::canonicalize(&old).expect("the folder");
        assert_eq!(open_below(&old), Vec::<PathBuf>::new());
    }
    // It can be used again.
    let a = json!({ "session": id_of(&mut tab, "a"), "name": "one" });
    tab.ask("session.rename", a);
    let kept = field_files(&old);
    let list = listed_indexes(&mut tab, &file, &root);
    let both = [("level", "building"), ("ts", "building")];
    assert_eq!(support::indexes::states(&list), pairs(&both));
    gate.open();
    for view in [&before, &during] {
        assert_eq!(tab.counted(view)["matched"], errors);
    }
    ready(&mut tab, &file, &root);
    read = gate.read() - read;
    assert!(read >= CHUNKS - 1, "{read}");
    let view = tab.filter(&file, "level in [\"error\"]");
    let count = tab.counted(&view);
    assert_eq!(count["matched"], errors);
    assert_eq!(count["fromIndex"], 0.9);
    assert_eq!(field_files(&old), kept);
    let new = folder_of(&server.place, "two");
    assert_eq!(field_files(&new).len(), kept.len());
    let sizes = [&old, &new].map(|folder| {
        let state = state_in(folder);
        state["files"][0]["indexed"].clone()
    });
    assert_eq!(sizes[0], sizes[1]);
    assert_eq!(
        sizes[0],
        json!([{ "container": [], "fields": ["level", "ts"] }])
    );
}

// --------------------------------------------------- several reasons at once

/// A server in this process that reads a pipe of the test, with the passes held back.
fn piping(args: &[&str]) -> (Server, PipeWriter, PassGate) {
    let (read, mut write) = std::io::pipe().expect("a pipe");
    write.write_all(b"{\"n\":1}\n{\"n\":2}\n").expect("it fits");
    let gate = PassGate::new();
    let hooks = Hooks {
        clock: Some(Clock::new()),
        pass_gate: Some(gate.clone()),
        piped_input: Some(PipedInput::new(read)),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[&["--from-pipe"], args].concat(), hooks);
    (server, write, gate)
}

/// Waits until the input of the first file is `word`, and gives the file.
fn piped_file(tab: &mut Tab, word: &str) -> Value {
    let hello = hello_that(tab, "the input", |hello| {
        let file = &hello["files"][0];
        file["input"] == word && file["records"] == 2
    });
    hello["files"][0].clone()
}

/// A session is open, and what was piped in is not in it: `Save without it`.
fn saved_without(input: PipeWriter, tab: &mut Tab, has_ended: bool) -> Option<PipeWriter> {
    // Whatever it was asked before, this is another question.
    assert_eq!(tab.refused("session.create", from_open("mine")), "busy");
    let mut fields = from_open("mine");
    fields["force"] = true.into();
    tab.ask("session.create", fields);
    let input = (!has_ended).then_some(input);
    piped_file(tab, if has_ended { "ended" } else { "arriving" });
    input
}

/// An export that runs until the gate opens. The tab that began it is to be kept. There is
/// to be another reason to ask already, or the asking leaves the session.
fn exporting(server: &Server, file: &Value) -> Tab {
    let mut tab = server.tab();
    let view = tab.filter(file, "n > 0");
    let path = shown_path(&server.path("x.jsonl"));
    tab.send(
        "export",
        json!({ "view": view["id"], "format": "jsonl", "path": path }),
    );
    // Once the request has found its view.
    wait_until("the export", || {
        let mut tab = server.tab();
        let request = tab.send("session.open", to(&Value::Null));
        let answer = tab.next_that("the answer", |message| message["re"] == request);
        let message = answer["message"].as_str().unwrap_or_default();
        message
            .to_lowercase()
            .contains(quitting::AN_EXPORT_RUNS.as_str())
    });
    tab
}

/// The session that is open cannot be written from now on, and has something to write.
fn cannot_be_saved(server: &Server, tab: &mut Tab, name: &str) {
    let folder = folder_of(&server.place, name);
    fs::create_dir(folder.join("session.jsonl.new")).expect("a folder");
    tab.open(&server.write("late.json", "[1]"));
}

/// Every way that closes the files asks `expected`, with this code, and nothing has changed.
fn all_ways_ask(tab: &mut Tab, other: &Value, code: &str, expected: impl Fn(&str) -> bool) {
    let new = json!({ "name": "new", "files": "none" });
    for (name, fields) in [
        ("session.open", to(other)),
        ("session.open", to(&Value::Null)),
        ("session.create", new),
    ] {
        let (told_code, message) = told(tab, name, fields);
        assert_eq!(told_code, code, "{name}: {message:?}");
        assert!(expected(&message), "{name}: {message:?}");
    }
}

/// Another session to switch to: that of a duplicate.
fn duplicate(tab: &mut Tab, name: &str) -> Value {
    let id = id_of(tab, name);
    tab.ask(
        "session.duplicate",
        json!({ "session": id, "name": "other" }),
    )["id"]
        .clone()
}

#[test]
fn an_export_does_not_hide_piped_data_that_no_session_has() {
    let (server, input, gate) = piping(&[]);
    let _open = OpenPassesAtEnd(gate);
    let mut tab = server.tab();
    let file = piped_file(&mut tab, "arriving");
    saved_without(input, &mut tab, true);
    let other = duplicate(&mut tab, "mine");
    let _export = exporting(&server, &file);
    let expected =
        "An export is running, and the piped data is in no session. Switch, and lose both?";
    all_ways_ask(&mut tab, &other, "busy", |message| message == expected);
}

#[test]
fn an_export_does_not_hide_a_reading() {
    let (server, _input, gate) = piping(&["--session", "one"]);
    let _open = OpenPassesAtEnd(gate);
    let mut tab = server.tab();
    let file = piped_file(&mut tab, "arriving");
    let other = duplicate(&mut tab, "one");
    let _export = exporting(&server, &file);
    let expected = "An export is running, and piped data is still arriving. Switch, and lose both?";
    all_ways_ask(&mut tab, &other, "busy", |message| message == expected);
}

#[test]
fn a_reading_does_not_hide_that_no_session_has_the_data() {
    let (server, input, gate) = piping(&[]);
    let _open = OpenPassesAtEnd(gate);
    let mut tab = server.tab();
    piped_file(&mut tab, "arriving");
    let expected = "Piped data is still arriving, and it is in no session. Switch, and lose both?";
    // Without a session there is none to leave.
    let new = json!({ "name": "new", "files": "none" });
    assert_eq!(told(&mut tab, "session.create", new), busy(expected));
    // Saved without it, too.
    let _input = saved_without(input, &mut tab, false);
    let other = duplicate(&mut tab, "mine");
    all_ways_ask(&mut tab, &other, "busy", |message| message == expected);
}

/// A session is open, so nobody is told that none is.
#[test]
fn a_file_beside_the_session_has_no_indexes_to_rebuild() {
    let (server, input, gate) = piping(&[]);
    let _open = OpenPassesAtEnd(gate);
    let mut tab = server.tab();
    let file = piped_file(&mut tab, "arriving");
    let _input = saved_without(input, &mut tab, true);
    assert_eq!(
        told(&mut tab, "index.rebuild", json!({ "file": file["id"] })),
        (
            "index_refused".to_owned(),
            indexes::FILE_NOT_IN_SESSION.to_string()
        )
    );
}

#[test]
fn pending_changes_do_not_hide_piped_data_that_no_session_has() {
    let (server, input, gate) = piping(&[]);
    let _open = OpenPassesAtEnd(gate);
    let mut tab = server.tab();
    let file = piped_file(&mut tab, "arriving");
    saved_without(input, &mut tab, true);
    let other = duplicate(&mut tab, "mine");
    change(&mut tab, &file);
    let expected = "stdin has pending changes, and the piped data is in no session. Switch, and \
                    lose both?";
    all_ways_ask(&mut tab, &other, "busy", |message| message == expected);
}

/// The session that cannot be written is the last of the reasons in the sentence.
#[test]
fn a_session_that_cannot_be_written_is_told_with_each_reason() {
    let reading = "Piped data is still arriving, it is in no session";
    let changes = "stdin has pending changes, the piped data is in no session";
    for (has_ended, has_changes, begins) in [
        (true, false, None),
        (false, false, Some(reading)),
        (true, true, Some(changes)),
    ] {
        let (server, input, gate) = piping(&[]);
        let _open = OpenPassesAtEnd(gate);
        let mut tab = server.tab();
        let file = piped_file(&mut tab, "arriving");
        let _input = saved_without(input, &mut tab, has_ended);
        let other = duplicate(&mut tab, "mine");
        cannot_be_saved(&server, &mut tab, "mine");
        if has_changes {
            change(&mut tab, &file);
        }
        all_ways_ask(&mut tab, &other, "unsaved", |message| match begins {
            None => is_both(
                message,
                &quitting::DATA_IN_NO_SESSION,
                "mine",
                &sessions::LOSE_BOTH,
            ),
            Some(begins) => {
                message.starts_with(&format!("{begins}, and the {}", not_saved_of("mine")))
                    && message.ends_with(quitting::LOSE_ALL.as_str())
            }
        });
    }
}

// --------------------------------------------- a yes is for what was asked

#[test]
fn a_yes_does_not_stop_an_export_that_began_after_the_question() {
    let gate = PassGate::new();
    let _open = OpenPassesAtEnd(gate.clone());
    let server = two_sessions(Hooks {
        pass_gate: Some(gate.clone()),
        ..Hooks::default()
    });
    indexed(&server);
    let (mut tab, hello) = server.greeted_tab();
    let b = id_of(&mut tab, "b");
    change(&mut tab, &hello["files"][0]);
    let changes = editing::discard_and_switch("a.jsonl");
    assert_eq!(told(&mut tab, "session.open", to(&b)), busy(changes));
    // Another tab starts it while the question is open.
    let _export = exporting(&server, &hello["files"][0]);
    let both = "a.jsonl has pending changes, and an export is running. Switch, and lose both?";
    assert_eq!(told(&mut tab, "session.open", by_force(&b)), busy(both));
    let new = json!({ "name": "new", "files": "none", "force": true });
    // Now both were said.
    tab.ask("session.create", new);
}

#[test]
fn a_yes_about_an_export_does_not_delete_piped_data() {
    let (server, input, gate) = piping(&[]);
    let _open = OpenPassesAtEnd(gate);
    let mut tab = server.tab();
    let file = piped_file(&mut tab, "arriving");
    let _input = saved_without(input, &mut tab, false);
    let other = duplicate(&mut tab, "mine");
    let id = id_of(&mut tab, "mine");
    // The tab was asked about the export while the session still had nothing to lose.
    let _export = exporting(&server, &file);
    let expected = "An export is running, piped data is still arriving, and it is in no session. \
                    Switch, and lose all of it?";
    assert_eq!(told(&mut tab, "session.open", to(&other)), busy(expected));
    change(&mut tab, &file);
    // A change since the question is a new reason.
    let now = "stdin has pending changes, an export is running, piped data is still arriving, and \
               it is in no session. Switch, and lose all of it?";
    assert_eq!(told(&mut tab, "session.open", by_force(&other)), busy(now));
    tab.ask("session.open", by_force(&other));
    assert_ne!(id, other);
    assert!(is_empty(&server.place.folders().copies));
}
