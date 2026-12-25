//! Sessions in the page: the list of them, switching, and a session from open files
//! (design spec, section 14a).

mod support;

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use bigjson::browse::shown_path;
use bigjson::server::testing::{Gate, Hooks, PassGate};
use serde_json::{Value, json};
use support::program::Program;
use support::server::{
    OpenAtEnd, OpenPassesAtEnd, Place, Server, is_empty, numbered_lines, wait_until,
};
use support::session::{
    all_in, hello_that, id_of, indexed, listed, names_in, open, place_in, save, state_in, states,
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
                assert_eq!(open(&hello), ["stdin"]);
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
    let _open = OpenAtEnd(gate.clone());
    let server = two_sessions(Hooks {
        list_gate: Some(gate.clone()),
        ..Hooks::default()
    });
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
