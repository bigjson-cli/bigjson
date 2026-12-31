//! Indexes on fields: building, keeping and deleting them (design spec, section 8a).

mod support;

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Instant, SystemTime};

use bigjson::server::testing::{Clock, Gate, Hooks, PassGate, field_room, indexed_chunks};
use bigjson_core::limits::{CHUNK_BYTES, PROGRESS_EVENTS_PER_SECOND, SESSION_INDEX_SAVE_INTERVAL};
use bigjson_text::{filters, indexes};
use serde_json::{Value, json};
use support::indexes::{
    LOGS_PER_CHUNK, again, any_size, errors_in, field_files, fields, folder_of, gated, index,
    indexes_that, listed, logs, logs_from, of, on_the_disk, pass_threads, ready, states, with_logs,
};
use support::server::{OpenAtEnd, OpenPassesAtEnd, Place, Server, numbered_lines, wait_until};
use support::session::{hello_that, indexed, only, state};
use support::tab::{Tab, each, window};

fn root() -> Value {
    json!([])
}

fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    let row = |(name, state): &(&str, &str)| ((*name).to_owned(), (*state).to_owned());
    rows.iter().map(row).collect()
}

/// The next `index.updated` about a container that `fits`. Those before it are dropped.
fn updated(tab: &mut Tab, what: &str, fits: impl Fn(&Value) -> bool) -> Value {
    loop {
        let event = tab.next_that(what, |message| message["ev"] == "index.updated");
        if fits(&event) {
            return event;
        }
    }
}

/// How many messages of this name are in line.
fn count_of(tab: &Tab, name: &str) -> usize {
    let messages = tab.waiting.iter();
    messages.filter(|message| message["ev"] == name).count()
}

// ------------------------------------------------------------------- building

#[test]
fn a_field_is_indexed() {
    const CHUNKS: usize = 12;
    let (hooks, gate) = gated();
    let (server, mut tab, file) = with_logs(&logs(CHUNKS as u64), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    tab.view(&file);
    // Another tab shows nothing, so nothing is told there.
    let mut other = server.tab();
    let begun = Instant::now();
    tab.ask("index.create", fields(&file, &root(), &["level"]));
    // Before it, one can say that the index of the records is saved now.
    let first = updated(&mut tab, "the beginning", |event| {
        event["fields"] != json!([])
    });
    assert_eq!(
        (&first["file"], &first["container"]),
        (&file["id"], &root())
    );
    assert_eq!(states(&first), pairs(&[("level", "building")]));
    let field = &first["fields"][0];
    assert_eq!(
        (&field["share"], &field["builtAt"]),
        (&json!(0.0), &json!(null))
    );
    let mut last = 0.0;
    let mut events = 1;
    // The last chunk can still change, so it is not read.
    for chunk in 1..CHUNKS {
        gate.let_through(1);
        wait_until("a chunk", || gate.read() == chunk);
        if chunk % 4 == 0 {
            let event = updated(&mut tab, "progress", |event| {
                event["fields"][0]["share"].as_f64() > Some(last)
            });
            events += 1;
            last = event["fields"][0]["share"].as_f64().expect("a number");
            assert_eq!(event["fields"][0]["state"], "building");
            assert!(last < 1.0, "{last}");
        }
    }
    let end = loop {
        let event = tab.event("index.updated");
        events += 1;
        if event["fields"][0]["state"] == "ready" {
            break event;
        }
    };
    let per_second = u128::from(PROGRESS_EVENTS_PER_SECOND);
    let most = begun.elapsed().as_millis() * per_second / 1_000 + 3;
    assert!(events <= most, "{events} events, and {most} are allowed");
    let field = &end["fields"][0];
    assert_eq!(field["share"], 1.0);
    assert!(field["bytes"].as_u64() > Some(0), "{field}");
    assert!(
        field["builtAt"].as_i64() > Some(1_700_000_000_000),
        "{field}"
    );
    assert_eq!(end.get("refused"), None);
    let list = listed(&mut tab, &file, &root());
    assert_eq!(list["fields"], end["fields"]);
    tab.settle();
    assert_eq!(count_of(&tab, "index.updated"), 0);
    other.settle();
    assert_eq!(count_of(&other, "index.updated"), 0);
    assert_eq!(gate.read(), CHUNKS - 1);
}

#[test]
fn an_index_is_there_after_a_new_start() {
    let (server, mut tab, file) = with_logs(&logs(4), any_size(Hooks::default()));
    let before = index(&mut tab, &file, &["level", "user.id"]);
    drop(tab);
    let (hooks, gate) = gated();
    let (server, mut tab, file) = again(server.stop(), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    // The first answer says so, and nothing is read for it.
    let after = listed(&mut tab, &file, &root());
    assert_eq!(after["fields"], before["fields"]);
    assert_eq!(file["indexes"], on_the_disk(&server));
    let view = tab.filter(&file, "level == \"error\"");
    gate.let_through(1);
    let count = tab.counted(&view);
    assert_eq!(count["matched"], errors_in(4 * LOGS_PER_CHUNK));
    assert_eq!(gate.read(), 1, "more than the last chunk was read");
}

#[test]
fn half_an_index_goes_on() {
    // More than the threads take before the gate. One that is free counts the last chunk,
    // which is not read, at once.
    let chunks = pass_threads() + 8;
    let (hooks, gate) = gated();
    let (server, mut tab, file) = with_logs(&logs(chunks as u64), hooks);
    let opened = OpenPassesAtEnd(gate.clone());
    tab.ask("index.create", fields(&file, &root(), &["level"]));
    gate.let_through(4);
    let id = file["id"].as_u64().expect("a number");
    wait_until("four chunks", || {
        indexed_chunks(server.running(), id, "level") == Some(4)
    });
    drop(tab);
    let place = server.stop();
    drop(opened);
    let (hooks, gate) = gated();
    let (_server, mut tab, file) = again(place, hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let list = listed(&mut tab, &file, &root());
    assert_eq!(states(&list), pairs(&[("level", "building")]));
    let share = list["fields"][0]["share"].as_f64().expect("a share");
    assert!((share - 4.0 / chunks as f64).abs() < 0.001, "{share}");
    gate.open();
    ready(&mut tab, &file, &root());
    assert_eq!(gate.read(), chunks - 1 - 4);
}

/// As after a crash between the building and the writing of the state.
#[test]
fn an_index_that_the_session_does_not_name_goes() {
    let (server, mut tab, file) = with_logs(&logs(3), any_size(Hooks::default()));
    index(&mut tab, &file, &["level"]);
    let session = only(&server.place).join("session.jsonl");
    wait_until("the state", || {
        state(&server.place)["files"][0]["indexed"].is_array()
    });
    let before = fs::read(&session).expect("the state");
    index(&mut tab, &file, &["ts"]);
    drop(tab);
    let place = server.stop();
    let both = field_files(&only(&place)).len();
    fs::write(&session, before).expect("it is written");
    let (server, mut tab, file) = again(place, any_size(Hooks::default()));
    let list = ready(&mut tab, &file, &root());
    assert_eq!(states(&list), pairs(&[("level", "ready")]));
    assert!(field_files(&only(&server.place)).len() < both);
    assert_eq!(field_room(server.running()), Some(on_the_disk(&server)));
}

/// The same when it names no field at all: nobody would ever open them.
#[test]
fn indexes_go_when_the_session_names_none() {
    let (server, mut tab, file) = with_logs(&logs(3), any_size(Hooks::default()));
    let session = only(&server.place).join("session.jsonl");
    wait_until("the state", || {
        state(&server.place)["files"][0]["key"].is_string()
    });
    let before = fs::read(&session).expect("the state");
    index(&mut tab, &file, &["level", "ts"]);
    let records = listed(&mut tab, &file, &root())["records"]["builtAt"].clone();
    drop(tab);
    let place = server.stop();
    assert!(!field_files(&only(&place)).is_empty());
    fs::write(&session, before).expect("it is written");
    let (server, mut tab, file) = again(place, any_size(Hooks::default()));
    assert_eq!(file.get("indexes"), None);
    let list = listed(&mut tab, &file, &root());
    assert_eq!(list["fields"], json!([]));
    // That of the records is not one of them.
    assert_eq!(list["records"]["builtAt"], records);
    assert_eq!(on_the_disk(&server), 0);
    index(&mut tab, &file, &["level"]);
    assert_eq!(field_room(server.running()), Some(on_the_disk(&server)));
}

/// When it names some of another list, these go as soon as somebody looks at theirs.
#[test]
fn indexes_go_when_the_session_names_those_of_another_list() {
    let place = Place::new();
    let text = "{\"one\":[{\"id\":1},{\"id\":2}],\"two\":[{\"id\":1},{\"id\":2}]}";
    place.write("a.json", text);
    let args = ["--session", "a", "a.json"];
    let server = place.start_with(&args, any_size(Hooks::default()));
    let file = indexed(&server)["files"][0].clone();
    let mut tab = server.tab();
    let session = only(&server.place).join("session.jsonl");
    let at = |name: &str| json!([text.find(name).map(|at| (at - 1).to_string())]);
    let lists = [at("one"), at("two")];
    tab.ask("index.create", fields(&file, &lists[0], &["id"]));
    ready(&mut tab, &file, &lists[0]);
    let of_one = field_files(&only(&server.place)).len();
    wait_until("the state", || {
        state(&server.place)["files"][0]["indexed"].is_array()
    });
    let before = fs::read(&session).expect("the state");
    tab.ask("index.create", fields(&file, &lists[1], &["id"]));
    ready(&mut tab, &file, &lists[1]);
    drop(tab);
    let place = server.stop();
    assert_eq!(field_files(&only(&place)).len(), 2 * of_one);
    fs::write(&session, before).expect("it is written");
    let server = place.start_with(&args[..2], any_size(Hooks::default()));
    let file = indexed(&server)["files"][0].clone();
    let mut tab = server.tab();
    ready(&mut tab, &file, &lists[0]);
    assert_eq!(listed(&mut tab, &file, &lists[1])["fields"], json!([]));
    assert_eq!(field_files(&only(&server.place)).len(), of_one);
    assert_eq!(field_room(server.running()), Some(on_the_disk(&server)));
}

/// Damages the end of the last piece of each field.
fn damage(folder: &Path) {
    for (path, bytes) in field_files(folder) {
        let name = path.file_name().expect("a name").to_string_lossy();
        if name.ends_with(".data") && !name.starts_with("records") {
            let mut file = OpenOptions::new().write(true).open(&path).expect("it");
            file.seek(SeekFrom::Start(bytes - 8)).expect("its end");
            file.write_all(b"damaged!").expect("it is written");
        }
    }
}

/// In a document, a chunk that is missing is missing: unlike that of a file of lines, the
/// last one is kept.
#[test]
fn a_list_without_one_of_its_chunks_is_not_ready() {
    let place = Place::new();
    let records: Vec<String> = (0..10_000)
        .map(|n| format!("{{\"id\":{},\"pad\":\"{}\"}}", n % 10, "-".repeat(1000)))
        .collect();
    place.write("a.json", format!("{{\"list\":[{}]}}", records.join(",")));
    let args = ["--session", "a", "a.json"];
    let server = place.start_with(&args, any_size(Hooks::default()));
    let file = indexed(&server)["files"][0].clone();
    let mut tab = server.tab();
    let list = json!(["1"]);
    tab.ask("index.create", fields(&file, &list, &["id"]));
    ready(&mut tab, &file, &list);
    let is_saved = |list: &Value| list["records"]["bytes"].as_u64() > Some(0);
    indexes_that(&mut tab, &file, &list, "the saved records", is_saved);
    drop(tab);
    let place = server.stop();
    damage(&only(&place));
    // A filter finds the damage, and only the damaged chunk is read. The end comes before it
    // is built again.
    let (hooks, gate) = gated();
    let server = place.start_with(&args[..2], hooks);
    let opened = OpenPassesAtEnd(gate.clone());
    let file = indexed(&server)["files"][0].clone();
    let mut tab = server.tab();
    ready(&mut tab, &file, &list);
    let view = tab.filter_in(&file, list.clone(), "id == 3");
    wait_until("the damaged chunk", || gate.waiting() == 1);
    gate.let_through(1);
    assert_eq!(tab.counted(&view)["matched"], 1000);
    indexes_that(&mut tab, &file, &list, "the damage", |indexes| {
        states(indexes) == pairs(&[("id", "building")])
    });
    wait_until("the repair", || gate.waiting() == 1);
    drop(tab);
    let place = server.stop();
    drop(opened);
    let (hooks, gate) = gated();
    let server = place.start_with(&args[..2], hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let file = indexed(&server)["files"][0].clone();
    let mut tab = server.tab();
    let indexes = listed(&mut tab, &file, &list);
    assert_eq!(states(&indexes), pairs(&[("id", "building")]));
    gate.open();
    ready(&mut tab, &file, &list);
    assert_eq!(gate.read(), 1);
}

#[test]
fn what_is_refused() {
    let place = Place::new();
    place.write("a.jsonl", logs(1));
    let server = place.start_with(&["a.jsonl"], any_size(Hooks::default()));
    let file = indexed(&server)["files"][0].clone();
    let mut tab = server.tab();
    let create = |tab: &mut Tab, container: Value, names: &[&str]| {
        let id = tab.send("index.create", fields(&file, &container, names));
        let error = tab.answer(id);
        let text = |name: &str| error[name].as_str().unwrap_or_default().to_owned();
        (text("code"), text("message"))
    };
    assert_eq!(create(&mut tab, root(), &["level"]).0, "no_session");
    assert_eq!(
        tab.refused("index.rebuild", json!({ "file": file["id"] })),
        "no_session"
    );
    assert_eq!(listed(&mut tab, &file, &root())["refused"], "session");
    tab.ask("session.create", json!({ "name": "a", "files": "current" }));
    assert_eq!(listed(&mut tab, &file, &root()).get("refused"), None);

    // A list in a line comes first.
    let items = json!(["0", "items"]);
    let refused = |code: &str, message: &str| (code.to_owned(), message.to_owned());
    let inside = indexes::LIST_IN_RECORD.as_str();
    assert_eq!(
        create(&mut tab, items.clone(), &["price"]),
        refused("index_refused", inside)
    );
    assert_eq!(listed(&mut tab, &file, &items)["refused"], "inside");
    let no_field = filters::EXPECTED_FIELD_PATH.as_str();
    for text in [
        "[].a", ".[].a", "[0]", ".[0]", ".", "level ==", "", "$line", "a == 1",
    ] {
        assert_eq!(
            create(&mut tab, root(), &["level", text]),
            refused("index_refused", no_field),
            "{text}"
        );
    }
    let names: Vec<String> = (0..17).map(|n| format!("f{n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let full = indexes::too_many(16);
    let full = full.as_str();
    assert_eq!(
        create(&mut tab, root(), &names),
        refused("index_refused", full)
    );
    // Nothing was begun.
    assert_eq!(listed(&mut tab, &file, &root())["fields"], json!([]));
    tab.ask("index.create", fields(&file, &root(), &names[..16]));
    assert_eq!(
        create(&mut tab, root(), &["f16"]),
        refused("index_refused", full)
    );
    // One that is there needs no place.
    tab.ask("index.create", fields(&file, &root(), &["f3", "f3"]));

    // The real limit.
    let place = Place::new();
    place.write("a.jsonl", numbered_lines(200_000));
    let (_server, mut tab, file) = again(place, Hooks::default());
    let id = tab.send("index.create", fields(&file, &root(), &["n"]));
    let error = tab.answer(id);
    assert_eq!(
        (&error["code"], &error["message"]),
        (
            &json!("index_refused"),
            &json!(indexes::FILE_IS_SMALL.as_str())
        )
    );
    assert_eq!(listed(&mut tab, &file, &root())["refused"], "small");
}

#[test]
fn an_index_needs_room() {
    let hooks = any_size(Hooks {
        field_indexes_max: Some(100),
        ..Hooks::default()
    });
    let (server, mut tab, file) = with_logs(&logs(2), hooks);
    let id = tab.send("index.create", fields(&file, &root(), &["level"]));
    let error = tab.answer(id);
    assert_eq!(error["code"], "index_refused");
    let message = error["message"].as_str().expect("a sentence");
    assert!(message.contains("of the 100 B"), "{message}");
    assert_eq!(listed(&mut tab, &file, &root())["fields"], json!([]));
    assert_eq!(
        (on_the_disk(&server), field_room(server.running())),
        (0, Some(0))
    );

    // Enough for the files of the first field only: they go with the refused request.
    let hooks = any_size(Hooks {
        field_indexes_max: Some(200),
        ..Hooks::default()
    });
    drop(tab);
    let (server, mut tab, file) = again(server.stop(), hooks);
    let both = fields(&file, &root(), &["level", "ts"]);
    assert_eq!(tab.refused("index.create", both), "index_refused");
    assert_eq!(field_files(&only(&server.place)), []);
    assert_eq!(field_room(server.running()), Some(0));

    // Enough to begin, and not enough to end.
    let hooks = any_size(Hooks {
        field_indexes_max: Some(8_000),
        ..Hooks::default()
    });
    drop(tab);
    let (server, mut tab, file) = again(server.stop(), hooks);
    tab.ask("index.create", fields(&file, &root(), &["level", "ts"]));
    let failed = indexes_that(&mut tab, &file, &root(), "the end", |indexes| {
        states(indexes).iter().all(|(_, state)| state == "failed")
    });
    let message = failed["fields"][0]["message"].as_str().expect("a sentence");
    assert!(
        message.starts_with("All indexes on fields together"),
        "{message}"
    );
    // It can be tried again.
    tab.ask("index.delete", fields(&file, &root(), &["ts"]));
    wait_until("the state", || {
        state(&server.place)["files"][0]["indexed"][0]["fields"] == json!(["level"])
    });
    let left = field_room(server.running());
    assert_eq!(left, Some(on_the_disk(&server)));
}

#[test]
fn a_field_in_a_list_indexes_the_list() {
    let (_server, mut tab, file) = with_logs(&logs(3), any_size(Hooks::default()));
    let names = ["items[].price", "items[0]", "items"];
    let list = index(&mut tab, &file, &names);
    assert_eq!(states(&list), pairs(&[("items", "ready")]));
    let view = tab.filter(&file, "any(items, price == 9)");
    let count = tab.counted(&view);
    assert_eq!(count["matched"], 3 * LOGS_PER_CHUNK / 10);
    assert!(count["fromIndex"].as_f64() > Some(0.6), "{count}");
}

/// The next list of files, and what the indexes of the first one take.
fn told_bytes(tab: &mut Tab) -> Option<u64> {
    let event = tab.event("files.updated");
    let file = event["files"][0].as_object().expect("a file").clone();
    file.get("indexes").map(|it| it.as_u64().expect("a number"))
}

#[test]
fn a_file_tells_its_indexes() {
    let (hooks, gate) = gated();
    let (server, mut tab, file) = with_logs(&logs(6), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    assert_eq!(file.get("indexes"), None);
    tab.ask("index.create", fields(&file, &root(), &["level"]));
    gate.let_through(2);
    wait_until("two chunks", || gate.read() == 2);
    tab.settle();
    assert_eq!(count_of(&tab, "files.updated"), 0, "told for a piece");
    gate.open();
    assert_eq!(told_bytes(&mut tab), Some(on_the_disk(&server)));
    ready(&mut tab, &file, &root());
    assert_eq!(count_of(&tab, "files.updated"), 0, "told twice");

    tab.ask("index.delete", fields(&file, &root(), &["level"]));
    assert_eq!(told_bytes(&mut tab), None);
    index(&mut tab, &file, &["level"]);
    assert!(told_bytes(&mut tab).is_some());

    tab.ask("index.rebuild", json!({ "file": file["id"] }));
    assert_eq!(told_bytes(&mut tab), None);
    assert_eq!(told_bytes(&mut tab), Some(on_the_disk(&server)));
    ready(&mut tab, &file, &root());
    tab.settle();
    assert_eq!(count_of(&tab, "files.updated"), 0);
}

#[test]
fn stopping_and_deleting() {
    // Some are left over when each thread has one, and the last one, which nobody waits for.
    let chunks = pass_threads() as u64 + 8;
    let (hooks, gate) = gated();
    let (server, mut tab, file) = with_logs(&logs(chunks), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let id = file["id"].as_u64().expect("a number");
    // Nothing is there yet.
    tab.ask("index.stop", of(&file, &root()));
    tab.ask(
        "index.delete",
        fields(&file, &root(), &["level", "no field ("]),
    );
    tab.view(&file);
    tab.ask("index.create", fields(&file, &root(), &["level", "ts"]));
    gate.let_through(4);
    let built = |field: &str| indexed_chunks(server.running(), id, field);
    wait_until("four chunks", || {
        built("level") == Some(4) && built("ts") == Some(4)
    });
    tab.ask("index.stop", of(&file, &root()));
    // The last event says how much is there.
    let share = 4.0 / chunks as f64;
    let is_share = |told: &Value| (told.as_f64().expect("a share") - share).abs() < 0.001;
    let stopped = updated(&mut tab, "the stop", |event| {
        event["fields"][0]["state"] == "stopped" && is_share(&event["fields"][0]["share"])
    });
    let both = [("level", "stopped"), ("ts", "stopped")];
    assert_eq!(states(&stopped), pairs(&both));
    // What is built is used.
    wait_until("the end of the pass", || gate.waiting() == 0);
    let read = gate.read();
    gate.open();
    let view = tab.filter(&file, "level == \"error\"");
    let count = tab.counted(&view);
    assert_eq!(count["matched"], errors_in(chunks * LOGS_PER_CHUNK));
    assert!(is_share(&count["fromIndex"]), "{count}");
    assert_eq!((gate.read() - read) as u64, chunks - 4);

    // One goes on, and reads only what is missing.
    let read = gate.read();
    tab.ask("index.create", fields(&file, &root(), &["ts"]));
    indexes_that(&mut tab, &file, &root(), "one index", |indexes| {
        states(indexes) == pairs(&[("level", "stopped"), ("ts", "ready")])
    });
    assert_eq!((gate.read() - read) as u64, chunks - 5);

    // One that is ready stays as it is.
    let read = gate.read();
    let time = listed(&mut tab, &file, &root())["fields"][1]["builtAt"].clone();
    tab.ask("index.create", fields(&file, &root(), &["ts"]));
    let list = listed(&mut tab, &file, &root());
    assert_eq!(states(&list)[1].1, "ready");
    assert_eq!(list["fields"][1]["builtAt"], time);
    assert_eq!(gate.read(), read);

    // Deleting.
    let session = only(&server.place);
    let folder = folder_of(&session, 0);
    let (before, room) = (field_files(&folder).len(), field_room(server.running()));
    assert_eq!(room, Some(on_the_disk(&server)));
    tab.ask("index.delete", fields(&file, &root(), &["ts"]));
    assert_eq!(
        states(&listed(&mut tab, &file, &root())),
        pairs(&[("level", "stopped")])
    );
    assert!(field_files(&folder).len() < before);
    wait_until("the state", || {
        let indexed = json!([{ "container": [], "fields": ["level"] }]);
        state(&server.place)["files"][0]["indexed"] == indexed
    });
    // While it is built, and with the last one goes all that is there.
    gate.close();
    tab.ask("index.create", fields(&file, &root(), &["user"]));
    wait_until("the build", || gate.waiting() == pass_threads());
    tab.ask("index.delete", fields(&file, &root(), &["user", "level"]));
    let gone = updated(&mut tab, "the end", |event| event["fields"] == json!([]));
    assert_eq!(gone["fields"], json!([]));
    gate.open();
    wait_until("the end of the pass", || gate.waiting() == 0);
    wait_until("the files", || field_files(&folder).is_empty());
    assert_eq!(field_room(server.running()), Some(0));
    wait_until("the state", || {
        state(&server.place)["files"][0].get("indexed").is_none()
    });
}

/// The two are built together from then on: what is there is passed over, and the rest is
/// read once, but for what the threads of the first build still hold when they are stopped.
#[test]
fn a_later_field_joins_the_build() {
    let chunks = 2 * pass_threads() + 24;
    let (hooks, gate) = gated();
    let (server, mut tab, file) = with_logs(&logs(chunks as u64), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let id = file["id"].as_u64().expect("a number");
    tab.ask("index.create", fields(&file, &root(), &["level"]));
    gate.let_through(3);
    wait_until("three chunks", || {
        indexed_chunks(server.running(), id, "level") == Some(3)
    });
    wait_until("the first build at the gate", || {
        gate.waiting() == pass_threads()
    });
    let arrived = gate.arrived();
    tab.ask("index.create", fields(&file, &root(), &["ts"]));
    let list = listed(&mut tab, &file, &root());
    let both = [("level", "building"), ("ts", "building")];
    assert_eq!(states(&list), pairs(&both));
    // The list names both before the new build has taken the place of the first one, which
    // would go on through an open gate. A thread comes again only when its chunk was stopped.
    wait_until("the build of both at the gate", || {
        gate.arrived() == arrived + pass_threads() as u64
    });
    assert_eq!(gate.read(), 3, "the first build went on");
    gate.open();
    ready(&mut tab, &file, &root());
    // The last chunk is never kept, so no build reads it.
    let joined = 3 + (chunks - 1);
    // Of a chunk that such a thread holds, the new field is read alone, and then the first one.
    let most = joined + pass_threads();
    assert!((joined..=most).contains(&gate.read()), "{}", gate.read());
}

#[test]
fn a_build_leaves_room_for_filters() {
    // As many as the threads have in work can go before the window.
    let half = pass_threads() as u64 + 18;
    let (hooks, gate) = gated();
    let (_server, mut tab, file) = with_logs(&logs(2 * half), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    tab.ask("index.create", fields(&file, &root(), &["level"]));
    wait_until("the build", || gate.waiting() == pass_threads());
    let view = tab.filter(&file, "n > 0");
    let id = tab.send("view.window", window(&view, json!({ "fraction": 0 }), 1, 3));
    // The threads end their chunks of the build, and then the window goes first.
    let mut let_through = 0;
    let answer = loop {
        tab.settle();
        let is_done = |message: &Value| message["re"] == id && message["end"] != "pending";
        if let Some(at) = tab.waiting.iter().position(is_done) {
            break tab.waiting.remove(at).expect("it was just there");
        }
        assert!(let_through < half, "the window waits for the build");
        gate.let_through(1);
        let_through += 1;
        wait_until("a chunk", || gate.read() as u64 == let_through);
    };
    assert_eq!(each(&answer, "number"), [1, 2, 3]);
    let list = listed(&mut tab, &file, &root());
    assert_eq!(states(&list), pairs(&[("level", "building")]));
    gate.open();
    assert_eq!(tab.counted(&view)["matched"], 2 * half * LOGS_PER_CHUNK);
    ready(&mut tab, &file, &root());
}

#[test]
fn two_builds_at_a_time() {
    let (hooks, gate) = gated();
    let place = Place::new();
    let names = ["a.jsonl", "b.jsonl", "c.jsonl"];
    for name in names {
        place.write(name, logs(2));
    }
    let args = [&["--session", "a"][..], &names].concat();
    let server = place.start_with(&args, hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let hello = indexed(&server);
    let mut tab = server.tab();
    let files: Vec<Value> = hello["files"].as_array().expect("a list").clone();
    for file in &files {
        tab.ask("index.create", fields(file, &root(), &["level"]));
    }
    // Each has one chunk that is kept, so each build that runs waits at the gate.
    let waiting = pass_threads().min(2);
    wait_until("two builds", || gate.waiting() == waiting);
    for (at, file) in files.iter().enumerate() {
        let list = listed(&mut tab, file, &root());
        assert_eq!(states(&list), pairs(&[("level", "building")]), "{at}");
    }
    assert_eq!(gate.waiting(), waiting);
    gate.let_through(1);
    // Its end gives the turn to the third one.
    wait_until("the next build", || {
        gate.read() == 1 && gate.waiting() == waiting
    });
    gate.open();
    for file in &files {
        ready(&mut tab, file, &root());
    }
    assert_eq!(gate.read(), 3);
}

// ------------------------------------------------------------ what the records take

const NUMBERS: usize = 400_000;

/// A document with a long list, and a short one.
fn with_orders() -> String {
    let orders = "{\"id\":12},".repeat(NUMBERS - 1);
    format!("{{\"orders\":[{orders}{{\"id\":13}}],\"few\":[1]}}")
}

#[test]
fn the_records_tell_their_size_and_time() {
    let place = Place::new();
    place.write("a.jsonl", numbered_lines(200_000));
    place.write("b.json", with_orders());
    place.write("c.jsonl", numbered_lines(10));
    let args = ["--session", "a", "a.jsonl", "b.json", "c.jsonl"];
    let server = place.start(&args);
    let hello = indexed(&server);
    let mut tab = server.tab();
    let files = hello["files"].as_array().expect("a list").clone();
    let of_document = tab.view(&files[1]);
    let first = tab.window(&of_document, json!({ "fraction": 0 }), 1, 1);
    let orders = json!([first["records"][0]["id"]]);
    let is_saved = |list: &Value| list["records"]["bytes"].as_u64() > Some(0);
    for (file, container) in [(&files[0], &root()), (&files[1], &orders)] {
        // The page shows it, and is told when it is saved.
        tab.view_in(file, container.clone());
        let list = indexes_that(&mut tab, file, container, "a saved index", is_saved);
        let records = &list["records"];
        assert_eq!(
            (&records["state"], &records["share"]),
            (&json!("ready"), &json!(1.0))
        );
        assert!(
            records["builtAt"].as_i64() > Some(1_700_000_000_000),
            "{records}"
        );
        assert_eq!(list["refused"], "small");
    }
    let nothing = |list: &Value| {
        let records = &list["records"];
        assert_eq!(
            (&records["bytes"], &records["builtAt"]),
            (&json!(0), &json!(null))
        );
        assert_eq!(records["state"], "ready");
    };
    nothing(&listed(&mut tab, &files[2], &root()));
    drop(tab);
    let server = server.stop().start(&["a.jsonl"]);
    let hello = indexed(&server);
    let mut tab = server.tab();
    nothing(&listed(&mut tab, &hello["files"][0], &root()));
}

/// The index of a list can be saved after its end was told: then only this event says how
/// large it is.
#[test]
fn a_page_hears_when_its_records_are_saved() {
    let server = Server::new();
    server.write("a.jsonl", numbered_lines(200_000));
    let mut tab = server.tab();
    let file = tab.open("a.jsonl");
    tab.indexed(&file);
    tab.view(&file);
    assert_eq!(listed(&mut tab, &file, &root())["records"]["bytes"], 0);
    tab.ask("session.create", json!({ "name": "a", "files": "current" }));
    let event = updated(&mut tab, "the saved index", |event| {
        event["records"]["bytes"].as_u64() > Some(0)
    });
    assert!(event["records"]["builtAt"].is_i64());
}

// ------------------------------------------------------------------- changes

fn append(server: &Server, text: &str) {
    let file = OpenOptions::new().append(true).open(server.path("a.jsonl"));
    let mut file = file.expect("the file");
    file.write_all(text.as_bytes()).expect("it is written");
}

/// Waits until the server knows so many lines. A long text can be seen before all of it is
/// written, and until the rest is seen every count is about the first part.
fn wait_lines(tab: &mut Tab, lines: u64) {
    hello_that(tab, "all lines", |hello| {
        hello["files"][0]["records"] == lines
    });
}

/// Writes over the file, which stays the same one for the system.
fn overwrite(server: &Server, name: &str, text: &str) {
    let file = OpenOptions::new().write(true).open(server.path(name));
    let mut file = file.expect("the file");
    file.write_all(text.as_bytes()).expect("it is written");
}

const IS_ERROR: &str = "level == \"error\"";

/// The matches of a filter, and the part that the indexes answered.
fn errors(tab: &mut Tab, file: &Value) -> (u64, f64) {
    let view = tab.filter(file, IS_ERROR);
    let count = tab.counted(&view);
    tab.ask("view.close", json!({ "view": view["id"] }));
    let from_index = count["fromIndex"].as_f64().unwrap_or(0.0);
    (count["matched"].as_u64().expect("a number"), from_index)
}

#[test]
fn an_index_follows_a_growing_file() {
    let (hooks, gate) = gated();
    let (server, mut tab, file) = with_logs(&logs(4), hooks);
    let opened = OpenPassesAtEnd(gate.clone());
    gate.open();
    let before = index(&mut tab, &file, &["level"])["fields"][0]["bytes"].as_u64();
    let view = tab.filter(&file, IS_ERROR);
    assert_eq!(tab.counted(&view)["matched"], errors_in(4 * LOGS_PER_CHUNK));
    append(&server, &logs_from(4 * LOGS_PER_CHUNK + 1, 3));
    let count = tab.count_that(&view, "the new part", |count| {
        count["done"] == true && count["checked"] == 7 * LOGS_PER_CHUNK
    });
    assert_eq!(count["matched"], errors_in(7 * LOGS_PER_CHUNK));
    let larger = indexes_that(&mut tab, &file, &root(), "a larger index", |indexes| {
        let field = &indexes["fields"][0];
        field["state"] == "ready" && field["bytes"].as_u64() > before
    });
    assert_eq!(larger["fields"][0]["share"], 1.0);
    drop(tab);
    let place = server.stop();
    drop(opened);

    // All that was built counts, because the end has saved the state of the file.
    let (hooks, gate) = gated();
    let (server, mut tab, file) = again(place, hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let id = file["id"].as_u64().expect("a number");
    assert_eq!(
        states(&listed(&mut tab, &file, &root())),
        pairs(&[("level", "ready")])
    );
    assert_eq!(indexed_chunks(server.running(), id, "level"), Some(6));
    gate.let_through(1);
    let (matched, from_index) = errors(&mut tab, &file);
    assert_eq!(matched, errors_in(7 * LOGS_PER_CHUNK));
    assert!((0.85..0.86).contains(&from_index), "{from_index}");
    assert_eq!(gate.read(), 1);

    // It has grown while bigjson did not run.
    gate.open();
    drop(tab);
    let place = server.stop();
    let mut file = OpenOptions::new()
        .append(true)
        .open(place.path("a.jsonl"))
        .expect("the file");
    file.write_all(logs_from(7 * LOGS_PER_CHUNK + 1, 1).as_bytes())
        .expect("it is written");
    let (hooks, gate) = gated();
    let (_server, mut tab, file) = again(place, hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    gate.open();
    ready(&mut tab, &file, &root());
    assert_eq!(gate.read(), 1, "the old part was read again");
    assert_eq!(errors(&mut tab, &file).0, errors_in(8 * LOGS_PER_CHUNK));
}

/// The state of a growing file is saved at most once a minute, and what was indexed since
/// then counts only after that. So it is saved also when the file has stopped growing.
#[test]
fn a_log_that_stops_growing_uses_its_index() {
    let clock = Clock::new();
    let hooks = any_size(Hooks {
        clock: Some(clock.clone()),
        ..Hooks::default()
    });
    let (server, mut tab, file) = with_logs(&logs(4), hooks);
    let id = file["id"].as_u64().expect("a number");
    index(&mut tab, &file, &["level"]);
    let whole = 8 * LOGS_PER_CHUNK;
    let view = tab.filter(&file, IS_ERROR);
    for chunks in [4, 6] {
        append(&server, &logs_from(chunks * LOGS_PER_CHUNK + 1, 2));
        tab.count_that(&view, "the new part", |count| {
            count["done"] == true && count["checked"] == (chunks + 2) * LOGS_PER_CHUNK
        });
    }
    // The new part is read, and not yet answered from the index.
    let (matched, from_index) = errors(&mut tab, &file);
    assert_eq!(matched, errors_in(whole));
    assert!(from_index < 0.5, "{from_index}");

    // Nothing happens any more but that the time goes on.
    clock.advance(SESSION_INDEX_SAVE_INTERVAL);
    wait_until("the new part of the index", || {
        indexed_chunks(server.running(), id, "level") == Some(7)
    });
    // Another filter: what the one above has found is still known.
    let view = tab.filter(&file, "level in [\"error\"]");
    let count = tab.counted(&view);
    assert_eq!(count["matched"], errors_in(whole));
    let from_index = count["fromIndex"].as_f64().expect("a share");
    assert!((0.87..0.88).contains(&from_index), "{from_index}");
}

#[test]
fn a_changed_file_gets_new_indexes() {
    let (server, mut tab, file) = with_logs(&logs(4), any_size(Hooks::default()));
    index(&mut tab, &file, &["level"]);
    let old = field_files(&only(&server.place));
    // The same size, and other levels.
    let changed = logs(4)
        .replace("\"info\"", "\"okay\"")
        .replace("\"error\"", "\"eager\"");
    let changed = changed
        .replace("\"warn\",", "\"error\"")
        .replace("\"error\"\"ts", "\"warn\",\"ts");
    let changed = changed.replace("\"okay\"", "\"warn\"");
    overwrite(&server, "a.jsonl", &changed);
    assert_eq!(tab.event("file.changed")["what"], "changed");
    // They are about the file as it was.
    assert_eq!(errors(&mut tab, &file), (0, 0.0));
    let file = tab.ask("file.reload", json!({ "file": file["id"] }))["file"].take();
    assert_eq!(file.get("indexes"), None);
    ready(&mut tab, &file, &root());
    assert_eq!(errors(&mut tab, &file), (0, 0.75));
    let view = tab.filter(&file, "level == \"eager\"");
    assert_eq!(tab.counted(&view)["matched"], errors_in(4 * LOGS_PER_CHUNK));
    let new = field_files(&only(&server.place));
    assert_eq!(new.len(), old.len());
    assert_eq!(field_room(server.running()), Some(on_the_disk(&server)));
}

/// A file that is the same again gets its indexes back.
#[test]
fn an_index_waits_for_its_file() {
    let (server, mut tab, file) = with_logs(&logs(3), any_size(Hooks::default()));
    index(&mut tab, &file, &["level"]);
    let path = server.path("a.jsonl");
    let time = fs::metadata(&path).and_then(|facts| facts.modified());
    let time = time.expect("the time of the file");
    overwrite(&server, "a.jsonl", "[");
    assert_eq!(tab.event("file.changed")["what"], "changed");
    assert_eq!(errors(&mut tab, &file).1, 0.0);
    overwrite(&server, "a.jsonl", "{");
    let same = OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("the file");
    same.set_modified(time).expect("the time is set");
    drop(same);
    let until = Instant::now() + support::PATIENCE;
    for attempt in 0.. {
        // Another text each time, so that no result is used again.
        let text = format!("level in [\"error\", \"{attempt}\"]");
        let view = tab.filter(&file, &text);
        if tab.counted(&view)["fromIndex"].as_f64() > Some(0.6) {
            break;
        }
        assert!(Instant::now() < until, "the index does not come back");
    }
    assert_eq!(
        states(&listed(&mut tab, &file, &root())),
        pairs(&[("level", "ready")])
    );
}

/// Sets the content of a file and the time of its change to those of before.
fn put_back(server: &Server, name: &str, text: &str, time: SystemTime) {
    overwrite(server, name, text);
    let file = OpenOptions::new().write(true).open(server.path(name));
    let file = file.expect("the file");
    file.set_modified(time).expect("the time is set");
}

/// How many of these records have a level of `levels`, by a filter that was not used before.
fn count_levels(tab: &mut Tab, file: &Value, levels: &str) -> Value {
    let view = tab.filter(file, &format!("level in [{levels}]"));
    tab.counted(&view)["matched"].clone()
}

/// Asks for an index on `level` for both files. That of the second one is ready at the end:
/// one that was built for the first one meanwhile would be, too.
fn index_both(tab: &mut Tab, first: &Value, second: &Value) {
    for file in [first, second] {
        tab.ask("index.create", fields(file, &root(), &["level"]));
    }
    ready(tab, second, &root());
}

/// The session names a field of a file that is too small now. When it has grown enough, it
/// gets its index, and nobody has to ask for it.
#[test]
fn a_file_that_grows_large_enough_gets_its_index() {
    let (server, mut tab, file) = with_logs(&logs(2), any_size(Hooks::default()));
    index(&mut tab, &file, &["level"]);
    drop(tab);
    let hooks = Hooks {
        field_index_min: Some(3 * CHUNK_BYTES),
        no_watcher: true,
        ..any_size(Hooks::default())
    };
    let (server, mut tab, file) = again(server.stop(), hooks);
    assert_eq!(listed(&mut tab, &file, &root())["refused"], "small");
    wait_until("the deleting", || on_the_disk(&server) == 0);
    let view = tab.view(&file);
    append(&server, &logs_from(2 * LOGS_PER_CHUNK + 1, 2));
    // All of it is noticed at once. The state of a file that goes on growing is saved only
    // once a minute, and what is behind the saved size is read until then.
    let hint = json!({ "view": view["id"], "anchor": null, "focus": true });
    tab.ask("view.hint", hint);
    updated(&mut tab, "the index", |event| {
        event["refused"].is_null() && states(event) == pairs(&[("level", "ready")])
    });
    wait_lines(&mut tab, 4 * LOGS_PER_CHUNK);
    let (count, share) = errors(&mut tab, &file);
    assert_eq!(count, errors_in(4 * LOGS_PER_CHUNK));
    // On a slow machine the state is saved before all new lines are known, and theirs is the
    // next one, a minute later.
    assert!([0.5, 0.75].contains(&share), "{share}");
}

/// Two files of the same size in the session `a`.
fn two_files() -> (Server, Tab, [Value; 2]) {
    let place = Place::new();
    for name in ["a.jsonl", "b.jsonl"] {
        place.write(name, logs(4));
    }
    let args = ["--session", "a", "a.jsonl", "b.jsonl"];
    let server = place.start_with(&args, any_size(Hooks::default()));
    let files = indexed(&server)["files"].clone();
    let tab = server.tab();
    (server, tab, [files[0].clone(), files[1].clone()])
}

/// The index would be kept for the file as it was, and answer for it later.
#[test]
fn no_index_is_built_of_a_changed_file() {
    let (server, mut tab, [file, other]) = two_files();
    let path = server.path("a.jsonl");
    let time = fs::metadata(&path).and_then(|facts| facts.modified());
    let time = time.expect("the time of the file");
    let text = logs(4);
    overwrite(&server, "a.jsonl", &text.replace("error", "eager"));
    assert_eq!(tab.event("file.changed")["what"], "changed");
    index_both(&mut tab, &file, &other);
    let list = listed(&mut tab, &file, &root());
    assert_eq!(states(&list), pairs(&[("level", "building")]));
    assert_eq!(list["fields"][0]["share"], 0.0);
    put_back(&server, "a.jsonl", &text, time);
    // The file is looked at when the page gets the focus, too.
    ready(&mut tab, &file, &root());
    let right = json!(errors_in(4 * LOGS_PER_CHUNK));
    assert_eq!(count_levels(&mut tab, &file, "\"error\", \"x\""), right);
    drop(tab);
    let (_server, mut tab, file) = again(server.stop(), any_size(Hooks::default()));
    ready(&mut tab, &file, &root());
    assert_eq!(count_levels(&mut tab, &file, "\"error\", \"y\""), right);
}

/// The same with a session that is made of the open files.
#[test]
fn a_new_session_builds_no_index_of_a_changed_file() {
    let (server, mut tab, [file, other]) = two_files();
    let path = server.path("a.jsonl");
    let time = fs::metadata(&path).and_then(|facts| facts.modified());
    let time = time.expect("the time of the file");
    index_both(&mut tab, &file, &other);
    ready(&mut tab, &file, &root());
    let text = logs(4);
    overwrite(&server, "a.jsonl", &text.replace("error", "eager"));
    assert_eq!(tab.event("file.changed")["what"], "changed");
    tab.ask("session.create", json!({ "name": "b", "files": "current" }));
    ready(&mut tab, &other, &root());
    let list = listed(&mut tab, &file, &root());
    assert_eq!(states(&list), pairs(&[("level", "building")]));
    put_back(&server, "a.jsonl", &text, time);
    ready(&mut tab, &file, &root());
    let right = json!(errors_in(4 * LOGS_PER_CHUNK));
    assert_eq!(count_levels(&mut tab, &file, "\"error\", \"x\""), right);
    drop(tab);
    let args = ["--session", "b"];
    let server = server.stop().start_with(&args, any_size(Hooks::default()));
    let file = indexed(&server)["files"][0].clone();
    let mut tab = server.tab();
    ready(&mut tab, &file, &root());
    assert_eq!(count_levels(&mut tab, &file, "\"error\", \"y\""), right);
}

/// Only the first change is told, so nothing would take back an index of it.
#[test]
fn a_second_change_meets_no_index() {
    let (server, mut tab, [file, other]) = two_files();
    let text = logs(4);
    overwrite(&server, "a.jsonl", &text.replace("error", "eager"));
    assert_eq!(tab.event("file.changed")["what"], "changed");
    index_both(&mut tab, &file, &other);
    overwrite(&server, "a.jsonl", &text.replace("error", "eaten"));
    let all = json!(errors_in(4 * LOGS_PER_CHUNK));
    assert_eq!(count_levels(&mut tab, &file, "\"eaten\", \"x\""), all);
    assert_eq!(count_levels(&mut tab, &file, "\"eager\", \"x\""), json!(0));
}

/// Changes the file while a build waits before its first chunk, and nobody notices it. After
/// `end`, the file is the same again. What was built of the other one must not count.
fn change_during_a_build(end: impl FnOnce(&Server, &mut Tab, &Value, &PassGate)) {
    change_during_a_build_after(&[], end);
}

/// The same when these fields were indexed before.
fn change_during_a_build_after(
    before: &[&str],
    end: impl FnOnce(&Server, &mut Tab, &Value, &PassGate),
) {
    let (hooks, gate) = gated();
    let hooks = Hooks {
        no_watcher: true,
        ..hooks
    };
    let (server, mut tab, file) = with_logs(&logs(4), hooks);
    let opened = OpenPassesAtEnd(gate.clone());
    let path = server.path("a.jsonl");
    let time = fs::metadata(&path).and_then(|facts| facts.modified());
    let time = time.expect("the time of the file");
    if !before.is_empty() {
        gate.let_through(3);
        index(&mut tab, &file, before);
    }
    tab.ask("index.create", fields(&file, &root(), &["level"]));
    wait_until("the build", || gate.waiting() > 0);
    let text = logs(4);
    overwrite(&server, "a.jsonl", &text.replace("error", "eager"));
    end(&server, &mut tab, &file, &gate);
    drop(tab);
    let place = server.stop();
    drop(opened);
    assert_eq!(field_files(&only(&place)), [], "of the other file");
    let file = OpenOptions::new().write(true).open(&path);
    let mut file = file.expect("the file");
    file.write_all(text.as_bytes()).expect("it is written");
    file.set_modified(time).expect("the time is set");
    let (_server, mut tab, file) = again(place, any_size(Hooks::default()));
    ready(&mut tab, &file, &root());
    let right = json!(errors_in(4 * LOGS_PER_CHUNK));
    assert_eq!(count_levels(&mut tab, &file, "\"error\", \"x\""), right);
}

fn two_chunks(server: &Server, file: &Value, gate: &PassGate) {
    let id = file["id"].as_u64().expect("a number");
    gate.let_through(2);
    wait_until("two chunks", || {
        indexed_chunks(server.running(), id, "level") == Some(2)
    });
}

#[test]
fn a_build_that_ends_after_a_change_is_not_ready() {
    change_during_a_build(|server, tab, file, gate| {
        tab.view(file);
        gate.open();
        let event = tab.next_that("an end", |message| {
            let is_ready = |fields: &Value| fields[0]["state"] == "ready";
            message["ev"] == "file.changed"
                || (message["ev"] == "index.updated" && is_ready(&message["fields"]))
        });
        assert_eq!(event["ev"], "file.changed", "{event}");
        let list = listed(tab, file, &root());
        assert_eq!(states(&list), pairs(&[("level", "building")]));
        assert_eq!(on_the_disk(server), 0);
        assert_eq!(field_room(server.running()), Some(0));
    });
}

#[test]
fn a_build_that_is_stopped_after_a_change_leaves_nothing() {
    change_during_a_build(|server, tab, file, gate| {
        two_chunks(server, file, gate);
        tab.ask("index.stop", of(file, &root()));
        wait_until("the deleting", || on_the_disk(server) == 0);
        let list = listed(tab, file, &root());
        assert_eq!(states(&list), pairs(&[("level", "stopped")]));
    });
}

#[test]
fn a_build_that_the_end_stops_after_a_change_leaves_nothing() {
    change_during_a_build(|server, _, file, gate| two_chunks(server, file, gate));
}

/// Fewer chunks than before are no proof: those of another field were deleted.
#[test]
fn a_deleted_field_proves_nothing_for_another_one() {
    change_during_a_build_after(&["ts"], |server, tab, file, gate| {
        tab.ask("index.delete", fields(file, &root(), &["ts"]));
        two_chunks(server, file, gate);
    });
}

/// The same when a further field comes after that, with a build of its own.
#[test]
fn a_new_field_proves_nothing_for_another_one() {
    change_during_a_build_after(&["ts"], |server, tab, file, gate| {
        two_chunks(server, file, gate);
        tab.ask("index.delete", fields(file, &root(), &["ts"]));
        let arrived = gate.arrived();
        tab.ask("index.create", fields(file, &root(), &["n"]));
        wait_until("the new build", || gate.arrived() > arrived);
    });
}

/// A chunk that takes the place of a damaged one is as new as any other.
#[test]
fn a_repaired_chunk_proves_nothing() {
    let (server, mut tab, file) = with_logs(&logs(4), any_size(Hooks::default()));
    index(&mut tab, &file, &["level"]);
    drop(tab);
    let place = server.stop();
    damage(&only(&place));
    let (hooks, gate) = gated();
    let hooks = Hooks {
        no_watcher: true,
        ..hooks
    };
    let (server, mut tab, file) = again(place, hooks);
    let opened = OpenPassesAtEnd(gate.clone());
    ready(&mut tab, &file, &root());
    let path = server.path("a.jsonl");
    let time = fs::metadata(&path).and_then(|facts| facts.modified());
    let time = time.expect("the time of the file");
    // The damaged chunk, and the last one, which is in no index.
    let view = tab.filter(&file, IS_ERROR);
    gate.let_through(2);
    tab.counted(&view);
    wait_until("the repair", || gate.waiting() == 1);
    let text = logs(4);
    overwrite(&server, "a.jsonl", &text.replace("error", "eager"));
    gate.open();
    assert_eq!(tab.event("file.changed")["what"], "changed");
    drop(tab);
    let place = server.stop();
    drop(opened);
    assert_eq!(field_files(&only(&place)), [], "of the other file");
    let file = OpenOptions::new().write(true).open(&path);
    let mut file = file.expect("the file");
    file.write_all(text.as_bytes()).expect("it is written");
    file.set_modified(time).expect("the time is set");
    let (_server, mut tab, file) = again(place, any_size(Hooks::default()));
    ready(&mut tab, &file, &root());
    assert_eq!(errors(&mut tab, &file).0, errors_in(4 * LOGS_PER_CHUNK));
}

/// A filter that meets a damaged chunk finds what is in the file, also before that chunk is
/// built again.
#[test]
fn a_damaged_chunk_changes_no_result() {
    const CHUNKS: u64 = 4;
    let found = |tab: &mut Tab, view: &Value| {
        let count = tab.counted(view);
        let counts = ["matched", "checked", "total", "broken", "skipped"];
        let counts = counts.map(|name| count[name].clone());
        let mut records = Vec::new();
        let mut from = json!({ "fraction": 0 });
        loop {
            let id = tab.send("view.window", window(view, from, 1, 200));
            let (part, _) = tab.whole_window(id);
            // Each window begins with the last record of the one before.
            let new = part.into_iter().skip(usize::from(!records.is_empty()));
            let before = records.len();
            records.extend(new);
            if records.len() == before {
                break;
            }
            from = json!({ "id": records[records.len() - 1]["id"] });
        }
        (counts, records)
    };
    let (server, mut tab, file) = with_logs(&logs(CHUNKS), any_size(Hooks::default()));
    index(&mut tab, &file, &["level"]);
    let view = tab.filter(&file, IS_ERROR);
    let right = found(&mut tab, &view);
    assert_eq!(right.0[0], errors_in(CHUNKS * LOGS_PER_CHUNK));
    assert_eq!(right.1.len() as u64, errors_in(CHUNKS * LOGS_PER_CHUNK));
    drop(tab);
    let place = server.stop();
    damage(&only(&place));
    let (hooks, gate) = gated();
    let (server, mut tab, file) = again(place, hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    ready(&mut tab, &file, &root());
    // The damaged chunk, and the last one. The repair stays at the gate.
    let view = tab.filter(&file, IS_ERROR);
    gate.let_through(2);
    assert_eq!(found(&mut tab, &view), right);
    wait_until("the repair", || gate.waiting() == 1);
    assert_eq!(gate.read(), 2);
    let id = file["id"].as_u64().expect("a number");
    assert_eq!(
        indexed_chunks(server.running(), id, "level"),
        Some(CHUNKS - 2)
    );
}

/// A log that grows while a filter meets damage: its index is building then, and the loss is
/// seen when that ends.
#[test]
fn damage_that_is_met_during_growth_is_repaired() {
    let (hooks, gate) = gated();
    // The time stands still, so the state of the grown file is not saved, and what is built
    // of the new part does not count.
    let hooks = Hooks {
        clock: Some(Clock::new()),
        ..hooks
    };
    let (server, mut tab, file) = with_logs(&(logs(3) + "{\"n\":0}\n"), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let id = file["id"].as_u64().expect("a number");
    let chunks = || indexed_chunks(server.running(), id, "level");
    gate.let_through(3);
    index(&mut tab, &file, &["level"]);
    assert_eq!(chunks(), Some(3));
    damage(&only(&server.place));
    append(&server, &logs_from(3 * LOGS_PER_CHUNK + 1, 1));
    indexes_that(&mut tab, &file, &root(), "the growth", |indexes| {
        states(indexes) == pairs(&[("level", "building")])
    });
    let view = tab.filter(&file, IS_ERROR);
    // The new part waits at the gate, and takes a thread. The filter needs another one.
    if pass_threads() == 1 {
        gate.let_through(1);
    }
    wait_until("the damage", || chunks() == Some(2));
    gate.open();
    // A long text can be seen before all of it is written.
    let count = tab.count_that(&view, "the count of all lines", |count| {
        count["done"] == true && count["checked"] == 4 * LOGS_PER_CHUNK + 1
    });
    assert_eq!(count["matched"], errors_in(4 * LOGS_PER_CHUNK));
    wait_until("the repair", || chunks() == Some(3));
    ready(&mut tab, &file, &root());
}

/// Somebody deletes a file of an index while bigjson runs, and then the log grows.
#[test]
fn an_index_whose_file_is_deleted_is_built_again() {
    for is_records in [false, true] {
        let (server, mut tab, file) = with_logs(&logs(4), any_size(Hooks::default()));
        let id = file["id"].as_u64().expect("a number");
        let chunks = || indexed_chunks(server.running(), id, "level");
        index(&mut tab, &file, &["level"]);
        assert_eq!(chunks(), Some(3));
        let files = field_files(&only(&server.place));
        let is_this = |path: &Path| {
            let name = path.file_name().expect("a name").to_string_lossy();
            name.ends_with(".data") && name.starts_with("records") == is_records
        };
        let deleted = files.iter().find(|(path, _)| is_this(path));
        std::fs::remove_file(&deleted.expect("it is there").0).expect("it is deleted");
        append(&server, &logs_from(4 * LOGS_PER_CHUNK + 1, 2));
        // What is built of the new part counts when the state of the grown file is saved.
        wait_until("a new file", || {
            let files = field_files(&only(&server.place));
            files.iter().any(|(path, _)| is_this(path)) && chunks() >= Some(3)
        });
        wait_lines(&mut tab, 6 * LOGS_PER_CHUNK);
        ready(&mut tab, &file, &root());
        assert_eq!(errors(&mut tab, &file).0, errors_in(6 * LOGS_PER_CHUNK));
    }
}

/// A log that grows while it is indexed is still the same file: nothing is built twice.
#[test]
fn a_build_that_ends_after_growth_counts() {
    let (hooks, gate) = gated();
    let hooks = Hooks {
        no_watcher: true,
        ..hooks
    };
    let (server, mut tab, file) = with_logs(&logs(4), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    tab.ask("index.create", fields(&file, &root(), &["level"]));
    wait_until("the build", || gate.waiting() > 0);
    append(&server, "{\"n\":0}\n");
    gate.open();
    ready(&mut tab, &file, &root());
    assert_eq!(gate.read(), 3);
}

/// The cached copy is replaced after it was opened, so the session gets the new content and
/// the page still shows the old one. An index of what is open is none of the copy.
fn replace_a_copy(new: &str) {
    let server = Place::new().start_with(&[], any_size(Hooks::default()));
    let sent = server.upload("a.jsonl", logs(4).as_bytes());
    let sent: Value = serde_json::from_str(&sent.text()).expect("an answer");
    let path = Path::new(sent["path"].as_str().expect("a path")).to_owned();
    let mut tab = server.tab();
    let file = tab.open(sent["path"].as_str().expect("a path"));
    tab.indexed(&file);
    let beside = server.place.path("new.jsonl");
    fs::write(&beside, new).expect("it is written");
    fs::rename(&beside, &path).expect("it takes its place");
    assert_eq!(tab.event("file.changed")["what"], "changed");
    tab.ask("session.create", json!({ "name": "a", "files": "current" }));
    tab.ask("index.create", fields(&file, &root(), &["level"]));
    let ended = indexes_that(&mut tab, &file, &root(), "the end", |list| {
        states(list) != pairs(&[("level", "building")])
    });
    assert_eq!(states(&ended), pairs(&[("level", "failed")]));
    let message = ended["fields"][0]["message"].as_str().expect("a sentence");
    assert!(
        message.starts_with("The copy in the session is another one"),
        "{message}"
    );
    drop(tab);
    let args = ["--session", "a"];
    let server = server.stop().start_with(&args, any_size(Hooks::default()));
    let file = indexed(&server)["files"][0].clone();
    let mut tab = server.tab();
    let right = new.matches("\"level\":\"error\"").count() as u64;
    ready(&mut tab, &file, &root());
    assert_eq!(errors(&mut tab, &file).0, right);
}

#[test]
fn a_replaced_copy_gets_no_index_of_the_old_one() {
    replace_a_copy(&logs(4).replace("error", "eager"));
}

#[test]
fn a_longer_copy_gets_no_index_of_the_old_one() {
    let new = [
        logs(4).replace("error", "eager"),
        logs_from(4 * LOGS_PER_CHUNK + 1, 1),
    ];
    replace_a_copy(&new.concat());
}

/// How many containers have files with values of fields.
fn field_folders(session: &Path) -> usize {
    let files = field_files(session).into_iter();
    let folders: HashSet<_> = files
        .map(|(path, _)| path.parent().map(Path::to_owned))
        .collect();
    folders.len()
}

/// As long as the end of a list is not known, nobody knows that it is too small.
#[test]
fn a_list_that_is_too_small_gives_its_turn_back() {
    small_lists(false);
}

#[test]
fn a_list_that_is_known_to_be_too_small_is_refused() {
    small_lists(true);
}

/// Three small lists and a big one are to be indexed, at once or when it is known how long the
/// small ones are.
fn small_lists(are_known: bool) {
    let list = |name: &str, bytes: usize| {
        let records = vec!["{\"id\":12,\"pad\":\"--------------------------------\"}"; bytes / 52];
        format!("\"{name}\":[{}]", records.join(","))
    };
    let small = ["s1", "s2", "s3"].map(|name| list(name, 2_500_000));
    // The index of the document needs a while for the rest.
    let rest = list("rest", 60_000_000);
    let text = format!("{{{},{},{rest}}}", small.join(","), list("big", 9_000_000));
    let place = Place::new();
    place.write("a.json", &text);
    let hooks = Hooks {
        field_index_min: Some(6_000_000),
        ..any_size(Hooks::default())
    };
    let server = place.start_with(&["--session", "a", "a.json"], hooks);
    let (mut tab, hello) = server.greeted_tab();
    let file = hello["files"][0].clone();
    let at = |name: &str| {
        let at = text.find(&format!("\"{name}\"")).expect("it is there");
        json!([at.to_string()])
    };
    let lists = ["s1", "s2", "s3", "big"].map(at);
    // It can have come to the end before there was a tab.
    let is_indexed = !file["records"].is_null();
    if are_known {
        if !is_indexed {
            tab.indexed(&file);
        }
        // The end of a list is known when its own index is done, as long as somebody shows it.
        for container in &lists[..3] {
            tab.view_in(&file, container.clone());
            indexes_that(&mut tab, &file, container, "its size", |list| {
                list["refused"] == "small"
            });
        }
    }
    for (at, container) in lists.iter().enumerate() {
        // It is there when the index of the document has come to it.
        loop {
            let id = tab.send("index.create", fields(&file, container, &["id"]));
            let answer = tab.answer(id);
            if answer["ev"] != "error" {
                assert!(!are_known || at == 3, "{answer}");
                break;
            }
            // Its own index can be quicker than this request.
            if answer["message"] == indexes::FILE_IS_SMALL.as_str() && at < 3 {
                assert_eq!(answer["code"], "index_refused");
                break;
            }
            assert_eq!(answer["code"], "container_gone", "{answer}");
        }
    }
    if !are_known && !is_indexed {
        tab.indexed(&file);
    }
    ready(&mut tab, &file, &lists[3]);
    for container in &lists[..3] {
        let list = indexes_that(&mut tab, &file, container, "its size", |list| {
            list["refused"] == "small"
        });
        assert_eq!(list["fields"], json!([]));
    }
    // Nobody is shown them, so they take no room.
    wait_until("the deleting", || {
        field_room(server.running()) == Some(on_the_disk(&server))
            && field_folders(&only(&server.place)) == 1
    });
}

/// The third record of `orders` has a list of its own.
fn with_a_list(first: &str) -> String {
    let order = |n: u32| match n {
        3 => "{\"id\":3,\"parts\":[{\"p\":1},{\"p\":2}]}".to_owned(),
        n => format!("{{\"id\":{n}}}"),
    };
    let orders: Vec<String> = (1..=100).map(order).collect();
    format!(
        "{{\"first\":\"{first}\",\"orders\":[{}]}}",
        orders.join(",")
    )
}

/// The path of `orders`.
fn orders_in(text: &str) -> Value {
    json!([text.find("\"orders\"").expect("it is there").to_string()])
}

#[test]
fn a_list_in_a_changed_document_is_indexed_again() {
    let place = Place::new();
    let text = with_a_list("a");
    place.write("a.json", &text);
    let args = ["--session", "a", "a.json"];
    let server = place.start_with(&args, any_size(Hooks::default()));
    let file = indexed(&server)["files"][0].clone();
    let mut tab = server.tab();
    let orders = orders_in(&text);
    let parts = json!([orders[0], 2, "parts"]);
    for (container, field) in [(&orders, "id"), (&parts, "p")] {
        tab.ask("index.create", fields(&file, container, &[field]));
        ready(&mut tab, &file, container);
    }
    let text = with_a_list("much longer than before");
    server.write("a.json", &text);
    assert_eq!(tab.event("file.changed")["what"], "changed");
    let file = tab.ask("file.reload", json!({ "file": file["id"] }))["file"].take();
    let moved = orders_in(&text);
    assert_ne!(moved, orders);
    // A list is found when the index of the document has come to it.
    tab.indexed(&file);
    let list = ready(&mut tab, &file, &moved);
    assert_eq!(states(&list), pairs(&[("id", "ready")]));
    let view = tab.filter_in(&file, moved.clone(), "id > 90");
    let count = tab.counted(&view);
    assert_eq!(
        (&count["matched"], &count["fromIndex"]),
        (&json!(10), &json!(1.0))
    );
    // A place in the old file names no list in this one.
    let parts = json!([moved[0], 2, "parts"]);
    assert_eq!(listed(&mut tab, &file, &parts)["fields"], json!([]));
    wait_until("the state", || {
        let indexed = json!([{ "container": moved, "fields": ["id"] }]);
        state(&server.place)["files"][0]["indexed"] == indexed
    });
    // It is found again after a new start, too.
    drop(tab);
    let gate = Gate::new();
    let hooks = any_size(Hooks {
        index_gate: Some(gate.clone()),
        ..Hooks::default()
    });
    let server = server.stop().start_with(&args[..2], hooks);
    let _open = OpenAtEnd(gate.clone());
    // Until the document is indexed, nobody knows the list. That is no failure.
    wait_until("the index of the document", || gate.waiting() == 1);
    let mut tab = server.tab();
    tab.settle();
    gate.open();
    let file = indexed(&server)["files"][0].clone();
    ready(&mut tab, &file, &moved);
    assert_eq!(field_room(server.running()), Some(on_the_disk(&server)));
}

/// The index of a list is ready, and nothing follows the file for it. It must not answer for
/// the file as it was.
#[test]
fn a_list_in_a_changed_file_is_read() {
    let place = Place::new();
    let text = with_a_list("a");
    place.write("a.json", &text);
    let args = ["--session", "a", "a.json"];
    let server = place.start_with(&args, any_size(Hooks::default()));
    let file = indexed(&server)["files"][0].clone();
    let mut tab = server.tab();
    let orders = orders_in(&text);
    tab.ask("index.create", fields(&file, &orders, &["id"]));
    ready(&mut tab, &file, &orders);
    let count = |tab: &mut Tab, text: &str| {
        let view = tab.filter_in(&file, orders.clone(), text);
        let count = tab.counted(&view);
        (count["matched"].clone(), count.get("fromIndex").is_some())
    };
    assert_eq!(count(&mut tab, "id > 90"), (json!(10), true));
    overwrite(
        &server,
        "a.json",
        &text.replace("{\"id\":95}", "{\"id\":15}"),
    );
    assert_eq!(tab.event("file.changed")["what"], "changed");
    assert_eq!(count(&mut tab, "id > 89 and id != 90"), (json!(9), false));
}

#[test]
fn another_kind_gets_none() {
    let place = Place::new();
    place.write("a.json", "[{\"a\":1},{\"a\":2}]\n");
    let args = ["--session", "a", "a.json"];
    let server = place.start_with(&args, any_size(Hooks::default()));
    let file = indexed(&server)["files"][0].clone();
    let mut tab = server.tab();
    let ones = |tab: &mut Tab, file: &Value| {
        let view = tab.filter(file, "a == 1");
        let count = tab.counted(&view);
        tab.ask("view.close", json!({ "view": view["id"] }));
        (count["matched"].clone(), count["checked"].clone())
    };
    index(&mut tab, &file, &["a"]);
    assert_eq!(ones(&mut tab, &file), (json!(1), json!(2)));
    let reload = json!({ "file": file["id"], "as": "jsonl" });
    let file = tab.ask("file.reload", reload)["file"].take();
    assert_eq!(
        (&file["kind"], file.get("indexes")),
        (&json!("jsonl"), None)
    );
    assert_eq!(listed(&mut tab, &file, &root())["fields"], json!([]));
    assert!(field_files(&only(&server.place)).is_empty());
    wait_until("the state", || {
        let state = state(&server.place);
        state["files"][0]["kind"] == "jsonl" && state["files"][0].get("indexed").is_none()
    });
    // Both have the path of the file itself. One index must not answer for the other.
    index_while_it_grows(&mut tab, &file);
    assert_eq!(ones(&mut tab, &file), (json!(0), json!(1)));

    // The command line can say the kind, too. The fields stay in the session.
    drop(tab);
    let args = ["--session", "a", "--as", "json", "a.json"];
    let server = server.stop().start_with(&args, any_size(Hooks::default()));
    let file = indexed(&server)["files"][0].clone();
    let mut tab = server.tab();
    assert_eq!(file["kind"], "json");
    ready(&mut tab, &file, &root());
    assert_eq!(ones(&mut tab, &file), (json!(1), json!(2)));
}

/// The only line can still change, so nothing of it is kept.
fn index_while_it_grows(tab: &mut Tab, file: &Value) {
    let list = index(tab, file, &["a"]);
    assert_eq!(list["fields"][0]["share"], 1.0);
}

// ------------------------------------------------------------------ rebuilding

/// Changes the middle of the file so that nobody notices: other values, and other places
/// where lines begin. The size, the time and both ends are the same.
fn change_unnoticed(place: &Place) {
    let path = place.path("a.jsonl");
    let time = fs::metadata(&path).and_then(|facts| facts.modified());
    let time = time.expect("the time of the file");
    let mut text = fs::read_to_string(&path).expect("the file");
    let lines = text.len() / 4;
    // From the filling of one line to that of another one.
    let from = text[lines..].find("---").expect("a filling") + lines;
    text.replace_range(from..from + 3, "");
    let to = text[3 * lines..].find("---").expect("a filling") + 3 * lines;
    text.insert_str(to, "---");
    let (start, middle) = text.split_at(lines);
    let (middle, end) = middle.split_at(2 * lines);
    let text = [
        start,
        &middle.replace("\"warn\",\"", "\"error\",\"").replacen(
            "\"info\",\"",
            "\"inf\",\"",
            middle.matches("\"warn\",\"").count(),
        ),
        end,
    ]
    .concat();
    let file = OpenOptions::new().write(true).open(&path);
    let mut file = file.expect("the file");
    file.write_all(text.as_bytes()).expect("it is written");
    file.set_modified(time).expect("the time is set");
}

/// What a page sees of the file: its records, a window in its middle, and two counts.
fn seen(tab: &mut Tab, file: &Value) -> Value {
    let id = file["id"].clone();
    let hello = support::session::hello_that(tab, "the records", |hello| {
        hello["files"][0]["records"].is_u64()
    });
    assert_eq!(hello["files"][0]["id"], id);
    let view = tab.view(file);
    let middle = tab.window(&view, json!({ "fraction": 0.6 }), 1, 5);
    let counts = [IS_ERROR, "level == \"inf\""].map(|text| {
        let view = tab.filter(file, text);
        let count = tab.counted(&view);
        let last = tab.window(&view, json!({ "fraction": 1 }), -1, 3);
        json!([count["matched"], count["ticks"], last["records"]])
    });
    json!([hello["files"][0]["records"], middle["records"], counts])
}

#[test]
fn rebuilding_reads_the_file_again() {
    let (server, mut tab, file) = with_logs(&logs(6), any_size(Hooks::default()));
    index(&mut tab, &file, &["level"]);
    let mut server = Some(server);
    for is_new_start in [false, true] {
        let running = server.take().expect("a server");
        change_unnoticed(&running.place);
        let (running, mut tab) = if is_new_start {
            let (server, tab, _) = again(running.stop(), any_size(Hooks::default()));
            (server, tab)
        } else {
            let tab = running.tab();
            (running, tab)
        };
        let file = tab.ask("hello", json!({}))["files"][0].take();
        assert!(file["indexes"].is_u64(), "the change was noticed");
        // It can be wrong, and it can fail. Nobody can tell.
        let view = tab.view(&file);
        tab.filter(&file, "level != \"error\"");
        let request = tab.send("index.rebuild", json!({ "file": file["id"] }));
        assert_eq!(tab.answer(request)["re"], request);
        let after = tab.event("files.updated")["files"][0].take();
        assert_eq!((&after["id"], after.get("indexes")), (&file["id"], None));
        let window = window(&view, json!({ "fraction": 0 }), 1, 1);
        assert_eq!(tab.refused("view.window", window), "not_open");

        let path = running.path("a.jsonl");
        let other = Place::new().start(&[path.to_str().expect("a path")]);
        let right = seen(&mut other.tab(), &indexed(&other)["files"][0]);
        assert_eq!(seen(&mut tab, &file), right, "new start: {is_new_start}");
        ready(&mut tab, &file, &root());
        // Another text, so that no result is used again.
        let (view, plain) = (
            tab.filter(&file, "level = \"error\""),
            errors(&mut other.tab(), &indexed(&other)["files"][0]).0,
        );
        let count = tab.counted(&view);
        assert_eq!(count["matched"], plain);
        assert!(count["fromIndex"].as_f64() > Some(0.8), "{count}");
        server = Some(running);
    }
}

#[test]
fn rebuilding_during_a_build() {
    // Behind the two that are read, one for each thread, and the last one, which is never kept.
    let chunks = pass_threads() as u64 + 4;
    let (hooks, gate) = gated();
    let (server, mut tab, file) = with_logs(&logs(chunks), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    tab.ask("index.create", fields(&file, &root(), &["level", "ts"]));
    gate.let_through(2);
    wait_until("two chunks", || gate.read() == 2);
    wait_until("the build", || gate.waiting() == pass_threads());
    let arrived = gate.arrived();
    tab.ask("index.rebuild", json!({ "file": file["id"] }));
    // The answer comes before the old build has ended: the page can use the new file from
    // then on. All threads were in the old one, so the first new chunk means that it is over.
    wait_until("the end of the old build", || gate.arrived() > arrived);
    let read = gate.read();
    gate.open();
    let list = ready(&mut tab, &file, &root());
    assert_eq!(states(&list), pairs(&[("level", "ready"), ("ts", "ready")]));
    let again = (gate.read() - read) as u64;
    assert_eq!(again, chunks - 1, "not all of it was read again");
    let names = |folder: &Path| -> Vec<String> {
        let files = field_files(folder).into_iter();
        let names = files.map(|(path, _)| path.file_name().expect("a name").to_owned());
        names
            .map(|name| name.to_string_lossy().into_owned())
            .collect()
    };
    let session = only(&server.place);
    // Three data files, each with its list.
    wait_until("the lists", || names(&session).len() == 6);
    assert_eq!(field_room(server.running()), Some(on_the_disk(&server)));
    assert_eq!(
        list["fields"][0]["bytes"].as_u64().map(|bytes| bytes > 0),
        Some(true)
    );
    assert_eq!(
        errors(&mut tab, &file).0,
        errors_in(chunks * LOGS_PER_CHUNK)
    );
}

/// A new file can be made in the folder, so it seems that the old ones can be deleted. Only
/// the attempt shows that they cannot: they belong to somebody else.
#[cfg(unix)]
#[test]
fn an_index_that_cannot_be_deleted_is_no_index() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};

    let place = Place::new();
    place.write("a.jsonl", numbered_lines(200_000));
    let server = place.start(&["--session", "a", "a.jsonl"]);
    indexed(&server);
    let place = server.stop();
    if fs::metadata(place.data()).expect("the folder").uid() != 0 {
        // Nobody else can give a file to another user.
        eprintln!("This test needs root");
        return;
    }
    let args = ["--port", "0", "--session", "a"];
    let (program, mut tab, hello) = support::indexes::as_nobody(place, &args);
    let file = hello["files"][0].clone();
    assert_eq!(file["records"], 200_000);
    let view = tab.view(&file);
    let folder = folder_of(&only(&program.place), 0);
    let owner = fs::metadata(&folder).expect("the folder").uid();
    let own = |path: &Path, user| chown(path, Some(user), Some(user)).expect("another owner");
    let set = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode));
    for entry in fs::read_dir(&folder).expect("the folder").flatten() {
        own(&entry.path(), 0);
    }
    own(&folder, 0);
    // Everybody may make files, and delete only their own.
    set(0o1777).expect("other bits");
    let rebuild = json!({ "file": file["id"] });
    assert_eq!(
        tab.refused("index.rebuild", rebuild.clone()),
        "write_failed"
    );
    // The file is read as before.
    let last = tab.window(&view, json!({ "number": 200_000 }), 1, 1);
    assert_eq!(last["records"][0]["text"], "{\"n\":200000}");
    own(&folder, owner);
    set(0o700).expect("other bits");
    tab.ask("index.rebuild", rebuild);
    let saved = |list: &Value| list["records"]["bytes"].as_u64() > Some(0);
    indexes_that(&mut tab, &file, &root(), "the new index", saved);
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_cleared() {
    use std::os::unix::fs::PermissionsExt;

    let place = Place::new();
    place.write("a.jsonl", numbered_lines(200_000));
    let place = place.start(&["--session", "a", "a.jsonl"]).stop();
    let args = ["--port", "0", "--session", "a"];
    // Root may do everything, so another user runs it.
    let (program, mut tab, hello) = support::indexes::as_nobody(place, &args);
    let file = hello["files"][0].clone();
    if file["records"].is_null() {
        tab.indexed(&file);
    }
    let view = tab.view(&file);
    let saved = |list: &Value| list["records"]["bytes"].as_u64() > Some(0);
    let before = indexes_that(&mut tab, &file, &root(), "the saved index", saved);
    let folder = folder_of(&only(&program.place), 0);
    let set = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode));
    set(0o500).expect("other bits");
    let rebuild = json!({ "file": file["id"] });
    let code = tab.refused("index.rebuild", rebuild.clone());
    set(0o700).expect("other bits");
    assert_eq!(code, "write_failed");
    // Nothing has changed.
    let last = tab.window(&view, json!({ "number": 200_000 }), 1, 1);
    assert_eq!(last["records"][0]["text"], "{\"n\":200000}");
    let after = listed(&mut tab, &file, &root());
    assert_eq!(after["records"], before["records"]);
    tab.ask("index.rebuild", rebuild);
    let id = json!({ "view": view["id"] });
    assert_eq!(tab.refused("view.close", id), "not_open");
}

/// Whether indexes can be deleted is tried out with a file of its own. A link of that name
/// leads to what somebody else has chosen.
#[cfg(unix)]
#[test]
fn rebuilding_follows_no_link() {
    let (server, mut tab, file) = with_logs(&logs(3), any_size(Hooks::default()));
    index(&mut tab, &file, &["level"]);
    let victim = server.path("victim.txt");
    fs::write(&victim, "mine").expect("it is written");
    let folder = folder_of(&only(&server.place), 0);
    let (values, _) = field_files(&folder).remove(0);
    let links = [
        folder.join("identity.0000000000000000.tmp"),
        values.with_file_name("records.probe.tmp"),
    ];
    for link in &links {
        std::os::unix::fs::symlink(&victim, link).expect("a link");
    }
    tab.ask("index.rebuild", json!({ "file": file["id"] }));
    ready(&mut tab, &file, &root());
    assert_eq!(fs::read_to_string(&victim).expect("it is there"), "mine");
    assert!(links.iter().all(|link| fs::symlink_metadata(link).is_err()));
}
