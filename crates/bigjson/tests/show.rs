//! `file.show`: a file in its folder. No program is started here: the tests note what would be.

mod support;

use std::fs;
use std::io;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bigjson::browse::shown_path;
use bigjson::server::testing::{Gate, Hooks, PipedInput, Shows, Start, System};
use bigjson_core::cancel::Cancel;
use bigjson_text::files;
use serde_json::{Value, json};
use support::server::{Place, Server};
use support::tab::Tab;

/// What would have been started.
#[derive(Clone, Default)]
struct Started(Arc<Mutex<Vec<Start>>>);

impl Started {
    fn take(&self) -> Vec<Start> {
        std::mem::take(&mut *self.0.lock().expect("no panic"))
    }

    fn hooks(&self) -> Hooks {
        let started = self.clone();
        shown_by(move |start| {
            started.0.lock().expect("no panic").push(start);
            Ok(())
        })
    }
}

const EXPLORER: &str = r"C:\Windows\explorer.exe";

/// The Explorer on Windows, elsewhere a desktop of Linux. That one takes no path such as
/// `C:\data`, which does not begin with `/`.
fn system() -> System {
    if cfg!(windows) {
        System::Windows {
            explorer: EXPLORER.to_owned(),
        }
    } else {
        System::Other
    }
}

fn shown_by(start: impl Fn(Start) -> io::Result<()> + Send + Sync + 'static) -> Hooks {
    Hooks {
        shows: Some(Shows {
            system: Some(system()),
            start: Arc::new(start),
        }),
        ..Hooks::default()
    }
}

fn of(file: &Value) -> Value {
    json!({ "file": file["id"] })
}

/// The code and the sentence of a refusal.
fn failure(tab: &mut Tab, file: &Value) -> (String, String) {
    let id = tab.send("file.show", of(file));
    let answer = tab.answer(id);
    let text = |key: &str| answer[key].as_str().unwrap_or_default().to_owned();
    (text("code"), text("message"))
}

/// What shows the file: Windows selects it, a desktop of Linux opens its folder. The Explorer does
/// not know the prefix `\\?\`, which a canonical path has there.
fn shown(server: &Server, folder: &str, name: &str) -> Start {
    let path = server.place.path(folder);
    match system() {
        System::Windows { explorer } => Start::Line {
            name: explorer,
            rest: format!("/select,\"{}\"", shown_path(&path.join(name))),
        },
        _ => Start::Desktop(path),
    }
}

/// What shows the folder of a file that is gone.
fn folder(server: &Server, name: &str) -> Start {
    let path = server.place.path(name);
    match system() {
        System::Windows { explorer } => Start::Line {
            name: explorer,
            rest: format!("\"{}\"", shown_path(&path)),
        },
        _ => Start::Desktop(path),
    }
}

#[test]
fn a_file_is_shown_in_its_folder() {
    let started = Started::default();
    let server = Place::new().start_with(&[], started.hooks());
    let mut tab = server.tab();
    let offered = if cfg!(windows) { "explorer" } else { "folder" };
    assert_eq!(tab.ask("hello", json!({}))["showsFile"], offered);
    let file = tab.open(&server.write("my data/-a b,c.json", "[1]"));
    let mut answer = tab.ask("file.show", of(&file));
    let fields = answer.as_object_mut().expect("an answer");
    fields.remove("re");
    assert!(fields.is_empty(), "{fields:?}");
    assert_eq!(started.take(), [shown(&server, "my data", "-a b,c.json")]);
}

/// On macOS and Windows it is selected there.
#[cfg(unix)]
#[test]
fn a_file_is_selected() {
    let started = Started::default();
    let mut hooks = started.hooks();
    if let Some(shows) = &mut hooks.shows {
        shows.system = Some(System::MacOs);
    }
    let server = Place::new().start_with(&[], hooks);
    let mut tab = server.tab();
    assert_eq!(tab.ask("hello", json!({}))["showsFile"], "finder");
    let path = server.write("data/a.json", "[1]");
    let file = tab.open(&path);
    let open = |args: &[&str]| Start::Program {
        name: "/usr/bin/open",
        args: args.iter().map(Into::into).collect(),
    };
    tab.ask("file.show", of(&file));
    assert_eq!(started.take(), [open(&["-R", &path])]);
    fs::remove_file(&path).expect("it is deleted");
    tab.ask("file.show", of(&file));
    let data = server.place.path("data");
    assert_eq!(started.take(), [open(&[data.to_str().expect("text")])]);
}

#[test]
fn a_file_that_is_gone_shows_its_folder_if_that_is_there() {
    let started = Started::default();
    let server = Place::new().start_with(&[], started.hooks());
    let mut tab = server.tab();
    let path = server.write("data/a.json", "[1]");
    let file = tab.open(&path);
    fs::remove_file(&path).expect("it is deleted");
    tab.ask("file.show", of(&file));
    assert_eq!(started.take(), [folder(&server, "data")]);
    let data = server.place.path("data");
    // Not `remove_dir`: so the name is free at once on Windows, although bigjson watches the folder.
    fs::remove_dir_all(&data).expect("it goes");
    let gone = (
        "not_found".to_owned(),
        files::no_longer_there(&path).to_string(),
    );
    assert_eq!(failure(&mut tab, &file), gone);
    // Something else has its name now.
    fs::write(&data, "x").expect("it is written");
    assert_eq!(failure(&mut tab, &file), gone);
    assert_eq!(started.take(), []);
}

#[test]
fn only_an_open_file_is_shown() {
    let started = Started::default();
    let server = Place::new().start_with(&[], started.hooks());
    let mut tab = server.tab();
    let path = server.write("a.json", "[1]");
    let file = tab.open(&path);
    assert_eq!(tab.refused("file.show", json!({ "file": 9 })), "not_open");
    // A path is no part of the request: there is no way to name one.
    let named = json!({ "path": path });
    assert_eq!(tab.refused("file.show", named), "bad_request");
    tab.ask("file.close", of(&file));
    assert_eq!(tab.refused("file.show", of(&file)), "not_open");
    assert_eq!(started.take(), []);
}

/// The folder would open on a screen that the user does not see.
#[test]
fn a_page_on_another_computer_is_refused() {
    let started = Started::default();
    let hooks = Hooks {
        comes_from: Some(IpAddr::from([192, 0, 2, 8])),
        ..started.hooks()
    };
    let server = Place::new().start_with(&[], hooks);
    let mut tab = server.tab();
    assert_eq!(tab.ask("hello", json!({})).get("showsFile"), None);
    let file = tab.open(&server.write("a.json", "[1]"));
    let refused = (
        "bad_request".to_owned(),
        files::FOLDER_ELSEWHERE.to_string(),
    );
    assert_eq!(failure(&mut tab, &file), refused);
    assert_eq!(started.take(), []);
}

#[test]
fn a_system_without_a_program_for_folders_is_told() {
    let started = Started::default();
    let mut hooks = started.hooks();
    if let Some(shows) = &mut hooks.shows {
        shows.system = None;
    }
    let server = Place::new().start_with(&[], hooks);
    let mut tab = server.tab();
    assert_eq!(tab.ask("hello", json!({})).get("showsFile"), None);
    let file = tab.open(&server.write("a.json", "[1]"));
    let refused = ("internal".to_owned(), files::NO_FOLDER_PROGRAM.to_string());
    assert_eq!(failure(&mut tab, &file), refused);
    assert_eq!(started.take(), []);
}

#[test]
fn a_copy_of_bigjson_is_not_shown() {
    let refused = || {
        (
            "bad_request".to_owned(),
            files::FOLDER_OF_COPIES.to_string(),
        )
    };
    // With a session the copies lie in its folder.
    for args in [&["--from-pipe"][..], &["--from-pipe", "--session", "s"]] {
        let started = Started::default();
        let (read, mut write) = io::pipe().expect("a pipe");
        io::Write::write_all(&mut write, b"{\"a\":1}\n{\"a\":2}\n").expect("there is room");
        drop(write);
        let hooks = Hooks {
            piped_input: Some(PipedInput::new(read)),
            ..started.hooks()
        };
        let server = Place::new().start_with(args, hooks);
        let mut tab = server.tab();
        let piped = tab.ask("hello", json!({}))["files"][0].take();
        assert_eq!(piped["name"], "stdin");
        assert_eq!(failure(&mut tab, &piped), refused(), "{args:?}");

        let answer = server.upload("dropped.json", b"[1]");
        let answer: Value = serde_json::from_slice(&answer.body).expect("JSON");
        let dropped = tab.open(answer["path"].as_str().expect("a path"));
        assert_eq!(dropped["name"], "dropped.json");
        assert_eq!(failure(&mut tab, &dropped), refused(), "{args:?}");
        assert_eq!(started.take(), []);
    }
}

#[test]
fn a_program_that_does_not_start_is_told() {
    let started = Started::default();
    let asked = started.clone();
    let hooks = shown_by(move |start| {
        asked.0.lock().expect("no panic").push(start);
        Err(io::ErrorKind::NotFound.into())
    });
    let server = Place::new().start_with(&[], hooks);
    let mut tab = server.tab();
    let file = tab.open(&server.write("data/a.json", "[1]"));
    let folder = PathBuf::from(file["path"].as_str().expect("a path"));
    let folder = folder.parent().expect("a folder").display();
    let refused = (
        "internal".to_owned(),
        files::folder_not_opened(folder).to_string(),
    );
    assert_eq!(failure(&mut tab, &file), refused);
    // It is refused by the start, and not before it.
    assert_eq!(started.take(), [shown(&server, "data", "a.json")]);
}

#[test]
fn a_page_starts_one_program_at_a_time() {
    let gate = Gate::new();
    let (held, started) = (gate.clone(), Started::default());
    let noted = started.clone();
    let hooks = shown_by(move |start| {
        held.wait(&Cancel::new());
        noted.0.lock().expect("no panic").push(start);
        Ok(())
    });
    let server = Place::new().start_with(&[], hooks);
    let mut tab = server.tab();
    let file = tab.open(&server.write("a.json", "[1]"));
    for _ in 0..100 {
        tab.send("file.show", of(&file));
    }
    // Requests of another kind overtake them, so all of them had their chance.
    for _ in 0..20 {
        tab.ask("fs.recent", json!({}));
    }
    let until = std::time::Instant::now() + support::PATIENCE;
    while gate.waiting() == 0 {
        assert!(std::time::Instant::now() < until, "none has begun");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(gate.waiting(), 1);
    // Another page has a turn of its own.
    let mut other = server.tab();
    let shown = other.send("file.show", of(&file));
    while gate.waiting() < 2 {
        assert!(std::time::Instant::now() < until, "another page waits too");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    // Those that wait go with their page.
    drop(tab);
    while bigjson::server::testing::tabs(server.running()) > 1 {
        assert!(std::time::Instant::now() < until, "the page is still there");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    gate.open();
    other.answer(shown);
    let count = started.take().len();
    assert!(count < 10, "{count} were started for a page that is gone");
}

/// The program is still being started when its request is stopped, so the next one waits for it.
#[test]
fn a_stopped_request_does_not_let_the_next_one_start() {
    let gate = Gate::new();
    let held = gate.clone();
    let hooks = shown_by(move |_| {
        held.wait(&Cancel::new());
        Ok(())
    });
    let server = Place::new().start_with(&[], hooks);
    let mut tab = server.tab();
    let file = tab.open(&server.write("a.json", "[1]"));
    let until = std::time::Instant::now() + support::PATIENCE;
    for _ in 0..30 {
        let id = tab.send("file.show", of(&file));
        while gate.waiting() == 0 {
            assert!(std::time::Instant::now() < until, "none has begun");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        // This one goes through the same threads, so the other had its chance.
        tab.ask("fs.list", json!({ "path": "", "all": false }));
        tab.ask("cancel", json!({ "target": id }));
        assert_eq!(tab.answer(id)["code"], "cancelled");
        assert_eq!(gate.waiting(), 1);
    }
    gate.open();
    tab.ask("file.show", of(&file));
}

/// The disk of the first file does not answer. The others hear of it, and do not wait for ever.
#[test]
fn a_start_that_hangs_leaves_no_request_without_an_answer() {
    let gate = Gate::new();
    let held = gate.clone();
    let hooks = Hooks {
        show_wait_max: Some(std::time::Duration::from_millis(20)),
        ..shown_by(move |_| {
            held.wait(&Cancel::new());
            Ok(())
        })
    };
    let server = Place::new().start_with(&[], hooks);
    let mut tab = server.tab();
    let file = tab.open(&server.write("a.json", "[1]"));
    let first = tab.send("file.show", of(&file));
    let until = std::time::Instant::now() + support::PATIENCE;
    while gate.waiting() == 0 {
        assert!(std::time::Instant::now() < until, "it has not begun");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let silent = ("read_failed".to_owned(), files::FOLDER_SILENT.to_string());
    assert_eq!(failure(&mut tab, &file), silent);
    assert_eq!(gate.waiting(), 1);
    gate.open();
    assert_eq!(tab.answer(first).get("code"), None);
    tab.ask("file.show", of(&file));
}
