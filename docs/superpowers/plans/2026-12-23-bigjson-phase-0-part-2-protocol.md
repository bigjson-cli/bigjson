# bigjson phase 0, part 2: Protocol types — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every message between the server and the web UI exists once, as a Rust type, and the TypeScript types are generated from it.

**Architecture:** The types live in `crates/bigjson/src/protocol/`, one file for each subject. One table in `requests.rs` ties the name of each request to its fields and its answer; the enum of requests, the Rust trait `RequestBody` and the TypeScript type `Answers` all come from that table. A test renders all types as one TypeScript file, `web/src/protocol/index.ts`, and fails when the file in the repository differs.

**Tech Stack:** Rust 1.96.0, serde 1.0.230, serde_json 1.0.157, ts-rs 12.0.1 (with its feature `no-serde-warnings`), TypeScript 7.1.2 for the check in Task 6.

## Global Constraints

- Product and command: `bigjson`. Crates: `bigjson-core` (a library with no network and no async code) and `bigjson` (the program). `design/mockup/` holds the approved preview and is never changed.
- The design spec is the authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`. Where this plan and the spec disagree, stop and report it. Do not pick one silently.
- Rust: edition 2024, toolchain 1.96.0 as pinned in `rust-toolchain.toml`. `unsafe` code is forbidden by the workspace lints.
- Dependencies: only the crates declared in `[workspace.dependencies]` of the root `Cargo.toml`, at the versions written there. A task that needs another crate says so in its report before it adds one.
- `web/` needs Node 22.12 or later; CI uses Node 24. npm is the package manager. `Cargo.lock` and `web/package-lock.json` are committed.
- Every number that the spec fixes (a size, a count, a time) is a constant in `crates/bigjson-core/src/limits.rs`. No other Rust file repeats such a number.
- Before every commit that touches Rust, these pass: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Before every commit that touches `web/`, these pass, run in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.
- The files under `web/src/protocol/` are generated from the Rust protocol types and are never edited by hand.
- Text files have LF line ends (`.gitattributes`). A test file whose exact bytes matter is written by its test, or lies in a folder named `fixtures`.
- No personal data in code, tests or documents: no person's name, no e-mail address outside `example.com`-style domains, no home folder path.
- Commits: one for each step that says "Commit". The message is in the imperative with a prefix (`feat:`, `test:`, `chore:`, `docs:`) and carries no attribution trailer of any tool.
- English only, in code, comments, messages and documents.

---

## Before you start

- Part 1 of the plan is done: the workspace builds, and `crates/bigjson/src/protocol.rs` holds only a doc comment.
- Run every command in the root of the repository, unless a step says otherwise.
- The field names, request names and error codes come from sections 12 and 17 of the design spec.
- Doc comments on a type or a field are copied into the TypeScript file. Those on an enum variant are not, so what the UI must know about a variant is in the comment of its enum.

### Task 1: Envelopes, and the messages about files

**Files:**
- Modify: `crates/bigjson/Cargo.toml` (the whole file is replaced; only the `ts-rs` entry changes)
- Modify: `crates/bigjson/src/protocol.rs` (the whole file is replaced)
- Create: `crates/bigjson/src/protocol/common.rs`, `crates/bigjson/src/protocol/files.rs`, `crates/bigjson/src/protocol/requests.rs`
- Test: `crates/bigjson/tests/protocol/main.rs`, `crates/bigjson/tests/protocol/files.rs`

**Interfaces:**
- Consumes: the workspace of part 1.
- Produces, all in `bigjson::protocol`:
  - `RequestMessage { id: u64, request: ClientRequest }`, `AnswerMessage<T> { re: u64, answer: T }`
  - `enum ClientRequest`, with `ClientRequest::OPS: &[&str]`
  - `trait RequestBody { const OP: &'static str; type Answer; }`, implemented by the struct of each request
  - `struct Answers`, only for TypeScript
  - `FileId(pub u64)`, `ViewId(pub u64)`, `RecordId(pub String)`, `PathStep::{Position(u64), Key(String)}`, `ContainerPath(pub Vec<PathStep>)`, `ValuePath(pub Vec<PathStep>)`, `Empty`
  - the requests and answers of `hello`, `prefs.*`, `fs.*`, `file.*` and `cancel`, among them `OpenFile`, `FileKind`, `Limits`, `Prefs`

- [ ] **Step 1: Write the failing tests**

The helpers in `main.rs` start from JSON text, never from a Rust value.

**File: `crates/bigjson/tests/protocol/main.rs`**

```rust
//! Every message of the protocol, read from JSON text and written back. The
//! texts are written by hand from section 12 of the design spec.

use std::collections::BTreeSet;

use bigjson::protocol::{AnswerMessage, ClientRequest, RequestBody, RequestMessage};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

mod files;

/// Reads the text as a `T`, and checks that the `T` is written as the same JSON.
fn round_trip<T: Serialize + DeserializeOwned>(text: &str) -> T {
    let before: Value = serde_json::from_str(text).expect("the test text is JSON");
    let message: T =
        serde_json::from_str(text).unwrap_or_else(|error| panic!("cannot read {text}: {error}"));
    let after = serde_json::to_value(&message).expect("a message can be written");
    assert_eq!(after, before);
    message
}

/// A round trip of a request message.
fn request(text: &str) -> ClientRequest {
    round_trip::<RequestMessage>(text).request
}

/// A round trip of an answer message to a request of type `R`.
fn answer<R: RequestBody>(text: &str) -> R::Answer {
    round_trip::<AnswerMessage<R::Answer>>(text).answer
}

/// Why a text is not a request message.
fn refusal(text: &str) -> String {
    serde_json::from_str::<RequestMessage>(text)
        .expect_err("this is not a request")
        .to_string()
}

fn examples() -> Vec<&'static str> {
    [files::REQUESTS].concat()
}

#[test]
fn every_request_survives_a_round_trip() {
    for text in examples() {
        request(text);
    }
}

#[test]
fn every_request_has_an_example() {
    let tested: BTreeSet<String> = examples()
        .into_iter()
        .map(|text| {
            let message: Value = serde_json::from_str(text).expect("the test text is JSON");
            message["op"].as_str().expect("`op` is text").to_owned()
        })
        .collect();
    let known: BTreeSet<String> = ClientRequest::OPS.iter().map(ToString::to_string).collect();
    assert_eq!(tested, known);
}

/// The server answers such a message with the error `bad_request`.
#[test]
fn an_unknown_request_is_refused_by_name() {
    let error = refusal(r#"{"id": 1, "op": "view.explode", "view": 3}"#);
    assert!(error.contains("view.explode"), "{error}");
}

#[test]
fn a_missing_field_is_refused_by_name() {
    let error = refusal(r#"{"id": 1, "op": "fs.list", "path": "/data"}"#);
    assert!(error.contains("`all`"), "{error}");
}
```

**File: `crates/bigjson/tests/protocol/files.rs`**

```rust
//! `hello`, `prefs.*`, `fs.*`, `file.*` and `cancel`.

use bigjson::protocol::{
    Cancel, FileClose, FileOpen, FileReload, FsComplete, FsList, FsLocate, FsRecent, Hello,
    PrefsGet, PrefsSet,
};
use serde_json::{Value, json};

use crate::{answer, request};

pub const REQUESTS: &[&str] = &[
    r#"{"id": 1, "op": "hello"}"#,
    r#"{"id": 2, "op": "prefs.get"}"#,
    r#"{"id": 3, "op": "prefs.set", "key": "theme", "value": "dark"}"#,
    r#"{"id": 4, "op": "prefs.set", "key": "wrap", "value": true}"#,
    r#"{"id": 5, "op": "prefs.set", "key": "colours", "value": false}"#,
    r#"{"id": 6, "op": "prefs.set", "key": "depth", "value": 2}"#,
    r#"{"id": 7, "op": "prefs.set", "key": "depth", "value": null}"#,
    r#"{"id": 8, "op": "prefs.set", "key": "stripFolded", "value": true}"#,
    r#"{"id": 9, "op": "prefs.set", "key": "history",
        "value": [{"text": "level == \"error\"", "starred": true}]}"#,
    r#"{"id": 10, "op": "fs.list", "path": "/data", "all": false}"#,
    r#"{"id": 11, "op": "fs.complete", "prefix": "/data/ex"}"#,
    r#"{"id": 12, "op": "fs.recent"}"#,
    r#"{"id": 13, "op": "fs.locate", "name": "a.jsonl", "size": 52, "mtime": 1766448000123}"#,
    r#"{"id": 14, "op": "fs.locate", "name": "a.jsonl", "size": 52, "mtime": 1766448000123,
        "head": "9f86d0", "tail": "60303a"}"#,
    r#"{"id": 15, "op": "file.open", "path": "/data/a.jsonl"}"#,
    r#"{"id": 16, "op": "file.open", "path": "/data/a.jsonl", "as": "json"}"#,
    r#"{"id": 17, "op": "file.close", "file": 1}"#,
    r#"{"id": 18, "op": "file.reload", "file": 1}"#,
    r#"{"id": 19, "op": "file.reload", "file": 1, "as": "jsonl"}"#,
    r#"{"id": 20, "op": "cancel", "target": 7}"#,
];

#[test]
fn hello() {
    answer::<Hello>(
        r#"{"re": 1, "version": "0.1.0", "run": "b7c1", "readOnly": false, "roots": [],
            "limits": {"windowRecords": 1, "openWhole": 2, "copy": 3, "rawEdit": 4,
                       "duplicate": 5, "keepIds": 6, "hash": 7, "message": 8},
            "files": []}"#,
    );
    let hello = answer::<Hello>(
        r#"{"re": 1, "version": "0.1.0", "run": "b7c1", "readOnly": true, "roots": ["/data"],
            "limits": {"windowRecords": 1, "openWhole": 2, "copy": 3, "rawEdit": 4,
                       "duplicate": 5, "keepIds": 6, "hash": 7, "message": 8},
            "files": [{"id": 1, "path": "/data/a.jsonl", "name": "a.jsonl", "kind": "jsonl",
                       "size": 52, "pending": 0, "records": 4}],
            "openDialog": "/data"}"#,
    );
    assert_eq!(hello.open_dialog.as_deref(), Some("/data"));
}

#[test]
fn prefs() {
    answer::<PrefsGet>(
        r#"{"re": 2, "theme": null, "wrap": false, "colours": true, "depth": 2,
            "stripFolded": false, "history": []}"#,
    );
    answer::<PrefsGet>(
        r#"{"re": 2, "theme": "light", "wrap": true, "colours": false, "depth": null,
            "stripFolded": true, "history": [{"text": "a == 1", "starred": false}]}"#,
    );
    answer::<PrefsSet>(r#"{"re": 3}"#);
}

/// The names of preferences are written twice in the Rust types: as the fields
/// of `Prefs` and as the keys of `prefs.set`. They must agree.
#[test]
fn every_preference_can_be_set() {
    let prefs = json!({
        "theme": "dark", "wrap": true, "colours": true, "depth": 1,
        "stripFolded": true, "history": [],
    });
    let read = answer::<PrefsGet>(&with(&prefs, "re", 1).to_string());
    let written = serde_json::to_value(read).expect("preferences can be written");
    assert_eq!(written, prefs);
    for (key, value) in prefs.as_object().expect("an object") {
        request(&json!({"id": 1, "op": "prefs.set", "key": key, "value": value}).to_string());
    }
}

fn with(object: &Value, key: &str, value: u64) -> Value {
    let mut object = object.clone();
    object[key] = value.into();
    object
}

#[test]
fn file_browsing() {
    answer::<FsList>(
        r#"{"re": 10, "path": "/data", "parent": "/", "cut": true, "entries": [
            {"name": "exports", "kind": "folder", "size": null, "mtime": 1766448000000},
            {"name": "a.jsonl", "kind": "file", "size": 52, "mtime": null}]}"#,
    );
    answer::<FsList>(r#"{"re": 10, "path": "/", "parent": null, "cut": false, "entries": []}"#);
    answer::<FsComplete>(r#"{"re": 11, "paths": ["/data/exports/"]}"#);
    answer::<FsRecent>(
        r#"{"re": 12, "files": [
            {"path": "/data/a.jsonl", "name": "a.jsonl", "size": 52, "mtime": -1},
            {"path": "/gone/b.json", "name": "b.json", "size": null, "mtime": null}]}"#,
    );
    answer::<FsLocate>(r#"{"re": 13, "matches": [], "sure": false}"#);
    answer::<FsLocate>(r#"{"re": 14, "matches": [{"path": "/data/a.jsonl"}], "sure": true}"#);
}

#[test]
fn open_files() {
    let file = r#"{"re": 15, "file": {"id": 1, "path": "/data/a.json", "name": "a.json",
        "kind": "json", "size": 9007199254740991, "pending": 3, "records": null}}"#;
    answer::<FileOpen>(file);
    answer::<FileReload>(file);
    answer::<FileClose>(r#"{"re": 17}"#);
    answer::<Cancel>(r#"{"re": 20}"#);
}
```

- [ ] **Step 2: Run them and see them fail**

```bash
cargo test --package bigjson --test protocol
```

Expected: it does not compile, because the types do not exist:

```text
error[E0432]: unresolved imports `bigjson::protocol::AnswerMessage`, `bigjson::protocol::ClientRequest`, `bigjson::protocol::RequestBody`, `bigjson::protocol::RequestMessage`
error: could not compile `bigjson` (test "protocol") due to 2 previous errors
```

- [ ] **Step 3: Set the feature of ts-rs**

ts-rs prints a warning at each build for every serde attribute that it does not know, such as `deserialize_with`. The feature turns that off.

**File: `crates/bigjson/Cargo.toml`**

```toml
[package]
name = "bigjson"
description = "View, filter and edit very large JSON and JSONL files in the browser."
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true
repository.workspace = true
publish.workspace = true

[lints]
workspace = true

[dependencies]
bigjson-core.workspace = true

anyhow.workspace = true
axum.workspace = true
clap.workspace = true
directories.workspace = true
futures-util.workspace = true
getrandom.workspace = true
notify.workspace = true
open.workspace = true
percent-encoding.workspace = true
rust-embed.workspace = true
serde.workspace = true
serde_json.workspace = true
sha2.workspace = true
subtle.workspace = true
thiserror.workspace = true
tokio.workspace = true
tracing.workspace = true
tracing-subscriber.workspace = true
# Without the feature, each build warns about the serde attributes that ts-rs
# does not know. Here they never change the shape of the JSON.
ts-rs = { workspace = true, features = ["no-serde-warnings"] }

[dev-dependencies]
tempfile.workspace = true
```

- [ ] **Step 4: Write the types that all subjects share**

**File: `crates/bigjson/src/protocol/common.rs`**

```rust
//! What the messages of every subject share: ids, paths and the empty answer.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The number of an open file, given by the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct FileId(pub u64);

/// The number of a view, given by the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct ViewId(pub u64);

/// The id of a record: `8421376` for a record of the file, `8421376+2` for one
/// inserted after it, `start+1` for one inserted at the start. A `+` marks an
/// inserted record. The UI never computes with ids.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
pub struct RecordId(pub String);

/// One step of a path: the position of an array item, from 0, or a key.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum PathStep {
    Position(u64),
    Key(String),
}

/// The way from the file down to a container. Empty for the file itself.
/// Otherwise the first step is a record id, as text, and the others are keys
/// and positions: `["8421376", "items", 3]`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct ContainerPath(pub Vec<PathStep>);

/// The way from a record down to a value inside it. Empty for the whole record.
/// In an object container the record is the member's value.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct ValuePath(pub Vec<PathStep>);

/// An answer without fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Empty {}
```

- [ ] **Step 5: Write the messages about files**

**File: `crates/bigjson/src/protocol/files.rs`**

```rust
//! `hello`, `prefs.*`, `fs.*`, `file.*` and `cancel`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::FileId;

/// `hello`: the first request of a page. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Hello {}

/// The answer to `hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HelloAnswer {
    /// The version of bigjson. If it is not the page's own, the page reloads once.
    pub version: String,
    /// A random name for this run of the server.
    pub run: String,
    /// Started with `--read-only`.
    pub read_only: bool,
    /// The folders given with `--root`. Empty when there is no such limit.
    pub roots: Vec<String>,
    pub limits: Limits,
    /// The files that are open already, in the order they were opened.
    pub files: Vec<OpenFile>,
    /// A folder given on the command line: the file dialog opens there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub open_dialog: Option<String>,
}

/// The limits that the UI must know, so that it does not repeat their numbers.
/// Sizes are in bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    /// The highest `count` of `view.window`.
    pub window_records: u64,
    /// The largest record or value that is sent whole when it is opened.
    pub open_whole: u64,
    /// The largest record or value for `full` in `record.get`, for copying.
    pub copy: u64,
    /// The largest record that can be edited as JSON.
    pub raw_edit: u64,
    /// The largest record that can be duplicated.
    pub duplicate: u64,
    /// The most ids in `keep` of `view.hint`.
    pub keep_ids: u64,
    /// How much of a file's start, and of its end, the hashes `head` and `tail`
    /// cover. For a shorter file both cover all of it.
    pub hash: u64,
    /// The largest message, in either direction.
    pub message: u64,
}

/// `prefs.get`: reads all preferences. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PrefsGet {}

/// The answer to `prefs.get`: all preferences, and the filter history.
/// Recent files are not here: `fs.recent` answers with them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Prefs {
    /// `null` until the user has chosen one: the system decides.
    pub theme: Option<Theme>,
    pub wrap: bool,
    pub colours: bool,
    /// The depth that records open to. `null` means "All".
    pub depth: Option<u32>,
    /// The suggestion strip is folded.
    pub strip_folded: bool,
    /// The filters used, newest first.
    pub history: Vec<HistoryEntry>,
}

/// `prefs.set`: stores one preference. `key` is the name of a field of the
/// answer to `prefs.get`, and `value` its new value. `history` always carries
/// the whole list. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "key", content = "value", rename_all = "camelCase")]
pub enum PrefsSet {
    Theme(Theme),
    Wrap(bool),
    Colours(bool),
    Depth(Option<u32>),
    StripFolded(bool),
    History(Vec<HistoryEntry>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
}

/// A filter in the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct HistoryEntry {
    pub text: String,
    pub starred: bool,
}

/// `fs.list`: lists a folder. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsList {
    /// The folder. An empty text means the folder bigjson was started in.
    pub path: String,
    /// List every file, not only JSON-like ones.
    pub all: bool,
}

/// The answer to `fs.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsListAnswer {
    /// The full path of the folder.
    pub path: String,
    /// The folder around it, or `null` if there is none that may be listed.
    pub parent: Option<String>,
    pub entries: Vec<FsEntry>,
    /// There are more entries than were sent.
    pub cut: bool,
}

/// A file or folder in the answer to `fs.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsEntry {
    pub name: String,
    pub kind: FsKind,
    /// In bytes. `null` for a folder, and when it cannot be read.
    pub size: Option<u64>,
    /// In milliseconds since 1970, UTC, as `File.lastModified` in a browser.
    /// `null` when it cannot be read.
    pub mtime: Option<i64>,
}

/// What a path leads to, after following links.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FsKind {
    File,
    Folder,
}

/// `fs.complete`: completes a path that is being typed. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsComplete {
    pub prefix: String,
}

/// The answer to `fs.complete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsCompleteAnswer {
    /// Full paths. That of a folder ends with the separator.
    pub paths: Vec<String>,
}

/// `fs.recent`: the files opened last. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsRecent {}

/// The answer to `fs.recent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsRecentAnswer {
    /// Newest first.
    pub files: Vec<RecentFile>,
}

/// A file in the answer to `fs.recent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RecentFile {
    pub path: String,
    pub name: String,
    /// In bytes. `null` when the file cannot be read now.
    pub size: Option<u64>,
    /// In milliseconds since 1970, UTC. `null` when the file cannot be read now.
    pub mtime: Option<i64>,
}

/// `fs.locate`: looks for a file that was dropped on the page. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsLocate {
    pub name: String,
    pub size: u64,
    /// `File.lastModified` of the browser: milliseconds since 1970, UTC.
    pub mtime: i64,
    /// SHA-256 of the start of the file, as 64 lower-case hex digits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub head: Option<String>,
    /// SHA-256 of the end of the file, in the same form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tail: Option<String>,
}

/// The answer to `fs.locate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsLocateAnswer {
    pub matches: Vec<LocatedFile>,
    /// The hashes were compared. If `false`, the user confirms the match.
    pub sure: bool,
}

/// A match in the answer to `fs.locate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LocatedFile {
    pub path: String,
}

/// How the content of a file is read: `jsonl` has one record on each line,
/// `json` is a single document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Jsonl,
    Json,
}

/// `file.open`: opens a file, or finds the one that is open already. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FileOpen {
    pub path: String,
    /// Absent: the content and the name decide.
    #[serde(default, rename = "as", skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<FileKind>,
}

/// The answer to `file.open`, `file.reload` and `save.as`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FileAnswer {
    pub file: OpenFile,
}

/// An open file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct OpenFile {
    pub id: FileId,
    /// The full path.
    pub path: String,
    /// The last part of the path, for display.
    pub name: String,
    pub kind: FileKind,
    /// In bytes, as on disk.
    pub size: u64,
    /// The number of pending changes.
    pub pending: u64,
    /// The number of records in the file, without pending changes. `null` until
    /// the file is indexed; `index.progress` has the number so far.
    pub records: Option<u64>,
}

/// `file.close`: closes a file for all tabs. Its pending changes are lost. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FileClose {
    pub file: FileId,
}

/// `file.reload`: reads the file again from disk, also as another kind. Its
/// pending changes are lost. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FileReload {
    pub file: FileId,
    /// Absent: the kind stays.
    #[serde(default, rename = "as", skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<FileKind>,
}

/// `cancel`: stops another request. The stopped request ends with the error
/// `cancelled`; a stopped count ends with `cancelled` in `view.count`. For a
/// `record.get` it stops the reading of a very large record. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Cancel {
    /// The `id` of a `view.window`, `view.open`, `record.get`, `save`, `save.as`
    /// or `export`.
    pub target: u64,
}
```

- [ ] **Step 6: Write the table of requests**

The table grows in Tasks 2 and 3. A request that is not in it does not exist, in Rust or in TypeScript.

**File: `crates/bigjson/src/protocol/requests.rs`**

```rust
//! The table of requests, and the envelopes of requests and answers.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::Empty;
use super::files::{
    Cancel, FileAnswer, FileClose, FileOpen, FileReload, FsComplete, FsCompleteAnswer, FsList,
    FsListAnswer, FsLocate, FsLocateAnswer, FsRecent, FsRecentAnswer, Hello, HelloAnswer, Prefs,
    PrefsGet, PrefsSet,
};

/// A request as it travels: `{"id": 7, "op": "view.window", …}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct RequestMessage {
    /// Chosen by the page, different for each request of a connection.
    pub id: u64,
    #[serde(flatten)]
    pub request: ClientRequest,
}

/// An answer as it travels: `{"re": 7, …}`. `T` is the answer type of the
/// request with that id. A failed request gets the event `error` instead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct AnswerMessage<T> {
    /// The `id` of the request.
    pub re: u64,
    #[serde(flatten)]
    pub answer: T,
}

/// The fields of one kind of request, with its name and its type of answer.
pub trait RequestBody: Serialize + DeserializeOwned {
    /// The value of `op`.
    const OP: &'static str;
    type Answer: Serialize + DeserializeOwned;
}

/// Builds everything that depends on the list of requests from one table.
macro_rules! requests {
    ($($body:ident $op:literal => $answer:ident;)*) => {
        /// A request: its name in `op`, and its fields beside it.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
        #[serde(tag = "op")]
        pub enum ClientRequest {
            $(#[serde(rename = $op)] $body($body),)*
        }

        impl ClientRequest {
            /// The name of every request, in the order of the table.
            pub const OPS: &'static [&'static str] = &[$($op),*];
        }

        /// From the name of a request to the type of its answer. Only for
        /// TypeScript: no value of this type is ever made.
        #[derive(TS)]
        #[expect(non_snake_case, reason = "the fields have the names of the types")]
        pub struct Answers {
            $(#[ts(rename = $op)] pub $body: $answer,)*
        }

        $(impl RequestBody for $body {
            const OP: &'static str = $op;
            type Answer = $answer;
        })*
    };
}

// The order is that of the table in section 12 of the design spec.
requests! {
    Hello "hello" => HelloAnswer;
    PrefsGet "prefs.get" => Prefs;
    PrefsSet "prefs.set" => Empty;
    FsList "fs.list" => FsListAnswer;
    FsComplete "fs.complete" => FsCompleteAnswer;
    FsRecent "fs.recent" => FsRecentAnswer;
    FsLocate "fs.locate" => FsLocateAnswer;
    FileOpen "file.open" => FileAnswer;
    FileClose "file.close" => Empty;
    FileReload "file.reload" => FileAnswer;
    Cancel "cancel" => Empty;
}
```

**File: `crates/bigjson/src/protocol.rs`**

```rust
//! The messages between the server and the UI, as in section 12 of the design
//! spec. They are types only: the server converts between them and the types of
//! `bigjson-core`.

mod common;
mod files;
mod requests;

pub use common::*;
pub use files::*;
pub use requests::*;
```

- [ ] **Step 7: Run the tests and see them pass**

```bash
cargo test --package bigjson --test protocol
```

Expected: `test result: ok. 9 passed; 0 failed`.

- [ ] **Step 8: Run all checks**

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Expected: the first prints nothing, the second ends with `Finished`, and every `test result` line of the third says `ok`.

- [ ] **Step 9: Commit**

```bash
git add crates/bigjson/Cargo.toml crates/bigjson/src/protocol.rs crates/bigjson/src/protocol crates/bigjson/tests/protocol
git commit -m "feat: add protocol envelopes and file messages"
```

### Task 2: Views, records and fields

**Files:**
- Modify: `crates/bigjson/src/protocol.rs`, `crates/bigjson/src/protocol/common.rs`, `crates/bigjson/src/protocol/requests.rs` (each whole file is replaced)
- Create: `crates/bigjson/src/protocol/views.rs`, `crates/bigjson/src/protocol/fields.rs`
- Modify: `crates/bigjson/tests/protocol/main.rs` (the whole file is replaced)
- Test: `crates/bigjson/tests/protocol/views.rs`, `crates/bigjson/tests/protocol/fields.rs`

**Interfaces:**
- Consumes: from Task 1 `FileId`, `ViewId`, `RecordId`, `ContainerPath`, `ValuePath`, `PathStep`, the table in `requests.rs`, and the test helpers `request`, `answer::<R>` and `refusal`.
- Produces, in `bigjson::protocol`: the requests and answers of `view.*`, `record.get`, `profile.get`, `analyze` and `schema.infer`, among them `ViewSpec`, `SchemaShow`, `View`, `WindowFrom`, `Direction`, `WindowEnd`, `ViewRecord`, `DocumentError`, `RecordContent`, `Outline`, `Stub`, `Field`, `Suggestion`, `Token`, `Completion`. Inside the module: `common::is_false` and `common::nullable`.

- [ ] **Step 1: Write the failing tests**

`WINDOW` and `WINDOW_ANSWER` are the first two examples of the "Transport" part of the design spec, section 12.

**File: `crates/bigjson/tests/protocol/main.rs`**

```rust
//! Every message of the protocol, read from JSON text and written back. The
//! texts are written by hand from section 12 of the design spec.

use std::collections::BTreeSet;

use bigjson::protocol::{AnswerMessage, ClientRequest, RequestBody, RequestMessage};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

mod fields;
mod files;
mod views;

/// Reads the text as a `T`, and checks that the `T` is written as the same JSON.
fn round_trip<T: Serialize + DeserializeOwned>(text: &str) -> T {
    let before: Value = serde_json::from_str(text).expect("the test text is JSON");
    let message: T =
        serde_json::from_str(text).unwrap_or_else(|error| panic!("cannot read {text}: {error}"));
    let after = serde_json::to_value(&message).expect("a message can be written");
    assert_eq!(after, before);
    message
}

/// A round trip of a request message.
fn request(text: &str) -> ClientRequest {
    round_trip::<RequestMessage>(text).request
}

/// A round trip of an answer message to a request of type `R`.
fn answer<R: RequestBody>(text: &str) -> R::Answer {
    round_trip::<AnswerMessage<R::Answer>>(text).answer
}

/// Why a text is not a request message.
fn refusal(text: &str) -> String {
    serde_json::from_str::<RequestMessage>(text)
        .expect_err("this is not a request")
        .to_string()
}

fn examples() -> Vec<&'static str> {
    [files::REQUESTS, views::REQUESTS, fields::REQUESTS].concat()
}

#[test]
fn every_request_survives_a_round_trip() {
    for text in examples() {
        request(text);
    }
}

#[test]
fn every_request_has_an_example() {
    let tested: BTreeSet<String> = examples()
        .into_iter()
        .map(|text| {
            let message: Value = serde_json::from_str(text).expect("the test text is JSON");
            message["op"].as_str().expect("`op` is text").to_owned()
        })
        .collect();
    let known: BTreeSet<String> = ClientRequest::OPS.iter().map(ToString::to_string).collect();
    assert_eq!(tested, known);
}

/// The server answers such a message with the error `bad_request`.
#[test]
fn an_unknown_request_is_refused_by_name() {
    let error = refusal(r#"{"id": 1, "op": "view.explode", "view": 3}"#);
    assert!(error.contains("view.explode"), "{error}");
}

#[test]
fn a_missing_field_is_refused_by_name() {
    let error = refusal(r#"{"id": 1, "op": "fs.list", "path": "/data"}"#);
    assert!(error.contains("`all`"), "{error}");
}
```

**File: `crates/bigjson/tests/protocol/views.rs`**

```rust
//! `view.*` and `record.get`.

use bigjson::protocol::{
    ClientRequest, Direction, PathStep, RecordContent, RecordGet, ViewClose, ViewHint, ViewOpen,
    ViewWindow, WindowEnd, WindowFrom,
};

use crate::{answer, refusal, request};

/// The first example of the "Transport" part of the spec.
const WINDOW: &str = r#"{"id": 7, "op": "view.window", "view": 3, "from": {"id": "8421376"}, "dir": 1, "count": 200, "inclusive": true}"#;

/// The second example of the "Transport" part of the spec.
const WINDOW_ANSWER: &str =
    r#"{"re": 7, "rev": 12, "records": [], "end": "pending", "checked": 51200}"#;

pub const REQUESTS: &[&str] = &[
    WINDOW,
    r#"{"id": 8, "op": "view.window", "view": 3, "from": {"fraction": 0.25}, "dir": -1,
        "count": 50, "inclusive": false, "whole": true}"#,
    r#"{"id": 9, "op": "view.window", "view": 3, "from": {"number": 1204331}, "dir": 1,
        "count": 50, "inclusive": true}"#,
    r#"{"id": 10, "op": "view.open", "file": 1, "container": [], "spec": null}"#,
    r#"{"id": 11, "op": "view.open", "file": 1, "container": ["8421376", "items", 3],
        "spec": {"mode": "filter", "text": "level == \"error\""}}"#,
    r#"{"id": 12, "op": "view.open", "file": 1, "container": [],
        "spec": {"mode": "schema", "schema": "{}", "show": "matches"}}"#,
    r#"{"id": 13, "op": "view.open", "file": 1, "container": [],
        "spec": {"mode": "schema", "schema": "{}", "show": "violations",
                 "kind": "user.email · format"}}"#,
    r#"{"id": 14, "op": "view.hint", "view": 3, "anchor": "8421376"}"#,
    r#"{"id": 15, "op": "view.hint", "view": 3, "anchor": null, "keep": [], "focus": true}"#,
    r#"{"id": 16, "op": "view.hint", "view": 3, "anchor": "0", "keep": ["0", "start+1"]}"#,
    r#"{"id": 17, "op": "view.close", "view": 3}"#,
    r#"{"id": 18, "op": "record.get", "file": 1, "container": [], "record": "8421376"}"#,
    r#"{"id": 19, "op": "record.get", "file": 1, "container": ["0", "items"], "record": "52",
        "path": ["tags", 0], "full": true}"#,
];

#[test]
fn a_window_request_is_read_as_written_in_the_spec() {
    let ClientRequest::ViewWindow(window) = request(WINDOW) else {
        panic!("not a view.window");
    };
    assert_eq!(window.dir, Direction::Forward);
    assert!(matches!(window.from, WindowFrom::Id(id) if id.0 == "8421376"));
    assert!(!window.whole);
}

#[test]
fn steps_of_a_path_are_keys_or_positions() {
    let ClientRequest::ViewOpen(open) = request(
        r#"{"id": 1, "op": "view.open", "file": 1, "container": ["84", "3", 3], "spec": null}"#,
    ) else {
        panic!("not a view.open");
    };
    let steps = [
        PathStep::Key("84".to_owned()),
        PathStep::Key("3".to_owned()),
        PathStep::Position(3),
    ];
    assert_eq!(open.container.0, steps);
}

#[test]
fn a_whole_fraction_needs_no_decimal_point() {
    // JavaScript writes 1.0 as 1.
    let text = r#"{"id": 1, "op": "view.window", "view": 3, "from": {"fraction": 1}, "dir": 1,
        "count": 9, "inclusive": true}"#;
    let message: bigjson::protocol::RequestMessage = serde_json::from_str(text).expect("a request");
    let ClientRequest::ViewWindow(window) = message.request else {
        panic!("not a view.window");
    };
    assert_eq!(window.from, WindowFrom::Fraction(1.0));
}

#[test]
fn wrong_requests_are_refused() {
    let error = refusal(
        r#"{"id": 1, "op": "view.window", "view": 3, "from": {"id": "0"}, "dir": 0,
            "count": 9, "inclusive": true}"#,
    );
    assert!(error.contains("`dir` is 1 or -1, not 0"), "{error}");
    // A field that may be null must still be there.
    let error = refusal(r#"{"id": 1, "op": "view.open", "file": 1, "container": []}"#);
    assert!(error.contains("`spec`"), "{error}");
    let error = refusal(r#"{"id": 1, "op": "view.hint", "view": 1}"#);
    assert!(error.contains("`anchor`"), "{error}");
}

#[test]
fn views() {
    answer::<ViewOpen>(
        r#"{"re": 10, "view": {"id": 3, "kind": "list", "records": null, "start": 0,
            "end": null}}"#,
    );
    answer::<ViewOpen>(
        r#"{"re": 10, "view": {"id": 4, "kind": "object", "records": 7, "start": 12,
            "end": 90}}"#,
    );
    answer::<ViewHint>(r#"{"re": 14}"#);
    answer::<ViewClose>(r#"{"re": 17}"#);
}

#[test]
fn windows() {
    let window = answer::<ViewWindow>(WINDOW_ANSWER);
    assert_eq!(window.end, Some(WindowEnd::Pending));
    answer::<ViewWindow>(r#"{"re": 7, "rev": 0, "records": [], "end": "end", "checked": 0}"#);
    let window = answer::<ViewWindow>(
        r#"{"re": 7, "rev": 12, "end": null, "checked": 3, "records": [
            {"id": "0", "at": 0, "number": 1, "bytes": 8, "valid": true, "text": "{\"a\":1}"},
            {"id": "9", "at": 9, "number": null, "estimate": 2, "key": "user", "bytes": 5000,
             "valid": false, "reason": "not valid JSON", "text": "{\"a\"", "cut": true,
             "violations": [{"path": [], "message": "not valid JSON"},
                            {"path": ["items", 0], "message": "expected string, got number"}],
             "kinds": ["not valid JSON", "items · type"], "state": "edited", "kept": true,
             "changed": [["a"], ["items", 0]]},
            {"id": "9+1", "at": 9, "number": null, "bytes": 2, "valid": null, "state": "inserted",
             "text": "{}"},
            {"id": "5009", "at": 5009, "number": 3, "bytes": 2, "valid": true, "state": "deleted",
             "text": "{}"}]}"#,
    );
    assert!(window.records[1].cut && window.records[1].kept);
    assert!(!window.records[0].cut && !window.records[0].kept);
}

/// In `{"orders": [ … ]}` the member `orders` is listed while the index is still
/// inside it.
#[test]
fn a_record_whose_end_is_not_known_has_no_size() {
    let window = answer::<ViewWindow>(
        r#"{"re": 7, "rev": 0, "end": "pending", "checked": 1, "records": [
            {"id": "1", "at": 1, "number": 1, "key": "orders", "bytes": null, "valid": null,
             "text": "[{\"id\":1}", "cut": true}]}"#,
    );
    assert_eq!(window.records[0].bytes, None);
}

#[test]
fn a_syntax_error_ends_a_document() {
    answer::<ViewWindow>(
        r#"{"re": 7, "rev": 0, "records": [], "end": "end", "checked": 0,
            "syntaxError": {"offset": 8421376, "reason": "expected a comma",
                            "context": "} {\"id\": �"}}"#,
    );
}

#[test]
fn records() {
    let whole = answer::<RecordGet>(
        r#"{"re": 18, "rev": 12, "bytes": 8, "valid": true, "text": "{\"a\": 1}"}"#,
    );
    assert_eq!(whole.content, RecordContent::Text(r#"{"a": 1}"#.to_owned()));
    assert!(!whole.cut);
    // The start of a broken record that is too large to send whole.
    let start = answer::<RecordGet>(
        r#"{"re": 18, "rev": 12, "bytes": 3000000, "cut": true, "valid": false,
            "reason": "not valid JSON", "text": "{\"a\": "}"#,
    );
    assert!(start.cut);
    answer::<RecordGet>(
        r#"{"re": 18, "rev": 12, "bytes": 900030, "valid": null, "outline": {"cut": false, "parts": [
            "{\"items\": ",
            {"path": ["items"], "kind": "array", "bytes": 300000, "children": 4100},
            ", \"by\": ",
            {"path": ["by"], "kind": "object", "bytes": 300000, "children": 2},
            ", \"note\": ",
            {"path": ["note"], "kind": "string", "bytes": 300000, "children": null},
            "}"]}}"#,
    );
}
```

**File: `crates/bigjson/tests/protocol/fields.rs`**

```rust
//! `profile.get`, `analyze` and `schema.infer`.

use bigjson::protocol::{Analyze, ProfileGet, SchemaInfer};

use crate::answer;

pub const REQUESTS: &[&str] = &[
    r#"{"id": 1, "op": "profile.get", "file": 1, "container": []}"#,
    r#"{"id": 2, "op": "analyze", "file": 1, "container": ["0", "items"], "text": "a > ",
        "cursor": 4}"#,
    r#"{"id": 3, "op": "schema.infer", "file": 1, "container": []}"#,
];

#[test]
fn profiles() {
    answer::<ProfileGet>(
        r#"{"re": 1, "sampled": 4000, "whole": false, "fields": [
            {"path": "level", "inArray": false, "presence": 1.0,
             "types": [{"type": "string", "share": 0.75}, {"type": "null", "share": 0.25}],
             "top": [{"value": "\"info\"", "share": 0.5}, {"value": "null", "share": 0.25}],
             "format": {"name": "email", "share": 0.95}},
            {"path": "items[].price", "inArray": true, "presence": 0.5,
             "types": [{"type": "number", "share": 1.0}], "top": [],
             "numbers": {"min": "-0.50", "median": "12", "p95": "1e3",
                         "max": "9007199254740993"}}],
            "suggestions": [
             {"group": "values", "text": "level == \"info\"", "share": 0.5, "field": "level"},
             {"group": "missing", "text": "missing(a)", "share": 0.5, "field": "a"},
             {"group": "types", "text": "a is string", "share": 0.5, "field": "a"},
             {"group": "formats", "text": "not (a is email)", "share": 0.5, "field": "a"},
             {"group": "numbers", "text": "a > 9", "share": 0.5, "field": "a"},
             {"group": "empties", "text": "a == null", "share": 0.5, "field": "a"},
             {"group": "broken", "text": "$valid == false", "share": 0.5, "field": null},
             {"group": "large", "text": "$bytes > 900", "share": 0.01, "field": null}]}"#,
    );
    answer::<ProfileGet>(
        r#"{"re": 1, "sampled": 3, "whole": true, "fields": [], "suggestions": [], "members": [
            {"id": "12", "key": "orders", "type": "array", "children": 250000},
            {"id": "90", "key": "meta", "type": "object", "children": 0},
            {"id": "99", "key": "ok", "type": "boolean", "children": null}]}"#,
    );
}

#[test]
fn analysis() {
    answer::<Analyze>(r#"{"re": 2, "tokens": [], "error": null, "completions": []}"#);
    answer::<Analyze>(
        r#"{"re": 2,
            "tokens": [{"start": 0, "end": 1, "type": "field"}, {"start": 2, "end": 3, "type": "op"}],
            "error": {"start": 3, "end": 3, "message": "Expected a value after \">\""},
            "completions": [
             {"label": "9", "kind": "value", "detail": "p95", "insert": "9", "from": 4, "to": 4}]}"#,
    );
}

#[test]
fn token_and_completion_kinds() {
    for kind in [
        "field", "dot", "meta", "func", "keyword", "kind", "string", "number", "date", "regex",
        "bool", "null", "op", "punct", "error",
    ] {
        answer::<Analyze>(&format!(
            r#"{{"re": 2, "tokens": [{{"start": 0, "end": 1, "type": "{kind}"}}], "error": null,
                "completions": []}}"#
        ));
    }
    for kind in ["field", "function", "record", "operator", "value", "type"] {
        answer::<Analyze>(&format!(
            r#"{{"re": 2, "tokens": [], "error": null, "completions": [{{"label": "a",
                "kind": "{kind}", "detail": "", "insert": "a ", "from": 0, "to": 1}}]}}"#
        ));
    }
}

#[test]
fn inferred_schemas() {
    answer::<SchemaInfer>(r#"{"re": 3, "schema": "{\n  \"type\": \"object\"\n}"}"#);
}
```

- [ ] **Step 2: Run them and see them fail**

```bash
cargo test --package bigjson --test protocol
```

Expected: it does not compile, because the types do not exist:

```text
error[E0432]: unresolved imports `bigjson::protocol::Analyze`, `bigjson::protocol::ProfileGet`, `bigjson::protocol::SchemaInfer`
error: could not compile `bigjson` (test "protocol") due to 5 previous errors
```

- [ ] **Step 3: Add the two helpers for optional fields**

**File: `crates/bigjson/src/protocol/common.rs`**

```rust
//! What the messages of every subject share: ids, paths and the empty answer.

use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

/// The number of an open file, given by the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct FileId(pub u64);

/// The number of a view, given by the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct ViewId(pub u64);

/// The id of a record: `8421376` for a record of the file, `8421376+2` for one
/// inserted after it, `start+1` for one inserted at the start. A `+` marks an
/// inserted record. The UI never computes with ids.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
pub struct RecordId(pub String);

/// One step of a path: the position of an array item, from 0, or a key.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum PathStep {
    Position(u64),
    Key(String),
}

/// The way from the file down to a container. Empty for the file itself.
/// Otherwise the first step is a record id, as text, and the others are keys
/// and positions: `["8421376", "items", 3]`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct ContainerPath(pub Vec<PathStep>);

/// The way from a record down to a value inside it. Empty for the whole record.
/// In an object container the record is the member's value.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct ValuePath(pub Vec<PathStep>);

/// An answer without fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Empty {}

/// For `skip_serializing_if`: a flag that is off is left out.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
pub(super) fn is_false(flag: &bool) -> bool {
    !*flag
}

/// For `deserialize_with`: the field may be `null` but not absent. Without it,
/// serde reads an absent `Option` as `None`.
pub(super) fn nullable<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer)
}
```

- [ ] **Step 4: Write the messages about views and records**

**File: `crates/bigjson/src/protocol/views.rs`**

```rust
//! `view.*` and `record.get`: windows of records, and single records.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::{ContainerPath, FileId, RecordId, ValuePath, ViewId, is_false, nullable};

/// `view.open`: shows a container with a spec. Opening a view is what "applying
/// the filter" means. Phase 1; filters from phase 2, schema checks from phase 4.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ViewOpen {
    pub file: FileId,
    pub container: ContainerPath,
    /// `null` shows every record.
    #[serde(deserialize_with = "nullable")]
    pub spec: Option<ViewSpec>,
}

/// What a view shows.
///
/// - `filter`: the records for which the condition in `text` is true. Phase 2.
/// - `schema`: the records that break, or fit, the JSON Schema whose text is in
///   `schema`. Phase 4. `kind` narrows them to one kind of violation, written as
///   in `kinds` of a record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum ViewSpec {
    Filter {
        text: String,
    },
    Schema {
        schema: String,
        show: SchemaShow,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        kind: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum SchemaShow {
    Violations,
    Matches,
}

/// The answer to `view.open`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ViewOpenAnswer {
    pub view: View,
}

/// An open view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct View {
    pub id: ViewId,
    pub kind: ViewKind,
    /// The number of records in the container, whatever the spec, without
    /// pending changes. `null` until the container is indexed.
    pub records: Option<u64>,
    /// The offset in the file of the container's first byte.
    pub start: u64,
    /// The offset after the container's last byte. `null` until the index has found
    /// it; until then the scrollbar uses the size of the file.
    pub end: Option<u64>,
}

/// What a container holds: `list` for lines or the items of an array, `object`
/// for the members of an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum ViewKind {
    List,
    Object,
}

/// `view.window`: the next visible records from a place. Phase 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ViewWindow {
    pub view: ViewId,
    pub from: WindowFrom,
    pub dir: Direction,
    /// The most records to send; at most `windowRecords` of the limits.
    pub count: u64,
    /// The record named by `from` may be in the answer.
    pub inclusive: bool,
    /// Send whole texts instead of one-line texts, for records up to `openWhole`
    /// of the limits.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub whole: bool,
}

/// Where a window starts.
///
/// - `id`: at this record.
/// - `fraction`: at this share of the container's bytes, from 0 to 1.
/// - `number`: at the record with this number, from 1. Waits for the index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum WindowFrom {
    Id(RecordId),
    Fraction(f64),
    Number(u64),
}

/// 1 is towards the end of the file, -1 towards its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(try_from = "i8", into = "i8")]
#[ts(type = "1 | -1")]
pub enum Direction {
    Forward,
    Backward,
}

impl From<Direction> for i8 {
    fn from(direction: Direction) -> Self {
        match direction {
            Direction::Forward => 1,
            Direction::Backward => -1,
        }
    }
}

impl TryFrom<i8> for Direction {
    type Error = String;

    fn try_from(number: i8) -> Result<Self, Self::Error> {
        match number {
            1 => Ok(Self::Forward),
            -1 => Ok(Self::Backward),
            other => Err(format!("`dir` is 1 or -1, not {other}")),
        }
    }
}

/// The answer to `view.window`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ViewWindowAnswer {
    /// The change state of the file that the records show.
    pub rev: u64,
    /// In file order, also when `dir` is -1.
    pub records: Vec<ViewRecord>,
    /// `null`: there may be more records that way.
    pub end: Option<WindowEnd>,
    /// How many records were tested for this window.
    pub checked: u64,
    /// The syntax error that ended the container. There exactly when `end` is
    /// `end`, `dir` is 1 and such an error is the reason, also without records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub syntax_error: Option<DocumentError>,
}

/// A syntax error in a single document. Nothing after it can be shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DocumentError {
    /// The offset of the fault in the file, in bytes.
    pub offset: u64,
    pub reason: String,
    /// The start of the file's text from `offset` on. Bytes that are not UTF-8
    /// are `�`. Empty at the end of the file.
    pub context: String,
}

/// Why a window ends: with `end` there is nothing further that way, with
/// `pending` the rest follows as `view.records`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum WindowEnd {
    End,
    Pending,
}

/// A record in a window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ViewRecord {
    pub id: RecordId,
    /// The offset of the record in the file as it was opened. For an inserted
    /// record: that of the record it follows, and 0 at the start. The scrollbar
    /// uses it: the thumb is at (`at` - `start`) / (`end` - `start`) of the view.
    /// So the UI never reads a number out of an id.
    pub at: u64,
    /// The exact record number, from 1. `null` when it is not known yet, and for
    /// an inserted record.
    pub number: Option<u64>,
    /// An estimated number. Absent when `number` is known, and for an inserted
    /// record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub estimate: Option<u64>,
    /// The member's name, unescaped. Only in an object container.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub key: Option<String>,
    /// The size of the record's text; of the value, for a member. `null` when its
    /// end is not known yet: in `{"orders":[ … ]}` the member `orders` is on
    /// screen, and can be zoomed into, while the index is still inside it.
    pub bytes: Option<u64>,
    /// `null` when it is not checked yet.
    pub valid: Option<bool>,
    /// Why the record is broken, or its first schema violation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
    /// The first violations, in a schema check. Absent when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<Violation>>", optional)]
    pub violations: Vec<Violation>,
    /// Absent when no pending change touches the record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub state: Option<RecordState>,
    /// The record no longer matches but is still listed. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub kept: bool,
    /// The values that were changed. Absent when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<ValuePath>>", optional)]
    pub changed: Vec<ValuePath>,
    /// The kinds of its violations, such as `user.email · format`, in a schema
    /// check. Absent when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub kinds: Vec<String>,
    /// The one-line text, or the whole text when it was asked for with `whole`.
    pub text: String,
    /// The text was cut. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub cut: bool,
}

/// One way in which a record breaks the schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Violation {
    /// The value at fault; for a missing member, the object around it.
    pub path: ValuePath,
    pub message: String,
}

/// What pending changes have done to a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum RecordState {
    Edited,
    Inserted,
    Deleted,
}

/// `view.hint`: says where the tab looks now. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ViewHint {
    pub view: ViewId,
    /// The record at the top of the screen. `null` when no record is listed.
    #[serde(deserialize_with = "nullable")]
    pub anchor: Option<RecordId>,
    /// The records folded by hand: their ids are translated at the next Save.
    /// A list replaces the earlier one. Absent: the earlier list stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub keep: Option<Vec<RecordId>>,
    /// The page got the focus, so the server checks the file. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub focus: bool,
}

/// `view.close`: closes a view and stops its work. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ViewClose {
    pub view: ViewId,
}

/// `record.get`: the text of a record, or of a value inside it. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RecordGet {
    pub file: FileId,
    pub container: ContainerPath,
    /// The id of the record. It is not called `id`, because that is the number of
    /// the request in the same JSON object.
    pub record: RecordId,
    /// Absent: the whole record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<ValuePath>,
    /// Always the whole text, up to `copy` of the limits. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub full: bool,
}

/// The answer to `record.get`: `rev` with either `text` or `outline`.
///
/// - `text`: the whole text, or only its start if `cut` is there.
/// - `outline`: the record or value is too large to send whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RecordGetAnswer {
    /// The change state of the file that the text shows.
    pub rev: u64,
    /// The size of the whole record, or of the whole value at `path`.
    pub bytes: u64,
    /// `text` holds only the start: of a text value too large to open, or of a
    /// broken record too large to send whole. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub cut: bool,
    /// Whether the record is valid, also when `path` names a value inside it.
    /// `null` when it is not checked yet.
    pub valid: Option<bool>,
    /// Why the record is broken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
    #[serde(flatten)]
    pub content: RecordContent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum RecordContent {
    Text(String),
    Outline(Outline),
}

/// A large record in parts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Outline {
    /// Texts and stubs in order. Joined, with each stub in the place of its
    /// value, they are the text of the record.
    pub parts: Vec<OutlinePart>,
    /// The outline ends early: there are too many members.
    pub cut: bool,
}

/// A piece of the record's text, or a stub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum OutlinePart {
    Text(String),
    Stub(Stub),
}

/// A closed stand-in for a large value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Stub {
    /// From the record, also in the outline of a value inside it.
    pub path: ValuePath,
    pub kind: StubKind,
    pub bytes: u64,
    /// The number of items or members. `null` for a text value.
    pub children: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum StubKind {
    Array,
    Object,
    String,
}
```

- [ ] **Step 5: Write the messages about fields**

**File: `crates/bigjson/src/protocol/fields.rs`**

```rust
//! `profile.get`, `analyze` and `schema.infer`: what is known about the fields
//! of a container, and what is built on it.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::{ContainerPath, FileId, RecordId};

/// `profile.get`: the fields of a container, taken from a sample. The answer
/// comes when there is a profile. Phase 1; suggestions from phase 2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ProfileGet {
    pub file: FileId,
    pub container: ContainerPath,
}

/// The answer to `profile.get`. Every share is a number from 0 to 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProfileGetAnswer {
    /// The fields of the records, depth first, in the order they were first seen.
    pub fields: Vec<Field>,
    /// The members of an object container. Absent for a list, and for an object
    /// with too many members.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub members: Option<Vec<Member>>,
    /// Conditions worth trying, in the order of the groups. Empty in phase 1.
    pub suggestions: Vec<Suggestion>,
    /// The number of records in the sample.
    pub sampled: u64,
    /// The sample holds every record of the container, so its shares are exact:
    /// the UI does not mark them with `≈`.
    pub whole: bool,
}

/// A field that occurs in the sample.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    /// Path text as in Conditions, such as `user.email` or `items[].price`.
    pub path: String,
    /// The field is inside an array.
    pub in_array: bool,
    /// The share of records that have the field. Inside an array: the share of
    /// the objects around it that have it.
    pub presence: f64,
    /// The types seen, most frequent first.
    pub types: Vec<TypeShare>,
    /// The most frequent values, most frequent first. Empty when there are too
    /// many different ones.
    pub top: Vec<ValueShare>,
    /// Absent when no number was seen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub numbers: Option<NumberStats>,
    /// The format that most of the field's texts fit. Absent when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub format: Option<FormatShare>,
}

/// A type of a value, named as after `is` in Conditions. `integer` is used when
/// all numbers seen were whole, otherwise all of them count as `number`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum ValueType {
    String,
    Number,
    Integer,
    Boolean,
    Null,
    Array,
    Object,
}

/// A type with its share of the field's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct TypeShare {
    #[serde(rename = "type")]
    pub kind: ValueType,
    pub share: f64,
}

/// A value with the share of records that have it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ValueShare {
    /// The value as JSON text, ready for a condition.
    pub value: String,
    pub share: f64,
}

/// The numbers seen in a field. Each is the text of a number that occurs in the
/// sample, exactly as it is written in the file, so that no digit is lost. The UI
/// formats it for display, without turning it into a JavaScript number when that
/// would change it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct NumberStats {
    pub min: String,
    pub median: String,
    /// 95% of the numbers are not above it.
    pub p95: String,
    pub max: String,
}

/// A format with the share of the field's texts that fit it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct FormatShare {
    /// As after `is` in Conditions, such as `email`.
    pub name: String,
    pub share: f64,
}

/// A member of an object container, for the sidebar and the "Zoom in" chips.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Member {
    pub id: RecordId,
    /// The name, unescaped.
    pub key: String,
    #[serde(rename = "type")]
    pub kind: ValueType,
    /// The number of items or members. `null` for a value that is neither an array
    /// nor an object, and while the index has not reached the end of the value.
    pub children: Option<u64>,
}

/// A suggested condition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Suggestion {
    pub group: SuggestionGroup,
    /// The condition.
    pub text: String,
    /// The estimated share of records that match.
    pub share: f64,
    /// The `path` of the field it is about. `null` when it is about whole records.
    pub field: Option<String>,
}

/// The heading of a suggestion, in the order of display: "Values", "Missing
/// fields", "Type outliers", "Format outliers", "Numbers", "Nulls and empties",
/// "Broken lines", "Large records".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum SuggestionGroup {
    Values,
    Missing,
    Types,
    Formats,
    Numbers,
    Empties,
    Broken,
    Large,
}

/// `analyze`: reads filter text for the editor. All positions count UTF-16
/// units from 0, as JavaScript does. Phase 2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Analyze {
    pub file: FileId,
    pub container: ContainerPath,
    pub text: String,
    pub cursor: u64,
}

/// The answer to `analyze`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AnalyzeAnswer {
    /// In order, without the white space between them.
    pub tokens: Vec<Token>,
    /// `null` when the text is a condition, or empty.
    pub error: Option<FilterError>,
    /// What may be inserted at the cursor, best first.
    pub completions: Vec<Completion>,
}

/// A piece of filter text, for colouring.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Token {
    pub start: u64,
    /// After the last character.
    pub end: u64,
    #[serde(rename = "type")]
    pub kind: TokenKind,
}

/// The names are those of the preview's lexer and of its `t-…` style classes.
///
/// - `field`: a name in a path; `dot`: the `.` of a path; `meta`: a `$` name.
/// - `func`: the name of a function; `kind`: a type or format after `is`.
/// - `keyword`: a word such as `and`, `in` or `contains`; also `&&`, `||`, `!`.
/// - `op`: a comparison or a sign of arithmetic; `punct`: brackets, commas, and
///   the `*` of `[*]`.
/// - `error`: text that is no token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum TokenKind {
    Field,
    Dot,
    Meta,
    Func,
    Keyword,
    Kind,
    String,
    Number,
    Date,
    Regex,
    Bool,
    Null,
    Op,
    Punct,
    Error,
}

/// Why filter text is not a condition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FilterError {
    pub start: u64,
    /// After the last character. Equal to `start` when something is missing at
    /// the end.
    pub end: u64,
    /// Without the column: the UI adds it.
    pub message: String,
}

/// An offer of the completion list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Completion {
    pub label: String,
    pub kind: CompletionKind,
    /// The text at the right of the row; may be empty.
    pub detail: String,
    /// Replaces the text between `from` and `to`.
    pub insert: String,
    pub from: u64,
    pub to: u64,
}

/// What a completion is. `record` is a `$` name, `type` a type or format after
/// `is`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum CompletionKind {
    Field,
    Function,
    Record,
    Operator,
    Value,
    Type,
}

/// `schema.infer`: a schema made from the field profile. Phase 4.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SchemaInfer {
    pub file: FileId,
    pub container: ContainerPath,
}

/// The answer to `schema.infer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SchemaInferAnswer {
    /// The text of the schema, indented.
    pub schema: String,
}
```

- [ ] **Step 6: Add them to the table**

**File: `crates/bigjson/src/protocol/requests.rs`**

```rust
//! The table of requests, and the envelopes of requests and answers.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::Empty;
use super::fields::{
    Analyze, AnalyzeAnswer, ProfileGet, ProfileGetAnswer, SchemaInfer, SchemaInferAnswer,
};
use super::files::{
    Cancel, FileAnswer, FileClose, FileOpen, FileReload, FsComplete, FsCompleteAnswer, FsList,
    FsListAnswer, FsLocate, FsLocateAnswer, FsRecent, FsRecentAnswer, Hello, HelloAnswer, Prefs,
    PrefsGet, PrefsSet,
};
use super::views::{
    RecordGet, RecordGetAnswer, ViewClose, ViewHint, ViewOpen, ViewOpenAnswer, ViewWindow,
    ViewWindowAnswer,
};

/// A request as it travels: `{"id": 7, "op": "view.window", …}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct RequestMessage {
    /// Chosen by the page, different for each request of a connection.
    pub id: u64,
    #[serde(flatten)]
    pub request: ClientRequest,
}

/// An answer as it travels: `{"re": 7, …}`. `T` is the answer type of the
/// request with that id. A failed request gets the event `error` instead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct AnswerMessage<T> {
    /// The `id` of the request.
    pub re: u64,
    #[serde(flatten)]
    pub answer: T,
}

/// The fields of one kind of request, with its name and its type of answer.
pub trait RequestBody: Serialize + DeserializeOwned {
    /// The value of `op`.
    const OP: &'static str;
    type Answer: Serialize + DeserializeOwned;
}

/// Builds everything that depends on the list of requests from one table.
macro_rules! requests {
    ($($body:ident $op:literal => $answer:ident;)*) => {
        /// A request: its name in `op`, and its fields beside it.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
        #[serde(tag = "op")]
        pub enum ClientRequest {
            $(#[serde(rename = $op)] $body($body),)*
        }

        impl ClientRequest {
            /// The name of every request, in the order of the table.
            pub const OPS: &'static [&'static str] = &[$($op),*];
        }

        /// From the name of a request to the type of its answer. Only for
        /// TypeScript: no value of this type is ever made.
        #[derive(TS)]
        #[expect(non_snake_case, reason = "the fields have the names of the types")]
        pub struct Answers {
            $(#[ts(rename = $op)] pub $body: $answer,)*
        }

        $(impl RequestBody for $body {
            const OP: &'static str = $op;
            type Answer = $answer;
        })*
    };
}

// The order is that of the table in section 12 of the design spec.
requests! {
    Hello "hello" => HelloAnswer;
    PrefsGet "prefs.get" => Prefs;
    PrefsSet "prefs.set" => Empty;
    FsList "fs.list" => FsListAnswer;
    FsComplete "fs.complete" => FsCompleteAnswer;
    FsRecent "fs.recent" => FsRecentAnswer;
    FsLocate "fs.locate" => FsLocateAnswer;
    FileOpen "file.open" => FileAnswer;
    FileClose "file.close" => Empty;
    FileReload "file.reload" => FileAnswer;
    ViewOpen "view.open" => ViewOpenAnswer;
    ViewWindow "view.window" => ViewWindowAnswer;
    ViewHint "view.hint" => Empty;
    ViewClose "view.close" => Empty;
    RecordGet "record.get" => RecordGetAnswer;
    ProfileGet "profile.get" => ProfileGetAnswer;
    Analyze "analyze" => AnalyzeAnswer;
    Cancel "cancel" => Empty;
    SchemaInfer "schema.infer" => SchemaInferAnswer;
}
```

**File: `crates/bigjson/src/protocol.rs`**

```rust
//! The messages between the server and the UI, as in section 12 of the design
//! spec. They are types only: the server converts between them and the types of
//! `bigjson-core`.

mod common;
mod fields;
mod files;
mod requests;
mod views;

pub use common::*;
pub use fields::*;
pub use files::*;
pub use requests::*;
pub use views::*;
```

- [ ] **Step 7: Run the tests and see them pass**

```bash
cargo test --package bigjson --test protocol
```

Expected: `test result: ok. 22 passed; 0 failed`.

- [ ] **Step 8: Run all checks**

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Expected: the first prints nothing, the second ends with `Finished`, and every `test result` line of the third says `ok`.

- [ ] **Step 9: Commit**

```bash
git add crates/bigjson/src/protocol.rs crates/bigjson/src/protocol crates/bigjson/tests/protocol
git commit -m "feat: add protocol messages for views and fields"
```

### Task 3: Changes, saving and export

**Files:**
- Modify: `crates/bigjson/src/protocol.rs`, `crates/bigjson/src/protocol/requests.rs` (each whole file is replaced)
- Create: `crates/bigjson/src/protocol/changes.rs`
- Modify: `crates/bigjson/tests/protocol/main.rs` (the whole file is replaced)
- Test: `crates/bigjson/tests/protocol/changes.rs`

**Interfaces:**
- Consumes: the types and helpers of Tasks 1 and 2, among them `OpenFile`, `FileKind`, `SchemaShow`, `is_false`, `nullable`.
- Produces, in `bigjson::protocol`: the requests and answers of `change.*`, `changes.export`, `bulk.preview`, `save`, `save.as` and `export`, among them `Change`, `BulkAction`, `ChangeEntry`, `ChangeSummary`, `BulkWhere`, `BulkSample`, `Identity`, `Anchor`, `ExportTarget`. After this task the table holds all 30 requests of the design spec.

- [ ] **Step 1: Write the failing tests**

**File: `crates/bigjson/tests/protocol/main.rs`**

```rust
//! Every message of the protocol, read from JSON text and written back. The
//! texts are written by hand from section 12 of the design spec.

use std::collections::BTreeSet;

use bigjson::protocol::{AnswerMessage, ClientRequest, RequestBody, RequestMessage};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

mod changes;
mod fields;
mod files;
mod views;

/// Reads the text as a `T`, and checks that the `T` is written as the same JSON.
fn round_trip<T: Serialize + DeserializeOwned>(text: &str) -> T {
    let before: Value = serde_json::from_str(text).expect("the test text is JSON");
    let message: T =
        serde_json::from_str(text).unwrap_or_else(|error| panic!("cannot read {text}: {error}"));
    let after = serde_json::to_value(&message).expect("a message can be written");
    assert_eq!(after, before);
    message
}

/// A round trip of a request message.
fn request(text: &str) -> ClientRequest {
    round_trip::<RequestMessage>(text).request
}

/// A round trip of an answer message to a request of type `R`.
fn answer<R: RequestBody>(text: &str) -> R::Answer {
    round_trip::<AnswerMessage<R::Answer>>(text).answer
}

/// Why a text is not a request message.
fn refusal(text: &str) -> String {
    serde_json::from_str::<RequestMessage>(text)
        .expect_err("this is not a request")
        .to_string()
}

fn examples() -> Vec<&'static str> {
    [
        files::REQUESTS,
        views::REQUESTS,
        fields::REQUESTS,
        changes::REQUESTS,
    ]
    .concat()
}

#[test]
fn every_request_survives_a_round_trip() {
    for text in examples() {
        request(text);
    }
}

#[test]
fn every_request_has_an_example() {
    let tested: BTreeSet<String> = examples()
        .into_iter()
        .map(|text| {
            let message: Value = serde_json::from_str(text).expect("the test text is JSON");
            message["op"].as_str().expect("`op` is text").to_owned()
        })
        .collect();
    let known: BTreeSet<String> = ClientRequest::OPS.iter().map(ToString::to_string).collect();
    assert_eq!(tested, known);
}

/// The server answers such a message with the error `bad_request`.
#[test]
fn an_unknown_request_is_refused_by_name() {
    let error = refusal(r#"{"id": 1, "op": "view.explode", "view": 3}"#);
    assert!(error.contains("view.explode"), "{error}");
}

#[test]
fn a_missing_field_is_refused_by_name() {
    let error = refusal(r#"{"id": 1, "op": "fs.list", "path": "/data"}"#);
    assert!(error.contains("`all`"), "{error}");
}
```

**File: `crates/bigjson/tests/protocol/changes.rs`**

```rust
//! `change.*`, `changes.export`, `bulk.preview`, `save`, `save.as` and `export`.

use bigjson::protocol::{
    BulkPreview, ChangeAdd, ChangeDiscard, ChangeList, ChangeRedo, ChangeRevert, ChangeUndo,
    ChangesExport, ClientRequest, Export, ExportTarget, Save, SaveAs,
};

use crate::{answer, refusal};

pub const REQUESTS: &[&str] = &[
    r#"{"id": 1, "op": "change.add", "file": 1, "change": {"kind": "set", "container": [],
        "id": "0", "path": ["user", "tags", 0], "text": "\"pro\""}}"#,
    r#"{"id": 2, "op": "change.add", "file": 1, "change": {"kind": "rename",
        "container": ["0"], "id": "12", "path": [], "to": "tier"}}"#,
    r#"{"id": 3, "op": "change.add", "file": 1, "change": {"kind": "replace", "container": [],
        "id": "0", "text": "{}"}}"#,
    r#"{"id": 4, "op": "change.add", "file": 1, "change": {"kind": "insert", "container": [],
        "after": "0", "text": "{}"}}"#,
    r#"{"id": 5, "op": "change.add", "file": 1, "change": {"kind": "insert", "container": [],
        "after": null, "text": "{}"}}"#,
    r#"{"id": 6, "op": "change.add", "file": 1, "change": {"kind": "duplicate",
        "container": [], "id": "0"}}"#,
    r#"{"id": 7, "op": "change.add", "file": 1, "change": {"kind": "delete", "container": [],
        "id": "0+1"}}"#,
    r#"{"id": 8, "op": "change.add", "file": 1, "change": {"kind": "bulk", "view": 3,
        "action": {"op": "set", "path": "items[].price", "text": "0"}}}"#,
    r#"{"id": 9, "op": "change.add", "file": 1, "change": {"kind": "bulk", "view": 3,
        "action": {"op": "remove", "path": "user.plan"}}}"#,
    r#"{"id": 10, "op": "change.add", "file": 1, "change": {"kind": "bulk", "view": 3,
        "action": {"op": "rename", "path": "user.plan", "to": "tier"}}}"#,
    r#"{"id": 11, "op": "change.add", "file": 1, "change": {"kind": "bulk", "view": 3,
        "action": {"op": "delete"}}}"#,
    r#"{"id": 12, "op": "change.undo", "file": 1}"#,
    r#"{"id": 13, "op": "change.redo", "file": 1}"#,
    r#"{"id": 14, "op": "change.discard", "file": 1}"#,
    r#"{"id": 15, "op": "change.revert", "file": 1, "seq": 4}"#,
    r#"{"id": 16, "op": "change.list", "file": 1}"#,
    r#"{"id": 17, "op": "changes.export", "file": 1}"#,
    r#"{"id": 18, "op": "bulk.preview", "view": 3, "action": {"op": "delete"}}"#,
    r#"{"id": 19, "op": "save", "file": 1}"#,
    r#"{"id": 20, "op": "save.as", "file": 1, "path": "/data/b.jsonl"}"#,
    r#"{"id": 21, "op": "save.as", "file": 1, "path": "/data/b.jsonl", "overwrite": true}"#,
    r#"{"id": 22, "op": "export", "view": 3, "format": "jsonl"}"#,
    r#"{"id": 23, "op": "export", "view": 3, "format": "json", "path": "/data/c.json",
        "overwrite": true}"#,
];

/// The table "Requests" in section 12 of the design spec, in its order.
#[test]
fn the_requests_are_those_of_the_spec() {
    let names = [
        "hello",
        "prefs.get",
        "prefs.set",
        "fs.list",
        "fs.complete",
        "fs.recent",
        "fs.locate",
        "file.open",
        "file.close",
        "file.reload",
        "view.open",
        "view.window",
        "view.hint",
        "view.close",
        "record.get",
        "profile.get",
        "analyze",
        "export",
        "cancel",
        "change.add",
        "change.undo",
        "change.redo",
        "change.discard",
        "change.revert",
        "change.list",
        "changes.export",
        "bulk.preview",
        "save",
        "save.as",
        "schema.infer",
    ];
    assert_eq!(ClientRequest::OPS, names);
}

#[test]
fn an_insert_must_say_where() {
    let error = refusal(
        r#"{"id": 1, "op": "change.add", "file": 1,
            "change": {"kind": "insert", "container": [], "text": "{}"}}"#,
    );
    assert!(error.contains("`after`"), "{error}");
}

#[test]
fn changes() {
    answer::<ChangeAdd>(r#"{"re": 1, "seq": 1}"#);
    answer::<ChangeAdd>(r#"{"re": 4, "seq": 2, "id": "0+1"}"#);
    answer::<ChangeUndo>(r#"{"re": 12}"#);
    answer::<ChangeRedo>(r#"{"re": 13}"#);
    answer::<ChangeDiscard>(r#"{"re": 14}"#);
    answer::<ChangeRevert>(r#"{"re": 15}"#);
    answer::<ChangesExport>(r#"{"re": 17, "download": "5f3c"}"#);
}

#[test]
fn the_list_of_changes() {
    let list = answer::<ChangeList>(
        r#"{"re": 16, "undoable": true, "redoable": false, "changes": [
            {"seq": 1, "kind": "set", "container": [], "id": "0", "number": 1,
             "path": ["user", 0], "before": "1", "after": "2"},
            {"seq": 2, "kind": "rename", "container": [], "id": "9", "number": null,
             "path": ["plan"], "before": "plan", "after": "tier"},
            {"seq": 3, "kind": "replace", "container": ["0"], "id": "9", "number": 2,
             "before": "{}", "after": "[]"},
            {"seq": 4, "kind": "insert", "container": [], "id": "start+1", "number": null,
             "after": "{}"},
            {"seq": 5, "kind": "duplicate", "container": [], "id": "9+2", "number": 2,
             "after": "{}"},
            {"seq": 6, "kind": "delete", "container": [], "id": "9", "number": 2},
            {"seq": 7, "kind": "bulk", "container": [], "count": 812,
             "action": {"op": "remove", "path": "user.plan"},
             "where": {"mode": "filter", "text": "a == 1"}},
            {"seq": 8, "kind": "bulk", "container": [], "count": 3, "action": {"op": "delete"},
             "where": {"mode": "schema", "show": "violations"}},
            {"seq": 9, "kind": "bulk", "container": [], "count": 3, "action": {"op": "delete"},
             "where": {"mode": "schema", "show": "violations", "kind": "a · type"}}]}"#,
    );
    assert_eq!(list.changes.len(), 9);
    answer::<ChangeList>(r#"{"re": 16, "undoable": false, "redoable": true, "changes": []}"#);
}

#[test]
fn bulk_previews() {
    answer::<BulkPreview>(
        r#"{"re": 18, "count": 812, "complete": false, "samples": [
            {"id": "0", "number": 1, "before": "\"pro\"", "after": null},
            {"id": "9+1", "number": null, "before": null, "after": "\"pro\""}]}"#,
    );
}

#[test]
fn saving() {
    answer::<Save>(
        r#"{"re": 19,
            "file": {"id": 1, "path": "/data/a.jsonl", "name": "a.jsonl", "kind": "jsonl",
                     "size": 60, "pending": 0, "records": 5},
            "identity": {"size": 60, "mtime": 1766448000123, "head": "9f86d0", "tail": "60303a"},
            "anchors": [
             {"view": 3, "container": [], "anchor": "12", "ids": {"9": "12", "9+1": "20"}},
             {"view": 4, "container": ["12", "items"], "anchor": "30", "ids": {}},
             {"view": 5, "container": null, "anchor": null, "ids": {}}]}"#,
    );
    answer::<SaveAs>(
        r#"{"re": 20, "file": {"id": 2, "path": "/data/b.jsonl", "name": "b.jsonl",
            "kind": "jsonl", "size": 60, "pending": 0, "records": null}}"#,
    );
}

#[test]
fn exporting() {
    let file =
        answer::<Export>(r#"{"re": 23, "records": 810, "skipped": 2, "path": "/data/c.json"}"#);
    assert_eq!(file.target, ExportTarget::Path("/data/c.json".to_owned()));
    let download =
        answer::<Export>(r#"{"re": 22, "records": 812, "skipped": 0, "download": "5f3c"}"#);
    assert_eq!(download.target, ExportTarget::Download("5f3c".to_owned()));
}
```

- [ ] **Step 2: Run them and see them fail**

```bash
cargo test --package bigjson --test protocol
```

Expected: it does not compile, because the types do not exist:

```text
error[E0432]: unresolved imports `bigjson::protocol::BulkPreview`, `bigjson::protocol::ChangeAdd`, …
error: could not compile `bigjson` (test "protocol") due to 1 previous error
```

- [ ] **Step 3: Write the messages**

**File: `crates/bigjson/src/protocol/changes.rs`**

```rust
//! `change.*`, `changes.export`, `bulk.preview`, `save`, `save.as` and `export`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::{ContainerPath, FileId, RecordId, ValuePath, ViewId, is_false, nullable};
use super::files::{FileKind, OpenFile};
use super::views::SchemaShow;

/// `change.add`: adds a pending change. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeAdd {
    pub file: FileId,
    pub change: Change,
}

/// The answer to `change.add`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeAddAnswer {
    /// The number of the change in its file.
    pub seq: u64,
    /// The id of the new record, after `insert` and `duplicate`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub id: Option<RecordId>,
}

/// A change to one record, or a bulk change. Every `text` is JSON text, and
/// `to` is a name, unescaped.
///
/// - `set`: replaces the value that `path` leads to.
/// - `rename`: renames the key that `path` leads to. An empty `path` renames the
///   member itself, in an object container.
/// - `replace`: replaces the whole record.
/// - `insert`: inserts a new record after the record `after`; `null` is the start.
/// - `duplicate`: inserts a copy of a record after it.
/// - `delete`: marks a record deleted.
/// - `bulk`: applies an action to the records that the view's spec matches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Change {
    Set {
        container: ContainerPath,
        id: RecordId,
        path: ValuePath,
        text: String,
    },
    Rename {
        container: ContainerPath,
        id: RecordId,
        path: ValuePath,
        to: String,
    },
    Replace {
        container: ContainerPath,
        id: RecordId,
        text: String,
    },
    Insert {
        container: ContainerPath,
        #[serde(deserialize_with = "nullable")]
        after: Option<RecordId>,
        text: String,
    },
    Duplicate {
        container: ContainerPath,
        id: RecordId,
    },
    Delete {
        container: ContainerPath,
        id: RecordId,
    },
    Bulk {
        view: ViewId,
        action: BulkAction,
    },
}

/// What a bulk change does to each record. `path` is path text as in
/// Conditions, such as `items[].price`. In `set`, `text` is the new value as
/// JSON text. In `rename`, `to` is the new name, unescaped. `delete` marks the
/// records deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum BulkAction {
    Set { path: String, text: String },
    Remove { path: String },
    Rename { path: String, to: String },
    Delete {},
}

/// `change.undo`: takes back the last step. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeUndo {
    pub file: FileId,
}

/// `change.redo`: does the last undone step again. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeRedo {
    pub file: FileId,
}

/// `change.discard`: drops all pending changes. Can be undone. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeDiscard {
    pub file: FileId,
}

/// `change.revert`: drops one pending change. Can be undone. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeRevert {
    pub file: FileId,
    /// From the answer to `change.add` or `change.list`.
    pub seq: u64,
}

/// `change.list`: the pending changes, for the Changes drawer. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeList {
    pub file: FileId,
}

/// The answer to `change.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeListAnswer {
    /// Oldest first.
    pub changes: Vec<ChangeEntry>,
    /// There is a step to undo.
    pub undoable: bool,
    /// There is a step to redo.
    pub redoable: bool,
}

/// A pending change in the answer to `change.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeEntry {
    pub seq: u64,
    #[serde(flatten)]
    pub what: ChangeSummary,
}

/// What the Changes drawer shows of a change.
///
/// `number` is the record number when the change was added, or `null` if it was
/// not known. For an inserted record (its id has a `+`) it is the number of the
/// record of the file that it follows, or `null` at the start.
///
/// `before` and `after` are JSON texts; for `rename`, the old and the new name,
/// unescaped. A long text is cut and then ends with `…`. For `insert` and
/// `duplicate`, `id` is that of the new record. For `rename`, `path` leads to
/// the key by its old name. For `bulk`, `count` is the size of the frozen set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ChangeSummary {
    Set {
        container: ContainerPath,
        id: RecordId,
        number: Option<u64>,
        path: ValuePath,
        before: String,
        after: String,
    },
    Rename {
        container: ContainerPath,
        id: RecordId,
        number: Option<u64>,
        path: ValuePath,
        before: String,
        after: String,
    },
    Replace {
        container: ContainerPath,
        id: RecordId,
        number: Option<u64>,
        before: String,
        after: String,
    },
    Insert {
        container: ContainerPath,
        id: RecordId,
        number: Option<u64>,
        after: String,
    },
    Duplicate {
        container: ContainerPath,
        id: RecordId,
        number: Option<u64>,
        after: String,
    },
    Delete {
        container: ContainerPath,
        id: RecordId,
        number: Option<u64>,
    },
    Bulk {
        container: ContainerPath,
        action: BulkAction,
        #[serde(rename = "where")]
        scope: BulkWhere,
        count: u64,
    },
}

/// Which records a bulk change was made for: the view's spec, without the text
/// of a schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum BulkWhere {
    Filter {
        text: String,
    },
    Schema {
        show: SchemaShow,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        kind: Option<String>,
    },
}

/// `changes.export`: the pending changes as a JSON list. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangesExport {
    pub file: FileId,
}

/// The answer to `changes.export`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangesExportAnswer {
    /// The id for `GET /download/<id>`. It works once and for a short time.
    pub download: String,
}

/// `bulk.preview`: what a bulk change would do. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BulkPreview {
    pub view: ViewId,
    pub action: BulkAction,
}

/// The answer to `bulk.preview`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BulkPreviewAnswer {
    /// The number of records that the change would apply to, as far as counted.
    pub count: u64,
    /// The count is complete, so the change can be added.
    pub complete: bool,
    /// The first records that the change would apply to.
    pub samples: Vec<BulkSample>,
}

/// A record in the answer to `bulk.preview`.
///
/// `before` and `after` are the JSON text of the value at the action's path (for
/// a path with `[]`: of the outermost array), or of the whole record for
/// `delete`. A long text is cut and then ends with `…`. `null` means that there
/// is no such value: the field is missing, or it is gone after the change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BulkSample {
    pub id: RecordId,
    /// `null` when it is not known yet, and for an inserted record.
    pub number: Option<u64>,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// `save`: writes the pending changes into the file. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Save {
    pub file: FileId,
}

/// The answer to `save`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SaveAnswer {
    pub file: OpenFile,
    pub identity: Identity,
    /// One for each view of this tab on the file.
    pub anchors: Vec<Anchor>,
}

/// What a file is recognised by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Identity {
    /// In bytes.
    pub size: u64,
    /// In milliseconds since 1970, UTC.
    pub mtime: i64,
    /// SHA-256 of the start of the file, as 64 lower-case hex digits.
    pub head: String,
    /// SHA-256 of the end of the file, in the same form.
    pub tail: String,
}

/// Where a view is after a save: record ids change with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Anchor {
    pub view: ViewId,
    /// The view's container with its new id, or `null` if it no longer exists.
    pub container: Option<ContainerPath>,
    /// The new id of the record in the view's last `view.hint`, or of a
    /// neighbour if it was deleted. `null` if there is no record.
    pub anchor: Option<RecordId>,
    /// From the old ids in `keep` to the new ones. Deleted records are left out.
    #[ts(type = "Partial<Record<RecordId, RecordId>>")]
    pub ids: BTreeMap<RecordId, RecordId>,
}

/// `save.as`: writes the file with its changes to another path. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SaveAs {
    pub file: FileId,
    pub path: String,
    /// Replace the target if it exists. Absent means no: error `exists`.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub overwrite: bool,
}

/// `export`: writes the records that match the view's spec. Phase 2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Export {
    pub view: ViewId,
    /// JSONL has one record on each line, JSON is one array.
    pub format: FileKind,
    /// Absent: the answer has a download.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<String>,
    /// Replace the target if it exists. Absent means no: error `exists`.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub overwrite: bool,
}

/// The answer to `export`: the numbers with either `path` or `download`.
///
/// - `path`: the full path of the file written.
/// - `download`: the id for `GET /download/<id>`. It works once and for a short
///   time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ExportAnswer {
    /// The number of records written.
    pub records: u64,
    /// The number of broken records left out of a JSON array.
    pub skipped: u64,
    #[serde(flatten)]
    pub target: ExportTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum ExportTarget {
    Path(String),
    Download(String),
}
```

- [ ] **Step 4: Add them to the table**

**File: `crates/bigjson/src/protocol/requests.rs`**

```rust
//! The table of requests, and the envelopes of requests and answers.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::changes::{
    BulkPreview, BulkPreviewAnswer, ChangeAdd, ChangeAddAnswer, ChangeDiscard, ChangeList,
    ChangeListAnswer, ChangeRedo, ChangeRevert, ChangeUndo, ChangesExport, ChangesExportAnswer,
    Export, ExportAnswer, Save, SaveAnswer, SaveAs,
};
use super::common::Empty;
use super::fields::{
    Analyze, AnalyzeAnswer, ProfileGet, ProfileGetAnswer, SchemaInfer, SchemaInferAnswer,
};
use super::files::{
    Cancel, FileAnswer, FileClose, FileOpen, FileReload, FsComplete, FsCompleteAnswer, FsList,
    FsListAnswer, FsLocate, FsLocateAnswer, FsRecent, FsRecentAnswer, Hello, HelloAnswer, Prefs,
    PrefsGet, PrefsSet,
};
use super::views::{
    RecordGet, RecordGetAnswer, ViewClose, ViewHint, ViewOpen, ViewOpenAnswer, ViewWindow,
    ViewWindowAnswer,
};

/// A request as it travels: `{"id": 7, "op": "view.window", …}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct RequestMessage {
    /// Chosen by the page, different for each request of a connection.
    pub id: u64,
    #[serde(flatten)]
    pub request: ClientRequest,
}

/// An answer as it travels: `{"re": 7, …}`. `T` is the answer type of the
/// request with that id. A failed request gets the event `error` instead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct AnswerMessage<T> {
    /// The `id` of the request.
    pub re: u64,
    #[serde(flatten)]
    pub answer: T,
}

/// The fields of one kind of request, with its name and its type of answer.
pub trait RequestBody: Serialize + DeserializeOwned {
    /// The value of `op`.
    const OP: &'static str;
    type Answer: Serialize + DeserializeOwned;
}

/// Builds everything that depends on the list of requests from one table.
macro_rules! requests {
    ($($body:ident $op:literal => $answer:ident;)*) => {
        /// A request: its name in `op`, and its fields beside it.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
        #[serde(tag = "op")]
        pub enum ClientRequest {
            $(#[serde(rename = $op)] $body($body),)*
        }

        impl ClientRequest {
            /// The name of every request, in the order of the table.
            pub const OPS: &'static [&'static str] = &[$($op),*];
        }

        /// From the name of a request to the type of its answer. Only for
        /// TypeScript: no value of this type is ever made.
        #[derive(TS)]
        #[expect(non_snake_case, reason = "the fields have the names of the types")]
        pub struct Answers {
            $(#[ts(rename = $op)] pub $body: $answer,)*
        }

        $(impl RequestBody for $body {
            const OP: &'static str = $op;
            type Answer = $answer;
        })*
    };
}

// The order is that of the table in section 12 of the design spec.
requests! {
    Hello "hello" => HelloAnswer;
    PrefsGet "prefs.get" => Prefs;
    PrefsSet "prefs.set" => Empty;
    FsList "fs.list" => FsListAnswer;
    FsComplete "fs.complete" => FsCompleteAnswer;
    FsRecent "fs.recent" => FsRecentAnswer;
    FsLocate "fs.locate" => FsLocateAnswer;
    FileOpen "file.open" => FileAnswer;
    FileClose "file.close" => Empty;
    FileReload "file.reload" => FileAnswer;
    ViewOpen "view.open" => ViewOpenAnswer;
    ViewWindow "view.window" => ViewWindowAnswer;
    ViewHint "view.hint" => Empty;
    ViewClose "view.close" => Empty;
    RecordGet "record.get" => RecordGetAnswer;
    ProfileGet "profile.get" => ProfileGetAnswer;
    Analyze "analyze" => AnalyzeAnswer;
    Export "export" => ExportAnswer;
    Cancel "cancel" => Empty;
    ChangeAdd "change.add" => ChangeAddAnswer;
    ChangeUndo "change.undo" => Empty;
    ChangeRedo "change.redo" => Empty;
    ChangeDiscard "change.discard" => Empty;
    ChangeRevert "change.revert" => Empty;
    ChangeList "change.list" => ChangeListAnswer;
    ChangesExport "changes.export" => ChangesExportAnswer;
    BulkPreview "bulk.preview" => BulkPreviewAnswer;
    Save "save" => SaveAnswer;
    SaveAs "save.as" => FileAnswer;
    SchemaInfer "schema.infer" => SchemaInferAnswer;
}
```

**File: `crates/bigjson/src/protocol.rs`**

```rust
//! The messages between the server and the UI, as in section 12 of the design
//! spec. They are types only: the server converts between them and the types of
//! `bigjson-core`.

mod changes;
mod common;
mod fields;
mod files;
mod requests;
mod views;

pub use changes::*;
pub use common::*;
pub use fields::*;
pub use files::*;
pub use requests::*;
pub use views::*;
```

- [ ] **Step 5: Run the tests and see them pass**

```bash
cargo test --package bigjson --test protocol
```

Expected: `test result: ok. 29 passed; 0 failed`.

- [ ] **Step 6: Run all checks**

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Expected: the first prints nothing, the second ends with `Finished`, and every `test result` line of the third says `ok`.

- [ ] **Step 7: Commit**

```bash
git add crates/bigjson/src/protocol.rs crates/bigjson/src/protocol crates/bigjson/tests/protocol
git commit -m "feat: add protocol messages for changes, saving and export"
```

### Task 4: Events and error codes

**Files:**
- Modify: `crates/bigjson/src/protocol.rs` (the whole file is replaced)
- Create: `crates/bigjson/src/protocol/events.rs`
- Modify: `crates/bigjson/tests/protocol/main.rs` (the whole file is replaced)
- Test: `crates/bigjson/tests/protocol/events.rs`

**Interfaces:**
- Consumes: `Anchor`, `ViewRecord`, `WindowEnd`, `is_false` and the ids; the test helper `round_trip`.
- Produces, in `bigjson::protocol`: `enum ServerEvent` with `IndexProgress`, `ProfileReady`, `ViewCount`, `ViewRecords`, `ChangesUpdated`, `FilesUpdated`, `FileChanged`, `SaveProgress` and `Error(ErrorReport)`; `KindCount`, `FileChange`, `ErrorCode`.

- [ ] **Step 1: Write the failing tests**

The first `view.count` has the numbers of the third example of the "Transport" part, and every field that the table "Events" requires.

**File: `crates/bigjson/tests/protocol/main.rs`**

```rust
//! Every message of the protocol, read from JSON text and written back. The
//! texts are written by hand from section 12 of the design spec.

use std::collections::BTreeSet;

use bigjson::protocol::{AnswerMessage, ClientRequest, RequestBody, RequestMessage};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

mod changes;
mod events;
mod fields;
mod files;
mod views;

/// Reads the text as a `T`, and checks that the `T` is written as the same JSON.
fn round_trip<T: Serialize + DeserializeOwned>(text: &str) -> T {
    let before: Value = serde_json::from_str(text).expect("the test text is JSON");
    let message: T =
        serde_json::from_str(text).unwrap_or_else(|error| panic!("cannot read {text}: {error}"));
    let after = serde_json::to_value(&message).expect("a message can be written");
    assert_eq!(after, before);
    message
}

/// A round trip of a request message.
fn request(text: &str) -> ClientRequest {
    round_trip::<RequestMessage>(text).request
}

/// A round trip of an answer message to a request of type `R`.
fn answer<R: RequestBody>(text: &str) -> R::Answer {
    round_trip::<AnswerMessage<R::Answer>>(text).answer
}

/// Why a text is not a request message.
fn refusal(text: &str) -> String {
    serde_json::from_str::<RequestMessage>(text)
        .expect_err("this is not a request")
        .to_string()
}

fn examples() -> Vec<&'static str> {
    [
        files::REQUESTS,
        views::REQUESTS,
        fields::REQUESTS,
        changes::REQUESTS,
    ]
    .concat()
}

#[test]
fn every_request_survives_a_round_trip() {
    for text in examples() {
        request(text);
    }
}

#[test]
fn every_request_has_an_example() {
    let tested: BTreeSet<String> = examples()
        .into_iter()
        .map(|text| {
            let message: Value = serde_json::from_str(text).expect("the test text is JSON");
            message["op"].as_str().expect("`op` is text").to_owned()
        })
        .collect();
    let known: BTreeSet<String> = ClientRequest::OPS.iter().map(ToString::to_string).collect();
    assert_eq!(tested, known);
}

/// The server answers such a message with the error `bad_request`.
#[test]
fn an_unknown_request_is_refused_by_name() {
    let error = refusal(r#"{"id": 1, "op": "view.explode", "view": 3}"#);
    assert!(error.contains("view.explode"), "{error}");
}

#[test]
fn a_missing_field_is_refused_by_name() {
    let error = refusal(r#"{"id": 1, "op": "fs.list", "path": "/data"}"#);
    assert!(error.contains("`all`"), "{error}");
}
```

**File: `crates/bigjson/tests/protocol/events.rs`**

```rust
//! The events, and the error codes.

use bigjson::protocol::{ErrorCode, ServerEvent};

use crate::round_trip;

/// The table "Events" in section 12 of the design spec: each event with and
/// without its optional fields.
const EVENTS: &[&str] = &[
    r#"{"ev": "index.progress", "file": 1, "container": ["0", "items"], "bytes": 4096,
        "records": 51, "done": false}"#,
    r#"{"ev": "profile.ready", "file": 1, "container": []}"#,
    // The numbers of the third example of the "Transport" part, with every field
    // that the table requires.
    r#"{"ev": "view.count", "view": 3, "matched": 812, "checked": 90000, "done": false,
        "total": null, "share": 0.25, "skipped": 0, "broken": 0, "elapsed": 1200,
        "ticks": [0, 800, 12]}"#,
    r#"{"ev": "view.count", "view": 3, "matched": 812, "checked": 90000, "done": false,
        "total": 100000, "share": 0.9, "cancelled": true, "skipped": 2, "broken": 5,
        "elapsed": 1200, "ticks": [], "kinds": [{"kind": "user.email · format", "count": 9},
                                                {"kind": null, "count": 3}]}"#,
    r#"{"ev": "view.count", "view": 3, "matched": 0, "checked": 0, "done": false,
        "total": null, "share": 0.0, "skipped": 0, "broken": 0, "elapsed": 0, "ticks": [],
        "kinds": []}"#,
    r#"{"ev": "view.records", "view": 3, "re": 7, "end": null, "checked": 51300, "rev": 12,
        "records": [{"id": "0", "at": 0, "number": 1, "bytes": 2, "valid": true, "text": "{}"}]}"#,
    r#"{"ev": "view.records", "view": 3, "re": 7, "end": "end", "checked": 51300, "rev": 12,
        "records": [], "syntaxError": {"offset": 90, "reason": "unexpected end", "context": ""}}"#,
    r#"{"ev": "changes.updated", "file": 1, "count": 2, "rev": 13, "touched": ["0", "0+1"],
        "undoable": true, "redoable": false}"#,
    r#"{"ev": "changes.updated", "file": 1, "count": 0, "rev": 14, "touched": null,
        "undoable": false, "redoable": true}"#,
    r#"{"ev": "files.updated", "files": []}"#,
    r#"{"ev": "files.updated", "files": [{"id": 1, "path": "/data/a.jsonl", "name": "a.jsonl",
        "kind": "jsonl", "size": 52, "pending": 0, "records": null}]}"#,
    r#"{"ev": "file.changed", "file": 1, "what": "grown", "added": 20, "canSaveAs": true}"#,
    r#"{"ev": "file.changed", "file": 1, "what": "changed", "canSaveAs": false}"#,
    r#"{"ev": "file.changed", "file": 1, "what": "gone", "canSaveAs": true}"#,
    r#"{"ev": "save.progress", "file": 1, "written": 10, "total": 60, "done": false}"#,
    r#"{"ev": "save.progress", "file": 1, "written": 60, "total": 60, "done": true,
        "anchors": [{"view": 3, "container": [], "anchor": "12", "ids": {"9": "12"}}]}"#,
    r#"{"ev": "error", "code": "internal", "message": "Something went wrong."}"#,
    r#"{"ev": "error", "re": 7, "code": "not_found", "message": "No file at `/a`", "view": 3,
        "file": 1}"#,
];

/// The name of an event. A new event makes this fail to compile: add it here, to
/// the texts above and to the list below.
fn name(event: &ServerEvent) -> &'static str {
    match event {
        ServerEvent::IndexProgress(_) => "index.progress",
        ServerEvent::ProfileReady(_) => "profile.ready",
        ServerEvent::ViewCount(_) => "view.count",
        ServerEvent::ViewRecords(_) => "view.records",
        ServerEvent::ChangesUpdated(_) => "changes.updated",
        ServerEvent::FilesUpdated(_) => "files.updated",
        ServerEvent::FileChanged(_) => "file.changed",
        ServerEvent::SaveProgress(_) => "save.progress",
        ServerEvent::Error(_) => "error",
    }
}

#[test]
fn every_event_survives_a_round_trip() {
    let mut names: Vec<&str> = EVENTS
        .iter()
        .map(|text| name(&round_trip::<ServerEvent>(text)))
        .collect();
    names.dedup();
    assert_eq!(
        names,
        [
            "index.progress",
            "profile.ready",
            "view.count",
            "view.records",
            "changes.updated",
            "files.updated",
            "file.changed",
            "save.progress",
            "error",
        ]
    );
}

/// The codes in section 17 of the design spec, and `cancelled` from section 12.
#[test]
fn the_error_codes_are_those_of_the_spec() {
    let codes = r#"["not_found", "no_permission", "is_folder", "encoding", "bad_id",
        "container_gone", "filter", "regex", "schema", "schema_ref", "counting", "too_large",
        "changed", "no_space", "cannot_replace", "locked", "write_failed", "exists", "upload",
        "internal", "outside_root", "read_only", "saving", "bad_request", "not_open", "read_failed",
        "cancelled"]"#;
    round_trip::<Vec<ErrorCode>>(codes);
}
```

- [ ] **Step 2: Run them and see them fail**

```bash
cargo test --package bigjson --test protocol
```

Expected: it does not compile, because the types do not exist:

```text
error[E0432]: unresolved imports `bigjson::protocol::ErrorCode`, `bigjson::protocol::ServerEvent`
error: could not compile `bigjson` (test "protocol") due to 1 previous error
```

- [ ] **Step 3: Write the events**

**File: `crates/bigjson/src/protocol/events.rs`**

```rust
//! What the server sends by itself, and the error codes.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::changes::Anchor;
use super::common::{ContainerPath, FileId, RecordId, ViewId, is_false};
use super::files::OpenFile;
use super::views::{DocumentError, ViewRecord, WindowEnd};

/// A message that the server sends by itself: `{"ev": "view.count", …}`.
///
/// `view.records` and `error` can have a `re` too, so a reader looks for `ev`
/// first. Only a message without `ev` is an answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "ev")]
pub enum ServerEvent {
    #[serde(rename = "index.progress")]
    IndexProgress(IndexProgress),
    #[serde(rename = "profile.ready")]
    ProfileReady(ProfileReady),
    #[serde(rename = "view.count")]
    ViewCount(ViewCount),
    #[serde(rename = "view.records")]
    ViewRecords(ViewRecords),
    #[serde(rename = "changes.updated")]
    ChangesUpdated(ChangesUpdated),
    #[serde(rename = "files.updated")]
    FilesUpdated(FilesUpdated),
    #[serde(rename = "file.changed")]
    FileChanged(FileChanged),
    #[serde(rename = "save.progress")]
    SaveProgress(SaveProgress),
    #[serde(rename = "error")]
    Error(ErrorReport),
}

/// `index.progress`: how far a container is indexed. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct IndexProgress {
    pub file: FileId,
    pub container: ContainerPath,
    /// The bytes of the container indexed so far. With `done: true` it is the size
    /// of the container, so the `end` of the view is its `start` plus `bytes`.
    pub bytes: u64,
    /// The records found so far.
    pub records: u64,
    pub done: bool,
}

/// `profile.ready`: `profile.get` has a first or a better answer. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ProfileReady {
    pub file: FileId,
    pub container: ContainerPath,
}

/// `view.count`: how many records match, as far as counted. Phase 2; `kinds`
/// from phase 4.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ViewCount {
    pub view: ViewId,
    pub matched: u64,
    /// The records tested so far.
    pub checked: u64,
    /// The records in the container. `null` until known.
    pub total: Option<u64>,
    /// The part of the container's bytes that is done, from 0 to 1.
    pub share: f64,
    pub done: bool,
    /// The count was stopped with `cancel`. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub cancelled: bool,
    /// The records that were too large to test.
    pub skipped: u64,
    /// The matches that are broken records.
    pub broken: u64,
    /// The time spent, in milliseconds.
    pub elapsed: u64,
    /// The matches in each of the equal parts of the container's bytes.
    pub ticks: Vec<u64>,
    /// The records with each kind of violation, most frequent first. Only in a
    /// schema check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kinds: Option<Vec<KindCount>>,
}

/// A kind of violation and the number of records that have it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct KindCount {
    /// Such as `user.email · format`. `null` for "other kinds": all that are not
    /// counted separately.
    pub kind: Option<String>,
    pub count: u64,
}

/// `view.records`: the next records of a window whose answer had the end
/// `pending`. They continue where the last answer stopped. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ViewRecords {
    pub view: ViewId,
    /// The `id` of the `view.window`.
    pub re: u64,
    /// In file order, also when `dir` was -1.
    pub records: Vec<ViewRecord>,
    /// `pending`: still more events follow.
    pub end: Option<WindowEnd>,
    /// How many records were tested for this window, in all.
    pub checked: u64,
    /// The change state of the file that the records show.
    pub rev: u64,
    /// The syntax error that ended the container. There exactly when `end` is
    /// `end`, `dir` is 1 and such an error is the reason, also without records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub syntax_error: Option<DocumentError>,
}

/// `changes.updated`: the pending changes of a file are different now. Sent to
/// all tabs. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangesUpdated {
    pub file: FileId,
    /// The number of pending changes.
    pub count: u64,
    /// The new change state of the file.
    pub rev: u64,
    /// The records that may look different, or `null` for "any record".
    pub touched: Option<Vec<RecordId>>,
    /// There is a step to undo.
    pub undoable: bool,
    /// There is a step to redo.
    pub redoable: bool,
}

/// `files.updated`: a file was opened, closed, reloaded, or saved under another
/// name. Sent to all tabs, because they share the open files. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FilesUpdated {
    /// All open files, as in the answer to `hello`.
    pub files: Vec<OpenFile>,
}

/// `file.changed`: another program changed the file on disk. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileChanged {
    pub file: FileId,
    pub what: FileChange,
    /// The number of records added, for `grown`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub added: Option<u64>,
    /// The original bytes can still be read, so Save as is possible.
    pub can_save_as: bool,
}

/// What happened to a file on disk.
///
/// - `grown`: records were added at the end.
/// - `changed`: it is not the same file any more.
/// - `gone`: there is no file at the path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FileChange {
    Grown,
    Changed,
    Gone,
}

/// `save.progress`: how far a save is. Sent to all tabs. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SaveProgress {
    pub file: FileId,
    /// Bytes written.
    pub written: u64,
    /// Bytes to write in all; may be an estimate.
    pub total: u64,
    pub done: bool,
    /// One for each view of the receiving tab on the file. Only with `done`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub anchors: Option<Vec<Anchor>>,
}

/// `error`: a request failed, or something went wrong by itself. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ErrorReport {
    /// The `id` of the request that failed. Absent when no request did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub re: Option<u64>,
    pub code: ErrorCode,
    /// A sentence for the user.
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub view: Option<ViewId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file: Option<FileId>,
}

/// The codes of section 17 of the design spec, and `cancelled` of section 12.
///
/// - `not_found`: there is no file at the path.
/// - `no_permission`: the file may not be read.
/// - `is_folder`: `file.open` was given a folder.
/// - `encoding`: the file is not UTF-8.
/// - `bad_id`: the record is no longer there.
/// - `container_gone`: the container was replaced or deleted.
/// - `filter`: the filter does not parse.
/// - `regex`: the filter has a regular expression that is not supported.
/// - `schema`: the schema does not parse.
/// - `schema_ref`: the schema refers to something outside itself.
/// - `counting`: a bulk change came before the count was complete.
/// - `too_large`: the record is too large to edit, duplicate or copy.
/// - `changed`: the file changed on disk, so it is not saved.
/// - `no_space`: there is not enough free space to save.
/// - `cannot_replace`: the file has several hard links, or its folder accepts no
///   new file.
/// - `locked`: another program holds the file.
/// - `write_failed`: writing failed midway. The file is unchanged.
/// - `exists`: the target of an export or of Save as exists.
/// - `upload`: an upload failed.
/// - `internal`: something went wrong inside bigjson.
/// - `outside_root`: the path is outside the folders given with `--root`.
/// - `read_only`: bigjson was started with `--read-only`.
/// - `saving`: the file is being saved.
/// - `bad_request`: the message cannot be read, its `op` is not known, or a field
///   is missing or has the wrong type. A fault of the page, not of the user. If
///   the message had no readable `id`, the event has no `re`.
/// - `not_open`: the file or view that the request names is not open.
/// - `read_failed`: the system reported an error while a file was read. The
///   message has the system's reason.
/// - `cancelled`: the request was stopped with `cancel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    NotFound,
    NoPermission,
    IsFolder,
    Encoding,
    BadId,
    ContainerGone,
    Filter,
    Regex,
    Schema,
    SchemaRef,
    Counting,
    TooLarge,
    Changed,
    NoSpace,
    CannotReplace,
    Locked,
    WriteFailed,
    Exists,
    Upload,
    Internal,
    OutsideRoot,
    ReadOnly,
    Saving,
    BadRequest,
    NotOpen,
    ReadFailed,
    Cancelled,
}
```

The doc comment below names the command `cargo protocol-types`. Task 5 adds it.

**File: `crates/bigjson/src/protocol.rs`**

```rust
//! The messages between the server and the UI, as in section 12 of the design
//! spec. They are types only: the server converts between them and the types of
//! `bigjson-core`.
//!
//! The TypeScript types in `web/src/protocol/` are generated from these types,
//! doc comments included. After a change here, run `cargo protocol-types`.

mod changes;
mod common;
mod events;
mod fields;
mod files;
mod requests;
mod views;

pub use changes::*;
pub use common::*;
pub use events::*;
pub use fields::*;
pub use files::*;
pub use requests::*;
pub use views::*;
```

- [ ] **Step 4: Run the tests and see them pass**

```bash
cargo test --package bigjson --test protocol
```

Expected: `test result: ok. 31 passed; 0 failed`.

- [ ] **Step 5: Run all checks**

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Expected: the first prints nothing, the second ends with `Finished`, and every `test result` line of the third says `ok`.

- [ ] **Step 6: Commit**

```bash
git add crates/bigjson/src/protocol.rs crates/bigjson/src/protocol crates/bigjson/tests/protocol
git commit -m "feat: add protocol events and error codes"
```

### Task 5: Generate the TypeScript types

**Files:**
- Modify: `.cargo/config.toml` (the whole file is replaced: a new alias, and a new comment)
- Create: `web/src/protocol/index.ts` (generated, committed)
- Test: `crates/bigjson/tests/protocol_typescript.rs`

**Interfaces:**
- Consumes: `RequestMessage`, `ClientRequest`, `AnswerMessage`, `Answers`, `Empty`, `ServerEvent`. Every other type is found through these.
- Produces:
  - `cargo protocol-types`, which writes `web/src/protocol/` and removes everything else in that folder
  - the stale check for CI: `cargo test --package bigjson --test protocol_typescript`. It is also part of `cargo test --workspace`.
  - `web/src/protocol/index.ts`, which exports one TypeScript type for each protocol type, under the same name

- [ ] **Step 1: Write the test and the writer**

Both are in one file, so that they cannot disagree about what is wanted. The writer is an ignored test: a normal `cargo test` never writes into `web/`. The types are sorted by name, so the order of tests has no influence.

**File: `crates/bigjson/tests/protocol_typescript.rs`**

```rust
//! The TypeScript types in `web/src/protocol/` are generated from the Rust
//! protocol types. `cargo protocol-types` writes them. The test here fails when
//! they are out of date.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use bigjson::protocol::{
    AnswerMessage, Answers, ClientRequest, Empty, RequestMessage, ServerEvent,
};
use ts_rs::{Config, TS, TypeVisitor};

const NOTE: &str = "// Generated from the Rust types in crates/bigjson/src/protocol/.\n\
                    // Do not edit. To write this file again: cargo protocol-types\n";

/// Collects the declaration of every type that is visited, and of the types it
/// uses, sorted by name.
struct Declarations<'a> {
    config: &'a Config,
    found: BTreeMap<String, String>,
}

impl TypeVisitor for Declarations<'_> {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        // A built-in type such as `string` has no path, and nothing to declare.
        if T::output_path().is_none() {
            return;
        }
        let name = T::ident(self.config);
        if self.found.contains_key(&name) {
            return;
        }
        let docs = T::docs().unwrap_or_default();
        let declaration = format!("{docs}export {}\n", T::decl(self.config));
        self.found.insert(name, declaration);
        T::visit_dependencies(self);
    }
}

/// Everything that belongs into the folder: file name to content.
fn wanted(config: &Config) -> BTreeMap<String, String> {
    let mut types = Declarations {
        config,
        found: BTreeMap::new(),
    };
    types.visit::<RequestMessage>();
    types.visit::<ClientRequest>();
    types.visit::<AnswerMessage<Empty>>();
    types.visit::<Answers>();
    types.visit::<ServerEvent>();
    let declarations: Vec<String> = types.found.into_values().collect();
    let text = format!("{NOTE}\n{}", declarations.join("\n"));
    BTreeMap::from([("index.ts".to_owned(), text)])
}

/// Everything that is in the folder now. A missing folder is an empty one.
fn present(folder: &Path) -> BTreeMap<String, String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return BTreeMap::new();
    };
    entries
        .map(|entry| {
            let path = entry.expect("the folder can be read").path();
            let name = path.file_name().expect("an entry has a name");
            let bytes = fs::read(&path).expect("the folder holds only files");
            (
                name.to_string_lossy().into_owned(),
                String::from_utf8_lossy(&bytes).into_owned(),
            )
        })
        .collect()
}

/// The settings are in `.cargo/config.toml`, so they are only there when cargo
/// is started inside the repository.
fn config() -> Config {
    let config = Config::from_env();
    assert!(
        config.out_dir().is_absolute() && config.large_int() == "number",
        "TS_RS_EXPORT_DIR and TS_RS_LARGE_INT are not set: run cargo inside the repository"
    );
    config
}

#[test]
fn typescript_types_are_up_to_date() {
    let config = config();
    let (wanted, present) = (wanted(&config), present(config.out_dir()));
    let stale: BTreeSet<&String> = wanted
        .keys()
        .chain(present.keys())
        .filter(|name| wanted.get(*name) != present.get(*name))
        .collect();
    assert!(
        stale.is_empty(),
        "out of date in web/src/protocol/: {stale:?}. Run `cargo protocol-types` and commit the result"
    );
}

#[test]
#[ignore = "writes files: run it with `cargo protocol-types`"]
fn write_typescript_types() {
    let config = config();
    let folder = config.out_dir();
    let wanted = wanted(&config);
    fs::create_dir_all(folder).expect("the folder can be created");
    for name in present(folder).keys() {
        if !wanted.contains_key(name) {
            fs::remove_file(folder.join(name)).expect("an old file can be removed");
        }
    }
    for (name, text) in &wanted {
        fs::write(folder.join(name), text).expect("a file can be written");
    }
}
```

- [ ] **Step 2: Run the check and see it fail**

```bash
cargo test --package bigjson --test protocol_typescript
```

Expected: it fails, because nothing has been generated:

```text
test typescript_types_are_up_to_date ... FAILED
out of date in web/src/protocol/: {"index.ts"}. Run `cargo protocol-types` and commit the result
```

- [ ] **Step 3: Add the command**

**File: `.cargo/config.toml`**

```toml
[alias]
xtask = "run --package xtask --release --"
# Writes the TypeScript protocol types from the Rust types.
protocol-types = "test --package bigjson --test protocol_typescript -- --ignored"

[env]
# Where the generated TypeScript protocol types are. `cargo protocol-types` writes
# them, and `cargo test` checks that they are up to date.
TS_RS_EXPORT_DIR = { value = "web/src/protocol", relative = true }
# Sizes and offsets are below 2^53, so they are plain numbers in TypeScript.
TS_RS_LARGE_INT = "number"
```

- [ ] **Step 4: Generate the types**

```bash
cargo protocol-types
```

Expected: `test write_typescript_types ... ok`. The file `web/src/protocol/index.ts` exists. It starts with these lines:

```text
// Generated from the Rust types in crates/bigjson/src/protocol/.
// Do not edit. To write this file again: cargo protocol-types
```

- [ ] **Step 5: Run the check and see it pass**

```bash
cargo test --package bigjson --test protocol_typescript
```

Expected: `test result: ok. 1 passed; 0 failed; 1 ignored`.

- [ ] **Step 6: See the check catch a file that does not belong there**

```bash
echo "export type Old = string;" > web/src/protocol/Old.ts
cargo test --package bigjson --test protocol_typescript
```

Expected: it fails and names the file:

```text
test typescript_types_are_up_to_date ... FAILED
out of date in web/src/protocol/: {"Old.ts"}. Run `cargo protocol-types` and commit the result
```

```bash
cargo protocol-types
cargo test --package bigjson --test protocol_typescript
```

Expected: both pass, and `web/src/protocol/Old.ts` is gone.

- [ ] **Step 7: Run all checks**

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Expected: the first prints nothing, the second ends with `Finished`, and every `test result` line of the third says `ok`.

- [ ] **Step 8: Commit**

```bash
git add .cargo/config.toml crates/bigjson/tests/protocol_typescript.rs web/src/protocol
git commit -m "feat: generate the TypeScript protocol types"
```

### Task 6: Check what the types promise to TypeScript

**Files:**
- Test: `crates/bigjson/tests/typescript/usage.ts`, `crates/bigjson/tests/typescript/tsconfig.json`

**Interfaces:**
- Consumes: `web/src/protocol/index.ts`.
- Produces: the pattern for the client in `web/`. `Op`, `Fields<O>`, `Answers[O]`, `EventName` and `EventOf<E>` follow from the generated types, so `web/` needs no list of names. The part that builds `web/` writes these few helper types there.

There is nothing to see fail first: the types exist already. The lines with `@ts-expect-error` are the failing cases. The compiler reports each one that is not an error.

- [ ] **Step 1: Write the check**

**File: `crates/bigjson/tests/typescript/tsconfig.json`**

```json
{
  "compilerOptions": {
    "target": "es2023",
    "lib": ["es2023"],
    "module": "esnext",
    "moduleResolution": "bundler",
    "types": [],
    "strict": true,
    "exactOptionalPropertyTypes": true,
    "noUncheckedIndexedAccess": true,
    "verbatimModuleSyntax": true,
    "noEmit": true
  },
  "files": ["usage.ts"]
}
```

**File: `crates/bigjson/tests/typescript/usage.ts`**

```ts
// Checks what the generated protocol types promise to the UI. This file is only
// compiled, never run. A line after `@ts-expect-error` must be an error: if it
// is none, the compiler complains about the comment.
import type {
  AnswerMessage,
  Answers,
  ClientRequest,
  FileId,
  HelloAnswer,
  RequestMessage,
  ServerEvent,
  ViewCount,
  ViewWindowAnswer,
} from '../../../../web/src/protocol/index.ts';

// ---- What a client can build from the types, without a list of names.

type Op = ClientRequest['op'];
// `T extends unknown` keeps the members of a union apart, which `Omit` alone does not.
type WithoutOp<T> = T extends unknown ? Omit<T, 'op'> : never;
type Fields<O extends Op> = WithoutOp<Extract<ClientRequest, { op: O }>>;
type EventName = ServerEvent['ev'];
type EventOf<E extends EventName> = Extract<ServerEvent, { ev: E }>;
type ServerMessage = ServerEvent | AnswerMessage<Answers[Op]>;

declare function call<O extends Op>(op: O, fields: Fields<O>): Promise<Answers[O]>;
declare function on<E extends EventName>(ev: E, run: (event: EventOf<E>) => void): void;
declare function send(message: RequestMessage): void;

// Every request has an answer, and every answer a request.
type Same<A, B> = [A] extends [B] ? ([B] extends [A] ? true : false) : false;
export const everyRequestHasAnAnswer: Same<Op, keyof Answers> = true;

// ---- Requests.

send({ id: 7, op: 'view.window', view: 3, from: { id: '8421376' }, dir: 1, count: 200, inclusive: true });
send({ id: 8, op: 'hello' });
send({ id: 9, op: 'prefs.set', key: 'theme', value: 'dark' });

// @ts-expect-error `view` is missing
send({ id: 1, op: 'view.close' });
// @ts-expect-error `file` belongs to another request
send({ id: 1, op: 'view.close', view: 3, file: 1 });
// @ts-expect-error there is no such request
send({ id: 1, op: 'view.explode', view: 3 });
// @ts-expect-error `dir` is 1 or -1
send({ id: 1, op: 'view.window', view: 3, from: { id: '0' }, dir: 0, count: 9, inclusive: true });
// @ts-expect-error `inclusive` is missing
send({ id: 1, op: 'view.window', view: 3, from: { id: '0' }, dir: 1, count: 9 });
// @ts-expect-error a record id is text
send({ id: 1, op: 'record.get', file: 1, container: [], record: 0 });
// @ts-expect-error `spec` may be null, but not absent
send({ id: 1, op: 'view.open', file: 1, container: [] });
// @ts-expect-error the theme is not a flag
send({ id: 1, op: 'prefs.set', key: 'theme', value: true });

// ---- Answers.

export async function answers(): Promise<void> {
  const hello: HelloAnswer = await call('hello', {});
  const size: number | undefined = hello.files[0]?.size;
  const window: ViewWindowAnswer = await call('view.window', {
    view: 3, from: { fraction: 0.5 }, dir: -1, count: 9, inclusive: false, whole: true,
  });
  const id: string | undefined = window.records[0]?.id;

  const fault: number | undefined = window.syntaxError?.offset;
  // @ts-expect-error the size of a record may be `null`
  const bytes: number | undefined = window.records[0]?.bytes;

  // @ts-expect-error the answer to `prefs.get` is not that to `hello`
  const wrong: HelloAnswer = await call('prefs.get', {});
  // @ts-expect-error an answer without fields has no `version`
  (await call('view.close', { view: 3 })).version;
  // @ts-expect-error `view.close` needs `view`
  await call('view.close', { file: 1 });
  await call('prefs.set', { key: 'wrap', value: true });
  // @ts-expect-error the theme is not a flag
  await call('prefs.set', { key: 'theme', value: true });

  const record = await call('record.get', { file: 1, container: [], record: '0' });
  const facts: [number, boolean | null] = [record.bytes, record.valid];
  if ('text' in record) record.text.slice(0, 1);
  else record.outline.parts.map((part) => (typeof part === 'string' ? part : part.path));

  void [size, id, fault, bytes, wrong, facts, window.records[0]?.at.toFixed()];
}

// ---- Events, and telling them from answers.

on('view.count', (event) => {
  const count: ViewCount = event;
  // @ts-expect-error `share` is a field of `view.count`, `file` is not
  void [count.share, event.file];
});
on('files.updated', (event) => event.files.map((file) => file.name));
// @ts-expect-error there is no such event
on('view.explode', () => {});

export function receive(message: ServerMessage): number | FileId | undefined {
  if (!('ev' in message)) return message.re;
  if (message.ev === 'error') return message.re;
  if (message.ev === 'view.records') return message.records.length;
  return message.ev === 'file.changed' ? message.file : undefined;
}
```

- [ ] **Step 2: Compile it**

```bash
npx -y -p typescript@7.1.2 tsc -p crates/bigjson/tests/typescript
```

Expected: no output, exit code 0.

- [ ] **Step 3: See that the check can fail**

Take away the first `@ts-expect-error` line, compile, and put it back:

```bash
node -e "const fs=require('fs');const f='crates/bigjson/tests/typescript/usage.ts';fs.writeFileSync(f,fs.readFileSync(f,'utf8').replace(/.*is missing.*\n/,''))"
npx -y -p typescript@7.1.2 tsc -p crates/bigjson/tests/typescript
```

Expected: an error for the request `view.close` without `view`:

```text
crates/bigjson/tests/typescript/usage.ts(40,6): error TS2345: Argument of type '{ id: number; op: "view.close"; }' is not assignable to parameter of type 'RequestMessage'.
```

Write the file of Step 1 again and compile once more. Expected: no output.

- [ ] **Step 4: Commit**

```bash
git add crates/bigjson/tests/typescript
git commit -m "test: check the TypeScript protocol types"
```

## Decisions made in this part

Added after review; the spec is corrected to match:

- **`at`** in a record of a window: its offset in the file as it was opened. The scrollbar uses it, so the UI never reads a number out of an id.
- **`bytes`, `cut`, `valid` and `reason`** in the answer to `record.get`. Opening a large record is what checks it, so the answer can say that it is broken, or that its text is only the start.
- **The error codes `bad_request` and `not_open`**, for a message that cannot be read and for a file or view that is not open.
- **The event `files.updated`**, so that every tab knows the open files.
- **`bytes` of a record in a window may be `null`**, while the index has not reached the end of the record.
- **`syntaxError`** in the answer to `view.window` and in `view.records`: `offset`, `reason` and `context`, for the error row at the end of a broken document. Its type is called `DocumentError`, because `SyntaxError` is a global of JavaScript.
- **`whole`** in the answer to `profile.get`: the sample holds every record, so its shares are exact.
- **The error code `read_failed`**, for an error of the system while a file is read.
- **Two doc comments** say when `end` of a view is `null`, and how `index.progress` gives the end of a container.

Two points where the design spec did not agree with itself; it is corrected to match:

- **`record.get`: the field `id` is called `record`.** The table gave this request a field `id` for the record. The request's own number is also called `id`, in the same JSON object. Both cannot be there. The envelope keeps the name, because all requests use it.
- **`view.count`: the fields of the table are required.** The third example of the "Transport" part left out `total`, `share`, `skipped`, `broken`, `elapsed` and `ticks`. The table marks only `cancelled` and `kinds` as optional. The table wins, and the test holds the example with all required fields.

Form:

- File ids, view ids, `seq` and `rev` are numbers. Each kind of id has its own Rust type, so that they cannot be mixed up. In TypeScript they are aliases.
- Times (`mtime`) are whole milliseconds since 1970, as `File.lastModified` in a browser. `elapsed` is in milliseconds. Shares are numbers from 0 to 1. Hashes are lower-case hex text.
- A field that the spec describes with "or `null`" is always there. A field marked `?` is left out when it is empty. A flag marked `?` is left out when it is `false`.
- In a request, a field that may be `null` must still be there (`spec`, `anchor`, `after`): an absent `after` would otherwise insert at the start. Fields that a type does not know are ignored.
- The TypeScript types are one file. It needs no imports, and no old file can stay behind.
- The Rust types are called `ClientRequest`, `ServerEvent` and `ErrorReport`, because `Request`, `Event` and `ErrorEvent` are types that every browser page already has. A forgotten import would silently mean the wrong one.

Shapes that the spec names without giving them:

- **`limits`** of `hello` holds what the UI must know to form a request or to disable a control: `windowRecords`, `openWhole`, `copy`, `rawEdit`, `duplicate`, `keepIds`, `hash` (how many bytes `head` and `tail` cover) and `message`.
- **Preferences:** `theme` (`null` until chosen), `wrap`, `colours`, `depth` (`null` is "All"), `stripFolded`, `history` (a list of `text` and `starred`). `prefs.set` takes one of these names as `key`; its `value` must have the type of that preference. Recent files come only from `fs.recent`.
- **`fs.list`:** an empty `path` means the folder bigjson was started in, because the UI knows no path at first. `kind` is `file` or `folder`. `size` and `mtime` may be `null`, also in `fs.recent`.
- **`records`** of a file or a view is `null` until the index is complete. `end` of a view is `null` until known. `bytes` of `index.progress` counts from the start of the container, so with `done` it gives the end.
- **Record in a window:** always there are `id`, `at`, `number`, `bytes`, `valid` and `text`. All other fields are absent when they have nothing to say.
- **`path`** of a violation and the entries of `changed` are lists of keys and positions, so that the UI can find the line. The UI writes the path text itself.
- **`anchor`** in `view.hint` and in `anchors` is a record id, or `null` when there is no record. An absent `keep` leaves the earlier list; an empty one clears it.
- **`record.get`** answers with exactly one of `text` and `outline`, beside its other fields. `children` of a stub is `null` for a text value.
- **Profile:** a field has `path`, `inArray`, `presence`, `types`, `top`, and if they apply `numbers` and `format`. These are the parts of the field card. Top values are JSON text, and `min`, `median`, `p95` and `max` are the texts of numbers as they are written in the file, so that no digit is lost. A member has `id`, `key`, `type` and `children`. A suggestion has `group`, `text`, `share` and `field`.
- **`analyze`:** the token types are those of the preview's lexer, `error` included. The completion kinds are those of the Conditions reference, section 13.3. `error` is `null` when there is none.
- **`change.list`:** each kind of change has its own set of fields. `where` of a bulk change is `{mode: "filter", text}` or `{mode: "schema", show, kind?}`, without the text of the schema. For an inserted record, `number` is that of the record it follows, because the drawer says "New record after N". `undoable` and `redoable` are flags.
- **`bulk.preview`:** `before` and `after` are JSON text, or `null` when there is no such value.
- **`download`** is the id in `GET /download/<id>`, not a URL.
- **`identity`** is `size`, `mtime`, `head` and `tail`. **`ids`** of an anchor is an object from old to new ids; deleted records are left out.
- **`kinds`** of `view.count` is a list of `kind` and `count`. The entry with the kind `null` is "other kinds".

## Checked

All tasks were carried out in order, from this document, in an empty copy of the workspace: each run step gave the result written here. Then, on the finished workspace:

| Command | Result |
|---|---|
| `cargo fmt --all --check` | no output |
| `cargo clippy --workspace --all-targets -- -D warnings` | no warning |
| `cargo test --workspace` | 33 tests pass, 1 is ignored (the writer) |
| `cargo protocol-types`, twice | the two results are the same |
| the stale check after a type was changed, added, or removed | fails in each case, and passes after `cargo protocol-types` |
| `npx -y -p typescript@7.1.2 tsc --noEmit --strict web/src/protocol/index.ts` | no error |
| `npx -y -p typescript@7.1.2 tsc -p crates/bigjson/tests/typescript` | no error |

Not checked: Linux and Windows. Nothing in the generated text depends on the system, and `.gitattributes` keeps its line ends.

## Left open for later phases

- Phase 2: no message carries the texts that the UI must mark in the records (UI reference, section 4, "Wrap and colours").
- Phase 2: the filter history is stored as one whole list with `prefs.set`, so two tabs can overwrite each other's entries.
- Phase 3: in `change.list`, only the `+` in its id tells an inserted record from a record of the file.
- Phase 3: there is no error code for a new key that the object already has.
- Phase 1, package 1d, which writes the conversion: a check that every error code in `bigjson_core::error::ErrorCode::ALL` has a code of the protocol.
