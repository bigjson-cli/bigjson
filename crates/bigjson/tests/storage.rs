//! What bigjson keeps on the disk: counting it, and clearing it (design spec, section 14a,
//! "Storage").

mod support;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bigjson::browse::shown_path;
use bigjson::server::testing::{Hooks, field_room};
use bigjson_text::copies;
use serde_json::{Value, json};
use support::indexes::{
    any_size, fields, gated, index, listed, logs, on_the_disk, pass_threads, ready, with_logs,
};
use support::program::Program;
use support::server::{OpenPassesAtEnd, Place, numbered_lines, wait_until};
use support::session::{forge, hello_that, id_of, indexed, only, open, state_in, state_of};
use support::tab::Tab;

fn storage(tab: &mut Tab) -> Value {
    tab.ask("storage.get", json!({}))
}

fn clear(tab: &mut Tab, what: &str) -> u64 {
    let answer = tab.ask("storage.clear", json!({ "what": what }));
    answer["freed"].as_u64().expect("a number")
}

/// Writes a file of so many bytes, and the folders around it.
fn put(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().expect("a folder")).expect("the folders");
    fs::write(path, "1".repeat(bytes)).expect("a file");
}

/// A dropped copy in the cache, with its name file.
fn put_copy(place: &Place, number: usize, bytes: usize) -> PathBuf {
    let path = place.folders().copies.join(format!("{number:032x}.jsonl"));
    put(&path, bytes);
    fs::write(path.with_extension("jsonl.name"), "dropped").expect("its name");
    path
}

const DROPPED: u64 = "dropped".len() as u64;

/// Another bigjson with the same folders, which reads its standard input.
fn reading(place: &Arc<Place>) -> (Program, impl Write + use<>) {
    let args = ["--port", "0", "--from-pipe"];
    let (program, mut input) = Program::piped(Arc::clone(place), &args);
    input.write_all(b"1\n2\n").expect("somebody reads");
    let mut tab = program.greeted_tab().0;
    hello_that(&mut tab, "the input", |hello| hello["files"][0].is_object());
    (program, input)
}

fn sum(folder: &Path, end: &str) -> u64 {
    let entries = fs::read_dir(folder).expect("a folder").flatten();
    let sizes = entries.map(|entry| {
        let is_wanted = entry.path().to_string_lossy().ends_with(end);
        entry
            .metadata()
            .map_or(0, |facts| u64::from(is_wanted) * facts.len())
    });
    sizes.sum()
}

#[test]
fn sizes_are_those_on_the_disk() {
    let place = Place::new();
    place.write("a.jsonl", numbered_lines(200_000));
    let server = place.start(&["--session", "a", "a.jsonl"]);
    indexed(&server);
    let place = Arc::new(server.stop());
    let folders = place.folders();
    put(&folders.index.join("one"), 100);
    put(&folders.index.join("two"), 23);
    put_copy(&place, 1, 40);
    put_copy(&place, 2, 2);
    let _other = reading(&place);
    // An index on a field, and a copy, in the session.
    let session = only(&place);
    let key = state_in(&session)["files"][0]["key"].clone();
    let indexes = session.join("indexes").join(key.as_str().expect("a key"));
    put(&indexes.join("00000000000000aa/records.0"), 500);
    let program = Program::start(Arc::clone(&place), &["--port", "0"]);
    let mut tab = program.greeted_tab().0;
    let found = storage(&mut tab);
    let records = sum(&indexes, ".index");
    assert!(records > 0);
    let sessions = shown_path(&fs::canonicalize(&folders.sessions).expect("a folder"));
    let name = session.file_name().and_then(|name| name.to_str());
    assert_eq!(
        found,
        json!({
            "re": found["re"],
            "folder": sessions,
            "cache": 123,
            // Not the standard input of the other one.
            "copies": 42 + 2 * DROPPED,
            "sessions": [{
                "id": name, "name": "a", "state": "free",
                "usedAt": found["sessions"][0]["usedAt"],
                "recordIndexes": records, "fieldIndexes": 500, "copies": 0,
            }],
            "fieldIndexes": 500,
            "fieldIndexesMax": 50_000_000_000_u64,
            "unused": 0,
        })
    );
    assert_eq!(clear(&mut tab, "cache"), 123);
    let after = storage(&mut tab);
    assert_eq!(
        (&after["cache"], &after["copies"]),
        (&json!(0), &found["copies"])
    );
    assert_eq!(after["sessions"], found["sessions"]);
}

#[test]
fn clearing_spares_what_is_open() {
    let place = Arc::new(Place::new());
    let is_open = put_copy(&place, 1, 40);
    let is_shut = put_copy(&place, 2, 300);
    let (other, _input) = reading(&place);
    // One that a page is just sending has no name yet.
    let half = place.folders().copies.join(format!("{:032x}.json", 3));
    put(&half, 5);
    let args = ["--port", "0", "--from-pipe"];
    let (program, mut input) = Program::piped(Arc::clone(&place), &args);
    input.write_all(b"3\n4\n5\n").expect("somebody reads");
    let mut tab = program.greeted_tab().0;
    hello_that(&mut tab, "the input", |hello| {
        hello["files"][0]["size"] == 6
    });
    tab.open(&shown_path(&is_open));
    let own = 6 + copies::STDIN_NAME.as_str().len() as u64;
    let before = storage(&mut tab)["copies"].as_u64();
    assert_eq!(before, Some(340 + 2 * DROPPED + 5 + own));
    assert_eq!(clear(&mut tab, "copies"), 300 + DROPPED);
    assert!(!is_shut.exists() && !is_shut.with_extension("jsonl.name").exists());
    assert!(is_open.exists() && half.exists());
    let left = storage(&mut tab)["copies"].as_u64();
    assert_eq!(left, Some(40 + DROPPED + 5 + own));
    assert_eq!(clear(&mut tab, "copies"), 0);
    // Both readers go on.
    input.write_all(b"6\n").expect("somebody reads");
    hello_that(&mut tab, "the next part", |hello| {
        hello["files"][0]["size"] == 8
    });
    let copies = fs::read_dir(place.folders().copies).expect("a folder");
    let names = copies.flatten().map(|entry| entry.path());
    let locks = names.filter(|path| path.extension().is_some_and(|it| it == "lock"));
    assert_eq!(locks.count(), 3, "a copy that is open is gone");
    // Closed, it is needed no more.
    let hello = tab.ask("hello", json!({}));
    tab.ask("file.close", json!({ "file": hello["files"][1]["id"] }));
    assert_eq!(clear(&mut tab, "copies"), 40 + DROPPED);
    drop(other);
}

const KEYS: [&str; 2] = ["0000000000000001", "00000000000000ff"];

/// A session that was used so many days ago, with one file and the indexes of two: 150
/// bytes, and 70 of the file that it does not have any more.
fn put_session(sessions: &Path, name: &str, days: u64) -> PathBuf {
    let mut state = state_of(name, &["./a.json"]);
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let used_at = now.expect("a time") - Duration::from_secs(days * 24 * 60 * 60);
    state["usedAt"] = json!(u64::try_from(used_at.as_millis()).expect("a time"));
    let id = format!("{name}-12345678");
    forge(sessions, &id, &state);
    let indexes = sessions.join(id).join("indexes");
    put(&indexes.join(KEYS[0]).join("00000000000000aa.index"), 100);
    put(
        &indexes.join(KEYS[0]).join("00000000000000aa/records.0"),
        50,
    );
    put(&indexes.join(KEYS[1]).join("00000000000000aa.index"), 70);
    indexes
}

#[test]
fn unused_is_old_or_orphaned() {
    let place = Place::new();
    place.write("p/a.json", "[1]");
    let sessions = place.path("p/sessions");
    let folder = sessions.to_str().expect("a path").to_owned();
    let [new, old, there, own] = [("new", 29), ("old", 31), ("there", 40), ("own", 50)]
        .map(|(name, days)| put_session(&sessions, name, days));
    let broken = put_session(&sessions, "broken", 60);
    fs::write(broken.with_file_name("session.jsonl"), "no JSON").expect("it is written");
    let args = |name| ["--session-dir", &folder, "--session", name];
    // It is another place, so it does not find the file, and leaves its indexes alone.
    let _other = Place::new().start(&args("there"));
    let server = place.start(&args("own"));
    let mut tab = server.tab();
    let old_state = state_in(old.parent().expect("a folder"));

    // The first file of the open one was built again, because somebody else wrote it.
    let found = storage(&mut tab);
    assert_eq!(found["unused"], 70 + 150 + 70 + 70);
    assert_eq!(clear(&mut tab, "unused"), 70 + 150 + 70 + 70);
    let there_is = |indexes: &Path| KEYS.map(|key| indexes.join(key).exists());
    assert_eq!(there_is(&new), [true, false]);
    assert_eq!(there_is(&old), [false, false]);
    assert_eq!(there_is(&there), [true, true]);
    assert_eq!(there_is(&own), [true, false]);
    assert_eq!(there_is(&broken), [true, true]);
    assert_eq!(storage(&mut tab)["unused"], 0);
    // That was no use of it, and it can be opened all the same.
    assert_eq!(state_in(old.parent().expect("a folder")), old_state);
    let id = id_of(&mut tab, "old");
    tab.ask("session.open", json!({ "session": id }));
    let hello = tab.ask("hello", json!({}));
    assert_eq!(open(&hello), ["a.json"]);
    assert_eq!(clear(&mut tab, "unused"), 0);
    // It has indexes again, and they are in use from now on.
    tab.ask("session.open", json!({ "session": null }));
    assert_eq!(there_is(&old), [true, false]);
    assert_eq!(clear(&mut tab, "unused"), 0);
    assert_eq!(there_is(&old), [true, false]);
}

// ------------------------------------------------------------- indexes on fields

#[test]
fn a_file_that_is_closed_takes_its_indexes_along() {
    let (hooks, gate) = gated();
    // One for each thread, and the last one, which is never kept.
    let (server, mut tab, file) = with_logs(&logs(pass_threads() as u64 + 2), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    gate.open();
    index(&mut tab, &file, &["level"]);
    let folder = support::indexes::folder_of(&only(&server.place), 0);
    let room = || field_room(server.running());
    assert_eq!(room(), Some(on_the_disk(&server)));
    // One is still being built, and a filter reads the other one.
    gate.close();
    tab.ask("index.create", fields(&file, &json!([]), &["ts"]));
    wait_until("the build", || gate.waiting() == pass_threads());
    tab.filter(&file, "level == \"error\"");
    tab.ask("file.close", json!({ "file": file["id"] }));
    wait_until("the end of the folder", || !folder.exists());
    wait_until("the room", || room() == Some(0));
    gate.open();
    // Nobody brings it back.
    wait_until("the end of the passes", || gate.waiting() == 0);
    let file = tab.open("a.jsonl");
    assert_eq!(file.get("indexes"), None);
    assert!(!folder.exists());
    assert_eq!(listed(&mut tab, &file, &json!([]))["fields"], json!([]));
}

#[test]
fn room_comes_back() {
    let (server, mut tab, file) = with_logs(&logs(3), any_size(Hooks::default()));
    index(&mut tab, &file, &["level"]);
    let place = server.stop();
    drop(tab);
    let args = ["--session", "b", "a.jsonl"];
    let server = place.start_with(&args, any_size(Hooks::default()));
    let file = indexed(&server)["files"][0].clone();
    let mut tab = server.tab();
    // Nobody has asked for an index yet.
    assert_eq!(field_room(server.running()), None);
    index(&mut tab, &file, &["level", "ts"]);
    // That of the other session counts, too.
    let same = |tab: &mut Tab, what: &str| {
        let room = field_room(server.running());
        assert_eq!(room, Some(on_the_disk(&server)), "{what}");
        assert_eq!(storage(tab)["fieldIndexes"].as_u64(), room, "{what}");
        room.expect("a number")
    };
    let all = same(&mut tab, "both sessions");
    let a = id_of(&mut tab, "a");
    // A duplicate has no indexes.
    let copy = tab.ask("session.duplicate", json!({ "session": a, "name": "c" }));
    assert_eq!(same(&mut tab, "a duplicate"), all);

    // The first one was used long ago.
    let session = server
        .place
        .folders()
        .sessions
        .join(a.as_str().expect("an id"));
    let text = fs::read_to_string(session.join("session.jsonl")).expect("the state");
    let used_at = state_in(&session)["usedAt"].to_string();
    let old = text.replacen(&used_at, "1", 1);
    fs::write(session.join("session.jsonl"), old).expect("it is written");
    let freed = clear(&mut tab, "unused");
    assert!(freed > 0);
    let left = same(&mut tab, "unused indexes");
    assert!(left < all);

    // The duplicate builds its own when it is opened. Then it is deleted.
    let own = tab.ask("hello", json!({}))["session"]["id"].clone();
    tab.ask("session.open", json!({ "session": copy["id"] }));
    let file = tab.ask("hello", json!({}))["files"][0].take();
    ready(&mut tab, &file, &json!([]));
    assert!(same(&mut tab, "the duplicate") > left);
    tab.ask("session.open", json!({ "session": own }));
    tab.ask("session.delete", json!({ "session": copy["id"] }));
    assert_eq!(same(&mut tab, "a deleted session"), left);
    let file = tab.ask("hello", json!({}))["files"][0].take();
    ready(&mut tab, &file, &json!([]));
    tab.ask("index.delete", fields(&file, &json!([]), &["ts"]));
    assert!(same(&mut tab, "a deleted index") < left);
}
