//! Data from standard input (design spec, section 14, "Standard input"). All
//! tests run the program itself.

mod support;

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::ChildStdin;
#[cfg(unix)]
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
#[cfg(target_os = "linux")]
use std::time::Instant;

use bigjson_text::{copies, files, terminal};
use serde_json::{Value, json};
#[cfg(target_os = "linux")]
use support::PATIENCE;
use support::program::{Program, tab_at};
use support::server::{Place, is_empty, numbered_lines, saved_file, wait_until};
use support::tab::{Tab, window};

const PIPE: [&str; 3] = ["--port", "0", "--from-pipe"];

/// The copies and the files beside them: one with the name, one that is locked.
fn copies(place: &Place) -> Vec<PathBuf> {
    let entries = fs::read_dir(place.folders().copies).into_iter().flatten();
    entries.flatten().map(|entry| entry.path()).collect()
}

fn write(input: &mut ChildStdin, text: impl AsRef<[u8]>) {
    input.write_all(text.as_ref()).expect("somebody reads");
}

/// The number of records and the size, when the pages are told that the file has
/// this size.
fn grown_to(tab: &mut Tab, size: usize) -> Value {
    let updated = tab.next_that("the new size", |message| {
        message["ev"] == "files.updated" && message["files"][0]["size"] == size
    });
    updated["files"][0]["records"].clone()
}

/// The text of the last record.
fn last(tab: &mut Tab, view: &Value) -> Value {
    let id = tab.send("view.window", window(view, json!({ "fraction": 1 }), -1, 1));
    tab.whole_window(id).0[0]["text"].clone()
}

/// The first records, also those that come later: a document can still be read.
fn first(tab: &mut Tab, view: &Value, count: u64) -> Vec<Value> {
    let id = tab.send(
        "view.window",
        window(view, json!({ "fraction": 0 }), 1, count),
    );
    tab.whole_window(id).0
}

/// The one open file. On a machine that is very busy it can come after the page.
fn opened(tab: &mut Tab, hello: &Value) -> Value {
    match hello["files"].get(0) {
        Some(file) => file.clone(),
        None => opened_later(tab),
    }
}

/// The open files, as a new page gets them.
fn server_files(tab: &mut Tab) -> Vec<Value> {
    let mut hello = tab.ask("hello", json!({}));
    serde_json::from_value(hello["files"].take()).expect("a list")
}

/// The file that opens later.
fn opened_later(tab: &mut Tab) -> Value {
    let updated = tab.next_that("the file", |message| {
        message["ev"] == "files.updated" && message["files"][0].is_object()
    });
    updated["files"][0].clone()
}

#[test]
fn lines_can_be_read_while_they_arrive() {
    let (program, mut input) = Program::piped(Place::new(), &PIPE);
    write(&mut input, "{\"n\":1}\n{\"n\":2}\n");
    let (mut tab, hello) = program.greeted_tab();
    let file = opened(&mut tab, &hello);
    assert_eq!(
        (&file["name"], &file["kind"]),
        (&json!(copies::STDIN_NAME.as_str()), &json!("jsonl"))
    );
    let view = tab.view(&file);
    assert_eq!(last(&mut tab, &view), "{\"n\":2}");

    let mut size = 16;
    // The last one is cut in the middle, and has no line end at first.
    for (part, records, text) in [
        ("{\"n\":3}\n", 3, "{\"n\":3}"),
        ("{\"n\":4}\n{\"n\":5}\n", 5, "{\"n\":5}"),
        ("{\"n\"", 6, "{\"n\""),
        (":6}", 6, "{\"n\":6}"),
    ] {
        write(&mut input, part);
        size += part.len();
        assert_eq!(grown_to(&mut tab, size), records, "{part}");
        assert_eq!(last(&mut tab, &view), text);
    }
    assert_eq!(server_files(&mut tab)[0]["input"], "arriving");
    drop(input);
    tab.next_that("the end of the input", |message| {
        message["ev"] == "files.updated" && message["files"][0]["input"] == "ended"
    });
    // If a look had found another file since, that would be told before a line
    // that somebody else adds.
    let paths = copies(&program.place);
    let copy = paths.iter().find(|path| path.extension().is_none());
    let copy = fs::OpenOptions::new()
        .append(true)
        .open(copy.expect("the copy"));
    let line = b"\n{\"n\":7}";
    copy.expect("it opens").write_all(line).expect("it grows");
    assert_eq!(grown_to(&mut tab, size + line.len()), 7);
    let other = |message: &Value| message["ev"] == "file.changed" && message["what"] != "grown";
    assert!(!tab.waiting.iter().any(other), "{:?}", tab.waiting);
    assert_eq!(last(&mut tab, &view), "{\"n\":7}");
}

/// Files can be added and removed on the page, however they were given.
#[test]
fn a_closed_input_is_read_no_further() {
    let place = Place::new();
    place.write("a.json", "[1]");
    place.write("b.json", "[2]");
    let args = [&PIPE[..], &["a.json"]].concat();
    let (program, mut input) = Program::piped(place, &args);
    write(&mut input, "ready\n");
    let (mut tab, hello) = program.greeted_tab();
    assert_eq!(hello["files"][1].get("input"), None);
    let file = opened(&mut tab, &hello);
    assert_eq!(file["name"], copies::STDIN_NAME.as_str());
    tab.ask("file.close", json!({ "file": file["id"] }));
    wait_until("the end of the copy", || copies(&program.place).is_empty());
    // More than fits into a pipe. The first part is taken and dropped.
    let writer = std::thread::spawn(move || input.write_all(&[b'x'; 1 << 20]));
    tab.open("b.json");
    let names: Vec<Value> = server_files(&mut tab)
        .iter()
        .map(|file| file["name"].clone())
        .collect();
    assert_eq!(names, ["a.json", "b.json"]);
    assert_eq!(copies(&program.place), [] as [PathBuf; 0]);
    assert!(!writer.is_finished(), "somebody reads all of it");
    drop(program);
    assert!(writer.join().expect("no panic").is_err());
}

/// The input that has ended goes in the same way.
#[test]
fn closing_an_input_that_has_ended_deletes_it() {
    let program = Program::fed(Place::new(), &PIPE, b"[1]");
    let (mut tab, hello) = program.greeted_tab();
    let file = opened(&mut tab, &hello);
    assert_eq!(file["input"], "ended");
    tab.ask("file.reload", json!({ "file": file["id"], "as": "jsonl" }));
    assert_eq!(copies(&program.place).len(), 3);
    tab.ask("file.close", json!({ "file": file["id"] }));
    wait_until("the end of the copy", || copies(&program.place).is_empty());
}

#[test]
fn a_document_opens_at_its_end() {
    let (program, mut input) = Program::piped(Place::new(), &PIPE);
    write(&mut input, "{\n  \"a\": [1, 2],\n");
    let (mut tab, hello) = program.greeted_tab();
    assert_eq!(hello["files"], json!([]));
    assert!(
        program
            .problem()
            .starts_with("Standard input is not open yet.")
    );
    write(&mut input, "  \"b\": 3\n}\n");
    // The answer comes after everything that was there before.
    tab.ask("hello", json!({}));
    assert!(tab.waiting.is_empty(), "{:?}", tab.waiting);
    drop(input);
    let file = opened_later(&mut tab);
    assert_eq!(file["kind"], "json");
    let view = tab.view(&file);
    let records = first(&mut tab, &view, 9);
    let keys: Vec<&Value> = records.iter().map(|record| &record["key"]).collect();
    assert_eq!(keys, ["a", "b"]);
}

#[test]
fn a_late_input_does_not_hold_up_the_page() {
    let (program, mut input) = Program::piped(Place::new(), &PIPE);
    let (mut tab, hello) = program.greeted_tab();
    assert_eq!(hello["files"], json!([]));
    write(&mut input, "ready\n");
    let file = opened_later(&mut tab);
    let view = tab.view(&file);
    assert_eq!(first(&mut tab, &view, 9)[0]["valid"], false);
    // One that cannot be opened is told to all pages, and the program goes on.
    let (program, mut input) = Program::piped(Place::new(), &PIPE);
    let link = program.line();
    let mut tab = tab_at(&link);
    let mut other = tab_at(&link);
    for tab in [&mut tab, &mut other] {
        tab.ask("hello", json!({}));
    }
    write(&mut input, b"\xff\xfe{\0}\0");
    let error = tab.event("error");
    assert_eq!(other.event("error"), error);
    assert_eq!(error["code"], "encoding");
    assert!(
        program
            .problem()
            .starts_with("Standard input is not open yet.")
    );
    assert_eq!(program.problem(), error["message"]);
    assert_eq!(copies(&program.place), [] as [PathBuf; 0]);
    tab.ask("hello", json!({}));
}

#[test]
fn a_short_input_is_a_file_like_any_other() {
    for (input, kind, records) in [
        (&b"{\"a\":1}\n{\"a\":2}"[..], "jsonl", 2),
        (b"[1,2,3]\n", "json", 3),
        (b"", "jsonl", 0),
    ] {
        let program = Program::fed(Place::new(), &PIPE, input);
        let (mut tab, hello) = program.greeted_tab();
        let file = opened(&mut tab, &hello);
        assert_eq!(file["kind"], kind);
        let view = tab.view(&file);
        assert_eq!(first(&mut tab, &view, 9).len(), records);
        // Its folder is bigjson's own, and there is no way back to it.
        let recent = tab.ask("fs.recent", json!({}));
        assert_eq!(recent["files"], json!([]));
    }
}

#[test]
fn standard_input_beside_files() {
    let place = Place::new();
    place.write("a.json", "[1]");
    place.write("b.jsonl", "1\n2\n");
    let args = [
        "--port",
        "0",
        "--as",
        "jsonl",
        "a.json",
        "--from-pipe",
        "b.jsonl",
    ];
    let program = Program::fed(place, &args, b"{\n}\n");
    let (_tab, hello) = program.greeted_tab();
    let files = hello["files"].as_array().expect("a list");
    let names: Vec<&Value> = files.iter().map(|file| &file["name"]).collect();
    assert_eq!(names, ["a.json", copies::STDIN_NAME.as_str(), "b.jsonl"]);
    assert_eq!(files[1]["kind"], "jsonl");
}

#[cfg(unix)]
#[test]
fn the_copy_goes_when_the_program_ends() {
    // While it is read, after its end, before the start is over, and after a
    // start that fails.
    let place = Arc::new(Place::new());
    let (program, mut input) = Program::piped(Arc::clone(&place), &PIPE);
    write(&mut input, numbered_lines(9));
    let _tab = program.greeted_tab();
    assert_eq!(copies(&place).len(), 3);
    program.interrupt();
    let (code, _, errors) = program.end();
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    assert_eq!(copies(&place), [] as [PathBuf; 0]);

    // Ctrl+\\ in a terminal.
    let program = Program::fed(Arc::clone(&place), &PIPE, b"[1]");
    program.line();
    assert_eq!(copies(&place).len(), 3);
    program.signal("QUIT");
    assert_eq!(program.end().0, Some(0));
    assert_eq!(copies(&place), [] as [PathBuf; 0]);

    let program = Program::fed(Arc::clone(&place), &PIPE, b"[1]");
    let _tab = program.greeted_tab();
    assert_eq!(copies(&place).len(), 3);
    program.interrupt();
    assert_eq!(program.end().0, Some(0));
    assert_eq!(copies(&place), [] as [PathBuf; 0]);

    let (program, _input) = Program::piped(Arc::clone(&place), &PIPE);
    wait_until("the copy", || copies(&place).len() == 3);
    program.interrupt();
    assert_eq!(program.end().0, Some(0));
    assert_eq!(copies(&place), [] as [PathBuf; 0]);

    let used = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a free port");
    let port = used.local_addr().expect("an address").port().to_string();
    let args = ["--port", &port, "--from-pipe"];
    let program = Program::fed(Arc::clone(&place), &args, b"[1]");
    assert_eq!(program.end().0, Some(1));
    assert_eq!(copies(&place), [] as [PathBuf; 0]);
}

/// Much data and many looks at the file, which find nothing but growth.
#[test]
fn a_file_that_changes_only_by_growing() {
    let (program, mut input) = Program::piped(Place::new(), &PIPE);
    let part = numbered_lines(500);
    let parts = 1_000;
    let size = parts * part.len();
    let writer = std::thread::spawn(move || {
        for _ in 0..parts {
            write(&mut input, &part);
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    let (mut tab, _) = program.greeted_tab();
    writer.join().expect("it writes");
    assert_eq!(grown_to(&mut tab, size), parts * 500);
    assert_eq!(tab.event("file.changed")["what"], "grown");
    tab.ask("hello", json!({}));
    let other = |message: &Value| message["ev"] == "file.changed" && message["what"] != "grown";
    assert!(!tab.waiting.iter().any(other));
}

#[test]
fn input_that_is_not_text_is_refused() {
    let place = Arc::new(Place::new());
    let program = Program::fed(Arc::clone(&place), &PIPE, b"\xff\xfe{\0}\0");
    let (code, out, errors) = program.end();
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert_eq!(
        errors,
        format!(
            "{}\n{}",
            files::encoding("UTF-16"),
            terminal::NO_FILE_OPENED
        )
    );
    assert_eq!(copies(&place), [] as [PathBuf; 0]);
}

/// The system refuses to let a file grow above the limit, as a full disk does.
#[cfg(unix)]
#[test]
fn a_full_disk_keeps_what_is_there() {
    let mut limited = Command::new("sh");
    // The signal would end the program. Ignored, the write fails.
    limited.args(["-c", "trap '' XFSZ && ulimit -f 1000 && exec \"$0\" \"$@\""]);
    limited.arg(env!("CARGO_BIN_EXE_bigjson"));
    let mut program = Program::spawn(Place::new(), &PIPE, &mut limited, Stdio::piped());
    let mut input = program.child.stdin.take().expect("it is piped");
    write(&mut input, numbered_lines(9));
    let (mut tab, hello) = program.greeted_tab();
    let file = opened(&mut tab, &hello);
    // It blocks when nobody reads any more, and fails when the program has ended.
    std::thread::spawn(move || input.write_all(numbered_lines(200_000).as_bytes()));
    let error = tab.event("error");
    assert_eq!(error["code"], "write_failed");
    let message = error["message"].as_str().expect("text");
    // What the system says stands in the middle.
    let around = copies::rest_not_stored("#");
    let (before, after) = around.as_str().split_once('#').expect("a place");
    assert!(message.starts_with(before), "{message}");
    assert!(message.ends_with(after), "{message}");
    assert_eq!(program.problem(), message);
    // What came before it, but after the page, is there.
    tab.next_that("the last size", |message| {
        let size = message["files"][0]["size"].as_u64();
        size.is_some_and(|size| size > 400_000)
    });
    let view = tab.view(&file);
    assert_eq!(first(&mut tab, &view, 200).len(), 200);
}

/// `script` gives the program a terminal.
#[cfg(target_os = "linux")]
#[test]
fn a_terminal_is_no_pipe() {
    for option in ["--from-pipe", "--from-pipe=paths"] {
        let command = format!("{} {option}", env!("CARGO_BIN_EXE_bigjson"));
        let mut terminal = Command::new("script");
        let place = Place::new();
        terminal
            .args(["--quiet", "--return", "--command", &command, "/dev/null"])
            .env("BIGJSON_DATA_DIR", place.data())
            // It stays open: nothing comes, and no end either.
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        let mut child = terminal.spawn().expect("script is part of the system");
        let _input = child.stdin.take();
        let until = Instant::now() + PATIENCE;
        while child.try_wait().expect("it can be asked").is_none() {
            if Instant::now() > until {
                let _ = child.kill();
                panic!("it waits for somebody who types");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let ended = child.wait_with_output().expect("it has ended");
        let said = String::from_utf8_lossy(&ended.stdout);
        assert!(said.contains("Nothing is piped into bigjson."), "{said}");
        assert_eq!(ended.status.code(), Some(2), "{option}");
        assert!(!place.data().exists());
    }
}

/// The copy is bigjson's own, and it is needed.
#[test]
fn read_only_and_no_cache_write_the_copy_all_the_same() {
    let args = [&PIPE[..], &["--read-only", "--no-cache", "--root", "."]].concat();
    let program = Program::fed(Place::new(), &args, b"1\n2\n");
    let (mut tab, hello) = program.greeted_tab();
    assert_eq!(hello["readOnly"], true);
    assert_eq!(
        opened(&mut tab, &hello)["name"],
        copies::STDIN_NAME.as_str()
    );
    assert_eq!(copies(&program.place).len(), 3);
}

/// Its copy goes at the end, so its index would only take room.
#[test]
fn the_index_of_the_copy_is_not_saved() {
    let content = saved_file(1 << 16);
    let size = content.len();
    let (program, mut input) = Program::piped(Place::new(), &PIPE);
    let writer = std::thread::spawn(move || input.write_all(&content));
    let (mut tab, _) = program.greeted_tab();
    writer.join().expect("no panic").expect("somebody reads");
    // An index is saved before the pages are told of its end.
    tab.next_that("the end of the index", |message| {
        message["ev"] == "index.progress" && message["done"] == true && message["bytes"] == size
    });
    assert!(is_empty(&program.place.folders().index));
}

/// A dropped file that somebody has open can have changes that wait for a save, so its copy is
/// needed as that of standard input is.
#[test]
fn a_dropped_copy_that_is_open_is_deleted_by_nobody_else() {
    let place = Arc::new(Place::new());
    let copy = place.folders().copies.join(format!("{:032x}.json", 1));
    fs::create_dir_all(copy.parent().expect("a folder")).expect("a folder");
    fs::write(&copy, "[1]").expect("a copy");
    fs::write(copy.with_extension("json.name"), "a.json").expect("its name");
    let shown = bigjson::browse::shown_path(&fs::canonicalize(&copy).expect("it is there"));
    // Two have it open.
    let start = || Program::start(Arc::clone(&place), &["--port", "0"]);
    let programs = [start(), start()];
    let [one, two] = programs.each_ref().map(|program| {
        let mut tab = program.greeted_tab().0;
        let file = tab.open(&shown);
        (tab, file)
    });
    let later = std::time::SystemTime::now() + Duration::from_secs(8 * 24 * 60 * 60);
    let clear = || {
        let (code, _, errors) = Program::start(Arc::clone(&place), &["--clear-cache"]).end();
        assert_eq!((code, errors.as_str()), (Some(0), ""));
        copy.exists()
    };
    assert_eq!(place.folders().remove_old_copies(later), 0);
    assert!(clear(), "two have it open");
    for (mut tab, file) in [one, two] {
        assert!(clear(), "somebody has it open");
        // Read again, it is still the same copy.
        tab.ask("file.reload", serde_json::json!({ "file": file["id"] }));
        assert!(clear(), "it was read again");
        tab.ask("file.close", serde_json::json!({ "file": file["id"] }));
    }
    assert!(!clear(), "nobody has it open");
    assert_eq!(copies(&place), [] as [PathBuf; 0]);
}

/// Another bigjson of the same user, at its start and with `--clear-cache`.
#[test]
fn a_copy_in_use_is_deleted_by_nobody_else() {
    let place = Arc::new(Place::new());
    let (program, mut input) = Program::piped(Arc::clone(&place), &PIPE);
    write(&mut input, "ready\n");
    let (mut tab, hello) = program.greeted_tab();
    let file = opened(&mut tab, &hello);
    // Nothing came for eight days.
    let old = std::time::SystemTime::now() - Duration::from_secs(8 * 24 * 60 * 60);
    let age_all = || {
        for path in copies(&place) {
            let file = fs::OpenOptions::new().write(true).open(path);
            file.and_then(|file| file.set_modified(old))
                .expect("an old file");
        }
    };
    age_all();
    let left = copies(&place).len();
    let folders = place.folders();
    assert_eq!(folders.remove_old_copies(std::time::SystemTime::now()), 0);
    let (code, _, errors) = Program::start(Arc::clone(&place), &["--clear-cache"]).end();
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    assert_eq!((copies(&place).len(), left), (3, 3));
    drop(tab);

    // After a crash the lock is gone, and the copy is like any other.
    let mut program = program;
    program.child.kill().expect("it runs");
    program.child.wait().expect("it ends");
    assert_eq!(copies(&place).len(), 3);
    assert_eq!(folders.remove_old_copies(std::time::SystemTime::now()), 1);
    assert_eq!(copies(&place), [] as [PathBuf; 0]);
    assert_eq!(file["name"], copies::STDIN_NAME.as_str());
}
