//! Save (design spec, section 11).

mod support;

use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use bigjson::server::testing::{Clock, Gate, Handles, Hooks};
use bigjson_core::cancel::Cancel;
use bigjson_core::profile::Profile;
use bigjson_core::save::{SaveStep, SaveWatch};
use bigjson_text::{editing, files, saving};
use serde_json::{Value, json};
use support::server::{OpenAtEnd, Place, Server, numbered_lines, wait_until};
use support::tab::Tab;

/// Another program that acts between the steps of a save, as the test wants it.
struct Watch<F>(F);

impl<F: Fn(SaveStep) -> io::Result<()> + Send + Sync> SaveWatch for Watch<F> {
    fn before(&self, step: SaveStep) -> io::Result<()> {
        (self.0)(step)
    }
}

fn watch(
    act: impl Fn(SaveStep) -> io::Result<()> + Send + Sync + 'static,
) -> Option<Arc<dyn SaveWatch>> {
    Some(Arc::new(Watch(act)))
}

/// Holds a save before a step.
fn held_at(step: SaveStep, gate: &Gate) -> Option<Arc<dyn SaveWatch>> {
    let gate = gate.clone();
    watch(move |now| {
        if now == step {
            gate.wait(&Cancel::new());
        }
        Ok(())
    })
}

/// The first profile of a file comes when it likes, and these tests count events. Nothing is
/// noticed on the disk but by a look that somebody asks for.
fn quiet(hooks: Hooks) -> Hooks {
    Hooks {
        profile: hooks
            .profile
            .or_else(|| Some(Arc::new(|_, _| Ok(Profile::default())))),
        no_watcher: true,
        ..hooks
    }
}

fn server(hooks: Hooks) -> Server {
    Place::new().start_with(&[], quiet(hooks))
}

/// A page with a file.
struct Page {
    tab: Tab,
    file: Value,
}

impl Page {
    fn new(server: &Server, name: &str, content: impl AsRef<[u8]>) -> Self {
        let path = server.write(name, content);
        Self::open(server, &path)
    }

    fn open(server: &Server, path: &str) -> Self {
        let mut tab = server.tab();
        let file = tab.open(path);
        tab.view(&file);
        let mut page = Self { tab, file };
        page.wait_for_index();
        page.forget();
        page
    }

    /// The same file in another tab, with a view on it.
    fn beside(&self, server: &Server) -> Self {
        let mut tab = server.tab();
        tab.view(&self.file);
        let mut page = Self {
            tab,
            file: self.file.clone(),
        };
        page.forget();
        page
    }

    fn wait_for_index(&mut self) {
        let (tab, id) = (&mut self.tab, &self.file["id"]);
        let until = std::time::Instant::now() + support::PATIENCE;
        loop {
            let hello = tab.ask("hello", json!({}));
            let files = hello["files"].as_array().expect("a list");
            let file = files.iter().find(|file| file["id"] == *id);
            if !file.expect("it is open")["records"].is_null() {
                return;
            }
            assert!(std::time::Instant::now() < until, "no index in time");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Waits for what the server is just telling, and forgets it.
    fn forget(&mut self) {
        self.tab.ask("hello", json!({}));
        self.tab.waiting.clear();
    }

    fn of_file(&self) -> Value {
        json!({ "file": self.file["id"] })
    }

    fn add(&mut self, change: Value) -> Value {
        let fields = json!({ "file": self.file["id"], "change": change });
        self.tab.ask("change.add", fields)
    }

    fn list(&mut self) -> Value {
        let mut list = self.tab.ask("change.list", self.of_file());
        list.as_object_mut().expect("an object").remove("re");
        list
    }

    fn save(&mut self) -> Value {
        self.tab.ask("save", self.of_file())
    }

    fn send_save(&mut self) -> u64 {
        self.tab.send("save", self.of_file())
    }

    /// The error of a request.
    fn failure(&mut self, op: &str, fields: Value) -> Value {
        let id = self.tab.send(op, fields);
        self.error(id)
    }

    fn error(&mut self, id: u64) -> Value {
        let error = self.tab.answer(id);
        assert_eq!(error["ev"], "error", "it did not fail: {error}");
        error
    }

    fn not_saved(&mut self) -> Value {
        self.failure("save", self.of_file())
    }

    /// The end of a save. What it told on the way is dropped.
    fn end_of_save(&mut self) -> Value {
        self.tab.next_that("the end of a save", |message| {
            message["ev"] == "save.progress" && message["done"] == true
        })
    }

    fn view(&mut self, container: Value) -> Value {
        self.tab.view_in(&self.file, container)
    }

    /// All rows of a view, from the first one on.
    fn rows(&mut self, view: &Value) -> Vec<Value> {
        let mut rows: Vec<Value> = Vec::new();
        let mut from = json!({ "fraction": 0 });
        loop {
            let fields = json!({ "view": view["id"], "from": from, "dir": 1, "count": 200,
                "inclusive": rows.is_empty() });
            let id = self.tab.send("view.window", fields);
            let (more, last) = self.tab.whole_window(id);
            rows.extend(more);
            if last["end"] != "more" {
                return rows;
            }
            from = json!({ "id": rows.last().expect("there are more")["id"] });
        }
    }

    /// The texts of all records of the file.
    fn texts(&mut self) -> Vec<String> {
        let view = self.view(json!([]));
        let rows = self.rows(&view);
        self.tab.ask("view.close", json!({ "view": view["id"] }));
        rows.iter()
            .map(|row| row["text"].as_str().expect("a text").to_owned())
            .collect()
    }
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

fn read(path: &Path) -> String {
    fs::read_to_string(path).expect("a file")
}

/// The names in the folder of the files.
fn names(server: &Server) -> Vec<String> {
    let folder = server.path("x");
    let folder = folder.parent().expect("a folder");
    let entries = fs::read_dir(folder).expect("the folder");
    let names = entries.map(|entry| entry.expect("an entry").file_name());
    let mut names: Vec<String> = names
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn code(error: &Value) -> &str {
    error["code"].as_str().expect("a code")
}

/// Every step of a save up to the one that gives the name.
const UNTIL_RENAME: [SaveStep; 11] = [
    SaveStep::Compare,
    SaveStep::Allow,
    SaveStep::Clear,
    SaveStep::Room,
    SaveStep::Create,
    SaveStep::Write(0),
    SaveStep::Sync,
    SaveStep::Reopen,
    SaveStep::CompareAgain,
    SaveStep::LastLook,
    SaveStep::Rename,
];

#[test]
fn a_saved_value_is_in_the_file() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", "{\"n\":1}\n{\"n\":2}\n");
    let mut other = page.beside(&server);
    page.add(set("8", json!(["n"]), "22"));
    other.forget();
    page.forget();
    let id = page.send_save();
    let answer = page.tab.answer(id);
    let text = "{\"n\":1}\n{\"n\":22}\n";
    assert_eq!(read(&server.path("a.jsonl")), text);
    assert_eq!(answer.get("ev"), None, "{answer}");
    assert_eq!(answer["file"]["pending"], 0);
    assert_eq!(
        (&answer["file"]["size"], &answer["file"]["records"]),
        (&json!(17), &json!(2))
    );
    let time = fs::metadata(server.path("a.jsonl")).and_then(|facts| facts.modified());
    let time = time.expect("a time").duration_since(SystemTime::UNIX_EPOCH);
    let mtime = u64::try_from(time.expect("after 1970").as_millis()).expect("it is small");
    let head = answer["identity"]["head"].as_str().expect("a hash");
    assert_eq!(head.len(), 64);
    assert_eq!(answer["identity"]["tail"], head);
    assert_eq!(
        (&answer["identity"]["size"], &answer["identity"]["mtime"]),
        (&json!(17), &json!(mtime))
    );

    // First that it runs, and then the answer, the end and the list, in one go.
    page.tab.ask("fs.recent", json!({}));
    let events = |page: &mut Page| -> Vec<Value> {
        page.tab.ask("hello", json!({}));
        let all = page.tab.waiting.drain(..);
        let is_other = |event: &Value| {
            event["ev"] == "index.progress" || event["ev"] == "profile.ready"
        };
        all.filter(|event| !is_other(event)).collect()
    };
    let begin = json!({ "ev": "save.progress", "file": page.file["id"], "written": 0,
        "total": 17, "done": false });
    for (page, is_asker) in [(&mut page, true), (&mut other, false)] {
        let events = events(page);
        let end = &events[events.len() - 2..];
        assert!(
            events.starts_with(std::slice::from_ref(&begin)),
            "{events:?}"
        );
        assert_eq!(
            (
                &end[0]["ev"],
                &end[0]["done"],
                &end[0]["written"],
                &end[0]["total"]
            ),
            (
                &json!("save.progress"),
                &json!(true),
                &json!(17),
                &json!(17)
            ),
            "{events:?}"
        );
        assert_eq!(end[0].get("failed"), None);
        assert_eq!(end[0]["anchors"].as_array().map(Vec::len), Some(1));
        assert_eq!(end[1]["ev"], "files.updated");
        assert_eq!(end[1]["files"][0]["pending"], 0);
        if is_asker {
            assert_eq!(end[0]["anchors"], answer["anchors"]);
        }
    }
    let list = page.list();
    assert_eq!(
        (&list["changes"], &list["undoable"], &list["redoable"]),
        (&json!([]), &json!(false), &json!(false))
    );
    page.tab.ask("change.undo", page.of_file());
    assert_eq!(page.texts(), ["{\"n\":1}", "{\"n\":22}"]);
    assert_eq!(names(&server), ["a.jsonl"]);
    // The old views are gone in every tab, as after a reload.
    let gone = end_views(&mut other);
    assert_eq!(gone, "not_open");
}

/// The code for a question to a view that was open before a save.
fn end_views(page: &mut Page) -> String {
    let window =
        json!({ "view": 1, "from": { "fraction": 0 }, "dir": 1, "count": 1, "inclusive": true });
    page.tab.refused("view.window", window)
}

/// **Acceptance 4.**
#[test]
fn every_fault_keeps_the_changes() {
    let next: Arc<Mutex<Option<SaveStep>>> = Arc::default();
    let fault = Arc::clone(&next);
    let server = server(Hooks {
        save_watch: watch(move |step| {
            let mut fault = fault.lock().expect("no panic");
            if *fault == Some(step) {
                *fault = None;
                return Err(io::Error::other("a fault"));
            }
            Ok(())
        }),
        ..Hooks::default()
    });
    let old = "{\"n\":1}\n{\"n\":2}\n{\"n\":3}\n";
    let mut page = Page::new(&server, "a.jsonl", old);
    let mut other = page.beside(&server);
    page.add(set("8", json!(["n"]), "22"));
    page.add(insert(Some("8"), "7"));
    page.add(delete("0"));
    page.tab.ask("change.undo", page.of_file());
    let filter = page.tab.filter(&page.file, "n > 1");
    page.tab.counted(&filter);
    let view = page.view(json!([]));
    let (mut list, rows) = (page.list(), page.rows(&view));
    let facts = || {
        let facts = fs::metadata(server.path("a.jsonl")).expect("a file");
        (facts.modified().expect("a time"), facts.len())
    };
    let before = facts();
    for step in UNTIL_RENAME {
        *next.lock().expect("no panic") = Some(step);
        page.forget();
        other.forget();
        let error = page.not_saved();
        let is_look = matches!(
            step,
            SaveStep::Compare | SaveStep::Allow | SaveStep::CompareAgain | SaveStep::LastLook
        );
        let expected = if is_look {
            "read_failed"
        } else {
            "write_failed"
        };
        assert_eq!(code(&error), expected, "{step:?}");
        assert!(
            error["message"]
                .as_str()
                .expect("a text")
                .contains("a fault"),
            "{error}"
        );
        assert_eq!(
            *next.lock().expect("no panic"),
            None,
            "{step:?} did not come"
        );
        // The tab that asked hears the reason first.
        let ended = |message: &Value| message["ev"] == "save.progress" && message["done"] == true;
        assert!(!page.tab.waiting.iter().any(ended), "{step:?}");
        for page in [&mut page, &mut other] {
            let end = page.end_of_save();
            assert_eq!((&end["failed"], end.get("anchors")), (&json!(true), None));
        }
        assert_eq!(read(&server.path("a.jsonl")), old, "{step:?}");
        assert_eq!(facts(), before, "{step:?}");
        assert_eq!(names(&server), ["a.jsonl"], "{step:?}");
        assert_eq!(page.list(), list, "{step:?}");
        assert_eq!(page.rows(&view), rows, "{step:?}");
        assert_eq!(page.rows(&filter).len(), 2, "{step:?}");
        // Steps go on in both directions.
        page.tab.ask("change.redo", page.of_file());
        page.tab.ask("change.undo", page.of_file());
        let now = page.list();
        assert_eq!(now["changes"], list["changes"], "{step:?}");
        list = now;
        page.tab.counted(&filter);
    }
    page.save();
    assert_eq!(
        read(&server.path("a.jsonl")),
        "{\"n\":1}\n{\"n\":22}\n7\n{\"n\":3}\n"
    );
}

/// What fails behind the rename does not fail the save.
#[test]
fn a_fault_behind_the_rename_is_none() {
    for fault in [SaveStep::SyncFolder, SaveStep::LookBack] {
        let server = server(Hooks {
            save_watch: watch(move |step| {
                if step == fault {
                    return Err(io::Error::other("a fault"));
                }
                Ok(())
            }),
            ..Hooks::default()
        });
        let mut page = Page::new(&server, "a.jsonl", "1\n");
        page.add(set("0", json!([]), "2"));
        page.save();
        assert_eq!(page.end_of_save().get("failed"), None);
        assert_eq!(page.texts(), ["2"]);
    }
}

#[test]
fn a_panic_ends_a_save() {
    let next: Arc<Mutex<Option<SaveStep>>> = Arc::default();
    let fault = Arc::clone(&next);
    let server = server(Hooks {
        save_watch: watch(move |step| {
            let is_it = {
                let mut fault = fault.lock().expect("no panic");
                let is_it = *fault == Some(step);
                fault.take_if(|_| is_it);
                is_it
            };
            assert!(!is_it, "a panic that the test wants");
            Ok(())
        }),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    let mut other = page.beside(&server);
    let mut text = "1\n2\n".to_owned();
    for step in SaveStep::ALL {
        let new = format!("\"{step:?}\"");
        page.add(set("0", json!([]), &new));
        let (is_saved, old) = (
            matches!(step, SaveStep::SyncFolder | SaveStep::LookBack),
            text.clone(),
        );
        *next.lock().expect("no panic") = Some(step);
        let id = page.send_save();
        let answer = page.tab.answer(id);
        if is_saved {
            assert_eq!(answer.get("ev"), None, "{step:?}: {answer}");
            text = format!("{new}\n2\n");
        } else {
            assert_eq!(code(&answer), "internal", "{step:?}");
        }
        for page in [&mut page, &mut other] {
            let end = page.end_of_save();
            assert_eq!(end["failed"] == true, !is_saved, "{step:?}: {end}");
        }
        assert_eq!(read(&server.path("a.jsonl")), text, "{step:?}");
        assert_eq!(names(&server), ["a.jsonl"], "{step:?}");
        if !is_saved {
            assert_eq!(text, old);
        }
        let count = page.list()["changes"].as_array().expect("a list").len();
        assert_eq!(count == 0, is_saved, "{step:?}");
        // The next one goes through.
        page.view(json!([]));
        page.add(set("0", json!([]), "\"next\""));
        page.save();
        page.view(json!([]));
        text = "\"next\"\n2\n".to_owned();
        assert_eq!(read(&server.path("a.jsonl")), text, "{step:?}");
        page.forget();
        other.forget();
    }
}

#[test]
fn a_save_can_be_stopped() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let at: Arc<Mutex<Option<SaveStep>>> = Arc::default();
    let (held, stop) = (gate.clone(), Arc::clone(&at));
    let server = server(Hooks {
        save_watch: watch(move |step| {
            if *stop.lock().expect("no panic") == Some(step) {
                held.wait(&Cancel::new());
            }
            Ok(())
        }),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n");
    let mut other = page.beside(&server);
    page.add(set("0", json!([]), "2"));
    for step in UNTIL_RENAME {
        let is_too_late = matches!(step, SaveStep::LastLook | SaveStep::Rename);
        *at.lock().expect("no panic") = Some(step);
        gate.close();
        page.forget();
        other.forget();
        let id = page.send_save();
        wait_until("the step", || gate.waiting() == 1);
        page.tab.ask("cancel", json!({ "target": id }));
        gate.open();
        let answer = page.tab.answer(id);
        let end = other.end_of_save();
        if is_too_late {
            assert_eq!(answer.get("ev"), None, "{step:?}: {answer}");
            assert_eq!(end.get("failed"), None);
            assert_eq!(read(&server.path("a.jsonl")), "2\n", "{step:?}");
            page.view(json!([]));
            page.add(set("0", json!([]), "1"));
            *at.lock().expect("no panic") = None;
            page.save();
            page.view(json!([]));
            page.add(set("0", json!([]), "2"));
        } else {
            assert_eq!(code(&answer), "cancelled", "{step:?}");
            assert_eq!(answer["message"], files::STOPPED.as_str());
            assert_eq!(end["failed"], true, "{step:?}");
            assert_eq!(read(&server.path("a.jsonl")), "1\n", "{step:?}");
            assert_eq!(page.list()["changes"].as_array().map(Vec::len), Some(1));
        }
        assert_eq!(names(&server), ["a.jsonl"], "{step:?}");
        // One answer, whatever comes later.
        page.forget();
        let twice = page.tab.waiting.iter().any(|message| message["re"] == id);
        assert!(!twice, "{step:?}");
    }
}

/// Behind a step that is being made, and behind other saves.
#[test]
fn a_save_that_waits_can_be_stopped() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let steps = Gate::new();
    let _open_steps = OpenAtEnd(steps.clone());
    steps.open();
    let server = server(Hooks {
        save_watch: held_at(SaveStep::Create, &gate),
        step_gate: Some(steps.clone()),
        ..Hooks::default()
    });
    let mut pages: Vec<Page> = (0..5)
        .map(|at| {
            let mut page = Page::new(&server, &format!("{at}.jsonl"), "1\n");
            page.add(set("0", json!([]), "2"));
            page
        })
        .collect();
    let ids: Vec<u64> = pages.iter_mut().take(4).map(Page::send_save).collect();
    wait_until("four saves", || gate.waiting() == 4);
    let last = &mut pages[4];
    let id = last.send_save();
    // It is not noted yet, so nothing is refused.
    last.tab.ask("cancel", json!({ "target": id }));
    assert_eq!(code(&last.error(id)), "cancelled");
    last.add(set("0", json!([]), "3"));
    gate.open();
    for (page, id) in pages.iter_mut().zip(ids) {
        assert_eq!(page.tab.answer(id).get("ev"), None);
    }
    // A step that takes long.
    let page = &mut pages[4];
    let mut other = page.beside(&server);
    steps.close();
    let fields = json!({ "file": other.file["id"], "change": set("0", json!([]), "4") });
    let step = other.tab.send("change.add", fields);
    wait_until("the step", || steps.waiting() == 1);
    let id = page.send_save();
    page.tab.ask("cancel", json!({ "target": id }));
    assert_eq!(code(&page.error(id)), "cancelled");
    steps.open();
    assert_eq!(other.tab.answer(step).get("ev"), None);
    // The save waits for the step, and has it.
    page.save();
    assert_eq!(read(&server.path("4.jsonl")), "4\n");
}

#[test]
fn nothing_changes_while_saving() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let server = server(Hooks {
        save_watch: held_at(SaveStep::Write(0), &gate),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(100));
    let mut other = page.beside(&server);
    page.add(set("0", json!(["n"]), "1000"));
    page.add(set("8", json!(["n"]), "2000"));
    page.tab.ask("change.undo", page.of_file());
    let list = page.list();
    let filter = page.tab.filter(&page.file, "n > 90");
    page.tab.counted(&filter);
    page.forget();
    let id = page.send_save();
    // Sent behind it in one breath: it hears of the save, too.
    let drop = json!({ "file": page.file["id"], "drop": list["rev"] });
    let of_file = page.of_file();
    let add = json!({ "file": page.file["id"], "change": set("0", json!(["n"]), "5") });
    let bulk = json!({ "file": page.file["id"],
        "change": { "kind": "bulk", "view": filter["id"], "action": { "op": "delete" } } });
    let revert = json!({ "file": page.file["id"], "seq": 1 });
    let requests = [
        ("change.add", add),
        ("change.add", bulk),
        ("change.undo", of_file.clone()),
        ("change.redo", of_file.clone()),
        ("change.revert", revert),
        ("change.discard", of_file.clone()),
        ("save", of_file.clone()),
        ("file.close", drop.clone()),
        ("file.reload", drop.clone()),
        ("index.rebuild", drop.clone()),
    ];
    for (op, fields) in &requests {
        // The bulk change names a view of the first tab.
        let error = page.failure(op, fields.clone());
        assert_eq!(
            (code(&error), &error["message"]),
            ("saving", &json!(editing::WAIT_FOR_SAVE.as_str())),
            "{op}"
        );
        if fields["change"]["kind"] != "bulk" {
            assert_eq!(code(&other.failure(op, fields.clone())), "saving", "{op}");
        }
    }
    // Everything else goes on.
    wait_until("the save", || gate.waiting() == 1);
    assert_eq!(page.list(), list);
    let view = other.view(json!([]));
    assert_eq!(other.rows(&view).len(), 100);
    let more = other.tab.filter(&page.file, "n > 95");
    assert_eq!(other.tab.counted(&more)["matched"], 6);
    let to = server.path("out.jsonl");
    let export = json!({ "view": more["id"], "format": "jsonl", "path": to });
    assert_eq!(other.tab.ask("export", export)["records"], 6);
    let mut third = Page::new(&server, "b.jsonl", "1\n");
    third.add(set("0", json!([]), "2"));
    assert_eq!(third.texts(), ["2"]);
    gate.open();
    assert_eq!(page.tab.answer(id).get("ev"), None);
    let text = numbered_lines(100).replacen('1', "1000", 1);
    assert!(read(&server.path("a.jsonl")) == text);
    assert_eq!(
        page.tab
            .ask("file.close", page.of_file())
            .as_object()
            .map(serde_json::Map::len),
        Some(1)
    );
}

#[test]
fn progress_is_told_ten_times_a_second() {
    let clock = Clock::new();
    let turned = clock.clone();
    let server = server(Hooks {
        clock: Some(clock.clone()),
        // Each part of a megabyte takes 10 ms.
        save_watch: watch(move |step| {
            if matches!(step, SaveStep::Write(_)) {
                turned.advance(Duration::from_millis(10));
            }
            Ok(())
        }),
        ..Hooks::default()
    });
    let line = format!("\"{}\"\n", "x".repeat(1021));
    let content = line.repeat(100 * 1024);
    let mut page = Page::new(&server, "a.jsonl", &content);
    page.add(set("0", json!([]), "1"));
    page.forget();
    let begun = clock.time();
    page.save();
    let took = clock.time() - begun;
    page.forget_after_end(|events| {
        let size = content.len() - line.len() + 2;
        let told: Vec<u64> = events
            .iter()
            .map(|event| event["written"].as_u64().expect("a number"))
            .collect();
        assert!(told.is_sorted(), "{told:?}");
        assert!(events.iter().all(|event| event["total"] == size));
        let last = events.last().expect("one at least");
        assert_eq!(
            (&last["written"], &last["done"]),
            (&json!(size), &json!(true))
        );
        // The first and the last one come in any case.
        let most = took.as_millis() / 100;
        let between = u128::try_from(told.len()).expect("it is small") - 2;
        assert!(took >= Duration::from_secs(1), "{took:?}");
        assert!(
            (most / 2..=most).contains(&between),
            "{between} in {took:?}"
        );
    });
}

impl Page {
    /// Looks at what was told of a save until its end.
    fn forget_after_end(&mut self, look: impl Fn(&[Value])) {
        self.tab.ask("hello", json!({}));
        let events = self.tab.waiting.drain(..);
        let events: Vec<Value> = events
            .filter(|event| event["ev"] == "save.progress")
            .collect();
        look(&events);
    }
}

#[test]
fn after_a_save_all_is_one_file() {
    let (clock, handles) = (Clock::new(), Handles::new(4));
    let server = server(Hooks {
        clock: Some(clock.clone()),
        handles: Some(handles.clone()),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(3));
    let mut rows: Vec<String> = vec!["{\"n\":1}".into(), "{\"n\":2}".into(), "{\"n\":3}".into()];
    assert_eq!(handles.free(), 3);
    for round in 0..20 {
        let view = page.view(json!([]));
        let ids: Vec<Value> = page
            .rows(&view)
            .iter()
            .map(|row| row["id"].clone())
            .collect();
        let id = |at: usize| ids[at].as_str().expect("an id");
        page.add(set(id(1), json!([]), &round.to_string()));
        page.add(insert(Some(id(0)), &format!("[{round}]")));
        rows[1] = round.to_string();
        rows.insert(1, format!("[{round}]"));
        if round % 3 == 2 {
            page.add(delete(id(2)));
            rows.remove(3);
        }
        page.save();
        assert_eq!(
            read(&server.path("a.jsonl")),
            rows.iter()
                .map(|row| format!("{row}\n"))
                .collect::<String>()
        );
        assert_eq!(page.texts(), rows);
        assert_eq!(names(&server), ["a.jsonl"]);
        // The old one stays for a while, and nothing else does.
        wait_until("the last look", || clock.is_awaited());
        assert_eq!(handles.free(), 2);
        clock.advance(Duration::from_secs(10));
        wait_until("the end of the old file", || handles.free() == 3);
    }
}

#[test]
fn without_a_handle_nothing_is_written() {
    let handles = Handles::new(1);
    let server = server(Hooks {
        handles: Some(handles),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n");
    page.add(set("0", json!([]), "2"));
    assert_eq!(code(&page.not_saved()), "read_failed");
    assert_eq!(read(&server.path("a.jsonl")), "1\n");
    assert_eq!(page.texts(), ["2"]);
}

#[test]
fn a_failed_look_after_the_rename() {
    for (faults, stays_open) in [(1, true), (2, false)] {
        let left = Arc::new(AtomicUsize::new(0));
        let server = server(Hooks {
            saved_faults: Some(Arc::clone(&left)),
            ..Hooks::default()
        });
        let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
        let mut other = page.beside(&server);
        page.add(set("0", json!([]), "3"));
        page.forget();
        other.forget();
        left.store(faults, Ordering::SeqCst);
        let id = page.send_save();
        let answer = page.tab.answer(id);
        assert_eq!(left.load(Ordering::SeqCst), 0);
        assert_eq!(read(&server.path("a.jsonl")), "3\n2\n");
        for page in [&mut page, &mut other] {
            assert_eq!(page.end_of_save().get("failed"), None);
        }
        let files = other.tab.event("files.updated")["files"].clone();
        if stays_open {
            assert_eq!(answer.get("ev"), None, "{answer}");
            assert_eq!(files[0]["pending"], 0);
            assert_eq!(page.list()["changes"], json!([]));
            assert_eq!(page.texts(), ["3", "2"]);
            page.view(json!([]));
            page.add(set("0", json!([]), "4"));
            page.save();
            assert_eq!(read(&server.path("a.jsonl")), "4\n2\n");
        } else {
            // Its changes are in the file and must not come back.
            assert_eq!(code(&answer), "internal");
            assert_eq!(files, json!([]));
            assert_eq!(
                code(&page.failure("change.list", page.of_file())),
                "not_open"
            );
            let path = server.path("a.jsonl");
            let mut again = Page::open(&server, &path.to_string_lossy());
            assert_eq!(again.texts(), ["3", "2"]);
        }
    }
}

#[test]
fn a_save_goes_on_without_its_tab() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let server = server(Hooks {
        save_watch: held_at(SaveStep::Write(0), &gate),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n");
    let mut other = page.beside(&server);
    page.add(set("0", json!([]), "2"));
    page.send_save();
    wait_until("the save", || gate.waiting() == 1);
    drop(page);
    wait_until("the end of the tab", || {
        bigjson::server::testing::tabs(server.running()) == 1
    });
    gate.open();
    assert_eq!(other.end_of_save().get("failed"), None);
    assert_eq!(read(&server.path("a.jsonl")), "2\n");
    assert_eq!(other.texts(), ["2"]);
}

#[test]
fn a_save_of_nothing() {
    let server = server(Hooks {
        save_watch: watch(|step| panic!("{step:?} is told")),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    let mut other = page.beside(&server);
    // Taken back, so nothing is left to save.
    page.add(set("0", json!([]), "3"));
    page.tab.ask("change.undo", page.of_file());
    let view = page.view(json!([]));
    let hint = json!({ "view": view["id"], "anchor": "2", "keep": ["0", "2", "no id"] });
    page.tab.ask("view.hint", hint);
    page.forget();
    other.forget();
    let answer = page.save();
    assert_eq!(answer["file"]["size"], 4);
    let anchors = answer["anchors"].as_array().expect("a list");
    assert_eq!(anchors.len(), 2);
    assert_eq!(
        anchors[0],
        json!({ "view": view["id"], "container": [], "anchor": "2",
        "ids": { "0": "0", "2": "2" } })
    );
    assert_eq!(page.end_of_save()["anchors"], answer["anchors"]);
    assert_eq!(
        other.end_of_save()["anchors"].as_array().map(Vec::len),
        Some(1)
    );
    // For the pages it ends as every other save.
    let window = json!({ "view": view["id"], "from": { "fraction": 0 }, "dir": 1, "count": 1, "inclusive": true });
    assert_eq!(page.tab.refused("view.window", window), "not_open");
    // The changes can be made again.
    page.tab.ask("change.redo", page.of_file());
    assert_eq!(page.texts(), ["3", "2"]);
}

#[test]
fn a_disk_that_hangs() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let place = Place::new();
    place.write("b.jsonl", "1\n");
    let server = place.start_with(
        &[],
        quiet(Hooks {
            save_watch: held_at(SaveStep::Rename, &gate),
            ..Hooks::default()
        }),
    );
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(10));
    let mut other = page.beside(&server);
    let shown = other.view(json!([]));
    page.add(set("0", json!(["n"]), "100"));
    let id = page.send_save();
    wait_until("the rename", || gate.waiting() == 1);
    // Another tab wants to go to another session. That waits for the save.
    let mut leaving = server.tab();
    let switch = leaving.send("session.create", json!({ "name": "s", "files": "current" }));
    wait_until("the switch", || {
        bigjson::server::testing::switching(server.running()) == 1
    });
    std::thread::sleep(Duration::from_millis(50));
    // Nobody else waits, however many there are.
    let mut others: Vec<Page> = (0..20)
        .map(|at| Page::new(&server, &format!("c{at}.jsonl"), "1\n"))
        .collect();
    for other in &mut others {
        other.add(set("0", json!([]), "2"));
        assert_eq!(other.texts(), ["2"]);
        let drop = json!({ "file": other.file["id"], "drop": 1 });
        other.tab.ask("file.close", drop);
    }
    for page in [&mut page, &mut other] {
        assert_eq!(code(&page.failure("file.close", page.of_file())), "saving");
        assert_eq!(code(&page.not_saved()), "saving");
    }
    let mut last = Page::open(&server, &server.path("b.jsonl").to_string_lossy());
    assert_eq!(last.texts(), ["1"]);
    assert_eq!(other.rows(&shown).len(), 10);
    let filter = other.tab.filter(&page.file, "n > 5");
    assert_eq!(other.tab.counted(&filter)["matched"], 6);
    gate.open();
    assert_eq!(page.tab.answer(id).get("ev"), None);
    assert_eq!(leaving.answer(switch).get("ev"), None);
    assert!(read(&server.path("a.jsonl")).starts_with("{\"n\":100}\n"));
}

#[test]
fn windows_says_no() {
    let server = server(Hooks {
        save_is_tried: Some(false),
        save_watch: watch(|step| panic!("{step:?} is told")),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n");
    page.add(set("0", json!([]), "2"));
    let error = page.not_saved();
    assert_eq!(
        (code(&error), &error["message"]),
        ("cannot_replace", &json!(saving::NEVER_TRIED.as_str()))
    );
    assert_eq!(page.texts(), ["2"]);
    assert_eq!(read(&server.path("a.jsonl")), "1\n");
}
