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
    /// Whether a save that was refused was told as one that runs.
    was_told: bool,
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
        let mut page = Self {
            tab,
            file,
            was_told: false,
        };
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
            was_told: false,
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

    /// Waits for what the server is just telling, and forgets it. An answer and the events that
    /// belong to it come in one go, and this question cannot come between.
    fn forget(&mut self) {
        let no_view = json!({ "view": 1_000_000 });
        assert_eq!(self.tab.refused("view.close", no_view), "not_open");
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

    /// Saves. A document is indexed again after that, and a list in it can be opened only then,
    /// so this waits for it.
    fn save(&mut self) -> Value {
        let answer = self.tab.ask("save", self.of_file());
        self.wait_for_index();
        answer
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
            if last["end"] == "end" || rows.is_empty() {
                return rows;
            }
            from = json!({ "id": rows.last().expect("there are more")["id"] });
        }
    }

    /// The last count of a view on a very large file. On a busy machine a debug build can take
    /// longer than others wait until there is any news of it.
    #[cfg(target_os = "linux")]
    fn counted_at_last(&mut self, view: &Value) -> Value {
        let until = std::time::Instant::now() + 15 * support::PATIENCE;
        let is_last = |message: &Value| {
            message["ev"] == "view.count"
                && message["view"] == view["id"]
                && message["done"] == true
        };
        loop {
            if let Some(at) = self.tab.waiting.iter().position(is_last) {
                return self.tab.waiting.remove(at).expect("it was just there");
            }
            assert!(std::time::Instant::now() < until, "no last count in time");
            self.tab.listen(Duration::from_millis(20));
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
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let server = server(Hooks {
        save_watch: held_at(SaveStep::Create, &gate),
        // It stands still: a slow machine tells no step between.
        clock: Some(Clock::new()),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "{\"n\":1}\n{\"n\":2}\n");
    let mut other = page.beside(&server);
    page.add(set("8", json!(["n"]), "22"));
    other.forget();
    page.forget();
    let id = page.send_save();
    // Before it writes, every tab hears of it and can say where it is.
    let begin = json!({ "ev": "save.progress", "file": page.file["id"], "written": 0,
        "total": 17, "done": false });
    for page in [&mut page, &mut other] {
        assert_eq!(page.tab.event("save.progress"), begin);
    }
    gate.open();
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

    // The answer, the end and the list, in one go.
    page.tab.ask("fs.recent", json!({}));
    let events = |page: &mut Page| -> Vec<Value> {
        page.tab.ask("hello", json!({}));
        let all = page.tab.waiting.drain(..);
        let is_other =
            |event: &Value| event["ev"] == "index.progress" || event["ev"] == "profile.ready";
        all.filter(|event| !is_other(event)).collect()
    };
    for (page, is_asker) in [(&mut page, true), (&mut other, false)] {
        let events = events(page);
        let end = &events[..];
        assert_eq!(end.len(), 2, "{events:?}");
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
    leaving.settle();
    let is_there = |message: &Value| message["re"] == switch;
    assert!(!leaving.waiting.iter().any(is_there), "it did not wait");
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

// ------------------------------------------------------------------ the places

/// Numbers without any order, the same ones in each run.
struct Chance(u64);

impl Chance {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % below.max(1) as u64) as usize
    }
}

/// A record on the screen. No two have the same number, but for empty lines.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    id: String,
    n: u64,
    is_deleted: bool,
    is_new: bool,
}

/// Where the records of a test lie.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Lines,
    /// With `\r\n`, a byte-order mark and no end of the last line.
    OddLines,
    /// With empty lines at the start, in the middle and at the end: each is a record.
    Gaps,
    /// With `\r\n`, and an empty line before the last one, which has no end.
    OddGaps,
    Array,
    Pretty,
    Object,
    /// In a line among others.
    InLine,
    /// In a member of a document.
    InDocument,
}

const SHAPES: [Shape; 9] = [
    Shape::Lines,
    Shape::OddLines,
    Shape::Gaps,
    Shape::OddGaps,
    Shape::Array,
    Shape::Pretty,
    Shape::Object,
    Shape::InLine,
    Shape::InDocument,
];

impl Shape {
    fn name(self) -> &'static str {
        match self {
            Self::Lines | Self::OddLines | Self::Gaps | Self::OddGaps | Self::InLine => "a.jsonl",
            _ => "a.json",
        }
    }

    fn content(self, count: u64) -> String {
        let all = |between: &str| {
            let rows: Vec<String> = (1..=count).map(|n| format!("{{\"n\":{n}}}")).collect();
            rows.join(between)
        };
        match self {
            Self::Lines => format!("{}\n", all("\n")),
            Self::OddLines => format!("\u{feff}{}", all("\r\n")),
            Self::Gaps => format!("\n\n{}\n\n\n", all("\n\n")),
            Self::OddGaps => {
                let rows = (1..=count).map(|n| {
                    // None, one or two of them before each.
                    let gaps = "\r\n".repeat((n % 3) as usize);
                    format!("{gaps}{{\"n\":{n}}}")
                });
                rows.collect::<Vec<_>>().join("\r\n")
            }
            Self::Array => format!("[{}]", all(",")),
            Self::Pretty => format!("[\n  {}\n]\n", all(",\n  ")),
            Self::Object => {
                let rows = (1..=count).map(|n| format!("\"k{n}\": {{\"n\":{n}}}"));
                format!("{{{}}}", rows.collect::<Vec<_>>().join(", "))
            }
            Self::InLine => {
                format!(
                    "[0]\n[0,0]\n{{\"a\":0,\"items\":[{}]}}\n[0,0,0]\n",
                    all(", ")
                )
            }
            Self::InDocument => format!("{{\"a\":[0],\"items\":[{}],\"b\":0}}", all(",")),
        }
    }

    /// The way to the records in a file with this content.
    fn container(self, content: &str) -> Value {
        match self {
            Self::InLine => {
                let at = content.find("{\"a\"").expect("it is there");
                json!([at.to_string(), "items"])
            }
            Self::InDocument => {
                json!([content.find("\"items\"").expect("it is there").to_string()])
            }
            _ => json!([]),
        }
    }

    /// Changes something beside the records. Whether their list is gone by it.
    fn change_around(self, page: &mut Page, container: &Value, chance: &mut Chance) -> bool {
        match (self, chance.next(8)) {
            (Self::InLine, 0) => {
                page.add(insert(None, "[1,2,3]"));
            }
            (Self::InLine, 1) => {
                // The first line, whatever it is.
                let view = page.view(json!([]));
                let first = page.rows(&view)[0].clone();
                let is_there = first["id"] != container[0] && first["state"] != "deleted";
                if is_there {
                    page.add(delete(first["id"].as_str().expect("an id")));
                }
            }
            (Self::InLine, 2) => {
                let id = container[0].as_str().expect("an id");
                page.add(set(id, json!(["a"]), &chance.next(100_000).to_string()));
            }
            (Self::InLine | Self::InDocument, 3) if chance.next(3) == 0 => {
                page.add(delete(container[0].as_str().expect("an id")));
                return true;
            }
            _ => {}
        }
        false
    }
}

struct Model {
    rows: Vec<Row>,
    last: u64,
}

impl Model {
    fn new(count: u64, rows: &[Value]) -> Self {
        let rows = rows.iter().map(|row| Row {
            id: row["id"].as_str().expect("an id").to_owned(),
            n: number_in(row),
            is_deleted: false,
            is_new: false,
        });
        Self {
            rows: rows.collect(),
            last: count,
        }
    }

    fn alive(&self) -> Vec<usize> {
        let is_alive = |at: &usize| !self.rows[*at].is_deleted;
        (0..self.rows.len()).filter(is_alive).collect()
    }

    fn step(&mut self, page: &mut Page, shape: Shape, container: &Value, chance: &mut Chance) {
        let alive = self.alive();
        let Some(&at) = alive.get(chance.next(alive.len())) else {
            return;
        };
        let id = self.rows[at].id.clone();
        self.last += 1;
        let new = self.last;
        // As long as the old one, or not.
        let text = format!("{{\"n\":{new}}}{}", " ".repeat(chance.next(3)));
        let is_empty = self.rows[at].n == 0;
        match chance.next(9) {
            // Only as a whole can an empty line get a value.
            0..=1 if !is_empty => {
                page.add(set_in(
                    container.clone(),
                    &id,
                    json!(["n"]),
                    &new.to_string(),
                ));
                self.rows[at].n = new;
            }
            0..=2 => {
                page.add(
                    json!({ "kind": "replace", "container": container, "id": id, "text": text }),
                );
                self.rows[at].n = new;
            }
            3..=4 if shape != Shape::Object => {
                let is_top = chance.next(5) == 0;
                let after = (!is_top).then_some(id);
                let answer = page.add(json!({ "kind": "insert", "container": container,
                    "after": after, "text": text }));
                let row = Row {
                    id: answer["id"].as_str().expect("an id").to_owned(),
                    n: new,
                    is_deleted: false,
                    is_new: true,
                };
                self.rows.insert(if is_top { 0 } else { at + 1 }, row);
            }
            3..=4 => {
                page.add(
                    json!({ "kind": "rename", "container": container, "id": id, "path": [],
                    "to": format!("k{new}") }),
                );
            }
            5..=6 => {
                page.add(json!({ "kind": "delete", "container": container, "id": id }));
                self.delete(|row| row.id == id);
            }
            7 => {
                // Many side by side, or nearly.
                let most = self.rows[at].n.max(1);
                let view =
                    page.tab
                        .filter_in(&page.file, container.clone(), &format!("n <= {most}"));
                page.tab.counted(&view);
                page.add(
                    json!({ "kind": "bulk", "view": view["id"], "action": { "op": "delete" } }),
                );
                self.delete(|row| (1..=most).contains(&row.n));
            }
            _ => {
                let view = page.tab.filter_in(&page.file, container.clone(), "n > 0");
                page.tab.counted(&view);
                let action = json!({ "op": "set", "path": "more", "text": format!("[{new}]") });
                page.add(json!({ "kind": "bulk", "view": view["id"], "action": action }));
            }
        }
    }

    fn delete(&mut self, which: impl Fn(&Row) -> bool) {
        // A new one was in no file, so nothing of it stays.
        self.rows.retain(|row| !(row.is_new && which(row)));
        for row in &mut self.rows {
            row.is_deleted |= which(row);
        }
    }

    /// To which of the records that are left a tab comes that was at one of these.
    fn beside(&self, at: usize) -> Option<usize> {
        let is_left = |at: &usize| !self.rows[*at].is_deleted;
        let below = (at..self.rows.len()).find(is_left);
        let near = below.or_else(|| (0..at).rev().find(is_left));
        near.map(|near| (0..near).filter(is_left).count())
    }
}

/// 0 for an empty line. No other record has that.
fn number_in(row: &Value) -> u64 {
    let text = row["text"].as_str().expect("a text");
    if text.is_empty() {
        return 0;
    }
    let value: Value = serde_json::from_str(text).expect("JSON");
    value["n"].as_u64().expect("a number")
}

/// Random changes, and the places of three tabs after each save, against the new file.
#[test]
fn places_after_a_save_are_those_of_a_model() {
    let server = server(Hooks::default());
    // `BIGJSON_TEST_SEEDS=100..200` tries others.
    let seeds = std::env::var("BIGJSON_TEST_SEEDS").ok();
    let seeds = seeds.map(|seeds| {
        let (from, to) = seeds.split_once("..").expect("two numbers");
        let number = |text: &str| text.parse::<u64>().expect("a number");
        number(from)..number(to)
    });
    for seed in seeds.unwrap_or(0..6) {
        for shape in SHAPES {
            let name = format!("{seed}-{shape:?}/{}", shape.name());
            random_places(&server, &name, shape, seed);
        }
    }
}

fn random_places(server: &Server, name: &str, shape: Shape, seed: u64) {
    let mut chance = Chance(seed * 1_000 + shape as u64);
    let count = [1, 3, 30][chance.next(3)];
    let content = shape.content(count);
    let mut container = shape.container(&content);
    let mut page = Page::new(server, name, content);
    let first = page.view(container.clone());
    let mut model = Model::new(count, &page.rows(&first));
    for round in 0..3 {
        let what = format!("{shape:?}, seed {seed}, round {round}");
        let mut is_gone = false;
        for _ in 0..chance.next(9) + 1 {
            is_gone = shape.change_around(&mut page, &container, &mut chance);
            if is_gone {
                break;
            }
            model.step(&mut page, shape, &container, &mut chance);
        }
        let all: Vec<&str> = model.rows.iter().map(|row| &*row.id).collect();
        let mut views = Vec::new();
        for _ in 0..if is_gone { 0 } else { 4 } {
            let view = page.view(container.clone());
            let at = (!all.is_empty()).then(|| chance.next(all.len()));
            let hint = json!({ "view": view["id"], "anchor": at.map(|at| all[at]), "keep": all });
            page.tab.ask("view.hint", hint);
            views.push((view["id"].clone(), at));
        }
        let has_no_end = !read(&server.path(name)).ends_with('\n');
        let answer = page.save();
        let end = page.end_of_save();
        assert_eq!(end["anchors"], answer["anchors"], "{what}");
        let anchors = answer["anchors"].as_array().expect("a list").clone();
        if is_gone {
            let is_null = anchors
                .iter()
                .filter(|anchor| anchor["container"].is_null());
            assert!(is_null.count() > 0, "{what}: {anchors:?}");
            return;
        }
        let of = |view: &Value| {
            let mut anchors = anchors.iter();
            anchors
                .find(|anchor| anchor["view"] == *view)
                .expect("one for each view")
        };
        container = of(&views[0].0)["container"].clone();
        let new = read(&server.path(name));
        assert_eq!(container, shape.container(&new), "{what}");
        let view = page.view(container.clone());
        let rows = page.rows(&view);
        let last = model.rows.iter_mut().rfind(|row| !row.is_deleted);
        if let Some(last) = last.filter(|last| last.n == 0 && has_no_end) {
            // The line end behind the text before it is the last thing in the file now, and
            // behind that no line begins.
            last.is_deleted = true;
        }
        let left: Vec<&Row> = model.rows.iter().filter(|row| !row.is_deleted).collect();
        let numbers: Vec<u64> = rows.iter().map(number_in).collect();
        assert_eq!(
            numbers,
            left.iter().map(|row| row.n).collect::<Vec<_>>(),
            "{what}: {new}"
        );
        let ids: serde_json::Map<String, Value> = left
            .iter()
            .zip(&rows)
            .map(|(row, new)| (row.id.clone(), new["id"].clone()))
            .collect();
        for (view, at) in &views {
            let anchor = of(view);
            assert_eq!(anchor["ids"], Value::Object(ids.clone()), "{what}: {new}");
            let near = at.and_then(|at| model.beside(at));
            assert_eq!(
                anchor["anchor"],
                near.map_or(Value::Null, |near| rows[near]["id"].clone()),
                "{what}: at {at:?} of {:?}: {new}",
                model.rows
            );
        }
        model.rows = left
            .iter()
            .zip(&rows)
            .map(|(row, new)| Row {
                id: new["id"].as_str().expect("an id").to_owned(),
                is_new: false,
                ..Row::clone(row)
            })
            .collect();
    }
}

#[test]
fn anchors_find_the_same_record() {
    let server = server(Hooks::default());
    let content: String = (0..1_100)
        .map(|n| format!("{{\"n\":{n},\"items\":[{n},1]}}\n"))
        .collect();
    let mut page = Page::new(&server, "a.jsonl", &content);
    let top = page.view(json!([]));
    let ids: Vec<String> = page
        .rows(&top)
        .iter()
        .map(|row| row["id"].as_str().expect("an id").to_owned())
        .collect();
    let in_line = |at: usize| json!([ids[at], "items"]);
    let (kept, changed, gone) = (in_line(700), in_line(800), in_line(900));
    let lists = [&kept, &changed, &gone].map(|list| page.view(list.clone()));
    let item = page.rows(&lists[0])[1]["id"].clone();
    page.tab.ask(
        "view.hint",
        json!({ "view": lists[0]["id"], "anchor": item, "keep": [item] }),
    );
    let in_gone = page.rows(&lists[2])[0]["id"].clone();
    let hint = json!({ "view": lists[2]["id"], "anchor": in_gone, "keep": [ids[3]] });
    page.tab.ask("view.hint", hint);
    // Before it, inside of it, and the record itself.
    page.add(insert(None, "0"));
    page.add(delete(&ids[1]));
    page.add(set(&ids[2], json!(["n"]), "\"longer than before\""));
    page.add(json!({ "kind": "rename", "container": [], "id": ids[800], "path": ["items"], "to": "list" }));
    page.add(set(&ids[900], json!(["items"]), "null"));
    page.add(delete(&ids[500]));
    let mut keep = ids[100..1_099].to_vec();
    // One that nobody can have.
    keep.push("+".into());
    assert_eq!(keep.len(), 1_000);
    page.tab.ask(
        "view.hint",
        json!({ "view": top["id"], "anchor": ids[500], "keep": keep }),
    );
    let answer = page.save();
    let of = |view: &Value| {
        let mut anchors = answer["anchors"].as_array().expect("a list").iter();
        anchors
            .find(|anchor| anchor["view"] == view["id"])
            .expect("one for each view")
    };
    let view = page.view(json!([]));
    let rows = page.rows(&view);
    let new_id = |n: usize| {
        let row = rows.iter().find(|row| {
            row["text"]
                .as_str()
                .is_some_and(|text| text.starts_with(&format!("{{\"n\":{n},")))
        });
        row.expect("it is there")["id"].clone()
    };
    let shown = of(&top);
    assert_eq!(shown["anchor"], new_id(501));
    let new = shown["ids"].as_object().expect("an object");
    assert_eq!(new.len(), 998);
    for at in (100..1_099).filter(|at| *at != 500) {
        assert_eq!(new[&ids[at]], new_id(at));
    }
    let shown = of(&lists[0]);
    assert_eq!(shown["container"], json!([new_id(700), "items"]));
    let list = page.view(shown["container"].clone());
    let row = page.rows(&list)[1]["id"].clone();
    assert_eq!(
        (&shown["anchor"], &shown["ids"]),
        (&row, &json!({ item.as_str().expect("an id"): row }))
    );
    assert_eq!(of(&lists[1])["container"], json!([new_id(800), "list"]));
    assert_eq!(
        *of(&lists[2]),
        json!({ "view": lists[2]["id"], "container": null, "anchor": null, "ids": {} })
    );
}

/// An empty line is a record, and its change takes the place of no byte.
#[test]
fn empty_lines_keep_their_places() {
    let replace = |id: &str, text: &str| json!({ "kind": "replace", "container": [], "id": id, "text": text });
    // The file, the changes, the new file, and where each old record is.
    type Case<'a> = (&'a str, Vec<Value>, &'a str, &'a [(&'a str, &'a str)]);
    let cases: Vec<Case<'_>> = vec![
        (
            "1\n\n3\n",
            vec![replace("2", "22")],
            "1\n22\n3\n",
            &[("0", "0"), ("2", "2"), ("3", "5")],
        ),
        (
            "1\n\n3\n",
            vec![insert(Some("2"), "22")],
            "1\n\n22\n3\n",
            &[("0", "0"), ("2", "2"), ("3", "6")],
        ),
        (
            "1\n\n3\n",
            vec![insert(Some("0"), "22")],
            "1\n22\n\n3\n",
            &[("0", "0"), ("2", "5"), ("3", "6")],
        ),
        // One before it, a new text, and one behind it.
        (
            "\n2\n",
            vec![insert(None, "11")],
            "11\n\n2\n",
            &[("0", "3"), ("1", "4")],
        ),
        (
            "\n2\n",
            vec![insert(None, "11"), replace("0", "5")],
            "11\n5\n2\n",
            &[("0", "3"), ("1", "5")],
        ),
        (
            "\n2\n",
            vec![
                insert(None, "11"),
                insert(Some("0"), "6"),
                replace("0", "5"),
            ],
            "11\n5\n6\n2\n",
            &[("0", "3"), ("1", "7")],
        ),
        (
            "\n2\n",
            vec![insert(None, "11"), insert(Some("0"), "6")],
            "11\n\n6\n2\n",
            &[("0", "3"), ("1", "6")],
        ),
        // Several in a row.
        (
            "\n\n\n",
            vec![replace("1", "7")],
            "\n7\n\n",
            &[("0", "0"), ("1", "1"), ("2", "3")],
        ),
        (
            "\n\n\n",
            vec![replace("0", "7"), replace("1", "8"), replace("2", "9")],
            "7\n8\n9\n",
            &[("0", "0"), ("1", "2"), ("2", "4")],
        ),
        (
            "\n\n\n",
            vec![delete("1"), insert(Some("0"), "8")],
            "\n8\n\n",
            &[("0", "0"), ("2", "3")],
        ),
        // At the very end.
        (
            "1\n\n",
            vec![replace("2", "22")],
            "1\n22\n",
            &[("0", "0"), ("2", "2")],
        ),
        (
            "1\n\n",
            vec![insert(Some("2"), "3")],
            "1\n\n3\n",
            &[("0", "0"), ("2", "2")],
        ),
        (
            "1\n\n3",
            vec![insert(Some("2"), "22"), replace("2", "4")],
            "1\n4\n22\n3",
            &[("0", "0"), ("2", "2"), ("3", "7")],
        ),
        // Behind the text before it no line begins any more.
        ("1\n\n3", vec![delete("3")], "1\n", &[("0", "0")]),
        // Other line ends.
        (
            "1\r\n\r\n3\r\n",
            vec![replace("3", "22")],
            "1\r\n22\r\n3\r\n",
            &[("0", "0"), ("3", "3"), ("5", "7")],
        ),
        (
            "1\r\n\r\n3\r\n",
            vec![insert(Some("3"), "22")],
            "1\r\n\r\n22\r\n3\r\n",
            &[("0", "0"), ("3", "3"), ("5", "9")],
        ),
    ];
    let server = server(Hooks::default());
    for (at, (old, changes, new, places)) in cases.into_iter().enumerate() {
        let name = format!("{at}.jsonl");
        let mut page = Page::new(&server, &name, old);
        let view = page.view(json!([]));
        let ids: Vec<Value> = page
            .rows(&view)
            .iter()
            .map(|row| row["id"].clone())
            .collect();
        for change in &changes {
            page.add(change.clone());
        }
        // Each of them once at the top.
        let views: Vec<Value> = ids
            .iter()
            .map(|id| {
                let view = page.view(json!([]));
                let hint = json!({ "view": view["id"], "anchor": id, "keep": ids });
                page.tab.ask("view.hint", hint);
                view
            })
            .collect();
        let answer = page.save();
        assert_eq!(read(&server.path(&name)), new, "{old:?} with {changes:?}");
        let view = page.view(json!([]));
        let rows = page.rows(&view);
        let places: serde_json::Map<String, Value> = places
            .iter()
            .map(|&(old, new)| (old.to_owned(), new.into()))
            .collect();
        for (_, new) in &places {
            assert!(
                rows.iter().any(|row| row["id"] == *new),
                "{old:?}: no record at {new}"
            );
        }
        for (view, id) in views.iter().zip(&ids) {
            let anchors = answer["anchors"].as_array().expect("a list");
            let anchor = anchors.iter().find(|anchor| anchor["view"] == view["id"]);
            let anchor = anchor.expect("one for each view");
            assert_eq!(
                anchor["ids"],
                Value::Object(places.clone()),
                "{old:?} with {changes:?}"
            );
            if let Some(place) = places.get(id.as_str().expect("an id")) {
                assert_eq!(anchor["anchor"], *place, "{old:?} with {changes:?}");
            }
        }
    }
}

/// When the last line has no end and goes, the line end before it goes, too. An empty line before
/// it is none then, though nobody has deleted it.
#[test]
fn a_tab_at_the_end_comes_to_what_is_above() {
    let replace = |id: &str, text: &str| json!({ "kind": "replace", "container": [], "id": id, "text": text });
    // The file, the changes, the new file, and where a tab is that was at an old record.
    type Case<'a> = (&'a str, Vec<Value>, &'a str, &'a [(&'a str, &'a str)]);
    let cases: Vec<Case<'_>> = vec![
        // Two changes that lie side by side.
        (
            "1\r\n2\r\n\r\n4",
            vec![delete("3"), delete("8")],
            "1\r\n",
            &[("0", "0"), ("3", "0"), ("6", "0"), ("8", "0")],
        ),
        // A new record between them and the one above.
        (
            "1\n\n\n4",
            vec![insert(Some("2"), "8"), delete("4")],
            "1\n\n8\n",
            &[("0", "0"), ("2", "2"), ("3", "3"), ("4", "3")],
        ),
        (
            "\n2",
            vec![insert(None, "8"), delete("1")],
            "8\n",
            &[("0", "0"), ("1", "0")],
        ),
        // A new record that stands further up is not the nearest one.
        (
            "1\n2\n3",
            vec![insert(Some("0"), "8"), delete("4")],
            "1\n8\n2",
            &[("0", "0"), ("2", "4"), ("4", "4")],
        ),
        // One that came with the change before.
        (
            "1\n2\n\n4",
            vec![insert(Some("2"), "8"), delete("2"), delete("5")],
            "1\n8\n",
            &[("0", "0"), ("2", "2"), ("4", "2"), ("5", "2")],
        ),
        // The empty line has got a text.
        (
            "1\n\n3",
            vec![replace("2", "5"), delete("3")],
            "1\n5",
            &[("0", "0"), ("2", "2"), ("3", "2")],
        ),
        ("\n2", vec![delete("1")], "", &[("0", ""), ("1", "")]),
    ];
    let server = server(Hooks::default());
    for (at, (old, changes, new, places)) in cases.into_iter().enumerate() {
        let name = format!("{at}.jsonl");
        let mut page = Page::new(&server, &name, old);
        changes.iter().for_each(|change| {
            page.add(change.clone());
        });
        let views: Vec<Value> = places
            .iter()
            .map(|(id, _)| {
                let view = page.view(json!([]));
                let hint = json!({ "view": view["id"], "anchor": id, "keep": [] });
                page.tab.ask("view.hint", hint);
                view
            })
            .collect();
        let answer = page.save();
        assert_eq!(read(&server.path(&name)), new, "{old:?} with {changes:?}");
        for (view, (id, place)) in views.iter().zip(places) {
            let anchors = answer["anchors"].as_array().expect("a list");
            let anchor = anchors.iter().find(|anchor| anchor["view"] == view["id"]);
            let place = (!place.is_empty()).then_some(place);
            assert_eq!(
                anchor.expect("one for each view")["anchor"],
                json!(place),
                "{old:?} with {changes:?}, at {id}"
            );
        }
    }
}

/// The other tabs say where they are when they hear of the save, and the user goes on.
#[test]
fn a_hint_during_a_save_counts() {
    for step in [SaveStep::Sync, SaveStep::Rename] {
        let gate = Gate::new();
        let _open = OpenAtEnd(gate.clone());
        let server = server(Hooks {
            save_watch: held_at(step, &gate),
            ..Hooks::default()
        });
        let mut page = Page::new(&server, "a.jsonl", "1\n2\n3\n4\n");
        let mut other = page.beside(&server);
        let old = other.view(json!([]));
        other.tab.ask(
            "view.hint",
            json!({ "view": old["id"], "anchor": "2", "keep": ["2"] }),
        );
        page.add(set("0", json!([]), "111"));
        page.add(delete("4"));
        let id = page.send_save();
        wait_until("the save", || gate.waiting() == 1);
        other.tab.ask(
            "view.hint",
            json!({ "view": old["id"], "anchor": "4", "keep": ["0", "4", "6"] }),
        );
        let new = other.view(json!([]));
        other.tab.ask(
            "view.hint",
            json!({ "view": new["id"], "anchor": "2", "keep": [] }),
        );
        gate.open();
        page.tab.answer(id);
        let mut anchors = other.end_of_save()["anchors"]
            .as_array()
            .expect("a list")
            .clone();
        anchors.retain(|anchor| [&old["id"], &new["id"]].contains(&&anchor["view"]));
        assert_eq!(
            anchors,
            [
                json!({ "view": new["id"], "container": [], "anchor": "4", "ids": {} }),
                json!({ "view": old["id"], "container": [], "anchor": "6", "ids": { "0": "0", "6": "6" } }),
            ],
            "{step:?}"
        );
    }
}

#[test]
fn stages_follow_a_save() {
    let content = "{\"a\":[1,2],\"b\":[3],\"c\":[4],\"d\":0}";
    for args in [&[][..], &["--session", "s"]] {
        let hooks = support::indexes::any_size(quiet(Hooks::default()));
        let place = Place::new();
        let path = place.write("a.json", content);
        let server = place.start_with(args, hooks);
        let mut page = Page::open(&server, &path);
        let member = |content: &str, name: &str| {
            let at = content.find(&format!("\"{name}\"")).expect("it is there");
            json!([at.to_string()])
        };
        let get = |page: &mut Page, container: Value| -> Vec<String> {
            let fields = json!({ "file": page.file["id"], "container": container });
            let stages = page.tab.ask("stages.get", fields)["stages"].take();
            let texts = stages.as_array().expect("a list").iter();
            texts
                .map(|stage| stage["text"].as_str().expect("a text").to_owned())
                .collect()
        };
        for (name, text) in [
            ("a", "$bytes > 1"),
            ("b", "$bytes > 2"),
            ("c", "$bytes > 3"),
        ] {
            let fields = json!({ "file": page.file["id"], "container": member(content, name),
                "change": { "kind": "add", "text": text } });
            page.tab.ask("stages.change", fields);
        }
        page.add(set(
            member(content, "a")[0].as_str().expect("an id"),
            json!([0]),
            "1000",
        ));
        page.add(json!({ "kind": "rename", "container": [], "id": member(content, "b")[0], "path": [], "to": "bb" }));
        page.add(delete(member(content, "c")[0].as_str().expect("an id")));
        if !args.is_empty() {
            let places: Vec<Value> = ["a", "b", "c"]
                .map(|name| {
                    json!({ "file": path, "container": member(content, name), "fraction": 0.5,
                        "anchor": { "id": "6", "line": 0, "px": 0 } })
                })
                .into();
            let view = json!({ "active": path, "places": places });
            page.tab.ask("session.save", json!({ "view": view }));
        }
        page.save();
        let new = read(&server.path("a.json"));
        assert_eq!(new, "{\"a\":[1000,2],\"bb\":[3],\"d\":0}");
        assert_eq!(
            get(&mut page, member(&new, "a")),
            ["$bytes > 1"],
            "{args:?}"
        );
        assert_eq!(
            get(&mut page, member(&new, "bb")),
            ["$bytes > 2"],
            "{args:?}"
        );
        let old = member(content, "c");
        assert!(get(&mut page, old).is_empty(), "{args:?}");
        if args.is_empty() {
            continue;
        }
        // What the session has on the disk is the same.
        drop(page);
        let place = server.stop();
        let places = support::session::state(&place)["view"]["places"].take();
        let places = places.as_array().expect("a list").iter();
        let places: Vec<_> = places
            .map(|place| {
                assert_eq!(
                    (&place["fraction"], place.get("anchor")),
                    (&json!(0.5), None)
                );
                place["container"].clone()
            })
            .collect();
        assert_eq!(places, [member(&new, "a"), member(&new, "bb")]);
        let server = place.start_with(args, support::indexes::any_size(quiet(Hooks::default())));
        let (tab, hello) = server.greeted_tab();
        let mut page = Page {
            tab,
            file: hello["files"][0].clone(),
            was_told: false,
        };
        page.wait_for_index();
        // Nobody has asked for them yet, so only the session knows them.
        page.view(json!([]));
        page.add(insert_member_value(&member(&new, "d")));
        page.save();
        let new = read(&server.path("a.json"));
        assert_eq!(new, "{\"a\":[1000,2],\"bb\":[3],\"d\":\"new\"}");
        assert_eq!(get(&mut page, member(&new, "a")), ["$bytes > 1"]);
        assert_eq!(get(&mut page, member(&new, "bb")), ["$bytes > 2"]);
    }
}

fn insert_member_value(member: &Value) -> Value {
    set(member[0].as_str().expect("an id"), json!([]), "\"new\"")
}

/// Gives the new file the time of the old one before anybody looks at it.
fn with_time_of(path: &Arc<Mutex<Option<std::path::PathBuf>>>) -> Option<Arc<dyn SaveWatch>> {
    let path = Arc::clone(path);
    watch(move |step| {
        if step == SaveStep::Reopen {
            let path = path.lock().expect("no panic").clone();
            let path = path.expect("it is known");
            let time = fs::metadata(&path)?.modified()?;
            let entries = fs::read_dir(path.parent().expect("a folder"))?.flatten();
            let mut names = entries.map(|entry| entry.path());
            let new = names.find(|path| path.extension().is_some_and(|end| end == "tmp"));
            let new = new.expect("it is there");
            fs::OpenOptions::new()
                .write(true)
                .open(new)?
                .set_modified(time)?;
        }
        Ok(())
    })
}

/// Two states of a file that have the same size, time and ends, and one that looks as if the
/// file had only grown. What is kept in the session is about the old one.
#[test]
fn an_index_of_the_old_file_is_not_believed() {
    const RECORDS: usize = 20_000;
    let record = |n: usize| format!("{{\"n\":{},\"pad\":\"{}\"}}", 10_000 + n, "-".repeat(100));
    let width = record(0).len() + 1;
    for (name, grows) in [("a.json", false), ("a.jsonl", false), ("a.jsonl", true)] {
        let is_lines = name.ends_with('l');
        let path = Arc::default();
        let hooks = support::indexes::any_size(quiet(Hooks {
            save_watch: with_time_of(&path),
            ..Hooks::default()
        }));
        let all: Vec<String> = (0..RECORDS).map(record).collect();
        let content = if is_lines {
            format!("{}\n", all.join("\n"))
        } else {
            format!("[{}]", all.join(","))
        };
        let place = Place::new();
        let shown = place.write(name, &content);
        let server = place.start_with(&["--session", "s"], hooks.clone());
        *path.lock().expect("no panic") = Some(server.path(name));
        let mut page = Page::open(&server, &shown);
        support::indexes::index(&mut page.tab, &page.file, &["n"]);
        // One record of the middle gets longer and one shorter, so all between them move.
        let id = |at: usize| (at * width + usize::from(!is_lines)).to_string();
        page.add(set(
            &id(8_000),
            json!(["pad"]),
            &format!("\"{}\"", "+".repeat(150)),
        ));
        page.add(set(
            &id(12_000),
            json!(["pad"]),
            &format!("\"{}\"", "+".repeat(50)),
        ));
        if grows {
            page.add(insert(Some(&id(RECORDS - 1)), "{\"n\":77777}"));
        }
        let answer = page.save();
        assert_eq!(answer["file"]["size"] == content.len(), !grows);
        if is_lines {
            let count = RECORDS + usize::from(grows);
            assert_eq!(answer["file"]["records"], json!(count), "{grows}");
        }
        let look = |tab: &mut Tab, file: &Value| {
            let view = tab.view(file);
            for at in [9_000, 11_999, 15_000] {
                let window = tab.window(&view, json!({ "number": at + 1 }), 1, 1);
                assert_eq!(window["records"][0]["text"], record(at), "{name}, {grows}");
            }
            let view = tab.filter(file, "n == 19000 || n == 77777");
            assert_eq!(tab.counted(&view)["matched"], 1 + u64::from(grows));
        };
        look(&mut page.tab, &page.file);
        support::indexes::ready(&mut page.tab, &page.file, &json!([]));
        look(&mut page.tab, &page.file);
        // Nor does the next bigjson believe it.
        drop(page);
        let server = server.stop().start_with(&["--session", "s"], hooks);
        let mut page = Page::open(&server, &shown);
        look(&mut page.tab, &page.file);
    }
}

/// The page counts on it: an editor that is open over a save knows the next number.
#[test]
fn the_state_after_a_save_begins_one_higher() {
    let faults = Arc::new(AtomicUsize::new(0));
    let server = server(Hooks {
        saved_faults: Some(Arc::clone(&faults)),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    let (mut rev, mut last) = (0, 0);
    let now = |page: &mut Page| page.list()["rev"].as_u64().expect("a number");
    for round in 0..6 {
        page.view(json!([]));
        for _ in 0..=round {
            let seq = page.add(set("0", json!([]), &(round + 5).to_string()))["seq"]
                .as_u64()
                .expect("a number");
            page.add(set("0", json!([]), "1"));
            assert!(seq > last, "{seq} after {last}");
            last = seq + 1;
            rev += 2;
            assert_eq!(now(&mut page), rev);
        }
        // Also when the new file had to be read again.
        faults.store(round % 2, Ordering::SeqCst);
        page.save();
        rev += 1;
        assert_eq!(now(&mut page), rev);
        // One that was read again begins above it, too.
        if round % 3 == 0 {
            page.tab.ask("file.reload", page.of_file());
            page.wait_for_index();
            let new = now(&mut page);
            assert!(new > rev);
            rev = new;
        }
        // What the page has seen before the save is not there any more.
        page.view(json!([]));
        let fields =
            json!({ "file": page.file["id"], "change": set("0", json!([]), "3"), "rev": rev - 1 });
        assert_eq!(code(&page.failure("change.add", fields)), "not_open");
    }
}

/// Somebody rescues what a crash has left: it is opened, changed, saved in its place, and
/// written onto the file that it was meant for.
#[test]
fn a_leftover_that_was_saved_stays() {
    const LEFT: &str = ".b.jsonl.bigjson-0123456789abcdef.tmp";
    let server = server(Hooks::default());
    server.write("b.jsonl", "old\n");
    let mut page = Page::new(&server, LEFT, "1\n");
    page.add(set("0", json!([]), "2"));
    page.save();
    let view = page.view(json!([]));
    let to = server.path("b.jsonl");
    let export = json!({ "view": view["id"], "format": "jsonl", "path": to, "overwrite": true });
    page.tab.ask("export", export);
    assert_eq!(names(&server), [LEFT, "b.jsonl"]);
    assert_eq!(
        (read(&to), read(&server.path(LEFT))),
        ("2\n".into(), "2\n".into())
    );
}

/// What names no view goes on during a save. After it, an id leads to what is there now.
#[test]
fn what_is_asked_during_a_save() {
    let (gate, profiles) = (Gate::new(), Gate::new());
    let _open = (OpenAtEnd(gate.clone()), OpenAtEnd(profiles.clone()));
    let clock = Clock::new();
    let hold = profiles.clone();
    let server = server(Hooks {
        save_watch: held_at(SaveStep::Rename, &gate),
        clock: Some(clock.clone()),
        profile: Some(Arc::new(move |_, cancel| {
            hold.wait(cancel);
            Ok(Profile::default())
        })),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "{\"a\":[1]}\n{\"a\":[2]}\n3\n");
    page.add(set("10", json!(["a", 0]), "22222"));
    let id = page.send_save();
    wait_until("the rename", || gate.waiting() == 1);
    let get = |id: &str| json!({ "file": 1, "container": [], "record": id });
    let during = page.tab.ask("record.get", get("10"));
    assert_eq!(
        (&during["text"], &during["rev"]),
        (&json!("{\"a\":[22222]}"), &json!(1))
    );
    let find = json!({ "file": 1, "container": [], "record": "10", "path": ["a"] });
    assert_eq!(
        page.tab.ask("container.find", find.clone())["container"],
        json!(["10", "a"])
    );
    // The first profile waits, and nobody ends it.
    let profile = page
        .tab
        .send("profile.get", json!({ "file": 1, "container": [] }));
    wait_until("the profile", || profiles.waiting() == 1);
    gate.open();
    assert_eq!(page.tab.answer(id).get("ev"), None);
    // The same bytes, in the new file.
    let after = page.tab.ask("record.get", get("10"));
    assert_eq!(
        (&after["text"], &after["rev"]),
        (&json!("{\"a\":[22222]}"), &json!(2))
    );
    // No record starts there any more.
    assert_eq!(code(&page.failure("record.get", get("20"))), "bad_id");
    assert_eq!(page.tab.ask("record.get", get("24"))["text"], "3");
    // The page has no view of the new state yet, so what it says is about the old one.
    assert_eq!(
        code(&page.failure("container.find", find.clone())),
        "not_open"
    );
    page.view(json!([]));
    assert_eq!(
        page.tab.ask("container.find", find)["container"],
        json!(["10", "a"])
    );
    // Nobody but this request holds the old file.
    wait_until("the last look", || clock.is_awaited());
    clock.advance(Duration::from_secs(10));
    profiles.open();
    let profile = page.tab.answer(profile);
    assert_eq!(profile.get("ev"), None, "{profile}");
}

/// The files of the writer's first test: odd ones, long ones, and a broken one.
#[test]
fn the_real_edits_are_written() {
    let long = format!("{{\"n\":7,\"long\":\"{}\"}}", "x".repeat(70 << 20));
    let odd = " {\"n\" : 1.0e2, \"n\":2}\t\r\n\r\n{\"broken\": \n\"\\u00e9\u{1f600}\"\n[ ]\n";
    let lines = format!("{odd}{long}\r\n{{\"n\":8,\"m\":[1,{{\"k\":null}}]}}\n9");
    let pretty = "{\n  \"a\": [\n    1,\n    {\"n\": 2}\n  ],\n  \"b\": {},\n  \"c\": 3\n}\n\n";
    let broken = "[{\"n\":1}, {\"n\":2},\n {\"n\":3}, }oh, {\"n\":4}]";
    let server = server(Hooks::default());
    let at = |text: &str, what: &str| text.find(what).expect("it is there").to_string();

    let mut page = Page::new(&server, "a.jsonl", &lines);
    let (first, last) = (at(&lines, " {\"n\""), (lines.len() - 1).to_string());
    let (eight, seven) = (at(&lines, "{\"n\":8"), at(&lines, "{\"n\":7"));
    let empty = at(&lines, "[ ]");
    page.add(set(&seven, json!(["n"]), "70"));
    page.add(
        json!({ "kind": "rename", "container": [], "id": eight, "path": ["n"], "to": "\u{e9}" }),
    );
    page.add(set(&eight, json!(["m", 1, "k"]), "[true, 1]"));
    page.add(
        json!({ "kind": "replace", "container": [], "id": at(&lines, "{\"broken"), "text": "{ }" }),
    );
    page.add(insert(Some(&last), "10"));
    page.add(json!({ "kind": "duplicate", "container": [], "id": empty }));
    page.add(delete(&first));
    page.save();
    let expected = lines
        .replacen(" {\"n\" : 1.0e2, \"n\":2}\t\r\n", "", 1)
        .replacen("{\"broken\": ", "{}", 1)
        .replacen("[ ]\n", "[ ]\n[ ]\n", 1)
        .replacen("{\"n\":7,", "{\"n\":70,", 1)
        .replacen("{\"n\":8,", "{\"\u{e9}\":8,", 1)
        .replacen("null", "[true, 1]", 1)
        + "\n10";
    let new = read(&server.path("a.jsonl"));
    assert!(new == expected, "{:?}", new.replace('x', ""));

    let mut page = Page::new(&server, "b.json", pretty);
    let (a, c) = (at(pretty, "\"a\""), at(pretty, "\"c\""));
    page.add(set_in(
        json!([a]),
        &at(pretty, "{\"n\""),
        json!(["n"]),
        "[3]",
    ));
    page.add(json!({ "kind": "insert", "container": [a], "after": null, "text": "\"new\"" }));
    page.add(delete(&c));
    page.save();
    let expected =
        "{\n  \"a\": [\n    \"new\",\n    1,\n    {\"n\": [3]}\n  ],\n  \"b\": {}\n}\n\n";
    assert_eq!(read(&server.path("b.json")), expected);

    let mut page = Page::new(&server, "c.json", broken);
    page.add(set(&at(broken, "{\"n\":2"), json!(["n"]), "20"));
    page.add(delete(&at(broken, "{\"n\":1")));
    page.save();
    assert_eq!(
        read(&server.path("c.json")),
        "[{\"n\":20},\n {\"n\":3}, }oh, {\"n\":4}]"
    );
}

/// **Acceptance 3**, the save. In the program itself, so that nothing but it is measured.
#[cfg(target_os = "linux")]
#[test]
fn a_million_records_are_saved() {
    use std::fmt::Write;
    use std::io::{BufRead, BufReader};

    use support::program::Program;

    const LINES: u64 = 1_000_000;
    let place = Place::new();
    let mut content = String::new();
    for n in 1..=LINES {
        writeln!(content, "{{\"n\":{n},\"user\":{{\"plan\":\"free\"}}}}")
            .expect("a text takes all");
    }
    let path = place.write("a.jsonl", content);
    let program = Program::start(place, &[]);
    let mut tab = program.greeted_tab().0;
    let file = tab.open(&path);
    tab.indexed(&file);
    let mut page = Page {
        tab,
        file,
        was_told: false,
    };
    let most = |what: &str| {
        let facts = fs::read_to_string(format!("/proc/{}/status", program.child.id()));
        let facts = facts.expect("it runs");
        let line = facts.lines().find_map(|line| line.strip_prefix("VmHWM:"));
        let number = line
            .expect("the fact")
            .split_whitespace()
            .next()
            .expect("a number");
        let most = number.parse::<u64>().expect("a number") >> 10;
        println!("{most} MiB at most {what}");
        most
    };
    let view = page.tab.filter(&page.file, "n > 0");
    assert_eq!(page.counted_at_last(&view)["matched"], LINES);
    let action = json!({ "op": "set", "path": "user.plan", "text": "\"professional\"" });
    page.add(json!({ "kind": "bulk", "view": view["id"], "action": action }));
    assert_eq!(page.counted_at_last(&view)["matched"], LINES);
    most("with the change");
    let ids: Vec<Value> = {
        let window = support::tab::window(&view, json!({ "number": 500_000 }), 1, 100);
        let id = page.tab.send("view.window", json!({ "from": { "fraction": 0.5 }, "view": window["view"], "dir": 1, "count": 100, "inclusive": true }));
        let rows = page.tab.whole_window(id).0;
        rows.iter().map(|row| row["id"].clone()).collect()
    };
    let old = page.tab.ask(
        "record.get",
        json!({ "file": page.file["id"], "container": [], "record": ids[7] }),
    );
    page.tab.ask(
        "view.hint",
        json!({ "view": view["id"], "anchor": ids[7], "keep": ids }),
    );
    let begun = std::time::Instant::now();
    let answer = page.save();
    println!("saved in {:?}", begun.elapsed());
    assert!(most("with the save") < 300);
    let anchor = &answer["anchors"][0];
    assert_eq!(
        anchor["ids"].as_object().map(serde_json::Map::len),
        Some(100)
    );
    let new = page.tab.ask(
        "record.get",
        json!({ "file": page.file["id"], "container": [], "record": anchor["anchor"] }),
    );
    assert_eq!(new["text"], old["text"]);
    // Read by somebody else.
    let file = fs::File::open(&path).expect("a file");
    let mut count = 0;
    for (line, n) in BufReader::new(file).lines().zip(1..) {
        let line: Value = serde_json::from_str(&line.expect("a line")).expect("JSON");
        assert_eq!(line, json!({ "n": n, "user": { "plan": "professional" } }));
        count = n;
    }
    assert_eq!(count, LINES);
    let view = page.tab.filter(&page.file, "user.plan == \"professional\"");
    assert_eq!(page.counted_at_last(&view)["matched"], LINES);
}

// -------------------------------------------------------------------- the disk

fn append(path: &Path, text: &str) {
    let file = fs::OpenOptions::new().append(true).open(path);
    let written = file.and_then(|mut file| io::Write::write_all(&mut file, text.as_bytes()));
    written.expect("it is written");
}

/// Writes other bytes of the same length and puts the time back.
fn change_quietly(path: &Path, at: u64, text: &str) {
    use std::io::{Seek, SeekFrom, Write};

    let mut file = fs::OpenOptions::new()
        .write(true)
        .open(path)
        .expect("a file");
    let time = file.metadata().and_then(|facts| facts.modified());
    file.seek(SeekFrom::Start(at)).expect("it goes there");
    file.write_all(text.as_bytes()).expect("it is written");
    file.set_modified(time.expect("a time")).expect("a time");
}

impl Page {
    /// A save that is refused, and what the tab heard of the file before that.
    fn refused_save(&mut self, fields: Value) -> (Value, Option<Value>) {
        self.forget();
        let id = self.tab.send("save", fields);
        let error = self.error(id);
        let is_told = |message: &Value| message["ev"] == "save.progress";
        self.was_told = self.tab.waiting.iter().any(is_told);
        let is_news = |message: &&Value| message["ev"] == "file.changed";
        (error, self.tab.waiting.iter().find(is_news).cloned())
    }

    fn forced(&self) -> Value {
        json!({ "file": self.file["id"], "force": true })
    }
}

#[test]
fn a_changed_file_is_not_saved() {
    type Act = fn(&Path);
    let acts: [(Act, &str, bool); 3] = [
        (
            |path| fs::write(path, "9\n8\n7\n6\n").expect("it is written"),
            "changed",
            false,
        ),
        (
            |path| {
                let other = path.with_file_name("b.jsonl");
                fs::write(&other, "other\n").expect("it is written");
                fs::rename(&other, path).expect("it takes the name");
            },
            "changed",
            true,
        ),
        (|path| fs::remove_file(path).expect("it goes"), "gone", true),
    ];
    for (act, what, can_save_as) in acts {
        let server = server(Hooks::default());
        let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
        let mut other = page.beside(&server);
        page.add(set("0", json!([]), "3"));
        let path = server.path("a.jsonl");
        act(&path);
        let theirs = fs::read(&path).ok();
        for fields in [page.of_file(), page.forced()] {
            let (error, told) = page.refused_save(fields.clone());
            assert_eq!(
                (code(&error), &error["message"]),
                ("changed", &json!(files::CHANGED.as_str()))
            );
            assert_eq!(fs::read(&path).ok(), theirs);
            assert!(!page.was_told, "nothing was written");
            // The page reads in it whether Save as is offered, so it comes first. Once.
            if fields.get("force").is_none() {
                let expected = json!({ "ev": "file.changed", "file": page.file["id"],
                    "what": what, "canSaveAs": can_save_as });
                assert_eq!(told, Some(expected.clone()));
                assert_eq!(other.tab.event("file.changed"), expected);
            } else {
                assert_eq!(told, None);
            }
        }
        assert_eq!(page.list()["changes"].as_array().map(Vec::len), Some(1));
        let left = usize::from(theirs.is_some());
        assert_eq!(names(&server).len(), left);
    }
}

/// Neither the watcher nor the look before the save can see it. On Windows the save itself does
/// not see it either: a known fault, see `is_missed_on_windows` in the tests of the core.
#[test]
#[cfg(not(windows))]
fn a_change_that_nobody_noticed() {
    let line = "{\"n\":1000}\n";
    let content = line.repeat(40_000);
    let middle = 20_000 * line.len() as u64;
    // Before the save, at the place of a change; and while it writes, somewhere else.
    for during in [false, true] {
        let path: Arc<Mutex<Option<std::path::PathBuf>>> = Arc::default();
        let of_file = Arc::clone(&path);
        let server = server(Hooks {
            save_watch: watch(move |step| {
                if step == SaveStep::Sync
                    && let Some(path) = of_file.lock().expect("no panic").take()
                {
                    change_quietly(&path, middle - line.len() as u64 + 5, "7777");
                }
                Ok(())
            }),
            ..Hooks::default()
        });
        let mut page = Page::new(&server, "a.jsonl", &content);
        page.add(set(&middle.to_string(), json!(["n"]), "5"));
        let file = server.path("a.jsonl");
        if during {
            *path.lock().expect("no panic") = Some(file.clone());
        } else {
            change_quietly(&file, middle + 5, "7777");
        }
        let (error, told) = page.refused_save(page.of_file());
        assert_eq!(code(&error), "changed", "{during}");
        let told = told.expect("the tabs are told");
        assert_eq!(
            (&told["what"], &told["canSaveAs"]),
            (&json!("changed"), &json!(false))
        );
        // A look at the size and the time says that nothing has happened.
        let view = page.view(json!([]));
        page.tab.ask(
            "view.hint",
            json!({ "view": view["id"], "anchor": null, "focus": true }),
        );
        let (error, told) = page.refused_save(page.of_file());
        assert_eq!((code(&error), told), ("changed", None));
        assert_eq!(read(&file).matches("7777").count(), 1, "their bytes stay");
        assert_eq!(names(&server), ["a.jsonl"]);
        // What is on the screen is not what the change was made for.
        let change = json!({ "file": page.file["id"], "change": set("0", json!(["n"]), "6") });
        assert_eq!(code(&page.failure("change.add", change)), "changed");
        page.tab
            .ask("file.reload", json!({ "file": page.file["id"], "drop": 1 }));
        assert_eq!(page.list()["changes"], json!([]));
    }
}

#[test]
fn a_file_that_grows_is_asked_about() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    gate.open();
    let server = server(Hooks {
        save_watch: held_at(SaveStep::Write(0), &gate),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    let mut other = page.beside(&server);
    let path = server.path("a.jsonl");
    page.add(set("0", json!([]), "100"));
    let still_growing = saving::still_growing("a.jsonl");
    let asks = |page: &mut Page| {
        let (error, told) = page.refused_save(page.of_file());
        assert_eq!(
            (code(&error), &error["message"]),
            ("busy", &json!(still_growing.as_str()))
        );
        told
    };
    // While it writes, and nobody has said yes.
    gate.close();
    let id = page.send_save();
    wait_until("the save", || gate.waiting() == 1);
    append(&path, "3\n");
    gate.open();
    let error = page.error(id);
    assert_eq!(
        (code(&error), &error["message"]),
        ("busy", &json!(still_growing.as_str()))
    );
    assert_eq!(other.end_of_save()["failed"], true);
    assert_eq!(read(&path), "1\n2\n3\n");
    // Before the save. It is asked about as long as the file is not read again.
    append(&path, "4\n");
    asks(&mut page);
    asks(&mut page);
    assert_eq!(read(&path), "1\n2\n3\n4\n");
    // With a yes, all lines are there.
    gate.close();
    let id = page.tab.send("save", page.forced());
    wait_until("the save", || gate.waiting() == 1);
    append(&path, "5\n");
    gate.open();
    let answer = page.tab.answer(id);
    assert_eq!(answer.get("ev"), None, "{answer}");
    assert_eq!(read(&path), "100\n2\n3\n4\n5\n");
    assert_eq!(answer["file"]["records"], 5);
    assert_eq!(page.texts(), ["100", "2", "3", "4", "5"]);
    // The new file has not grown.
    page.view(json!([]));
    page.add(set("0", json!([]), "1"));
    page.save();
    assert_eq!(read(&path), "1\n2\n3\n4\n5\n");
}

/// With growth, what the writer finds is no proof that something else has changed: the file is not
/// given up, and the next save tries again.
#[test]
fn growth_is_no_proof_of_another_change() {
    let line = "{\"n\":1000}\n";
    let content = line.repeat(40_000);
    let path: Arc<Mutex<Option<std::path::PathBuf>>> = Arc::default();
    let of_file = Arc::clone(&path);
    let server = server(Hooks {
        save_watch: watch(move |step| {
            if step == SaveStep::Sync
                && let Some(path) = of_file.lock().expect("no panic").take()
            {
                change_quietly(&path, 20_000 * line.len() as u64 + 5, "7777");
                append(&path, "{\"n\":3000}\n");
            }
            Ok(())
        }),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", &content);
    page.add(set("0", json!(["n"]), "5"));
    let file = server.path("a.jsonl");
    *path.lock().expect("no panic") = Some(file.clone());
    let (error, told) = page.refused_save(page.forced());
    assert_eq!(code(&error), "changed");
    assert!(
        told.is_none_or(|told| told["what"] != "changed"),
        "it is given up"
    );
    // Changes go on, and so does the save.
    page.add(set("11", json!(["n"]), "6"));
    page.tab.ask("save", page.forced());
    let new = read(&file);
    assert!(new.starts_with("{\"n\":5}\n{\"n\":6}\n"));
    assert!(new.ends_with("{\"n\":3000}\n"));
    assert_eq!(new.matches("7777").count(), 1, "their bytes stay");
}

/// A save that was refused before it began has no end either: the pages would take it for the end
/// of one that they know.
#[test]
fn a_save_that_never_began_is_not_told() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    gate.open();
    let server = server(Hooks {
        save_watch: held_at(SaveStep::Write(0), &gate),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    let mut other = page.beside(&server);
    let path = server.path("a.jsonl");
    page.add(set("0", json!([]), "3"));
    let refused = |page: &mut Page, other: &mut Page, fields: Value, why: &str| {
        for page in [&mut *page, &mut *other] {
            page.forget();
        }
        let id = page.tab.send("save", fields);
        assert_eq!(code(&page.error(id)), why);
        // Were it told, then behind the answer.
        for page in [page, other] {
            page.tab.settle();
            page.tab.listen(Duration::from_millis(50));
            let is_told = |message: &Value| message["ev"] == "save.progress";
            assert!(!page.tab.waiting.iter().any(is_told), "{why}");
        }
    };
    refused(&mut page, &mut other, json!({ "file": 1_000 }), "not_open");
    // The end of the other one would be told too early.
    gate.close();
    let id = page.send_save();
    wait_until("the save", || gate.waiting() == 1);
    let fields = page.of_file();
    refused(&mut page, &mut other, fields, "saving");
    append(&path, "4\n");
    gate.open();
    assert_eq!(code(&page.error(id)), "busy");
    for page in [&mut page, &mut other] {
        assert_eq!(page.end_of_save()["failed"], true);
    }
    let fields = page.of_file();
    refused(&mut page, &mut other, fields, "busy");
    fs::write(&path, "5\n").expect("it is written");
    let fields = page.forced();
    refused(&mut page, &mut other, fields, "changed");
}

/// A document, and a file whose last line goes on.
#[test]
fn growth_that_does_not_fit_the_changes() {
    for (name, content, id, more) in [
        ("a.json", "[1,2]", "1", " "),
        ("a.jsonl", "1\n2", "2", "3\n"),
    ] {
        let server = server(Hooks::default());
        let mut page = Page::new(&server, name, content);
        page.add(set(id, json!([]), "7"));
        let path = server.path(name);
        append(&path, more);
        for fields in [page.of_file(), page.forced()] {
            let (error, _) = page.refused_save(fields);
            assert_eq!(code(&error), "changed", "{name}");
        }
        assert_eq!(read(&path), format!("{content}{more}"));
    }
}

#[test]
fn changes_on_a_changed_file() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    page.add(set("0", json!([]), "3"));
    fs::write(server.path("a.jsonl"), "10\n20\n").expect("it is written");
    let (error, _) = page.refused_save(page.of_file());
    assert_eq!(code(&error), "changed");
    let list = page.list();
    assert_eq!(list["changes"][0]["after"], "3");
    assert_eq!(code(&page.failure("file.reload", page.of_file())), "busy");
    assert_eq!(page.list(), list);
    let drop = json!({ "file": page.file["id"], "drop": list["rev"] });
    assert_eq!(page.tab.ask("file.reload", drop)["file"]["pending"], 0);
    assert_eq!(page.list()["changes"], json!([]));
    assert_eq!(page.texts(), ["10", "20"]);
    page.view(json!([]));
    page.add(set("3", json!([]), "2"));
    page.save();
    assert_eq!(read(&server.path("a.jsonl")), "10\n2\n");
}

#[test]
fn a_change_while_a_step_is_prepared() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    gate.open();
    let held = gate.clone();
    let server = server(Hooks {
        prepare: Some(Arc::new(move |cancel| held.wait(cancel))),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    let mut other = page.beside(&server);
    page.add(set("0", json!([]), "3"));
    gate.close();
    let fields = json!({ "file": page.file["id"], "change": set("2", json!([]), "4") });
    let step = other.tab.send("change.add", fields);
    wait_until("the step", || gate.waiting() == 1);
    let id = page.send_save();
    // The save has not begun: nobody hears of it.
    page.tab.settle();
    assert!(!page.tab.waiting.iter().any(|message| message["re"] == id));
    fs::write(server.path("a.jsonl"), "theirs\n").expect("it is written");
    gate.open();
    assert_eq!(code(&page.error(id)), "changed");
    other.tab.answer(step);
    assert_eq!(read(&server.path("a.jsonl")), "theirs\n");
}

#[test]
fn what_comes_too_late_is_told() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum When {
        AtTheRename,
        Later,
        Never,
    }
    for when in [When::AtTheRename, When::Later, When::Never] {
        let clock = Clock::new();
        let theirs: Arc<Mutex<Option<fs::File>>> = Arc::default();
        let held = Arc::clone(&theirs);
        let server = server(Hooks {
            clock: Some(clock.clone()),
            save_watch: watch(move |step| {
                if step == SaveStep::Rename && when == When::AtTheRename {
                    let mut file = held.lock().expect("no panic");
                    io::Write::write_all(file.as_mut().expect("it is open"), b"late\n")?;
                }
                Ok(())
            }),
            ..Hooks::default()
        });
        let mut page = Page::new(&server, "a.jsonl", "1\n");
        let mut other = page.beside(&server);
        let file = fs::OpenOptions::new()
            .append(true)
            .open(server.path("a.jsonl"));
        *theirs.lock().expect("no panic") = Some(file.expect("it opens"));
        page.add(set("0", json!([]), "2"));
        page.forget();
        other.forget();
        page.save();
        assert_eq!(read(&server.path("a.jsonl")), "2\n");
        let is_late = |message: &Value| message["ev"] == "save.late";
        if when == When::AtTheRename {
            for page in [&mut page, &mut other] {
                let done = page.end_of_save();
                assert_eq!(done.get("failed"), None);
                assert_eq!(
                    page.tab.event("save.late"),
                    json!({ "ev": "save.late", "file": page.file["id"] })
                );
            }
            // It is known, so nobody looks again.
            assert!(!clock.is_awaited());
        } else {
            wait_until("the look later", || clock.is_awaited());
            clock.advance(Duration::from_secs(5));
            if when == When::Later {
                let mut file = theirs.lock().expect("no panic");
                io::Write::write_all(file.as_mut().expect("it is open"), b"late\n")
                    .expect("it is written");
            }
            clock.advance(Duration::from_millis(4_999));
            assert!(clock.is_awaited());
            page.tab.settle();
            assert!(!page.tab.waiting.iter().any(is_late), "{when:?}");
            clock.advance(Duration::from_millis(1));
            wait_until("the look", || !clock.is_awaited());
            if when == When::Later {
                page.tab.event("save.late");
                other.tab.event("save.late");
            }
        }
        // Once, or not at all.
        clock.advance(Duration::from_secs(60));
        page.tab.listen(Duration::from_millis(100));
        assert!(!page.tab.waiting.iter().any(is_late), "{when:?}");
    }
}

/// What ends a file soon after its save.
#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    Close,
    Switch,
}

impl End {
    /// Asks for it in a tab. The number of the request.
    fn begin(self, page: &mut Page) -> u64 {
        match self {
            Self::Close => page.tab.send("file.close", page.of_file()),
            Self::Switch => page
                .tab
                .send("session.create", json!({ "name": "s", "files": "none" })),
        }
    }
}

fn is_late(message: &Value) -> bool {
    message["ev"] == "save.late"
}

/// Saves a file and gives it as another program has it open that has opened it before.
fn saved_under_another_program(server: &Server, page: &mut Page, name: &str) -> fs::File {
    let old = fs::OpenOptions::new().append(true).open(server.path(name));
    page.add(set("0", json!([]), "2"));
    page.save();
    old.expect("it opens")
}

/// The tabs forget a file when it is closed, so they hear before that what came too late.
#[test]
fn what_comes_too_late_is_told_before_the_file_goes() {
    for end in [End::Close, End::Switch] {
        for is_written in [true, false] {
            let what = format!("{end:?}, {is_written}");
            let clock = Clock::new();
            let place = Place::new();
            let server = place.start_with(
                &[],
                quiet(Hooks {
                    clock: Some(clock.clone()),
                    late_wait: Some(support::PATIENCE),
                    ..Hooks::default()
                }),
            );
            let mut page = Page::new(&server, "a.jsonl", "1\n");
            let mut other = page.beside(&server);
            let mut old = saved_under_another_program(&server, &mut page, "a.jsonl");
            wait_until("the look later", || clock.is_awaited());
            if is_written {
                io::Write::write_all(&mut old, b"late\n").expect("it is written");
            }
            page.forget();
            other.forget();
            let id = end.begin(&mut page);
            assert_eq!(page.tab.answer(id).get("ev"), None, "{what}");
            // Once, or not at all. The new session can set a time of its own at any moment.
            wait_until("the look", || {
                clock.advance(Duration::from_secs(60));
                !clock.is_awaited()
            });
            for page in [&mut page, &mut other] {
                let is_list = |message: &Value| {
                    message["ev"] == "files.updated" && message["files"] == json!([])
                };
                if !page.tab.waiting.iter().any(is_list) {
                    let list = page.tab.next_that("the list", is_list);
                    page.tab.waiting.push_back(list);
                }
                page.tab.listen(Duration::from_millis(100));
                let told = |which: &dyn Fn(&Value) -> bool| {
                    let all = page.tab.waiting.iter().enumerate();
                    let told = all.filter(|(_, message)| which(message));
                    told.map(|(at, _)| at).collect::<Vec<_>>()
                };
                let late = told(&is_late);
                assert_eq!(late.len(), usize::from(is_written), "{what}");
                if is_written {
                    assert_eq!(page.tab.waiting[late[0]]["file"], page.file["id"]);
                    assert!(late[0] < told(&is_list)[0], "{what}: the list comes first");
                }
            }
        }
    }
}

/// The disk does not answer: the file goes all the same.
#[test]
fn a_look_that_hangs_holds_up_no_end() {
    for end in [End::Close, End::Switch] {
        let gate = Gate::new();
        let _open = OpenAtEnd(gate.clone());
        let server = Place::new().start_with(
            &[],
            quiet(Hooks {
                late_gate: Some(gate.clone()),
                ..Hooks::default()
            }),
        );
        let mut page = Page::new(&server, "a.jsonl", "1\n");
        let mut old = saved_under_another_program(&server, &mut page, "a.jsonl");
        io::Write::write_all(&mut old, b"late\n").expect("it is written");
        let id = end.begin(&mut page);
        assert_eq!(page.tab.answer(id).get("ev"), None, "{end:?}");
        wait_until("the look", || gate.waiting() == 1);
        gate.open();
        page.tab.listen(Duration::from_millis(100));
        assert!(!page.tab.waiting.iter().any(is_late), "{end:?}");
    }
}

// ------------------------------------------------------------- beside the rest

#[test]
fn what_the_disk_does_not_take() {
    struct Full;
    impl SaveWatch for Full {
        fn before(&self, _step: SaveStep) -> io::Result<()> {
            Ok(())
        }
        fn free_space(&self) -> Option<u64> {
            Some(1_500)
        }
    }
    let server = server(Hooks {
        save_watch: Some(Arc::new(Full)),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(300));
    page.add(set("0", json!(["n"]), "2"));
    let error = page.not_saved();
    let message = "Saving needs about 2.9 KB, and 1.5 KB are free";
    assert_eq!(
        (code(&error), &error["message"]),
        ("no_space", &json!(message))
    );
    #[cfg(unix)]
    {
        let mut page = Page::new(&server, "b.jsonl", "1\n");
        fs::hard_link(server.path("b.jsonl"), server.path("c.jsonl")).expect("a second name");
        page.add(set("0", json!([]), "2"));
        let error = page.not_saved();
        assert_eq!(
            (code(&error), &error["message"]),
            ("cannot_replace", &json!(saving::has_names(2).as_str()))
        );
        fs::remove_file(server.path("c.jsonl")).expect("it goes");
        page.save();
        assert_eq!(read(&server.path("b.jsonl")), "2\n");
    }
}

/// The user asks for a session while the saved file is read again. That one is for no session.
#[test]
fn a_session_is_made_behind_the_rename() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    gate.open();
    let faults = Arc::new(AtomicUsize::new(0));
    let hooks = quiet(Hooks {
        saved_faults: Some(Arc::clone(&faults)),
        open_gate: Some(gate.clone()),
        ..Hooks::default()
    });
    let server = Place::new().start_with(&[], hooks);
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    page.add(set("0", json!([]), "3"));
    faults.store(1, Ordering::SeqCst);
    gate.close();
    let id = page.send_save();
    wait_until("the reading", || gate.waiting() == 1);
    let mut other = server.tab();
    other.ask("session.create", json!({ "name": "s", "files": "current" }));
    // Nobody comes between: the changes are in the file.
    assert_eq!(code(&page.failure("file.close", page.of_file())), "saving");
    gate.open();
    assert_eq!(page.tab.answer(id).get("ev"), None);
    assert_eq!(page.end_of_save().get("failed"), None);
    assert_eq!(page.texts(), ["3", "2"]);
    drop((page, other));
    let place = server.stop();
    let state = support::session::state(&place);
    assert_eq!(support::session::names_in(&state), ["a.jsonl"]);
    // Its indexes are those of the new file: the session knows its state.
    let server = place.start_with(&["--session", "s"], quiet(Hooks::default()));
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(
        hello["session"]["changed"].as_array().map_or(0, Vec::len),
        0,
        "{hello}"
    );
    let view = tab.view(&hello["files"][0]);
    let window = tab.window(&view, json!({ "fraction": 0 }), 1, 9);
    assert_eq!(support::tab::each(&window, "text"), ["3", "2"]);
}

/// When nobody can read the saved file, it is closed, and the session knows it by its reason.
#[test]
fn a_lost_file_stays_in_its_session() {
    let faults = Arc::new(AtomicUsize::new(0));
    let place = Place::new();
    let target = place.path("a.jsonl");
    let hooks = quiet(Hooks {
        saved_faults: Some(Arc::clone(&faults)),
        save_watch: watch(move |step| {
            if step == SaveStep::Rename {
                append(&target, "4\n");
            }
            Ok(())
        }),
        ..Hooks::default()
    });
    let path = place.write("a.jsonl", "1\n2\n");
    let server = place.start_with(&["--session", "s"], hooks);
    let mut page = Page::open(&server, &path);
    page.add(set("0", json!([]), "3"));
    page.forget();
    faults.store(2, Ordering::SeqCst);
    assert_eq!(code(&page.not_saved()), "internal");
    // What came too late is told as long as the tabs know the file.
    let session = page.tab.event("session.updated")["session"].take();
    let names = page.tab.names();
    let at = |name: &str| names.iter().position(|it| it.contains(name));
    assert!(at("save.late").is_some(), "{names:?}");
    assert!(at("save.late") < at("files.updated"), "{names:?}");
    assert_eq!(session["missing"][0]["path"], path);
    page.tab
        .ask("session.mend", json!({ "files": [path], "how": "open" }));
    let list = page.tab.next_that("the file", |message| {
        message["ev"] == "files.updated" && message["files"][0]["path"] == path
    });
    page.file = list["files"][0].clone();
    assert_eq!(page.texts(), ["3", "2"]);
}

/// An export reads the file as it was when it began, however long it takes.
#[test]
fn an_export_goes_on_over_two_saves() {
    let (flush, clock) = (Gate::new(), Clock::new());
    let _open = OpenAtEnd(flush.clone());
    let server = server(Hooks {
        flush_gate: Some(flush.clone()),
        clock: Some(clock.clone()),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(1_000));
    let view = page.tab.filter(&page.file, "n > 900");
    page.tab.counted(&view);
    let to = server.path("out.jsonl");
    let fields = json!({ "view": view["id"], "format": "jsonl", "path": to });
    let export = page.tab.send("export", fields);
    wait_until("the export", || flush.waiting() == 1);
    for n in 0..2 {
        page.view(json!([]));
        page.add(insert(None, &format!("{{\"n\":{}}}", 5_000 + n)));
        page.save();
        wait_until("the last look", || clock.is_awaited());
        clock.advance(Duration::from_secs(10));
        wait_until("its end", || !clock.is_awaited());
    }
    flush.open();
    assert_eq!(page.tab.answer(export)["records"], 100);
    let numbers = numbered_lines(1_000);
    let last: Vec<&str> = numbers.lines().skip(900).collect();
    assert_eq!(read(&to).lines().collect::<Vec<_>>(), last);
}

/// A tab that sends whatever it likes and reads nothing, and a close right behind a save.
#[test]
fn many_saves_at_once() {
    let server = server(Hooks::default());
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(100));
    let mut other = page.beside(&server);
    page.add(set("0", json!(["n"]), "1000"));
    let saves: Vec<u64> = (0..200).map(|_| page.send_save()).collect();
    let more: Vec<u64> = (0..50).map(|_| other.send_save()).collect();
    let mut ended = 0;
    for (page, ids) in [(&mut page, saves), (&mut other, more)] {
        for id in ids {
            let answer = page.tab.answer(id);
            if answer.get("ev").is_none() {
                ended += 1;
            } else {
                assert_eq!(code(&answer), "saving");
            }
        }
    }
    assert!(ended > 0);
    assert_eq!(page.list()["changes"], json!([]));
    assert_eq!(
        read(&server.path("a.jsonl")),
        numbered_lines(100).replacen('1', "1000", 1)
    );
    assert_eq!(names(&server), ["a.jsonl"]);

    page.view(json!([]));
    page.add(set("0", json!(["n"]), "1"));
    let save = page.send_save();
    let close = page.tab.send("file.close", page.of_file());
    assert_eq!(page.tab.answer(save).get("ev"), None);
    // It heard of the save, or came behind it.
    let answer = page.tab.answer(close);
    if answer.get("ev").is_some() {
        assert_eq!(code(&answer), "saving");
    }
    assert_eq!(read(&server.path("a.jsonl")), numbered_lines(100));
    for (op, fields) in [
        ("save", json!({ "file": 77 })),
        ("save", json!({ "file": 77, "force": true })),
    ] {
        assert_eq!(code(&page.failure(op, fields)), "not_open");
    }
}

/// Steps, windows, saves and reloads of three tabs, all at once: each request has one answer,
/// and at the end the file is what the tabs see.
#[test]
fn nothing_hangs() {
    let server = server(Hooks::default());
    let page = Page::new(&server, "a.jsonl", numbered_lines(200));
    let file = page.file.clone();
    std::thread::scope(|scope| {
        for tab in 0..3_u64 {
            let (server, file) = (&server, &file);
            scope.spawn(move || {
                let mut tab_of = server.tab();
                let mut chance = Chance(tab + 1);
                for _ in 0..60 {
                    let open = json!({ "file": file["id"], "container": [], "spec": null });
                    let id = tab_of.send("view.open", open);
                    let mut view = tab_of.answer(id);
                    if view["ev"] == "error" {
                        // The new file came just then. A page opens the view again.
                        assert_eq!(code(&view), "not_open");
                        continue;
                    }
                    let view = view["view"].take();
                    let of_file = json!({ "file": file["id"] });
                    let ids = [
                        tab_of.send(
                            "view.window",
                            support::tab::window(&view, json!({ "fraction": 0 }), 1, 50),
                        ),
                        tab_of.send(
                            "change.add",
                            json!({ "file": file["id"],
                            "change": insert(None, &chance.next(1_000).to_string()) }),
                        ),
                        tab_of.send(
                            ["save", "change.undo", "save", "change.list"][chance.next(4)],
                            of_file.clone(),
                        ),
                        tab_of.send(
                            "view.hint",
                            json!({ "view": view["id"], "anchor": "0", "keep": ["0"] }),
                        ),
                    ];
                    for id in ids {
                        let answer = tab_of.answer(id);
                        if answer["ev"] == "error" {
                            assert!(
                                ["saving", "not_open", "bad_id"].contains(&code(&answer)),
                                "{answer}"
                            );
                        }
                    }
                }
            });
        }
    });
    let mut page = page.beside(&server);
    page.save();
    let lines = page.texts();
    assert_eq!(
        read(&server.path("a.jsonl")).lines().collect::<Vec<_>>(),
        lines
    );
    assert_eq!(names(&server), ["a.jsonl"]);
}

// --------------------------------------------------------------------- a kill

const KILLED: &str = "BIGJSON_TEST_KILLED_SERVER";

/// What the child does: it saves a file, and says so when it has come to a step. In the test
/// itself, nothing.
#[test]
fn as_child() {
    let Ok(at) = std::env::var(KILLED) else {
        return;
    };
    let (folder, step) = at.split_once('|').expect("two parts");
    let step: usize = step.parse().expect("a number");
    let place = Place::within(Path::new(folder));
    let hooks = quiet(Hooks {
        save_watch: watch(move |now| {
            if SaveStep::ALL[step] == now {
                println!("\nwaiting");
                std::thread::sleep(support::PATIENCE);
            }
            Ok(())
        }),
        ..Hooks::default()
    });
    let server = place.start_with(&["--session", "s"], hooks);
    let path = server.path("a.jsonl").to_string_lossy().into_owned();
    let mut page = Page::open(&server, &path);
    page.add(set("0", json!(["n"]), "\"new\""));
    page.save();
}

/// `SIGKILL` at each step: the file is the old one or the new one, whole, and the next bigjson
/// opens it and its session, saves it, and clears up.
#[test]
fn a_kill_at_any_step() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    let old = numbered_lines(1_000);
    let new = old.replacen('1', "\"new\"", 1);
    for (at, step) in SaveStep::ALL.into_iter().enumerate() {
        let folder = tempfile::tempdir().expect("a folder");
        let place = Place::within(folder.path());
        place.write("a.jsonl", &old);
        let mut child = Command::new(std::env::current_exe().expect("this program"))
            .args(["--exact", "as_child", "--nocapture"])
            .env(KILLED, format!("{}|{at}", folder.path().display()))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("it starts");
        let out = BufReader::new(child.stdout.take().expect("it is piped"));
        let is_there = out
            .lines()
            .any(|line| line.is_ok_and(|line| line == "waiting"));
        child.kill().expect("it is there");
        child.wait().expect("it ends");
        assert!(is_there, "{step:?} did not come");

        let is_new = matches!(step, SaveStep::SyncFolder | SaveStep::LookBack);
        let path = place.path("a.jsonl");
        assert!(
            read(&path) == if is_new { &*new } else { &*old },
            "{step:?}"
        );
        let server = place.start_with(&["--session", "s"], quiet(Hooks::default()));
        let left = names(&server);
        let is_left = !is_new && at >= 5;
        assert_eq!(left.len(), 1 + usize::from(is_left), "{step:?}: {left:?}");
        let mut page = Page::open(&server, &path.to_string_lossy());
        page.add(set("0", json!(["n"]), "\"next\""));
        page.save();
        assert!(read(&path) == old.replacen('1', "\"next\"", 1), "{step:?}");
        assert_eq!(names(&server), ["a.jsonl"], "{step:?}");
    }
}

/// A fault of ours, when the changes are in the file already.
#[test]
fn a_panic_before_the_new_file_is_shown() {
    let is_next = Arc::new(AtomicUsize::new(0));
    let panics = Arc::clone(&is_next);
    let server = server(Hooks {
        swap: Some(Arc::new(move |_| {
            let is_it = panics.swap(0, Ordering::SeqCst) == 1;
            assert!(!is_it, "a panic that the test wants");
        })),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    let mut other = page.beside(&server);
    page.add(set("0", json!([]), "3"));
    is_next.store(1, Ordering::SeqCst);
    assert_eq!(code(&page.not_saved()), "internal");
    for page in [&mut page, &mut other] {
        let end = page.end_of_save();
        assert_eq!(end.get("failed"), None, "{end}");
        page.tab.next_that("an empty list", |message| {
            message["ev"] == "files.updated" && message["files"] == json!([])
        });
    }
    let path = server.path("a.jsonl").to_string_lossy().into_owned();
    assert_eq!(read(&server.path("a.jsonl")), "3\n2\n");
    let mut page = Page::open(&server, &path);
    page.add(set("2", json!([]), "4"));
    page.save();
    assert_eq!(read(&server.path("a.jsonl")), "3\n4\n");
}

/// A tab that says all the time that it is somewhere else does not hold a save up.
#[test]
fn a_tab_that_never_rests() {
    let tab: Arc<Mutex<Option<(Tab, Value, usize)>>> = Arc::default();
    let restless = Arc::clone(&tab);
    let server = server(Hooks {
        swap: Some(Arc::new(move |has_happened| {
            if let Some((tab, view, count)) = &mut *restless.lock().expect("no panic")
                && !has_happened
            {
                *count += 1;
                let anchor = ["0", "2"][*count % 2];
                tab.ask("view.hint", json!({ "view": view["id"], "anchor": anchor }));
            }
        })),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    let mut other = page.beside(&server);
    let view = other.view(json!([]));
    *tab.lock().expect("no panic") = Some((other.tab, view.clone(), 0));
    page.add(set("0", json!([]), "33"));
    page.save();
    let (mut other, _, count) = tab.lock().expect("no panic").take().expect("it is there");
    assert_eq!(count, 9);
    let end = other.next_that("the end", |message| {
        message["done"] == true && message["ev"] == "save.progress"
    });
    let anchors = end["anchors"].as_array().expect("a list");
    let own = anchors.iter().find(|anchor| anchor["view"] == view["id"]);
    // Nobody knows where it is, so the page goes to the same share of the bytes.
    assert_eq!(
        *own.expect("one for each view"),
        json!({ "view": view["id"], "container": [],
        "anchor": null, "ids": {} })
    );
}

/// The other way round: the tabs have heard of the end, and hear nothing more.
#[test]
fn a_panic_when_the_new_file_is_shown() {
    let server = server(Hooks {
        swap: Some(Arc::new(|has_happened| {
            assert!(!has_happened, "a panic that the test wants")
        })),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    page.add(set("0", json!([]), "3"));
    let answer = page.tab.ask("save", page.of_file());
    assert_eq!(page.end_of_save()["anchors"], answer["anchors"]);
    page.tab.settle();
    let is_told = |message: &Value| message["ev"] == "save.progress" && message["done"] == true;
    assert!(!page.tab.waiting.iter().any(is_told), "it is told twice");
    assert_eq!(page.texts(), ["3", "2"]);
}

/// The user leaves for another session, whatever is lost, while a file is written.
#[test]
fn a_file_that_is_closed_while_it_is_saved() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let place = Place::new();
    let path = place.write("a.jsonl", "1\n");
    let server = place.start_with(
        &["--session", "s"],
        quiet(Hooks {
            save_watch: held_at(SaveStep::Write(0), &gate),
            ..Hooks::default()
        }),
    );
    let mut page = Page::open(&server, &path);
    page.add(set("0", json!([]), "2"));
    let id = page.send_save();
    wait_until("the save", || gate.waiting() == 1);
    let mut other = server.tab();
    let leave = json!({ "session": null });
    assert_eq!(other.refused("session.open", leave), "busy");
    other.ask("session.open", json!({ "session": null, "force": true }));
    gate.open();
    assert_eq!(code(&page.error(id)), "not_open");
    assert_eq!(page.end_of_save()["failed"], true);
    assert_eq!(read(&server.path("a.jsonl")), "1\n");
    assert_eq!(names(&server), ["a.jsonl"]);
}

/// "There is no room for more pending changes. Save, or undo some."
#[test]
fn a_save_makes_room() {
    let server = server(Hooks {
        pending_max: Some(20_000),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n");
    let long = format!("\"{}\"", "x".repeat(5_000));
    for _ in 0..3 {
        page.view(json!([]));
        let mut count = 0;
        let refused = loop {
            let fields = json!({ "file": page.file["id"], "change": insert(None, &long) });
            let id = page.tab.send("change.add", fields);
            let answer = page.tab.answer(id);
            if answer.get("ev").is_some() {
                break answer;
            }
            count += 1;
            assert!(count < 10, "there is no limit");
        };
        assert_eq!(refused["message"], editing::NO_ROOM.as_str());
        assert!(count > 1);
        page.save();
    }
}
