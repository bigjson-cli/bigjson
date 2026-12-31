//! Changes on disk (design spec, section 6, "Changes on disk").

mod support;

use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bigjson::server::testing::{COLLECT_TIME, Gate, Hooks};
use bigjson_core::cancel::Cancel;
use bigjson_core::profile::{Profile, profile};
use bigjson_core::save::{SaveStep, SaveWatch};
use serde_json::{Value, json};
use support::server::{OpenAtEnd, Place, Server, numbered_lines, wait_until};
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
    let start = Instant::now();
    let grown = loop {
        assert!(start.elapsed() < support::PATIENCE, "nothing is reported");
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

/// Whoever writes a log has it open all the time, and macOS tells of a write when a file is
/// closed. Not on Windows, where the time of an open file changes late.
#[cfg(not(windows))]
#[test]
fn a_log_that_stays_open_is_followed() {
    let (server, mut tab, _file, _view) = ten_lines(Hooks {
        late_notices: true,
        ..Hooks::default()
    });
    let log = OpenOptions::new().append(true).open(server.path("a.jsonl"));
    let mut log = log.expect("the file is there");
    for _ in 0..2 {
        log.write_all(b"{\"n\":11}\n").expect("it is written");
        let grown = tab.event("file.changed");
        assert_eq!(
            (&grown["what"], &grown["added"]),
            (&json!("grown"), &json!(1))
        );
    }
    // Its end is no news.
    drop(log);
    tab.listen(2 * QUIET);
    let is_news = |message: &Value| is(message, "file.changed");
    assert!(!tab.waiting.iter().any(is_news), "{:?}", tab.names());
}

/// The count goes on while the writer still has the file open, and nobody comes back to the
/// page. On a Mac this is what the system itself does. Not on Windows,
/// which can tell late.
#[cfg(not(windows))]
#[test]
fn a_count_follows_a_log_that_stays_open() {
    for late_notices in [false, true] {
        let (server, mut tab, file, _view) = ten_lines(Hooks {
            late_notices,
            ..Hooks::default()
        });
        let view = tab.filter(&file, "n > 5");
        assert_eq!(tab.counted(&view)["matched"], 5);
        let log = OpenOptions::new().append(true).open(server.path("a.jsonl"));
        let mut log = log.expect("the file is there");
        for round in 1..=3 {
            for _ in 0..5 {
                log.write_all(b"{\"n\":11}\n").expect("it is written");
                std::thread::sleep(Duration::from_millis(100));
            }
            // All that was written until now, before more comes.
            let count = tab.count_that(&view, "the count of the new lines", |count| {
                count["done"] == true && count["total"] == 10 + 5 * round
            });
            assert_eq!(count["matched"], 5 + 5 * round, "{late_notices}");
        }
        drop(log);
    }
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

/// Hooks that take the real profile and note how many records there were. Two
/// profiles at once are a fault. The gate holds each but the first.
fn counting(gate: Option<Gate>) -> (Hooks, Arc<Mutex<Vec<u64>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let calls = Arc::clone(&seen);
    let at_work = AtomicUsize::new(0);
    let hooks = Hooks {
        profile: Some(Arc::new(move |container, cancel| {
            let records = container.progress().records;
            let others = at_work.fetch_add(1, Ordering::SeqCst);
            // A note that no file has the records for.
            let note = if others == 0 { records } else { u64::MAX };
            calls.lock().expect("no test failed").push(note);
            let is_first = calls.lock().expect("no test failed").len() == 1;
            if let Some(gate) = gate.as_ref().filter(|_| !is_first) {
                gate.wait(cancel);
            }
            let result = profile(container, cancel);
            at_work.fetch_sub(1, Ordering::SeqCst);
            result
        })),
        ..Hooks::default()
    };
    (hooks, seen)
}

fn listed(tab: &mut Tab, records: u64) {
    tab.next_that("files.updated", |message| {
        is(message, "files.updated") && message["files"][0]["records"] == records
    });
}

#[test]
fn the_profile_follows_a_growing_file() {
    let server = Server::new();
    let path = server.write("a.jsonl", numbered_lines(10));
    let (mut tab, mut other) = (server.tab(), server.tab());
    let file = tab.open(&path);
    let whole = json!({ "file": file["id"], "container": [] });
    for tab in [&mut tab, &mut other] {
        tab.event("profile.ready");
    }
    let paths = |answer: &Value| -> Vec<Value> {
        let fields = answer["fields"].as_array().expect("a list");
        fields.iter().map(|field| field["path"].clone()).collect()
    };
    let before = tab.ask("profile.get", whole.clone());
    assert_eq!(
        (paths(&before), &before["sampled"]),
        (vec![json!("n")], &json!(10))
    );
    append(&server.path("a.jsonl"), &"{\"new\":1}\n".repeat(10));
    for tab in [&mut tab, &mut other] {
        // The lines can be seen in two parts, and then there are two profiles.
        loop {
            tab.event("profile.ready");
            let after = tab.ask("profile.get", whole.clone());
            if after["sampled"] == 20 {
                assert_eq!(paths(&after), ["n", "new"]);
                assert_eq!(after["whole"], true);
                break;
            }
        }
    }
}

#[test]
fn a_little_growth_keeps_the_profile() {
    let (hooks, seen) = counting(None);
    let server = Place::new().start_with(&[], hooks);
    let path = server.write("a.jsonl", numbered_lines(2_000));
    let (mut tab, mut other) = (server.tab(), server.tab());
    let file = tab.open(&path);
    other.event("profile.ready");
    append(&server.path("a.jsonl"), "{\"n\":1}\n");
    listed(&mut other, 2_001);
    let calls = || seen.lock().expect("no test failed").clone();
    assert_eq!(calls(), [2_000]);
    // The profile stays, but it no longer holds every record.
    let whole = json!({ "file": file["id"], "container": [] });
    let answer = tab.ask("profile.get", whole);
    assert_eq!(
        (&answer["sampled"], &answer["whole"]),
        (&json!(2_000), &json!(false))
    );
    // One that was taken for the one line would stand between these two.
    let many = 2_000;
    append(&server.path("a.jsonl"), &numbered_lines(many));
    listed(&mut other, 2_001 + many);
    other.event("profile.ready");
    let calls = calls();
    assert_eq!(calls[0], 2_000);
    assert!(calls[1] > 2_001, "{calls:?}");
}

/// A sample of large records is short too, but then the file is not small.
#[test]
fn a_short_sample_is_not_a_small_file() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&calls);
    let hooks = Hooks {
        profile: Some(Arc::new(move |_, _| {
            seen.fetch_add(1, Ordering::SeqCst);
            Ok(Profile {
                sampled: 300,
                whole: false,
                ..Profile::default()
            })
        })),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let path = server.write("a.jsonl", numbered_lines(1_000));
    let mut tab = server.tab();
    tab.open(&path);
    tab.event("profile.ready");
    append(&server.path("a.jsonl"), "{\"n\":1}\n");
    listed(&mut tab, 1_001);
    // A tenth more is a reason. A sample for the one line would come before it.
    append(&server.path("a.jsonl"), &numbered_lines(200));
    listed(&mut tab, 1_201);
    tab.event("profile.ready");
    tab.ask("hello", json!({}));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn a_file_that_grows_during_its_profile() {
    let gate = Gate::new();
    let (hooks, seen) = counting(Some(gate.clone()));
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate.clone());
    let path = server.write("a.jsonl", numbered_lines(10));
    let mut tab = server.tab();
    let file = tab.open(&path);
    tab.event("profile.ready");
    let calls = || seen.lock().expect("no test failed").clone();
    append(&server.path("a.jsonl"), &numbered_lines(10));
    let until = Instant::now() + support::PATIENCE;
    while calls().len() < 2 {
        assert!(Instant::now() < until, "no second profile is taken");
        std::thread::sleep(Duration::from_millis(5));
    }
    append(&server.path("a.jsonl"), &numbered_lines(10));
    listed(&mut tab, 30);
    // Its answer waits until everything about the growth is done.
    tab.ask("hello", json!({}));
    assert_eq!(calls(), [10, 20]);
    gate.open();
    // The second one can have read the last lines already, so what it has sampled
    // does not tell that it is the third.
    wait_until("the third profile", || calls().len() >= 3);
    // A tab that has not read the first event gets only the second one.
    let whole = json!({ "file": file["id"], "container": [] });
    loop {
        tab.event("profile.ready");
        if tab.ask("profile.get", whole.clone())["sampled"] == 30 {
            break;
        }
    }
    assert_eq!(calls(), [10, 20, 30]);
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
    let server = place.start_with(&[], hooks);
    let mut tab = server.tab();
    let file = tab.open(&path);
    tab.indexed(&file);
    fs::remove_file(server.path("in/a.jsonl")).expect("it is deleted");
    #[cfg(unix)]
    std::os::unix::fs::symlink(server.path("out/a.jsonl"), server.path("in/a.jsonl"))
        .expect("a link");
    #[cfg(not(unix))]
    server.write("in/a.jsonl", "[1]\n");
    // The text there goes on where the file ended, but it is another file.
    loop {
        let changed = tab.event("file.changed");
        if changed["what"] == "changed" {
            break;
        }
        assert_eq!(changed["what"], "gone");
    }
}

/// Holds a save before the step behind the rename.
struct HeldBehindTheRename(Gate);

impl SaveWatch for HeldBehindTheRename {
    fn before(&self, step: SaveStep) -> std::io::Result<()> {
        if step == SaveStep::SyncFolder {
            self.0.wait(&Cancel::new());
        }
        Ok(())
    }
}

#[test]
fn the_watcher_knows_our_own_save() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    gate.open();
    let (server, mut tab, file, _view) = ten_lines(Hooks {
        save_watch: Some(Arc::new(HeldBehindTheRename(gate.clone()))),
        ..Hooks::default()
    });
    let set = |text: String| {
        json!({ "file": file["id"], "change": { "kind": "set", "container": [], "id": "0",
            "path": ["n"], "text": text } })
    };
    let of_file = json!({ "file": file["id"] });
    for n in 0..3 {
        tab.ask("change.add", set((100 * n).to_string()));
        tab.ask("save", of_file.clone());
        tab.view(&file);
    }
    // The new file has the name, and nobody here has it yet. Somebody looks all the same: the
    // system tells of it, and the page has got the focus.
    tab.ask("change.add", set("7".to_owned()));
    gate.close();
    let save = tab.send("save", of_file);
    wait_until("the rename", || gate.waiting() == 1);
    let view = tab.view(&file);
    let hint = json!({ "view": view["id"], "anchor": null, "focus": true });
    tab.ask("view.hint", hint);
    tab.listen(QUIET);
    gate.open();
    assert_eq!(tab.answer(save).get("ev"), None);
    tab.listen(QUIET);
    let is_news = |message: &Value| is(message, "file.changed") || is(message, "save.late");
    let news: Vec<&Value> = tab.waiting.iter().filter(|one| is_news(one)).collect();
    assert_eq!(news, [&Value::Null; 0]);
    // The new file is watched.
    append(&server.path("a.jsonl"), "11\n");
    let changed = tab.event("file.changed");
    assert_eq!(
        (&changed["what"], &changed["added"]),
        (&json!("grown"), &json!(1))
    );
}
