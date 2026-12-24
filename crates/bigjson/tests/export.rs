//! Exports of the records of a view (design spec, section 11, "Save as and
//! export").

mod support;

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bigjson::server::testing::{Gate, Hooks, PassGate, load};
use bigjson_core::limits::MIB;
use bigjson_core::profile::Profile;
use serde_json::{Value, json};
use support::server::{
    LINES_PER_CHUNK, OpenAtEnd, OpenPassesAtEnd, Place, Server, chunks_of_lines, is_empty,
    numbered_lines, wait_until,
};
use support::tab::{Tab, with_filter};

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
    assert_eq!(
        message,
        format!("{name} is open here. Choose another name.")
    );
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
    assert_eq!(
        error["message"],
        "b.jsonl is open here. Choose another name."
    );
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
            "my.data.filtered.jsonl",
            "{\"n\":8}\n{\"n\":9}\n",
        ),
        (
            &view,
            "json",
            "my.data.filtered.json",
            "[\n{\"n\":8},\n{\"n\":9}\n]\n",
        ),
        (&all, "jsonl", "my.data.jsonl", &numbered_lines(9)),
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
    assert!(message.contains("not a regular file"), "{message}");
}

/// The file disappears while it is written.
#[cfg(unix)]
#[test]
fn a_download_that_breaks_off_shows_no_path_of_ours() {
    let (gate, server, mut tab, file, _opened) = held(4);
    let view = tab.filter(&file, "n > 0");
    let id = tab.send("export", json!({ "view": view["id"], "format": "jsonl" }));
    let downloads = server.place.folders().downloads();
    wait_until("the export", || names_or_none(&downloads) == 1);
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
