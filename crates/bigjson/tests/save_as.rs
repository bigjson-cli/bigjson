//! Save as, copies, and sessions that follow a saved file (design spec, sections 11, 14 and
//! 14a).

mod support;

use std::fs::{self, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use bigjson::browse::shown_path;
use bigjson::server::testing::{Clock, Gate, Handles, Hooks, opening};
use bigjson_core::cancel::Cancel;
use bigjson_core::profile::Profile;
use bigjson_core::save::{SaveStep, SaveWatch};
use bigjson_text::{Text, files, paths, saving};
use serde_json::{Value, json};
use support::program::Program;
use support::server::{OpenAtEnd, Place, Server, numbered_lines, wait_until};
use support::session::{all_in, hello_that, indexed, missing, names_in, place_in, state_in};
use support::tab::{Tab, each};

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

/// These tests count events: no profile comes in between, and nothing is noticed on the disk
/// but by a look that somebody asks for.
fn quiet(hooks: Hooks) -> Hooks {
    Hooks {
        profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
        no_watcher: true,
        ..hooks
    }
}

fn server(hooks: Hooks) -> Server {
    Place::new().start_with(&[], quiet(hooks))
}

/// A tab that shows a file, whose index is done.
struct Page {
    tab: Tab,
    file: Value,
    view: Value,
}

impl Page {
    fn new(server: &Server, name: &str, content: impl AsRef<[u8]>) -> Self {
        let path = server.write(name, content);
        Self::of(server.tab(), &path)
    }

    fn of(mut tab: Tab, path: &str) -> Self {
        let file = tab.open(path);
        Self::at(tab, file)
    }

    fn at(mut tab: Tab, file: Value) -> Self {
        let view = tab.view(&file);
        let mut page = Self { tab, file, view };
        page.wait_for_index();
        page.forget();
        page
    }

    fn beside(&self, server: &Server) -> Self {
        Self::at(server.tab(), self.file.clone())
    }

    fn wait_for_index(&mut self) {
        let id = self.file["id"].clone();
        hello_that(&mut self.tab, "the index", |hello| {
            let files = hello["files"].as_array().expect("a list");
            let file = files.iter().find(|file| file["id"] == id);
            !file.expect("it is open")["records"].is_null()
        });
    }

    /// Waits for what the server is just telling, and forgets it.
    fn forget(&mut self) {
        let no_view = json!({ "view": 1_000_000 });
        assert_eq!(self.tab.refused("view.close", no_view), "not_open");
        self.tab.waiting.clear();
    }

    fn of_file(&self) -> Value {
        json!({ "file": self.file["id"] })
    }

    fn add(&mut self, change: Value) {
        let fields = json!({ "file": self.file["id"], "change": change });
        self.tab.ask("change.add", fields);
    }

    /// The first record gets this text.
    fn change(&mut self, text: &str) {
        self.add(set("0", json!([]), text));
    }

    fn pending(&mut self) -> usize {
        let list = self.tab.ask("change.list", self.of_file());
        list["changes"].as_array().expect("a list").len()
    }

    fn send(&mut self, path: &str, overwrite: bool) -> u64 {
        let fields = json!({ "file": self.file["id"], "path": path, "overwrite": overwrite });
        self.tab.send("save.as", fields)
    }

    /// Saves under another name, which works, and goes on in the new file.
    fn save_as(&mut self, path: &str, overwrite: bool) -> Value {
        let id = self.send(path, overwrite);
        self.saved(id)
    }

    fn saved(&mut self, id: u64) -> Value {
        let answer = self.tab.answer(id);
        assert_eq!(answer.get("ev"), None, "{answer}");
        self.file = answer["file"].clone();
        self.wait_for_index();
        self.view = self.tab.view(&self.file);
        answer
    }

    fn error(&mut self, id: u64) -> (String, String) {
        let error = self.tab.answer(id);
        assert_eq!(error["ev"], "error", "it did not fail: {error}");
        let text = |name: &str| error[name].as_str().expect("a text").to_owned();
        (text("code"), text("message"))
    }

    fn not_saved_as(&mut self, path: &str, overwrite: bool) -> (String, String) {
        let id = self.send(path, overwrite);
        self.error(id)
    }

    fn not_saved(&mut self) -> (String, String) {
        let id = self.tab.send("save", self.of_file());
        self.error(id)
    }

    /// Saves in its place, which works, and goes on.
    fn save(&mut self) {
        self.tab.ask("save", self.of_file());
        self.wait_for_index();
        self.view = self.tab.view(&self.file);
    }

    fn end_of_save(&mut self) -> Value {
        self.tab.next_that("the end of a save", |message| {
            message["ev"] == "save.progress" && message["done"] == true
        })
    }

    /// The texts of the first records of the file.
    fn texts(&mut self) -> Vec<Value> {
        let view = self.tab.view(&self.file);
        let window = self.tab.window(&view, json!({ "fraction": 0 }), 1, 50);
        each(&window, "text")
    }
}

fn set(id: &str, path: Value, text: &str) -> Value {
    json!({ "kind": "set", "container": [], "id": id, "path": path, "text": text })
}

fn insert(after: &str, text: &str) -> Value {
    json!({ "kind": "insert", "container": [], "after": after, "text": text })
}

fn said(code: &str, text: &Text) -> (String, String) {
    (code.to_owned(), text.as_str().to_owned())
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).expect("a file")
}

/// The bytes of a file and the time of its last change.
fn facts(path: &Path) -> (Vec<u8>, SystemTime) {
    let time = fs::metadata(path).and_then(|facts| facts.modified());
    (fs::read(path).expect("a file"), time.expect("a time"))
}

fn shown(path: &Path) -> String {
    shown_path(path)
}

/// The names in the folder of the files.
fn names(server: &Server) -> Vec<String> {
    names_at(server.path("x").parent().expect("a folder"))
}

fn names_at(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).expect("the folder");
    let names = entries.map(|entry| entry.expect("an entry").file_name());
    let mut names: Vec<String> = names
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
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

// ------------------------------------------------------------------ Save as

/// The reason is that of the system: nobody has put another file there. On Windows a folder
/// with an open file stays where it is.
#[cfg(not(windows))]
#[test]
fn a_folder_that_goes_away_during_the_save() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let server = server(Hooks {
        save_watch: held_at(SaveStep::Rename, &gate),
        ..Hooks::default()
    });
    fs::create_dir(server.path("folder")).expect("a folder");
    let mut page = Page::new(&server, "a.jsonl", "1\n");
    page.change("2");
    let id = page.send("folder/b.jsonl", false);
    wait_until("the rename", || gate.waiting() == 1);
    fs::rename(server.path("folder"), server.path("moved")).expect("it moves");
    gate.open();
    let path = shown(&server.path("folder/b.jsonl"));
    let reason = fs::metadata(&path).expect_err("nothing is there");
    let expected = said("write_failed", &files::cannot_be_written(&*path, reason));
    assert_eq!(page.error(id), expected);
    assert_eq!(page.pending(), 1);
    assert_eq!(read(&server.path("a.jsonl")), "1\n");
}

#[test]
fn save_as_moves_the_file() {
    let server = Place::new().start_with(&[], quiet(Hooks::default()));
    let old = "{\"n\":1}\n{\"n\":2}\n{\"n\":3}\n";
    let mut page = Page::new(&server, "a.jsonl", old);
    let mut other = page.beside(&server);
    let before = facts(&server.path("a.jsonl"));
    // Where both tabs are: at the last record, before which one comes and one goes.
    for page in [&mut page, &mut other] {
        let view = page.view["id"].clone();
        page.tab.ask(
            "view.hint",
            json!({ "view": view, "anchor": "16", "keep": ["0", "8", "16"] }),
        );
    }
    page.add(set("0", json!(["n"]), "11"));
    page.add(json!({ "kind": "delete", "container": [], "id": "8" }));
    page.add(insert("8", "{\"n\":25}"));
    page.forget();
    other.forget();

    let new = shown(&server.path("b.jsonl"));
    let id = page.send(&new, false);
    let answer = page.tab.answer(id);
    let text = "{\"n\":11}\n{\"n\":25}\n{\"n\":3}\n";
    assert_eq!(read(&server.path("b.jsonl")), text);
    assert_eq!(facts(&server.path("a.jsonl")), before);
    assert_eq!(names(&server), ["a.jsonl", "b.jsonl"]);
    // The same id with the new path.
    let file = &answer["file"];
    assert_eq!(
        (&file["id"], &file["path"], &file["name"]),
        (&page.file["id"], &json!(new), &json!("b.jsonl"))
    );
    assert_eq!((&file["pending"], &file["records"]), (&json!(0), &json!(3)));
    assert_eq!(file["size"], text.len());
    for (page, is_asker) in [(&mut page, true), (&mut other, false)] {
        page.tab.ask("hello", json!({}));
        let end = page.end_of_save();
        assert_eq!(end.get("failed"), None);
        let anchor = &end["anchors"][0];
        assert_eq!(
            (&anchor["view"], &anchor["anchor"], &anchor["container"]),
            (&page.view["id"], &json!("18"), &json!([]))
        );
        assert_eq!(anchor["ids"], json!({ "0": "0", "16": "18" }));
        let told = page.tab.event("files.updated");
        assert_eq!(told["files"].as_array().map(Vec::len), Some(1));
        assert_eq!(told["files"][0]["path"], new, "{is_asker}");
        // Everything of it was in line before the question: nothing is late.
        assert!(!page.tab.names().contains(&"\"save.late\"".to_owned()));
        page.file = told["files"][0].clone();
    }

    // Both go on in the new file, and what is done there can be undone there.
    assert_eq!(page.pending(), 0);
    assert_eq!(other.texts().len(), 3);
    other.change("{\"n\":12}");
    assert_eq!(page.texts()[0], "{\"n\":12}");
    page.tab.ask("change.undo", page.of_file());
    page.tab.ask("change.redo", page.of_file());
    assert_eq!(other.texts()[0], "{\"n\":12}");
    page.save();
    assert_eq!(
        read(&server.path("b.jsonl")),
        text.replacen("{\"n\":11}", "{\"n\":12}", 1)
    );
    assert_eq!(facts(&server.path("a.jsonl")), before);
    // The old one can be opened again: it is another file now.
    let again = other.tab.open(&shown(&server.path("a.jsonl")));
    assert_ne!(again["id"], page.file["id"]);
    // As after opening it, it is the first of the recent files.
    let recent = page.tab.ask("fs.recent", json!({}));
    assert_eq!(recent["files"][1]["path"], new, "{recent}");
}

#[test]
fn some_targets_are_refused() {
    let place = Place::new();
    let server = place.start_with(&[], quiet(Hooks::default()));
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    let open = server.write("open.jsonl", "7\n");
    page.tab.open(&open);
    server.write("there.jsonl", "8\n");
    fs::create_dir(server.path("folder")).expect("a folder");
    page.change("3");
    let at = |name: &str| shown(&server.path(name));
    let gone = at("gone/b.jsonl");
    let below_a_file = at("a.jsonl/b.jsonl");
    let unwritten = |path: &str| {
        let error = fs::metadata(path).expect_err("nothing is there");
        files::cannot_be_written(path, error)
    };
    let (without_a_folder, in_a_file) = (unwritten(&gone), unwritten(&below_a_file));
    let folder =
        files::cannot_be_written(&*at("folder"), io::Error::other(files::A_FOLDER.as_str()));
    let refused = [
        (
            "there.jsonl".to_owned(),
            false,
            said("exists", &files::exists("there.jsonl")),
        ),
        (
            at("a.jsonl"),
            false,
            said("cannot_replace", &saving::OWN_NAME),
        ),
        (
            at("a.jsonl"),
            true,
            said("cannot_replace", &saving::OWN_NAME),
        ),
        (
            open.clone(),
            false,
            said("write_failed", &saving::target_is_open("open.jsonl")),
        ),
        (
            open.clone(),
            true,
            said("write_failed", &saving::target_is_open("open.jsonl")),
        ),
        (at("folder"), false, said("write_failed", &folder)),
        (at("folder"), true, said("write_failed", &folder)),
        (gone.clone(), false, said("write_failed", &without_a_folder)),
        (below_a_file.clone(), true, said("write_failed", &in_a_file)),
        (
            at("folder/."),
            true,
            // Windows leaves the point out.
            if cfg!(windows) {
                said("write_failed", &folder)
            } else {
                said("not_found", &paths::NO_FILE_NAME)
            },
        ),
        (String::new(), true, said("not_found", &paths::NO_FILE_NAME)),
    ];
    let before = names(&server);
    for (path, overwrite, expected) in refused {
        assert_eq!(page.not_saved_as(&path, overwrite), expected, "{path}");
        assert_eq!(names(&server), before, "{path}");
    }
    assert_eq!(read(&server.path("a.jsonl")), "1\n2\n");
    assert_eq!(read(Path::new(&open)), "7\n");
    assert_eq!(page.pending(), 1);
    // With `overwrite` it takes the place of the file that is there. The path can be relative.
    page.save_as("there.jsonl", true);
    assert_eq!(read(&server.path("there.jsonl")), "3\n2\n");
    assert_eq!(page.texts(), ["3", "2"]);
}

/// Another tab opens the target while the save writes: by its name, through a link, and by a
/// second name of the same file.
#[test]
fn a_target_that_is_opened_meanwhile() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let server = server(Hooks {
        save_watch: held_at(SaveStep::Write(0), &gate),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    page.change("3");
    let b = server.write("b.jsonl", "7\n");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&b, server.path("link.jsonl")).expect("a link");
    #[cfg(not(unix))]
    server.write("link.jsonl", "7\n");
    fs::hard_link(&b, server.path("second.jsonl")).expect("a second name");
    let ways = if cfg!(unix) {
        &["b.jsonl", "link.jsonl", "second.jsonl"][..]
    } else {
        &["b.jsonl"]
    };
    for name in ways {
        gate.close();
        let id = page.send(&b, true);
        wait_until("the save", || gate.waiting() == 1);
        let mut other = server.tab();
        let opened = other.open(&shown(&server.path(name)));
        gate.open();
        let expected = said("write_failed", &saving::target_is_open("b.jsonl"));
        assert_eq!(page.error(id), expected, "{name}");
        assert_eq!(page.end_of_save()["failed"], true);
        assert_eq!(read(Path::new(&b)), "7\n");
        assert_eq!(names(&server).len(), 4, "{:?}", names(&server));
        assert_eq!(page.pending(), 1);
        other.ask("file.close", json!({ "file": opened["id"] }));
    }
    page.save_as(&b, true);
    assert_eq!(read(Path::new(&b)), "3\n2\n");
    // The second name is another file from now on.
    assert_eq!(read(&server.path("second.jsonl")), "7\n");
}

/// From the last moment on nobody can open the target, on a disk that takes long for the
/// rename: what they read there would be gone in a moment. They get the new file.
#[test]
fn a_target_that_is_opened_at_the_rename() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let next: Arc<Mutex<Option<io::ErrorKind>>> = Arc::default();
    let (fault, held) = (Arc::clone(&next), gate.clone());
    let server = server(Hooks {
        save_watch: watch(move |step| {
            if step == SaveStep::Rename {
                held.wait(&Cancel::new());
                let fault = fault.lock().expect("no panic").take();
                return fault.map_or(Ok(()), |kind| Err(kind.into()));
            }
            Ok(())
        }),
        ..Hooks::default()
    });
    for (round, fault) in [Some(io::ErrorKind::Other), None].into_iter().enumerate() {
        let mut page = Page::new(&server, &format!("a{round}.jsonl"), "1\n2\n");
        page.change("3");
        let mut third = Page::new(&server, &format!("c{round}.jsonl"), "5\n");
        let b = server.write(&format!("b{round}.jsonl"), "7\n");
        *next.lock().expect("no panic") = fault;
        gate.close();
        let id = page.send(&b, true);
        wait_until("the rename", || gate.waiting() == 1);
        let mut other = server.tab();
        let asked = other.send("file.open", json!({ "path": b }));
        let mut stopped = server.tab();
        stopped.send("file.open", json!({ "path": b }));
        // Everybody else goes on.
        assert_eq!(third.texts(), ["5"]);
        let mut fourth = server.tab();
        fourth.open(&server.write("d.jsonl", "6\n"));
        // Two files never get one path, and no export goes there.
        let expected = said(
            "write_failed",
            &saving::target_is_open(format!("b{round}.jsonl")),
        );
        assert_eq!(third.not_saved_as(&b, true), expected);
        let export = json!({ "view": third.view["id"], "format": "jsonl", "path": b,
            "overwrite": true });
        assert_eq!(third.tab.refused("export", export), "write_failed");
        // Who waits can go.
        wait_until("both", || opening(server.running()) == 2);
        drop(stopped);
        wait_until("the end of one", || opening(server.running()) == 1);
        gate.open();
        let opened = if fault.is_some() {
            assert_eq!(page.error(id).0, "write_failed");
            other.answer(asked)["file"].take()
        } else {
            page.saved(id);
            other.answer(asked)["file"].take()
        };
        let is_same = opened["id"] == page.file["id"];
        assert_eq!(is_same, fault.is_none(), "{opened}");
        assert_eq!(opened["path"], b);
        let texts = Page::at(other, opened).texts();
        let expected = if fault.is_some() {
            vec!["7"]
        } else {
            vec!["3", "2"]
        };
        assert_eq!(texts, expected);
    }
}

/// Somebody has begun to read the target before the last moment, and ends during the rename.
#[test]
fn a_target_that_was_just_read() {
    let (gate, reading) = (Gate::new(), Gate::new());
    let _open = [OpenAtEnd(gate.clone()), OpenAtEnd(reading.clone())];
    reading.open();
    let server = server(Hooks {
        save_watch: held_at(SaveStep::Rename, &gate),
        open_gate: Some(reading.clone()),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    page.change("3");
    let b = server.write("b.jsonl", "7\n");
    let c = server.write("c.jsonl", "8\n");
    reading.close();
    let (mut other, mut third) = (server.tab(), server.tab());
    let asked = other.send("file.open", json!({ "path": b }));
    wait_until("the reading", || reading.waiting() == 1);
    let id = page.send(&b, true);
    wait_until("the rename", || gate.waiting() == 1);
    reading.open();
    // So long that the other one has come to its end, too.
    for _ in 0..3 {
        let file = third.open(&c);
        third.ask("file.close", json!({ "file": file["id"] }));
    }
    gate.open();
    page.saved(id);
    let opened = other.answer(asked)["file"].take();
    assert_eq!(opened["id"], page.file["id"], "{opened}");
    let hello = other.ask("hello", json!({}));
    assert_eq!(hello["files"].as_array().map(Vec::len), Some(1));
}

#[test]
fn save_as_with_nothing_pending() {
    let steps = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&steps);
    let server = server(Hooks {
        save_watch: watch(move |_| {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }),
        ..Hooks::default()
    });
    // A document, whose index is made anew, and a mark and blanks that stay.
    let texts = [
        ("a.json", "{ \"list\": [1, [2, 3]],\r\n \"b\" : null }  \n"),
        ("c.jsonl", "\u{feff}1\r\n\r\n  2"),
        ("empty.jsonl", ""),
    ];
    for (name, text) in texts {
        let mut page = Page::new(&server, name, text);
        let mut other = page.beside(&server);
        let new = shown(&server.path(&format!("new-{name}")));
        let view = page.view["id"].clone();
        if name == "c.jsonl" {
            page.tab.ask(
                "view.hint",
                json!({ "view": view, "anchor": "9", "keep": ["9"] }),
            );
        }
        page.save_as(&new, false);
        assert_eq!(read(Path::new(&new)), text);
        assert_eq!(read(&server.path(name)), text);
        assert_eq!(page.file["path"], new);
        for page in [&mut page, &mut other] {
            let end = page.end_of_save();
            assert_eq!(end.get("failed"), None, "{end}");
            if name == "c.jsonl" && end["anchors"][0]["view"] == view {
                assert_eq!(end["anchors"][0]["anchor"], "9");
            }
        }
        // An empty file has nothing to write.
        let all = SaveStep::ALL.len() - usize::from(text.is_empty());
        assert_eq!(steps.swap(0, Ordering::SeqCst), all);
    }
}

/// Whatever goes wrong before the new file has its name, both files are as before, and the
/// changes are pending with their undo.
#[test]
fn every_fault_keeps_both_files() {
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
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    let mut other = page.beside(&server);
    page.change("3");
    page.add(insert("2", "4"));
    page.tab.ask("change.undo", page.of_file());
    let b = server.write("b.jsonl", "7\n");
    let new = shown(&server.path("c.jsonl"));
    let before = [facts(&server.path("a.jsonl")), facts(Path::new(&b))];
    for step in UNTIL_RENAME {
        for (path, overwrite) in [(&b, true), (&new, false)] {
            *next.lock().expect("no panic") = Some(step);
            other.forget();
            let (code, message) = page.not_saved_as(path, overwrite);
            assert!(
                ["write_failed", "read_failed"].contains(&&*code),
                "{step:?}"
            );
            assert!(message.contains("a fault"), "{message}");
            assert_eq!(*next.lock().expect("no panic"), None, "{step:?}");
            for page in [&mut page, &mut other] {
                assert_eq!(page.end_of_save()["failed"], true, "{step:?}");
            }
            let now = [facts(&server.path("a.jsonl")), facts(Path::new(&b))];
            assert_eq!(now, before, "{step:?}");
            assert_eq!(names(&server), ["a.jsonl", "b.jsonl"], "{step:?}");
            assert_eq!(page.texts(), ["3", "2"]);
        }
    }
    page.tab.ask("change.redo", page.of_file());
    page.save_as(&b, true);
    assert_eq!(read(Path::new(&b)), "3\n2\n4\n");
    // Behind the rename nothing is a fault of the save.
    for step in [SaveStep::SyncFolder, SaveStep::LookBack] {
        *next.lock().expect("no panic") = Some(step);
        page.change("5");
        let to = if step == SaveStep::LookBack {
            "d.jsonl"
        } else {
            "e.jsonl"
        };
        page.save_as(to, false);
        assert_eq!(read(&server.path(to)), "5\n2\n4\n");
    }
}

#[test]
fn a_save_as_can_be_stopped() {
    let next: Arc<Mutex<Option<SaveStep>>> = Arc::default();
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let (at, held) = (Arc::clone(&next), gate.clone());
    let server = server(Hooks {
        save_watch: watch(move |step| {
            if *at.lock().expect("no panic") == Some(step) {
                held.wait(&Cancel::new());
            }
            Ok(())
        }),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    page.change("3");
    for step in UNTIL_RENAME {
        *next.lock().expect("no panic") = Some(step);
        gate.close();
        let id = page.send("b.jsonl", false);
        wait_until("the save", || gate.waiting() == 1);
        page.tab.ask("cancel", json!({ "target": id }));
        gate.open();
        if [SaveStep::LastLook, SaveStep::Rename].contains(&step) {
            page.saved(id);
            assert_eq!(names(&server), ["a.jsonl", "b.jsonl"]);
            // Once more, from there.
            let fields = page.of_file();
            page.tab.ask("file.close", fields);
            fs::remove_file(server.path("b.jsonl")).expect("it goes");
            page = Page::of(server.tab(), &shown(&server.path("a.jsonl")));
            page.change("3");
            continue;
        }
        assert_eq!(page.error(id).0, "cancelled", "{step:?}");
        assert_eq!(page.end_of_save()["failed"], true);
        assert_eq!(names(&server), ["a.jsonl"], "{step:?}");
        assert_eq!(page.pending(), 1);
    }
}

#[test]
fn nothing_changes_during_a_save_as() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let server = server(Hooks {
        save_watch: held_at(SaveStep::Write(0), &gate),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    page.change("3");
    let id = page.send("b.jsonl", false);
    wait_until("the save", || gate.waiting() == 1);
    let mut other = page.beside(&server);
    let of_file = page.of_file();
    for page in [&mut page, &mut other] {
        for (op, more) in [
            ("save", json!({})),
            ("save.as", json!({ "path": "c.jsonl" })),
            ("change.undo", json!({})),
            ("file.close", json!({ "drop": 9 })),
            ("file.reload", json!({ "drop": 9 })),
        ] {
            let mut fields = of_file.clone();
            for (name, value) in more.as_object().expect("an object") {
                fields[name] = value.clone();
            }
            assert_eq!(page.tab.refused(op, fields), "saving", "{op}");
        }
        assert_eq!(page.texts(), ["3", "2"]);
    }
    // The tab that asked goes. The save goes on.
    drop(page);
    gate.open();
    assert_eq!(other.end_of_save().get("failed"), None);
    let told = other.tab.next_that("the new path", |message| {
        message["ev"] == "files.updated" && message["files"][0]["name"] == "b.jsonl"
    });
    other.file = told["files"][0].clone();
    assert_eq!(other.texts(), ["3", "2"]);
    assert_eq!(names(&server), ["a.jsonl", "b.jsonl"]);
    let _ = id;
}

/// Two files are saved to one path at the same time. One has it, and the other is as before.
#[test]
fn two_files_to_one_path() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let server = server(Hooks {
        save_watch: held_at(SaveStep::CompareAgain, &gate),
        ..Hooks::default()
    });
    for round in 0..20 {
        gate.close();
        let names = ["a", "b", "to"].map(|name| format!("{name}{round}.jsonl"));
        let mut pages = [0, 1].map(|at| {
            let mut page = Page::new(&server, &names[at], format!("{at}\n"));
            page.change(&format!("{}", 5 + at));
            page
        });
        let overwrite = round % 2 == 0;
        if overwrite {
            server.write(&names[2], "old\n");
        }
        let ids = pages.each_mut().map(|page| page.send(&names[2], overwrite));
        wait_until("both", || gate.waiting() == 2);
        gate.open();
        let answers = [0, 1].map(|at| pages[at].tab.answer(ids[at]));
        let ended: Vec<bool> = answers.iter().map(|it| it.get("ev").is_none()).collect();
        assert_eq!(ended.iter().filter(|is| **is).count(), 1, "{answers:?}");
        let (won, lost) = if ended[0] { (0, 1) } else { (1, 0) };
        let code = answers[lost]["code"].as_str().expect("a code");
        assert!(["exists", "write_failed"].contains(&code), "{answers:?}");
        assert_eq!(read(&server.path(&names[2])), format!("{}\n", 5 + won));
        assert_eq!(pages[lost].pending(), 1);
        assert_eq!(pages[lost].texts(), [format!("{}", 5 + lost)]);
        let hello = pages[0].tab.ask("hello", json!({}));
        let paths = hello["files"].as_array().expect("a list").iter();
        let mut paths: Vec<_> = paths.map(|file| file["path"].to_string()).collect();
        paths.sort();
        let count = paths.len();
        paths.dedup();
        assert_eq!(paths.len(), count, "two files have one path");
    }
}

#[cfg(unix)]
#[test]
fn odd_targets() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

    let server = server(Hooks::default());
    let link = |to: &Path, name: &str| symlink(to, server.path(name)).expect("a link");
    let start = |text: &str| {
        let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
        page.change(text);
        page
    };
    let stop = |mut page: Page| {
        assert_eq!(read(&server.path("a.jsonl")), "1\n2\n");
        let fields = page.of_file();
        page.tab.ask("file.close", fields);
    };

    // A link to a file: that file is replaced, and the link stays.
    let mut page = start("3");
    server.write("end.jsonl", "7\n");
    fs::set_permissions(server.path("end.jsonl"), fs::Permissions::from_mode(0o640))
        .expect("a mode");
    link(&server.path("end.jsonl"), "link.jsonl");
    assert_eq!(page.not_saved_as("link.jsonl", false).0, "exists");
    page.save_as("link.jsonl", true);
    assert_eq!(page.file["path"], shown(&server.path("end.jsonl")));
    assert_eq!(read(&server.path("end.jsonl")), "3\n2\n");
    assert!(server.path("link.jsonl").is_symlink());
    let mode = fs::metadata(server.path("end.jsonl"))
        .expect("a file")
        .mode();
    assert_eq!(mode & 0o777, 0o640);
    stop(page);

    // A link to the file itself, and a second name of it.
    let mut page = start("4");
    link(&server.path("a.jsonl"), "own.jsonl");
    fs::hard_link(server.path("a.jsonl"), server.path("second.jsonl")).expect("a name");
    for name in ["own.jsonl", "second.jsonl"] {
        let expected = said("cannot_replace", &saving::OWN_NAME);
        assert_eq!(page.not_saved_as(name, true), expected, "{name}");
    }

    // A link to nothing is there, and is replaced itself.
    link(&server.path("nothing.jsonl"), "to-nothing.jsonl");
    assert_eq!(page.not_saved_as("to-nothing.jsonl", false).0, "exists");
    page.save_as("to-nothing.jsonl", true);
    assert!(!server.path("to-nothing.jsonl").is_symlink());
    assert!(!server.path("nothing.jsonl").exists());
    stop(page);

    // A folder that is a link.
    let mut page = start("5");
    fs::create_dir(server.path("real")).expect("a folder");
    link(&server.path("real"), "folder");
    page.save_as("folder/b.jsonl", false);
    assert_eq!(page.file["path"], shown(&server.path("real/b.jsonl")));
    assert_eq!(read(&server.path("real/b.jsonl")), "5\n2\n");
    stop(page);

    // The longest name, and one that is longer by one byte.
    let mut page = start("6");
    let longest = format!("{}.jsonl", "n".repeat(249));
    let (code, _) = page.not_saved_as(&format!("n{longest}"), false);
    assert_eq!(code, "write_failed");
    page.save_as(&longest, false);
    assert_eq!(page.file["name"], longest);
    assert_eq!(read(&server.path(&longest)), "6\n2\n");
    page.change("66");
    page.save();
    assert_eq!(read(&server.path(&longest)), "66\n2\n");
    stop(page);

    // A file that another program is at work with.
    let mut page = start("7");
    let held = fs::File::open(server.write("held.jsonl", "9\n")).expect("it opens");
    held.lock().expect("a lock");
    let expected = said("locked", &saving::LOCKED);
    assert_eq!(page.not_saved_as("held.jsonl", true), expected);
    assert_eq!(read(&server.path("held.jsonl")), "9\n");
    // Closing alone would leave the lock to a program that another test starts in this instant.
    held.unlock().expect("it is given back");
    drop(held);
    page.save_as("held.jsonl", true);
    stop(page);

    // A pipe has no bytes that could be replaced, and nobody waits for its other end.
    let mut page = start("8");
    let made = std::process::Command::new("mkfifo")
        .arg(server.path("pipe"))
        .status();
    assert!(made.expect("mkfifo is there").success());
    let (code, message) = page.not_saved_as("pipe", true);
    assert_eq!(code, "write_failed");
    assert!(message.ends_with(files::NOT_REGULAR.as_str()), "{message}");

    // Another file system.
    let elsewhere = tempfile::tempdir_in("/dev/shm");
    let Ok(elsewhere) = elsewhere else {
        eprintln!("left out: there is no second file system");
        return;
    };
    let other = fs::metadata(elsewhere.path()).expect("a folder").dev();
    assert_ne!(
        other,
        fs::metadata(server.path("a.jsonl")).expect("a file").dev()
    );
    let path = fs::canonicalize(elsewhere.path())
        .expect("a path")
        .join("b.jsonl");
    page.save_as(&shown(&path), false);
    assert_eq!(read(&path), "8\n2\n");
    assert_eq!(names_at(elsewhere.path()), ["b.jsonl"]);
    stop(page);
}

/// Another byte, and the time as before.
fn change_quietly(path: &Path, at: u64, text: &str) {
    let time = facts(path).1;
    let mut file = OpenOptions::new().write(true).open(path).expect("a file");
    file.seek(SeekFrom::Start(at)).expect("it is there");
    file.write_all(text.as_bytes()).expect("it is written");
    file.set_modified(time).expect("a time");
}

fn append(path: &Path, text: &str) {
    let mut file = OpenOptions::new().append(true).open(path).expect("a file");
    file.write_all(text.as_bytes()).expect("it is written");
}

#[test]
fn a_file_that_is_gone_or_changed() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    gate.open();
    let late: Arc<Mutex<Option<PathBuf>>> = Arc::default();
    let moved: Arc<Mutex<Option<PathBuf>>> = Arc::default();
    let (held, comes, moves) = (gate.clone(), Arc::clone(&late), Arc::clone(&moved));
    let server = server(Hooks {
        save_watch: watch(move |step| {
            if step == SaveStep::Write(0) {
                held.wait(&Cancel::new());
            }
            // All is copied.
            if step == SaveStep::CompareAgain
                && let Some(path) = moves.lock().expect("no panic").take()
            {
                change_quietly(&path, 100_000, "9");
                append(&path, "6\n");
            }
            if step == SaveStep::Rename
                && let Some(path) = comes.lock().expect("no panic").take()
            {
                fs::write(path, "theirs\n")?;
            }
            Ok(())
        }),
        ..Hooks::default()
    });
    let path = server.path("a.jsonl");
    let mut round = 0;
    let mut start = || {
        round += 1;
        let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
        page.change("3");
        (page, format!("new{round}.jsonl"))
    };
    let close = |mut page: Page, drop: bool| {
        let mut fields = page.of_file();
        if drop {
            let list = page.tab.ask("change.list", page.of_file());
            fields["drop"] = list["rev"].clone();
        }
        page.tab.ask("file.close", fields);
    };

    // Deleted: it can be saved elsewhere, and onto its own path, where nothing is.
    let (mut page, new) = start();
    fs::remove_file(&path).expect("it goes");
    assert_eq!(page.not_saved().0, "changed");
    page.save_as(&new, false);
    assert_eq!(read(&server.path(&new)), "3\n2\n");
    assert!(!path.exists());
    close(page, false);
    for overwrite in [false, true] {
        let (mut page, _) = start();
        fs::remove_file(&path).expect("it goes");
        page.save_as("a.jsonl", overwrite);
        assert_eq!(read(&path), "3\n2\n");
        assert_eq!(page.texts(), ["3", "2"]);
        // It is a file like any other again.
        page.change("4");
        page.save();
        assert_eq!(read(&path), "4\n2\n");
        close(page, false);
    }

    // Somebody puts a file there while the save writes: that one stays.
    for overwrite in [false, true] {
        let (mut page, _) = start();
        fs::remove_file(&path).expect("it goes");
        gate.close();
        let id = page.send("a.jsonl", overwrite);
        wait_until("the save", || gate.waiting() == 1);
        fs::write(&path, "theirs\n").expect("it is written");
        gate.open();
        assert_eq!(page.error(id), said("cannot_replace", &saving::OWN_NAME));
        assert_eq!(read(&path), "theirs\n");
        close(page, true);
    }

    // Also when it comes in the last moment, right before the new file gets its name.
    let (mut page, _) = start();
    fs::remove_file(&path).expect("it goes");
    *late.lock().expect("no panic") = Some(path.clone());
    assert_eq!(page.not_saved_as("a.jsonl", true).0, "exists");
    assert_eq!(read(&path), "theirs\n");
    close(page, true);

    // Replaced by another file: the opened one can still be read.
    let (mut page, new) = start();
    let other = server.write("other.jsonl", "9\n");
    fs::rename(other, &path).expect("it is replaced");
    assert_eq!(page.not_saved_as("a.jsonl", true).0, "cannot_replace");
    page.save_as(&new, false);
    assert_eq!(read(&server.path(&new)), "3\n2\n");
    assert_eq!(read(&path), "9\n");
    close(page, false);

    // Changed in its place: the bytes are gone, before the save and during it.
    let (mut page, new) = start();
    fs::write(&path, "5\n6\n7\n").expect("it is written");
    page.forget();
    assert_eq!(page.not_saved_as(&new, false).0, "changed");
    // The tabs hear of it first: the dialog looks whether Save as can be offered.
    let told = page.tab.event("file.changed");
    assert_eq!(told["canSaveAs"], false);
    // Also when it is deleted after that.
    fs::remove_file(&path).expect("it goes");
    assert_eq!(page.not_saved_as(&new, false).0, "changed");
    close(page, true);
    let (mut page, new) = start();
    gate.close();
    let id = page.send(&new, false);
    wait_until("the save", || gate.waiting() == 1);
    fs::write(&path, "5\n6\n7\n").expect("it is written");
    gate.open();
    assert_eq!(page.error(id).0, "changed");
    assert_eq!(page.tab.event("file.changed")["canSaveAs"], false);
    assert!(!server.path(&new).exists());
    close(page, true);

    // Changed in a way that neither its size nor its time tells, which a save has found.
    let (mut page, new) = start();
    change_quietly(&path, 0, "9");
    assert_eq!(page.not_saved().0, "changed");
    page.forget();
    assert_eq!(page.not_saved_as(&new, false).0, "changed");
    // Nothing is written, so nothing is told.
    page.tab.settle();
    let names = page.tab.names();
    assert!(
        !names.iter().any(|name| name.contains("save.")),
        "{names:?}"
    );
    close(page, true);

    // The same in the middle of a log, together with growth, while the save writes. It has
    // grown before, too, and nobody asks whether to save anyway: there is no answer to that.
    let mut page = Page::new(&server, "a.jsonl", numbered_lines(20_000));
    page.change("3");
    append(&path, "4\n");
    *moved.lock().expect("no panic") = Some(path.clone());
    assert_eq!(page.not_saved_as("middle.jsonl", false).0, "changed");
    assert!(!server.path("middle.jsonl").exists());
    close(page, true);

    // A log that grows: nobody is asked. What came before the save is in both, what comes
    // while it writes only in the old one, which goes on.
    let (mut page, new) = start();
    append(&path, "4\n");
    gate.close();
    let id = page.send(&new, false);
    wait_until("the save", || gate.waiting() == 1);
    append(&path, "5\n");
    gate.open();
    page.saved(id);
    append(&path, "6\n");
    assert_eq!(read(&server.path(&new)), "3\n2\n4\n");
    assert_eq!(read(&path), "1\n2\n4\n5\n6\n");
    assert_eq!(page.texts(), ["3", "2", "4"]);
    page.forget();
    assert!(!page.tab.names().contains(&"\"save.late\"".to_owned()));
}

/// With the watcher: the new file is followed in its folder, and the old one no more.
#[test]
fn the_new_file_is_watched() {
    let hooks = Hooks {
        no_watcher: false,
        ..quiet(Hooks::default())
    };
    let server = Place::new().start_with(&[], hooks);
    fs::create_dir(server.path("folder")).expect("a folder");
    let mut page = Page::new(&server, "a.jsonl", "1\n2\n");
    page.change("3");
    page.save_as("folder/b.jsonl", false);
    page.forget();
    fs::write(server.path("a.jsonl"), "9\n9\n9\n").expect("it is written");
    append(&server.path("folder/b.jsonl"), "4\n");
    let told = page.tab.event("file.changed");
    assert_eq!(
        (&told["what"], &told["added"]),
        (&json!("grown"), &json!(1))
    );
    fs::remove_file(server.path("folder/b.jsonl")).expect("it goes");
    assert_eq!(page.tab.event("file.changed")["what"], "gone");
    // Nobody looks at the old one any more.
    page.tab.settle();
    assert!(!page.tab.names().contains(&"\"file.changed\"".to_owned()));
}

/// The new file has its name, and nobody can read it. The old one does not come back with its
/// changes: they are in the new one.
#[test]
fn a_new_file_that_nobody_can_read() {
    let faults = Arc::new(AtomicUsize::new(0));
    // The save has not ended when it has answered.
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    gate.open();
    let place = Place::new();
    let path = place.write("a.jsonl", "1\n2\n");
    let server = place.start_with(
        &["--session", "s"],
        quiet(Hooks {
            saved_faults: Some(Arc::clone(&faults)),
            swap: held_behind(&gate),
            ..Hooks::default()
        }),
    );
    let mut page = Page::of(server.tab(), &path);
    page.change("3");
    // Once: it is read by its path.
    faults.store(1, Ordering::SeqCst);
    page.save_as("b.jsonl", false);
    assert_eq!(page.texts(), ["3", "2"]);
    assert_eq!(page.file["path"], shown(&server.path("b.jsonl")));
    page.change("4");
    page.forget();
    faults.store(2, Ordering::SeqCst);
    gate.close();
    assert_eq!(page.not_saved_as("c.jsonl", false).0, "internal");
    assert_eq!(page.end_of_save().get("failed"), None);
    let session = page.tab.event("session.updated")["session"].take();
    let new = shown(&server.path("c.jsonl"));
    assert_eq!(session["missing"][0]["path"], new);
    assert_eq!(session["missing"].as_array().map(Vec::len), Some(1));
    assert_eq!(read(&server.path("a.jsonl")), "1\n2\n");
    assert_eq!(read(&server.path("b.jsonl")), "3\n2\n");
    assert_eq!(read(&server.path("c.jsonl")), "4\n2\n");
    page.tab
        .ask("session.mend", json!({ "files": [new], "how": "open" }));
    let hello = page.tab.ask("hello", json!({}));
    assert_eq!(hello["files"][0]["path"], new);
    assert_eq!(hello["session"]["missing"], json!([]));
    gate.open();
    let mut other = Page::at(server.tab(), hello["files"][0].clone());
    assert_eq!(other.texts(), ["4", "2"]);
}

/// Holds each save when the new file is in its place here, and before the session knows it.
fn held_behind(gate: &Gate) -> Option<Arc<dyn Fn(bool) + Send + Sync>> {
    let gate = gate.clone();
    Some(Arc::new(move |has_ended| {
        if has_ended {
            gate.wait(&Cancel::new());
        }
    }))
}

/// The file is saved again while the first save is still ending: that one does not give the
/// path of the second away.
#[test]
fn a_second_save_as_keeps_its_path() {
    let (first, second) = (Gate::new(), Gate::new());
    let _open = [OpenAtEnd(first.clone()), OpenAtEnd(second.clone())];
    second.open();
    let server = server(Hooks {
        swap: held_behind(&first),
        save_watch: held_at(SaveStep::Rename, &second),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "a.jsonl", "1\n");
    let mut other = Page::new(&server, "other.jsonl", "5\n");
    page.save_as("b.jsonl", false);
    second.close();
    let id = page.send("c.jsonl", false);
    wait_until("the second rename", || second.waiting() == 1);
    first.open();
    // The end of the first one.
    let until = std::time::Instant::now() + support::PATIENCE;
    let b = json!(shown(&server.path("b.jsonl"))).to_string();
    while !other
        .tab
        .ask("fs.recent", json!({}))
        .to_string()
        .contains(&b)
    {
        assert!(
            std::time::Instant::now() < until,
            "the first save does not end"
        );
    }
    let expected = said("write_failed", &saving::target_is_open("c.jsonl"));
    assert_eq!(other.not_saved_as("c.jsonl", true), expected);
    second.open();
    page.saved(id);
    assert_eq!(read(&server.path("c.jsonl")), "1\n");
}

// ------------------------------------------------------------------- copies

/// The program with standard input, and a page with what came of it.
fn piped(args: &[&str], has_ended: bool) -> (Program, Option<impl Write>, Page) {
    let args = [&["--port", "0", "--from-pipe"], args].concat();
    let (program, mut input) = Program::piped(Place::new(), &args);
    input.write_all(b"1\n2\n").expect("somebody reads");
    let input = (!has_ended).then_some(input);
    let (mut tab, _) = program.greeted_tab();
    let word = if has_ended { "ended" } else { "arriving" };
    let hello = hello_that(&mut tab, "the input", |hello| {
        let file = &hello["files"][0];
        file["input"] == word && file["records"] == 2
    });
    let page = Page::at(tab, hello["files"][0].clone());
    (program, input, page)
}

/// The folder of the only session.
fn session_folder(place: &Place) -> PathBuf {
    support::session::only(place)
}

/// The names in the folder of copies of a session, without those of the name files.
fn copies_in(session: &Path) -> Vec<String> {
    let mut names = names_at(&session.join("copies"));
    names.retain(|name| !name.ends_with(".name"));
    names
}

#[test]
fn piped_data_is_saved_elsewhere() {
    for (session, has_ended) in [(false, true), (false, false), (true, true), (true, false)] {
        let what = format!("session: {session}, ended: {has_ended}");
        let args: &[&str] = if session { &["--session", "s"] } else { &[] };
        let (program, mut input, mut page) = piped(args, has_ended);
        let copy = PathBuf::from(page.file["path"].as_str().expect("a path"));
        page.change("3");
        // This is the program itself, which has Save switched off on Windows.
        if session && has_ended && !cfg!(windows) {
            page.save();
            assert_eq!(read(&copy), "3\n2\n");
            let hello = page.tab.ask("hello", json!({}));
            assert_eq!(hello["files"][0]["input"], "ended");
            page.change("4");
        } else {
            let text = if cfg!(windows) {
                &saving::NEVER_TRIED
            } else if has_ended {
                &saving::COPY_PIPED
            } else {
                &saving::COPY_ARRIVING
            };
            assert_eq!(page.not_saved(), said("cannot_replace", text), "{what}");
            assert_eq!(read(&copy), "1\n2\n");
            page.change("4");
        }
        page.forget();
        page.save_as("b.jsonl", false);
        let new = program.place.path("b.jsonl");
        assert_eq!(read(&new), "4\n2\n", "{what}");
        assert_eq!(
            (&page.file["name"], page.file.get("input")),
            (&json!("b.jsonl"), None)
        );
        // The reading ends with the copy, so what comes later is in no file. That is told.
        page.tab.settle();
        let is_told = page.tab.names().contains(&"\"save.late\"".to_owned());
        assert_eq!(is_told, !has_ended, "{what}");
        support::session::wait_gone(&copy);
        if let Some(input) = &mut input {
            // Nobody reads it, or it fails: nothing of it comes into the new file.
            let _ = input.write_all(b"5\n");
        }
        page.change("6");
        if cfg!(windows) {
            let never = said("cannot_replace", &saving::NEVER_TRIED);
            assert_eq!(page.not_saved(), never, "{what}");
        } else {
            page.save();
            assert_eq!(read(&new), "6\n2\n", "{what}");
        }
        drop(page);
        if session {
            let place = Arc::clone(&program.place);
            wait_until("the state", || {
                names_in(&state_in(&session_folder(&place))) == ["b.jsonl"]
            });
        }
    }
}

/// What arrives while the save writes is in the copy that goes, and not in the new file.
#[test]
fn piped_data_that_arrives_during_the_save() {
    let (program, input, mut page) = piped(&[], false);
    let mut input = input.expect("it is open");
    // Large enough that the save takes a while on the way.
    input
        .write_all(numbered_lines(200_000).as_bytes())
        .expect("somebody reads");
    hello_that(&mut page.tab, "the lines", |hello| {
        hello["files"][0]["records"] == 200_002
    });
    page.forget();
    let id = page.send("b.jsonl", false);
    // From here on the save knows what it writes.
    page.tab.event("save.progress");
    input.write_all(b"7\n").expect("somebody reads");
    drop(input);
    page.saved(id);
    page.tab.event("save.late");
    let text = format!("1\n2\n{}", numbered_lines(200_000));
    assert!(read(&program.place.path("b.jsonl")) == text);
}

/// Drops a file into the page and opens the copy.
fn dropped(server: &Server, tab: Tab, text: &str) -> Page {
    let answer = server.upload("events.jsonl", text.as_bytes());
    let answer: Value = serde_json::from_str(&answer.text()).expect("an answer");
    Page::of(tab, answer["path"].as_str().expect("a path"))
}

#[test]
fn a_dropped_copy_is_saved_elsewhere() {
    // Without a session.
    let server = Place::new().start_with(&[], quiet(Hooks::default()));
    let mut page = dropped(&server, server.tab(), "1\n2\n");
    let copy = PathBuf::from(page.file["path"].as_str().expect("a path"));
    page.change("3");
    let expected = said("cannot_replace", &saving::copy_dropped(7));
    assert_eq!(page.not_saved(), expected);
    assert!(page.not_saved().1.contains("After 7 days"));
    assert_eq!(read(&copy), "1\n2\n");
    page.save_as("b.jsonl", false);
    page.change("4");
    // Another bigjson clears the copies, and then the file is closed. A program that
    // another test starts right now has the lock of the copy, too, until its own code begins.
    wait_until("the end of the copy", || {
        let folders = server.place.folders();
        folders.clear_cache().expect("it is cleared");
        !copy.exists()
    });
    page.save();
    page.tab.ask("file.close", page.of_file());
    assert_eq!(read(&server.path("b.jsonl")), "4\n2\n");

    // When the copy is deleted while it is open, it can still be saved elsewhere.
    let mut page = dropped(&server, server.tab(), "5\n");
    page.change("6");
    server.place.folders().clear_cache().expect("it is cleared");
    assert_eq!(page.not_saved().0, "cannot_replace");
    page.save_as("c.jsonl", false);
    assert_eq!(read(&server.path("c.jsonl")), "6\n");

    // With one. The copy goes when the state without it is on the disk.
    let server = Place::new().start_with(&["--session", "s"], quiet(Hooks::default()));
    let mut page = dropped(&server, server.tab(), "1\n2\n");
    let folder = session_folder(&server.place);
    let copy = PathBuf::from(page.file["path"].as_str().expect("a path"));
    assert!(copy.starts_with(&folder));
    page.change("3");
    let expected = said("cannot_replace", &saving::COPY_IN_SESSION);
    assert_eq!(page.not_saved(), expected);
    page.save_as("b.jsonl", false);
    support::session::wait_gone(&copy);
    assert_eq!(copies_in(&folder), Vec::<String>::new());
    page.tab.ask("file.close", page.of_file());
    drop(page);
    let place = server.stop();
    assert_eq!(read(&place.path("b.jsonl")), "3\n2\n");
    assert_eq!(state_in(&folder)["files"], json!([]));
}

/// A session was made from the open files, so it has a copy of its own of a dropped one. The
/// open one is that of the cache, and goes.
#[test]
fn a_file_with_a_copy_in_the_session() {
    let server = Place::new().start_with(&[], quiet(Hooks::default()));
    let mut page = dropped(&server, server.tab(), "1\n2\n");
    page.tab
        .ask("session.create", json!({ "name": "s", "files": "current" }));
    let folder = session_folder(&server.place);
    assert_eq!(copies_in(&folder).len(), 1);
    let view = json!({ "active": page.file["path"],
        "places": [place_in(page.file["path"].as_str().expect("a path"), &json!([]), 0.5)] });
    page.tab.ask("session.save", json!({ "view": view }));
    page.change("3");
    let expected = said("cannot_replace", &saving::COPY_BESIDE_SESSION);
    assert_eq!(page.not_saved(), expected);
    page.save_as("b.jsonl", false);
    let new = shown(&server.path("b.jsonl"));
    wait_until("the end of the copy", || copies_in(&folder).is_empty());
    drop(page);
    let place = server.stop();
    let state = state_in(&folder);
    assert_eq!(names_in(&state), ["b.jsonl"]);
    assert_eq!(state["files"][0]["origin"]["from"], "named");
    let server = place.start_with(&["--session", "s"], quiet(Hooks::default()));
    let hello = server.greeted_tab().1;
    let session = &hello["session"];
    assert_eq!(session["view"]["active"], new);
    assert_eq!(session["view"]["places"][0]["fraction"], 0.5);
    assert_eq!(session["missing"], json!([]));
    assert_eq!(read(Path::new(&new)), "3\n2\n");
}

/// A save goes on while a session is made. What counts is the one that is open at the end.
#[test]
fn a_session_is_made_while_a_save_writes() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let server = server(Hooks {
        save_watch: held_at(SaveStep::Write(0), &gate),
        ..Hooks::default()
    });
    let path = server.write("a.jsonl", "1\n2\n");
    let mut plain = Page::of(server.tab(), &path);
    plain.change("3");
    let id = plain.tab.send("save", plain.of_file());
    wait_until("the save", || gate.waiting() == 1);
    let make = |name: &str| {
        let mut tab = server.tab();
        tab.ask(
            "session.create",
            json!({ "name": name, "files": "current" }),
        );
    };
    make("one");
    gate.open();
    plain.saved(id);
    assert_eq!(read(Path::new(&path)), "3\n2\n");

    // With another name, and another session is open.
    plain.change("4");
    gate.close();
    let id = plain.send("b.jsonl", false);
    wait_until("the save", || gate.waiting() == 1);
    make("two");
    gate.open();
    plain.saved(id);
    let hello = plain.tab.ask("hello", json!({}));
    assert_eq!(hello["session"]["name"], "two");
    drop(plain);
    let place = server.stop();
    let states = all_in(&place.folders().sessions);
    let states = states.iter().map(|folder| state_in(folder));
    let mut names: Vec<_> = states
        .map(|state| (state["name"].to_string(), names_in(&state)))
        .collect();
    names.sort();
    let named = |name: &str, file: &str| (json!(name).to_string(), vec![file.to_owned()]);
    assert_eq!(names, [named("one", "a.jsonl"), named("two", "b.jsonl")]);
}

/// The session that has the copy is left for one that is made from the open files, while the
/// save writes into that copy.
#[test]
fn a_copy_becomes_an_old_one_while_a_save_writes() {
    let (program, _, page) = piped(&["--session", "s"], true);
    let copy = PathBuf::from(page.file["path"].as_str().expect("a path"));
    drop(page);
    // The same session in this process, where the save can be held.
    let folder = session_folder(&program.place);
    let place = Arc::clone(&program.place);
    #[cfg(unix)]
    program.interrupt();
    #[cfg(unix)]
    assert_eq!(program.end().0, Some(0));
    #[cfg(not(unix))]
    drop(program);
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let place = Arc::into_inner(place).expect("nobody else has it");
    let hooks = quiet(Hooks {
        save_watch: held_at(SaveStep::Write(0), &gate),
        ..Hooks::default()
    });
    let server = place.start_with(&["--session", "s"], hooks);
    let (tab, hello) = server.greeted_tab();
    let mut page = Page::at(tab, hello["files"][0].clone());
    assert_eq!(page.file["input"], "ended");
    page.change("3");
    let id = page.tab.send("save", page.of_file());
    wait_until("the save", || gate.waiting() == 1);
    let mut other = server.tab();
    other.ask("session.create", json!({ "name": "t", "files": "current" }));
    gate.open();
    let expected = said("cannot_replace", &saving::COPY_BESIDE_SESSION);
    assert_eq!(page.error(id), expected);
    assert_eq!(page.end_of_save()["failed"], true);
    assert_eq!(page.pending(), 1);
    assert_eq!(read(&copy), "1\n2\n");
    assert_eq!(copies_in(&folder).len(), 1);
    assert_eq!(all_in(&server.place.folders().sessions).len(), 2);
    page.save_as("b.jsonl", false);
    assert_eq!(read(&server.path("b.jsonl")), "3\n2\n");
    // The first session still has its copy.
    assert_eq!(read(&copy), "1\n2\n");
}

#[test]
fn a_target_in_a_folder_of_bigjson() {
    // The time stands still, so nothing but a save could write the state of the session.
    let hooks = quiet(Hooks {
        clock: Some(Clock::new()),
        ..Hooks::default()
    });
    let server = Place::new().start_with(&["--session", "s"], hooks);
    let page = dropped(&server, server.tab(), "1\n2\n");
    let copy = PathBuf::from(page.file["path"].as_str().expect("a path"));
    let mut plain = Page::new(&server, "a.jsonl", "7\n8\n");
    plain.change("9");
    // A session that is not open, somewhere else.
    let theirs = server.path("project/w-12345678");
    fs::create_dir_all(theirs.join("copies")).expect("a folder");
    fs::write(theirs.join("session.jsonl"), "{}\n").expect("a state");
    let folders = server.place.folders();
    fs::create_dir_all(&folders.copies).expect("a folder");
    let session = session_folder(&server.place);
    #[cfg(unix)]
    std::os::unix::fs::symlink(session.join("copies"), server.path("link")).expect("a link");
    #[cfg(unix)]
    std::os::unix::fs::symlink(session.join("session.jsonl"), server.path("state"))
        .expect("a link");
    let mut targets = vec![
        copy.clone(),
        session.join("copies/b.jsonl"),
        session.join("session.jsonl"),
        folders.sessions.join("b.jsonl"),
        folders.copies.join("b.jsonl"),
        folders.config.join("prefs.json"),
        theirs.join("copies/b.jsonl"),
        theirs.join("b.jsonl"),
    ];
    if cfg!(unix) {
        targets.extend(["link/b.jsonl", "state"].map(|name| server.path(name)));
    }
    let state = read(&session.join("session.jsonl"));
    fs::create_dir_all(&folders.config).expect("a folder");
    for target in targets {
        let expected = said("write_failed", &saving::TARGET_IN_OWN_FOLDER);
        assert_eq!(
            plain.not_saved_as(&shown(&target), true),
            expected,
            "{target:?}"
        );
    }
    assert_eq!(read(&session.join("session.jsonl")), state);
    assert_eq!(read(&copy), "1\n2\n");
    // The secret of the user: without it no session opens.
    let key = folders.data.join("key");
    let secret = fs::read(&key).expect("a secret");
    let expected = said("write_failed", &saving::TARGET_IN_OWN_FOLDER);
    assert_eq!(plain.not_saved_as(&shown(&key), true), expected);
    assert!(fs::read(&key).expect("a secret") == secret);
    // Beside a session in a project everything is the user's.
    plain.save_as("project/b.jsonl", false);

    // A copy of a session that is not open is nobody's file either.
    let there = theirs.join("copies/c.jsonl");
    fs::write(&there, "1\n").expect("it is written");
    let mut page = Page::of(server.tab(), &shown(&there));
    page.change("2");
    assert_eq!(
        page.not_saved(),
        said("cannot_replace", &saving::OWN_FOLDER)
    );
    page.save_as("c.jsonl", false);
    assert_eq!(read(&there), "1\n");
}

/// What was a free path when the save began can lead to bigjson's own files at its end.
#[cfg(unix)]
#[test]
fn a_target_that_becomes_a_link() {
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let server = server(Hooks {
        save_watch: held_at(SaveStep::Write(0), &gate),
        ..Hooks::default()
    });
    let copies = server.place.folders().copies;
    fs::create_dir_all(&copies).expect("a folder");
    fs::write(copies.join("theirs"), "7\n").expect("it is written");
    let mut page = Page::new(&server, "a.jsonl", "1\n");
    let id = page.send("b.jsonl", true);
    wait_until("the save", || gate.waiting() == 1);
    std::os::unix::fs::symlink(copies.join("theirs"), server.path("b.jsonl")).expect("a link");
    gate.open();
    let expected = said("write_failed", &saving::TARGET_IN_OWN_FOLDER);
    assert_eq!(page.error(id), expected);
    assert!(server.path("b.jsonl").is_symlink());
    assert_eq!(read(&copies.join("theirs")), "7\n");
}

/// The path of an open file is where a link leads, and a second name is one more name.
#[cfg(unix)]
#[test]
fn a_link_to_a_copy() {
    let server = Place::new().start_with(&[], quiet(Hooks::default()));
    let mut page = dropped(&server, server.tab(), "1\n2\n");
    let copy = PathBuf::from(page.file["path"].as_str().expect("a path"));
    page.tab.ask("file.close", page.of_file());
    std::os::unix::fs::symlink(&copy, server.path("link.jsonl")).expect("a link");
    let mut page = Page::of(server.tab(), &shown(&server.path("link.jsonl")));
    page.change("3");
    let expected = said("cannot_replace", &saving::copy_dropped(7));
    assert_eq!(page.not_saved(), expected);
    let gone = json!({ "file": page.file["id"], "drop": 99 });
    let list = page.tab.ask("change.list", page.of_file());
    let mut gone = gone;
    gone["drop"] = list["rev"].clone();
    page.tab.ask("file.close", gone);
    fs::hard_link(&copy, server.path("second.jsonl")).expect("a name");
    let mut page = Page::of(server.tab(), &shown(&server.path("second.jsonl")));
    page.change("3");
    let expected = said("cannot_replace", &saving::has_names(2));
    assert_eq!(page.not_saved(), expected);
    assert_eq!(read(&copy), "1\n2\n");
}

/// The handles are counted: the old file is let go.
#[test]
fn nothing_of_the_old_file_stays() {
    let (handles, clock) = (Handles::new(4), Clock::new());
    let server = server(Hooks {
        handles: Some(handles.clone()),
        // Nobody waits for a later look at the old file: it is still there with all of it.
        clock: Some(clock.clone()),
        ..Hooks::default()
    });
    let mut page = Page::new(&server, "0.jsonl", "1\n2\n");
    let free = handles.free();
    for round in 1..=20 {
        page.change(&round.to_string());
        page.save_as(&format!("{round}.jsonl"), false);
        assert_eq!(
            read(&server.path(&format!("{round}.jsonl"))),
            format!("{round}\n2\n")
        );
        wait_until("the old file", || handles.free() == free);
        assert!(!clock.is_awaited());
    }
    assert_eq!(names(&server).len(), 21);
}

// ----------------------------------------------------------------- sessions

/// A session with filters, stages, places and an index on a field, after a save and after a
/// Save as: all of it is there in the new file, and nothing of the changes.
#[test]
fn a_session_follows_a_save() {
    use support::indexes::{any_size, fields, indexes_that, states};

    let place = Place::new();
    let rows: String = (0..300)
        .map(|n| format!("{{\"n\":{n},\"list\":[{n},{{\"m\":{n}}}]}}\n"))
        .collect();
    let path = place.write("a.jsonl", &rows);
    let content = "{\"x\":1,\"orders\":[{\"m\":1},{\"m\":2}],\"y\":2}";
    let document = place.write("b.json", content);
    let server = place.start_with(&["--session", "s"], any_size(quiet(Hooks::default())));
    let mut page = Page::of(server.tab(), &path);
    let mut doc = Page::of(server.tab(), &document);
    // The list in the second record, and the one in the document.
    let list_in = |rows: &str| {
        let second = rows.lines().next().expect("a line").len() + 1;
        json!([second.to_string(), "list"])
    };
    let orders_in = |text: &str| {
        let at = text.find("\"orders\"").expect("it is there");
        json!([at.to_string()])
    };
    let (list, orders) = (list_in(&rows), orders_in(content));
    for (container, text) in [(json!([]), "n > 7"), (list.clone(), "$bytes > 1")] {
        let fields = json!({ "file": page.file["id"], "container": container,
            "change": { "kind": "add", "text": text } });
        page.tab.ask("stages.change", fields);
    }
    page.tab
        .ask("index.create", fields(&page.file, &json!([]), &["n"]));
    doc.tab
        .ask("index.create", fields(&doc.file, &orders, &["m"]));
    let mut placed = place_in(&path, &json!([]), 0.25);
    placed["filter"] = "n > 9".into();
    let places = json!([
        placed,
        place_in(&path, &list, 0.5),
        place_in(&document, &orders, 0.75)
    ]);
    let view = json!({ "active": path, "places": places });
    page.tab.ask("session.save", json!({ "view": view }));

    // A save, and then a Save as. The first record becomes longer each time, so the lists get
    // another path.
    page.change("{\"n\":1000}");
    page.save();
    page.change("{\"n\":10000}");
    doc.add(json!({ "kind": "rename", "container": [], "id": "1", "path": [], "to": "xx" }));
    page.save_as("sub.jsonl", false);
    doc.save_as("new.json", false);
    page.add(insert("0", "\"not in the state\""));
    let new = ["sub.jsonl", "new.json"].map(|name| shown(&server.path(name)));
    let (list, orders) = (
        list_in(&read(Path::new(&new[0]))),
        orders_in(&read(Path::new(&new[1]))),
    );

    let check = |tab: &mut Tab, hello: &Value| {
        let session = &hello["session"];
        assert_eq!(session["missing"], json!([]));
        assert_eq!(
            session["changed"].as_array().map_or(0, Vec::len),
            0,
            "{session}"
        );
        assert_eq!(session["view"]["active"], new[0]);
        let places = session["view"]["places"].as_array().expect("a list");
        assert_eq!(places.len(), 3, "{session}");
        for (path, container, fraction, filter) in [
            (&new[0], &json!([]), 0.25, Some("n > 9")),
            (&new[0], &list, 0.5, None),
            (&new[1], &orders, 0.75, None),
        ] {
            let mut all = places.iter();
            let place = all.find(|it| it["file"] == *path && it["container"] == *container);
            let place = place.unwrap_or_else(|| panic!("no place {container}: {session}"));
            assert_eq!(place["fraction"], fraction);
            assert_eq!(place["filter"].as_str(), filter);
        }
        let files = hello["files"].as_array().expect("a list");
        assert_eq!([&files[0]["path"], &files[1]["path"]], [&new[0], &new[1]]);
        for (file, container, field) in [(&files[0], &json!([]), "n"), (&files[1], &orders, "m")] {
            let ready = [(field.to_owned(), "ready".to_owned())];
            indexes_that(tab, file, container, "the index", |all| {
                states(all) == ready
            });
        }
        for (container, text) in [(&json!([]), "n > 7"), (&list, "$bytes > 1")] {
            let fields = json!({ "file": files[0]["id"], "container": container });
            let stages = tab.ask("stages.get", fields)["stages"].take();
            assert_eq!(stages.as_array().map(Vec::len), Some(1), "{container}");
            assert_eq!(stages[0]["text"], text);
        }
    };
    // A list in a document is there as soon as the index has reached it.
    indexed(&server);
    let mut tab = server.tab();
    let hello = tab.ask("hello", json!({}));
    check(&mut tab, &hello);
    drop((tab, page, doc));
    let place = server.stop();
    let folder = session_folder(&place);
    let state = state_in(&folder);
    assert_eq!(names_in(&state), ["sub.jsonl", "new.json"]);
    assert!(!state.to_string().contains("not in the state"));
    // The names by which a list is found again belong to the new file.
    let named = json!([{ "file": state["files"][1]["key"], "container": orders,
        "names": ["orders"] }]);
    assert_eq!(state["named"], named);
    // What was kept of the old files is gone.
    let kept = names_at(&folder.join("indexes"));
    assert_eq!(kept.len(), 2, "{kept:?}");
    let server = place.start_with(&["--session", "s"], any_size(quiet(Hooks::default())));
    let (mut tab, hello) = server.greeted_tab();
    indexed(&server);
    check(&mut tab, &hello);
    assert!(read(&server.path("a.jsonl")).starts_with("{\"n\":1000}\n"));
    assert_eq!(read(&server.path("b.json")), content);
}

/// The session misses a file, and another one is saved to its path: that one takes its place.
#[test]
fn a_target_that_is_missing_in_the_session() {
    let place = Place::new();
    let paths = ["a.jsonl", "b.jsonl"].map(|name| place.write(name, "1\n2\n"));
    let server = place.start_with(&["--session", "s"], quiet(Hooks::default()));
    let mut page = Page::of(server.tab(), &paths[0]);
    page.tab.open(&paths[1]);
    let places = [0.25, 0.75].iter().zip(&paths);
    let places: Vec<Value> = places
        .map(|(share, path)| place_in(path, &json!([]), *share))
        .collect();
    support::session::save(&mut page.tab, &paths[1], &places);
    drop(page);
    let place = server.stop();
    fs::remove_file(place.path("b.jsonl")).expect("it goes");
    let gate = Gate::new();
    let _open = OpenAtEnd(gate.clone());
    let hooks = quiet(Hooks {
        save_watch: held_at(SaveStep::Rename, &gate),
        ..Hooks::default()
    });
    let server = place.start_with(&["--session", "s"], hooks);
    let (tab, hello) = server.greeted_tab();
    assert_eq!(missing(&hello["session"]).len(), 1);
    let mut page = Page::at(tab, hello["files"][0].clone());
    page.change("3");
    let id = page.send("b.jsonl", false);
    wait_until("the rename", || gate.waiting() == 1);
    // Somebody puts the file back, and the user has it opened. The new file comes first, so
    // this one is still missing.
    fs::write(&paths[1], "theirs\n").expect("it is written");
    let mut other = server.tab();
    other.ask(
        "session.mend",
        json!({ "files": [paths[1]], "how": "open" }),
    );
    let hello = other.ask("hello", json!({}));
    assert_eq!(missing(&hello["session"]).len(), 1);
    assert_eq!(hello["files"].as_array().map(Vec::len), Some(1));
    fs::remove_file(&paths[1]).expect("it goes");
    page.forget();
    gate.open();
    page.saved(id);
    let session = page.tab.event("session.updated")["session"].take();
    assert_eq!(session["missing"], json!([]));
    drop(page);
    let place = server.stop();
    let state = support::session::state(&place);
    assert_eq!(names_in(&state), ["b.jsonl"]);
    let places = &state["view"]["places"];
    assert_eq!(places.as_array().map(Vec::len), Some(1), "{places}");
    assert_eq!(places[0]["fraction"], 0.25);
    assert_eq!(read(&place.path("b.jsonl")), "3\n2\n");
}

/// The own path, when the file is gone from it, and a file that was not in the session: input
/// that still came when the session was made.
#[test]
fn a_session_takes_the_new_file() {
    let place = Place::new();
    let path = place.write("a.jsonl", "1\n2\n");
    let server = place.start_with(&["--session", "s"], quiet(Hooks::default()));
    let mut page = Page::of(server.tab(), &path);
    support::session::save(&mut page.tab, &path, &[place_in(&path, &json!([]), 0.5)]);
    page.change("3");
    fs::remove_file(&path).expect("it goes");
    page.save_as("a.jsonl", false);
    drop(page);
    let place = server.stop();
    let state = support::session::state(&place);
    assert_eq!(names_in(&state), ["a.jsonl"]);
    assert_eq!(state["view"]["places"][0]["fraction"], 0.5);
    assert_eq!(read(Path::new(&path)), "3\n2\n");

    // One whose path the session cannot write down is open, and not in the session. That is told.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;

        let server = place.start_with(&["--session", "s"], quiet(Hooks::default()));
        let odd = server
            .path("x")
            .with_file_name(std::ffi::OsStr::from_bytes(b"\xff"));
        fs::create_dir(&odd).expect("a folder");
        std::os::unix::fs::symlink(&odd, server.path("link")).expect("a link");
        let (tab, hello) = server.greeted_tab();
        let mut page = Page::at(tab, hello["files"][0].clone());
        page.save_as("link/b.jsonl", false);
        assert_eq!(page.tab.event("error")["code"], "write_failed");
        assert_eq!(page.texts(), ["3", "2"]);
        drop(page);
        let place = server.stop();
        let state = support::session::state(&place);
        assert_eq!(state["files"], json!([]));
        assert_eq!(state["view"]["places"], json!([]));
        assert_eq!(read(&odd.join("b.jsonl")), "3\n2\n");
    }

    let (program, _input, mut page) = piped(&[], false);
    let fields = json!({ "name": "s", "files": "current", "force": true });
    page.tab.ask("session.create", fields);
    let folder = session_folder(&program.place);
    assert_eq!(state_in(&folder)["files"], json!([]));
    page.save_as("b.jsonl", false);
    wait_until("the state", || names_in(&state_in(&folder)) == ["b.jsonl"]);
}

/// The new file is closed as soon as the save has answered, and in the second round opened again
/// at once. The session has it only when it is open.
#[test]
fn a_file_that_is_closed_right_after() {
    for is_opened_again in [false, true] {
        let gate = Gate::new();
        let _open = OpenAtEnd(gate.clone());
        let place = Place::new();
        let path = place.write("a.jsonl", "1\n2\n");
        let hooks = quiet(Hooks {
            swap: held_behind(&gate),
            ..Hooks::default()
        });
        let server = place.start_with(&["--session", "s"], hooks);
        let mut page = Page::of(server.tab(), &path);
        support::session::save(&mut page.tab, &path, &[place_in(&path, &json!([]), 0.5)]);
        let id = page.send("b.jsonl", false);
        assert_eq!(page.tab.answer(id).get("ev"), None);
        wait_until("the end of the save", || gate.waiting() == 1);
        page.tab.ask("file.close", page.of_file());
        if is_opened_again {
            page.tab.open(&shown(&server.path("b.jsonl")));
        }
        gate.open();
        drop(page);
        let place = server.stop();
        let state = support::session::state(&place);
        let expected: &[&str] = if is_opened_again { &["b.jsonl"] } else { &[] };
        assert_eq!(names_in(&state), expected);
        assert_eq!(state["view"]["places"], json!([]));
        assert_eq!(read(&place.path("b.jsonl")), "1\n2\n");
    }
}

/// The same when the session misses a file at the path of the new one. That one was replaced, so
/// it goes, too, and the next start does not open the new file in its place. When the user has
/// opened the new file again, it stays.
#[test]
fn a_missing_file_that_was_replaced_goes() {
    for is_opened_again in [false, true] {
        let place = Place::new();
        let paths = ["a.jsonl", "b.jsonl"].map(|name| place.write(name, "1\n2\n"));
        let server = place.start_with(&["--session", "s"], quiet(Hooks::default()));
        let mut tab = server.tab();
        paths.iter().for_each(|path| drop(tab.open(path)));
        drop(tab);
        let place = server.stop();
        fs::remove_file(&paths[1]).expect("it goes");
        let gate = Gate::new();
        let _open = OpenAtEnd(gate.clone());
        let hooks = quiet(Hooks {
            swap: held_behind(&gate),
            ..Hooks::default()
        });
        let server = place.start_with(&["--session", "s"], hooks);
        let (tab, hello) = server.greeted_tab();
        assert_eq!(missing(&hello["session"]).len(), 1);
        let mut page = Page::at(tab, hello["files"][0].clone());
        let id = page.send("b.jsonl", false);
        assert_eq!(page.tab.answer(id).get("ev"), None);
        wait_until("the end of the save", || gate.waiting() == 1);
        page.tab.ask("file.close", page.of_file());
        if is_opened_again {
            page.tab.open(&paths[1]);
        }
        gate.open();
        hello_that(&mut page.tab, "the end of the missing file", |hello| {
            hello["session"]["missing"] == json!([])
        });
        drop(page);
        let place = server.stop();
        let expected: &[&str] = if is_opened_again { &["b.jsonl"] } else { &[] };
        assert_eq!(names_in(&support::session::state(&place)), expected);
        let hello = place
            .start_with(&["--session", "s"], quiet(Hooks::default()))
            .greeted_tab()
            .1;
        assert_eq!(support::session::open(&hello), expected);
    }
}

/// A file without a change is saved under another name, and the user leaves the session. That
/// would cut the save off, so they are asked. A yes stops it, and without one it ends.
#[test]
fn leaving_asks_for_a_save_as_without_changes() {
    for is_yes in [true, false] {
        let gate = Gate::new();
        let _open = OpenAtEnd(gate.clone());
        let place = Place::new();
        let path = place.write("a.jsonl", "1\n2\n");
        let hooks = quiet(Hooks {
            save_watch: held_at(SaveStep::Write(0), &gate),
            ..Hooks::default()
        });
        let server = place.start_with(&["--session", "s"], hooks);
        let mut page = Page::of(server.tab(), &path);
        assert_eq!(page.pending(), 0);
        let before = facts(Path::new(&path));
        let id = page.send("b.jsonl", false);
        wait_until("the save", || gate.waiting() == 1);
        let mut other = server.tab();
        let leave = other.send("session.open", json!({ "session": null }));
        let asked = other.answer(leave);
        let question = "a.jsonl is being saved. Stop the save and switch?";
        assert_eq!(
            (&asked["code"], &asked["message"]),
            (&json!("busy"), &json!(question))
        );
        // The question has stopped nothing.
        assert_eq!(gate.waiting(), 1);
        if is_yes {
            other.ask("session.open", json!({ "session": null, "force": true }));
            gate.open();
            assert_eq!(page.error(id).0, "not_open");
            wait_until("the end of the save", || names(&server) == ["a.jsonl"]);
        } else {
            gate.open();
            page.saved(id);
            assert_eq!(names(&server), ["a.jsonl", "b.jsonl"]);
            assert_eq!(read(&server.path("b.jsonl")), "1\n2\n");
            // Nothing is lost any more, so nobody is asked.
            other.ask("session.open", json!({ "session": null }));
        }
        assert_eq!(facts(Path::new(&path)), before);
        drop((page, other));
        let place = server.stop();
        let expected = if is_yes { "a.jsonl" } else { "b.jsonl" };
        assert_eq!(names_in(&support::session::state(&place)), [expected]);
    }
}

/// The name of the new file can speak for another kind than that of the old one.
#[test]
fn the_kind_stays() {
    let place = Place::new();
    let lines = place.write("a.jsonl", "{\"n\":1}\n{\"n\":2}\n");
    let document = place.write("b.json", "[1,\n2]");
    let server = place.start_with(&["--session", "s"], quiet(Hooks::default()));
    let mut kinds = Vec::new();
    for (path, new) in [(&lines, "new.json"), (&document, "new.jsonl")] {
        let mut page = Page::of(server.tab(), path);
        page.save_as(new, false);
        kinds.push((
            page.file["name"].clone(),
            page.file["kind"].clone(),
            page.texts(),
        ));
        assert_eq!(page.texts().len(), 2);
    }
    let place = server.stop();
    let server = place.start_with(&["--session", "s"], quiet(Hooks::default()));
    let hello = server.greeted_tab().1;
    for (file, (name, kind, texts)) in hello["files"].as_array().expect("a list").iter().zip(kinds)
    {
        assert_eq!((&file["name"], &file["kind"]), (&name, &kind));
        assert_eq!(Page::at(server.tab(), file.clone()).texts(), texts);
    }
}

// ------------------------------------------------------------------- a kill

const KILLED: &str = "BIGJSON_TEST_KILLED_SAVE_AS";

/// What the child does: it saves a file, in its place or under another name, and says so when
/// it has come to a step. In the test itself, nothing.
#[test]
fn as_child() {
    let Ok(at) = std::env::var(KILLED) else {
        return;
    };
    let mut parts = at.split('|');
    let mut part = || parts.next().expect("a part").to_owned();
    let (folder, step, target) = (part(), part(), part());
    let step: usize = step.parse().expect("a number");
    let place = Place::within(Path::new(&folder));
    // The state is on the disk before the save begins, and not once more before the kill.
    let hooks = quiet(Hooks {
        clock: Some(Clock::new()),
        save_watch: watch(move |now| {
            if SaveStep::ALL.get(step) == Some(&now) {
                println!("\nwaiting");
                std::thread::sleep(support::PATIENCE);
            }
            Ok(())
        }),
        ..Hooks::default()
    });
    let server = place.start_with(&["--session", "s"], hooks);
    let (tab, hello) = server.greeted_tab();
    let mut page = Page::at(tab, hello["files"][0].clone());
    page.add(set("0", json!(["n"]), "\"new\""));
    if target.is_empty() {
        page.save();
    } else {
        page.save_as(&target, true);
    }
    // Behind the last step: the answer is there, and the state is not written.
    println!("\nwaiting");
    std::thread::sleep(support::PATIENCE);
}

/// Runs the child in a folder until it says that it waits, and kills it there.
fn killed_at(folder: &Path, step: usize, target: &str) {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    let mut child = Command::new(std::env::current_exe().expect("this program"))
        .args(["--exact", "as_child", "--nocapture"])
        .env(KILLED, format!("{}|{step}|{target}", folder.display()))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("it starts");
    let out = BufReader::new(child.stdout.take().expect("it is piped"));
    let mut lines = out.lines();
    let is_there = lines.any(|line| line.is_ok_and(|line| line == "waiting"));
    child.kill().expect("it is there");
    child.wait().expect("it ends");
    assert!(is_there, "step {step} did not come");
}

/// A folder with a session that has `a.jsonl`, with a place in it, and with `there.jsonl`
/// beside it.
fn session_with_a_place(folder: &Path, old: &str) {
    let place = Place::within(folder);
    let path = place.write("a.jsonl", old);
    place.write("there.jsonl", "theirs\n");
    let server = place.start_with(&["--session", "s"], quiet(Hooks::default()));
    let mut page = Page::of(server.tab(), &path);
    support::session::save(&mut page.tab, &path, &[place_in(&path, &json!([]), 0.5)]);
}

/// bigjson is killed when the file has its name and the session does not know it yet. After a
/// save, the file is found as one that has changed. After a Save as, the session has the old
/// file with all of its indexes.
#[test]
fn a_kill_after_the_rename() {
    let old = numbered_lines(1_000);
    let new = old.replacen('1', "\"new\"", 1);
    let steps = SaveStep::ALL.len();
    // Two steps behind the rename, and the end of the save.
    for step in steps - 2..=steps {
        for target in ["", "b.jsonl"] {
            let folder = tempfile::tempdir().expect("a folder");
            session_with_a_place(folder.path(), &old);
            let place = Place::within(folder.path());
            let before = facts(&place.path("a.jsonl"));
            killed_at(folder.path(), step, target);
            let is_as = !target.is_empty();
            if is_as {
                assert!(facts(&place.path("a.jsonl")) == before);
                assert!(read(&place.path(target)) == new);
            } else {
                assert!(read(&place.path("a.jsonl")) == new);
            }
            let server = place.start_with(&["--session", "s"], quiet(Hooks::default()));
            let (tab, hello) = server.greeted_tab();
            let path = shown(&server.path("a.jsonl"));
            let session = &hello["session"];
            assert_eq!(hello["files"][0]["path"], path);
            assert_eq!(session["missing"], json!([]));
            // At the end of a save in its place, what was kept of the old bytes is gone already.
            // So nobody can tell any more whether the file has changed, and nothing is said.
            let changed = (!is_as && step < steps).then(|| json!([path]));
            assert_eq!(session.get("changed"), changed.as_ref(), "{step}");
            assert_eq!(session["view"]["places"][0]["fraction"], 0.5);
            let mut page = Page::at(tab, hello["files"][0].clone());
            let first = if is_as {
                "{\"n\":1}"
            } else {
                "{\"n\":\"new\"}"
            };
            assert_eq!(page.texts()[0], first);
            // Nothing is damaged: it can be saved again, to both places.
            page.change("5");
            page.save();
            page.change("6");
            page.save_as("b.jsonl", true);
            assert!(read(&server.path("a.jsonl")).starts_with("5\n{\"n\":2}\n"));
            assert!(read(&server.path("b.jsonl")).starts_with("6\n{\"n\":2}\n"));
        }
    }
}

/// `SIGKILL` at each step of a Save as, to a new path and onto a file that is there: the old
/// file is untouched, the target is as before or whole, and the next save clears up.
#[test]
fn a_kill_at_any_step_of_a_save_as() {
    let old = numbered_lines(1_000);
    let new = old.replacen('1', "\"new\"", 1);
    for (at, step) in SaveStep::ALL.into_iter().enumerate() {
        for target in ["b.jsonl", "there.jsonl"] {
            let folder = tempfile::tempdir().expect("a folder");
            session_with_a_place(folder.path(), &old);
            let place = Place::within(folder.path());
            let before = facts(&place.path("a.jsonl"));
            killed_at(folder.path(), at, target);
            assert!(facts(&place.path("a.jsonl")) == before, "{step:?}");
            let is_new = matches!(step, SaveStep::SyncFolder | SaveStep::LookBack);
            let there = fs::read_to_string(place.path(target)).ok();
            let expected = match (is_new, target) {
                (true, _) => Some(&*new),
                (false, "there.jsonl") => Some("theirs\n"),
                (false, _) => None,
            };
            assert!(there.as_deref() == expected, "{step:?} {target}");
            let folder = place.path("x");
            let folder = folder.parent().expect("a folder").to_owned();
            let is_left = |names: &[String]| names.iter().any(|name| name.ends_with(".tmp"));
            // Up to "create" there is none, and with its name it is the new file.
            assert_eq!(is_left(&names_at(&folder)), !is_new && at >= 5, "{step:?}");

            let server = place.start_with(&["--session", "s"], quiet(Hooks::default()));
            let (tab, hello) = server.greeted_tab();
            assert_eq!(hello["session"].get("changed"), None, "{step:?}");
            let mut page = Page::at(tab, hello["files"][0].clone());
            assert_eq!(page.pending(), 0);
            page.add(set("0", json!(["n"]), "\"next\""));
            page.save_as(target, true);
            assert!(read(&server.path(target)) == old.replacen('1', "\"next\"", 1));
            assert!(facts(&server.path("a.jsonl")) == before);
            assert!(!is_left(&names_at(&folder)), "{step:?}");
        }
    }
}
