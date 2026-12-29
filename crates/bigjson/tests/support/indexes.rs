//! Indexes on fields: files that can have them, and what the pages are told.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bigjson::server::testing::{Hooks, PassGate};
use bigjson_core::limits::{CHUNK_BYTES, PASS_SPARE_CORES};
use bigjson_core::profile::Profile;
use serde_json::{Value, json};

use super::PATIENCE;
use super::server::{Place, Server};
use super::session::{all_in, state_in};
use super::tab::Tab;

/// The bytes of a line of [`logs`], and how many of them a chunk has.
const LINE_BYTES: usize = 8 * 1024;
pub const LOGS_PER_CHUNK: u64 = CHUNK_BYTES / LINE_BYTES as u64;

/// The threads that test chunks. So many chunks are taken before a gate.
pub fn pass_threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    cores.saturating_sub(PASS_SPARE_CORES).max(1)
}

/// Every container can have indexes. The profile reads nothing.
pub fn any_size(hooks: Hooks) -> Hooks {
    Hooks {
        field_index_min: Some(1),
        profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
        ..hooks
    }
}

/// The same with a gate before each chunk that is read.
pub fn gated() -> (Hooks, PassGate) {
    let gate = PassGate::new();
    let hooks = any_size(Hooks {
        pass_gate: Some(gate.clone()),
        ..Hooks::default()
    });
    (hooks, gate)
}

/// The record with this number, counted from 1.
pub fn log(n: u64) -> String {
    let level = match n {
        n if n.is_multiple_of(7) => "\"error\"",
        n if n.is_multiple_of(5) => "\"warn\"",
        _ => "\"info\"",
    };
    let (hour, minute, second) = (n / 3600 % 24, n / 60 % 60, n % 60);
    format!(
        "{{\"n\":{n},\"level\":{level},\"ts\":\"2026-12-15T{hour:02}:{minute:02}:{second:02}Z\",\
         \"user\":{{\"id\":\"u{}\"}},\"items\":[{{\"price\":{}}},{{\"price\":{}}}]",
        n % 50,
        n % 10,
        n % 3
    )
}

/// Lines from `first` on, for so many whole chunks. Each has the same length, and each
/// chunk [`LOGS_PER_CHUNK`] of them.
pub fn logs_from(first: u64, chunks: u64) -> String {
    let mut text = String::new();
    for n in first..first + chunks * LOGS_PER_CHUNK {
        let start = text.len();
        write!(text, "{},\"pad\":\"", log(n)).expect("a text takes all");
        let used = text.len() - start + "\"}\n".len();
        text.extend(std::iter::repeat_n('-', LINE_BYTES - used));
        text.push_str("\"}\n");
    }
    text
}

pub fn logs(chunks: u64) -> String {
    logs_from(1, chunks)
}

/// How many of the first `count` lines of [`logs`] have the level `error`.
pub fn errors_in(count: u64) -> u64 {
    count / 7
}

/// What `index.*` asks for.
pub fn of(file: &Value, container: &Value) -> Value {
    json!({ "file": file["id"], "container": container })
}

/// The same with fields.
pub fn fields(file: &Value, container: &Value, fields: &[&str]) -> Value {
    json!({ "file": file["id"], "container": container, "fields": fields })
}

pub fn listed(tab: &mut Tab, file: &Value, container: &Value) -> Value {
    tab.ask("index.list", of(file, container))
}

/// The paths of the indexes, with their states.
pub fn states(indexes: &Value) -> Vec<(String, String)> {
    let fields = indexes["fields"].as_array().expect("a list");
    let text = |value: &Value| value.as_str().expect("text").to_owned();
    let fields = fields
        .iter()
        .map(|field| (text(&field["path"]), text(&field["state"])));
    fields.collect()
}

/// Asks until the indexes of a container `fit`.
pub fn indexes_that(
    tab: &mut Tab,
    file: &Value,
    container: &Value,
    what: &str,
    fits: impl Fn(&Value) -> bool,
) -> Value {
    let until = Instant::now() + PATIENCE;
    loop {
        let indexes = listed(tab, file, container);
        if fits(&indexes) {
            return indexes;
        }
        assert!(Instant::now() < until, "{what}: not in time. {indexes}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Waits until all fields that are wanted are indexed.
pub fn ready(tab: &mut Tab, file: &Value, container: &Value) -> Value {
    indexes_that(tab, file, container, "ready indexes", |indexes| {
        let states = states(indexes);
        !states.is_empty() && states.iter().all(|(_, state)| state == "ready")
    })
}

/// Indexes fields of the whole file, and waits for the end.
pub fn index(tab: &mut Tab, file: &Value, names: &[&str]) -> Value {
    tab.ask("index.create", fields(file, &json!([]), names));
    ready(tab, file, &json!([]))
}

/// The folder of a session with the indexes of the file at this place of its state.
pub fn folder_of(session: &Path, at: usize) -> PathBuf {
    let key = state_in(session)["files"][at]["key"].clone();
    session.join("indexes").join(key.as_str().expect("a key"))
}

/// The files with the values of fields below a folder, with their sizes, in the order of
/// their names.
pub fn field_files(folder: &Path) -> Vec<(PathBuf, u64)> {
    let mut found = Vec::new();
    let mut waiting = vec![folder.to_owned()];
    while let Some(folder) = waiting.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            // One can go while it is looked at.
            // On Windows the folder can be late with the size.
            let Ok(facts) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if facts.is_dir() {
                waiting.push(path);
            } else if path
                .extension()
                .is_some_and(|end| end == "data" || end == "list")
            {
                found.push((path, facts.len()));
            }
        }
    }
    found.sort();
    found
}

/// What the indexes on fields take in all sessions.
pub fn on_the_disk(server: &Server) -> u64 {
    let sessions = all_in(&server.place.folders().sessions);
    let files = sessions.iter().flat_map(|session| field_files(session));
    files.map(|(_, bytes)| bytes).sum()
}

/// A server with the session `a`, which has a file `a.jsonl` with this content, and a tab
/// that shows it. The records are indexed.
pub fn with_logs(content: &str, hooks: Hooks) -> (Server, Tab, Value) {
    let place = Place::new();
    place.write("a.jsonl", content);
    again(place, hooks)
}

/// The same once more, after the end of the server.
pub fn again(place: Place, hooks: Hooks) -> (Server, Tab, Value) {
    let server = place.start_with(&["--session", "a", "a.jsonl"], hooks);
    let (mut tab, hello) = server.greeted_tab();
    let file = hello["files"][0].clone();
    if file["records"].is_null() {
        tab.indexed(&file);
    }
    (server, tab, file)
}

/// Starts the program as a user who may not do everything: root may, and tests can run as
/// root.
#[cfg(unix)]
pub fn as_nobody(place: Place, args: &[&str]) -> (super::program::Program, Tab, Value) {
    use std::os::unix::fs::{MetadataExt, chown};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    use super::program::Program;

    const NOBODY: u32 = 65_534;
    let mut command = Program::command();
    let top = place.data().parent().expect("a folder").to_owned();
    if std::fs::metadata(&top).expect("the folder").uid() == 0 {
        // The other user need not be able to enter the folder of the program.
        let program = top.join("bigjson");
        std::fs::copy(command.get_program(), &program).expect("the program");
        command = Command::new(program);
        let mut waiting = vec![top];
        while let Some(path) = waiting.pop() {
            chown(&path, Some(NOBODY), Some(NOBODY)).expect("another owner");
            if path.is_dir() {
                let entries = std::fs::read_dir(&path).expect("a folder").flatten();
                waiting.extend(entries.map(|entry| entry.path()));
            }
        }
        command.uid(NOBODY).gid(NOBODY);
    }
    let program = Program::spawn(place, args, &mut command, Stdio::null());
    let (tab, hello) = program.greeted_tab();
    (program, tab, hello)
}
