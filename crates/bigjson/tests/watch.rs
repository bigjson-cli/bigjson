//! Changes on disk (design spec, section 6, "Changes on disk").

mod support;

use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bigjson::server::testing::{COLLECT_TIME, Gate, Hooks};
use bigjson_core::profile::Profile;
use serde_json::{Value, json};
use support::server::{Place, Server, numbered_lines};
use support::tab::{Tab, each};

/// Long enough for a change to be noticed, and for a second event about it.
const QUIET: Duration = Duration::from_secs(1);

/// A server, a tab, an open file of ten lines that is indexed, and a view.
fn ten_lines(hooks: Hooks) -> (Server, Tab, Value, Value) {
    let hooks = Hooks {
        // These tests need no package 1c.
        profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
        ..hooks
    };
    let is_held = hooks.index_gate.is_some();
    let server = Place::new().start_with(&[], hooks);
    let path = server.write("a.jsonl", numbered_lines(10));
    let mut tab = server.tab();
    let file = tab.open(&path);
    let view = tab.view(&file);
    if !is_held {
        tab.indexed(&file);
    }
    // What the start of watching itself may cause.
    tab.listen(Duration::from_millis(500));
    tab.waiting.clear();
    (server, tab, file, view)
}

fn append(path: &Path, text: &str) {
    let mut file = OpenOptions::new()
        .append(true)
        .open(path)
        .expect("the file is there");
    file.write_all(text.as_bytes()).expect("it is written");
}

fn is(message: &Value, name: &str) -> bool {
    message["ev"] == name
}

#[test]
fn appended_lines_are_reported() {
    let (server, mut tab, file, view) = ten_lines(Hooks::default());
    let before = tab.window(&view, json!({ "fraction": 0 }), 1, 200);
    append(&server.path("a.jsonl"), &numbered_lines(5));
    let grown = loop {
        tab.listen(Duration::from_millis(50));
        if let Some(at) = tab.waiting.iter().position(|one| is(one, "file.changed")) {
            break at;
        }
    };
    let events: Vec<Value> = tab.waiting.drain(..=grown).collect();
    let done = events.iter().position(|event| event["done"] == true);
    let done = done.expect("the end of the index");
    let listed = events
        .iter()
        .position(|event| is(event, "files.updated") && event["files"][0]["records"] == 15);
    let listed = listed.expect("the new list");
    assert!(done < listed && listed < grown, "{events:?}");
    for event in &events[..listed] {
        assert!(!is(event, "files.updated"), "{event}");
    }
    let size = numbered_lines(10).len() + numbered_lines(5).len();
    assert_eq!(
        (&events[done]["records"], &events[done]["bytes"]),
        (&json!(15), &json!(size))
    );
    assert_eq!(events[listed]["files"][0]["size"], size);
    assert_eq!(
        events[grown],
        json!({
            "ev": "file.changed", "file": file["id"], "what": "grown",
            "added": 5, "canSaveAs": true,
        })
    );
    let after = tab.window(&view, json!({ "fraction": 0 }), 1, 200);
    let ids = each(&after, "id");
    assert_eq!((ids.len(), &ids[..10]), (15, &each(&before, "id")[..]));
}

#[test]
fn a_file_that_grows_before_it_is_indexed() {
    let gate = Gate::new();
    let (server, mut tab, file, _view) = ten_lines(Hooks {
        index_gate: Some(gate.clone()),
        no_watcher: true,
        ..Hooks::default()
    });
    append(&server.path("a.jsonl"), &numbered_lines(5));
    let view = tab.view(&file);
    let hint = json!({ "view": view["id"], "anchor": null, "focus": true });
    tab.ask("view.hint", hint);
    tab.listen(Duration::from_millis(300));
    gate.open();
    let done = tab.indexed(&file);
    assert_eq!(done["records"], 15);
    assert_eq!(tab.event("files.updated")["files"][0]["records"], 15);
    let grown = tab.event("file.changed");
    assert_eq!(
        (&grown["what"], grown.get("added")),
        (&json!("grown"), None)
    );
}

#[test]
fn a_replaced_file_has_changed() {
    let (server, mut tab, file, view) = ten_lines(Hooks::default());
    server.write("b.jsonl", "[1]\n[2]\n");
    fs::rename(server.path("b.jsonl"), server.path("a.jsonl")).expect("it is replaced");
    let changed = tab.event("file.changed");
    assert_eq!(
        changed,
        json!({
            "ev": "file.changed", "file": file["id"], "what": "changed", "canSaveAs": true,
        })
    );
    // The records on screen are still the old ones.
    let answer = tab.window(&view, json!({ "fraction": 0 }), 1, 1);
    assert_eq!(each(&answer, "text"), ["{\"n\":1}"]);
}

#[test]
fn a_file_changed_in_place() {
    let (server, mut tab, _file, _view) = ten_lines(Hooks::default());
    let mut file = OpenOptions::new()
        .write(true)
        .open(server.path("a.jsonl"))
        .expect("the file is there");
    file.seek(SeekFrom::Start(20)).expect("a place inside");
    file.write_all(b"xyz").expect("it is written");
    drop(file);
    let changed = tab.event("file.changed");
    assert_eq!(
        (&changed["what"], &changed["canSaveAs"]),
        (&json!("changed"), &json!(false))
    );
}

#[test]
fn a_deleted_file_is_gone() {
    let (server, mut tab, _file, view) = ten_lines(Hooks::default());
    fs::remove_file(server.path("a.jsonl")).expect("it is deleted");
    let changed = tab.event("file.changed");
    assert_eq!(
        (&changed["what"], &changed["canSaveAs"]),
        (&json!("gone"), &json!(true))
    );
    let answer = tab.window(&view, json!({ "fraction": 1 }), -1, 200);
    assert_eq!(each(&answer, "id").len(), 10);
}

#[test]
fn the_focus_checks_the_file() {
    let (server, mut tab, _file, view) = ten_lines(Hooks {
        no_watcher: true,
        ..Hooks::default()
    });
    fs::remove_file(server.path("a.jsonl")).expect("it is deleted");
    tab.listen(QUIET);
    assert!(tab.waiting.is_empty(), "{:?}", tab.names());
    let hint = json!({ "view": view["id"], "anchor": "0" });
    tab.ask("view.hint", hint);
    tab.listen(Duration::from_millis(300));
    assert!(tab.waiting.is_empty(), "{:?}", tab.names());
    let hint = json!({ "view": view["id"], "anchor": "0", "focus": true });
    tab.ask("view.hint", hint);
    assert_eq!(tab.event("file.changed")["what"], "gone");
}

#[test]
fn a_state_is_told_once() {
    let (server, mut tab, _file, view) = ten_lines(Hooks::default());
    let write = |text: &str| {
        server.write("b.jsonl", text);
        fs::rename(server.path("b.jsonl"), server.path("a.jsonl")).expect("it is replaced");
    };
    write("[1]\n");
    assert_eq!(tab.event("file.changed")["what"], "changed");
    write("[2]\n");
    for _ in 0..2 {
        let hint = json!({ "view": view["id"], "anchor": null, "focus": true });
        tab.ask("view.hint", hint);
    }
    tab.listen(QUIET);
    assert!(tab.waiting.is_empty(), "{:?}", tab.names());
    fs::remove_file(server.path("a.jsonl")).expect("it is deleted");
    assert_eq!(tab.event("file.changed")["what"], "gone");
}

#[test]
fn a_later_tab_learns_of_a_changed_file() {
    let (server, mut tab, file, _view) = ten_lines(Hooks::default());
    // A file that is as it was opened is not mentioned.
    server.write("b.jsonl", "1\n");
    tab.open("b.jsonl");
    let shorter = OpenOptions::new().write(true).open(server.path("a.jsonl"));
    let shorter = shorter.expect("the file is there");
    shorter.set_len(20).expect("it is cut off");
    drop(shorter);
    let changed = tab.event("file.changed");
    assert_eq!(
        (&changed["what"], &changed["canSaveAs"]),
        (&json!("changed"), &json!(false))
    );
    let mut later = server.tab();
    assert_eq!(later.event("file.changed"), changed);
    later.listen(Duration::from_millis(300));
    assert!(!later.names().contains(&"\"file.changed\"".to_owned()));

    // After a reload it is the file on the disk again.
    tab.ask("file.reload", json!({ "file": file["id"] }));
    let mut later = server.tab();
    later.listen(Duration::from_millis(300));
    assert!(!later.names().contains(&"\"file.changed\"".to_owned()));
}

#[test]
fn many_changes_are_reported_once() {
    let (server, mut tab, _file, _view) = ten_lines(Hooks::default());
    let begun = Instant::now();
    for n in 0..100 {
        append(&server.path("a.jsonl"), &format!("{{\"n\":{n}}}\n"));
        std::thread::sleep(Duration::from_millis(1));
    }
    let took = begun.elapsed();
    let mut events = 0;
    let mut added = 0;
    while added < 100 {
        let changed = tab.event("file.changed");
        assert_eq!(changed["what"], "grown");
        added += changed["added"].as_u64().expect("the number is known");
        events += 1;
    }
    tab.listen(QUIET);
    assert!(!tab.names().contains(&"\"file.changed\"".to_owned()));
    assert_eq!(added, 100);
    // The file is looked at once in each time of collecting, however slow the
    // machine writes. Such a time can have begun just before the first line,
    // and one more look comes after the last line.
    let most = took.as_nanos() / COLLECT_TIME.as_nanos() + 2;
    assert!(events <= most, "{events} events for changes in {took:?}");
}

#[test]
fn a_link_that_takes_the_place_of_a_file_is_not_followed() {
    let place = Place::new();
    let path = place.write("in/a.jsonl", numbered_lines(3));
    place.write("out/a.jsonl", numbered_lines(5));
    let hooks = Hooks {
        profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
        ..Hooks::default()
    };
    let server = place.start_with(&["--root", "in"], hooks);
    let mut tab = server.tab();
    let file = tab.open(&path);
    tab.indexed(&file);
    fs::remove_file(server.path("in/a.jsonl")).expect("it is deleted");
    #[cfg(unix)]
    std::os::unix::fs::symlink(server.path("out/a.jsonl"), server.path("in/a.jsonl"))
        .expect("a link");
    #[cfg(not(unix))]
    server.write("in/a.jsonl", "[1]\n");
    // The text there goes on where the file ended, but it lies outside.
    loop {
        let changed = tab.event("file.changed");
        if changed["what"] == "changed" {
            break;
        }
        assert_eq!(changed["what"], "gone");
    }
    #[cfg(unix)]
    {
        let reload = json!({ "file": file["id"] });
        assert_eq!(tab.refused("file.reload", reload), "outside_root");
    }
}
