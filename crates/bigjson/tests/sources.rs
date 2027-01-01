//! Files from a manifest, a folder and a list of paths (design spec, section 13,
//! "Several files at once").

mod support;

use std::fs;

use bigjson::server::StartError;
use bigjson::server::testing::{Gate, Handles, Hooks, lists_told};
#[cfg(unix)]
use bigjson_core::limits::SOURCE_FILES_MAX;
use bigjson_text::{files, paths, terminal};
use serde_json::{Value, json};
use support::program::Program;
use support::server::{OpenAtEnd, Place, Server};
#[cfg(unix)]
use support::tab::window;

/// One field of each open file.
fn each(hello: &Value, field: &str) -> Vec<Value> {
    let files = hello["files"].as_array().expect("a list");
    files.iter().map(|file| file[field].clone()).collect()
}

fn names(server: &Server) -> Vec<Value> {
    each(&server.greeted_tab().1, "name")
}

/// Writes files with one record each.
fn write_all(place: &Place, names: &[&str]) {
    for name in names {
        place.write(name, "[1]\n");
    }
}

fn refusal(place: Place, args: &[&str]) -> StartError {
    let started = place.try_start(args, Hooks::default());
    started.err().expect("it does not start")
}

/// Why no file was opened.
fn failures(place: Place, args: &[&str]) -> Vec<String> {
    match refusal(place, args) {
        StartError::NoFileOpened(failures) => failures
            .into_iter()
            .map(|failure| failure.message().to_owned())
            .collect(),
        other => panic!("{other}"),
    }
}

#[test]
fn every_way_opens_its_files() {
    let place = Place::new();
    write_all(
        &place,
        &[
            "1.json",
            "m/2.json",
            "3.json",
            "d/4.json",
            "d/5.jsonl",
            "6.json",
            "7.txt",
            "8.json",
        ],
    );
    place.write("m/list.json", "[\"2.json\", {\"path\": \"../3.json\"}]");
    let args = [
        "--port",
        "0",
        "1.json",
        "--from-file",
        "m/list.json",
        "--from-dir",
        "d",
        "--from-pipe=paths",
        "8.json",
    ];
    let list = b"6.json\r\n\n./7.txt";
    let program = Program::fed(place, &args, list);
    let (_tab, hello) = program.greeted_tab();
    assert_eq!(
        each(&hello, "name"),
        [
            "1.json", "2.json", "3.json", "4.json", "5.jsonl", "6.json", "7.txt", "8.json"
        ]
    );
}

#[test]
fn a_list_can_have_zero_bytes() {
    let place = Place::new();
    write_all(&place, &["a b.json", "c.json"]);
    let args = ["--port", "0", "--from-pipe=paths0"];
    let program = Program::fed(place, &args, b"a b.json\0c.json\0");
    let (_tab, hello) = program.greeted_tab();
    assert_eq!(each(&hello, "name"), ["a b.json", "c.json"]);
}

#[test]
fn a_folder_opens_in_the_order_of_the_dialog() {
    let place = Place::new();
    let shown = ["d/a.JSON", "d/B.ndjson", "d/c.jsonl", "d/.hidden.json"];
    write_all(&place, &shown);
    write_all(&place, &["d/no.txt", "d/json", "d/in/deep.json"]);
    let server = place.start(&["--from-dir", "d"]);
    let wanted = [".hidden.json", "a.JSON", "B.ndjson", "c.jsonl"];
    assert_eq!(names(&server), wanted);
}

#[test]
fn recursive_goes_into_subfolders() {
    let place = Place::new();
    write_all(
        &place,
        &[
            "d/z.json",
            "d/b/2.json",
            "d/b/x/3.json",
            "d/c/4.json",
            "d/.git/no.json",
            "d/node_modules/p/no.json",
            "d/b/node_modules/no.json",
            "out/5.json",
            "out/no.json",
        ],
    );
    let wanted = ["z.json", "2.json", "3.json", "4.json"];
    #[cfg(unix)]
    let wanted = {
        // A folder in a circle, one outside, and a file outside.
        std::os::unix::fs::symlink("..", place.path("d/b/up")).expect("a link");
        std::os::unix::fs::symlink("../out", place.path("d/out")).expect("a link");
        std::os::unix::fs::symlink("../../out/5.json", place.path("d/c/5.json")).expect("a link");
        [&wanted[..], &["5.json"]].concat()
    };
    let server = place.start(&["--from-dir", "d", "--recursive"]);
    assert_eq!(names(&server), wanted);

    // A folder that is named itself is read, whatever its name is.
    let place = Place::new();
    write_all(&place, &["node_modules/a.json", ".b/c.json"]);
    let args = ["--from-dir", "node_modules", "--from-dir", ".b"];
    assert_eq!(names(&place.start(&args)), ["a.json", "c.json"]);
}

#[test]
fn a_file_named_twice_opens_once() {
    let place = Place::new();
    write_all(&place, &["d/a.json", "d/b.json"]);
    let entries = ["d/b.json", "./d/../d/a.json", "d/b.json"];
    #[cfg(unix)]
    let entries = {
        std::os::unix::fs::symlink("d/a.json", place.path("link.json")).expect("a link");
        [&entries[..], &["link.json"]].concat()
    };
    place.write("m.json", json!(entries).to_string());
    let server = place.start(&["d/a.json", "--from-file", "m.json", "--from-dir", "d"]);
    assert_eq!(names(&server), ["a.json", "b.json"]);

    // A manifest that is a link: its paths count from the folder of the link.
    #[cfg(unix)]
    {
        let place = Place::new();
        write_all(&place, &["a.json", "real/a.jsonl"]);
        place.write("real/m.json", "[\"a.json\"]");
        std::os::unix::fs::symlink("real/m.json", place.path("m.json")).expect("a link");
        assert_eq!(names(&place.start(&["--from-file", "m.json"])), ["a.json"]);
    }

    // One that is missing is told once.
    let place = Place::new();
    place.write("m.json", "[\"no.json\", \"no.json\", \"./no.json\"]");
    assert_eq!(failures(place, &["--from-file", "m.json"]).len(), 1);
}

#[test]
fn the_kind_of_an_entry_wins() {
    let place = Place::new();
    write_all(&place, &["a.jsonl", "b.json", "c.jsonl"]);
    let entries = json!([{ "path": "a.jsonl" }, { "path": "b.json", "as": "jsonl" }]);
    place.write("m.json", entries.to_string());
    let server = place.start(&["--as", "json", "--from-file", "m.json", "c.jsonl"]);
    let (_tab, hello) = server.greeted_tab();
    assert_eq!(each(&hello, "kind"), ["json", "jsonl", "json"]);
}

/// The options, and what the message about them holds.
fn faults() -> [(&'static [&'static str], String); 13] {
    let text = str::to_owned;
    let no_files = paths::no_json_files("folder").to_string();
    let [none, text_file] = ["none", "text.txt"].map(|path| paths::not_a_folder(path).to_string());
    let manifest = |file: &str, reason: &str| paths::not_a_manifest(file, reason).to_string();
    // What the reader of JSON says goes on inside the message.
    let not_json = paths::not_json("expected").to_string();
    let not_json = not_json.trim_end_matches(')');
    [
        (&["--from-file", "none.json"], text("No file at none.json")),
        (
            &["--from-file", "folder"],
            manifest("folder", paths::NOT_A_FILE.as_str()),
        ),
        (&["--from-file", "text.txt"], manifest("text.txt", not_json)),
        (
            &["--from-file", "object.json"],
            manifest("object.json", paths::NOT_AN_ARRAY.as_str()),
        ),
        (
            &["--from-file", "wrong.json"],
            manifest("wrong.json", paths::bad_entry(2).as_str()),
        ),
        (
            &["--from-file", "empty.json"],
            manifest("empty.json", paths::NAMES_NO_FILES.as_str()),
        ),
        (
            &["--from-file", "large.json"],
            manifest("large.json", paths::list_too_large(4 << 20).as_str()),
        ),
        (&["--from-file", "missing.json"], text("No file at")),
        (&["--from-file", "folders.json"], text("is a folder")),
        (&["--from-dir", "none"], none),
        (&["--from-dir", "text.txt"], text_file),
        (&["--from-dir", "folder"], no_files.clone()),
        (&["--from-dir", "folder", "--recursive"], no_files),
    ]
}

fn place_with_faults() -> Place {
    let place = Place::new();
    write_all(&place, &["good.json", "folder/a.txt"]);
    place.write("text.txt", "good.json\n");
    place.write("object.json", "{\"path\": \"good.json\"}");
    place.write("wrong.json", "[\"good.json\", 2]");
    place.write("empty.json", "[]");
    let large = format!("[\"good.json\"{}]", " ".repeat(4 << 20));
    place.write("large.json", large);
    place.write("missing.json", "[\"none.json\"]");
    place.write("folders.json", "[\"folder\"]");
    place
}

#[test]
fn faults_of_a_source_do_not_stop_the_others() {
    for (args, message) in faults() {
        let server = place_with_faults().start(&[args, &["good.json"]].concat());
        let (mut tab, hello) = server.greeted_tab();
        assert_eq!(each(&hello, "name"), ["good.json"], "{args:?}");
        assert_eq!(hello.get("openDialog"), None, "{args:?}");
        let failures = server.running().failures();
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].message().contains(&message), "{failures:?}");
        assert_eq!(tab.event("error")["message"], failures[0].message());
    }
}

#[test]
fn only_faults_end_with_code_1() {
    for (args, message) in faults() {
        let found = failures(place_with_faults(), args);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains(&message), "{found:?}");
    }
    let (code, out, errors) = Program::start(place_with_faults(), faults()[5].0).end();
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert_eq!(
        errors,
        format!("{}\n{}", faults()[5].1, terminal::NO_FILE_OPENED)
    );
    // An empty list, and one without an end.
    for (list, message) in [
        (
            &b"\n"[..],
            paths::not_a_list(paths::NAMES_NO_FILES.as_str()),
        ),
        (&[b'a'; (4 << 20) + 1], paths::list_too_large(4 << 20)),
    ] {
        let program = Program::fed(Place::new(), &["--from-pipe=paths"], list);
        let (code, _, errors) = program.end();
        assert_eq!(code, Some(1));
        assert!(errors.contains(message.as_str()), "{errors}");
    }
}

#[cfg(unix)]
#[test]
fn a_subfolder_that_cannot_be_read_is_told() {
    use std::os::unix::fs::PermissionsExt;
    let place = Place::new();
    write_all(&place, &["d/a.json", "d/b/no.json", "d/c.json"]);
    let closed = place.path("d/b");
    let mode = |bits| fs::set_permissions(&closed, fs::Permissions::from_mode(bits));
    mode(0o000).expect("it is closed");
    if fs::read_dir(&closed).is_ok() {
        eprintln!("left out: this user may read everything");
        mode(0o700).expect("it is opened");
        return;
    }
    let server = place.start(&["--from-dir", "d", "--recursive"]);
    mode(0o700).expect("it is opened");
    assert_eq!(names(&server), ["a.json", "c.json"]);
    let failures = server.running().failures();
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(
        failures[0]
            .message()
            .starts_with("You are not allowed to read")
    );
}

/// So many files, `0.json` and so on.
fn numbered(place: &Place, folder: &str, count: usize) {
    for number in 0..count {
        place.write(&format!("{folder}/{number}.json"), "[1]");
    }
}

/// What is said when more are named than open.
const ONLY_FIRST: &str = "bigjson opens only the first 150 files. The others were left out.";

/// The names of the files that are open, and what is said about the start.
fn started(place: Place, args: &[&str]) -> (Vec<String>, Vec<String>) {
    let server = place.start(args);
    let names = names(&server);
    let names = names
        .iter()
        .map(|name| name.as_str().expect("text").to_owned());
    let failures = server.running().failures();
    let said = failures.iter().map(|failure| failure.message().to_owned());
    (names.collect(), said.collect())
}

/// `000.json` and so on, so that their names are in the order of their numbers.
fn in_order(numbers: std::ops::Range<usize>) -> Vec<String> {
    numbers.map(|number| format!("{number:03}.json")).collect()
}

fn write_in(place: &Place, folder: &str, names: &[String]) {
    // Last name first: the order in which they are made says nothing.
    for name in names.iter().rev() {
        place.write(&format!("{folder}/{name}"), "[1]");
    }
}

#[test]
fn the_first_150_files_open() {
    for (count, said) in [(150, &[][..]), (151, &[ONLY_FIRST][..])] {
        let place = Place::new();
        write_in(&place, "d", &in_order(0..count));
        let (names, told) = started(place, &["--from-dir", "d"]);
        assert_eq!(names, in_order(0..150), "{count}");
        assert_eq!(told, said, "{count}");
    }
}

#[test]
fn all_sources_count_together() {
    let place = Place::new();
    write_in(&place, "a", &in_order(0..100));
    write_in(&place, "b", &in_order(100..151));
    let list: Vec<String> = in_order(100..151)
        .iter()
        .map(|name| format!("b/{name}"))
        .collect();
    place.write("m.json", json!(list).to_string());
    let (names, told) = started(place, &["--from-dir", "a", "--from-file", "m.json"]);
    assert_eq!(names, in_order(0..150));
    assert_eq!(told, [ONLY_FIRST]);
}

#[test]
fn plain_files_count_like_the_others() {
    let place = Place::new();
    write_in(&place, "d", &in_order(0..151));
    let paths: Vec<String> = in_order(0..151)
        .iter()
        .map(|name| format!("d/{name}"))
        .collect();
    let args: Vec<&str> = paths.iter().map(String::as_str).collect();
    let (names, told) = started(place, &args);
    assert_eq!(names, in_order(0..150));
    assert_eq!(told, [ONLY_FIRST]);
}

/// A file counts once, under whatever name, and a folder that is named for the file dialog is
/// none.
#[test]
fn the_same_file_counts_once() {
    let place = Place::new();
    write_in(&place, "d", &in_order(0..150));
    place.write("m.json", "[\"d/007.json\", \"d/../d/008.json\"]");
    fs::create_dir(place.path("empty")).expect("a folder");
    let args = [
        "empty",
        "d/000.json",
        "--from-dir",
        "d",
        "--from-file",
        "m.json",
        "d/149.json",
    ];
    let (names, told) = started(place, &args);
    assert_eq!(names, in_order(0..150));
    assert!(told.is_empty(), "{told:?}");

    #[cfg(unix)]
    {
        let place = Place::new();
        write_in(&place, "d", &in_order(0..150));
        // They come first by their names.
        for number in 0..110 {
            let link = place.path(&format!("d/-{number}.json"));
            std::os::unix::fs::symlink("000.json", link).expect("a link");
        }
        let (names, told) = started(place, &["--from-dir", "d"]);
        assert_eq!(names.len(), 150);
        assert!(told.is_empty(), "{told:?}");
    }
}

/// In the order in which they are given, and a folder by name: its files first, then those
/// of its subfolders.
#[test]
fn which_files_are_first_does_not_depend_on_the_disk() {
    let place = Place::new();
    let many: Vec<String> = (0..146)
        .map(|number| format!("m{number:03}.json"))
        .collect();
    write_in(&place, "d", &many);
    let others = [
        "d/B.json",
        "d/a.json",
        "d/0sub/x.json",
        "d/0sub/w.json",
        "z.json",
        "y.json",
    ];
    write_all(&place, &others);
    let args = ["z.json", "--from-dir", "d", "--recursive", "y.json"];
    let (names, told) = started(place, &args);
    let mut wanted = vec![
        "z.json".to_owned(),
        "a.json".to_owned(),
        "B.json".to_owned(),
    ];
    wanted.extend(many);
    wanted.push("w.json".to_owned());
    assert_eq!(names, wanted);
    assert_eq!(told, [ONLY_FIRST]);
}

#[test]
fn both_limits_are_told() {
    let place = Place::new();
    write_in(&place, "d", &in_order(0..151));
    let hooks = Hooks {
        handles: Some(Handles::lent(5)),
        ..Hooks::default()
    };
    let server = place.start_with(&["--from-dir", "d"], hooks);
    assert_eq!(names(&server).len(), 5);
    let failures = server.running().failures();
    let said: Vec<&str> = failures.iter().map(|failure| failure.message()).collect();
    assert_eq!(said, [ONLY_FIRST, files::left_out(145).as_str()]);
}

/// The 150 are for the sources of the command line. A session keeps what it has.
#[test]
fn a_session_can_hold_more_than_150_files() {
    let place = Place::new();
    write_in(&place, "a", &in_order(0..151));
    write_in(&place, "b", &in_order(200..250));
    let server = place.start(&["--session", "s", "--from-dir", "a"]);
    assert_eq!(names(&server).len(), 150);
    let place = server
        .stop()
        .start(&["--session", "s", "--from-dir", "b"])
        .stop();
    let (names, told) = started(place, &["--session", "s"]);
    assert_eq!(names.len(), 200);
    assert!(told.is_empty(), "{told:?}");
}

#[test]
fn the_program_says_that_files_were_left_out_and_runs() {
    let place = Place::new();
    write_in(&place, "d", &in_order(0..151));
    let program = Program::start(place, &["--port", "0", "--from-dir", "d"]);
    let (mut tab, hello) = program.greeted_tab();
    assert_eq!(each(&hello, "id").len(), 150);
    assert_eq!(program.problem(), ONLY_FIRST);
    assert_eq!(tab.event("error")["message"], ONLY_FIRST);
}

/// The whole list is not made and sent for each of many files that a page
/// closes. The gate stands for the moment in which the closes come, so the speed
/// of the machine does not count.
#[test]
fn files_that_are_closed_together_are_told_together() {
    let place = Place::new();
    numbered(&place, "d", 40);
    let gate = Gate::new();
    let hooks = Hooks {
        list_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let server = place.start_with(&["--from-dir", "d"], hooks);
    let _opened = OpenAtEnd(gate.clone());
    let (mut tab, hello) = server.greeted_tab();
    let mut other = server.tab();
    let ids = each(&hello, "id");
    let before = lists_told(server.running());
    for id in &ids[1..] {
        tab.ask("file.close", json!({ "file": id }));
    }
    assert_eq!(lists_told(server.running()), before);
    gate.open();
    for tab in [&mut tab, &mut other] {
        assert_eq!(each(&tab.event("files.updated"), "id"), ids[..1]);
    }
    assert_eq!(lists_told(server.running()), before + 1);
}

#[test]
fn many_missing_files_are_told_in_short() {
    let place = Place::new();
    write_all(&place, &["good.json"]);
    let mut entries: Vec<String> = (0..30).map(|number| format!("no{number}.json")).collect();
    entries.push("good.json".to_owned());
    place.write("m.json", json!(entries).to_string());
    let server = place.start(&["--from-file", "m.json"]);
    // What the terminal prints.
    assert_eq!(server.running().failures().len(), 30);
    let mut tab = server.tab();
    // The first answer comes before the failures, and the second one after them.
    tab.ask("hello", json!({}));
    let told = tab.waiting.iter().filter(|event| event["ev"] == "error");
    let told: Vec<&str> = told
        .map(|event| event["message"].as_str().expect("text"))
        .collect();
    assert_eq!(told.len(), 4, "{told:?}");
    for (told, number) in told[..3].iter().zip(0..) {
        assert!(told.contains(&format!("no{number}.json")), "{told}");
    }
    assert_eq!(told[3], terminal::more_problems_at_start(27).as_str());
}

#[test]
fn clear_cache_goes_before_the_sources() {
    let place = Place::new();
    write_all(&place, &["d/a.json"]);
    let copy = place.folders().copies.join("a.json");
    fs::create_dir_all(&place.folders().copies).expect("the folder");
    fs::write(&copy, "1").expect("a copy");
    let args = ["--port", "0", "--clear-cache", "--from-dir", "d"];
    let program = Program::start(place, &args);
    let (_tab, hello) = program.greeted_tab();
    assert_eq!(each(&hello, "name"), ["a.json"]);
    assert!(!copy.exists());
}

/// Something else, such as the storing of an index, can have the last handle when a file wants
/// it, and has given it back when somebody asks whether there is one.
#[test]
fn a_handle_that_is_back_at_once_changes_nothing() {
    let place = Place::new();
    numbered(&place, "d", 9);
    let hooks = Hooks {
        handles: Some(Handles::lent(5)),
        ..Hooks::default()
    };
    let server = place.start_with(&["--from-dir", "d"], hooks);
    assert_eq!(names(&server).len(), 5);
    let failures = server.running().failures();
    let said: Vec<&str> = failures.iter().map(|failure| failure.message()).collect();
    assert_eq!(said, [files::left_out(4).as_str()]);
}

/// The text of a failed test tells how the program has ended.
#[cfg(unix)]
#[test]
#[should_panic(expected = "It has ended: signal: 11")]
fn a_crash_is_named() {
    let mut crash = std::process::Command::new("sh");
    crash.args(["-c", "kill -SEGV $$"]);
    Program::spawn(Place::new(), &[], &mut crash, std::process::Stdio::null()).line();
}

/// The server keeps enough handles for itself, so that it still answers.
#[cfg(unix)]
#[test]
fn without_handles_the_rest_is_left_out() {
    use std::process::{Command, Stdio};
    let place = Place::new();
    numbered(&place, "d", 150);
    let mut limited = Command::new("sh");
    limited.args(["-c", "ulimit -n 128 && exec \"$0\" \"$@\""]);
    limited.arg(env!("CARGO_BIN_EXE_bigjson"));
    let args = ["--port", "0", "--from-dir", "d"];
    let program = Program::spawn(place, &args, &mut limited, Stdio::null());
    let (mut tab, hello) = program.greeted_tab();
    let open = hello["files"].as_array().expect("a list").len();
    assert!((10..100).contains(&open), "{open}");
    let told = program.problem();
    let left = 150 - open;
    assert!(
        told.contains(&format!("no more files, so {left} of them were left out")),
        "{told}"
    );
    assert_eq!(tab.event("error")["message"], told);
    // What is open can be read.
    let last = hello["files"][open - 1].clone();
    let view = tab.view(&last);
    let id = tab.send("view.window", window(&view, json!({ "fraction": 0 }), 1, 9));
    assert_eq!(tab.whole_window(id).0[0]["text"], "1");
}

/// macOS usually allows 256 open files. The most that the command line opens all open there.
#[cfg(unix)]
#[test]
fn the_files_that_need_no_yes_fit_into_256_handles() {
    use std::process::{Command, Stdio};
    let place = Place::new();
    numbered(&place, "d", SOURCE_FILES_MAX);
    let mut limited = Command::new("sh");
    limited.args(["-c", "ulimit -n 256 && exec \"$0\" \"$@\""]);
    limited.arg(env!("CARGO_BIN_EXE_bigjson"));
    let args = ["--port", "0", "--from-dir", "d"];
    let program = Program::spawn(place, &args, &mut limited, Stdio::null());
    let (mut tab, hello) = program.greeted_tab();
    let files = hello["files"].as_array().expect("a list");
    assert_eq!(files.len(), SOURCE_FILES_MAX);
    // The last one can be read.
    let last = files[files.len() - 1].clone();
    let view = tab.view(&last);
    let id = tab.send("view.window", window(&view, json!({ "fraction": 0 }), 1, 9));
    assert_eq!(tab.whole_window(id).0[0]["text"], "1");
    program.interrupt();
    let (code, _, errors) = program.end();
    assert_eq!(errors, "", "{code:?}");
}
