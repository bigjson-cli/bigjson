//! Named sessions: what lies on the disk, and what the pages are told.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::PATIENCE;
use super::server::{Place, Server, wait_until};
use super::tab::Tab;

/// The folders of all sessions that lie in a folder.
pub fn all_in(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let folders = entries.map(|entry| entry.path());
    let mut found: Vec<_> = folders
        .filter(|path| path.join("session.jsonl").is_file())
        .collect();
    found.sort();
    found
}

/// The folder of the only session of the user.
pub fn only(place: &Place) -> PathBuf {
    let all = all_in(&place.folders().sessions);
    assert_eq!(all.len(), 1, "{all:?}");
    all[0].clone()
}

/// The state in the folder of a session.
pub fn state_in(folder: &Path) -> Value {
    let text = fs::read_to_string(folder.join("session.jsonl")).expect("a state");
    let line = text.lines().next().expect("a line");
    serde_json::from_str(line).expect("JSON")
}

pub fn state(place: &Place) -> Value {
    state_in(&only(place))
}

/// The files that a state names: the last part of a path, or `copy`.
pub fn names_in(state: &Value) -> Vec<String> {
    let files = state["files"].as_array().expect("a list");
    let name = |file: &Value| match file["path"].as_str() {
        Some(path) => path.rsplit(['/', '\\']).next().expect("a part").to_owned(),
        None => "copy".to_owned(),
    };
    files.iter().map(name).collect()
}

/// Writes a session as somebody else would: without the seal of this user.
pub fn forge(sessions: &Path, id: &str, state: &Value) {
    let folder = sessions.join(id);
    fs::create_dir_all(&folder).expect("a folder");
    let text = format!("{state}\n{{\"seal\":\"{}\"}}\n", "0".repeat(64));
    fs::write(folder.join("session.jsonl"), text).expect("a state");
}

/// A state with these files, by their paths as they stand in it.
pub fn state_of(name: &str, paths: &[&str]) -> Value {
    let files = paths.iter().zip(1..).map(|(path, number)| {
        json!({ "key": format!("{number:016x}"), "path": path, "origin": { "from": "named" } })
    });
    json!({
        "format": 1, "name": name, "usedAt": 1, "files": files.collect::<Vec<_>>(),
        "view": { "active": null, "places": [] }, "history": [],
    })
}

/// The paths and reasons of the missing files.
pub fn missing(session: &Value) -> Vec<(String, String)> {
    let missing = session["missing"].as_array().expect("a list");
    let text = |value: &Value| value.as_str().expect("text").to_owned();
    missing
        .iter()
        .map(|row| {
            assert_ne!(row["message"], "", "{row}");
            (text(&row["name"]), text(&row["why"]))
        })
        .collect()
}

/// The names of the open files.
pub fn open(hello: &Value) -> Vec<String> {
    let files = hello["files"].as_array().expect("a list");
    let names = files.iter().map(|file| file["name"].as_str());
    names.map(|name| name.expect("text").to_owned()).collect()
}

/// Waits until all open files are indexed, and gives the answer to a new `hello`.
pub fn indexed(server: &Server) -> Value {
    let mut tab = server.tab();
    loop {
        let hello = tab.ask("hello", json!({}));
        let files = hello["files"].as_array().expect("a list");
        if files.iter().all(|file| !file["records"].is_null()) {
            return hello;
        }
        tab.next_that("the end of an index", |message| {
            message["ev"] == "index.progress" && message["done"] == true
        });
    }
}

/// Asks until the answer to `hello` `fits`: for what no event tells.
pub fn hello_that(tab: &mut Tab, what: &str, fits: impl Fn(&Value) -> bool) -> Value {
    let until = Instant::now() + PATIENCE;
    loop {
        let hello = tab.ask("hello", json!({}));
        if fits(&hello) {
            return hello;
        }
        assert!(Instant::now() < until, "{what}: not in time. {hello}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn place_in(file: &str, container: &Value, fraction: f64) -> Value {
    json!({ "file": file, "container": container, "fraction": fraction })
}

/// `session.save`, as the page sends it.
pub fn save(tab: &mut Tab, active: &str, places: &[Value]) {
    let view = json!({ "active": active, "places": places });
    tab.ask("session.save", json!({ "view": view }));
}

/// Waits until a file or a folder is gone.
pub fn wait_gone(path: &Path) {
    wait_until("the end of a file", || !path.exists());
}

/// The rows of `session.list`.
pub fn listed(tab: &mut Tab) -> Vec<Value> {
    let answer = tab.ask("session.list", json!({}));
    answer["sessions"].as_array().expect("a list").clone()
}

/// The names in the list, with their states.
pub fn states(tab: &mut Tab) -> Vec<(String, String)> {
    let text = |value: &Value| value.as_str().expect("text").to_owned();
    let rows = listed(tab).into_iter();
    rows.map(|row| (text(&row["name"]), text(&row["state"])))
        .collect()
}

/// The id of a session, by its name in the list.
pub fn id_of(tab: &mut Tab, name: &str) -> Value {
    let rows = listed(tab);
    let row = rows.iter().find(|row| row["name"] == name);
    row.unwrap_or_else(|| panic!("no session {name}: {rows:?}"))["id"].clone()
}
