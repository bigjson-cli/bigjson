//! Exports of the records of a view (design spec, section 11, "Save as and
//! export").

mod support;

use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use bigjson::server::testing::{Clock, Gate, Hooks, PassGate, load, planned_exports};
use bigjson_core::limits::MIB;
use bigjson_core::path::{FieldPath, FieldStep};
use bigjson_core::profile::{Field, Profile, SeenType};
#[cfg(unix)]
use bigjson_text::files;
use bigjson_text::{exporting, saving};
use serde_json::{Value, json};
use support::indexes::{LOGS_PER_CHUNK, gated, index, logs, pass_threads, with_logs};
use support::server::{
    LINES_PER_CHUNK, OpenAtEnd, OpenPassesAtEnd, Place, Server, chunks_of_lines, is_empty,
    numbered_lines, wait_until,
};
use support::tab::{Tab, window, with_filter};

/// Found by [`FILTER`]: the broken lines and one in ten of the others.
const FILTER: &str = "n % 10 == 0 or not $valid";

/// 10,000 lines, 100 of them broken.
fn mixed_lines() -> String {
    let line = |n: u32| {
        if n % 100 == 55 {
            format!("{{\"n\":{n}\n")
        } else {
            format!("{{\"n\":{n}}}\n")
        }
    };
    (1..=10_000).map(line).collect()
}

fn hooks() -> Hooks {
    Hooks {
        profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
        ..Hooks::default()
    }
}

/// A server, a tab and an open file in the folder `in`.
fn opened(name: &str, content: impl AsRef<[u8]>, hooks: Hooks) -> (Server, Tab, Value) {
    let server = Place::new().start_with(&[], hooks);
    let path = server.write(&format!("in/{name}"), content);
    fs::create_dir(server.path("out")).expect("a folder");
    let mut tab = server.tab();
    let file = tab.open(&path);
    (server, tab, file)
}

/// The same with so many chunks and a gate before each. The last value opens it
/// at the end: it has to be dropped before the server.
fn held(chunks: usize) -> (PassGate, Server, Tab, Value, OpenPassesAtEnd) {
    let gate = PassGate::new();
    let hooks = Hooks {
        pass_gate: Some(gate.clone()),
        ..hooks()
    };
    let (server, tab, file) = opened("a.jsonl", chunks_of_lines(chunks), hooks);
    (gate.clone(), server, tab, file, OpenPassesAtEnd(gate))
}

fn to(view: &Value, format: &str, path: &str) -> Value {
    json!({ "view": view["id"], "format": format, "path": path })
}

fn over(view: &Value, format: &str, path: &str) -> Value {
    let mut fields = to(view, format, path);
    fields["overwrite"] = true.into();
    fields
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).expect("a folder");
    let name = |entry: fs::DirEntry| entry.file_name().to_string_lossy().into_owned();
    let mut names: Vec<String> = entries
        .map(|entry| name(entry.expect("an entry")))
        .collect();
    names.sort();
    names
}

fn unfinished(folder: &Path) -> usize {
    let is_unfinished = |name: &&String| name.ends_with(".tmp");
    names(folder).iter().filter(is_unfinished).count()
}

fn lines_of(path: &Path) -> usize {
    fs::read_to_string(path).expect("a file").lines().count()
}

fn failure(tab: &mut Tab, fields: Value) -> (String, String) {
    let id = tab.send("export", fields);
    let error = tab.answer(id);
    assert_eq!(error["ev"], "error", "{error}");
    let text = |field: &str| error[field].as_str().expect("a text").to_owned();
    (text("code"), text("message"))
}

#[test]
fn the_lines_equal_the_count() {
    let (server, mut tab, file) = opened("a.jsonl", mixed_lines(), hooks());
    let view = tab.filter(&file, FILTER);
    let count = tab.counted(&view);
    assert_eq!(count["matched"], 1_100);
    let answer = tab.ask("export", to(&view, "jsonl", "out/b.jsonl"));
    let path = server.path("out/b.jsonl");
    assert_eq!(answer["path"], bigjson::browse::shown_path(&path));
    assert_eq!(
        (&answer["records"], &answer["skipped"]),
        (&json!(1_100), &json!(0))
    );
    assert_eq!(answer.get("download"), None);
    assert_eq!(lines_of(&path), 1_100);
    let text = fs::read_to_string(&path).expect("a file");
    assert!(
        text.starts_with("{\"n\":10}\n{\"n\":20}\n"),
        "{}",
        &text[..40]
    );
    assert!(text.contains("\n{\"n\":55\n"));
}

/// Items plus records left out are the count, and those left out are the broken
/// ones.
fn check_array(path: &Path, answer: &Value, count: &Value) {
    let text = fs::read_to_string(path).expect("a file");
    let items: Vec<Value> = serde_json::from_str(&text).expect("valid JSON");
    let number = |value: &Value| value.as_u64().expect("a number");
    assert_eq!(items.len() as u64, number(&answer["records"]));
    assert_eq!(
        items.len() as u64 + number(&answer["skipped"]),
        number(&count["matched"])
    );
    assert_eq!(answer["skipped"], count["broken"]);
}

#[test]
fn items_and_left_out_equal_the_count() {
    let (server, mut tab, file) = opened("a.jsonl", mixed_lines(), hooks());
    let view = tab.filter(&file, FILTER);
    let count = tab.counted(&view);
    assert_eq!(count["broken"], 100);
    let answer = tab.ask("export", to(&view, "json", "out/b.json"));
    check_array(&server.path("out/b.json"), &answer, &count);
}

#[test]
fn an_export_does_not_wait_for_the_count() {
    let chunks = 6;
    let (gate, server, mut tab, file, _opened) = held(chunks);
    let view = tab.filter(&file, "n % 3 == 0");
    let first = tab.count_that(&view, "the first count", |_| true);
    assert_eq!(first["done"], false);
    let id = tab.send("export", to(&view, "json", "out/b.json"));
    wait_until("the export", || unfinished(&server.path("out")) == 1);
    gate.open();
    let answer = tab.answer(id);
    let count = tab.counted(&view);
    assert_eq!(count["matched"], (chunks * LINES_PER_CHUNK / 3) as u64);
    assert_eq!(answer["records"], count["matched"]);
    check_array(&server.path("out/b.json"), &answer, &count);
}

#[test]
fn an_export_after_a_stopped_count() {
    let chunks = 8;
    let (gate, server, mut tab, file, _opened) = held(chunks);
    let id = tab.send("view.open", with_filter(&file, json!([]), "n % 3 == 0"));
    let view = tab.answer(id)["view"].take();
    tab.ask("cancel", json!({ "target": id }));
    tab.count_that(&view, "the end", |count| count["cancelled"] == true);
    gate.open();
    let answer = tab.ask("export", to(&view, "jsonl", "out/b.jsonl"));
    assert_eq!(answer["records"], (chunks * LINES_PER_CHUNK / 3) as u64);
    assert_eq!(answer["records"], lines_of(&server.path("out/b.jsonl")));
    assert_eq!(gate.read(), chunks);
}

#[test]
fn an_export_can_be_stopped() {
    let (_gate, server, mut tab, file, _opened) = held(4);
    let view = tab.filter(&file, "n > 0");
    let out = server.path("out");
    server.write("out/old.jsonl", "old");
    let id = tab.send("export", over(&view, "jsonl", "out/old.jsonl"));
    wait_until("the export", || unfinished(&out) == 1);
    tab.ask("cancel", json!({ "target": id }));
    assert_eq!(tab.answer(id)["code"], "cancelled");
    wait_until("the end of the export", || names(&out) == ["old.jsonl"]);
    assert_eq!(
        fs::read(server.path("out/old.jsonl")).expect("a file"),
        b"old"
    );
    // The count goes on.
    wait_until("only the view", || load(server.running()).passes == 1);
}

#[test]
fn an_existing_file_needs_a_word() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks());
    let view = tab.filter(&file, "n > 5");
    tab.ask("export", to(&view, "jsonl", "out/b.jsonl"));
    let view = tab.filter(&file, "n > 7");
    let (code, message) = failure(&mut tab, to(&view, "jsonl", "out/b.jsonl"));
    assert_eq!(
        (code.as_str(), message.as_str()),
        ("exists", "b.jsonl exists")
    );
    assert_eq!(lines_of(&server.path("out/b.jsonl")), 4);
    let answer = tab.ask("export", over(&view, "jsonl", "out/b.jsonl"));
    assert_eq!(
        (&answer["records"], lines_of(&server.path("out/b.jsonl"))),
        (&json!(2), 2)
    );
    assert_eq!(names(&server.path("out")), ["b.jsonl"]);
}

fn assert_open_here(tab: &mut Tab, fields: Value, name: &str) {
    let (code, message) = failure(tab, fields);
    assert_eq!(code, "write_failed");
    assert_eq!(message, saving::target_is_open(name).to_string());
}

#[test]
fn an_open_file_is_never_the_target() {
    let content = numbered_lines(9);
    let (server, mut tab, file) = opened("a.jsonl", &content, hooks());
    let view = tab.filter(&file, "n > 5");
    // Nobody is asked whether to replace it, only to be refused then.
    assert_open_here(&mut tab, to(&view, "jsonl", "in/a.jsonl"), "a.jsonl");
    for path in ["in/a.jsonl", "in/../in/a.jsonl"] {
        assert_open_here(&mut tab, over(&view, "jsonl", path), "a.jsonl");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(server.path("in/a.jsonl"), server.path("out/link.jsonl"))
            .expect("a link");
        assert_open_here(&mut tab, over(&view, "jsonl", "out/link.jsonl"), "a.jsonl");
    }
    let now = fs::read_to_string(server.path("in/a.jsonl"));
    assert_eq!(now.expect("the file"), content);
    assert_eq!(names(&server.path("in")), ["a.jsonl"]);
}

/// Whatever the user says to replacing: without the secret no session opens any more.
#[test]
fn a_file_of_bigjson_is_never_the_target() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks());
    let view = tab.filter(&file, "n > 5");
    let folders = server.place.folders();
    for folder in [&folders.data, &folders.copies, &folders.config] {
        fs::create_dir_all(folder).expect("a folder");
    }
    let key = folders.data.join("key");
    fs::write(&key, "a secret").expect("it is written");
    #[cfg_attr(not(unix), expect(unused_mut, reason = "only Unix has the link"))]
    let mut targets = vec![
        key.clone(),
        folders.copies.join("b.jsonl"),
        folders.config.join("prefs.json"),
    ];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&key, server.path("link")).expect("a link");
        targets.push(server.path("link"));
    }
    for target in targets {
        let fields = over(&view, "jsonl", target.to_str().expect("a path"));
        let (code, message) = failure(&mut tab, fields);
        assert_eq!(code, "write_failed", "{target:?}");
        assert_eq!(message, saving::TARGET_IN_OWN_FOLDER.as_str(), "{target:?}");
    }
    assert_eq!(fs::read(&key).expect("a secret"), b"a secret");
}

/// No byte would come out of the pipe, and the link would be gone: `/dev/stdout` is one.
#[cfg(target_os = "linux")]
#[test]
fn a_link_to_no_file_with_a_name_is_never_replaced() {
    use std::os::fd::AsRawFd;

    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks());
    let view = tab.filter(&file, "n > 5");
    // The server runs in this process.
    let (_reader, writer) = std::io::pipe().expect("a pipe");
    let gone = tempfile::tempfile().expect("a file without a name");
    for (name, number) in [("pipe", writer.as_raw_fd()), ("gone", gone.as_raw_fd())] {
        let leads_to = format!("/proc/self/fd/{number}");
        let link = server.path(&format!("out/{name}"));
        std::os::unix::fs::symlink(&leads_to, &link).expect("a link");
        let to = over(&view, "jsonl", &format!("out/{name}"));
        let (code, message) = failure(&mut tab, to);
        assert_eq!(code, "write_failed");
        assert!(
            message.ends_with(files::LEADS_TO_NO_NAME.as_str()),
            "{message}"
        );
        assert_eq!(fs::read_link(&link).expect("a link"), Path::new(&leads_to));
    }
}

#[test]
fn a_hard_link_to_an_open_file_is_refused() {
    let content = numbered_lines(9);
    let (server, mut tab, file) = opened("a.jsonl", &content, hooks());
    let view = tab.filter(&file, "n > 5");
    server.write("out/copy.jsonl", &content);
    let answer = tab.ask("export", over(&view, "jsonl", "out/copy.jsonl"));
    assert_eq!(answer["records"], 4);
    assert_eq!(lines_of(&server.path("out/copy.jsonl")), 4);

    let link = server.path("out/other.jsonl");
    if let Err(error) = fs::hard_link(server.path("in/a.jsonl"), &link) {
        eprintln!("left out: this file system makes no hard link: {error}");
        return;
    }
    assert_open_here(
        &mut tab,
        over(&view, "jsonl", "out/other.jsonl"),
        "other.jsonl",
    );
    for path in [server.path("in/a.jsonl"), link] {
        assert_eq!(fs::read_to_string(path).expect("a file"), content);
    }
    assert_eq!(names(&server.path("out")), ["copy.jsonl", "other.jsonl"]);
}

#[test]
fn a_file_that_is_opened_meanwhile_is_not_replaced() {
    let (gate, server, mut tab, file, _opened) = held(4);
    let view = tab.filter(&file, "n > 0");
    let target = server.write("out/b.jsonl", "1\n");
    let id = tab.send("export", over(&view, "jsonl", "out/b.jsonl"));
    wait_until("the export", || unfinished(&server.path("out")) == 1);
    tab.open(&target);
    gate.open();
    let error = tab.answer(id);
    assert_eq!(error["code"], "write_failed", "{error}");
    assert_eq!(error["message"], saving::target_is_open("b.jsonl").as_str());
    assert_eq!(names(&server.path("out")), ["b.jsonl"]);
    assert_eq!(
        fs::read(server.path("out/b.jsonl")).expect("a file"),
        b"1\n"
    );
}

#[test]
fn an_export_as_a_download() {
    let (server, mut tab, file) = opened("my.data.jsonl", numbered_lines(9), hooks());
    let view = tab.filter(&file, "n > 7");
    let all = tab.view(&file);
    for (view, format, name, body) in [
        (
            &view,
            "jsonl",
            exporting::name_filtered("jsonl", "my.data").as_str(),
            "{\"n\":8}\n{\"n\":9}\n",
        ),
        (
            &view,
            "json",
            exporting::name_filtered("json", "my.data").as_str(),
            "[\n{\"n\":8},\n{\"n\":9}\n]\n",
        ),
        (
            &all,
            "jsonl",
            exporting::name_export("jsonl", "my.data").as_str(),
            &numbered_lines(9),
        ),
    ] {
        let fields = json!({ "view": view["id"], "format": format });
        let answer = tab.ask("export", fields);
        assert_eq!(answer.get("path"), None);
        let id = answer["download"].as_str().expect("an id");
        let download = server.get(&format!("/download/{id}"), &[&server.own_cookie()]);
        assert_eq!((download.status, download.text().as_str()), (200, body));
        let header = download.header("content-disposition").expect("a name");
        assert!(header.contains(name), "{header}");
    }
}

#[test]
fn a_failed_export_shows_no_path_of_ours() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks());
    let view = tab.filter(&file, "n > 7");
    let downloads = server.place.folders().downloads();
    fs::create_dir_all(downloads.parent().expect("a folder")).expect("a folder");
    fs::write(&downloads, "a file in the way").expect("a file");
    let fields = json!({ "view": view["id"], "format": "json" });
    let (code, message) = failure(&mut tab, fields);
    assert_eq!(code, "write_failed");
    let data = server.place.data().to_string_lossy().into_owned();
    assert!(!message.contains(&data), "{message}");
}

/// Its last bytes are on their way to the disk when the server stops.
#[test]
fn the_end_of_the_server_waits_for_an_export() {
    let gate = Gate::new();
    let place = Place::new();
    let path = place.write("in/a.jsonl", numbered_lines(9));
    fs::create_dir(place.path("out")).expect("a folder");
    let hooks = Hooks {
        flush_gate: Some(gate.clone()),
        ..hooks()
    };
    let _opened = OpenAtEnd(gate.clone());
    let mut server = place.start_with(&[], hooks);
    let mut tab = server.tab();
    let file = tab.open(&path);
    let view = tab.filter(&file, "n > 2");
    tab.send("export", to(&view, "jsonl", "out/b.jsonl"));
    wait_until("the export", || gate.waiting() == 1);
    let out = server.path("out");
    assert_eq!(unfinished(&out), 1);
    let opener = std::thread::spawn(move || {
        // Longer than the server waits for anything else. It decides nothing:
        // without this pause a server that does not wait could pass.
        std::thread::sleep(Duration::from_secs(2));
        gate.open();
    });
    // The runtime, which would wait too, is still there after this.
    server.stop_running();
    assert!(is_empty(&out), "{:?}", names(&out));
    opener.join().expect("no panic");
}

/// It is stopped when it is written, but not offered yet.
#[test]
fn a_stopped_download_is_not_offered() {
    let gate = Gate::new();
    let hooks = Hooks {
        offer_gate: Some(gate.clone()),
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks);
    let _opened = OpenAtEnd(gate.clone());
    let view = tab.filter(&file, "n > 2");
    let fields = json!({ "view": view["id"], "format": "jsonl" });
    let id = tab.send("export", fields);
    wait_until("the download", || gate.waiting() == 1);
    let downloads = server.place.folders().downloads();
    assert_eq!(names_or_none(&downloads), 1);
    tab.ask("cancel", json!({ "target": id }));
    assert_eq!(tab.answer(id)["code"], "cancelled");
    gate.open();
    // One that is offered stays for a minute.
    wait_until("the end of the file", || is_empty(&downloads));
}

/// Opening a pipe waits for the one who writes to it.
#[cfg(unix)]
#[test]
fn a_pipe_is_no_target() {
    /// Lets go of whoever waits at the pipe, also when the test fails.
    struct Writer(std::path::PathBuf);
    impl Drop for Writer {
        fn drop(&mut self) {
            let _ = fs::OpenOptions::new().read(true).write(true).open(&self.0);
        }
    }
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks());
    let pipe = server.path("out/pipe");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.expect("mkfifo runs").success());
    let _writer = Writer(pipe);
    let view = tab.filter(&file, "n > 2");
    let (code, message) = failure(&mut tab, over(&view, "jsonl", "out/pipe"));
    assert_eq!(code, "write_failed");
    assert!(message.ends_with(files::NOT_REGULAR.as_str()), "{message}");
}

/// The file disappears while it is written.
#[cfg(unix)]
#[test]
fn a_download_that_breaks_off_shows_no_path_of_ours() {
    let gate = Gate::new();
    let hooks = Hooks {
        flush_gate: Some(gate.clone()),
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks);
    let _opened = OpenAtEnd(gate.clone());
    let view = tab.filter(&file, "n > 0");
    let id = tab.send("export", json!({ "view": view["id"], "format": "jsonl" }));
    let downloads = server.place.folders().downloads();
    // Behind its last record. One that has only just made its file would make another when
    // that is gone, and the download would be whole.
    wait_until("the export", || gate.waiting() == 1);
    fs::remove_file(downloads.join(&names(&downloads)[0])).expect("it is deleted");
    gate.open();
    let error = tab.answer(id);
    assert_eq!(error["code"], "write_failed", "{error}");
    let message = error["message"].as_str().expect("a sentence");
    assert!(
        message.starts_with("The download cannot be written: "),
        "{message}"
    );
    let data = server.place.data().to_string_lossy().into_owned();
    assert!(!message.contains(&data), "{message}");
    assert!(is_empty(&downloads));
}

#[test]
fn an_export_without_a_filter_has_every_record() {
    let (server, mut tab, file) = opened("a.jsonl", mixed_lines(), hooks());
    let view = tab.view(&file);
    let answer = tab.ask("export", to(&view, "jsonl", "out/b.jsonl"));
    assert_eq!(answer["records"], 10_000);
    let copy = fs::read_to_string(server.path("out/b.jsonl")).expect("a file");
    assert!(copy == mixed_lines(), "it is not the same");
    let empty = server.write("in/empty.jsonl", "");
    let file = tab.open(&empty);
    let view = tab.view(&file);
    assert_eq!(
        tab.ask("export", to(&view, "json", "out/c.json"))["records"],
        0
    );
}

#[test]
fn an_export_of_a_document_waits_for_its_index() {
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.json", "[1,\n2, {\"a\":\n3}]", hooks);
    let _opened = OpenAtEnd(gate.clone());
    let view = tab.view(&file);
    let id = tab.send("export", to(&view, "jsonl", "out/b.jsonl"));
    let stopped = tab.send("export", to(&view, "jsonl", "out/c.jsonl"));
    tab.ask("cancel", json!({ "target": stopped }));
    assert_eq!(tab.answer(stopped)["code"], "cancelled");
    assert!(is_empty(&server.path("out")));
    gate.open();
    assert_eq!(tab.answer(id)["records"], 3);
    let text = fs::read_to_string(server.path("out/b.jsonl")).expect("a file");
    assert_eq!(text, "1\n2\n{\"a\": 3}\n");
    assert_eq!(names(&server.path("out")), ["b.jsonl"]);
}

#[test]
fn few_exports_run_at_once() {
    let (gate, server, mut tab, file, _opened) = held(4);
    let out = server.path("out");
    let view = tab.filter(&file, "n > 0");
    let mut ids: Vec<u64> = (0..5)
        .map(|n| tab.send("export", to(&view, "jsonl", &format!("out/{n}.jsonl"))))
        .collect();
    wait_until("two exports", || unfinished(&out) == 2);
    // Each of them holds the pass, those that wait included, and so does the
    // view.
    wait_until("all exports", || load(server.running()).passes == 6);
    tab.settle();
    assert_eq!(names(&out).len(), 2);
    let last = ids.pop().expect("five");
    tab.ask("cancel", json!({ "target": last }));
    assert_eq!(tab.answer(last)["code"], "cancelled");
    gate.open();
    for id in ids {
        assert_eq!(tab.answer(id)["records"], 4 * LINES_PER_CHUNK);
    }
    let done: Vec<String> = names(&out);
    assert_eq!(done.len(), 4, "{done:?}");
    assert_eq!(unfinished(&out), 0);
}

#[test]
fn an_export_goes_on_when_its_view_is_closed() {
    let (gate, server, mut tab, file, _opened) = held(4);
    let view = tab.filter(&file, "n > 2");
    let id = tab.send("export", to(&view, "jsonl", "out/b.jsonl"));
    wait_until("the export", || unfinished(&server.path("out")) == 1);
    tab.ask("view.close", json!({ "view": view["id"] }));
    gate.open();
    let records = 4 * LINES_PER_CHUNK - 2;
    assert_eq!(tab.answer(id)["records"], records);
    assert_eq!(lines_of(&server.path("out/b.jsonl")), records);
}

#[test]
fn an_export_ends_with_its_file() {
    let (_gate, server, mut tab, file, _opened) = held(4);
    let out = server.path("out");
    for (op, code) in [("file.reload", "not_open"), ("file.close", "not_open")] {
        let view = tab.filter(&file, "n > 2");
        let id = tab.send("export", to(&view, "jsonl", "out/b.jsonl"));
        wait_until("the export", || unfinished(&out) == 1);
        // Also one whose view is gone already.
        tab.ask("view.close", json!({ "view": view["id"] }));
        tab.ask(op, json!({ "file": file["id"] }));
        assert_eq!(tab.answer(id)["code"], code, "{op}");
        wait_until("the end of the export", || is_empty(&out));
    }
}

#[test]
fn an_export_ends_with_its_tab() {
    let (_gate, server, _tab, file, _opened) = held(4);
    let (out, downloads) = (server.path("out"), server.place.folders().downloads());
    let mut other = server.tab();
    let view = other.filter(&file, "n > 2");
    other.send("export", to(&view, "jsonl", "out/b.jsonl"));
    other.send("export", json!({ "view": view["id"], "format": "json" }));
    wait_until("the exports", || {
        unfinished(&out) == 1 && !is_empty(&downloads)
    });
    drop(other);
    wait_until("the end of the exports", || {
        is_empty(&out) && is_empty(&downloads)
    });
    wait_until("the end of the passes", || {
        load(server.running()).passes == 0
    });
}

#[test]
fn the_end_of_the_server_leaves_no_part_of_an_export() {
    let (_gate, server, mut tab, file, opened) = held(4);
    let view = tab.filter(&file, "n > 2");
    tab.send("export", to(&view, "jsonl", "out/b.jsonl"));
    tab.send("export", json!({ "view": view["id"], "format": "json" }));
    tab.send("export", to(&view, "jsonl", "out/c.jsonl"));
    let downloads = server.place.folders().downloads();
    wait_until("the exports", || {
        // Any two of the three.
        let written = usize::from(downloads.is_dir()) * names_or_none(&downloads);
        unfinished(&server.path("out")) + written == 2
    });
    let place = server.stop();
    assert!(
        is_empty(&place.path("out")),
        "{:?}",
        names(&place.path("out"))
    );
    assert!(is_empty(&place.folders().downloads()));
    drop(opened);
}

fn names_or_none(folder: &Path) -> usize {
    fs::read_dir(folder).map_or(0, Iterator::count)
}

/// The records lie in many chunks and are read in many pieces.
#[test]
fn a_large_export_is_complete() {
    let line = |n: u32| {
        format!(
            "{{\"n\":{n},\"text\":\"{}\"}}\n",
            "x".repeat(MIB as usize / 8)
        )
    };
    let lines: String = (0..200).map(line).collect();
    let (server, mut tab, file) = opened("a.jsonl", &lines, hooks());
    let view = tab.filter(&file, "n % 2 == 0");
    let answer = tab.ask("export", to(&view, "jsonl", "out/b.jsonl"));
    assert_eq!(answer["records"], 100);
    let text = fs::read_to_string(server.path("out/b.jsonl")).expect("a file");
    let wanted: String = (0..200).step_by(2).map(line).collect();
    assert!(text == wanted, "it is not what was asked for");
}

// ------------------------------------------------------------------ with a query

/// The same fields and a query.
fn with(mut fields: Value, query: &str) -> Value {
    fields["query"] = query.into();
    fields
}

/// Exports without a path, and gives the answer, what the browser calls the file, and its
/// bytes.
fn downloaded(server: &Server, tab: &mut Tab, view: &Value, fields: Value) -> (Value, String) {
    let mut fields = fields;
    fields["view"] = view["id"].clone();
    let answer = tab.ask("export", fields);
    let id = answer["download"].as_str().expect("an id");
    let download = server.get(&format!("/download/{id}"), &[&server.own_cookie()]);
    assert_eq!(download.status, 200);
    let text = String::from_utf8(download.body.clone()).expect("UTF-8");
    (answer, text)
}

fn numbers(answer: &Value) -> [&Value; 3] {
    [&answer["records"], &answer["skipped"], &answer["failed"]]
}

#[test]
fn a_query_writes_its_outputs() {
    let content =
        "{\"n\":1,\"s\":\"a,b\"}\n{\"n\":2,\"s\":\"=x\"}\n{\"n\":3\n{\"n\":4,\"s\":\"t\\tu\"}\n";
    let (server, mut tab, file) = opened("a.jsonl", content, hooks());
    let view = tab.filter(&file, "n > 1 or not $valid");
    let query = "$.map(r => ({n: r.n, s: r.s}))";
    for (format, expected) in [
        (
            "jsonl",
            "{\"n\":2,\"s\":\"=x\"}\n{\"n\":4,\"s\":\"t\\tu\"}\n",
        ),
        (
            "json",
            "[\n{\"n\":2,\"s\":\"=x\"},\n{\"n\":4,\"s\":\"t\\tu\"}\n]\n",
        ),
        ("csv", "n,s\r\n2,'=x\r\n4,t\tu\r\n"),
        ("tsv", "n\ts\n2\t'=x\n4\tt\\tu\n"),
    ] {
        let path = format!("out/a.{format}");
        let answer = tab.ask("export", with(to(&view, format, &path), query));
        let path = server.path(&path);
        assert_eq!(answer["path"], bigjson::browse::shown_path(&path));
        assert_eq!(numbers(&answer), [&json!(2), &json!(1), &json!(0)]);
        assert_eq!(answer.get("firstFailed"), None);
        assert_eq!(fs::read_to_string(path).expect("a file"), expected);

        let fields = json!({ "format": format, "query": query });
        let (answer, text) = downloaded(&server, &mut tab, &view, fields);
        assert_eq!(numbers(&answer), [&json!(2), &json!(1), &json!(0)]);
        assert_eq!(text, expected);
    }
    assert_eq!(unfinished(&server.path("out")), 0);
}

#[test]
fn every_setting_reaches_the_file() {
    let content = "{\"a\":1,\"t\":\"=1\"}\n{\"t\":\"x\"}\n";
    let (server, mut tab, file) = opened("a.jsonl", content, hooks());
    let view = tab.view(&file);
    let query = "$.map(r => ({a: r.a, t: r.t}))";
    for (settings, expected) in [
        (
            json!({ "format": "jsonl", "missing": "omit" }),
            "{\"a\":1,\"t\":\"=1\"}\n{\"t\":\"x\"}\n",
        ),
        (
            json!({ "format": "jsonl", "missing": { "value": "null" } }),
            "{\"a\":1,\"t\":\"=1\"}\n{\"a\":null,\"t\":\"x\"}\n",
        ),
        (
            json!({ "format": "jsonl", "missing": { "value": " [1.0] " } }),
            "{\"a\":1,\"t\":\"=1\"}\n{\"a\":[1.0],\"t\":\"x\"}\n",
        ),
        (json!({ "format": "csv" }), "a,t\r\n1,'=1\r\n,x\r\n"),
        (
            json!({ "format": "csv", "guard": true }),
            "a,t\r\n1,'=1\r\n,x\r\n",
        ),
        (
            json!({ "format": "csv", "guard": false }),
            "a,t\r\n1,=1\r\n,x\r\n",
        ),
        (
            json!({ "format": "tsv", "excel": true }),
            "\u{feff}a\tt\n1\t'=1\n\tx\n",
        ),
        (
            json!({ "format": "tsv", "excel": false, "missing": { "value": "\"-\"" } }),
            "a\tt\n1\t'=1\n-\tx\n",
        ),
    ] {
        let fields = with(settings.clone(), query);
        let (_, text) = downloaded(&server, &mut tab, &view, fields);
        assert_eq!(text, expected, "{settings}");
    }
}

#[test]
fn a_dollar_is_no_query() {
    let content = "{\"a\": 1}\n{\"a\":\n{ \"b\" : 2 }\n";
    let (server, mut tab, file) = opened("a.jsonl", content, hooks());
    let view = tab.view(&file);
    for query in ["$", " ", "// all", "$ // all\n"] {
        for format in ["jsonl", "json"] {
            let (wanted, without) =
                downloaded(&server, &mut tab, &view, json!({ "format": format }));
            let fields = json!({ "format": format, "query": query });
            let (answer, text) = downloaded(&server, &mut tab, &view, fields);
            assert_eq!(text, without, "{query}");
            assert_eq!(numbers(&answer), numbers(&wanted), "{query}");
            if format == "jsonl" {
                assert_eq!(text, content);
            }
        }
    }
}

/// Fields that no profile of a real file has.
fn fields_named(names: &[&str], provisional: bool) -> Profile {
    let field = |name: &&str| Field {
        path: FieldPath(vec![FieldStep::Key((*name).to_owned())]),
        presence: 1.0,
        types: vec![(SeenType::Null, 1.0)],
        values: Vec::new(),
        numbers: None,
        format: None,
    };
    Profile {
        fields: names.iter().map(field).collect(),
        provisional,
        ..Profile::default()
    }
}

#[test]
fn a_table_without_a_query() {
    let (server, mut tab, file) = opened(
        "a.jsonl",
        "{\"id\":1,\"who\":{\"a\":1}}\n{\"id\":2,\"odd name\":\"x\"}\n",
        Hooks::default(),
    );
    let view = tab.view(&file);
    for fields in [
        json!({ "format": "csv" }),
        json!({ "format": "csv", "query": "$" }),
    ] {
        let (answer, text) = downloaded(&server, &mut tab, &view, fields);
        assert_eq!(text, "id,who,odd name\r\n1,\"{\"\"a\"\":1}\",\r\n2,,x\r\n");
        assert_eq!(answer["records"], 2);
    }

    // Lists in a document, and an object: its members are the records.
    let path = server.write(
        "in/b.json",
        "{\"list\": [{\"a\": 1}, {\"a\": 2, \"b\": 3}], \"one\": {\"x\": {\"c\": 1}, \"y\": {\"c\": 2}}}",
    );
    let file = tab.open(&path);
    tab.indexed(&file);
    for (container, expected) in [
        (json!(["1"]), "a\tb\n1\t\n2\t3\n"),
        (json!(["39"]), "c\n1\n2\n"),
    ] {
        let view = tab.view_in(&file, container);
        let (_, text) = downloaded(&server, &mut tab, &view, json!({ "format": "tsv" }));
        assert_eq!(text, expected);
    }
    // Nothing is known of numbers.
    let path = server.write("in/c.jsonl", "1\n2\n");
    let file = tab.open(&path);
    let view = tab.view(&file);
    let refused = failure(&mut tab, to(&view, "csv", "out/c.csv"));
    let unknown = "The fields of these records are not known. \
                   Write a query that ends in {…} with fixed names.";
    assert_eq!(refused, ("query".to_owned(), unknown.to_owned()));
    assert!(is_empty(&server.path("out")));
}

/// The columns are those of the last profile and not of the first one.
#[test]
fn a_table_waits_for_the_better_profile() {
    let better = Gate::new();
    let taken = AtomicUsize::new(0);
    let hooks = Hooks {
        profile: {
            let better = better.clone();
            Some(Arc::new(move |_, cancel| {
                if taken.fetch_add(1, Ordering::SeqCst) == 0 {
                    return Ok(fields_named(&["a"], true));
                }
                better.wait(cancel);
                Ok(fields_named(&["a", "b"], false))
            }))
        },
        ..Hooks::default()
    };
    let (server, mut tab, file) = opened("a.jsonl", "{\"a\":1,\"b\":2}\n", hooks);
    let _opened = OpenAtEnd(better.clone());
    let view = tab.view(&file);
    let id = tab.send("export", to(&view, "csv", "out/a.csv"));
    wait_until("the second profile", || better.waiting() == 1);
    tab.settle();
    assert!(is_empty(&server.path("out")));
    better.open();
    assert_eq!(tab.answer(id)["records"], 1);
    let text = fs::read_to_string(server.path("out/a.csv")).expect("a file");
    assert_eq!(text, "a,b\r\n1,2\r\n");
}

#[test]
fn a_table_with_too_many_fields_is_refused() {
    let names: Vec<String> = (0..1_001).map(|n| format!("f{n}")).collect();
    let hooks = Hooks {
        profile: Some(Arc::new(move |_, _| {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            Ok(fields_named(&names, false))
        })),
        ..Hooks::default()
    };
    let (server, mut tab, file) = opened("a.jsonl", "{}\n", hooks);
    let view = tab.view(&file);
    let refused = failure(&mut tab, to(&view, "tsv", "out/a.tsv"));
    let many = "These records have more than 1,000 fields. Write a query with those that you want.";
    assert_eq!(refused, ("query".to_owned(), many.to_owned()));
    assert!(is_empty(&server.path("out")));
}

#[test]
fn records_that_fail_are_counted() {
    // Its text would have two brackets for each of 2^40 lists.
    let endless = "$.map(r => r.l.reduce((a, x) => [a, a], 0))";
    let content = format!(
        "{{\"l\":[1]}}\n{{\"l\":[{}1]}}\n{{\"l\":[],\"big\":\"{}\"}}\n{{\"l\":[]}}\n",
        "1,".repeat(39),
        "x".repeat(64 * MIB as usize)
    );
    let (server, mut tab, file) = opened("a.jsonl", content, hooks());
    for view in [tab.view(&file), tab.filter(&file, "len(l) >= 0")] {
        let fields = json!({ "format": "jsonl", "query": endless });
        let (answer, text) = downloaded(&server, &mut tab, &view, fields);
        assert_eq!(text, "[0,0]\n0\n");
        assert_eq!(numbers(&answer), [&json!(2), &json!(0), &json!(2)]);
        assert_eq!(answer["firstFailed"], 2);
    }
}

/// Whatever the pass has done so far, the bytes are the same.
#[test]
fn the_filter_is_applied_first() {
    let chunks = 6;
    let query = "$.map(r => r.n)";
    let lines = chunks * LINES_PER_CHUNK;
    let expected: String = (3..=lines).step_by(3).map(|n| format!("{n}\n")).collect();
    let filter = "n % 3 == 0";

    // Counted: only the matches are read once more, and no chunk.
    let (gate, server, mut tab, file, _opened) = held(chunks);
    gate.open();
    let view = tab.filter(&file, filter);
    tab.counted(&view);
    assert_eq!(gate.read(), chunks);
    tab.ask("export", with(to(&view, "jsonl", "out/a.jsonl"), query));
    assert_eq!(gate.read(), chunks);
    let written = |server: &Server| fs::read_to_string(server.path("out/a.jsonl"));
    assert_eq!(written(&server).expect("a file"), expected);

    // Half counted. Another filter, so that no result is kept.
    let (gate, server, mut tab, file, _opened) = held(chunks);
    gate.let_through(chunks / 2);
    let view = tab.filter(&file, filter);
    wait_until("half of the count", || gate.read() == chunks / 2);
    let id = tab.send("export", with(to(&view, "jsonl", "out/a.jsonl"), query));
    wait_until("the export", || unfinished(&server.path("out")) == 1);
    gate.open();
    assert_eq!(tab.answer(id)["records"], lines / 3);
    assert_eq!(written(&server).expect("a file"), expected);

    // Stopped before anything was counted, but for the chunks that wait at the gate.
    let (gate, server, mut tab, file, _opened) = held(chunks);
    let id = tab.send("view.open", with_filter(&file, json!([]), filter));
    let view = tab.answer(id)["view"].take();
    tab.ask("cancel", json!({ "target": id }));
    tab.count_that(&view, "the end", |count| count["cancelled"] == true);
    gate.open();
    tab.ask("export", with(to(&view, "jsonl", "out/a.jsonl"), query));
    assert_eq!(written(&server).expect("a file"), expected);
}

/// Nobody needs the count of a pass that only an export holds.
#[test]
fn an_export_that_waits_counts_nothing() {
    let (gate, flush) = (PassGate::new(), Gate::new());
    let hooks = Hooks {
        pass_gate: Some(gate.clone()),
        flush_gate: Some(flush.clone()),
        ..hooks()
    };
    let chunks = 16;
    let (server, mut tab, file) = opened("a.jsonl", chunks_of_lines(chunks), hooks);
    let _opened = (OpenPassesAtEnd(gate.clone()), OpenAtEnd(flush.clone()));
    let one = server.write("in/one.jsonl", "1\n");
    let one = tab.open(&one);
    let small = tab.view(&one);
    let others = ["a", "b"].map(|name| {
        let path = format!("out/{name}.jsonl");
        tab.send("export", to(&small, "jsonl", &path))
    });
    wait_until("both exports", || flush.waiting() == 2);

    let id = tab.send("view.open", with_filter(&file, json!([]), "n % 3 == 0"));
    let view = tab.answer(id)["view"].take();
    tab.ask("cancel", json!({ "target": id }));
    let query = with(to(&view, "jsonl", "out/c.jsonl"), "$.map(r => r.n)");
    let third = tab.send("export", query);
    wait_until("its pass", || load(server.running()).passes == 2);
    tab.ask("view.close", json!({ "view": view["id"] }));
    // Another pass is counted beside it. If that of the export counted too, the threads
    // would work for both.
    let other = tab.filter(&file, "n > 0");
    gate.open();
    tab.counted(&other);
    // What was at work before goes on.
    let most = chunks + pass_threads();
    assert!(gate.read() <= most, "{} chunks", gate.read());
    flush.open();
    for id in others {
        assert_eq!(tab.answer(id)["records"], 1);
    }
    assert_eq!(tab.answer(third)["records"], chunks * LINES_PER_CHUNK / 3);
}

/// The index answers what the filter asks, also in the threads of the export.
#[test]
fn an_index_on_a_field_answers_for_an_export() {
    let chunks = 4;
    let (hooks, gate) = gated();
    let (server, mut tab, file) = with_logs(&logs(chunks), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    gate.open();
    index(&mut tab, &file, &["user.id"]);
    let id = tab.send(
        "view.open",
        with_filter(&file, json!([]), "user.id == \"u7\""),
    );
    let view = tab.answer(id)["view"].take();
    let read = gate.read();
    tab.ask("cancel", json!({ "target": id }));
    let fields = json!({ "format": "tsv", "query": "$.map(r => ({n: r.n}))" });
    let (answer, text) = downloaded(&server, &mut tab, &view, fields);
    let found: Vec<u64> = (7..=chunks * LOGS_PER_CHUNK).step_by(50).collect();
    let expected: String = found.iter().map(|n| format!("{n}\n")).collect();
    assert_eq!(text, format!("n\n{expected}"));
    assert_eq!(answer["records"], found.len());
    // The last chunk can still change, so it has no index: the count and the export can
    // each have read it.
    assert!(gate.read() <= read + 2, "{} chunks were read", gate.read());
}

/// Point 6 of the acceptance.
#[test]
fn every_record_gives_a_line() {
    let line = |n: u32| match n % 13 {
        5 => format!("{{\"n\":{n}\n"),
        _ => format!("{{\"n\":{n}}}\n"),
    };
    let content: String = (1..=96).map(line).collect();
    assert_eq!(
        content.lines().filter(|line| !line.ends_with('}')).count(),
        8
    );
    let content = content.trim_start_matches("{\"n\":1}\n").to_owned();
    let content = content.replacen("{\"n\":5\n", "{\"n\":5}\n", 1);
    let (server, mut tab, file) = opened("a.jsonl", &content, hooks());
    for filter in [None, Some("n > 50 or not $valid")] {
        let (view, count) = match filter {
            None => (tab.view(&file), 95),
            Some(text) => {
                let view = tab.filter(&file, text);
                let count = tab.counted(&view)["matched"].as_u64();
                (view, count.expect("a number"))
            }
        };
        let answer = tab.ask(
            "export",
            with(over(&view, "jsonl", "out/a.jsonl"), "$.map(r => r)"),
        );
        assert_eq!(answer["skipped"], 7);
        assert_eq!(answer["records"], count - 7);
        assert_eq!(answer["failed"], 0);
        assert_eq!(answer["records"], lines_of(&server.path("out/a.jsonl")));
    }
}

#[test]
fn a_target_that_was_opened_is_kept() {
    let gate = Gate::new();
    let hooks = Hooks {
        flush_gate: Some(gate.clone()),
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks);
    let _opened = OpenAtEnd(gate.clone());
    for view in [tab.filter(&file, "n > 2"), tab.view(&file)] {
        for query in [None, Some("$.map(r => r.n)")] {
            gate.close();
            let target = server.write("out/b.jsonl", "1\n");
            let mut fields = over(&view, "jsonl", "out/b.jsonl");
            if let Some(query) = query {
                fields = with(fields, query);
            }
            let id = tab.send("export", fields);
            wait_until("the export", || gate.waiting() == 1);
            let open = tab.open(&target);
            gate.open();
            let error = tab.answer(id);
            assert_eq!(error["code"], "write_failed", "{error}");
            assert_eq!(error["message"], saving::target_is_open("b.jsonl").as_str());
            assert_eq!(names(&server.path("out")), ["b.jsonl"]);
            let kept = fs::read(server.path("out/b.jsonl")).expect("a file");
            assert_eq!(kept, b"1\n");
            tab.ask("file.close", json!({ "file": open["id"] }));
        }
    }
}

#[test]
fn the_name_of_a_download() {
    let (server, mut tab, file) = opened("x.jsonl", numbered_lines(3), hooks());
    let (all, some) = (tab.view(&file), tab.filter(&file, "n > 1"));
    for (view, what) in [(&all, "export"), (&some, "filtered")] {
        for format in ["jsonl", "json", "csv", "tsv"] {
            let fields = json!({
                "view": view["id"], "format": format, "query": "$.map(r => ({n: r.n}))",
            });
            let answer = tab.ask("export", fields);
            let id = answer["download"].as_str().expect("an id");
            let download = server.get(&format!("/download/{id}"), &[&server.own_cookie()]);
            let header = download.header("content-disposition").expect("a name");
            let name = format!("x.{what}.{format}");
            assert!(header.contains(&format!("\"{name}\"")), "{header}");
        }
    }
}

#[test]
fn the_view_may_close_meanwhile() {
    let (gate, server, mut tab, file, _opened) = held(4);
    let out = server.path("out");
    let query = "$.map(r => r.n)";
    let view = tab.filter(&file, "n > 2");
    let first = tab.send("export", with(to(&view, "jsonl", "out/a.jsonl"), query));
    wait_until("the export", || unfinished(&out) == 1);
    let all = tab.view(&file);
    let second = tab.send("export", with(to(&all, "jsonl", "out/b.jsonl"), query));
    wait_until("both exports", || unfinished(&out) == 2);
    tab.ask("view.close", json!({ "view": view["id"] }));
    tab.ask("view.close", json!({ "view": all["id"] }));
    // The passes are dropped with the view, and another one begins.
    tab.filter(&file, "n > 5");
    gate.open();
    let lines = 4 * LINES_PER_CHUNK;
    for (id, name, records) in [(first, "a", lines - 2), (second, "b", lines)] {
        assert_eq!(tab.answer(id)["records"], records);
        let path = server.path(&format!("out/{name}.jsonl"));
        assert_eq!(lines_of(&path), records);
    }
}

#[test]
fn a_query_export_can_be_stopped() {
    let (_gate, server, mut tab, file, opened) = held(4);
    let out = server.path("out");
    let query = "$.map(r => r.n)";
    let begin = |tab: &mut Tab| {
        let view = tab.view(&file);
        let id = tab.send("export", with(to(&view, "jsonl", "out/a.jsonl"), query));
        wait_until("the export", || unfinished(&out) == 1);
        id
    };
    let id = begin(&mut tab);
    tab.ask("cancel", json!({ "target": id }));
    assert_eq!(tab.answer(id)["code"], "cancelled");
    wait_until("the end of the export", || is_empty(&out));

    // The end of the server.
    begin(&mut tab);
    let place = server.stop();
    assert!(is_empty(&place.path("out")));
    drop(opened);
}

#[test]
fn another_session_stops_a_query_export() {
    let gate = PassGate::new();
    let hooks = Hooks {
        pass_gate: Some(gate.clone()),
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.jsonl", chunks_of_lines(4), hooks);
    let _opened = OpenPassesAtEnd(gate);
    let view = tab.view(&file);
    let query = "$.map(r => r.n)";
    let id = tab.send("export", with(to(&view, "jsonl", "out/a.jsonl"), query));
    let out = server.path("out");
    wait_until("the export", || unfinished(&out) == 1);
    let mut new = json!({ "name": "x", "files": "none" });
    assert_eq!(tab.refused("session.create", new.clone()), "busy");
    new["force"] = true.into();
    tab.ask("session.create", new);
    assert_eq!(tab.answer(id)["code"], "cancelled");
    wait_until("the end of the export", || is_empty(&out));
}

/// Without its index a document has no chunks, so the export would wait for ever.
#[test]
fn an_index_that_fails_ends_a_query_export() {
    // One without a query hears it from the pass.
    for (filter, query) in [
        (None, "$.map(r => r)"),
        (Some(". > 1"), "$.map(r => r)"),
        (Some(". > 1"), "$"),
    ] {
        // A server for each: an index that has failed is begun again at any time, and could
        // end the next export before the gate is closed.
        let gate = Gate::new();
        let hooks = Hooks {
            index_gate: Some(gate.clone()),
            index_failure: Some(std::io::ErrorKind::TimedOut),
            ..hooks()
        };
        let (server, mut tab, file) = opened("a.json", "[1,2,3]", hooks);
        let _opened = OpenAtEnd(gate.clone());
        let out = server.path("out");
        let view = match filter {
            Some(filter) => tab.filter(&file, filter),
            None => tab.view(&file),
        };
        let id = tab.send("export", with(to(&view, "jsonl", "out/a.jsonl"), query));
        wait_until("the export", || unfinished(&out) == 1);
        gate.open();
        let error = tab.answer(id);
        assert_eq!(error["code"], "read_failed", "{error}");
        assert!(is_empty(&out));
    }
}

/// A compiled query can take much memory, so only few exports have one.
#[test]
fn few_queries_wait_for_an_export() {
    let (gate, server, mut tab, file, _opened) = held(4);
    let out = server.path("out");
    let view = tab.view(&file);
    let query = "$.map(r => r.n)";
    let mut ids: Vec<u64> = (0..7)
        .map(|n| {
            tab.send(
                "export",
                with(to(&view, "jsonl", &format!("out/{n}.jsonl")), query),
            )
        })
        .collect();
    wait_until("two exports", || unfinished(&out) == 2);
    wait_until("the queries", || planned_exports(server.running()) == 4);
    // One that is too long is refused at once.
    let long = with(
        to(&view, "jsonl", "out/long.jsonl"),
        &" ".repeat(256 * 1024 + 1),
    );
    assert_eq!(failure(&mut tab, long).0, "query");
    // One without a query needs no place for it, and is not held up by these.
    let plain = tab.send("export", to(&view, "jsonl", "out/plain.jsonl"));
    tab.settle();
    assert_eq!(planned_exports(server.running()), 4);
    assert_eq!(names(&out).len(), 2);
    let last = ids.pop().expect("seven");
    tab.ask("cancel", json!({ "target": last }));
    assert_eq!(tab.answer(last)["code"], "cancelled");
    gate.open();
    ids.push(plain);
    for id in ids {
        assert_eq!(tab.answer(id)["records"], 4 * LINES_PER_CHUNK);
    }
    assert_eq!(names(&out).len(), 7);
    wait_until("the end of the queries", || {
        planned_exports(server.running()) == 0
    });
}

#[test]
fn a_stage_is_exported_as_any_view() {
    let content = "{\"n\":1,\"a\":1}\n{\"n\":2,\"a\":2}\n{\"n\":3\n{\"n\":4,\"a\":1}\n{\"n\":5}\n";
    let (server, mut tab, file) = opened("a.jsonl", content, hooks());
    let query = "$.map(r => ({n: r.n}))";
    for (rest, bar, skipped, outputs, plain) in [
        (
            false,
            "",
            0,
            vec![1, 4],
            "{\"n\":1,\"a\":1}\n{\"n\":4,\"a\":1}\n",
        ),
        (false, "n > 1", 0, vec![4], "{\"n\":4,\"a\":1}\n"),
        // The rest has what the filter does not show, broken lines included.
        (
            true,
            "",
            1,
            vec![2, 5],
            "{\"n\":2,\"a\":2}\n{\"n\":3\n{\"n\":5}\n",
        ),
        (true, "n > 2", 0, vec![5], "{\"n\":5}\n"),
    ] {
        let spec = json!({
            "mode": "filter", "text": bar, "within": [{ "text": "a == 1", "rest": rest }],
        });
        let fields = json!({ "file": file["id"], "container": [], "spec": spec });
        let view = tab.ask("view.open", fields)["view"].take();
        let fields = json!({ "format": "csv", "query": query });
        let (answer, text) = downloaded(&server, &mut tab, &view, fields);
        let lines: String = outputs.iter().map(|n| format!("{n}\r\n")).collect();
        assert_eq!(text, format!("n\r\n{lines}"), "{rest} {bar}");
        assert_eq!(
            numbers(&answer),
            [&json!(outputs.len()), &json!(skipped), &json!(0)]
        );
        let (_, text) = downloaded(&server, &mut tab, &view, json!({ "format": "jsonl" }));
        assert_eq!(text, plain, "{rest} {bar}");
    }
}

/// `$line` needs the index, which runs beside the export.
#[test]
fn a_query_with_numbers_does_not_wait_for_the_whole_index() {
    let (gate, server, mut tab, file, _opened) = held(3);
    let view = tab.filter(&file, "n % 2 == 0");
    let fields = with(to(&view, "jsonl", "out/a.jsonl"), "$.map(r => $line - r.n)");
    let id = tab.send("export", fields);
    gate.open();
    let records = 3 * LINES_PER_CHUNK / 2;
    assert_eq!(tab.answer(id)["records"], records);
    let text = fs::read_to_string(server.path("out/a.jsonl")).expect("a file");
    assert_eq!(text, "0\n".repeat(records));
}

/// Whatever happens to the file, nothing of it is mixed up.
#[test]
fn a_file_that_changes_while_a_query_is_exported() {
    let query = "$.map(r => r.n)";
    let lines = 4 * LINES_PER_CHUNK;
    let numbers: String = (1..=lines).map(|n| format!("{n}\n")).collect();
    for filter in [None, Some("n > 0")] {
        // It grows: the records that were there are written.
        let (gate, server, mut tab, file, _opened) = held(4);
        let source = server.path("in/a.jsonl");
        let of_all = match filter {
            Some(filter) => tab.filter(&file, filter),
            None => tab.view(&file),
        };
        let id = tab.send("export", with(to(&of_all, "jsonl", "out/a.jsonl"), query));
        // The threads of the view wait there, too. With its file the export has begun, and knows
        // where the records end.
        wait_until("the export", || unfinished(&server.path("out")) == 1);
        wait_until("the threads", || gate.waiting() > 0);
        let grown = fs::OpenOptions::new().append(true).open(&source);
        let mut grown = grown.expect("the file");
        grown.write_all(b"{\"n\":1000}\n").expect("it grows");
        gate.open();
        assert_eq!(tab.answer(id)["records"], lines);
        let text = fs::read_to_string(server.path("out/a.jsonl")).expect("a file");
        assert_eq!(text, numbers);

        // It gets shorter: there is no export.
        let (gate, server, mut tab, file, _opened) = held(4);
        let source = server.path("in/a.jsonl");
        let of_all = match filter {
            Some(filter) => tab.filter(&file, filter),
            None => tab.view(&file),
        };
        let id = tab.send("export", with(to(&of_all, "jsonl", "out/a.jsonl"), query));
        wait_until("the export", || unfinished(&server.path("out")) == 1);
        wait_until("the threads", || gate.waiting() > 0);
        fs::write(&source, "{\"n\":7}\n").expect("it is shorter");
        gate.open();
        let error = tab.answer(id);
        assert_eq!(error["code"], "changed", "{error}");
        // The page hears it, too.
        tab.next_that("file.changed", |message| {
            message["ev"] == "file.changed" && message["what"] == "changed"
        });
        assert!(is_empty(&server.path("out")));
    }
}

#[test]
fn exports_that_wait_for_an_index_take_no_place() {
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.json", "[1,2]", hooks);
    let _opened = OpenAtEnd(gate.clone());
    let view = tab.view(&file);
    let waiting: Vec<u64> = (0..3)
        .map(|n| tab.send("export", to(&view, "jsonl", &format!("out/{n}.jsonl"))))
        .collect();
    let path = server.write("in/b.jsonl", "1\n");
    let file = tab.open(&path);
    let view = tab.view(&file);
    // The lines of a file are found without an index.
    let answer = tab.ask("export", to(&view, "jsonl", "out/b.jsonl"));
    assert_eq!(answer["records"], 1);
    gate.open();
    for id in waiting {
        assert_eq!(tab.answer(id)["records"], 2);
    }
}

/// A filter reads no record above 64 MiB. Whoever exports what it shows hears of those that
/// it could not test, with a query and without one (design spec, sections 8 and 11a).
#[test]
fn records_that_the_filter_cannot_test_are_counted() {
    let before = 2 * LINES_PER_CHUNK;
    let large = format!("{{\"n\":0,\"s\":\"{}\"}}\n", "x".repeat(65 * MIB as usize));
    let mut content = chunks_of_lines(2);
    content.extend(b"{\"n\":1}\n");
    content.extend(large.as_bytes());
    content.extend(b"{\"n\":3}\n");
    let (server, mut tab, file) = opened("a.jsonl", &content, hooks());
    let number = before + 2;
    let size = |path: &str| fs::metadata(server.path(path)).expect("a file").len();
    let rest = json!({
        "file": file["id"], "container": [],
        "spec": { "mode": "filter", "text": "", "within": [{ "text": "n > 0", "rest": true }] },
    });
    for (what, view, records, failed) in [
        // Every record is written as it is, whatever its size.
        ("all", tab.view(&file), before + 3, 0),
        ("n", tab.filter(&file, "n > 0"), before + 2, 1),
        // These two know it without reading it.
        ("$line", tab.filter(&file, "$line > 17"), 2, 0),
        ("rest", tab.ask("view.open", rest)["view"].take(), 1, 0),
    ] {
        if what != "all" {
            let count = tab.counted(&view);
            let expected = (json!(records), json!(failed));
            assert_eq!(
                (count["matched"].clone(), count["skipped"].clone()),
                expected
            );
        }
        for format in ["jsonl", "json"] {
            let answer = tab.ask("export", over(&view, format, "out/a"));
            assert_eq!(
                numbers(&answer),
                [&json!(records), &json!(0), &json!(failed)],
                "{what} {format}"
            );
            let first = (failed > 0).then(|| json!(number));
            assert_eq!(answer.get("firstFailed"), first.as_ref(), "{what}");
            // The large one is there, unless it could not be tested.
            assert_eq!(size("out/a") > 65 * MIB, failed == 0, "{what} {format}");
        }
        if failed > 0 {
            let answer = tab.ask(
                "export",
                with(over(&view, "jsonl", "out/a"), "$.map(r => r.n)"),
            );
            assert_eq!(numbers(&answer), [&json!(records), &json!(0), &json!(1)]);
            assert_eq!(answer["firstFailed"], number);
        }
    }
}

/// The bytes that the open file has now are not those from before. A mixture of both is no
/// export, although nothing of it is broken.
#[test]
fn a_file_that_is_rewritten_meanwhile_is_not_exported() {
    let (gate, flush) = (PassGate::new(), Gate::new());
    for query in [None, Some("$.map(r => r.n)")] {
        for filter in [None, Some("n > 0")] {
            flush.close();
            gate.open();
            let hooks = Hooks {
                no_watcher: true,
                pass_gate: Some(gate.clone()),
                flush_gate: Some(flush.clone()),
                ..hooks()
            };
            let content = numbered_lines(90);
            let (server, mut tab, file) = opened("a.jsonl", &content, hooks);
            let _opened = OpenAtEnd(flush.clone());
            let view = match filter {
                None => tab.view(&file),
                Some(filter) => tab.filter(&file, filter),
            };
            let mut fields = to(&view, "jsonl", "out/a.jsonl");
            if let Some(query) = query {
                fields = with(fields, query);
            }
            let id = tab.send("export", fields.clone());
            wait_until("the export", || flush.waiting() == 1);
            // Of the same size, with the same places of the lines.
            fs::write(server.path("in/a.jsonl"), content.replace('1', "7")).expect("a file");
            flush.open();
            let error = tab.answer(id);
            assert_eq!(error["code"], "changed", "{error}");
            tab.next_that("file.changed", |message| {
                message["ev"] == "file.changed" && message["what"] == "changed"
            });
            assert!(is_empty(&server.path("out")));
            // Read again, it is a file like any other.
            let file = tab.ask("file.reload", json!({ "file": file["id"] }))["file"].take();
            let view = tab.view(&file);
            let answer = tab.ask("export", to(&view, "jsonl", "out/a.jsonl"));
            assert_eq!(answer["records"], 90);
        }
    }
}

/// The open file is read, and not what lies at its path now.
#[test]
fn a_file_that_was_replaced_is_still_exported() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks());
    let view = tab.view(&file);
    let other = server.path("in/b.jsonl");
    fs::write(&other, "7\n").expect("a file");
    fs::rename(&other, server.path("in/a.jsonl")).expect("it takes its place");
    let answer = tab.ask("export", to(&view, "jsonl", "out/a.jsonl"));
    assert_eq!(answer["records"], 9);
}

/// Adds a line, as the program that writes a log.
fn append(path: &Path, line: &str) {
    let log = fs::OpenOptions::new().append(true).open(path);
    let mut log = log.expect("the log");
    log.write_all(line.as_bytes()).expect("a line");
}

/// The open file is read, whatever lies at its path. Nobody has looked at the disk yet.
#[test]
fn a_log_that_grew_and_was_rotated_is_exported() {
    let query = "$.map(r => r.n)";
    for is_deleted in [false, true] {
        let hooks = Hooks {
            no_watcher: true,
            // No preview ends for the time.
            clock: Some(Clock::new()),
            ..hooks()
        };
        let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks);
        let (all, some) = (tab.view(&file), tab.filter(&file, "n > 2"));
        let path = server.path("in/a.jsonl");
        append(&path, "{\"n\":10}\n");
        if is_deleted {
            fs::remove_file(&path).expect("it is deleted");
        } else {
            fs::rename(&path, server.path("in/a.1")).expect("it is moved");
            fs::write(&path, "{\"n\":77}\n").expect("a new one");
        }
        for (view, records) in [(&all, 9), (&some, 7)] {
            for query in ["$", query] {
                let fields = json!({ "format": "jsonl", "query": query });
                let (answer, _) = downloaded(&server, &mut tab, view, fields);
                assert_eq!(answer["records"], records, "{query} {is_deleted}");
                let fields = with(json!({ "view": view["id"], "format": "jsonl" }), query);
                assert_eq!(tab.ask("export.preview", fields)["outputs"], records);
            }
        }
    }
}

#[test]
fn a_log_that_is_rotated_during_an_export() {
    let (gate, flush) = (PassGate::new(), Gate::new());
    let hooks = Hooks {
        no_watcher: true,
        pass_gate: Some(gate.clone()),
        flush_gate: Some(flush.clone()),
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.jsonl", chunks_of_lines(4), hooks);
    let _opened = (OpenPassesAtEnd(gate.clone()), OpenAtEnd(flush.clone()));
    let view = tab.view(&file);
    let query = "$.map(r => r.n)";
    let id = tab.send("export", with(to(&view, "jsonl", "out/a.jsonl"), query));
    wait_until("the threads", || gate.waiting() > 0);
    let path = server.path("in/a.jsonl");
    append(&path, "{\"n\":100}\n");
    fs::rename(&path, server.path("in/a.1")).expect("it is moved");
    gate.open();
    wait_until("the end of the records", || flush.waiting() == 1);
    // The program that writes has the old one open for a while.
    append(&server.path("in/a.1"), "{\"n\":101}\n");
    fs::write(&path, "{\"n\":77}\n").expect("a new one");
    flush.open();
    assert_eq!(tab.answer(id)["records"], 4 * LINES_PER_CHUNK);
}

/// Somebody writes all the time, and moves the log away now and then.
#[test]
fn a_busy_log_is_exported() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(1_000), hooks());
    let path = server.path("in/a.jsonl");
    let is_over = AtomicBool::new(false);
    let view = tab.view(&file);
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            let mut n = 1_000;
            while !is_over.load(Ordering::SeqCst) {
                n += 1;
                append(&path, &format!("{{\"n\":{n}}}\n"));
                std::thread::sleep(Duration::from_millis(50));
                if n == 1_010 {
                    fs::rename(&path, path.with_extension("1")).expect("it is moved");
                    fs::write(&path, "").expect("a new one");
                }
            }
            n
        });
        let mut done = 0;
        // Before the log is moved, and after it.
        while done < 10 || !path.with_extension("1").exists() {
            let id = tab.send(
                "export",
                with(over(&view, "jsonl", "out/a"), "$.map(r => r.n)"),
            );
            let answer = tab.answer(id);
            let is_right = answer["records"]
                .as_u64()
                .is_some_and(|records| records >= 1_000);
            if !is_right {
                is_over.store(true, Ordering::SeqCst);
                panic!("{answer}");
            }
            done += 1;
        }
        is_over.store(true, Ordering::SeqCst);
        writer.join().expect("it writes");
    });
}

/// A large record that the filter knows without reading it is none that it cannot test.
#[test]
fn only_what_cannot_be_tested_has_failed() {
    let long = "x".repeat(65 * MIB as usize);
    let large = format!("{{\"s\":\"{long}\"}}\n");
    let content = format!("{large}{{\"n\":2}}\n{large}{{\"n\":4}}\n");
    let (_server, mut tab, file) = opened("a.jsonl", &content, hooks());
    // The first one is no match whatever it holds.
    let view = tab.filter(&file, "n > 0 and $line > 1");
    assert_eq!(tab.counted(&view)["skipped"], 1);
    for query in ["$", "$.map(r => r.n)"] {
        let answer = tab.ask("export", with(over(&view, "jsonl", "out/a"), query));
        assert_eq!(
            numbers(&answer),
            [&json!(2), &json!(0), &json!(1)],
            "{query}"
        );
        assert_eq!(answer["firstFailed"], 3, "{query}");
    }
}

/// The same for the members of an object, which have names.
#[test]
fn a_member_that_cannot_be_tested_has_failed() {
    let long = "x".repeat(65 * MIB as usize);
    let content = format!("{{\"a\":\"{long}\",\"b\":2,\"c\":\"{long}\",\"d\":4}}");
    let (_server, mut tab, file) = opened("a.json", &content, hooks());
    let view = tab.filter(&file, ". > 0 and $key != \"a\"");
    assert_eq!(tab.counted(&view)["skipped"], 1);
    let answer = tab.ask("export", with(over(&view, "jsonl", "out/a"), "$"));
    assert_eq!(numbers(&answer), [&json!(2), &json!(0), &json!(1)]);
    assert_eq!(answer["firstFailed"], 3);
}

// --------------------------------------------------------- with pending changes

fn add(tab: &mut Tab, file: &Value, change: Value) -> Value {
    tab.ask(
        "change.add",
        json!({ "file": file["id"], "change": change }),
    )
}

fn step(tab: &mut Tab, file: &Value, op: &str) {
    tab.ask(op, json!({ "file": file["id"] }));
}

fn set(id: &str, path: Value, text: &str) -> Value {
    json!({ "kind": "set", "container": [], "id": id, "path": path, "text": text })
}

fn delete(id: &str) -> Value {
    json!({ "kind": "delete", "container": [], "id": id })
}

fn insert(after: Option<&str>, text: &str) -> Value {
    json!({ "kind": "insert", "container": [], "after": after, "text": text })
}

fn bulk(view: &Value, action: Value) -> Value {
    json!({ "kind": "bulk", "view": view["id"], "action": action })
}

/// The records of a view that count, with their numbers, as the screen shows them.
fn shown(tab: &mut Tab, view: &Value) -> Vec<(Value, Value)> {
    let mut fields = window(view, json!({ "fraction": 0 }), 1, 200);
    fields["whole"] = true.into();
    let id = tab.send("view.window", fields);
    let (rows, _) = tab.whole_window(id);
    rows.iter()
        .filter(|row| row["state"] != "deleted" && row["kept"] != true)
        .map(|row| {
            let text = row["text"].as_str().expect("a text");
            let value = serde_json::from_str(text).expect("valid JSON");
            (value, row["number"].clone())
        })
        .collect()
}

/// The filter finds a record by its new value, so the new value is written.
#[test]
fn a_filter_and_the_text_are_of_one_state() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(3), hooks());
    let view = tab.filter(&file, "n >= 3");
    tab.counted(&view);
    // The second line starts at 8.
    add(&mut tab, &file, set("8", json!(["n"]), "50"));
    add(&mut tab, &file, set("16", json!(["n"]), "0"));
    for (query, expected) in [("$", "{\"n\":50}\n"), ("$.map(r => r.n)", "50\n")] {
        let fields = json!({ "format": "jsonl", "query": query });
        let (answer, text) = downloaded(&server, &mut tab, &view, fields);
        assert_eq!((&*text, &answer["records"]), (expected, &json!(1)));
    }
}

/// Each step brings records into the filter or takes some out of it. An export right behind the
/// step has the records that the view shows, with the texts that it shows.
#[test]
fn an_export_chooses_and_writes_what_the_view_shows() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks());
    let (view, low) = (tab.filter(&file, "n > 5"), tab.filter(&file, "n in [2, 3]"));
    tab.counted(&view);
    tab.counted(&low);
    let high = tab.filter(&file, "n in [6, 7]");
    tab.counted(&high);
    // Each line has 8 bytes.
    let set_all =
        |view: &Value, n: &str| bulk(view, json!({ "op": "set", "path": "n", "text": n }));
    for (change, expected) in [
        (set("0", json!(["n"]), "60"), &[60, 6, 7, 8, 9][..]),
        (set_all(&low, "20"), &[60, 20, 20, 6, 7, 8, 9]),
        (set_all(&high, "0"), &[60, 20, 20, 8, 9]),
        (insert(Some("24"), "{\"n\":44}"), &[60, 20, 20, 44, 8, 9]),
        (insert(None, "{\"n\":4}"), &[60, 20, 20, 44, 8, 9]),
        (delete("56"), &[60, 20, 20, 44, 9]),
    ] {
        add(&mut tab, &file, change.clone());
        let written: String = expected
            .iter()
            .map(|n| format!("{{\"n\":{n}}}\n"))
            .collect();
        for (query, text) in [("$", written.clone()), ("$.map(r => ({n: r.n}))", written)] {
            let fields = json!({ "format": "jsonl", "query": query });
            let (answer, found) = downloaded(&server, &mut tab, &view, fields);
            assert_eq!(found, text, "{change}, {query}");
            assert_eq!(answer["records"], expected.len());
        }
        let rows = shown(&mut tab, &view);
        let numbers: Vec<Value> = rows.iter().map(|(value, _)| value["n"].clone()).collect();
        assert_eq!(json!(numbers), json!(expected), "{change}");
        // The next bulk change needs a count.
        for one in [&low, &high] {
            tab.count_that(one, "the count of now", |count| count["done"] == true);
        }
    }
}

/// Every kind of change, in all formats, with and without a filter and a query, to a path and
/// as a download.
#[test]
fn an_export_has_the_changes() {
    let content: String = (1..=9)
        .map(|n| format!("{{\"n\":{n},\"s\":\"x\"}}\n"))
        .collect();
    let (server, mut tab, file) = opened("a.jsonl", content, hooks());
    let (all, some) = (tab.view(&file), tab.filter(&file, "n > 3"));
    tab.counted(&some);
    // Each line has 16 bytes.
    let id = |line: u32| (16 * (line - 1)).to_string();
    let changes = [
        set(&id(1), json!(["n"]), "70"),
        json!({ "kind": "rename", "container": [], "id": id(2), "path": ["s"], "to": "t" }),
        json!({ "kind": "replace", "container": [], "id": id(3), "text": "{\"n\": 30}" }),
        insert(None, "{\"n\":0}"),
        insert(Some(&id(5)), "{\"n\":55}"),
        json!({ "kind": "duplicate", "container": [], "id": id(6) }),
        delete(&id(7)),
        // It stays in the list of the view, and does not match.
        set(&id(8), json!(["n"]), "1"),
    ];
    for change in changes {
        add(&mut tab, &file, change);
    }
    tab.count_that(&some, "the count of now", |count| {
        count["done"] == true && count["matched"] == 8
    });
    add(
        &mut tab,
        &file,
        bulk(&some, json!({ "op": "set", "path": "b", "text": "[1]" })),
    );
    for view in [&all, &some] {
        let rows = shown(&mut tab, view);
        assert_eq!(rows.len(), if *view == all { 11 } else { 8 });
        let values: Vec<&Value> = rows.iter().map(|(value, _)| value).collect();
        let lines: String = values.iter().map(|value| format!("{value}\n")).collect();
        let made = "$.map(r => ({l: $line, n: r.n, t: r.t, b: r.b}))";
        let cell = |value: &Value| match value {
            Value::Null => String::new(),
            other => other.to_string(),
        };
        let table = |between: &str, end: &str| -> String {
            let head = ["l", "n", "t", "b"].join(between) + end;
            let rows = rows.iter().map(|(value, number)| {
                let text = value["t"].as_str().unwrap_or_default().to_owned();
                let cells = [cell(number), cell(&value["n"]), text, cell(&value["b"])];
                cells.join(between) + end
            });
            head + &rows.collect::<String>()
        };
        let objects: Vec<Value> = rows
            .iter()
            .map(|(value, number)| {
                let mut one = json!({ "n": value["n"], "t": value["t"], "b": value["b"] });
                one["l"] = number.clone();
                let object = one.as_object_mut().expect("an object");
                object.retain(|_, value| !value.is_null());
                one
            })
            .collect();
        for (format, query, expected) in [
            ("jsonl", "$", lines),
            ("csv", made, table(",", "\r\n")),
            ("tsv", made, table("\t", "\n")),
        ] {
            let fields = json!({ "format": format, "query": query });
            let (answer, text) = downloaded(&server, &mut tab, view, fields);
            if format == "jsonl" {
                let parsed = |text: &str| -> Vec<Value> {
                    let lines = text.lines();
                    lines
                        .map(|line| serde_json::from_str(line).expect("valid JSON"))
                        .collect()
                };
                assert_eq!(parsed(&text), parsed(&expected));
            } else {
                assert_eq!(text, expected);
            }
            assert_eq!(numbers(&answer), [&json!(rows.len()), &json!(0), &json!(0)]);
        }
        let path = server.path("out/b.json");
        for (query, expected) in [("$", json!(values)), (made, json!(objects))] {
            let answer = tab.ask("export", with(over(view, "json", "out/b.json"), query));
            assert_eq!(answer["records"], rows.len());
            let text = fs::read_to_string(&path).expect("a file");
            let written: Value = serde_json::from_str(&text).expect("valid JSON");
            assert_eq!(written, expected);
        }
    }
    // What was not touched is as it was, byte for byte.
    let (_, text) = downloaded(&server, &mut tab, &all, json!({ "format": "jsonl" }));
    assert_eq!(text.lines().nth(4), Some("{\"n\":4,\"s\":\"x\",\"b\":[1]}"));
    step(&mut tab, &file, "change.undo");
    let (_, text) = downloaded(&server, &mut tab, &all, json!({ "format": "jsonl" }));
    assert_eq!(text.lines().nth(4), Some("{\"n\":4,\"s\":\"x\"}"));
    assert_eq!(text.lines().next(), Some("{\"n\":0}"));
}

/// A record that is broken in the file is left out as long as it is broken.
#[test]
fn a_mended_record_is_exported() {
    let (server, mut tab, file) = opened("a.jsonl", "{\"n\":1}\n{\"n\":\n3\n", hooks());
    let view = tab.view(&file);
    let left_out = |tab: &mut Tab| {
        let fields = json!({ "format": "json" });
        let (answer, _) = downloaded(&server, tab, &view, fields);
        (answer["records"].clone(), answer["skipped"].clone())
    };
    assert_eq!(left_out(&mut tab), (json!(2), json!(1)));
    add(
        &mut tab,
        &file,
        json!({ "kind": "replace", "container": [], "id": "8", "text": "2" }),
    );
    assert_eq!(left_out(&mut tab), (json!(3), json!(0)));
}

/// The steps that come behind an export do not reach it, also while it waits for its turn: its
/// choice, its texts and its deleted records are those of its start.
#[test]
fn an_export_keeps_the_state_it_began_with() {
    let flush = Gate::new();
    let hooks = Hooks {
        flush_gate: Some(flush.clone()),
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks);
    let _opened = OpenAtEnd(flush.clone());
    let one = server.write("in/one.jsonl", "1\n");
    let one = tab.open(&one);
    let small = tab.view(&one);
    let (all, some) = (tab.view(&file), tab.filter(&file, "n > 0"));
    tab.counted(&some);
    let set_all = |value: &str| json!({ "op": "set", "path": "m", "text": value });
    for (view, query) in [
        (&some, "$"),
        (&some, "$.map(r => r)"),
        (&all, "$.map(r => r)"),
    ] {
        add(&mut tab, &file, bulk(&some, set_all("1")));
        add(&mut tab, &file, delete("8"));
        add(&mut tab, &file, insert(Some("0"), "{\"n\":100,\"m\":1}"));
        tab.count_that(&some, "the count of now", |count| {
            count["done"] == true && count["total"] == 9
        });
        // No other export has a turn as long as these two are at their ends.
        flush.close();
        let others = ["a", "b"].map(|name| {
            let path = format!("out/{name}.jsonl");
            tab.send("export", over(&small, "jsonl", &path))
        });
        wait_until("both exports", || flush.waiting() == 2);
        let passes = load(server.running()).passes;
        let id = tab.send("export", with(over(view, "jsonl", "out/c.jsonl"), query));
        wait_until("its state", || {
            load(server.running()).passes > passes || planned_exports(server.running()) == 1
        });
        for _ in 0..3 {
            step(&mut tab, &file, "change.undo");
        }
        add(&mut tab, &file, set("0", json!(["n"]), "1000"));
        tab.count_that(&some, "the count of now", |count| {
            count["done"] == true && count["total"] == 9 && count["matched"] == 9
        });
        add(&mut tab, &file, bulk(&some, set_all("2")));
        flush.open();
        for id in others {
            assert_eq!(tab.answer(id)["records"], 1);
        }
        let answer = tab.answer(id);
        assert_eq!(answer["records"], 9, "{answer}");
        let text = fs::read_to_string(server.path("out/c.jsonl")).expect("a file");
        let expected = [1, 100].into_iter().chain(3..=9);
        let expected: String = expected
            .map(|n| format!("{{\"n\":{n},\"m\":1}}\n"))
            .collect();
        assert_eq!(text, expected);
        step(&mut tab, &file, "change.discard");
    }
}

/// The bytes that lie between the changes are read from a file that is another one now.
#[test]
fn a_file_that_changes_under_an_export_with_changes() {
    let gate = Gate::new();
    let hooks = Hooks {
        flush_gate: Some(gate.clone()),
        no_watcher: true,
        ..hooks()
    };
    let content = numbered_lines(9);
    let (server, mut tab, file) = opened("a.jsonl", &content, hooks);
    let _opened = OpenAtEnd(gate.clone());
    let view = tab.view(&file);
    add(&mut tab, &file, set("0", json!(["n"]), "7"));
    let id = tab.send("export", to(&view, "jsonl", "out/a.jsonl"));
    wait_until("the export", || gate.waiting() == 1);
    fs::write(server.path("in/a.jsonl"), content.replace('9', "8")).expect("it is written");
    gate.open();
    assert_eq!(tab.answer(id)["code"], "changed");
    assert!(is_empty(&server.path("out")));
}

/// The records that the filter could not test are those of now: one marked deleted is none of
/// them, and one that has a short text now was tested.
#[test]
fn what_cannot_be_tested_is_counted_as_it_looks() {
    let large = format!("\"{}\"", "x".repeat(65 << 20));
    let lines = format!("1\n{large}\n3\n{large}\n");
    let members = format!("{{\"a\":1,\"b\":{large},\"c\":3,\"d\":{large}}}");
    let ids = |second: usize, fourth: usize| [second.to_string(), fourth.to_string()];
    let size = large.len();
    for (name, content, [second, fourth]) in [
        ("a.jsonl", lines, ids(2, size + 5)),
        ("a.json", members, ids(7, 7 + size + 5 + 6)),
    ] {
        let (server, mut tab, file) = opened(name, content, hooks());
        let view = tab.filter(&file, "$raw in [\"3\", \"[4,4]\"]");
        tab.counted(&view);
        let failed = |tab: &mut Tab| {
            let fields = json!({ "format": "jsonl" });
            let (answer, text) = downloaded(&server, tab, &view, fields);
            (
                text,
                answer["failed"].clone(),
                answer["firstFailed"].clone(),
            )
        };
        let of = |text: &str, count: u32, first: Value| (text.to_owned(), json!(count), first);
        assert_eq!(failed(&mut tab), of("3\n", 2, json!(2)), "{name}");
        add(&mut tab, &file, delete(&second));
        assert_eq!(failed(&mut tab), of("3\n", 1, json!(4)), "{name}");
        let short = json!({ "kind": "replace", "container": [], "id": fourth, "text": "[4,4]" });
        add(&mut tab, &file, short);
        assert_eq!(failed(&mut tab), of("3\n[4,4]\n", 0, Value::Null), "{name}");
    }
}

/// Also when it has changes, which only Save may write into it.
#[test]
fn an_export_never_writes_over_an_open_file() {
    let content = numbered_lines(3);
    let (server, mut tab, file) = opened("a.jsonl", &content, hooks());
    let view = tab.filter(&file, "n > 0");
    add(&mut tab, &file, set("0", json!(["n"]), "7"));
    for query in ["$", "$.map(r => r)"] {
        let (code, message) = failure(&mut tab, with(over(&view, "jsonl", "in/a.jsonl"), query));
        assert_eq!(code, "write_failed");
        assert_eq!(message, saving::target_is_open("a.jsonl").as_str());
    }
    let kept = fs::read_to_string(server.path("in/a.jsonl")).expect("a file");
    assert_eq!(kept, content);
    assert_eq!(names(&server.path("in")), ["a.jsonl"]);
}
