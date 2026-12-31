//! How bigjson ends when changes are pending (design spec, section 13): it asks once, and
//! leaves no temporary file.
//!
//! The rule itself is tested with a clock that stands still, in `server/program.rs`. Here are
//! the program and what ends with it.
#![cfg(unix)]

mod support;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bigjson::browse::shown_path;
use bigjson::server::testing::{Gate, Hooks};
use bigjson_core::cancel::Cancel;
use bigjson_core::save::{SaveStep, SaveWatch};
use bigjson_text::{Text, quitting};
use serde_json::{Value, json};
#[cfg(target_os = "linux")]
use support::PATIENCE;
use support::program::{Program, tab_at};
use support::server::{OpenAtEnd, Place, numbered_lines, wait_until};
use support::session::hello_that;
use support::tab::Tab;

/// An interrupt that comes so soon after the question is the same one, and a little more. The
/// real program has a real clock.
const PAUSE: Duration = Duration::from_millis(520);

/// No end takes so long: it is a few hundredths of a second. The limit lies between two times
/// of the program itself, which are the same on every machine. An end that forgets to stop the
/// builds of the indexes waits 2 seconds for them, so it must be shorter than that. On a slow
/// machine the server and the last requests can use up their 0.7 seconds each, so it is longer
/// than both.
const SOON: Duration = Duration::from_millis(1_500);

fn set_first(tab: &mut Tab, file: &Value, text: &str) {
    let change = json!({ "kind": "set", "container": [], "id": "0", "path": [], "text": text });
    tab.view(file);
    let fields = json!({ "file": file["id"], "change": change });
    tab.ask("change.add", fields);
}

/// The names in the folder of the files.
fn names(place: &Place) -> Vec<String> {
    let entries = fs::read_dir(place.folders().start).expect("the folder");
    let names = entries.map(|entry| entry.expect("an entry").file_name());
    let mut names: Vec<_> = names
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn read(place: &Place, name: &str) -> String {
    fs::read_to_string(place.path(name)).expect("a file")
}

/// The program with one open file, and a tab.
fn started(content: &str) -> (Program, Tab, Value) {
    let place = Place::new();
    place.write("a.jsonl", content);
    let program = Program::start(place, &["--port", "0", "a.jsonl"]);
    let (tab, mut hello) = program.greeted_tab();
    let file = hello["files"][0].take();
    (program, tab, file)
}

/// The same with a pending change.
fn changed() -> (Program, Tab, Value) {
    let (program, mut tab, file) = started("1\n2\n");
    set_first(&mut tab, &file, "3");
    (program, tab, file)
}

fn asked(fact: &Text, how: &Text) -> String {
    quitting::in_terminal(how, fact).to_string()
}

fn pending(name: &str) -> String {
    asked(&quitting::has_changes(name), &quitting::END_WITHOUT_SAVING)
}

/// The end, with nothing left to say, and the files as they were. Gives how long the program
/// took: to read a large file again takes seconds on some machines.
fn ends_with(program: Program, content: &str) -> Duration {
    let place = Arc::clone(&program.place);
    let begun = Instant::now();
    let (code, _, errors) = program.end();
    let took = begun.elapsed();
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    assert_eq!(names(&place), ["a.jsonl"]);
    assert!(read(&place, "a.jsonl") == content, "the file is another");
    took
}

/// A signal with a program that has not ended after it: it answers.
fn still_there(tab: &mut Tab, file: &Value) {
    let view = tab.view(file);
    let window = tab.window(&view, json!({ "fraction": 0 }), 1, 9);
    assert!(!window["records"].as_array().expect("a list").is_empty());
}

#[test]
fn with_changes_it_asks_first() {
    for signal in ["INT", "QUIT"] {
        let (program, mut tab, file) = changed();
        program.signal(signal);
        assert_eq!(program.problem(), pending("a.jsonl"));
        still_there(&mut tab, &file);
        // The same one once more, as the launcher passes it on without a terminal.
        program.signal(signal);
        still_there(&mut tab, &file);
        std::thread::sleep(PAUSE);
        program.signal(signal);
        ends_with(program, "1\n2\n");
        assert!(tab.is_closed());
    }
}

#[test]
fn after_the_changes_are_gone_one_is_enough() {
    let (program, mut tab, file) = changed();
    program.interrupt();
    assert_eq!(program.problem(), pending("a.jsonl"));
    tab.ask("change.undo", json!({ "file": file["id"] }));
    program.interrupt();
    ends_with(program, "1\n2\n");
}

/// Another tab has changed something since.
#[test]
fn a_yes_is_for_the_question_that_was_asked() {
    let (program, mut tab, file) = changed();
    program.interrupt();
    assert_eq!(program.problem(), pending("a.jsonl"));
    set_first(&mut tab, &file, "4");
    std::thread::sleep(PAUSE);
    program.interrupt();
    assert_eq!(program.problem(), pending("a.jsonl"));
    still_there(&mut tab, &file);
    std::thread::sleep(PAUSE);
    program.interrupt();
    ends_with(program, "1\n2\n");
}

#[test]
fn many_and_odd_names() {
    let place = Place::new();
    let odd = ["01\nb", "02\u{202e}c", "03\u{1b}[2Jd"];
    let mut all: Vec<String> = odd.iter().map(|name| format!("{name}.jsonl")).collect();
    all.extend((4..=12).map(|number| format!("{number:02}.jsonl")));
    for name in &all {
        place.write(name, "1\n");
    }
    let mut args = vec!["--port", "0"];
    args.extend(all.iter().map(String::as_str));
    let program = Program::start(place, &args);
    let (mut tab, hello) = program.greeted_tab();
    for file in hello["files"].as_array().expect("a list") {
        set_first(&mut tab, file, "2");
    }
    program.interrupt();
    let shown = "01\u{fffd}b.jsonl, 02\u{fffd}c.jsonl, 03\u{fffd}[2Jd.jsonl, 04.jsonl, 05.jsonl, \
                 06.jsonl, 07.jsonl, 08.jsonl, 09.jsonl, 10.jsonl";
    let names = quitting::names_and_more(shown, 2);
    assert_eq!(
        program.problem(),
        asked(
            &quitting::have_changes(&names),
            &quitting::END_WITHOUT_SAVING
        )
    );
}

// ---------------------------------------------------------------- during a save

/// So large that a save of it takes a while.
const LARGE_BYTES: usize = 300 * 1024 * 1024;

fn large() -> String {
    let line = format!("\"{}\"\n", "x".repeat(1_021));
    line.repeat(LARGE_BYTES / line.len())
}

/// The program while it writes: the temporary file is there.
fn saving(content: &str) -> (Program, Tab, Value) {
    let (program, mut tab, file) = started(content);
    set_first(&mut tab, &file, "1");
    tab.send("save", json!({ "file": file["id"] }));
    wait_until("the temporary file", || names(&program.place).len() == 2);
    (program, tab, file)
}

/// The program stands still between the two interrupts, so the save does not end meanwhile.
#[test]
fn during_a_save_it_says_so() {
    let content = large();
    let (program, _tab, _) = saving(&content);
    program.interrupt();
    let question = asked(&quitting::is_saved("a.jsonl"), &quitting::STOP_SAVE_AND_END);
    assert_eq!(program.problem(), question);
    program.signal("STOP");
    std::thread::sleep(PAUSE);
    program.interrupt();
    program.signal("CONT");
    ends_with(program, &content);
}

#[test]
fn a_system_that_asks_is_obeyed() {
    let content = large();
    for signal in ["TERM", "HUP"] {
        let (program, mut tab, _) = changed();
        program.signal(signal);
        let took = ends_with(program, "1\n2\n");
        assert!(took < SOON && tab.is_closed(), "{signal}: {took:?}");

        let (program, _tab, _) = saving(&content);
        program.signal(signal);
        let took = ends_with(program, &content);
        assert!(took < SOON, "{signal}: {took:?}");
    }
}

struct HeldAt(SaveStep, Gate);

impl SaveWatch for HeldAt {
    fn before(&self, step: SaveStep) -> io::Result<()> {
        if step == self.0 {
            self.1.wait(&Cancel::new());
        }
        Ok(())
    }
}

/// The end begins while a save is held before `step`, which goes on only so long after that.
/// Gives the file that is left.
fn ended_at(step: SaveStep, later: Duration) -> String {
    let gate = Gate::new();
    let place = Place::new();
    place.write("a.jsonl", "1\n2\n");
    let hooks = Hooks {
        save_watch: Some(Arc::new(HeldAt(step, gate.clone()))),
        ..Hooks::default()
    };
    let mut server = place.start_with(&["a.jsonl"], hooks);
    let _open = OpenAtEnd(gate.clone());
    let (mut tab, mut hello) = server.greeted_tab();
    let file = hello["files"][0].take();
    set_first(&mut tab, &file, "3");
    tab.send("save", json!({ "file": file["id"] }));
    wait_until("the save", || gate.waiting() == 1);
    let opener = std::thread::spawn(move || {
        // The end has begun, and the files are closed.
        let is_closed = tab.is_closed();
        std::thread::sleep(later);
        gate.open();
        is_closed
    });
    assert_eq!(server.stop_running(), [""; 0]);
    // Nothing is at work any more when it has ended.
    let left = names(&server.place);
    let content = read(&server.place, "a.jsonl");
    assert!(opener.join().expect("no panic"), "the end did not begin");
    assert_eq!(left, ["a.jsonl"], "{step:?}");
    content
}

#[test]
fn a_save_is_stopped_by_the_end() {
    for step in [
        SaveStep::Create,
        SaveStep::Write(0),
        SaveStep::Sync,
        SaveStep::CompareAgain,
    ] {
        assert_eq!(ended_at(step, Duration::ZERO), "1\n2\n", "{step:?}");
    }
}

#[test]
fn a_save_that_cannot_be_stopped_ends_first() {
    // Longer than the end waits for anything else.
    let later = Duration::from_secs(1);
    for step in [SaveStep::Rename, SaveStep::SyncFolder] {
        assert_eq!(ended_at(step, later), "3\n2\n", "{step:?}");
    }
}

// ------------------------------------------------------- what else can happen

/// Neither the end of standard input nor the last tab ends the program, and the changes stay.
#[test]
fn nothing_else_ends_it() {
    let (program, mut input) = Program::piped(Place::new(), &["--port", "0", "--from-pipe"]);
    input.write_all(b"1\n2\n").expect("somebody reads");
    let link = program.line();
    let mut tab = tab_at(&link);
    let hello = hello_that(&mut tab, "the input", |hello| {
        hello["files"][0]["records"] == 2
    });
    let file = &hello["files"][0];
    set_first(&mut tab, file, "3");
    drop(input);
    hello_that(&mut tab, "the end of the input", |hello| {
        hello["files"][0]["input"] == "ended"
    });
    drop(tab);
    let mut tab = tab_at(&link);
    let hello = tab.ask("hello", json!({}));
    assert_eq!(hello["files"][0]["pending"], 1, "{hello}");
    drop(tab);
    program.interrupt();
    assert_eq!(program.problem(), pending("stdin"));
    std::thread::sleep(PAUSE);
    program.interrupt();
    let place = Arc::clone(&program.place);
    assert_eq!(program.end().0, Some(0));
    assert!(support::server::is_empty(&place.folders().copies));
}

/// An export and an index are no changes, so nobody is asked. Nothing is left of them.
#[test]
fn an_export_and_an_index_end_with_it() {
    let content = large();
    let started = |args: &[&str]| {
        let place = Place::new();
        place.write("a.jsonl", &content);
        let program = Program::start(place, &[&["--port", "0", "a.jsonl"], args].concat());
        let (tab, mut hello) = program.greeted_tab();
        let file = hello["files"][0].take();
        (program, tab, file)
    };
    for signal in ["INT", "TERM"] {
        let (program, mut tab, file) = started(&[]);
        let view = tab.view(&file);
        let target = shown_path(&program.place.path("x.jsonl"));
        let fields = json!({ "view": view["id"], "format": "jsonl", "path": target });
        tab.send("export", fields);
        wait_until("the export", || names(&program.place).len() == 2);
        program.signal(signal);
        let took = ends_with(program, &content);
        assert!(took < SOON, "{signal}: {took:?}");

        // The lines of the file are being indexed, and a field of them.
        let (program, mut tab, file) = started(&["--session", "s"]);
        let fields = json!({ "file": file["id"], "container": [], "fields": ["a"] });
        tab.ask("index.create", fields);
        tab.event("index.updated");
        program.signal(signal);
        let took = ends_with(program, &content);
        assert!(took < SOON, "{signal}: {took:?}");
    }
}

/// The changes are a reason to ask, and the yes ends the export that has them, too. The program
/// stands still between the two interrupts, so the export does not end meanwhile.
#[test]
fn an_export_with_changes_ends_with_it() {
    let content = large();
    let (program, mut tab, file) = started(&content);
    set_first(&mut tab, &file, "1");
    let view = tab.view(&file);
    let target = shown_path(&program.place.path("x.jsonl"));
    let fields = json!({ "view": view["id"], "format": "jsonl", "path": target });
    tab.send("export", fields);
    wait_until("the export", || names(&program.place).len() == 2);
    program.interrupt();
    assert_eq!(program.problem(), pending("a.jsonl"));
    program.signal("STOP");
    std::thread::sleep(PAUSE);
    program.interrupt();
    program.signal("CONT");
    ends_with(program, &content);
}

/// Nobody reads what the program says about problems, and the pipe is full.
#[cfg(target_os = "linux")]
#[test]
fn a_terminal_that_takes_nothing_holds_up_nothing() {
    /// What a pipe takes on Linux.
    const PIPE_BYTES: usize = 64 * 1024;
    for signals in [&["INT", "INT"][..], &["INT", "TERM"]] {
        let place = Place::new();
        place.write("a.jsonl", "1\n2\n");
        let (_reader, mut writer) = io::pipe().expect("a pipe");
        writer.write_all(&[b'x'; PIPE_BYTES]).expect("it has room");
        let mut child = Command::new(env!("CARGO_BIN_EXE_bigjson"))
            .args(["--no-open", "--port", "0", "a.jsonl"])
            .env("BIGJSON_DATA_DIR", place.data())
            .current_dir(place.folders().start)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(writer)
            .spawn()
            .expect("the program starts");
        let mut out = io::BufReader::new(child.stdout.take().expect("it is piped"));
        let mut link = String::new();
        io::BufRead::read_line(&mut out, &mut link).expect("a link");
        let mut tab = tab_at(link.trim());
        let mut hello = tab.ask("hello", json!({}));
        let file = hello["files"][0].take();
        set_first(&mut tab, &file, "3");
        let id = child.id().to_string();
        let send = |signal: &str| {
            let sent = Command::new("kill").args(["-s", signal, &id]).status();
            assert!(sent.expect("kill is there").success());
        };
        send(signals[0]);
        still_there(&mut tab, &file);
        // Nobody sees when the program has heard the first one. If that was so late that both
        // are the same to it, the next one ends it.
        let mut next = Instant::now() + PAUSE;
        let until = Instant::now() + PATIENCE;
        let status = loop {
            if let Some(status) = child.try_wait().expect("it can be asked") {
                break Some(status);
            }
            if Instant::now() > next {
                send(signals[1]);
                next = Instant::now() + PAUSE;
            }
            if Instant::now() > until {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let code = status.expect("the program does not end").code();
        assert_eq!(code, Some(0), "{signals:?}");
        assert_eq!(read(&place, "a.jsonl"), "1\n2\n");
    }
}

// ------------------------------------------------------- through the launcher

/// The npm package as it is installed: the launcher, and beside it the package of this system
/// with the program. `None` without Node, or on a system without a package.
fn installed(root: &Path) -> Option<PathBuf> {
    let node = Command::new("node").arg("--version").output();
    if !node.is_ok_and(|node| node.status.success()) {
        assert!(
            std::env::var_os("BIGJSON_REQUIRE_NODE").is_none(),
            "there is no Node"
        );
        return None;
    }
    let cpu = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        _ => return None,
    };
    let system = match std::env::consts::OS {
        "macos" => "darwin",
        system => system,
    };
    let own = format!("{system}-{cpu}");
    let bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../npm/launcher/bin");
    fs::create_dir_all(root.join("bin")).expect("a folder");
    for name in ["bigjson.js", "texts.js"] {
        fs::copy(bin.join(name), root.join("bin").join(name)).expect("it is copied");
    }
    let facts = json!({ "optionalDependencies": { format!("@example/{own}"): "1.0.0" } });
    fs::write(root.join("package.json"), facts.to_string()).expect("it is written");
    let package = root.join("node_modules/@example").join(own);
    fs::create_dir_all(&package).expect("a folder");
    fs::write(package.join("package.json"), "{}").expect("it is written");
    let program = env!("CARGO_BIN_EXE_bigjson");
    std::os::unix::fs::symlink(program, package.join("bigjson")).expect("a link");
    Some(root.join("bin/bigjson.js"))
}

/// Without a terminal it passes each signal on, and each means the same. At one it leaves two
/// of them to the terminal, which sends them to the program too.
#[test]
fn the_launcher_passes_each_signal_on() {
    let root = tempfile::tempdir().expect("a folder");
    let Some(launcher) = installed(root.path()) else {
        eprintln!("skipped: there is no Node");
        return;
    };
    let is_at_terminal = fs::File::open("/dev/tty").is_ok();
    let keys = [("INT", "INT"), ("QUIT", "QUIT"), ("INT", "TERM")];
    for (first, second) in keys.into_iter().filter(|_| !is_at_terminal) {
        let place = Place::new();
        place.write("a.jsonl", "1\n2\n");
        let mut command = Command::new("node");
        command.arg(&launcher);
        let args = ["--port", "0", "a.jsonl"];
        let program = Program::spawn(place, &args, &mut command, Stdio::null());
        let (mut tab, mut hello) = program.greeted_tab();
        let file = hello["files"][0].take();
        set_first(&mut tab, &file, "3");
        program.signal(first);
        assert_eq!(program.problem(), pending("a.jsonl"), "{first}");
        still_there(&mut tab, &file);
        std::thread::sleep(PAUSE);
        program.signal(second);
        ends_with(program, "1\n2\n");
    }
    for signal in ["TERM", "HUP"] {
        let place = Place::new();
        place.write("a.jsonl", numbered_lines(9));
        let mut command = Command::new("node");
        command.arg(&launcher);
        let args = ["--port", "0", "a.jsonl"];
        let program = Program::spawn(place, &args, &mut command, Stdio::null());
        let (mut tab, mut hello) = program.greeted_tab();
        set_first(&mut tab, &hello["files"][0].take(), "3");
        program.signal(signal);
        ends_with(program, &numbered_lines(9));
    }
}
