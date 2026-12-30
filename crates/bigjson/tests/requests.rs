//! The requests about files, folders and preferences (design spec, section 12).

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bigjson::protocol::{ClientRequest, RequestMessage};
use bigjson::server::testing::{Gate, Hooks, Load, load, opening, waiting_for_profiles};
use bigjson_core::cancel::Cancel;
use bigjson_core::limits::{
    COPY_MAX_BYTES, DUPLICATE_MAX_BYTES, IDENTITY_PART_BYTES, KEPT_IDS_MAX, MESSAGE_MAX_BYTES,
    RAW_EDIT_MAX_BYTES, SAMPLE_AFTER_INDEX_UNDER_BYTES, TALLY_FILES_MAX, WHOLE_TEXT_MAX_BYTES,
    WINDOW_MAX_RECORDS,
};
use bigjson_core::path::{FieldPath, FieldStep};
use bigjson_core::profile::{Field, Profile, SeenType};
use bigjson_core::save::{SaveStep, SaveWatch};
use bigjson_text::{files, terminal};
use serde_json::{Value, json};
use support::examples;
use support::server::{OpenAtEnd, Place, Server, numbered_lines, wait_until};
use support::tab::{Tab, each, window};

/// Long enough for a message that should not come.
const QUIET: Duration = Duration::from_millis(300);

/// Bytes that may wait for a tab before its next request is worked on.
const ROOM_BYTES: usize = 8 * 1024 * 1024;

fn profile(sampled: u64, provisional: bool) -> Profile {
    Profile {
        sampled,
        provisional,
        ..Profile::default()
    }
}

/// Hooks with a profile that needs no package 1c.
fn with_profile() -> Hooks {
    Hooks {
        profile: Some(Arc::new(|_, _| Ok(profile(1, false)))),
        ..Hooks::default()
    }
}

#[test]
fn hello_says_what_the_page_needs() {
    let place = Place::new();
    place.write("a.jsonl", "1\n2\n");
    let server = place.start(&["a.jsonl"]);
    let (_tab, hello) = server.greeted_tab();
    assert_eq!(hello["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        (&hello["readOnly"], &hello["roots"]),
        (&json!(false), &json!([]))
    );
    assert_eq!(
        hello["limits"],
        json!({
            "windowRecords": WINDOW_MAX_RECORDS,
            "openWhole": WHOLE_TEXT_MAX_BYTES,
            "copy": COPY_MAX_BYTES,
            "rawEdit": RAW_EDIT_MAX_BYTES,
            "duplicate": DUPLICATE_MAX_BYTES,
            "keepIds": KEPT_IDS_MAX,
            "hash": IDENTITY_PART_BYTES,
            "message": MESSAGE_MAX_BYTES,
        })
    );
    assert_eq!(
        each(&json!({ "records": hello["files"] }), "name"),
        ["a.jsonl"]
    );
    assert_eq!(hello.get("openDialog"), None);

    let run = hello["run"].as_str().expect("a name");
    assert!(!run.is_empty() && !server.token().contains(run));
    let (_tab, other) = Server::new().greeted_tab();
    assert_ne!(other["run"], run);
}

#[test]
fn opening_puts_the_file_on_every_list() {
    let server = Server::new();
    let path = server.write("a.jsonl", numbered_lines(3));
    let (mut one, mut two) = (server.tab(), server.tab());
    let id = one.send("file.open", json!({ "path": path }));
    one.next_that("files.updated", |message| message["ev"] == "files.updated");
    // The answer came before the event, so it is in line already.
    assert!(one.names().contains(&format!("answer {id}")));
    let file = one.answer(id)["file"].take();
    assert_eq!(
        (&file["path"], &file["name"]),
        (&json!(path), &json!("a.jsonl"))
    );
    assert_eq!(
        (&file["kind"], &file["pending"]),
        (&json!("jsonl"), &json!(0))
    );
    let files = two.event("files.updated")["files"].take();
    assert_eq!(files[0]["id"], file["id"]);
    let recent = two.ask("fs.recent", json!({}));
    assert_eq!(recent["files"][0]["path"], path);
}

#[test]
fn an_open_file_is_not_opened_twice() {
    let server = Server::new();
    let path = server.write("a.jsonl", "[1]\n");
    let mut tab = server.tab();
    let file = tab.open(&path);
    tab.event("files.updated");
    let mut paths = vec![path.clone(), "a.jsonl".to_owned()];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&path, server.path("link.json")).expect("a link");
        paths.push("link.json".to_owned());
    }
    #[cfg(not(unix))]
    paths.push("./a.jsonl".to_owned());
    for path in paths {
        let again = tab.ask("file.open", json!({ "path": path, "as": "json" }));
        assert_eq!(
            (&again["file"]["id"], &again["file"]["kind"]),
            (&file["id"], &json!("jsonl"))
        );
    }
    tab.listen(QUIET);
    assert!(!tab.names().contains(&"\"files.updated\"".to_owned()));
}

#[test]
fn each_failure_has_its_code() {
    let server = Server::new();
    let missing = json!({ "path": "none.json" });
    server.write("folder/a.json", "1");
    server.write("utf16.json", b"\xff\xfe1\0");
    let mut tab = server.tab();
    assert_eq!(tab.refused("file.open", missing), "not_found");
    let folder = json!({ "path": "folder" });
    assert_eq!(tab.refused("file.open", folder), "is_folder");
    let utf16 = json!({ "path": "utf16.json" });
    assert_eq!(tab.refused("file.open", utf16), "encoding");
    for (op, fields) in [
        ("file.close", json!({ "file": 9 })),
        ("file.reload", json!({ "file": 9 })),
        (
            "view.open",
            json!({ "file": 9, "container": [], "spec": null }),
        ),
        ("view.close", json!({ "view": 9 })),
        ("profile.get", json!({ "file": 9, "container": [] })),
        (
            "record.get",
            json!({ "file": 9, "container": [], "record": "0" }),
        ),
    ] {
        assert_eq!(tab.refused(op, fields), "not_open", "{op}");
    }
}

#[test]
fn a_copy_shows_the_name_it_was_dropped_with() {
    let server = Server::new();
    let answer = server.upload("%C3%A4%20b.json", b"[1]");
    let answer: Value = serde_json::from_slice(&answer.body).expect("JSON");
    let mut tab = server.tab();
    let file = tab.open(answer["path"].as_str().expect("a path"));
    assert_eq!(file["name"], "ä b.json");
    assert_eq!(tab.event("files.updated")["files"][0]["name"], "ä b.json");
    let recent = tab.ask("fs.recent", json!({}));
    assert_eq!(recent["files"][0]["name"], "ä b.json");
}

#[test]
fn a_first_profile_is_announced_to_the_other_tabs() {
    let gate = Gate::new();
    let held = gate.clone();
    let server = Place::new().start_with(
        &[],
        Hooks {
            profile: Some(Arc::new(move |_, cancel| {
                held.wait(cancel);
                Ok(profile(7, false))
            })),
            ..Hooks::default()
        },
    );
    let path = server.write("a.jsonl", numbered_lines(10));
    let (mut one, mut two) = (server.tab(), server.tab());
    let file = one.open(&path);
    let fields = json!({ "file": file["id"], "container": [] });
    let id = one.send("profile.get", fields.clone());
    let until = Instant::now() + support::PATIENCE;
    while waiting_for_profiles(server.running()) == 0 {
        assert!(Instant::now() < until, "the request does not wait");
        std::thread::sleep(Duration::from_millis(5));
    }
    gate.open();
    assert_eq!(one.answer(id)["sampled"], 7);
    let ready = two.event("profile.ready");
    assert_eq!(
        (&ready["file"], &ready["container"]),
        (&file["id"], &json!([]))
    );
    one.listen(QUIET);
    assert!(!one.names().contains(&"\"profile.ready\"".to_owned()));
    assert_eq!(two.ask("profile.get", fields)["sampled"], 7);
}

#[test]
fn a_better_profile_is_announced() {
    let gate = Gate::new();
    let held = gate.clone();
    let calls = AtomicUsize::new(0);
    let server = Place::new().start_with(
        &[],
        Hooks {
            profile: Some(Arc::new(move |_, cancel| {
                if calls.fetch_add(1, Ordering::Relaxed) == 0 {
                    return Ok(profile(1, true));
                }
                held.wait(cancel);
                Ok(profile(10, false))
            })),
            ..Hooks::default()
        },
    );
    let path = server.write("a.jsonl", numbered_lines(10));
    let (mut one, mut two) = (server.tab(), server.tab());
    let file = one.open(&path);
    let fields = json!({ "file": file["id"], "container": [] });
    one.event("profile.ready");
    two.event("profile.ready");
    assert_eq!(one.ask("profile.get", fields.clone())["sampled"], 1);
    gate.open();
    for tab in [&mut one, &mut two] {
        tab.event("profile.ready");
        assert_eq!(tab.ask("profile.get", fields.clone())["sampled"], 10);
    }
}

#[test]
fn a_profile_that_panics_ends_only_its_request() {
    let server = Place::new().start_with(
        &[],
        Hooks {
            profile: Some(Arc::new(|_, _| panic!("this is a part of the test"))),
            ..Hooks::default()
        },
    );
    let path = server.write("a.jsonl", numbered_lines(10));
    let mut tab = server.tab();
    let file = tab.open(&path);
    let fields = json!({ "file": file["id"], "container": [] });
    assert_eq!(tab.refused("profile.get", fields), "internal");
    let view = tab.view(&file);
    let answer = tab.window(&view, json!({ "number": 1 }), 1, 1);
    assert_eq!(each(&answer, "number"), [1]);
    tab.listen(QUIET);
    let names = tab.names();
    assert!(!names.contains(&"\"error\"".to_owned()), "{names:?}");
    assert!(
        !names.contains(&"\"profile.ready\"".to_owned()),
        "{names:?}"
    );
}

#[test]
fn closing_ends_the_views() {
    let server = Server::new();
    let path = server.write("a.jsonl", numbered_lines(10));
    let (mut one, mut two) = (server.tab(), server.tab());
    let file = one.open(&path);
    let view = two.view(&file);
    let answer = one.ask("file.close", json!({ "file": file["id"] }));
    assert_eq!(answer.as_object().expect("an object").len(), 1);
    let fields = window(&view, json!({ "fraction": 0 }), 1, 1);
    assert_eq!(two.refused("view.window", fields), "not_open");
    two.next_that("an empty list of files", |message| {
        message["ev"] == "files.updated" && message["files"] == json!([])
    });
}

#[test]
fn reload_changes_the_kind() {
    let server = Server::new();
    let path = server.write("a.json", "[1,2]\n");
    let (mut one, mut two) = (server.tab(), server.tab());
    let file = one.open(&path);
    assert_eq!(file["kind"], "json");
    let view = one.view(&file);
    two.event("files.updated");
    let again = one.ask("file.reload", json!({ "file": file["id"], "as": "jsonl" }));
    let again = &again["file"];
    assert_eq!(
        (&again["id"], &again["kind"]),
        (&file["id"], &json!("jsonl"))
    );
    let fields = window(&view, json!({ "fraction": 0 }), 1, 1);
    assert_eq!(one.refused("view.window", fields), "not_open");
    for tab in [&mut one, &mut two] {
        tab.next_that("the new kind", |message| {
            message["ev"] == "files.updated" && message["files"][0]["kind"] == "jsonl"
        });
    }
    let view = one.view(again);
    let answer = one.window(&view, json!({ "fraction": 0 }), 1, 9);
    assert_eq!(each(&answer, "text"), ["[1,2]"]);
    // Without `as` the kind stays.
    let again = one.ask("file.reload", json!({ "file": file["id"] }));
    assert_eq!(again["file"]["kind"], "jsonl");
}

/// A page that shows a list of a document has only an id for it, which leads elsewhere after a
/// reload. It hears that, and asks by the name.
#[test]
fn a_reload_tells_that_the_lists_moved() {
    const BEFORE: &str = r#"{"a":1,"orders":[1,2],"users":[3]}"#;
    const GROWN: &str = r#"{"users":[3],"n":{"orders":[0]},"orders":[1,2,4],"b":{}}"#;
    const TWICE: &str = r#"{"orders":[1],"users":"no list","orders":[5,6]}"#;
    let at = |text: &str, name: &str| {
        let key = text.rfind(&format!("\"{name}\"")).expect("it is there");
        json!([key.to_string()])
    };
    let server = Server::new();
    let path = server.write("a.json", BEFORE);
    let (mut tab, mut other) = (server.tab(), server.tab());
    let file = tab.open(&path);
    assert!(file.get("moved").is_none(), "{file}");
    let named = |tab: &mut Tab, name: &str| {
        let fields = json!({ "file": file["id"], "name": name });
        let request = tab.send("container.named", fields);
        let answer = tab.answer(request);
        answer.get("container").unwrap_or(&answer["code"]).clone()
    };
    let again = |tab: &mut Tab| {
        let answer = tab.ask("file.reload", json!({ "file": file["id"] }));
        answer["file"].get("moved").cloned()
    };
    assert_eq!(named(&mut tab, "orders"), at(BEFORE, "orders"));
    // Nothing is elsewhere in the same file.
    assert_eq!(again(&mut tab), None);

    server.write("a.json", GROWN);
    assert_eq!(again(&mut tab), Some(json!(1)));
    other.next_that("the other tab hears it", |message| {
        message["ev"] == "files.updated" && message["files"][0]["moved"] == 1
    });
    assert_eq!(named(&mut tab, "orders"), at(GROWN, "orders"));
    // An object can be looked into, too; a number cannot, and `a` is not there any more.
    assert_eq!(named(&mut tab, "b"), at(GROWN, "b"));
    assert_eq!(named(&mut tab, "a"), "container_gone");

    server.write("a.json", TWICE);
    assert_eq!(again(&mut tab), Some(json!(2)));
    let list = named(&mut tab, "orders");
    let twice = json!({ "file": file["id"], "container": list, "spec": null });
    let view = tab.ask("view.open", twice);
    let answer = tab.window(&view["view"], json!({ "fraction": 0 }), 1, 9);
    assert_eq!(each(&answer, "text"), ["5", "6"]);
    assert_eq!(named(&mut tab, "users"), "container_gone");

    // No names lead into a list, or into lines.
    server.write("a.json", "[{\"orders\":[1]}]");
    assert_eq!(again(&mut tab), Some(json!(3)));
    assert_eq!(named(&mut tab, "orders"), "container_gone");
    let lines = tab.open(&server.write("b.jsonl", "{\"orders\":[1]}\n"));
    let fields = json!({ "file": lines["id"], "name": "orders" });
    assert_eq!(tab.refused("container.named", fields), "container_gone");
    // More lines move nothing.
    server.write("b.jsonl", "{\"orders\":[1]}\n{}\n");
    let answer = tab.ask("file.reload", json!({ "file": lines["id"] }));
    assert!(answer["file"].get("moved").is_none(), "{answer}");
}

#[test]
fn a_failed_reload_keeps_the_file() {
    let server = Server::new();
    let path = server.write("a.jsonl", numbered_lines(3));
    let mut tab = server.tab();
    let file = tab.open(&path);
    let view = tab.view(&file);
    // Windows deletes a file that is open only when its last handle is closed,
    // but its name is gone at once.
    std::fs::remove_file(server.path("a.jsonl")).expect("the file is deleted");
    let fields = json!({ "file": file["id"] });
    assert_eq!(tab.refused("file.reload", fields), "not_found");
    let answer = tab.window(&view, json!({ "fraction": 0 }), 1, 3);
    assert_eq!(each(&answer, "at"), [0, 8, 16]);
}

#[test]
fn closing_ends_a_file_that_is_being_opened() {
    let gate = Gate::new();
    let hooks = Hooks {
        open_gate: Some(gate.clone()),
        ..with_profile()
    };
    let place = Place::new();
    place.write("a.jsonl", numbered_lines(3));
    place.write("b.jsonl", numbered_lines(3));
    let server = place.start_with(&[], hooks);
    let _opened = OpenAtEnd(gate.clone());
    let at_work = |jobs: usize| {
        wait_until("the files that are being opened", || {
            opening(server.running()) == jobs
        });
    };
    let mut other = server.tab();
    other.send("file.open", json!({ "path": "b.jsonl" }));
    at_work(1);
    drop(other);
    at_work(0);

    gate.open();
    let mut tab = server.tab();
    let file = tab.open("a.jsonl");
    // The file that nobody waited for is not there.
    let (_, hello) = server.greeted_tab();
    assert_eq!(hello["files"].as_array().map(Vec::len), Some(1));
    tab.ask("file.reload", json!({ "file": file["id"] }));

    gate.close();
    let id = tab.send("file.reload", json!({ "file": file["id"] }));
    at_work(1);
    let mut other = server.tab();
    other.ask("file.close", json!({ "file": file["id"] }));
    assert_eq!(tab.answer(id)["code"], "not_open");
    at_work(0);
}

#[test]
fn progress_ends_with_done() {
    let server = Server::new();
    let lines = numbered_lines(1_000);
    let path = server.write("a.jsonl", &lines);
    let mut tab = server.tab();
    let id = tab.send("file.open", json!({ "path": path }));
    let done = tab.event("index.progress");
    assert!(tab.names().contains(&format!("answer {id}")));
    assert_eq!(
        (&done["done"], &done["records"], &done["bytes"]),
        (&json!(true), &json!(1_000), &json!(lines.len()))
    );
    // Whoever comes later finds the number in the list.
    let (_tab, hello) = server.greeted_tab();
    assert_eq!(hello["files"][0]["records"], 1_000);
}

#[test]
fn an_index_that_fails_is_reported() {
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        index_failure: Some(std::io::ErrorKind::TimedOut),
        ..with_profile()
    };
    let server = Place::new().start_with(&[], hooks);
    let path = server.write("a.jsonl", numbered_lines(10));
    let (mut one, mut two) = (server.tab(), server.tab());
    let file = one.open(&path);
    let view = one.view(&file);
    let last = window(&view, json!({ "number": 10 }), 1, 1);
    let id = one.send("view.window", last);
    assert_eq!(one.answer(id)["end"], "pending");
    gate.open();
    assert_eq!(one.answer(id)["code"], "read_failed");
    for tab in [&mut one, &mut two] {
        let error = tab.event("error");
        assert_eq!(
            (&error["code"], &error["file"]),
            (&json!("read_failed"), &file["id"])
        );
        assert_eq!((error.get("re"), error.get("view")), (None, None));
        let message = error["message"].as_str().expect("a message");
        assert!(
            message.starts_with(files::cannot_be_read("").as_str()),
            "{message}"
        );
    }
    // Lines are found without the index.
    let answer = one.window(&view, json!({ "fraction": 0 }), 1, 1);
    assert_eq!(each(&answer, "text"), ["{\"n\":1}"]);
}

/// A server on which every index fails, a tab that was told so, the file, and
/// what the tab was told.
fn with_failed_index() -> (Server, Tab, Value, Value) {
    let hooks = Hooks {
        index_failure: Some(std::io::ErrorKind::TimedOut),
        ..with_profile()
    };
    let server = Place::new().start_with(&[], hooks);
    let path = server.write("a.jsonl", numbered_lines(10));
    let mut tab = server.tab();
    let file = tab.open(&path);
    let error = tab.event("error");
    (server, tab, file, error)
}

#[test]
fn a_later_tab_learns_of_a_failed_index() {
    let (server, _first, file, error) = with_failed_index();
    assert_eq!(
        (&error["code"], &error["file"]),
        (&json!("read_failed"), &file["id"])
    );
    let mut later = server.silent_tab();
    let id = later.send("hello", json!({}));
    assert_eq!(later.event("error"), error);
    // Not that it comes once: whoever needs the index starts it again, as the
    // profile does, and then it can fail again.
    assert_eq!(later.names()[0], format!("answer {id}"));
}

#[test]
fn a_closed_file_takes_its_failure_with_it() {
    let (server, mut first, file, _error) = with_failed_index();
    first.ask("file.close", json!({ "file": file["id"] }));
    let mut later = server.tab();
    later.ask("prefs.get", json!({}));
    assert!(later.waiting.is_empty(), "{:?}", later.names());
}

#[test]
fn a_zoomed_container_tells_its_size() {
    // An index that is done before the view is there is told with the view.
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        ..with_profile()
    };
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate.clone());
    let path = server.write("a.jsonl", "[0]\n{\"items\": [1, 2, 3]}\n");
    let mut tab = server.tab();
    let file = tab.open(&path);
    let items = json!(["4", "items"]);
    let view = tab.view_in(&file, items.clone());
    assert_eq!(view["end"], Value::Null);
    gate.open();
    let done = tab.next_that("the end of the index", |message| {
        message["ev"] == "index.progress"
            && message["container"] == items
            && message["done"] == true
    });
    assert_eq!(
        (&done["size"], &done["bytes"]),
        (&json!("[1, 2, 3]".len()), &json!("[1, 2, 3]".len()))
    );
}

#[test]
fn preferences_and_browsing_are_passed_on() {
    let server = Server::new();
    let path = server.write("a.jsonl", "1\n");
    let mut tab = server.tab();
    let prefs = tab.ask("prefs.get", json!({}));
    assert_eq!(
        (&prefs["theme"], &prefs["wrap"]),
        (&Value::Null, &json!(false))
    );
    // The newest value wins, although each request has its own task.
    for round in 0..20 {
        let wrap = json!({ "key": "wrap", "value": round % 2 == 0 });
        tab.send("prefs.set", wrap);
    }
    tab.ask("prefs.set", json!({ "key": "theme", "value": "dark" }));
    let prefs = tab.ask("prefs.get", json!({}));
    assert_eq!(
        (&prefs["theme"], &prefs["wrap"]),
        (&json!("dark"), &json!(false))
    );
    if support::page::built().is_some() {
        let page = server.get("/", &[&server.own_cookie()]).text();
        assert!(page.contains("<html lang=\"en\" data-theme=\"dark\">"));
    }

    let list = tab.ask("fs.list", json!({ "path": "", "all": false }));
    assert_eq!(list["entries"][0]["name"], "a.jsonl");
    let prefix = &path[..path.len() - "jsonl".len()];
    let complete = tab.ask("fs.complete", json!({ "prefix": prefix }));
    assert_eq!(complete["paths"], json!([path]));
    assert_eq!(tab.ask("fs.recent", json!({}))["files"], json!([]));
    let entry = &list["entries"][0];
    let fields = json!({ "name": "a.jsonl", "size": 2, "mtime": entry["mtime"] });
    let located = tab.ask("fs.locate", fields);
    assert_eq!(
        (&located["matches"], &located["sure"]),
        (&json!([{ "path": path }]), &json!(false))
    );
}

#[test]
fn an_unreadable_message_is_a_bad_request() {
    let server = Server::new();
    let mut tab = server.tab();
    for (text, re) in [
        ("{", None),
        ("[]", None),
        ("{\"op\":\"hello\"}", None),
        ("{\"id\":\"1\",\"op\":\"hello\"}", None),
        ("{\"id\":-1,\"op\":\"hello\"}", None),
        ("{\"id\":1}", Some(1)),
        ("{\"id\":2,\"op\":\"nothing\"}", Some(2)),
        ("{\"id\":3,\"op\":\"file.close\",\"file\":\"x\"}", Some(3)),
        ("{\"id\":4,\"op\":\"file.close\"}", Some(4)),
    ] {
        tab.send_text(text);
        let error = tab.event("error");
        assert_eq!(error["code"], "bad_request", "{text}");
        assert_eq!(error.get("re"), re.map(Value::from).as_ref(), "{text}");
    }
    // Nested as deep as the message is long.
    tab.send_text(&format!("{{\"id\":5,\"x\":{}", "[".repeat(100_000)));
    assert_eq!(tab.event("error")["code"], "bad_request");
    tab.send_binary(b"{\"id\":6,\"op\":\"hello\"}");
    assert_eq!(tab.event("error")["code"], "bad_request");
    tab.ask("hello", json!({}));
}

/// Until its handler is written, each is refused, and the tab goes on.
#[test]
fn the_requests_of_this_phase_answer() {
    let server = Server::new();
    let path = server.write("a.jsonl", "1\n");
    let mut tab = server.tab();
    let file = tab.open(&path);
    let id = file["id"].clone();
    let view = tab.ask(
        "view.open",
        json!({ "file": id, "container": [], "spec": null }),
    )["view"]["id"]
        .clone();
    for (op, fields) in [
        // This one is of phase 4.
        ("schema.infer", json!({ "file": id, "container": [] })),
        // This one is of the simple view.
        (
            "export",
            json!({ "view": view, "format": "jsonl", "more": [view] }),
        ),
    ] {
        let request = tab.send(op, fields);
        let error = tab.answer(request);
        assert_eq!(error["code"], "internal", "{op}: {error}");
        assert_eq!(error["message"], terminal::NOT_YET.as_str(), "{op}");
    }
    tab.ask("tally.close", json!({ "tally": 1 }));
    tab.settle();
}

/// What a file holds is known before a view of it is opened.
#[test]
fn a_file_says_what_it_holds() {
    let server = Server::new();
    let mut tab = server.tab();
    for (name, content, holds) in [
        ("lines.jsonl", "{\"a\":1}\n{\"a\":2}\n", Some("list")),
        ("empty.jsonl", "", Some("list")),
        ("list.json", "[1,\n2]", Some("list")),
        ("object.json", "{\"a\":1,\n\"b\":2}", Some("object")),
        ("number.json", "7", None),
        ("nothing.json", "", None),
    ] {
        let path = server.write(name, content);
        let file = tab.open(&path);
        let view = tab.view(&file);
        assert_eq!(file["holds"], view["kind"], "{name}");
        if let Some(holds) = holds {
            assert_eq!(file["holds"], holds, "{name}");
        }
        let again = tab.ask("file.reload", json!({ "file": file["id"] }));
        assert_eq!(again["file"]["holds"], file["holds"], "{name}");
    }
    let told = server.tab().ask("hello", json!({}));
    let files = told["files"].as_array().expect("a list");
    let holds: Vec<_> = files.iter().map(|file| &file["holds"]).collect();
    assert_eq!(holds[..4], ["list", "list", "list", "object"]);
}

/// Whether it changes something, so that `--read-only` refuses it. A new request does not
/// compile until somebody has said it here.
fn changes_something(request: &ClientRequest) -> bool {
    match request {
        ClientRequest::ChangeAdd(_)
        | ClientRequest::ChangeUndo(_)
        | ClientRequest::ChangeRedo(_)
        | ClientRequest::ChangeDiscard(_)
        | ClientRequest::ChangeRevert(_)
        // It is refused by its name, like the others, and shows nothing that is not known:
        // there are no changes.
        | ClientRequest::ChangeList(_)
        | ClientRequest::Save(_)
        | ClientRequest::SaveAs(_) => true,
        // With a path it writes a file, without one it becomes a download.
        ClientRequest::Export(request) => request.path.is_some(),
        ClientRequest::Hello(_)
        | ClientRequest::PrefsGet(_)
        | ClientRequest::PrefsSet(_)
        | ClientRequest::FsList(_)
        | ClientRequest::FsComplete(_)
        | ClientRequest::FsRecent(_)
        | ClientRequest::FsLocate(_)
        | ClientRequest::FileOpen(_)
        | ClientRequest::FileClose(_)
        | ClientRequest::FileReload(_)
        | ClientRequest::ViewOpen(_)
        | ClientRequest::ViewWindow(_)
        | ClientRequest::ViewHint(_)
        | ClientRequest::ViewClose(_)
        | ClientRequest::TallyOpen(_)
        | ClientRequest::TallyClose(_)
        | ClientRequest::RecordGet(_)
        | ClientRequest::ProfileGet(_)
        | ClientRequest::Analyze(_)
        | ClientRequest::QueryAnalyze(_)
        | ClientRequest::ExportPreview(_)
        | ClientRequest::Cancel(_)
        // They write into the folders of bigjson, and never into a file of the user.
        | ClientRequest::SessionList(_)
        | ClientRequest::SessionOpen(_)
        | ClientRequest::SessionCreate(_)
        | ClientRequest::SessionRename(_)
        | ClientRequest::SessionDuplicate(_)
        | ClientRequest::SessionDelete(_)
        | ClientRequest::SessionSave(_)
        | ClientRequest::SessionMend(_)
        | ClientRequest::IndexList(_)
        | ClientRequest::IndexCreate(_)
        | ClientRequest::IndexRebuild(_)
        | ClientRequest::IndexStop(_)
        | ClientRequest::IndexDelete(_)
        | ClientRequest::StorageGet(_)
        | ClientRequest::StorageClear(_)
        | ClientRequest::StagesGet(_)
        | ClientRequest::StagesChange(_)
        | ClientRequest::StagesText(_)
        | ClientRequest::ChangesExport(_)
        | ClientRequest::BulkPreview(_)
        | ClientRequest::ContainerFind(_)
        | ClientRequest::ContainerNamed(_)
        | ClientRequest::SchemaInfer(_) => false,
    }
}

#[test]
fn read_only_refuses_every_change() {
    let server = Place::new().start(&["--read-only"]);
    let mut tab = server.tab();
    let mut refused = BTreeSet::new();
    for text in examples::all() {
        let message: RequestMessage = serde_json::from_str(text).expect("an example is right");
        let fields: Value = serde_json::from_str(text).expect("JSON");
        let op = fields["op"].as_str().expect("a name").to_owned();
        let request = tab.send(&op, fields.clone());
        let answer = tab.answer(request);
        let is_refused = answer["code"] == "read_only";
        assert_eq!(
            is_refused,
            changes_something(&message.request),
            "{text}: {answer}"
        );
        if is_refused {
            refused.insert(op);
        }
    }
    assert_eq!(refused.len(), 9, "{refused:?}");
}

/// Holds the requests about changes, each at the gate of its name and before it begins, and a
/// save at the gate `save` before it writes. A step that is being prepared waits at the gate `step`. Without a gate
/// a request goes on at once. What happens is noted.
#[derive(Clone, Default)]
struct Steps {
    gates: Arc<BTreeMap<&'static str, Gate>>,
    noted: Arc<Mutex<Vec<String>>>,
}

impl SaveWatch for Steps {
    fn before(&self, step: SaveStep) -> std::io::Result<()> {
        match step {
            SaveStep::Create => {
                self.note("save begins".to_owned());
                if let Some(gate) = self.gates.get("save") {
                    gate.wait(&Cancel::new());
                }
            }
            SaveStep::LookBack => self.note("save ends".to_owned()),
            _ => {}
        }
        Ok(())
    }
}

impl Steps {
    fn held(names: &[&'static str]) -> Self {
        let gates = names.iter().map(|&name| (name, Gate::new())).collect();
        Self {
            gates: Arc::new(gates),
            noted: Arc::default(),
        }
    }

    fn hooks(&self) -> Hooks {
        let [change, save, step] = [(); 3].map(|()| self.clone());
        Hooks {
            before_request: Some(Arc::new(move |op| {
                if op.starts_with("change.") {
                    change.note(format!("{op} begins"));
                    if let Some(gate) = change.gates.get(op) {
                        gate.wait(&Cancel::new());
                    }
                }
            })),
            save_watch: Some(Arc::new(save)),
            prepare: Some(Arc::new(move |cancel| {
                if step.gates.contains_key("step") {
                    step.wait_and_note("step", "a step", cancel);
                }
            })),
            ..Hooks::default()
        }
    }

    fn wait_and_note(&self, gate: &str, name: &str, cancel: &Cancel) {
        if let Some(gate) = self.gates.get(gate) {
            gate.wait(cancel);
        }
        let how = if cancel.is_cancelled() {
            "is stopped"
        } else {
            "ends"
        };
        self.note(format!("{name} {how}"));
    }

    fn note(&self, what: String) {
        self.noted.lock().expect("no panic").push(what);
    }

    fn noted(&self) -> Vec<String> {
        self.noted.lock().expect("no panic").clone()
    }

    fn has(&self, what: &str) -> bool {
        self.noted().iter().any(|noted| noted == what)
    }

    /// Until so many requests wait there.
    fn wait_at(&self, name: &str) {
        wait_until(name, || self.gates[name].waiting() == 1);
    }

    /// Opens all gates when the test ends, also by a failure.
    fn open_at_end(&self) -> Vec<OpenAtEnd> {
        self.gates.values().cloned().map(OpenAtEnd).collect()
    }
}

fn delete_first(file: &Value) -> Value {
    let change = json!({ "kind": "delete", "container": [], "id": "0" });
    json!({ "file": file["id"], "change": change })
}

/// How many messages are about this request, those in line.
fn about(tab: &Tab, id: u64) -> usize {
    let waiting = tab.waiting.iter();
    waiting.filter(|message| message["re"] == id).count()
}

#[test]
fn requests_of_a_file_keep_their_order() {
    let steps = Steps::held(&["change.add", "change.undo", "save"]);
    let server = Place::new().start_with(&[], steps.hooks());
    let _opened = steps.open_at_end();
    let paths = ["a.jsonl", "b.jsonl"].map(|name| server.write(name, "1\n2\n"));
    let (mut tab, mut other_tab) = (server.tab(), server.tab());
    let [file, other] = paths.each_ref().map(|path| tab.open(path));
    let of_file = json!({ "file": file["id"] });
    let view = tab.view(&file);

    let add = tab.send("change.add", delete_first(&file));
    steps.wait_at("change.add");
    let more = json!({ "kind": "delete", "container": [], "id": "2" });
    let more = json!({ "file": file["id"], "change": more });
    let more = tab.send("change.add", more);
    let undo = tab.send("change.undo", of_file.clone());
    let save = tab.send("save", of_file.clone());
    let close = tab.send("file.close", of_file.clone());
    // Another file, another tab, and what changes nothing do not wait.
    tab.ask("change.redo", json!({ "file": other["id"] }));
    other_tab.ask("change.discard", of_file.clone());
    let begun = [
        "change.add begins",
        "change.redo begins",
        "change.discard begins",
        "change.add begins",
        "change.undo begins",
    ];
    assert_eq!(steps.noted(), begun[..3]);

    steps.gates["change.add"].open();
    assert_eq!(tab.answer(add)["seq"], 1);
    assert_eq!(tab.answer(more)["seq"], 2);
    steps.wait_at("change.undo");
    assert_eq!(steps.noted(), begun);
    // It is still open: its close is the last one in line.
    let shown = tab.window(&view, json!({ "fraction": 0 }), 1, 9);
    assert_eq!(each(&shown, "text"), ["1", "2"]);
    for id in [undo, save, close] {
        assert_eq!(about(&tab, id), 0);
    }
    steps.gates["change.undo"].open();
    // The save lets the close begin, which hears of it.
    let answered = |message: &Value| [undo, save, close].iter().any(|&id| message["re"] == id);
    for (id, code) in [(undo, Value::Null), (close, json!("saving"))] {
        let next = tab.next_that("the next answer", answered);
        assert_eq!((&next["re"], &next["code"]), (&json!(id), &code));
    }
    steps.wait_at("save");
    steps.gates["save"].open();
    assert_eq!(tab.answer(save).get("code"), None);
    assert_eq!(steps.noted()[5..], ["save begins", "save ends"]);
    tab.ask("file.close", of_file.clone());
    assert_eq!(tab.refused("file.reload", of_file), "not_open");
}

/// It has noted that it runs, so the next one hears `saving` and need not wait for long.
#[test]
fn a_save_lets_the_next_one_begin() {
    let steps = Steps::held(&["save"]);
    let server = Place::new().start_with(&[], steps.hooks());
    let _opened = steps.open_at_end();
    let path = server.write("a.jsonl", "1\n");
    let mut tab = server.tab();
    let open = tab.open(&path);
    tab.view(&open);
    tab.ask("change.add", delete_first(&open));
    let file = json!({ "file": open["id"] });
    let save = tab.send("save", file.clone());
    assert_eq!(tab.refused("change.undo", file), "saving");
    steps.wait_at("save");
    assert_eq!(about(&tab, save), 0);
    steps.gates["save"].open();
    assert_eq!(tab.answer(save).get("code"), None);
}

/// The work knows what was done already, so it gives the answer, and there is only one.
#[test]
fn a_cancel_is_told_and_not_answered() {
    let steps = Steps::held(&["step"]);
    let told = Gate::new();
    let mut hooks = steps.hooks();
    let (work, held) = (hooks.prepare.take().expect("a hook"), told.clone());
    hooks.prepare = Some(Arc::new(move |cancel| {
        work(cancel);
        if cancel.is_cancelled() {
            held.wait(&Cancel::new());
        }
    }));
    let server = Place::new().start_with(&[], hooks);
    let _opened = (steps.open_at_end(), OpenAtEnd(told.clone()));
    let path = server.write("a.jsonl", "1\n");
    let mut tab = server.tab();
    let file = tab.open(&path);
    tab.view(&file);
    let of_file = json!({ "file": file["id"] });

    // One that is done.
    steps.gates["step"].open();
    let done = tab.send("change.redo", of_file.clone());
    assert_eq!(tab.answer(done).get("code"), None);
    tab.ask("cancel", json!({ "target": done }));
    steps.gates["step"].close();
    // One at work, and one behind it.
    let add = tab.send("change.add", delete_first(&file));
    steps.wait_at("step");
    let undo = tab.send("change.undo", of_file);
    tab.ask("cancel", json!({ "target": undo }));
    tab.ask("cancel", json!({ "target": add }));
    wait_until("the stop", || steps.has("a step is stopped"));
    tab.settle();
    for id in [done, add, undo] {
        assert_eq!(about(&tab, id), 0, "nobody but the work answers");
    }
    told.open();
    for id in [add, undo] {
        assert_eq!(tab.answer(id)["code"], "cancelled");
    }
    assert!(steps.has("change.undo begins"));
    tab.settle();
    for id in [done, add, undo] {
        assert_eq!(about(&tab, id), 0, "a second answer");
    }
}

/// The user has asked for it, and loads the page again.
#[test]
fn a_save_outlives_its_tab() {
    let steps = Steps::held(&["save", "step"]);
    let server = Place::new().start_with(&[], steps.hooks());
    let _opened = steps.open_at_end();
    let paths = ["a.jsonl", "b.jsonl"].map(|name| server.write(name, "1\n"));
    let mut tab = server.tab();
    let [file, other] = paths.each_ref().map(|path| tab.open(path));
    steps.gates["step"].open();
    tab.view(&file);
    tab.ask("change.add", delete_first(&file));
    steps.gates["step"].close();
    tab.send("save", json!({ "file": file["id"] }));
    tab.view(&other);
    tab.send("change.add", delete_first(&other));
    steps.wait_at("save");
    steps.wait_at("step");
    drop(tab);
    wait_until("the stop", || steps.has("a step is stopped"));
    // The tab is gone, and the save goes on.
    assert_eq!(steps.gates["save"].waiting(), 1);
    steps.gates["save"].open();
    wait_until("the end of the save", || steps.has("save ends"));
}

/// The number of the change state that a view shows.
fn rev(tab: &mut Tab, file: &Value) -> u64 {
    let view = tab.view(file);
    let shown = tab.window(&view, json!({ "fraction": 0 }), 1, 1);
    shown["rev"].as_u64().expect("a number")
}

/// A page can still have the number of the state before, and must not take it for the new
/// one.
#[test]
fn a_rev_never_goes_down() {
    let place = Place::new();
    let path = place.write("a.jsonl", numbered_lines(3));
    let server = place.start(&["--session", "a"]);
    let mut tab = server.tab();
    let mut file = tab.open(&path);
    let mut last = rev(&mut tab, &file);
    let fields = json!({ "file": file["id"] });
    let other = json!({ "file": file["id"], "as": "json" });
    for (op, fields) in [
        ("file.reload", &fields),
        ("file.reload", &fields),
        ("file.reload", &fields),
        ("file.reload", &other),
        ("index.rebuild", &fields),
    ] {
        let answer = tab.ask(op, fields.clone());
        if op == "file.reload" {
            assert_eq!(answer["file"]["id"], file["id"]);
            file = answer["file"].clone();
        }
        let now = rev(&mut tab, &file);
        assert!(now > last, "{op} {fields}: {now} after {last}");
        last = now;
    }
    // The name of a session with nothing in it but this file.
    let hello = tab.ask("hello", json!({}));
    assert_eq!(hello["files"][0]["id"], file["id"]);
}

#[test]
fn a_file_without_changes_closes_without_a_word() {
    let server = Server::new();
    let path = server.write("a.jsonl", "1\n");
    let mut tab = server.tab();
    for drop in [None, Some(0), Some(7)] {
        let file = tab.open(&path);
        let mut fields = json!({ "file": file["id"] });
        if let Some(drop) = drop {
            fields["drop"] = drop.into();
        }
        assert_eq!(tab.ask("file.close", fields.clone()).get("code"), None);
        assert_eq!(tab.refused("file.close", fields), "not_open", "{drop:?}");
    }
}

#[test]
fn a_hint_has_at_most_so_many_ids() {
    let server = Server::new();
    let path = server.write("a.jsonl", numbered_lines(3));
    let mut tab = server.tab();
    let file = tab.open(&path);
    let view = tab.view(&file);
    let hint = |count: usize| {
        let keep: Vec<_> = (0..count).map(|id| id.to_string()).collect();
        json!({ "view": view["id"], "anchor": "0", "keep": keep })
    };
    tab.ask("view.hint", hint(KEPT_IDS_MAX));
    assert_eq!(
        tab.refused("view.hint", hint(KEPT_IDS_MAX + 1)),
        "bad_request"
    );
}

/// The fields of sessions and of indexes on fields are left out, not `null` or 0.
#[test]
fn without_a_session_nothing_is_said_of_one() {
    let server = Server::new();
    let path = server.write("a.jsonl", numbered_lines(10));
    let mut tab = server.tab();
    let file = tab.open(&path);
    let view = tab.filter(&file, "a > 5");
    let count = tab.counted(&view);
    let hello = tab.ask("hello", json!({}));
    assert_eq!(hello["files"][0]["path"], file["path"]);
    for (said, field) in [
        (&hello, "session"),
        (&hello["files"][0], "indexes"),
        (&file, "indexes"),
        (&view, "unindexed"),
        (&count, "fromIndex"),
    ] {
        let said = said.as_object().expect("an object");
        assert!(!said.contains_key(field), "`{field}` is there");
    }
    let nothing_shown = json!({ "active": null, "places": [] });
    for (op, fields) in [
        ("session.save", json!({ "view": nothing_shown })),
        ("session.mend", json!({ "files": [path], "how": "open" })),
        ("index.rebuild", json!({ "file": file["id"] })),
    ] {
        assert_eq!(tab.refused(op, fields), "no_session", "{op}");
    }
}

#[test]
fn a_panic_is_an_internal_error() {
    let server = Place::new().start_with(
        &[],
        Hooks {
            before_request: Some(Arc::new(|op| {
                assert_ne!(op, "fs.recent", "this is a part of the test");
            })),
            ..Hooks::default()
        },
    );
    let mut tab = server.tab();
    assert_eq!(tab.refused("fs.recent", json!({})), "internal");
    tab.ask("prefs.get", json!({}));
}

/// A server that holds every index, a tab, and a view on a file of ten lines.
fn held() -> (Server, Gate, Tab, Value) {
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        ..with_profile()
    };
    let server = Place::new().start_with(&[], hooks);
    let path = server.write("a.jsonl", numbered_lines(10));
    let mut tab = server.tab();
    let file = tab.open(&path);
    let view = tab.view(&file);
    (server, gate, tab, view)
}

#[test]
fn too_many_requests_are_refused_and_answered() {
    let (_server, gate, mut tab, view) = held();
    let last = window(&view, json!({ "number": 10 }), 1, 1);
    let ids: Vec<u64> = (0..300)
        .map(|_| tab.send("view.window", last.clone()))
        .collect();
    let mut waiting = Vec::new();
    for id in ids {
        let answer = tab.answer(id);
        match answer.get("code") {
            Some(code) => assert_eq!(code, "internal"),
            None => waiting.push(id),
        }
    }
    assert!((200..300).contains(&waiting.len()), "{}", waiting.len());
    // The others still work, and there is room again after a `cancel`.
    for id in waiting.drain(..10) {
        tab.send("cancel", json!({ "target": id }));
        assert_eq!(tab.answer(id)["code"], "cancelled");
    }
    tab.ask("fs.recent", json!({}));
    gate.open();
    for id in waiting {
        let late = tab.next_that("late records", |message| {
            message["ev"] == "view.records" && message["re"] == id
        });
        assert_eq!(each(&late, "number"), [10]);
    }
}

#[test]
fn a_drive_that_hangs_holds_up_only_folders() {
    let gate = Gate::new();
    let hooks = Hooks {
        folder_gate: Some(gate.clone()),
        no_watcher: true,
        ..with_profile()
    };
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate);
    let path = server.write("a.jsonl", numbered_lines(3));
    let mut tab = server.tab();
    let file = tab.open(&path);
    let view = tab.view(&file);
    // As many as one tab has at work, and in all more than the server has.
    let list = json!({ "path": "", "all": true });
    let mut others: Vec<Tab> = (0..9).map(|_| server.tab()).collect();
    for tab in others.iter_mut().chain([&mut tab]) {
        for _ in 0..8 {
            tab.send("fs.list", list.clone());
        }
    }
    others[0].listen(QUIET);

    // Well before the requests about folders are given up.
    let begun = Instant::now();
    assert_eq!(server.get("/", &[&server.own_cookie()]).status, 200);
    tab.ask("prefs.set", json!({ "key": "wrap", "value": true }));
    assert_eq!(tab.ask("prefs.get", json!({}))["wrap"], true);
    std::fs::remove_file(server.path("a.jsonl")).expect("it is deleted");
    let hint = json!({ "view": view["id"], "anchor": null, "focus": true });
    tab.ask("view.hint", hint);
    assert_eq!(tab.event("file.changed")["what"], "gone");
    assert!(begun.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_tab_that_reads_nothing_holds_up_nobody() {
    let server = Place::new().start_with(&[], with_profile());
    let line = format!("\"{}\"\n", "x".repeat(1_000_000));
    let path = server.write("a.jsonl", line.repeat(4));
    let (mut slow, mut quick) = (server.tab(), server.tab());
    let file = slow.open(&path);
    let (slow_view, quick_view) = (slow.view(&file), quick.view(&file));
    // Each answer has 4 MB. All together are far more than what may wait.
    let whole = |view: &Value| {
        let mut fields = window(view, json!({ "fraction": 0 }), 1, 4);
        fields["whole"] = true.into();
        fields
    };
    let ids: Vec<u64> = (0..40)
        .map(|_| slow.send("view.window", whole(&slow_view)))
        .collect();
    settled(&server);
    for _ in 0..3 {
        assert_eq!(quick.ask("view.window", whole(&quick_view))["end"], "end");
    }
    // Not because the slow one was done: its answers still wait.
    assert!(load(server.running()).unsent_bytes > 0);
    for id in ids {
        assert_eq!(slow.answer(id)["end"], "end");
    }
}

/// Waits until the room of a slow tab is used up and none of its requests is at
/// work. From then on its bytes can only become fewer, when the network takes a
/// message. How long that takes depends on the machine, so it is not guessed.
fn settled(server: &Server) -> Load {
    let until = Instant::now() + support::PATIENCE;
    loop {
        let now = load(server.running());
        if now.working == 0 && now.unsent_bytes >= ROOM_BYTES {
            return now;
        }
        assert!(Instant::now() < until, "not settled: {now:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn what_waits_for_a_slow_tab_is_bounded() {
    let begun = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&begun);
    let hooks = Hooks {
        before_request: Some(Arc::new(move |op| {
            seen.lock().expect("no test failed").push(op.to_owned());
        })),
        ..with_profile()
    };
    let server = Place::new().start_with(&[], hooks);
    let line = format!("\"{}\"\n", "x".repeat(1_000_000));
    let path = server.write("a.jsonl", line.repeat(4));
    let mut tab = server.tab();
    let file = tab.open(&path);
    let view = tab.view(&file);
    // The file tells these by itself. On a slow machine they came between the
    // two looks, and what waited became more.
    tab.indexed(&file);
    tab.event("profile.ready");
    let mut whole = window(&view, json!({ "fraction": 0 }), 1, 4);
    whole["whole"] = true.into();
    // 160 MB of answers, and nobody reads them.
    let ids: Vec<u64> = (0..40)
        .map(|_| tab.send("view.window", whole.clone()))
        .collect();
    // The answers at work when the room was used up are still added: eight.
    let most = ROOM_BYTES + 8 * (4 * line.len() + 1_000);

    // A request that comes now is not begun. When the network has taken a
    // message meanwhile, there may have been room for it: then the next one
    // tells. Each round has a request that did not occur before.
    let mut later = Vec::new();
    let is_held = ["prefs.get", "fs.recent", "fs.complete", "fs.list"]
        .into_iter()
        .any(|op| {
            let before = settled(&server);
            assert!(before.unsent_bytes <= most, "{before:?}");
            later.push(tab.send(op, json!({ "path": "", "all": true, "prefix": "" })));
            std::thread::sleep(QUIET);
            let after = load(server.running());
            if after.unsent_bytes < before.unsent_bytes {
                return false;
            }
            assert_eq!(after, before);
            let begun = begun.lock().expect("no test failed");
            assert!(!begun.iter().any(|other| other == op), "{op} has begun");
            true
        });
    assert!(is_held, "the network took a message in each round");

    for id in ids {
        assert_eq!(tab.answer(id)["end"], "end");
    }
    for id in later {
        assert_eq!(tab.answer(id).get("ev"), None);
    }
}

// ------------------------------------------------------- one profile of several files

fn of_several(files: &[Value]) -> Value {
    let ids: Vec<&Value> = files.iter().map(|file| &file["id"]).collect();
    json!({ "file": ids[0], "container": [], "more": ids[1..] })
}

#[test]
fn several_files_have_one_profile() {
    let server = Server::new();
    let mut tab = server.tab();
    let mut open = |name: &str, content: String| tab.open(&server.write(name, content));
    let with = open("a.jsonl", "{\"a\":1}\n".repeat(1_000));
    let without = open("b.json", format!("[{}{{}}]", "{\"b\":1},".repeat(8_999)));
    let object = open("c.json", "{\"c\":1}".to_owned());
    let answer = tab.ask("profile.get", of_several(&[with.clone(), without.clone()]));
    assert_eq!(
        (&answer["sampled"], &answer["whole"]),
        (&json!(10_000), &json!(true))
    );
    assert_eq!(
        each(&json!({ "records": answer["fields"] }), "presence"),
        [0.1, 0.8999]
    );

    // Each of them once, also when the page names it twice.
    let twice = of_several(&[with.clone(), without.clone(), with.clone()]);
    let again = tab.ask("profile.get", twice);
    assert_eq!(
        (&again["sampled"], &again["fields"]),
        (&answer["sampled"], &answer["fields"])
    );
    let alone = tab.ask("profile.get", of_several(&[with.clone(), with.clone()]));
    assert_eq!(alone["sampled"], 1_000);

    let mut inside = of_several(&[without.clone(), with.clone()]);
    inside["container"] = json!([0]);
    assert_eq!(tab.refused("profile.get", inside), "bad_request");
    let with_object = of_several(&[with.clone(), object]);
    assert_eq!(tab.refused("profile.get", with_object), "bad_request");
    let many = |count: usize| {
        let more: Vec<_> = (1_000..999 + count).collect();
        json!({ "file": with["id"], "container": [], "more": more })
    };
    // Those that are not open are left out.
    let answer = tab.ask("profile.get", many(TALLY_FILES_MAX));
    assert_eq!(answer["sampled"], 1_000);
    let refused = tab.refused("profile.get", many(TALLY_FILES_MAX + 1));
    assert_eq!(refused, "bad_request");
    let nobody = json!({ "file": 1_000, "container": [], "more": [1_001] });
    assert_eq!(tab.refused("profile.get", nobody), "not_open");
}

/// The page hears of a better one once the index of the last file is there.
#[test]
fn profile_ready() {
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        profile: Some(Arc::new(|container, _| {
            let is_done = container.progress().done;
            Ok(profile(1 + u64::from(is_done), !is_done))
        })),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate.clone());
    // From this size on a profile does not wait for the index.
    let bytes = usize::try_from(SAMPLE_AFTER_INDEX_UNDER_BYTES).expect("small");
    let line = format!("\"{}\"\n", "x".repeat((1 << 20) - 3));
    let content = line.repeat(bytes / line.len());
    let mut tab = server.tab();
    let files = ["a.jsonl", "b.jsonl"].map(|name| tab.open(&server.write(name, &content)));
    let fields = of_several(&files);
    let first = tab.ask("profile.get", fields.clone());
    assert_eq!(first["sampled"], 1);
    gate.open();
    // Each file has two profiles of its own, and each old answer can bring news.
    let is_better = (0..10).any(|_| {
        tab.event("profile.ready");
        tab.ask("profile.get", fields.clone())["sampled"] == 2
    });
    assert!(is_better, "it stays as it was");
}

/// The index can come to its end, and the news of it to the tab, while the answer is on its way.
#[test]
fn news_follow_an_answer_that_is_old() {
    let is_old = Arc::new(AtomicBool::new(false));
    let provisional = Arc::clone(&is_old);
    let hooks = Hooks {
        profile: Some(Arc::new(move |_, _| {
            let is_old = provisional.load(Ordering::SeqCst);
            Ok(profile(2 - u64::from(is_old), is_old))
        })),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let mut tab = server.tab();
    let files = ["a.jsonl", "b.jsonl"].map(|name| tab.open(&server.write(name, "1\n")));
    // Each file has a profile of its own.
    for _ in &files {
        tab.event("profile.ready");
    }
    // The hook says that the index was not there, and it is.
    is_old.store(true, Ordering::SeqCst);
    let fields = of_several(&files);
    assert_eq!(tab.ask("profile.get", fields.clone())["sampled"], 1);
    let news = tab.event("profile.ready");
    assert_eq!(
        (&news["file"], &news["container"]),
        (&files[0]["id"], &json!([]))
    );
    is_old.store(false, Ordering::SeqCst);
    assert_eq!(tab.ask("profile.get", fields)["sampled"], 2);
    tab.listen(QUIET);
    assert!(!tab.names().contains(&"\"profile.ready\"".to_owned()));
}

#[test]
fn profiles_of_several_files_leave_room_for_each_other() {
    const REQUESTS: usize = 10;
    let long = profile_of(2_500);
    let hooks = Hooks {
        profile: Some(Arc::new(move |_, _| Ok(long.clone()))),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let (mut slow, mut quick) = (server.tab(), server.tab());
    let files = ["a.jsonl", "b.jsonl"].map(|name| slow.open(&server.write(name, "1\n")));
    let fields = of_several(&files);
    let ids: Vec<u64> = (0..REQUESTS)
        .map(|_| slow.send("profile.get", fields.clone()))
        .collect();
    let now = settled(&server);
    // What was there when the last one began, and that one.
    let most = ROOM_BYTES + 2_500 * 4_200;
    assert!(now.unsent_bytes <= most, "{now:?}");
    // Nobody else waits for the slow tab.
    let answer = quick.ask("profile.get", fields);
    assert_eq!(answer["fields"].as_array().map(Vec::len), Some(2_500));
    for id in ids {
        assert_eq!(
            slow.answer(id)["fields"].as_array().map(Vec::len),
            Some(2_500)
        );
    }
}

/// So many fields with a name of 4,000 bytes.
fn profile_of(count: usize) -> Profile {
    let field = |number: usize| Field {
        path: FieldPath(vec![FieldStep::Key(format!(
            "{number}{}",
            "x".repeat(4_000)
        ))]),
        presence: 1.0,
        types: vec![(SeenType::Null, 1.0)],
        values: Vec::new(),
        numbers: None,
        format: None,
    };
    Profile {
        fields: (0..count).map(field).collect(),
        ..Profile::default()
    }
}

/// All that wait for the first profile are told at once.
#[test]
fn waiting_profiles_leave_room_for_each_other() {
    const REQUESTS: usize = 10;
    let gate = Gate::new();
    let held = gate.clone();
    let long = profile_of(2_500);
    let hooks = Hooks {
        profile: Some(Arc::new(move |_, cancel| {
            held.wait(cancel);
            Ok(long.clone())
        })),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate.clone());
    let path = server.write("a.jsonl", numbered_lines(3));
    let (mut slow, mut quick) = (server.tab(), server.tab());
    let file = slow.open(&path);
    let view = quick.view(&file);
    let fields = json!({ "file": file["id"], "container": [] });
    let ids: Vec<u64> = (0..REQUESTS)
        .map(|_| slow.send("profile.get", fields.clone()))
        .collect();
    let until = Instant::now() + support::PATIENCE;
    while waiting_for_profiles(server.running()) < REQUESTS {
        assert!(Instant::now() < until, "the requests do not wait");
        std::thread::sleep(Duration::from_millis(5));
    }
    gate.open();
    let now = settled(&server);
    // What was there when the last one began, and that one.
    let most = ROOM_BYTES + 2_500 * 4_200;
    assert!(now.unsent_bytes <= most, "{now:?}");
    // Nobody else waits for the slow tab.
    let answer = quick.ask("profile.get", fields);
    assert_eq!(answer["fields"].as_array().map(Vec::len), Some(2_500));
    quick.window(&view, json!({ "number": 1 }), 1, 1);
    for id in ids {
        assert_eq!(slow.answer(id).get("ev"), None);
    }
}

#[test]
fn a_stopped_profile_does_not_wait() {
    let gate = Gate::new();
    let held = gate.clone();
    let hooks = Hooks {
        profile: Some(Arc::new(move |_, cancel| {
            held.wait(cancel);
            Ok(profile(1, false))
        })),
        ..Hooks::default()
    };
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenAtEnd(gate.clone());
    let path = server.write("a.jsonl", numbered_lines(3));
    let mut tab = server.tab();
    let file = tab.open(&path);
    let id = tab.send(
        "profile.get",
        json!({ "file": file["id"], "container": [] }),
    );
    tab.send("cancel", json!({ "target": id }));
    assert_eq!(tab.answer(id)["code"], "cancelled");
    let until = Instant::now() + support::PATIENCE;
    while waiting_for_profiles(server.running()) > 0 {
        assert!(Instant::now() < until, "it still waits");
        std::thread::sleep(Duration::from_millis(5));
    }
    gate.open();
    // It gets no answer, so it hears of the profile.
    tab.event("profile.ready");
}

#[test]
fn a_tab_has_a_limit_of_views() {
    let server = Place::new().start_with(&[], with_profile());
    let path = server.write("a.jsonl", numbered_lines(3));
    let (mut tab, mut other) = (server.tab(), server.tab());
    let file = tab.open(&path);
    let first = tab.view(&file);
    for _ in 1..4_096 {
        tab.view(&file);
    }
    let one_more = json!({ "file": file["id"], "container": [], "spec": null });
    assert_eq!(tab.refused("view.open", one_more), "internal");
    // The views that it has, and other tabs, go on.
    let answer = tab.window(&first, json!({ "fraction": 0 }), 1, 1);
    assert_eq!(each(&answer, "at"), [0]);
    other.view(&file);
    tab.ask("view.close", json!({ "view": first["id"] }));
    tab.view(&file);
}
