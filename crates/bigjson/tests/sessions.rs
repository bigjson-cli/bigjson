//! The open session: how its files come back, and when it is written (design spec,
//! section 14a).

mod support;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bigjson::browse::shown_path;
use bigjson::server::testing::{Clock, Gate, Handles, Hooks, lists_told, session_writes};
use bigjson_core::limits::{SESSION_VIEW_INTERVAL, SESSION_WRITE_DELAY};
use bigjson_text::sessions;
use serde_json::{Value, json};
#[cfg(unix)]
use support::program::Program;
use support::server::{OpenAtEnd, Place, Server, numbered_lines, replace_unnoticed, wait_until};
use support::session::{
    forge, hello_that, id_of, indexed, missing, names_in, only, open, place_in, save, state,
    state_in, state_of, wait_gone,
};
use support::tab::{Tab, window};

const SESSION: [&str; 2] = ["--session", "a"];

/// Hooks with a gate that holds every index, and what opens it at the end.
fn held() -> (Hooks, Gate, OpenAtEnd) {
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    (hooks, gate.clone(), OpenAtEnd(gate))
}

fn append(path: &str, text: &str) {
    let file = OpenOptions::new().append(true).open(path);
    let mut file = file.expect("the file is there");
    file.write_all(text.as_bytes()).expect("it is written");
}

fn view_of(hello: &Value) -> &Value {
    &hello["session"]["view"]
}

fn mend(files: &[&str], how: &str) -> Value {
    json!({ "files": files, "how": how })
}

// ------------------------------------------------------------------ restoring

#[test]
fn a_file_that_has_not_changed_opens_indexed() {
    let place = Place::new();
    place.write("a.jsonl", numbered_lines(1_500_000));
    let document = format!("{{\"orders\":[{}1]}}", "12345678,".repeat(300_000));
    place.write("b.json", document);
    let server = place.start(&["--session", "a", "a.jsonl", "b.json"]);
    indexed(&server);
    let (hooks, _, _open) = held();
    let server = server.stop().start_with(&SESSION, hooks);
    let hello = server.greeted_tab().1;
    assert_eq!(hello["files"][0]["records"], 1_500_000);
    assert_eq!(hello["files"][1]["records"], 1);
}

#[test]
fn a_file_that_grew_goes_on() {
    let place = Place::new();
    let path = place.write("a.jsonl", numbered_lines(200_000));
    let server = place.start(&["--session", "a", "a.jsonl"]);
    indexed(&server);
    let place = server.stop();
    append(&path, "{\"n\":-1}\n{\"n\":-2}\n");
    let (hooks, gate, _open) = held();
    let server = place.start_with(&SESSION, hooks);
    let (mut tab, hello) = server.greeted_tab();
    let file = &hello["files"][0];
    assert_eq!(file["records"], Value::Null);
    let view = tab.view(file);
    // The old part is known already.
    let known = tab.window(&view, json!({ "number": 150_000 }), 1, 1);
    assert_eq!(known["records"][0]["number"], 150_000, "{known}");
    gate.open();
    assert_eq!(tab.indexed(file)["records"], 200_002);
    let last = tab.window(&view, json!({ "fraction": 1 }), -1, 1);
    assert_eq!(last["records"][0]["text"], "{\"n\":-2}");
    assert_eq!(last["records"][0]["number"], 200_002);
    // Nobody saw the old number, so nobody is told how many were added.
    tab.settle();
    assert!(!tab.names().contains(&"\"file.changed\"".to_owned()));
}

/// While it grows, its index is saved from time to time only.
#[test]
fn a_growing_file_is_saved_when_it_ends() {
    let place = Place::new();
    let path = place.write("a.jsonl", numbered_lines(200_000));
    let server = place.start(&["--session", "a", "a.jsonl"]);
    let hello = indexed(&server);
    let mut tab = server.tab();
    let view = tab.view(&hello["files"][0]);
    append(&path, "{\"n\":-1}\n");
    tab.ask(
        "view.hint",
        json!({ "view": view["id"], "anchor": null, "focus": true }),
    );
    let grown = tab.next_that("the growth", |message| {
        message["ev"] == "files.updated" && message["files"][0]["records"] == 200_001
    });
    assert_eq!(grown["files"][0]["name"], "a.jsonl");
    let (hooks, _, _open) = held();
    let server = server.stop().start_with(&SESSION, hooks);
    assert_eq!(server.greeted_tab().1["files"][0]["records"], 200_001);
}

#[test]
fn a_file_that_changed_is_indexed_anew() {
    let place = Place::new();
    let lines = numbered_lines(200_000);
    let path = place.write("a.jsonl", &lines);
    let server = place.start(&["--session", "a", "a.jsonl"]);
    let mut tab = server.tab();
    indexed(&server);
    // A place in a line, and one at a record.
    let anchor = json!({ "id": "8", "line": 0, "px": 0.0 });
    let mut first = place_in(&path, &json!([]), 0.5);
    first["anchor"] = anchor;
    first["filter"] = "n > 5".into();
    save(
        &mut tab,
        &path,
        &[first, place_in(&path, &json!(["8", "x"]), 0.0)],
    );
    drop(tab);
    let place = server.stop();
    // The same size, and other lines.
    let other = lines.replace("}\n{\"n\":1", "}      1");
    assert_eq!(
        (other.len(), other.lines().count() < 200_000),
        (lines.len(), true)
    );
    fs::write(&path, &other).expect("it is written");
    let server = place.start(&SESSION);
    let hello = indexed(&server);
    assert_eq!(hello["files"][0]["records"], other.lines().count());
    // The filter and the share stay. The record is another one, and so is the line.
    let mut wanted = place_in(&path, &json!([]), 0.5);
    wanted["filter"] = "n > 5".into();
    assert_eq!(view_of(&hello)["places"], json!([wanted]));
}

/// Their places can differ, and the page says so.
#[test]
fn the_files_that_changed_are_named() {
    let place = Place::new();
    let names = ["same.jsonl", "grown.jsonl", "other.jsonl", "away.json"];
    let paths = names.map(|name| place.write(name, "{\"n\":1}\n"));
    let server = place.start(&[&SESSION[..], &names].concat());
    // A new session knows nothing of a time before.
    let hello = indexed(&server);
    assert_eq!(hello["session"].get("changed"), None);
    let place = server.stop();
    append(&paths[1], "{\"n\":2}\n");
    fs::write(&paths[2], "{\"n\":3,\"more\":1}\n").expect("it is written");
    fs::rename(&paths[3], place.path("aside")).expect("another name");
    let server = place.start(&SESSION);
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(hello["session"]["changed"], json!([paths[2]]));

    // One that comes back later.
    fs::write(&paths[3], "[1,2,3]").expect("it is written");
    tab.ask("session.mend", mend(&[&paths[3]], "open"));
    let session = tab.event("session.updated")["session"].take();
    assert_eq!(session["changed"], json!([paths[2], paths[3]]));

    // The user has read this one again, and closes that one.
    let id = |name: &str| {
        let files = hello["files"].as_array().expect("a list");
        let file = files.iter().find(|file| file["name"] == name);
        file.expect("it is open")["id"].clone()
    };
    fs::write(&paths[2], "{\"n\":4,\"yet\":[1,2]}\n").expect("it is written");
    tab.ask("file.reload", json!({ "file": id("other.jsonl") }));
    let hello = hello_that(&mut tab, "the reloaded file", |hello| {
        hello["session"]["changed"] == json!([paths[3]])
    });
    tab.ask("file.close", json!({ "file": hello["files"][3]["id"] }));
    let hello = tab.ask("hello", json!({}));
    assert_eq!(hello["session"].get("changed"), None);
}

/// Two files of one path and size, where only the time of the change tells them apart.
#[test]
fn an_index_is_used_for_its_own_state_only() {
    let place = Place::new();
    let lines = numbered_lines(200_000);
    let path = place.write("a.jsonl", &lines);
    let server = place.start(&["--session", "a", "a.jsonl"]);
    indexed(&server);
    let place = server.stop();
    // What the identity does not cover is not noticed (design spec, section 20). So
    // this shows that the saved index was used.
    let middle = lines.len() / 2;
    let mut other = lines.clone().into_bytes();
    let line = middle + lines[middle..].find('\n').expect("a line end");
    other[line] = b' ';
    replace_unnoticed(&place, &other);
    let server = place.start(&SESSION);
    assert_eq!(indexed(&server)["files"][0]["records"], 200_000);
    let place = server.stop();
    fs::write(&path, &other).expect("it is written");
    let server = place.start(&SESSION);
    assert_eq!(indexed(&server)["files"][0]["records"], 199_999);
}

/// The thread that has taken the file of the view is held before it asks for a handle.
#[test]
fn no_other_file_takes_the_handle_of_the_view() {
    let place = Place::new();
    let names: Vec<String> = (0..5).map(|number| format!("{number}.json")).collect();
    for name in &names {
        place.write(name, "[1]");
    }
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let server = place.start(&[&SESSION[..], &names].concat());
    let path = shown_path(&server.path("4.json"));
    let mut tab = server.tab();
    save(&mut tab, &path, &[place_in(&path, &json!([]), 0.0)]);
    drop(tab);
    let others = Arc::new(AtomicUsize::new(0));
    let before = Arc::clone(&others);
    // Only when the rule is broken, the others come before this.
    let until = Duration::from_millis(500);
    let hooks = Hooks {
        handles: Some(Handles::new(1)),
        before_opening: Some(Arc::new(move |is_seen| {
            if is_seen {
                let begun = Instant::now();
                while before.load(Ordering::SeqCst) < 4 && begun.elapsed() < until {
                    std::thread::sleep(Duration::from_millis(1));
                }
                assert_eq!(before.load(Ordering::SeqCst), 0, "others came first");
            } else {
                before.fetch_add(1, Ordering::SeqCst);
            }
        })),
        ..Hooks::default()
    };
    let server = server.stop().start_with(&SESSION, hooks);
    let hello = server.greeted_tab().1;
    assert_eq!(open(&hello), ["4.json"]);
    assert_eq!(others.load(Ordering::SeqCst), 4);
}

#[test]
fn too_few_handles_leave_files_out() {
    let place = Place::new();
    let names: Vec<String> = (0..40).map(|number| format!("{number:02}.json")).collect();
    for name in &names {
        place.write(name, "[1]");
    }
    let args: Vec<&str> = SESSION
        .into_iter()
        .chain(names.iter().map(String::as_str))
        .collect();
    let server = place.start(&args);
    // The last ones were looked at last, so they come first.
    let mut tab = server.tab();
    let paths: Vec<String> = names
        .iter()
        .map(|name| shown_path(&server.path(name)))
        .collect();
    let seen: Vec<Value> = paths[35..]
        .iter()
        .map(|path| place_in(path, &json!([]), 0.0))
        .collect();
    save(&mut tab, &paths[39], &seen);
    drop(tab);
    let hooks = Hooks {
        handles: Some(Handles::new(20)),
        ..Hooks::default()
    };
    let server = server.stop().start_with(&SESSION, hooks);
    let (mut tab, hello) = server.greeted_tab();
    let is_open = open(&hello);
    assert_eq!(is_open.len(), 20);
    for name in &names[35..] {
        assert!(is_open.contains(name), "{name} is missing");
    }
    let left_out = missing(&hello["session"]);
    assert_eq!(left_out.len(), 20);
    assert!(
        left_out.iter().all(|(_, why)| why == "read_failed"),
        "{left_out:?}"
    );

    let first = shown_path(&server.path(&left_out[0].0));
    tab.ask("session.mend", mend(&[&first], "open"));
    let session = tab.event("session.updated")["session"].take();
    assert_eq!(missing(&session).len(), 20, "there is no handle");
    tab.ask("file.close", json!({ "file": hello["files"][0]["id"] }));
    // The handle is given back when the last task has let the file go.
    wait_until("the missing file", || {
        let mut tab = server.tab();
        tab.ask("session.mend", mend(&[&first], "open"));
        missing(&tab.event("session.updated")["session"]).len() == 19
    });
}

/// The same command again, when the system gives fewer handles than the session needs.
#[test]
fn a_file_that_is_open_is_not_left_out() {
    let place = Place::new();
    let names: Vec<String> = (0..40).map(|number| format!("{number:02}.json")).collect();
    for name in &names {
        place.write(name, "[1]");
    }
    // The last one of the line is on the screen.
    let files = names.iter().map(String::as_str);
    let args: Vec<&str> = SESSION.into_iter().chain(files).collect();
    let server = place.start(&args);
    let mut tab = server.tab();
    let path = |name: &String| shown_path(&server.path(name));
    let seen: Vec<Value> = names[35..]
        .iter()
        .map(|name| place_in(&path(name), &json!([]), 0.5))
        .collect();
    save(&mut tab, &path(&names[36]), &seen);
    drop(tab);
    let hooks = Hooks {
        handles: Some(Handles::new(20)),
        ..Hooks::default()
    };
    let server = server.stop().start_with(&args, hooks);
    let hello = server.greeted_tab().1;
    let (is_open, left_out) = (open(&hello), missing(&hello["session"]));
    assert_eq!((is_open.len(), left_out.len()), (20, 20));
    for (name, _) in &left_out {
        assert!(!is_open.contains(name), "{name} is open and missing");
    }
    let last = shown_path(&server.path("39.json"));
    assert_eq!(view_of(&hello)["active"], last);
    let failures = server.running().failures();
    let said = failures
        .iter()
        .find(|said| said.message().contains("left out"));
    let said = &said.expect("a sentence").message();
    assert!(said.contains("so 20 of them were"), "{said}");
}

#[test]
fn a_list_in_a_changed_document_is_found_by_name() {
    let place = Place::new();
    let orders = "\"orders\":[{\"items\":[1]},{\"items\":[2]},{\"items\":[3]}]";
    let path = place.write("orders.json", format!("{{\"meta\":1,{orders}}}"));
    let server = place.start(&["--session", "a", "orders.json"]);
    let mut tab = server.tab();
    let file = indexed(&server)["files"][0].clone();
    let view = tab.view(&file);
    // Once the document is read so far.
    let second = |tab: &mut Tab, view: &Value| {
        let all = tab.send("view.window", window(view, json!({ "fraction": 0 }), 1, 9));
        tab.whole_window(all).0[1]["id"].clone()
    };
    let old = second(&mut tab, &view);
    let mut inside = place_in(&path, &json!([old]), 0.25);
    inside["anchor"] = json!({ "id": "30", "line": 2, "px": 1.5 });
    let deep = place_in(&path, &json!([old, 2, "items"]), 0.75);
    let places = [inside.clone(), deep, place_in(&path, &json!([]), 0.0)];
    save(&mut tab, &path, &places);
    drop(tab);

    // The same file: everything is where it was.
    let server = server.stop().start(&SESSION);
    assert_eq!(view_of(&server.greeted_tab().1)["places"], json!(places));
    let place = server.stop();

    fs::write(&path, format!("{{\"meta\":[1,2,3,4,5,6,7,8],{orders}}}")).expect("it is written");
    let server = place.start(&SESSION);
    let (mut tab, hello) = server.greeted_tab();
    let view = tab.view(&hello["files"][0]);
    let new = second(&mut tab, &view);
    assert_ne!(new, old);
    let wanted = [
        place_in(&path, &json!([new]), 0.25),
        place_in(&path, &json!([]), 0.0),
    ];
    assert_eq!(view_of(&hello)["places"], json!(wanted));
    // It is found again and again, also when the file is read again while it is open.
    fs::write(&path, format!("{{\"meta\":0,\"x\":2,{orders}}}")).expect("it is written");
    let file = tab.ask("file.reload", json!({ "file": hello["files"][0]["id"] }))["file"].take();
    let view = tab.view(&file);
    let all = tab.send("view.window", window(&view, json!({ "fraction": 0 }), 1, 9));
    let third = tab.whole_window(all).0[2]["id"].clone();
    assert_ne!(third, new);
    // The answer of a reload comes just before the session knows where its lists are.
    hello_that(&mut tab, "the list at its new place", |hello| {
        view_of(hello)["places"][0]["container"] == json!([third])
    });
    // One that is gone leaves nothing.
    drop(tab);
    let place = server.stop();
    fs::write(&path, "{\"other\":[1]}").expect("it is written");
    let server = place.start(&SESSION);
    let places = view_of(&server.greeted_tab().1)["places"].clone();
    assert_eq!(places, json!([place_in(&path, &json!([]), 0.0)]));
}

/// The text of a document, with a longer first member in `later`.
fn with_orders(later: bool) -> String {
    let first = if later { "[1,2,3,4,5,6,7,8]" } else { "1" };
    format!("{{\"meta\":{first},\"orders\":[1,2]}}")
}

/// The container of `orders`, by the offset of its member.
fn orders_in(text: &str) -> Value {
    json!([text.find("\"orders\"").expect("it is there").to_string()])
}

/// A session with a place in `orders` of a document, which has changed since.
fn with_a_changed_document() -> (Place, String) {
    let place = Place::new();
    let path = place.write("a.json", with_orders(false));
    let server = place.start(&["--session", "a", "a.json"]);
    indexed(&server);
    let mut tab = server.tab();
    let inside = place_in(&path, &orders_in(&with_orders(false)), 0.5);
    save(&mut tab, &path, &[inside]);
    drop(tab);
    let place = server.stop();
    assert_eq!(state(&place)["named"][0]["names"], json!(["orders"]));
    fs::write(&path, with_orders(true)).expect("it is written");
    (place, path)
}

/// Hooks with a gate that holds the search for lists.
fn searching() -> (Hooks, Gate, OpenAtEnd) {
    let gate = Gate::new();
    let hooks = Hooks {
        find_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    (hooks, gate.clone(), OpenAtEnd(gate))
}

fn found_again(place: Place) -> bool {
    let server = place.start(&SESSION);
    let hello = server.greeted_tab().1;
    let container = &view_of(&hello)["places"][0]["container"];
    *container == orders_in(&with_orders(true))
}

/// The end of the server, or of the tab, while a list is looked for says nothing about
/// the list.
#[test]
fn a_search_that_is_cut_off_loses_no_place() {
    for op in ["session.mend", "file.open", "file.reload"] {
        for by_the_tab in [false, true] {
            let (place, path) = with_a_changed_document();
            let is_reload = op == "file.reload";
            let away = place.path("away");
            if is_reload {
                fs::write(&path, with_orders(false)).expect("it is written");
            } else {
                fs::rename(&path, &away).expect("another name");
            }
            let (hooks, gate, _open) = searching();
            if is_reload {
                // The start looks for it, because the time of the file is another one.
                gate.open();
            }
            let server = place.start_with(&SESSION, hooks);
            gate.close();
            let (mut tab, hello) = server.greeted_tab();
            if is_reload {
                fs::write(&path, with_orders(true)).expect("it is written");
            } else {
                fs::rename(&away, &path).expect("its name");
            }
            let fields = match op {
                "session.mend" => mend(&[&path], "open"),
                "file.open" => json!({ "path": path }),
                _ => json!({ "file": hello["files"][0]["id"] }),
            };
            tab.send(op, fields);
            wait_until("the search", || gate.waiting() == 1);
            if by_the_tab {
                drop(tab);
                // Mending goes on without its tab.
                if op == "session.mend" {
                    gate.open();
                }
                wait_until("its end", || gate.waiting() == 0);
            }
            let place = server.stop();
            assert_eq!(
                state(&place)["named"][0]["names"],
                json!(["orders"]),
                "{op}"
            );
            assert!(found_again(place), "{op}, by the tab: {by_the_tab}");
        }
    }
}

fn copy_all(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("a folder");
    for entry in fs::read_dir(from).expect("the folder").flatten() {
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_all(&entry.path(), &to);
        } else if entry.file_name() == "lock" {
            // It is empty, and locked: Windows lets nobody read it then.
            fs::write(to, "").expect("it is written");
        } else {
            fs::copy(entry.path(), to).expect("it is copied");
        }
    }
}

/// What lies on the disk while lists are looked for is what a crash leaves. The state of
/// the file must not be there before the state of the session.
#[test]
fn a_crash_during_the_search_loses_no_place() {
    let (place, _) = with_a_changed_document();
    let folder = only(&place);
    let (hooks, gate, _open) = searching();
    let start = std::thread::spawn(move || place.start_with(&SESSION, hooks));
    wait_until("the search", || gate.waiting() == 1);
    let crashed = tempfile::tempdir().expect("a temporary folder");
    copy_all(&folder, crashed.path());
    gate.open();
    let place = start.join().expect("it starts").stop();
    fs::remove_dir_all(&folder).expect("the session");
    copy_all(crashed.path(), &folder);
    assert!(found_again(place));
}

/// The same between the reading and the writing.
#[test]
fn the_state_of_a_file_follows_that_of_the_session() {
    let place = Place::new();
    let path = place.write("a.json", with_orders(false));
    let (server, clock) = with_clock(place, &["a.json"], Hooks::default());
    indexed(&server);
    let (mut tab, hello) = server.greeted_tab();
    let inside = place_in(&path, &orders_in(&with_orders(false)), 0.5);
    save(&mut tab, &path, &[inside]);
    turn(&clock, SESSION_VIEW_INTERVAL);
    let folder = only(&server.place);
    let share = || state_in(&folder)["view"]["places"][0]["container"].clone();
    wait_until("the place", || share() == orders_in(&with_orders(false)));
    let identity = index_folders(&folder)[0].join("identity");
    // It comes behind the state.
    wait_until("the first state of the file", || identity.exists());
    fs::write(&path, with_orders(true)).expect("it is written");
    tab.ask("file.reload", json!({ "file": hello["files"][0]["id"] }));
    // In memory it is moved, just after the answer, and on the disk neither of the two is new.
    let now = orders_in(&with_orders(true));
    hello_that(&mut tab, "the list at its new place", |hello| {
        view_of(hello)["places"][0]["container"] == now
    });
    assert_eq!(share(), orders_in(&with_orders(false)));
    assert!(!identity.exists(), "a crash now would keep the old place");
    turn(&clock, SESSION_WRITE_DELAY);
    wait_until("the state of the file", || identity.exists());
    assert_eq!(share(), now);
}

/// The indexes of a file that had changed are kept, too, only later.
#[test]
fn a_changed_file_is_indexed_only_once() {
    let place = Place::new();
    let lines = place.write("a.jsonl", numbered_lines(200_000));
    let document = |last: u32| format!("{{\"orders\":[{}{last}]}}", "12345678,".repeat(300_000));
    let json = place.write("b.json", document(1));
    let place = place.start(&["--session", "a", "a.jsonl", "b.json"]).stop();
    fs::write(&json, document(22)).expect("it is written");
    fs::write(&lines, format!("0\n{}", numbered_lines(200_000))).expect("it is written");
    let server = place.start(&SESSION);
    indexed(&server);
    let (hooks, _, _open) = held();
    let server = server.stop().start_with(&SESSION, hooks);
    let hello = server.greeted_tab().1;
    assert_eq!(hello["files"][0]["records"], 200_001);
    assert_eq!(hello["files"][1]["records"], 1);
}

#[test]
fn a_list_that_is_not_found_in_time_is_told() {
    let (place, path) = with_a_changed_document();
    let (hooks, _gate, _open) = searching();
    let hooks = Hooks {
        find_time_max: Some(MOMENT),
        ..hooks
    };
    let mut server = place.start_with(&SESSION, hooks);
    let hello = server.greeted_tab().1;
    assert_eq!(open(&hello), ["a.json"]);
    assert_eq!(view_of(&hello)["places"], json!([]));
    assert_eq!(view_of(&hello)["active"], path);
    let said = server.notice();
    assert!(
        said.starts_with("The list orders in a.json was not found"),
        "{said}"
    );
}

/// After the loss of the indexes nobody knows whether the file is the same.
#[test]
fn a_search_that_is_unsure_is_told() {
    let (place, path) = with_a_changed_document();
    fs::write(&path, with_orders(false)).expect("it is written");
    fs::remove_dir_all(only(&place).join("indexes")).expect("the indexes");
    let (hooks, _gate, _open) = searching();
    let hooks = Hooks {
        find_time_max: Some(MOMENT),
        ..hooks
    };
    let mut server = place.start_with(&SESSION, hooks);
    let hello = server.greeted_tab().1;
    let container = &view_of(&hello)["places"][0]["container"];
    assert_eq!(*container, orders_in(&with_orders(false)));
    let said = server.notice();
    assert!(
        said.starts_with("The lists in a.json were not all checked in time."),
        "{said}"
    );
}

/// What was kept of a file was made from another way to read it.
#[test]
fn another_kind_takes_nothing_over() {
    let place = Place::new();
    // One line that is a document, and two that are lines.
    let path = place.write("a.json", "{\"a\":1}\n");
    let server = place.start(&["--session", "a", "a.json"]);
    let place = server.stop();
    let identity = || {
        let folder = &index_folders(&only(&place))[0];
        fs::read(folder.join("identity")).expect("the state of the file")
    };
    assert_eq!(state(&place)["files"][0].get("kind"), None);
    let first = identity();
    fs::rename(&path, place.path("away")).expect("another name");
    let (server, clock) = with_clock(place, &[], Hooks::default());
    fs::rename(server.path("away"), &path).expect("its name");
    let mut tab = server.tab();
    let folder = index_folders(&only(&server.place))[0].join("identity");
    assert_eq!(fs::read(&folder).expect("it is there"), first);
    let file = tab.ask("file.open", json!({ "path": path, "as": "jsonl" }));
    assert_eq!(file["file"]["kind"], "jsonl");
    // Dropped at once, and written anew with the session.
    assert!(!folder.exists());
    turn(&clock, SESSION_WRITE_DELAY);
    wait_until("the state of the file", || folder.exists());
}

#[test]
fn a_file_that_is_gone_is_missing() {
    let names = ["a.json", "b.json", "c.json", "d.json"];
    let place = Place::new();
    for name in names {
        place.write(name, "[1]");
    }
    let server = place.start(&[&SESSION[..], &names].concat());
    let mut tab = server.tab();
    let path = |name| shown_path(&server.path(name));
    save(
        &mut tab,
        &path("b.json"),
        &[place_in(&path("b.json"), &json!([]), 0.5)],
    );
    drop(tab);
    let place = server.stop();
    fs::remove_file(place.path("a.json")).expect("it was there");
    fs::remove_file(place.path("b.json")).expect("it was there");
    fs::create_dir(place.path("b.json")).expect("a folder");
    fs::write(place.path("c.json"), b"\xff\xfe1\0").expect("it is written");
    let server = place.start(&SESSION);
    let hello = server.greeted_tab().1;
    assert_eq!(open(&hello), ["d.json"]);
    let row = |name: &str, why: &str| (name.to_owned(), why.to_owned());
    let wanted = vec![
        row("a.json", "not_found"),
        row("b.json", "is_folder"),
        row("c.json", "encoding"),
    ];
    assert_eq!(missing(&hello["session"]), wanted);
    // Everything about them stays, for when they are back.
    assert_eq!(view_of(&hello)["places"][0]["fraction"], 0.5);
    assert_eq!(names_in(&state(&server.place)), names);
    // The user of a cloud machine may read everything.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut wanted = wanted;
        let place = server.stop();
        let path = place.path("d.json");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).expect("the bits");
        if fs::File::open(&path).is_err() {
            wanted.push(row("d.json", "no_permission"));
        }
        let server = place.start(&SESSION);
        assert_eq!(missing(&server.greeted_tab().1["session"]), wanted);
    }
}

/// The names of the events about files and the session, in their order.
fn told(tab: &Tab) -> Vec<String> {
    let names = tab.names().into_iter();
    let wanted = ["\"files.updated\"", "\"session.updated\""];
    names
        .filter(|name| wanted.contains(&name.as_str()))
        .collect()
}

#[test]
fn missing_files_are_mended() {
    const MANY: usize = 500;
    let place = Place::new();
    let paths: Vec<String> = (0..MANY)
        .map(|number| place.write(&format!("d/{number:03}.json"), "[1]"))
        .collect();
    // Each start opens no more than the command line may name.
    let mut place = place;
    for part in paths.chunks(150) {
        let args: Vec<&str> = SESSION
            .into_iter()
            .chain(part.iter().map(String::as_str))
            .collect();
        place = place.start(&args).stop();
    }
    fs::rename(place.path("d"), place.path("away")).expect("another name");
    let server = place.start(&SESSION);
    let (mut tab, hello) = server.greeted_tab();
    let mut other = server.tab();
    assert_eq!(missing(&hello["session"]).len(), MANY);
    assert_eq!(hello["files"], json!([]));

    fs::rename(server.path("away"), server.path("d")).expect("its name");
    let all: Vec<&str> = paths.iter().map(String::as_str).collect();
    let id = tab.send("session.mend", mend(&all, "open"));
    let session = tab.event("session.updated")["session"].take();
    assert_eq!(session["missing"], json!([]));
    // One list with all of them, and the answer before it.
    assert_eq!(told(&tab), ["\"files.updated\""]);
    let answer = format!("answer {id}");
    let at = |tab: &Tab, name: &str| tab.names().iter().position(|other| other == name);
    assert!(
        at(&tab, &answer) < at(&tab, "\"files.updated\""),
        "{:?}",
        tab.names()
    );
    assert_eq!(open(&tab.event("files.updated")).len(), MANY);
    tab.answer(id);
    // The other tab, too.
    other.event("session.updated");
    assert_eq!(told(&other), ["\"files.updated\""]);
    drop((tab, other));

    // Moved: its place and its key go with it.
    let mut tab = server.tab();
    save(&mut tab, all[7], &[place_in(all[7], &json!([]), 0.25)]);
    drop(tab);
    let place = server.stop();
    let key = state(&place)["files"][7]["key"].clone();
    fs::rename(place.path("d/007.json"), place.path("moved.json")).expect("another name");
    for name in ["d/008.json", "d/009.json"] {
        fs::remove_file(place.path(name)).expect("it was there");
    }
    let server = place.start(&SESSION);
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(missing(&hello["session"]).len(), 3);
    let to = |files: &[&str], path: &str| json!({ "files": files, "how": "move", "path": path });
    for wrong in [
        to(&all[7..9], "moved.json"),
        to(&[], "moved.json"),
        mend(&all[7..8], "move"),
        json!({ "files": [all[7]], "how": "open", "path": "moved.json" }),
    ] {
        assert_eq!(tab.refused("session.mend", wrong), "bad_request");
    }
    tab.ask("session.mend", to(&all[7..8], "moved.json"));
    let session = tab.event("session.updated")["session"].take();
    let moved = shown_path(&server.path("moved.json"));
    assert_eq!(missing(&session).len(), 2);
    assert_eq!(session["view"]["active"], moved);
    assert_eq!(
        session["view"]["places"],
        json!([place_in(&moved, &json!([]), 0.25)])
    );
    // In the order of the session it is where it was.
    tab.ask("session.mend", mend(&all[8..10], "remove"));
    assert_eq!(missing(&tab.event("session.updated")["session"]), []);
    drop(tab);
    let state = state(&server.stop());
    let names = names_in(&state);
    assert_eq!(names.len(), MANY - 2);
    assert_eq!(
        (names[7].as_str(), names[8].as_str()),
        ("moved.json", "010.json")
    );
    assert_eq!(state["files"][7]["key"], key);
}

#[test]
fn what_cannot_be_mended_stays_missing() {
    let place = Place::new();
    place.write("in/a.json", "[1]");
    let folder = shown_path(&place.path("in"));
    let place = place.start(&["--session", "a", "in/a.json"]).stop();
    fs::remove_file(place.path("in/a.json")).expect("it was there");
    let server = place.start(&["--session", "a"]);
    let (mut tab, hello) = server.greeted_tab();
    let path = shown_path(&server.path("in/a.json"));
    assert_eq!(hello["session"]["missing"][0]["path"], path);
    let mut mended = |fields: Value| {
        let answer = tab.ask("session.mend", fields);
        assert_eq!(answer.as_object().expect("an object").len(), 1, "{answer}");
        let session = tab.event("session.updated")["session"].take();
        assert_eq!(session["missing"][0]["path"], path);
        missing(&session)[0].1.clone()
    };
    assert_eq!(mended(mend(&[&path], "open")), "not_found");
    let to = json!({ "files": [path], "how": "move", "path": folder });
    assert_eq!(mended(to), "is_folder");
    assert_eq!(names_in(&state(&server.stop())), ["a.json"]);
}

#[test]
fn one_unknown_path_refuses_all() {
    let place = Place::new();
    let path = place.write("b.json", "[1]");
    let gone = shown_path(&place.path("a.json"));
    let server = place.start(&["--session", "a", "a.json", "b.json"]);
    let mut tab = server.tab();
    fs::write(server.path("a.json"), "[1]").expect("it is written");
    // One that is open is not missing.
    for other in ["/none.json", &path, ""] {
        for how in ["open", "remove"] {
            let code = tab.refused("session.mend", mend(&[&gone, other], how));
            assert_eq!(code, "not_found", "{other}");
        }
    }
    let hello = tab.ask("hello", json!({}));
    assert_eq!(
        (open(&hello).len(), missing(&hello["session"]).len()),
        (1, 1)
    );
    tab.ask("session.mend", mend(&[&gone, &gone], "open"));
    // The answer is followed by the events also when there is nothing to do.
    tab.event("session.updated");
    tab.ask("session.mend", mend(&[], "open"));
    tab.event("session.updated");
    let hello = tab.ask("hello", json!({}));
    assert_eq!(open(&hello), ["b.json", "a.json"]);
}

/// A project with a session that somebody else made.
#[cfg(unix)]
#[test]
fn a_session_of_somebody_else_opens_nothing_outside() {
    let place = Place::new();
    let outside = place.write("outside.json", "[1]");
    for name in ["p/a.json", "p/in/b.json"] {
        place.write(name, "[1]");
    }
    let link = |to: &Path, name: &str| {
        std::os::unix::fs::symlink(to, place.path(name)).expect("a link");
    };
    link(Path::new("in/b.json"), "p/inside.json");
    link(Path::new(&outside), "p/outside.json");
    // Whoever opens it waits for somebody who writes.
    let pipe = shown_path(&place.path("pipe"));
    let made = Command::new("mkfifo").arg(&pipe).status();
    assert!(made.expect("mkfifo is there").success());
    let through = shown_path(&place.path("p/../outside.json"));
    let paths = [
        "./a.json",
        "./inside.json",
        "./outside.json",
        &outside,
        &pipe,
        "/dev/zero",
        &through,
    ];
    let sessions = place.path("p/sessions");
    forge(&sessions, "a-12345678", &state_of("a", &paths));
    let args = ["--session", "a", "--session-dir", "p/sessions"];
    let server = place.start(&args);
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(open(&hello), ["a.json", "b.json"]);
    let why: Vec<_> = missing(&hello["session"])
        .into_iter()
        .map(|(_, why)| why)
        .collect();
    assert_eq!(why, ["held"; 5]);
    let said = &server.running().failures()[0].message();
    assert!(
        said.starts_with(sessions::not_opened(5, &sessions::PAGE_ASKS_AS_ANOTHER_MADE_IT).as_str()),
        "{said}"
    );

    // The user allows one of them, and tries the pipe and the device.
    tab.ask(
        "session.mend",
        mend(&[&outside, &pipe, "/dev/zero"], "open"),
    );
    let session = tab.event("session.updated")["session"].take();
    let row = |name: &str, why: &str| (name.to_owned(), why.to_owned());
    let wanted = [
        row("outside.json", "held"),
        row("pipe", "read_failed"),
        row("zero", "read_failed"),
        row("outside.json", "held"),
    ];
    assert_eq!(missing(&session), wanted);
    // The session is sealed by this user now. What was not allowed is still held.
    drop(tab);
    let server = server.stop().start(&args);
    let hello = server.greeted_tab().1;
    assert_eq!(open(&hello), ["a.json", "b.json", "outside.json"]);
    assert_eq!(missing(&hello["session"]), wanted);
    let said = &server.running().failures()[0].message();
    assert!(
        said.starts_with(sessions::not_opened(2, &sessions::PAGE_ASKS).as_str()),
        "{said}"
    );
    // The page names them by their paths, and the user picks one of them.
    let mut tab = server.tab();
    let held = shown_path(&server.path("p/outside.json"));
    tab.ask("session.mend", mend(&[&held], "open"));
    let session = tab.event("session.updated")["session"].take();
    // It leads to a file that is open already, so it is out of the session.
    assert_eq!(missing(&session).len(), 3);
    // A file that the user names on the command line is allowed.
    drop(tab);
    let place = server.stop();
    let folder = place.path("q/sessions");
    let real = place.write("real.json", "[1]");
    forge(&folder, "a-12345678", &state_of("a", &[&real]));
    let args = ["--session", "a", "--session-dir", "q/sessions", "real.json"];
    let server = place.start(&args);
    let hello = server.greeted_tab().1;
    assert_eq!(
        (open(&hello).len(), &hello["session"]["missing"]),
        (1, &json!([]))
    );
    assert_eq!(server.running().failures(), []);
}

/// The state names real paths. A link that leads out of the project was put there after
/// the user had opened the file.
#[cfg(unix)]
#[test]
fn a_link_that_came_later_leads_nowhere() {
    let place = Place::new();
    let outside = place.write("out/x.json", "[1,2]");
    for name in ["p/a.json", "p/d/b.json", "p/c.json", "p/e.json"] {
        place.write(name, "[1]");
    }
    let args = ["--session", "a", "--session-dir", "p/sessions"];
    let files = [
        "p/a.json",
        "p/d/b.json",
        "p/c.json",
        "p/e.json",
        "out/x.json",
    ];
    let place = place.start(&[&args[..], &files].concat()).stop();
    let relink = |to: &Path, name: &str| {
        let path = place.path(name);
        let _ = fs::remove_file(&path).or_else(|_| fs::remove_dir_all(&path));
        std::os::unix::fs::symlink(to, path).expect("a link");
    };
    relink(Path::new(&outside), "p/a.json");
    relink(&place.path("out"), "p/d");
    // This one stays in the project, and this one leads in a circle.
    relink(Path::new("e.json"), "p/c.json");
    fs::write(place.path("p/e.json"), "[1,2,3]").expect("it is written");
    let server = place.start(&args);
    let (mut tab, hello) = server.greeted_tab();
    // `c.json` is `e.json` now.
    assert_eq!(open(&hello), ["e.json", "x.json"]);
    let held = |name: &str| (name.to_owned(), "link".to_owned());
    let said = &server.running().failures()[0].message();
    assert!(
        said.starts_with(sessions::not_opened(2, &sessions::PAGE_ASKS).as_str()),
        "{said}"
    );
    assert_eq!(missing(&hello["session"]), [held("a.json"), held("b.json")]);
    let path = hello["session"]["missing"][0]["path"]
        .as_str()
        .expect("a path");
    tab.ask("session.mend", mend(&[path], "open"));
    let session = tab.event("session.updated")["session"].take();
    assert_eq!(missing(&session), [held("b.json")]);
    assert_eq!(
        session["missing"][0]["message"],
        bigjson_text::files::LINK_LEADS_OUT.as_str()
    );
    // The next start does not look at it, and knows the reason all the same. That of a file
    // that somebody else named is another one.
    drop(tab);
    let place = server.stop();
    let folder = place.path("p/sessions");
    let mut inside = fs::read_dir(&folder).expect("the sessions").flatten();
    let made = inside.find(|entry| entry.path().is_dir());
    let state = state_in(&made.expect("a session").path());
    let entry = |name: &str| {
        let files = state["files"].as_array().expect("files");
        let is_it = |file: &&Value| file["path"].as_str().expect("a path").ends_with(name);
        files.iter().find(is_it).expect("it is there").clone()
    };
    assert_eq!(
        (&entry("b.json")["held"], &entry("b.json")["link"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(entry("x.json").get("link"), None);
    let server = place.start(&args);
    let hello = server.greeted_tab().1;
    assert_eq!(open(&hello), ["e.json", "x.json"]);
    assert_eq!(missing(&hello["session"]), [held("b.json")]);

    // The same state is of somebody else now: what it says about the reason does not count.
    let place = server.stop();
    fs::remove_dir_all(&folder).expect("it goes");
    let mut theirs = state.clone();
    theirs["files"].as_array_mut().expect("files").push(
        json!({ "key": "00000000000000aa", "path": "/outside/y.json",
            "origin": { "from": "named" }, "held": true, "link": true }),
    );
    forge(&folder, "a-12345678", &theirs);
    let server = place.start(&args);
    let (mut tab, hello) = server.greeted_tab();
    let whys = |session: &Value| -> Vec<String> {
        missing(session).into_iter().map(|(_, why)| why).collect()
    };
    // Also the file outside that was open, and the link that the user had allowed.
    assert!(!open(&hello).iter().any(|name| name == "x.json"));
    let rows = whys(&hello["session"]);
    assert!(
        rows.len() >= 3 && rows.iter().all(|why| why == "held"),
        "{rows:?}"
    );
    let messages = hello["session"]["missing"].as_array().expect("rows");
    assert!(
        messages
            .iter()
            .all(|row| row["message"] == bigjson_text::files::MADE_BY_ANOTHER.as_str())
    );
    // Nor does it when the user's bigjson has written it, and both reasons are there then.
    let own = server.write("p/own.json", "[7]");
    tab.open(&own);
    drop(tab);
    let place = server.stop();
    fs::remove_file(&own).expect("it goes");
    std::os::unix::fs::symlink(&outside, &own).expect("a link");
    let server = place.start(&args);
    let hello = server.greeted_tab().1;
    let mut both = rows.clone();
    both.push("link".to_owned());
    assert_eq!(whys(&hello["session"]), both);
    assert!(!open(&hello).iter().any(|name| name == "x.json"));
}

#[cfg(unix)]
#[test]
fn a_path_of_another_system_is_not_opened() {
    let place = Place::new();
    // The name that such a path would have here.
    place.write(r"C:\x.json", "[1]");
    let paths = [r"C:\x.json", "C:/x.json", r"\\server\share\x.json"];
    let sessions = place.folders().sessions;
    let mut state = state_of("a", &paths);
    forge(&sessions, "a-12345678", &state);
    let server = place.start(&SESSION);
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(missing(&hello["session"]).len(), 3);
    tab.ask("session.mend", mend(&paths, "open"));
    let session = tab.event("session.updated")["session"].take();
    let why: Vec<_> = missing(&session).into_iter().map(|(_, why)| why).collect();
    assert_eq!(why, ["not_found"; 3]);
    drop(tab);
    // Also in a session of this user, where nothing is held.
    let place = server.stop();
    state = support::session::state(&place);
    assert_eq!(state["files"][0].get("held"), None);
    let server = place.start(&SESSION);
    let hello = server.greeted_tab().1;
    let why: Vec<_> = missing(&hello["session"])
        .into_iter()
        .map(|(_, why)| why)
        .collect();
    assert_eq!(
        (why, open(&hello).len()),
        (vec!["not_found".to_owned(); 3], 0)
    );
}

#[test]
fn an_opened_file_is_the_missing_one() {
    let place = Place::new();
    let path = place.write("a.jsonl", numbered_lines(10));
    let server = place.start(&["--session", "a", "--as", "jsonl", "a.jsonl"]);
    let mut tab = server.tab();
    save(&mut tab, &path, &[place_in(&path, &json!([]), 0.5)]);
    drop(tab);
    let place = server.stop();
    let key = state(&place)["files"][0]["key"].clone();
    fs::rename(&path, place.path("away")).expect("another name");
    let server = place.start(&SESSION);
    let mut tab = server.tab();
    fs::rename(server.path("away"), &path).expect("its name");
    let file = tab.open(&path);
    assert_eq!(file["name"], "a.jsonl");
    let session = tab.event("session.updated")["session"].take();
    assert_eq!(told(&tab), ["\"files.updated\""]);
    assert_eq!(session["missing"], json!([]));
    assert_eq!(session["view"]["places"][0]["fraction"], 0.5);
    drop(tab);
    let state = state(&server.stop());
    assert_eq!(names_in(&state), ["a.jsonl"]);
    assert_eq!(state["files"][0]["key"], key);
    assert_eq!(state["files"][0]["kind"], "jsonl");
}

// -------------------------------------------------------------------- writing

/// A server with an open session whose writing the test decides.
fn with_clock(place: Place, args: &[&str], hooks: Hooks) -> (Server, Clock) {
    let clock = Clock::new();
    let hooks = Hooks {
        clock: Some(clock.clone()),
        ..hooks
    };
    (
        place.start_with(&[&SESSION[..], args].concat(), hooks),
        clock,
    )
}

/// Waits until something is due, and turns the clock.
fn turn(clock: &Clock, by: std::time::Duration) {
    wait_until("a time that is awaited", || clock.is_awaited());
    clock.advance(by);
}

fn wait_writes(server: &Server, count: u64) {
    wait_until("a state on the disk", || {
        session_writes(server.running()) >= count
    });
}

const MOMENT: std::time::Duration = std::time::Duration::from_millis(1);

#[test]
fn a_new_file_is_written_within_a_second() {
    let place = Place::new();
    let path = place.write("a.json", "[1]");
    let (server, clock) = with_clock(place, &[], Hooks::default());
    let mut tab = server.tab();
    let folder = only(&server.place);
    let before = session_writes(server.running());
    tab.open(&path);
    turn(&clock, SESSION_WRITE_DELAY - MOMENT);
    // Another change does not move the time.
    tab.ask("prefs.set", json!({ "key": "historyUse", "value": "a" }));
    assert_eq!(names_in(&state_in(&folder)), [""; 0]);
    assert_eq!(session_writes(server.running()), before);
    turn(&clock, MOMENT);
    wait_until("the file in the state", || {
        names_in(&state_in(&folder)) == ["a.json"]
    });
    assert_eq!(state_in(&folder)["history"][0]["text"], "a");
}

/// The folders of indexes in a session.
fn index_folders(session: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(session.join("indexes")).into_iter().flatten();
    entries.flatten().map(|entry| entry.path()).collect()
}

#[test]
fn closing_a_file_takes_it_out() {
    let place = Place::new();
    let paths = [
        place.write("a.jsonl", numbered_lines(200_000)),
        place.write("b.json", "{\"x\":[1]}"),
    ];
    let (server, clock) = with_clock(place, &["a.jsonl", "b.json"], Hooks::default());
    let folder = only(&server.place);
    let hello = indexed(&server);
    let mut tab = server.tab();
    let places = [
        place_in(&paths[0], &json!([]), 0.5),
        place_in(&paths[1], &json!([]), 0.5),
    ];
    save(&mut tab, &paths[0], &places);
    assert_eq!(index_folders(&folder).len(), 2);
    let key = state_in(&folder)["files"][0]["key"]
        .as_str()
        .expect("a key")
        .to_owned();
    let indexes = folder.join("indexes").join(key);
    assert!(indexes.join("identity").exists());
    tab.ask("file.close", json!({ "file": hello["files"][0]["id"] }));
    // In memory at once, and on the disk before anything is deleted.
    let view = view_of(&tab.ask("hello", json!({}))).clone();
    assert_eq!(
        (&view["active"], &view["places"]),
        (&Value::Null, &json!([places[1]]))
    );
    assert!(indexes.exists());
    turn(&clock, SESSION_WRITE_DELAY);
    wait_gone(&indexes);
    assert_eq!(names_in(&state_in(&folder)), ["b.json"]);
    assert_eq!(index_folders(&folder).len(), 1);
    // The files of the user stay, and a file that comes back is a new one.
    let file = tab.open(&paths[0]);
    assert_eq!(tab.indexed(&file)["records"], 200_000);
    let view = view_of(&tab.ask("hello", json!({}))).clone();
    assert_eq!(view["places"], json!([places[1]]));
    // Somebody else has put something into this folder.
    let state = state(&server.stop());
    assert_eq!(names_in(&state), ["b.json", "a.jsonl"]);
}

#[test]
fn many_files_are_closed_together() {
    const MANY: usize = 150;
    // As the page does it: a tab may have 256 requests that wait, and a busy machine works
    // them off later than they come.
    const CLOSED_TOGETHER: usize = 100;
    for no_deleting in [false, true] {
        let place = Place::new();
        for number in 3..MANY {
            place.write(&format!("d/{number}.json"), "[1]");
        }
        // Copies of dropped files, as they are in a session.
        let name = |number: usize| format!("{number:032x}.json");
        let mut state = state_of("a", &["/0", "/1", "/2"]);
        let folder = place.folders().sessions.join("a-12345678");
        fs::create_dir_all(folder.join("copies")).expect("a folder");
        for number in 0..3 {
            let file = &mut state["files"][number];
            file.as_object_mut().expect("an object").remove("path");
            file["copy"] = name(number).into();
            file["origin"]["from"] = "dropped".into();
            let copy = folder.join("copies").join(name(number));
            fs::write(copy, "[1]").expect("a copy");
        }
        forge(&place.folders().sessions, "a-12345678", &state);
        let copies = || {
            fs::read_dir(folder.join("copies"))
                .expect("the folder")
                .count()
        };

        // Held while the files are closed: a slow machine would tell a list now and then.
        let list_gate = Gate::new();
        list_gate.open();
        let hooks = Hooks {
            no_deleting,
            list_gate: Some(list_gate.clone()),
            ..Hooks::default()
        };
        let (server, clock) = with_clock(place, &["--from-dir", "d"], hooks);
        let _open = OpenAtEnd(list_gate.clone());
        let (mut tab, hello) = server.greeted_tab();
        // Somebody else made it, so the copies wait for a word.
        let held: Vec<&str> = hello["session"]["missing"]
            .as_array()
            .expect("a list")
            .iter()
            .map(|row| row["path"].as_str().expect("a path"))
            .collect();
        tab.ask("session.mend", mend(&held, "open"));
        tab.event("session.updated");
        let hello = tab.ask("hello", json!({}));
        let files = hello["files"].as_array().expect("a list");
        assert_eq!((files.len(), copies()), (MANY, 3));
        turn(&clock, SESSION_WRITE_DELAY);
        wait_writes(&server, 2);
        let (writes, lists) = (
            session_writes(server.running()),
            lists_told(server.running()),
        );
        list_gate.close();
        for files in files.chunks(CLOSED_TOGETHER) {
            let ids: Vec<u64> = files
                .iter()
                .map(|file| tab.send("file.close", json!({ "file": file["id"] })))
                .collect();
            for id in ids {
                let answer = tab.answer(id);
                assert!(answer.get("ev").is_none(), "{answer}");
            }
        }
        turn(&clock, SESSION_WRITE_DELAY);
        wait_writes(&server, writes + 1);
        list_gate.open();
        let told = || lists_told(server.running()) - lists;
        wait_until("a list", || told() > 0);
        // One can have been on its way before the first was closed.
        assert!((1..=2).contains(&told()), "{} lists", told());
        tab.settle();
        assert!(!tab.names().contains(&"\"session.updated\"".to_owned()));
        if !no_deleting {
            wait_until("the end of the copies", || copies() == 0);
        }
        let last = session_writes(server.running()) - writes;
        assert!((1..=2).contains(&last), "{last} states");
        assert_eq!(names_in(&state_in(&folder)), [""; 0]);
        drop(tab);
        // After a crash between the two, the next start deletes them.
        assert_eq!(copies(), if no_deleting { 3 } else { 0 });
        let server = server.stop().start(&SESSION);
        assert_eq!((copies(), open(&server.greeted_tab().1).len()), (0, 0));
    }
}

/// What the state on the disk may still name is not deleted: not before the writing, and
/// not when it was closed while the state was written.
#[test]
fn nothing_goes_before_the_state_without_it() {
    let place = Place::new();
    for name in ["a.json", "b.json"] {
        place.write(name, "[1]");
    }
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    // The start is not held.
    gate.open();
    let hooks = Hooks {
        written_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let (server, clock) = with_clock(place, &["a.json", "b.json"], hooks);
    let (mut tab, hello) = server.greeted_tab();
    gate.close();
    let folder = only(&server.place);
    let first = state_in(&folder);
    let folders = [0, 1].map(|at| {
        let key = first["files"][at]["key"]
            .as_str()
            .expect("a key")
            .to_owned();
        folder.join("indexes").join(key)
    });
    tab.ask("file.close", json!({ "file": hello["files"][0]["id"] }));
    turn(&clock, SESSION_WRITE_DELAY);
    wait_until("the first state", || gate.waiting() == 1);
    assert_eq!(names_in(&state_in(&folder)), ["b.json"]);
    assert!(folders.iter().all(|folder| folder.exists()));
    // While it is held, the next file is closed.
    tab.ask("file.close", json!({ "file": hello["files"][1]["id"] }));
    gate.open();
    wait_gone(&folders[0]);
    // The next state has to be there first.
    wait_until("a time that is awaited", || clock.is_awaited());
    assert_eq!(names_in(&state_in(&folder)), ["b.json"]);
    assert!(folders[1].exists());
    turn(&clock, SESSION_WRITE_DELAY);
    wait_gone(&folders[1]);
    assert_eq!(names_in(&state_in(&folder)), [""; 0]);
}

/// It is on its way out, and the user has another thought.
#[test]
fn a_copy_that_is_opened_again_stays() {
    let place = Place::new();
    let name = format!("{:032x}.json", 7);
    let mut state = state_of("a", &["/x"]);
    let file = &mut state["files"][0];
    file.as_object_mut().expect("an object").remove("path");
    file["copy"] = name.as_str().into();
    file["origin"]["from"] = "dropped".into();
    let folder = place.path("p/sessions/a-12345678");
    fs::create_dir_all(folder.join("copies")).expect("a folder");
    let copy = folder.join("copies").join(&name);
    fs::write(&copy, "[1]").expect("a copy");
    fs::write(copy.with_extension("json.name"), "dropped.json").expect("its name");
    forge(&place.path("p/sessions"), "a-12345678", &state);

    let args = ["--session-dir", "p/sessions"];
    let (server, clock) = with_clock(place, &args, Hooks::default());
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(open(&hello), ["dropped.json"]);
    let writes = session_writes(server.running());
    tab.ask("file.close", json!({ "file": hello["files"][0]["id"] }));
    let file = tab.open(&shown_path(&copy));
    assert_eq!(file["name"], "dropped.json");
    turn(&clock, SESSION_WRITE_DELAY);
    wait_writes(&server, writes + 1);
    assert!(copy.exists());
    assert_eq!(state_in(&folder)["files"][0]["copy"], name);
    // The list of recent files outlives the session, and the copy does not.
    assert_eq!(tab.ask("fs.recent", json!({}))["files"], json!([]));
    tab.ask("file.close", json!({ "file": file["id"] }));
    turn(&clock, SESSION_WRITE_DELAY);
    wait_gone(&copy);
}

/// bigjson makes no links there. The yes of the user is for a copy, and not for what
/// somebody else has put in its place.
#[cfg(unix)]
#[test]
fn a_copy_that_was_replaced_by_a_link_is_not_opened() {
    let place = Place::new();
    let secret = place.write("secret.json", "[1]");
    let name = format!("{:032x}.json", 7);
    let mut state = state_of("a", &["/x"]);
    let file = &mut state["files"][0];
    file.as_object_mut().expect("an object").remove("path");
    file["copy"] = name.as_str().into();
    file["origin"]["from"] = "dropped".into();
    let sessions = place.folders().sessions;
    let copies = sessions.join("a-12345678").join("copies");
    fs::create_dir_all(&copies).expect("a folder");
    let copy = copies.join(&name);
    std::os::unix::fs::symlink(&secret, &copy).expect("a link");
    forge(&sessions, "a-12345678", &state);

    let server = place.start(&SESSION);
    let (mut tab, hello) = server.greeted_tab();
    let row = |why: &str| [(name.clone(), why.to_owned())];
    assert_eq!(missing(&hello["session"]), row("held"));
    tab.ask("session.mend", mend(&[&shown_path(&copy)], "open"));
    let session = tab.event("session.updated")["session"].take();
    assert_eq!(missing(&session), row("not_found"));
    assert_eq!(tab.ask("hello", json!({}))["files"], json!([]));
    // Without the link the same yes opens it.
    fs::remove_file(&copy).expect("the link goes");
    fs::write(&copy, "[1]").expect("a copy");
    tab.ask("session.mend", mend(&[&shown_path(&copy)], "open"));
    let hello = hello_that(&mut tab, "the copy", |hello| hello["files"] != json!([]));
    assert_eq!(hello["files"][0]["path"], shown_path(&copy));
}

/// A missing file is opened by two tabs at once, in both ways.
#[test]
fn two_tabs_that_open_one_file_get_one() {
    let place = Place::new();
    let path = place.write("a.jsonl", numbered_lines(10));
    let server = place.start(&["--session", "a", "a.jsonl"]);
    let mut tab = server.tab();
    save(&mut tab, &path, &[place_in(&path, &json!([]), 0.5)]);
    drop(tab);
    let place = server.stop();
    let key = state(&place)["files"][0]["key"].clone();
    fs::rename(&path, place.path("away")).expect("another name");
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let hooks = Hooks {
        open_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let server = place.start_with(&SESSION, hooks);
    let (mut one, mut two) = (server.tab(), server.tab());
    fs::rename(server.path("away"), &path).expect("its name");
    let first = one.send("session.mend", mend(&[&path], "open"));
    let second = two.send("file.open", json!({ "path": path }));
    wait_until("both", || gate.waiting() == 2);
    gate.open();
    assert_eq!(one.answer(first).get("ev"), None);
    assert_eq!(two.answer(second)["file"]["path"], path);
    let hello = one.ask("hello", json!({}));
    assert_eq!(
        (open(&hello).len(), missing(&hello["session"]).len()),
        (1, 0)
    );
    assert_eq!(view_of(&hello)["places"][0]["fraction"], 0.5);
    drop((one, two));
    let state = state(&server.stop());
    assert_eq!(names_in(&state), ["a.jsonl"]);
    assert_eq!(state["files"][0]["key"], key);
}

/// The server ends while files are mended. What is not open yet is as before.
#[test]
fn an_end_during_the_mending_loses_nothing() {
    let place = Place::new();
    let path = place.write("a.json", "[1]");
    let server = place.start(&["--session", "a", "a.json"]);
    let mut tab = server.tab();
    save(&mut tab, &path, &[place_in(&path, &json!([]), 0.5)]);
    drop(tab);
    let place = server.stop();
    let before = state(&place);
    fs::rename(&path, place.path("away")).expect("another name");
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let hooks = Hooks {
        open_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let server = place.start_with(&SESSION, hooks);
    let mut tab = server.tab();
    fs::rename(server.path("away"), &path).expect("its name");
    tab.send("session.mend", mend(&[&path], "open"));
    wait_until("the file", || gate.waiting() == 1);
    let place = server.stop();
    let after = state(&place);
    assert_eq!(
        (&after["files"], &after["view"]),
        (&before["files"], &before["view"])
    );
    let server = place.start(&SESSION);
    assert_eq!(open(&server.greeted_tab().1), ["a.json"]);
}

#[test]
fn a_view_is_written_every_five_seconds() {
    let place = Place::new();
    let path = place.write("a.json", "[1]");
    let (server, clock) = with_clock(place, &["a.json"], Hooks::default());
    let mut tab = server.tab();
    let folder = only(&server.place);
    let share = |state: &Value| state["view"]["places"][0]["fraction"].clone();
    let begun = session_writes(server.running());
    for round in 1..=2_u32 {
        for number in 1..=25_u32 {
            let part = f64::from(round) / 4.0 + f64::from(number) / 1_000.0;
            save(&mut tab, &path, &[place_in(&path, &json!([]), part)]);
        }
        let last = json!(f64::from(round) / 4.0 + 0.025);
        turn(&clock, SESSION_VIEW_INTERVAL - MOMENT);
        // The answer to a further request comes first.
        tab.settle();
        assert_ne!(share(&state_in(&folder)), last);
        turn(&clock, MOMENT);
        wait_until("the last view", || share(&state_in(&folder)) == last);
        wait_writes(&server, begun + u64::from(round));
        assert_eq!(session_writes(server.running()), begun + u64::from(round));
    }
    // Nothing more is due.
    assert!(!clock.is_awaited());
}

/// They are work of the user, as a filter in the history is.
#[test]
fn stages_are_written_within_a_second() {
    let place = Place::new();
    let path = place.write("a.json", "[1]");
    let (server, clock) = with_clock(place, &["a.json"], Hooks::default());
    let (mut tab, hello) = server.greeted_tab();
    let folder = only(&server.place);
    let texts = || {
        let stages = &state_in(&folder)["view"]["places"][0]["stages"];
        let stages = stages.as_array().into_iter().flatten();
        let texts = stages.map(|stage| stage["text"].as_str().expect("a text").to_owned());
        texts.collect::<Vec<_>>()
    };
    let steps: [(Value, &[&str]); 4] = [
        (json!({ "kind": "add", "text": "a == 1" }), &["a == 1"]),
        (
            json!({ "kind": "add", "text": "b == 1", "parent": 1 }),
            &["a == 1", "b == 1"],
        ),
        (
            json!({ "kind": "edit", "stage": 2, "text": "b == 2" }),
            &["a == 1", "b == 2"],
        ),
        (json!({ "kind": "delete", "stage": 1 }), &[]),
    ];
    for (step, expected) in steps {
        let file = &hello["files"][0]["id"];
        tab.ask(
            "stages.change",
            json!({ "file": file, "container": [], "change": step }),
        );
        save(&mut tab, &path, &[place_in(&path, &json!([]), 0.5)]);
        turn(&clock, SESSION_WRITE_DELAY);
        wait_until("the stages", || texts() == expected);
    }
}

/// The tasks of two requests can end in another order than they were begun in.
#[test]
fn the_newest_view_counts() {
    let place = Place::new();
    let path = place.write("a.json", "{\"list\":[[1]]}");
    // The first `session.save` waits before its work starts.
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let first = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (held, is_first) = (gate.clone(), Arc::clone(&first));
    let hooks = Hooks {
        before_request: Some(Arc::new(move |op| {
            if op == "session.save" && is_first.swap(false, std::sync::atomic::Ordering::SeqCst) {
                held.wait(&bigjson_core::cancel::Cancel::new());
            }
        })),
        ..Hooks::default()
    };
    let (server, _clock) = with_clock(place, &["a.json"], hooks);
    let (mut one, mut two) = (server.tab(), server.tab());
    let view = |share: f64| json!({ "view": { "active": path, "places": [place_in(&path, &json!([]), share)] } });
    let old = one.send("session.save", view(0.1));
    wait_until("the first request", || gate.waiting() == 1);
    two.ask("session.save", view(0.9));
    gate.open();
    assert_eq!(one.answer(old).get("ev"), None);
    let hello = one.ask("hello", json!({}));
    assert_eq!(view_of(&hello)["places"][0]["fraction"], 0.9);
}

#[test]
fn a_new_tab_gets_the_newest_view() {
    let place = Place::new();
    let path = place.write("a.json", "[1]");
    let (server, clock) = with_clock(place, &["a.json"], Hooks::default());
    let mut tab = server.tab();
    save(&mut tab, &path, &[place_in(&path, &json!([]), 0.5)]);
    let hello = server.greeted_tab().1;
    assert_eq!(view_of(&hello)["places"][0]["fraction"], 0.5);
    // It is not on the disk yet.
    wait_until("a time that is awaited", || clock.is_awaited());
    assert_eq!(state(&server.place)["view"]["places"], json!([]));
}

#[test]
fn the_end_writes() {
    let place = Place::new();
    let path = place.write("a.json", "[1]");
    let (server, _clock) = with_clock(place, &["a.json"], Hooks::default());
    let mut tab = server.tab();
    save(&mut tab, &path, &[place_in(&path, &json!([]), 0.5)]);
    drop(tab);
    let state = state(&server.stop());
    assert_eq!(state["view"]["places"][0]["fraction"], 0.5);

    #[cfg(unix)]
    for (signal, share) in [("TERM", 0.25), ("HUP", 0.5), ("QUIT", 0.75), ("INT", 1.0)] {
        let place = Arc::new(Place::new());
        let path = place.write("a.json", "[1]");
        let args = [&["--port", "0"], &SESSION[..], &["a.json"]].concat();
        let program = Program::start(Arc::clone(&place), &args);
        let mut tab = program.greeted_tab().0;
        save(&mut tab, &path, &[place_in(&path, &json!([]), share)]);
        program.signal(signal);
        assert_eq!(program.end().0, Some(0), "{signal}");
        let state = support::session::state(&place);
        assert_eq!(state["view"]["places"][0]["fraction"], share, "{signal}");
    }
}

/// The schema that a user has written is there again after a crash.
#[cfg(unix)]
#[test]
fn a_check_survives_a_kill() {
    let place = Arc::new(Place::new());
    let path = place.write("a.json", "[1]");
    let args = [&["--port", "0"], &SESSION[..], &["a.json"]].concat();
    let mut program = Program::start(Arc::clone(&place), &args);
    let mut tab = program.greeted_tab().0;
    let mut saved = place_in(&path, &json!([]), 0.5);
    let schema = "{\n  \"type\": \"string\"\n}";
    saved["check"] =
        json!({ "on": true, "schema": schema, "show": "violations", "kind": ". · type" });
    save(&mut tab, &path, std::slice::from_ref(&saved));
    let on_disk = || state(&place)["view"]["places"].clone();
    wait_until("the state on the disk", || {
        on_disk()[0]["check"]["schema"] == schema
    });
    program.signal("KILL");
    assert_eq!(program.end().0, None, "it has ended by itself");
    program = Program::start(Arc::clone(&place), &args);
    let hello = program.greeted_tab().1;
    assert_eq!(view_of(&hello)["places"], json!([saved]));
}

/// A disk that hangs does not hold up the end for ever.
#[test]
fn a_disk_that_hangs_does_not_stop_the_end() {
    let place = Place::new();
    let path = place.write("a.json", "[1]");
    let gate = Gate::new();
    gate.open();
    let hooks = Hooks {
        disk_gate: Some(gate.clone()),
        // The thread that writes need not even have begun.
        session_end_max: Some(Duration::ZERO),
        ..Hooks::default()
    };
    let (mut server, _clock) = with_clock(place, &["a.json"], hooks);
    // Dropped before the server, whose runtime waits for its threads.
    let _open = OpenAtEnd(gate.clone());
    gate.close();
    let mut tab = server.tab();
    save(&mut tab, &path, &[place_in(&path, &json!([]), 0.5)]);
    let told = server.stop_running();
    assert_eq!(told.len(), 1);
    assert!(told[0].starts_with("The disk does not answer"), "{told:?}");
}

/// What has the name of the new state keeps it from being written, for every user.
#[test]
fn a_folder_that_cannot_be_written_is_told_once() {
    let place = Place::new();
    let path = place.write("a.json", "[1]");
    place.write("b.json", "[1]");
    let (server, clock) = with_clock(place, &["b.json"], Hooks::default());
    let (mut tab, hello) = server.greeted_tab();
    let folder = only(&server.place);
    let in_the_way = folder.join("session.jsonl.new");
    fs::create_dir(&in_the_way).expect("a folder");
    let file = tab.open(&path);
    turn(&clock, SESSION_WRITE_DELAY);
    let error = tab.event("error");
    assert_eq!(
        (&error["code"], error.get("re")),
        (&json!("write_failed"), None)
    );
    let message = error["message"].as_str().expect("text");
    assert!(
        message.starts_with(sessions::not_saved("").as_str()),
        "{message}"
    );
    // It goes on, tries again at the next change, and does not say it again.
    let writes = session_writes(server.running());
    for file in [&file, &hello["files"][0]] {
        tab.ask("file.close", json!({ "file": file["id"] }));
    }
    turn(&clock, SESSION_WRITE_DELAY);
    wait_writes(&server, writes + 1);
    // The state on the disk still names one of them, so its indexes stay, too.
    let on_disk = state_in(&folder);
    let key = on_disk["files"][0]["key"].as_str().expect("a key");
    let indexes = folder.join("indexes").join(key);
    assert!(indexes.exists());
    tab.open(&path);
    wait_until("a time that is awaited", || clock.is_awaited());
    assert_eq!(names_in(&state_in(&folder)), ["b.json"]);
    fs::remove_dir(&in_the_way).expect("it is empty");
    turn(&clock, SESSION_WRITE_DELAY);
    wait_until("the state", || names_in(&state_in(&folder)) == ["a.json"]);
    wait_gone(&indexes);
    tab.settle();
    assert!(!tab.names().contains(&"\"error\"".to_owned()));
}

#[test]
fn a_place_of_a_strange_file_is_left_out() {
    let place = Place::new();
    let list = (0..21).map(|_| "[1]").collect::<Vec<_>>().join(",");
    let path = place.write("a.json", format!("[{list}]"));
    let strange = place.write("b.json", "[1]");
    let server = place.start(&["--session", "a", "a.json"]);
    let mut tab = server.tab();
    let mut places: Vec<Value> = (0..21)
        .map(|at| place_in(&path, &json!([(1 + 4 * at).to_string()]), 7.0))
        .collect();
    places.insert(1, place_in(&strange, &json!([]), 0.5));
    save(&mut tab, &strange, &places);
    let hello = tab.ask("hello", json!({}));
    let view = view_of(&hello);
    let kept = view["places"].as_array().expect("a list");
    assert_eq!((kept.len(), &view["active"]), (20, &Value::Null));
    assert!(
        kept.iter()
            .all(|place| place["file"] == path && place["fraction"] == 1.0)
    );
    // The newest one is there, and the oldest is not.
    assert_eq!(kept[0]["container"], places[0]["container"]);
    assert_eq!(kept[19]["container"], places[20]["container"]);
}

/// A tab that has not heard yet of a switch shows files of the session before.
#[test]
fn a_view_of_another_session_is_ignored() {
    let place = Place::new();
    let path = place.write("a.json", "[1]");
    let server = place.start(&["--session", "a", "a.json"]);
    let (mut tab, hello) = server.greeted_tab();
    let id = hello["session"]["id"].clone();
    let mut share_after = |session: Option<Value>, fraction: f64| {
        let places = [place_in(&path, &json!([]), fraction)];
        let mut fields = json!({ "view": { "active": path, "places": places } });
        if let Some(session) = session {
            fields["session"] = session;
        }
        tab.ask("session.save", fields);
        view_of(&tab.ask("hello", json!({})))["places"][0]["fraction"].clone()
    };
    assert_eq!(share_after(Some(id), 0.25), 0.25);
    assert_eq!(share_after(Some("b-12345678".into()), 0.5), 0.25);
    // One that means the open one, whatever that is.
    assert_eq!(share_after(None, 0.75), 0.75);
}

#[test]
fn missing_files_keep_their_places() {
    let place = Place::new();
    let paths = ["a.json", "b.json", "c.json"].map(|name| place.write(name, "[1]"));
    let server = place.start(&["--session", "a", "a.json", "b.json", "c.json"]);
    let mut tab = server.tab();
    let at = |path: &str, share: f64| place_in(path, &json!([]), share);
    save(
        &mut tab,
        &paths[0],
        &[at(&paths[0], 0.1), at(&paths[1], 0.2)],
    );
    drop(tab);
    let place = server.stop();
    fs::rename(&paths[0], place.path("away")).expect("another name");
    let server = place.start(&SESSION);
    let mut tab = server.tab();
    // The page knows nothing of `a.json`, and shows nothing yet.
    let nothing = json!({ "view": { "active": null, "places": [] } });
    tab.ask("session.save", nothing);
    let hello = tab.ask("hello", json!({}));
    assert_eq!(view_of(&hello)["active"], paths[0]);
    save(&mut tab, &paths[1], &[at(&paths[1], 0.7)]);
    fs::rename(server.path("away"), &paths[0]).expect("its name");
    tab.ask("session.mend", mend(&[&paths[0]], "open"));
    let session = tab.event("session.updated")["session"].take();
    let places = [at(&paths[1], 0.7), at(&paths[0], 0.1)];
    assert_eq!(session["view"]["places"], json!(places));
    // A page that has missed it does not take the places away either.
    save(&mut tab, &paths[1], &[at(&paths[1], 0.8)]);
    drop(tab);
    let state = state(&server.stop());
    let places = state["view"]["places"].as_array().expect("a list");
    assert_eq!((places.len(), &places[1]["fraction"]), (2, &json!(0.1)));
}

/// The user hears why, once, and the file is open all the same.
#[cfg(target_os = "linux")]
#[test]
fn what_is_not_remembered_is_told() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let place = Place::new();
    fs::create_dir(place.path("d")).expect("a folder");
    let name = OsStr::from_bytes(b"d/a\xff.json");
    fs::write(place.path("d").join("a.json"), "[1]").expect("a file");
    fs::write(place.folders().start.join(name), "[1]").expect("a file");
    let server = place.start(&["--session", "a", "--from-dir", "d"]);
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(open(&hello).len(), 2);
    let said = server.running().failures();
    assert_eq!(said.len(), 1, "{said:?}");
    let reason = sessions::PATH_NOT_UTF8.as_str();
    assert!(said[0].message().contains(reason), "{said:?}");
    assert_eq!(tab.event("error")["message"], said[0].message());
    // It can be closed as any other.
    for file in hello["files"].as_array().expect("a list") {
        tab.ask("file.close", json!({ "file": file["id"] }));
    }
    drop(tab);
    assert_eq!(names_in(&state(&server.stop())), [""; 0]);
}

fn set(tab: &mut Tab, key: &str, value: impl Into<Value>) {
    tab.ask("prefs.set", json!({ "key": key, "value": value.into() }));
}

fn star_query(tab: &mut Tab, text: &str) {
    set(tab, "queryStar", json!({ "text": text, "starred": true }));
}

/// A history of `prefs.get` or of a state: the texts, with a `*` behind those with a star.
fn texts_in(history: &Value) -> Vec<String> {
    let entries = history.as_array().expect("a list").iter();
    let text = |entry: &Value| {
        let mark = if entry["starred"] == true { "*" } else { "" };
        format!("{}{mark}", entry["text"].as_str().expect("text"))
    };
    entries.map(text).collect()
}

fn queries(tab: &mut Tab) -> Vec<String> {
    texts_in(&tab.ask("prefs.get", json!({}))["queries"])
}

/// The filters and the queries in the state of the open session that has this name.
fn stored(server: &Server, id: &Value) -> [Vec<String>; 2] {
    let folder = server
        .place
        .folders()
        .sessions
        .join(id.as_str().expect("an id"));
    let state = state_in(&folder);
    ["history", "queries"].map(|key| texts_in(&state[key]))
}

#[test]
fn a_new_session_starts_with_starred_queries() {
    let place = Place::new();
    let path = place.write("a.json", "[1]");
    // The user has some.
    let server = place.start(&[]);
    let mut tab = server.tab();
    set(&mut tab, "historyUse", "f == 1");
    set(
        &mut tab,
        "historyStar",
        json!({ "text": "f == 1", "starred": true }),
    );
    for text in ["$.map(r => r.a)", "$.map(r => r.b)"] {
        set(&mut tab, "queryUse", text);
    }
    star_query(&mut tab, "$.map(r => r.a)");
    assert_eq!(queries(&mut tab), ["$.map(r => r.b)", "$.map(r => r.a)*"]);
    drop(tab);

    let server = server.stop().start(&["--session", "s"]);
    let mut tab = server.tab();
    assert_eq!(queries(&mut tab), ["$.map(r => r.a)*"]);
    let first = id_of(&mut tab, "s");
    let own = [
        vec!["f == 1*".to_owned()],
        vec!["$.map(r => r.a)*".to_owned()],
    ];
    assert_eq!(stored(&server, &first), own);

    // From here on it is the open session that gives them.
    tab.open(&path);
    for text in ["$.map(r => r.c)", "$.map(r => r.d)"] {
        set(&mut tab, "queryUse", text);
    }
    star_query(&mut tab, "$.map(r => r.c)");
    let starred = ["$.map(r => r.c)*", "$.map(r => r.a)*"];
    for (name, files) in [("t", "current"), ("u", "none")] {
        set(&mut tab, "queryUse", "$.map(r => r.e)");
        assert_eq!(queries(&mut tab).len(), if name == "t" { 4 } else { 3 });
        tab.ask("session.create", json!({ "name": name, "files": files }));
        assert_eq!(queries(&mut tab), starred, "{files}");
        let id = id_of(&mut tab, name);
        let [filters, queries] = stored(&server, &id);
        assert_eq!(filters, ["f == 1*"], "{files}");
        assert_eq!(queries, starred, "{files}");
    }
}

#[test]
fn the_history_of_queries_is_that_of_the_session() {
    let place = Place::new();
    let server = place.start(&[]);
    let mut tab = server.tab();
    set(&mut tab, "queryUse", "$.map(r => r.own)");
    let own = server.place.folders().config.join("bigjson.json");
    let before = fs::read(&own).expect("the settings");
    let open = |tab: &mut Tab, id: &Value| {
        tab.ask("session.open", json!({ "session": id }));
    };

    // Two sessions, each with a star of its own.
    for name in ["a", "b"] {
        open(&mut tab, &Value::Null);
        tab.ask("session.create", json!({ "name": name, "files": "none" }));
        assert_eq!(queries(&mut tab), [""; 0]);
        for text in ["both", name, "old"] {
            set(&mut tab, "queryUse", text);
        }
        star_query(&mut tab, name);
        // Neither of these is a query that it has.
        star_query(&mut tab, "$.map(r => r.own)");
        set(&mut tab, "queryUse", " ");
    }
    let long = "x".repeat(256 * 1024 + 1);
    let refused = json!({ "key": "queryUse", "value": long });
    assert_eq!(tab.refused("prefs.set", refused), "query");
    let [a, b] = ["a", "b"].map(|name| id_of(&mut tab, name));
    assert_eq!(queries(&mut tab), ["old", "b*", "both"]);
    set(&mut tab, "queryClear", json!({}));
    assert_eq!(queries(&mut tab), ["b*"]);
    open(&mut tab, &a);
    assert_eq!(queries(&mut tab), ["old", "a*", "both"]);
    open(&mut tab, &Value::Null);
    assert_eq!(queries(&mut tab), ["$.map(r => r.own)"]);
    assert_eq!(fs::read(&own).expect("the settings"), before);
    assert_eq!(stored(&server, &b)[1], ["b*"]);

    // They are there in the next run.
    drop(tab);
    let server = server.stop().start(&["--session", "a"]);
    assert_eq!(queries(&mut server.tab()), ["old", "a*", "both"]);
}

/// A place with the query that its container was exported with last.
fn exported(file: &str, container: &Value, query: &str) -> Value {
    let mut place = place_in(file, container, 0.0);
    place["query"] = query.into();
    place
}

#[test]
fn a_duplicate_has_the_queries() {
    let place = Place::new();
    let path = place.write("a.json", "[1]");
    let server = place.start(&["--session", "s", "a.json"]);
    let mut tab = server.tab();
    set(&mut tab, "queryUse", "$.map(r => r.a)");
    set(&mut tab, "queryUse", "$.map(r => r.b)");
    star_query(&mut tab, "$.map(r => r.a)");
    let last = exported(&path, &json!([]), "$.map(r => r.b)");
    save(&mut tab, &path, &[last]);
    let id = id_of(&mut tab, "s");
    let copy = tab.ask("session.duplicate", json!({ "session": id, "name": "t" }));
    tab.ask("session.open", json!({ "session": copy["id"] }));
    assert_eq!(queries(&mut tab), ["$.map(r => r.b)", "$.map(r => r.a)*"]);
    let hello = tab.ask("hello", json!({}));
    assert_eq!(hello["session"]["name"], "t");
    assert_eq!(view_of(&hello)["places"][0]["query"], "$.map(r => r.b)");
}

#[test]
fn a_place_keeps_its_last_query() {
    let place = Place::new();
    let path = place.write("a.json", "{\"a\":[1],\"b\":[2]}");
    let server = place.start(&["--session", "s", "a.json"]);
    let mut tab = server.tab();
    let places = |query: &str| {
        let with = exported(&path, &json!(["a"]), query);
        [with, place_in(&path, &json!(["b"]), 0.5)]
    };
    save(&mut tab, &path, &places("$.map(r => r)"));
    save(&mut tab, &path, &places("$.filter(. > 0)"));
    drop(tab);
    let server = server.stop().start(&["--session", "s"]);
    let hello = server.greeted_tab().1;
    let found = view_of(&hello)["places"].as_array().expect("a list");
    let query = |name: &str| {
        let of_list = found
            .iter()
            .find(|place| place["container"] == json!([name]));
        of_list.expect("the place").get("query")
    };
    assert_eq!(query("a"), Some(&json!("$.filter(. > 0)")));
    assert_eq!(query("b"), None);
}

// --------------------------------------------------- the files in view, and the search

/// A view as the page of the simple view sends it: the filter of the files in view stands in
/// the place of the shown one too, for an older bigjson.
fn view_with(chosen: &[&str], search: &str, filter: &str) -> Value {
    let mut shown = place_in(chosen[0], &json!([]), 0.5);
    shown["filter"] = filter.into();
    json!({
        "active": chosen[0], "places": [shown], "chosen": chosen,
        "wanted": { "search": search, "filter": filter },
    })
}

fn save_view(tab: &mut Tab, view: &Value) {
    tab.ask("session.save", json!({ "view": view }));
}

/// The files in view and what narrows them, as a page is told.
fn choice(hello: &Value) -> (Value, Value) {
    let view = view_of(hello);
    (view["chosen"].clone(), view["wanted"].clone())
}

fn three_files() -> (Place, [String; 3]) {
    let place = Place::new();
    let paths = ["a.json", "b.json", "c.json"].map(|name| place.write(name, "{\"list\":[[1]]}"));
    (place, paths)
}

const THREE: [&str; 5] = ["--session", "a", "a.json", "b.json", "c.json"];

#[test]
fn a_session_saves_the_choice() {
    let (place, [a, b, c]) = three_files();
    let server = place.start(&THREE);
    let mut tab = server.tab();
    let mut view = view_with(&[&a, &c], " Zoë ", "a == 1");
    let mut inside = place_in(&b, &json!(["1"]), 0.25);
    inside["search"] = "x y".into();
    inside["searchIn"] = json!({ "key": "a" });
    view["wanted"]["searchIn"] = json!({ "path": "items[*].title" });
    view["places"].as_array_mut().expect("a list").push(inside);
    save_view(&mut tab, &view);
    // Another tab gets it at once.
    assert_eq!(view_of(&tab.ask("hello", json!({}))), &view);
    drop(tab);
    let place = server.stop();
    assert_eq!(state(&place)["view"], view);
    // And the next run.
    let server = place.start(&SESSION);
    assert_eq!(view_of(&server.greeted_tab().1), &view);
    // A new session with the open files, too.
    let mut tab = server.tab();
    let new = json!({ "name": "b", "files": "current" });
    let session = tab.ask("session.create", new)["session"].take();
    assert_eq!(session["view"], view);
}

#[test]
fn the_choice_follows_its_files() {
    let (place, [a, b, c]) = three_files();
    let server = place.start(&THREE);
    let mut tab = server.tab();
    save_view(&mut tab, &view_with(&[&b, &a, &c], "s", "a == 1"));
    let wanted = json!({ "search": "s", "filter": "a == 1" });
    drop(tab);

    // One is found at another path.
    let place = server.stop();
    fs::rename(&b, place.path("moved.json")).expect("another name");
    let server = place.start(&SESSION);
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(choice(&hello), (json!([b, a, c]), wanted.clone()));
    let moved = shown_path(&server.path("moved.json"));
    let to = json!({ "files": [b], "how": "move", "path": "moved.json" });
    tab.ask("session.mend", to);
    let session = tab.event("session.updated")["session"].take();
    assert_eq!(session["view"]["active"], moved);
    assert_eq!(session["view"]["chosen"], json!([moved, a, c]));

    // One is read again, after it was replaced.
    let hello = tab.ask("hello", json!({}));
    let id = |hello: &Value, name: &str| {
        let files = hello["files"].as_array().expect("a list");
        let file = files.iter().find(|file| file["name"] == name);
        file.expect("it is open")["id"].clone()
    };
    fs::write(&a, "[7,8,9]").expect("it is written");
    tab.ask("file.reload", json!({ "file": id(&hello, "a.json") }));
    let hello = tab.ask("hello", json!({}));
    assert_eq!(choice(&hello), (json!([moved, a, c]), wanted.clone()));

    // One goes on in the file that `Save as` has written.
    let file = id(&hello, "a.json");
    tab.view(&json!({ "id": file }));
    let set = json!({ "kind": "set", "container": [], "id": "1", "path": [], "text": "3" });
    tab.ask("change.add", json!({ "file": file, "change": set }));
    let new = shown_path(&server.path("new.json"));
    tab.ask(
        "save.as",
        json!({ "file": file, "path": new, "overwrite": false }),
    );
    let hello = tab.ask("hello", json!({}));
    assert_eq!(choice(&hello), (json!([moved, new, c]), wanted.clone()));

    // One is closed.
    tab.ask("file.close", json!({ "file": id(&hello, "c.json") }));
    let hello = tab.ask("hello", json!({}));
    assert_eq!(choice(&hello), (json!([moved, new]), wanted.clone()));
    drop(tab);
    let place = server.stop();
    let state = state(&place);
    assert_eq!(names_in(&state), ["new.json", "moved.json"]);
    assert_eq!(state["view"]["chosen"], json!([moved, new]));
    // It is still of one time, so the next run has all of it.
    let server = place.start(&SESSION);
    let expected = (json!([moved, new]), wanted);
    assert_eq!(choice(&server.greeted_tab().1), expected);
}

/// A missing file is found where another one of the session is open, and both were in view.
#[test]
fn two_files_in_view_become_one() {
    // Also when only the missing one was in view.
    for is_in_view in [true, false] {
        let (place, [a, b, c]) = three_files();
        let server = place.start(&THREE);
        let all: &[&str] = if is_in_view { &[&b, &a, &c] } else { &[&b, &a] };
        save_view(&mut server.tab(), &view_with(all, "", "a == 1"));
        let place = server.stop();
        fs::remove_file(&a).expect("it was there");
        let server = place.start(&SESSION);
        let mut tab = server.tab();
        let to = json!({ "files": [a], "how": "move", "path": c });
        tab.ask("session.mend", to);
        let session = tab.event("session.updated")["session"].take();
        assert_eq!(session["missing"], json!([]));
        assert_eq!(session["view"]["chosen"], json!([b, c]), "{is_in_view}");
    }
}

/// `bigjson new.json` with a session that has three files in view.
#[test]
fn a_file_that_is_opened_is_alone() {
    let (place, [a, b, c]) = three_files();
    let new = place.write("new.json", "[1]");
    let server = place.start(&THREE);
    save_view(&mut server.tab(), &view_with(&[&a, &b, &c], "s", "a == 1"));
    let place = server.stop();
    // Without a file they are all there again.
    let server = place.start(&SESSION);
    assert_eq!(choice(&server.greeted_tab().1).0, json!([a, b, c]));
    let server = server.stop().start(&["--session", "a", "new.json"]);
    let hello = server.greeted_tab().1;
    assert_eq!(view_of(&hello)["active"], new);
    // What narrows the files in view stays, as with another click on the list of files.
    let wanted = json!({ "search": "s", "filter": "a == 1" });
    assert_eq!(choice(&hello), (json!([new]), wanted));
    assert_eq!(open(&hello).len(), 4);
    // It ended before a page has said what it shows. The next run has the same.
    let server = server.stop().start(&SESSION);
    assert_eq!(view_of(&server.greeted_tab().1), view_of(&hello));
}

/// The missing file on the screen is found where another one in view is open, which had a filter
/// of its own.
#[test]
fn the_filter_in_view_goes_with_the_file_on_the_screen() {
    let (place, [a, b, c]) = three_files();
    let server = place.start(&THREE);
    let mut view = view_with(&[&b, &a, &c], "s", "a == 1");
    let mut other = place_in(&c, &json!([]), 0.75);
    other["filter"] = "z == 1".into();
    view["places"].as_array_mut().expect("a list").push(other);
    save_view(&mut server.tab(), &view);
    let place = server.stop();
    fs::remove_file(&b).expect("it was there");
    let server = place.start(&SESSION);
    let mut tab = server.tab();
    let to = json!({ "files": [b], "how": "move", "path": c });
    tab.ask("session.mend", to);
    let session = tab.event("session.updated")["session"].take();
    drop(tab);
    let server = server.stop().start(&SESSION);
    let hello = server.greeted_tab().1;
    assert_eq!(view_of(&hello)["active"], c);
    assert_eq!(view_of(&hello)["places"][0]["filter"], "a == 1");
    let mut chosen: Vec<_> = each_of(&view_of(&hello)["chosen"]);
    chosen.sort();
    assert_eq!(chosen, [a, c]);
    assert_eq!(view_of(&hello)["wanted"], view["wanted"]);
    assert_eq!(view_of(&hello), &session["view"]);
}

fn each_of(texts: &Value) -> Vec<String> {
    let texts = texts.as_array().into_iter().flatten();
    let texts = texts.map(|text| text.as_str().expect("a text").to_owned());
    texts.collect()
}

/// Twenty lists with stages take all the room of a file, and none of them goes for the place
/// of the file as a whole.
#[test]
fn lists_with_stages_leave_the_choice() {
    const LISTS: usize = 20;
    let place = Place::new();
    let lists = vec!["[1]"; LISTS].join(",");
    let path = place.write("a.json", format!("[{lists}]"));
    let server = place.start(&["--session", "a", "a.json"]);
    // Before its index has come there, a list that nobody has seen is not found.
    let hello = indexed(&server);
    let mut tab = server.tab();
    let file = &hello["files"][0]["id"];
    let mut view = view_with(&[&path], "s", "a == 1");
    let mut places = Vec::new();
    for at in 0..LISTS {
        let list = json!([(1 + 4 * at).to_string()]);
        let add = json!({ "kind": "add", "text": "b == 1" });
        tab.ask(
            "stages.change",
            json!({ "file": file, "container": list, "change": add }),
        );
        places.push(place_in(&path, &list, 0.5));
    }
    places.push(view["places"][0].take());
    view["places"] = json!(places);
    save_view(&mut tab, &view);
    drop(tab);
    let server = server.stop().start(&SESSION);
    let hello = server.greeted_tab().1;
    assert_eq!(
        choice(&hello),
        (view["chosen"].clone(), view["wanted"].clone())
    );
    let kept = view_of(&hello)["places"].as_array().expect("a list");
    assert_eq!(kept.len(), LISTS + 1);
    let has_stages = |place: &&Value| place["stages"][0]["text"] == "b == 1";
    assert_eq!(kept.iter().filter(has_stages).count(), LISTS);
    assert_eq!(kept[LISTS]["filter"], "a == 1");
}

/// The file on the screen is closed, and bigjson ends before a page shows another one.
#[test]
fn the_choice_outlives_the_file_on_the_screen() {
    let (place, [a, b, c]) = three_files();
    let server = place.start(&THREE);
    let (mut tab, hello) = server.greeted_tab();
    save_view(&mut tab, &view_with(&[&a, &b, &c], "s", "a == 1"));
    tab.ask("file.close", json!({ "file": hello["files"][0]["id"] }));
    drop(tab);
    let server = server.stop().start(&SESSION);
    let hello = server.greeted_tab().1;
    let wanted = json!({ "search": "s", "filter": "a == 1" });
    assert_eq!(choice(&hello), (json!([b, c]), wanted));
    assert_eq!(view_of(&hello)["active"], b);
}

/// The page of the simple view knows no stages, and takes none away.
#[test]
fn trees_are_kept_without_being_named() {
    let (place, [a, b, _]) = three_files();
    let server = place.start(&THREE);
    // Before its index has come there, a list that nobody has seen is not found.
    let hello = indexed(&server);
    let mut tab = server.tab();
    let lists = [
        (0, &a, json!([])),
        (0, &a, json!(["1"])),
        (1, &b, json!([])),
    ];
    let mut places = Vec::new();
    for (at, path, list) in &lists {
        let file = &hello["files"][*at]["id"];
        let add = json!({ "kind": "add", "text": format!("a == {at}") });
        tab.ask(
            "stages.change",
            json!({ "file": file, "container": list, "change": add }),
        );
        places.push(place_in(path, list, 0.5));
    }
    // The page of today names the stage on the screen.
    let mut shown = places.clone();
    for place in &mut shown {
        place["stage"] = 1.into();
    }
    save(&mut tab, &a, &shown);
    let hello = tab.ask("hello", json!({}));
    let before = view_of(&hello)["places"].clone();
    for (at, (index, ..)) in lists.iter().enumerate() {
        assert_eq!(before[at]["stages"][0]["text"], format!("a == {index}"));
        assert_eq!(before[at]["stage"], 1);
    }

    let mut view = view_with(&[&a, &b], "s", "a == 1");
    places[0]["filter"] = "a == 1".into();
    view["places"] = json!(places);
    save_view(&mut tab, &view);
    let mut expected = places;
    for (at, place) in expected.iter_mut().enumerate() {
        place["stages"] = before[at]["stages"].clone();
    }
    let hello = tab.ask("hello", json!({}));
    assert_eq!(view_of(&hello)["places"], json!(expected));
    drop(tab);
    let place = server.stop();
    assert_eq!(state(&place)["view"]["places"], json!(expected));
    // Also in the next run, in which no page has asked for them.
    let server = place.start(&SESSION);
    let mut tab = server.tab();
    save_view(&mut tab, &view);
    let hello = tab.ask("hello", json!({}));
    assert_eq!(view_of(&hello)["places"], json!(expected));
}

/// The terminal writes the size that the page writes.
#[cfg(unix)]
#[test]
fn a_session_has_one_size() {
    let place = Arc::new(Place::new());
    let sessions = place.folders().sessions;
    for (name, bytes) in [("small", 12_345), ("large", 3_400_000)] {
        let id = format!("{name}-12345678");
        forge(&sessions, &id, &state_of(name, &["/x/a.json"]));
        let copies = sessions.join(&id).join("copies");
        fs::create_dir_all(&copies).expect("a folder");
        fs::write(copies.join("0123456789abcdef"), vec![b'x'; bytes]).expect("a copy");
    }
    let (code, out, _) = Program::start(Arc::clone(&place), &["--sessions"]).end();
    assert_eq!(code, Some(0));
    let program = Program::start(place, &[]);
    let list = program.greeted_tab().0.ask("session.list", json!({}));
    let list = list["sessions"].as_array().expect("a list");
    assert_eq!(list.len(), 2);
    for session in list {
        let name = session["name"].as_str().expect("a name");
        let size = bigjson_text::format::bytes(session["bytes"].as_u64().expect("a size"));
        let line = out.lines().find(|line| line.starts_with(name));
        let line = line.expect("its line");
        assert!(line.contains(&format!("  {size}  ")), "{line}: {size}");
    }
}
