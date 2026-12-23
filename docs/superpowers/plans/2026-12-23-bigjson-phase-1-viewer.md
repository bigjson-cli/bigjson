# bigjson phase 1: Viewer — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Release 0.1, the read-only viewer: start bigjson with `npx`, open JSON and JSONL files of any size, scroll, fold, zoom, go to a place, see the field list, and switch theme, wrap and colours.

**Architecture:** `bigjson-core` answers where records lie and what they say. `crates/bigjson` is a local server that keeps the open files and speaks the protocol of design spec, section 12, over one WebSocket for each browser tab. `web/` is the UI of the approved preview, ported to TypeScript, on top of a window cache; `npm/` brings the program to the user.

**Tech Stack:** Rust 1.96.0 (edition 2024) with axum 0.8.9, tokio 1.55.0, clap 4.6.10, rayon 1.12.0, notify 9.0.1, rust-embed 8.14.0, directories 6.0.0, open 5.4.5, sha2 0.11.3, proptest 1.12.0, criterion 0.8.2. TypeScript 7.1.2, Vite 8.4.5, Vitest 5.1.2, happy-dom 21.0.4, Biome 2.6.12, @playwright/test 1.66.1. Node 24 in CI.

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

## How to read this plan

This plan holds no production code: code written before its neighbours compile is guesswork, and checking it here would mean building the product twice. Instead it fixes what crosses the border between two packages, and names every test with its input and its result.

- **You are one session with one package.** Read "Global Constraints", "Rules for every package", "Seams" and your own section. The other sections are for your neighbours.
- **First you write your own task list** (see "Rules for every package"), then you work through it test-first.
- **Your work ends in a pull request.** A separate session, always on Opus, reviews it. The owner merges. No session merges.
- "Spec" is `docs/superpowers/specs/2026-12-23-bigjson-design.md`. "UI reference" and "Conditions reference" are the two documents beside it. "Part 1" to "part 5" are the files `docs/superpowers/plans/2026-12-23-bigjson-phase-0-part-<n>-*.md`.

## Map

| Package | Files it owns | Needs on `main` | Model | Branch |
|---|---|---|---|---|
| **1a** Bytes and lines | `crates/bigjson-core/`: `src/source.rs`, `src/jsonl.rs`, `src/jsonl/`, `benches/index.rs` | phase 0 | Opus: the index is built by several threads at once, and one wrong offset breaks every later feature | `claude/p1-1a-lines` |
| **1b** JSON and documents | `crates/bigjson-core/`: `src/scan.rs`, `src/scan/`, `src/doc.rs`, `src/doc/` | phase 0 | Opus: the scanner must accept exactly the JSON of the standard, without using the call stack for nesting | `claude/p1-1b-json` |
| **1c** Formats and profile | `crates/bigjson-core/`: `src/formats.rs`, `src/profile.rs`, `src/profile/` | 1a, 1b | Sonnet | `claude/p1-1c-profile` |
| **1d** Server | `crates/bigjson/`: `src/main.rs`, `src/server.rs`, `src/server/`, `src/session.rs`, `src/session/`, `src/files.rs`, `src/files/`, `src/assets.rs`, one dependency in the root `Cargo.toml`; `.github/workflows/ci.yml` | 1a, 1b, 1e, 1f-1; 1h for one CI step | Opus: the checks of token, `Host` and `Origin` are the security boundary, and views are state shared between threads | `claude/p1-1d-server` |
| **1e** Command line, file browsing, preferences | `crates/bigjson/`: `src/cli.rs`, `src/browse.rs`, `src/browse/`, `src/prefs.rs`, `src/failure.rs`, `src/folders.rs`, `src/lib.rs`; one constant in `crates/bigjson-core/src/limits.rs` | phase 0 | Opus: the path checks under `--root` and the upload are a security boundary | `claude/p1-1e-files-and-settings` |
| **1f-1** What belongs to the tab | `web/`: the files listed in its section, `index.html`, `demo.html`, `src/main.ts` among them | phase 0 | Opus: the window cache decides whether scrolling a huge file feels right | `claude/p1-1f-1-tab-state` |
| **1f-2** The data view | `web/`: `src/dataview.ts`, `src/jsontext.ts`, `src/lines.ts`, `src/render.ts`, `src/scroller.ts`, `src/scrollbar.ts`, `src/styles/data.css` | 1f-1 | Opus: the anchor and the scroller decide whether scrolling a huge file feels right | `claude/p1-1f-2-data-view` |
| **1g** The panels | `web/`: `src/panels.ts`, the panel modules listed in its section, `src/styles/panels.css`, `src/styles/layers.css`, four demo handlers | 1f-1 | Sonnet | `claude/p1-1g-panels` |
| **1h** npm packages and release workflow | `npm/`, `xtask/src/npm.rs`, `xtask/src/npm/`, `xtask/Cargo.toml`, `.github/workflows/release.yml` | phase 0 | Sonnet | `claude/p1-1h-npm` |
| **1i** Joining | `web/e2e/`, `web/contract/`, `web/playwright.config.ts`, `web/vitest.contract.config.ts`, `web/tsconfig.e2e.json`, `.github/workflows/e2e.yml` | all of the above | Sonnet | `claude/p1-1i-joining` |
| **2a** Conditions engine (phase 2, built alongside) | `crates/bigjson-core/`: `src/cond.rs`, `src/cond/`, `tests/conditions.rs` | phase 0; its last task needs 1b and 1c | Opus: 319 cases must all pass, and the logic has three values | `claude/p1-2a-conditions`, then `claude/p1-2a-conditions-join` |

Tests lie beside these files: `crates/bigjson-core/tests/`, `crates/bigjson/tests/`, `web/test/`. Each package section names its test files.

```text
phase 0 on main
      |
      |  WAVE 1 (six sessions at the same time)
      +--> 1a  bytes and lines ----------+
      +--> 1b  JSON and documents -------+
      +--> 1e  command line, files ------+
      +--> 1f-1 tab state ---------------+
      +--> 1h  npm and release workflow -+
      +--> 2a  conditions engine --------+
                                         |
            the owner merges wave 1      v
      +----------------------------------+
      |  WAVE 2 (four sessions at the same time)
      +--> 1c   formats and profile   (needs 1a, 1b) ----------+
      +--> 1d   server                (needs 1a, 1b, 1e, 1f-1) +
      +--> 1f-2 data view             (needs 1f-1) ------------+
      +--> 1g   panels                (needs 1f-1) ------------+
                                                               |
            the owner merges wave 2                            v
      +--------------------------------------------------------+
      |  WAVE 3 (two sessions at the same time)
      +--> 1i   joining and acceptance
      +--> 2a   last task: join with scan and formats
```

- By its needs alone, 1c could start as soon as 1a and 1b are merged, 1d as soon as 1a, 1b, 1e and 1f-1 are, and 1f-2 and 1g as soon as 1f-1 is. They wait for the whole of wave 1 all the same: see "Between two waves".
- Phase 1 does not wait for 2a.

**Between two waves**

- The owner merges the pull requests of a wave, each after its review.
- After the last merge of a wave, the run on `main` must pass on all three systems before the coordinator (the session that started the packages) starts the next wave. Each pull request was tested on its own; this run is the first test of them together.
- If that run fails, the fault lies between two packages. The coordinator starts a repair session with a branch of its own, and the next wave waits for it.
- In wave 2, 1c is merged before 1d, so that `main` never holds a server whose profile function has no body.
- In wave 3 only the last task of 2a changes the modules `scan`, `formats` and `profile` of the core. If a test of 1i shows a fault in one of them, 1i reports it to the coordinator with the failing test and its output, and goes on with the rest. The coordinator passes it to the session of 2a, or starts a repair session when that one has ended. When the fix is on `main`, 1i merges `main` into its branch, with a merge commit and no rebase. This is the one case in which a package takes in `main` by a merge.

## Rules for every package

**Start.** You start from `main`, at the commit that your brief names, on the branch of the map. You never merge or rebase another session's branch into yours. If something that you need is not on `main`, stop and report it.

**First step, the same for all.**

- [ ] Write `docs/superpowers/plans/2026-12-23-bigjson-phase-1-<id>-<short name>.md`, with `<id>-<short name>` as in the branch name, for example `2026-12-23-bigjson-phase-1-1a-lines.md`. It holds your tasks in order, each with its tests by name, input and expected result, and the files it touches. It holds no production code.
- [ ] Add your answers to the points under "Decisions left to the package".
- [ ] Commit it: `docs: add the task list of package <id>`.
- [ ] Work through it test-first: write the test, see it fail, write the code, see it pass, commit.

**Tests.** A test named in this plan exists under exactly that name. You may add tests. A test that part 1 switched off with `#[ignore = "package …"]` is switched on by deleting that line; its body does not change. If you think that a given test is wrong, stop and report it.

- A test of `crates/bigjson` writes the files that it needs itself, into a temporary folder. It never runs `cargo xtask gen` and never reads a file of `xtask`: that is a program without a library.
- `cargo test --workspace` passes without a web build. CI builds the page first and sets `BIGJSON_REQUIRE_PAGE`; the tests that need the page then fail when it is missing.

**Manifests and lock files.** Most crates are declared already. These packages add one, and say so in their report:

| Package | Adds | Where |
|---|---|---|
| 1a | `criterion = "0.8.2"` | `[workspace.dependencies]` in the root `Cargo.toml`; `[dev-dependencies]` of `crates/bigjson-core` |
| 1d | `rayon.workspace = true` (declared in the workspace, not used by this crate yet) | `[dependencies]` of `crates/bigjson` |
| 1d | `if-addrs = "0.16.0"`, for the addresses of the network interfaces | `[workspace.dependencies]` in the root `Cargo.toml`; `[dependencies]` of `crates/bigjson` |
| 1h | `serde_json.workspace = true`, moved from the development dependencies | `[dependencies]` of `xtask` |
| 1i | `@playwright/test` 1.66.1; `mimalloc = "3.7.3"`, only if its benchmark says so | `web/package.json`; root `Cargo.toml` and `crates/bigjson` |

If `Cargo.lock` or `web/package-lock.json` has a conflict with `main`: rebase onto `main`, take the version of `main`, run `cargo check --workspace` or `npm install` in `web/`, and commit what the tool wrote. Never merge a lock file by hand. Rebasing your own branch onto `main` is allowed; merging is not, except for 1i in the case named under "Between two waves".

**Limits.** A number of the spec comes from `bigjson_core::limits` in Rust. In `web/` it comes from the answer to `hello`, or, if `hello` does not have it, from `web/src/limits.ts` (package 1f-1), which a test compares with the Rust file.

**Done.** Before the pull request, run the checks of "Global Constraints" for what you touched. The pull request text says: what was built, every decision, every added crate, what could not be checked. It carries no attribution trailer.

**You must not:** push to `main`, merge, tag, release or publish; change anything in `design/mockup/`; edit a file under `web/src/protocol/` by hand; change a file of `crates/bigjson/src/protocol/`, except the two comments named in 1d; change a file that another package owns, unless your section says so; add a crate or npm package that is not in the table above without saying so in your report. If a protocol type must change, stop and report it: several packages build on it.

## Seams

These are the interfaces between packages that phase 0 did not fix. Names, signatures and meanings are binding. Bodies, private fields and further private items are up to the package. If a signature cannot work, stop and report it.

These points were decided while this plan was written, and the spec holds them since: the address `/ws`; the answer of `POST /upload`; how failures at the start reach the page; when `profile.ready` and `index.progress` are sent; `files.updated` for a file that grew; the name of a copy; the links of `--host 0.0.0.0`; what happens after `file.reload`; records that the index has not reached; how the path of a nested container is written; the modules `failure` and `folders`; the variable `BIGJSON_DATA_DIR`.

`protocol::X` is a type of `crates/bigjson/src/protocol/`. In TypeScript, types without an import come from `web/src/protocol/index.ts` or `web/src/transport.ts`.

### Rust: errors (`failure`, written by 1e)

One error type for everything that the server reports to a page.

```rust
/// Why something did not work, ready to be sent as the event `error`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct Failure {
    pub code: protocol::ErrorCode,
    /// A full sentence for the user (spec, section 17).
    pub message: String,
}

impl Failure {
    pub fn new(code: protocol::ErrorCode, message: impl Into<String>) -> Self;
}

/// Keeps the message of the core and maps its code. Every code of
/// `bigjson_core::error::ErrorCode::ALL` has the protocol code of the same name.
impl From<bigjson_core::error::Error> for Failure;
```

### Rust: folders (`folders`, written by 1e, used by 1d)

```rust
/// Where bigjson keeps its own files, and where it looks for files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    /// Saved indexes: `CacheEntry::folder` of the core.
    pub index: PathBuf,
    /// Copies of dropped files, canonical. Beside each copy lies its name file,
    /// `<stored name>.name`, with the name it was dropped with.
    pub copies: PathBuf,
    /// Preferences.
    pub config: PathBuf,
    /// The folder in which bigjson was started, canonical.
    pub start: PathBuf,
    /// Downloads, Desktop and Documents, those that exist.
    pub user: Vec<PathBuf>,
    /// Whether `mdfind` may be asked. True on macOS only.
    pub spotlight: bool,
}

impl Folders {
    /// The folders of this user. When the environment variable
    /// `BIGJSON_DATA_DIR` is set, the result is `under` that folder.
    /// `internal` when the system names no home folder.
    pub fn find() -> Result<Self, Failure>;
    /// Everything below `data`: `data/cache/index`, `data/cache/copies`,
    /// `data/config`. `user` is empty and `spotlight` is false. For tests.
    pub fn under(data: &Path, start: &Path) -> Self;
    /// Empties `index` and `copies`. A folder that is not there is no error.
    /// `internal` when something cannot be deleted.
    pub fn clear_cache(&self) -> Result<(), Failure>;
    /// Deletes copies that are `UPLOADED_COPY_MAX_AGE` old or older at `now`,
    /// each together with its name file. Returns how many copies; name files
    /// are not counted. A copy that cannot be deleted is skipped.
    pub fn remove_old_copies(&self, now: SystemTime) -> usize;
}
```

Only `Folders::find` asks the process for its current folder. Every relative path is taken from `start`: in requests, in `--root`, and for files on the command line.

`BIGJSON_DATA_DIR` is for tests. It is not in `--help` and not in the README.

### Rust: command line (`cli`, written by 1e, used by 1d)

```rust
/// The command line of spec, section 13, as it was given. Nothing is checked
/// against the disk.
#[derive(Clone, Debug, PartialEq, Eq, clap::Parser)]
pub struct Options {
    pub port: Option<u16>,
    pub host: Option<IpAddr>,          // an address, not a name
    pub no_open: bool,
    pub read_only: bool,
    pub root: Vec<PathBuf>,
    pub kind: Option<protocol::FileKind>, // --as
    pub no_cache: bool,
    pub clear_cache: bool,
    pub verbose: bool,
    pub files: Vec<PathBuf>,           // files and folders, in the order given
}
```

The server calls `Options::parse()` and tests call `Options::try_parse_from([...])`, both of clap. A wrong option ends the program with code 2, `--help` and `--version` with code 0.

### Rust: file access (`browse`, written by 1e, used by 1d)

All functions here block. The server calls them on a blocking thread, never on an async one. `Browser` and `Access` can be shared between threads.

```rust
/// Which paths may be used: `--root` (spec, section 12, "File access").
#[derive(Clone, Debug)]
pub struct Access { /* private */ }

impl Access {
    /// Without roots every path is allowed. `folders.copies` is always allowed.
    /// A relative root is taken from `folders.start`.
    /// Fails with the code of the core when a root does not exist
    /// (`not_found`) or cannot be read (`no_permission`), and with `not_found`
    /// and the message "`<path>` is not a folder" when it is a file.
    pub fn new(roots: &[PathBuf], folders: &Folders) -> Result<Self, Failure>;
    /// The roots, canonical, for `hello`. Empty when every path is allowed.
    pub fn roots(&self) -> &[PathBuf];
    /// The canonical path of an existing file or folder: links are resolved
    /// first, then the result is checked. A relative path is taken from
    /// `folders.start`. `outside_root`, `not_found`, `no_permission`.
    pub fn resolve(&self, path: &Path) -> Result<PathBuf, Failure>;
}

/// The name to show for a file: the last part of `path`, or, for a file in
/// `folders.copies`, the text of its name file. When that is missing or empty,
/// the last part of the path. `path` is canonical.
pub fn shown_name(folders: &Folders, path: &Path) -> String;

pub struct Browser { /* private */ }

impl Browser {
    pub fn new(folders: Folders, access: Access) -> Self;
    pub fn access(&self) -> &Access;
    /// `fs.list`. The errors of `resolve`, and `not_found` with "`<path>` is
    /// not a folder" for a file.
    pub fn list(&self, request: &protocol::FsList) -> Result<protocol::FsListAnswer, Failure>;
    /// `fs.complete`. Never fails: what cannot be read or is not allowed gives
    /// no paths.
    pub fn complete(&self, request: &protocol::FsComplete) -> protocol::FsCompleteAnswer;
    /// `fs.recent` for these paths, newest first. Paths that are not allowed
    /// are left out. A file that is gone stays, with `size` and `mtime` `null`.
    /// `name` is `shown_name`.
    pub fn recent(&self, paths: &[PathBuf]) -> protocol::FsRecentAnswer;
    /// `fs.locate`. `near` are the paths of recent and open files; their
    /// folders are searched first. Returns after `LOCATE_TIME_MAX` at the
    /// latest, with what was found, also when a folder does not answer.
    pub fn locate(&self, request: &protocol::FsLocate, near: &[PathBuf]) -> protocol::FsLocateAnswer;
    /// Starts a copy of a dropped file. `name` is the value of `X-File-Name`,
    /// still percent-encoded. `upload` when it cannot be decoded or when the
    /// file cannot be created.
    pub fn begin_upload(&self, name: &str) -> Result<Upload, Failure>;
}

/// A copy that is being written. Dropped before `finish`, it deletes the file.
pub struct Upload { /* private */ }

impl Upload {
    /// `upload`, with the reason of the system.
    pub fn write(&mut self, bytes: &[u8]) -> Result<(), Failure>;
    /// Writes the name file, and gives the canonical path of the copy, complete
    /// on disk. `upload`.
    pub fn finish(self) -> Result<PathBuf, Failure>;
}
```

### Rust: preferences (`prefs`, written by 1e, used by 1d)

All functions block.

```rust
pub struct Store { /* private */ }

impl Store {
    /// Reads `<folder>/bigjson.json`. A file that is not there gives the
    /// defaults. One that cannot be read gives the defaults and a `Failure`
    /// with the code `internal`, which the server reports once.
    pub fn open(folder: &Path) -> (Self, Option<Failure>);
    /// For `prefs.get`, and the theme of the page.
    pub fn prefs(&self) -> protocol::Prefs;
    /// For `prefs.set`. Reads the file again, changes one key, writes a new
    /// file and renames it over the old one. `internal`: the setting could not
    /// be stored; the store then still has the new value for this run.
    pub fn set(&self, change: protocol::PrefsSet) -> Result<(), Failure>;
    /// Newest first, at most `RECENT_FILES_MAX`.
    pub fn recent(&self) -> Vec<PathBuf>;
    /// Puts a file first. A path that is there already moves. As `set`.
    pub fn add_recent(&self, file: &Path) -> Result<(), Failure>;
}
```

Defaults: `theme: None`, `wrap: false`, `colours: true`, `depth: Some(2)`, `strip_folded: false`, `history: []`.

### Rust: server, files, session, assets (written by 1d, used by 1i and phase 2)

```rust
// server
pub struct Running { /* private */ }

/// Opens the files, binds the port, and serves until `stop`. Does not open a
/// browser and prints nothing.
pub async fn start(options: Options, folders: Folders) -> Result<Running, StartError>;

impl Running {
    /// The links to print, one for each address, with the token.
    pub fn urls(&self) -> &[String];
    pub fn address(&self) -> SocketAddr;
    /// Files of the command line that could not be opened.
    pub fn failures(&self) -> &[Failure];
    /// Closes all connections, stops all work, and returns.
    pub async fn stop(self);
}

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("Port {0} is in use. Choose another with --port.")]
    PortInUse(u16),
    #[error("No port from 4190 to 4289 is free. Choose another with --port.")]
    NoFreePort,             // the text takes the numbers from `limits`
    #[error("None of the files can be opened.")]
    NoFileOpened(Vec<Failure>),
    #[error("{0}")]
    Other(Failure),         // a wrong --root, no home folder
}

/// The whole program: `main` calls it with `Options::parse()`. Every
/// `StartError` gives exit code 1.
pub fn run(options: Options) -> ExitCode;

// files
pub struct Files { /* private */ }     // one for the server, behind an `Arc`

impl Files {
    /// Opens a file, or returns the open one and ignores `kind`. Blocks.
    /// `outside_root`, `not_found`, `no_permission`, `is_folder`, `encoding`,
    /// `read_failed`, `changed`.
    pub fn open(&self, path: &Path, kind: Option<FileKind>) -> Result<Arc<File>, Failure>;
    /// `not_open`.
    pub fn get(&self, id: FileId) -> Result<Arc<File>, Failure>;
    /// `not_open`. Ends all views of the file, in all tabs.
    pub fn close(&self, id: FileId) -> Result<(), Failure>;
    /// Reads the file again under the same id. Ends all its views. `not_open`
    /// and the errors of `open`; when it fails, the old file stays open.
    pub fn reload(&self, id: FileId, kind: Option<FileKind>) -> Result<Arc<File>, Failure>;
    /// In the order in which they were opened. `name` is `browse::shown_name`.
    pub fn list(&self) -> Vec<protocol::OpenFile>;
}

impl File {
    /// The container at a path. Its index is running or done. The same one for
    /// all tabs, as long as someone holds it. `container_gone` for every path
    /// that cannot be opened; `read_failed`, `changed`, `cancelled`.
    pub fn container(&self, path: &protocol::ContainerPath, cancel: &Cancel)
        -> Result<Arc<dyn Container>, Failure>;
    /// The number of the latest change state. 0 in phase 1.
    pub fn rev(&self) -> u64;
}

// assets
/// `index.html` with `data-theme` set, or as it is without a theme. `None`
/// when the program was built without `web/dist`.
pub fn page(theme: Option<protocol::Theme>) -> Option<String>;
/// A file by its path below `/assets/`. `None` when there is none.
pub fn asset(path: &str) -> Option<Asset>;
pub struct Asset {
    pub bytes: Cow<'static, [u8]>,
    pub media_type: String,
}
```

### Between the page and the server, beyond the protocol types

The protocol types do not cover these points. 1d and 1f-1 or 1g decide none of them alone.

| Point | Rule |
|---|---|
| WebSocket address | `GET /ws`, upgraded. The page uses `ws://` + `location.host` + `/ws`. |
| Page theme | `index.html` holds the text `<html lang="en">` exactly once. The server replaces it with `<html lang="en" data-theme="dark">` or `…"light">` when a theme was chosen. A test in `web/` and one in `crates/bigjson` check it. |
| `POST /upload` | The body is the bytes of the file. Header `X-File-Name`: the name, encoded with `encodeURIComponent`. Success: status 200, JSON `{"path": "<path of the copy>"}`. Failure: status 500, JSON `{"code": "upload", "message": "…"}`. Status 401 and 403 are the plain pages of spec, section 12. After success the page sends `file.open` with that path. |
| Name of a copy | The server chooses the stored name and never builds a path from the header. The name file holds the decoded header: only the part after the last `/` or `\`, without control characters, at most `COPY_NAME_MAX_BYTES` (255), cut between characters. `name` of an open file and of a recent file is that text for a copy, and the last part of the path for every other file. |
| `--host` | Accepted `Host` names are `127.0.0.1`, `localhost` and `[::1]`, and that address. With `0.0.0.0`, the IPv4 addresses of the computer's network interfaces are accepted beside the three, and one link is printed for each. With `::` it is their IPv6 addresses, without the link-local ones (`fe80::/10`), written in brackets. For any other `--host`, only the link with that address is printed. |
| Failures at the start | A file of the command line that cannot be opened, and a preferences file that cannot be read, are sent as events `error` without `re`, `view` or `file`. They go to the first tab only, right after its answer to `hello`. |
| `index.progress` | For the container of the file itself: to all tabs. For a container inside it: to the tabs with a view on it. At most `PROGRESS_EVENTS_PER_SECOND` for each container. The event with `done: true` is always sent, after `file.open` or `view.open` was answered. A tab that opens a view on a container that is indexed already gets `records` and `end` in the answer and no event. |
| `profile.get`, `profile.ready` | The server starts the profile of a file's own container when the file is opened. It starts the profile of a container inside the file when the first view on it is opened, or when it is first asked for. `profile.get` answers with the profile that is there; if none is there yet, it waits for the first one. `profile.ready` is sent when the first profile of a container is there: to every tab except those whose waiting `profile.get` this profile has just answered. It is sent again, to all tabs, when a better profile replaces a provisional one. The page sends `profile.get` when it shows a container, and again on `profile.ready` for the container on screen. |
| `view.window` with `{number}` | Not indexed yet: the answer comes at once, with no records and `end: "pending"`. The records follow as `view.records` when the index knows the number. `cancel` ends it with the error `cancelled`. The same way serves records of a document that the index has not reached. |
| `view.records` | Continue where the last answer stopped, until `count` records were sent in all, or `end` is not `"pending"`. |
| After `file.reload` | The file keeps its `id`. Its views are gone in every tab: a request to one gets `not_open`. `files.updated` follows. A page that gets `not_open` for the view on screen opens it again at the same fraction. |
| How a tab learns of a reload by another tab | On every `files.updated` the page sends `view.hint` for the view on screen. The answer `not_open` tells it. |
| A file that grew | When the new part is indexed, in this order: `index.progress` with `done: true`; `files.updated`, because `size` and `records` of the file changed; `file.changed` with `what: "grown"`. Until then `records` of the file keeps its old number. `added` is left out when the index was not complete before the file grew. |
| `file.changed` with `changed` or `gone` | Sent once for each new state, not again for the same one. `canSaveAs` is `SourceFile::is_intact`. |
| Record numbers | The page never calculates with an estimate. After `done: true` it asks again for the records on screen, and drops other cached records whose `number` is `null`. |
| Version | The page compares `version` of `hello` with the version in `web/package.json`. Both are the version in the root `Cargo.toml`. A test of 1h keeps them equal. |

### Container paths for zooming (`web/src/paths.ts`, written by 1f-1)

The protocol wants `[]`, or a record id of the file followed by steps. A record of a container that is not the file itself is therefore named by its position or key, not by its id.

**A limit that is accepted (spec, section 20):** a member whose name is not valid UTF-8 cannot always be reached by a path, wherever on the path it stands. In a container that is not the file itself, the same holds for a member whose name is longer than 4 KiB. The page has only the name that it was sent, with `�` or cut, so the request can end in `container_gone`. A record of the file's own container is not affected, because it is named by its id.

| Container on screen | Path of a value inside record `r` at `steps` |
|---|---|
| the file, `[]` | `[r.id, ...steps]` |
| a list at `path` | `[...path, r.number - 1, ...steps]` (its numbers are exact, because it is indexed from its start) |
| an object at `path` | `[...path, r.key, ...steps]` |

```ts
/** `null` when `record.number` or `record.key`, which the rule needs, is not known. */
export function pathInside(path: ContainerPath, kind: ViewKind, record: ViewRecord, steps: ValuePath): ContainerPath | null;
/** Path text as in the Conditions reference, 2.2: `user.email`, `items[0]`, `."user-agent"`. */
export function pathText(steps: ValuePath): string;
```

### TypeScript: one place for each connection (`web/src/backend.ts`, written by 1f-1)

```ts
/** What the page needs from outside. The product and the demo each have one. */
export interface Backend {
  /** A new connection. Called again after a lost one. */
  connect(): Transport;
  /** Copies a dropped file to the server and gives the path of the copy. Rejects with a `RequestError`. An aborted `signal` ends the request; the code is then `cancelled`. */
  upload(file: File, signal?: AbortSignal): Promise<string>;
}
/** WebSocket and `POST /upload` of the server that served the page. */
export function serverBackend(): Backend;
```

`web/src/demo/backend.ts` (1f-1): `export function demoBackend(server?: DemoServer): Backend`. Its `upload` rejects with the code `upload` and the message `The demo server keeps no copies.`

### TypeScript: the client (`web/src/client.ts`, written by 1f-1)

```ts
export class RequestError extends Error {
  /** `disconnected`: the connection was lost before the answer came. */
  readonly code: ErrorCode | 'disconnected';
  constructor(code: ErrorCode | 'disconnected', message: string);
}

/** `stopped` is final: the server is gone, or it is another run. */
export type ClientState = 'connecting' | 'open' | 'reconnecting' | 'stopped';

/** One answer to a window, the first or a later one. */
export interface WindowPart {
  records: ViewRecord[];
  /** `pending`: more parts follow. */
  end: WindowEnd | null;
  checked: number;
  rev: number;
  syntaxError?: DocumentError;
}

export interface Client {
  readonly state: ClientState;
  /** The newest answer to `hello`. `null` before the first one. */
  readonly hello: HelloAnswer | null;
  /** Rejects with a `RequestError`. An aborted `signal` sends `cancel`; the promise then rejects with `cancelled`. */
  request<O extends Op>(op: O, fields: Fields<O>, signal?: AbortSignal): Promise<Answers[O]>;
  /** `view.window` with its late records. `failed` ends it. The returned function cancels it; no call comes after that. */
  window(fields: Fields<'view.window'>, on: { part(part: WindowPart): void; failed(error: RequestError): void }): () => void;
  /** `Backend.upload`. */
  upload(file: File, signal?: AbortSignal): Promise<string>;
  /** Returns a function that stops the calls. Also for `error` events without `re`; those with `re` are never passed on. */
  on<E extends EventName>(ev: E, listener: (event: EventOf<E>) => void): () => void;
  /** After each change of `state`. `open` after `reconnecting` means the same run, with no views. */
  onState(listener: (state: ClientState) => void): () => void;
  close(): void;
}

/** Connects at once and sends `hello` first on every connection. */
export function createClient(backend: Backend): Client;
```

### TypeScript: the window cache (`web/src/windows.ts`, written by 1f-1, used by 1f-2)

```ts
/** `pending`: not here yet; `changed` is called when it may be. */
export type Neighbour = ViewRecord | 'pending' | 'end';

/** The text of a record or a value that was opened. */
export type Opened =
  | { state: 'pending' }
  | { state: 'text'; text: string; bytes: number; cut: boolean }
  | { state: 'outline'; outline: Outline; bytes: number }
  | { state: 'failed'; error: RequestError };

export class Windows {
  constructor(client: Client, file: FileId, container: ContainerPath, view: View, limits: Limits);
  /** With `records` and `end` filled in as soon as they are known. */
  readonly view: View;
  /** The error row after the last record. `null` until its place was reached. */
  readonly syntaxError: DocumentError | null;
  /** The number of records that were tested for the request that runs now. 0 without a spec. */
  readonly checked: number;

  /** A record that is in the cache. */
  record(id: RecordId): ViewRecord | null;
  /** The record beside another one, in the order of the server. Asks for it when it is not here. */
  next(id: RecordId, dir: Direction): Neighbour;
  /**
   * Looks for a record. Only one search runs. A new one replaces one that waits;
   * one with a fraction that is on its way is finished first, and then only the
   * newest is sent. `found` gets `null` when the container has no records.
   */
  seek(from: WindowFrom, dir: Direction, found: (record: ViewRecord | null) => void): void;
  /** Ends the running search, with `cancel` if it was sent. */
  stopSeek(): void;
  /** Whether a search runs. */
  readonly seeking: boolean;
  /** Tells what is on screen. Fetches ahead, forgets far records, and sends `view.hint`. */
  look(top: RecordId, bottom: RecordId, dir: Direction): void;
  /** Asks for whole texts from now on (records start open), or for one-line texts. */
  setWhole(whole: boolean): void;
  /**
   * The text to unfold. Asks for it once when the one-line text was cut. `path` opens a stub.
   * When the answer arrives and the record in the cache has `valid: null`, its `valid` is set from
   * the answer, and its `reason` when the answer says `false`; then `onChange` is called. A `valid`
   * that is not `null` is never overwritten: in a schema check `reason` holds the first violation.
   */
  opened(id: RecordId, path?: ValuePath): Opened;
  /** Cancels the reading of a large record. The next `opened` asks again. */
  stopOpening(id: RecordId): void;
  /** Called after records, texts, `view` or `syntaxError` changed. */
  onChange(listener: () => void): () => void;
  /**
   * Called when a window or a search fails with a code that this class does not handle itself.
   * It handles `bad_id` (it asks again by fraction) and `cancelled` (nothing happens).
   * A failure ends only the search that failed: its `found` is not called. A search that waited
   * behind it is sent then, as after a success: it is the user's newer wish.
   * The failed window is asked for again only after `seek`, or when `look` names another top or
   * bottom record. So a disk that fails does not cause a request with every frame.
   */
  onFailure(listener: (error: RequestError) => void): () => void;
  /** Closes the view on the server and stops all requests. */
  close(): void;
}
```

### TypeScript: folding, files, session (`folds.ts`, `files.ts`, `session.ts`, written by 1f-1, used by 1f-2 and 1g)

```ts
// folds.ts: the class FoldState of design/mockup/js/lines.js, with typed ids.
export function keyOf(path: ValuePath): string;            // JSON text of the path
export class FoldState {
  depth: number;                                           // Infinity is "All"
  expanded: boolean;
  isOpen(id: RecordId, path: ValuePath): boolean;
  setOpen(id: RecordId, path: ValuePath, open: boolean): void;
  openFully(id: RecordId): void;
  setAll(expanded: boolean, depth?: number): void;
  showInFull(id: RecordId, path: ValuePath): void;
  isFull(id: RecordId, path: ValuePath): boolean;
}

// files.ts
export type LineKind = 'compact' | 'open' | 'close' | 'folded' | 'value' | 'lazy' | 'stub' | 'raw' | 'waiting' | 'more' | 'gone' | 'syntax-error';
/** A line of a record. `key` is `keyOf(path)`, with `#2`, `#3` … after it for a repeated member name, `/` at the end for a closing bracket, and `+` at the end for a line of the kind `more`: the last line of an outline that was cut. */
export interface LineRef { id: RecordId; key: string; path: ValuePath; kind: LineKind }
/** The place on screen. `line` counts the lines of the record from 0. */
export interface Anchor { id: RecordId; line: number; px: number }
export interface Crumb { label: string; path: ContainerPath }

/** One container of one file, as this tab sees it. It lives as long as the file is open. */
export interface Place {
  readonly file: FileTab;
  readonly path: ContainerPath;
  /** From the file to this container; the last one is this. */
  readonly crumbs: readonly Crumb[];
  /** `null` while the view is being opened, or when that failed. */
  windows: Windows | null;
  failed: RequestError | null;
  /** `null`: at the start. */
  anchor: Anchor | null;
  /** The fraction of `anchor`, for when its record is gone. */
  fraction: number;
  current: LineRef | null;
  readonly folds: FoldState;
  /** `null` until the sample is read. */
  profile: ProfileGetAnswer | null;
}
export interface FileTab {
  readonly info: OpenFile;
  /** From 0 to 1, of the file itself. */
  readonly indexed: number;
  /** The records found so far; the final number when `indexed` is 1. */
  readonly found: number;
  /** What happened on disk and was not answered by a reload. */
  readonly disk: FileChanged | null;
  readonly place: Place;
}

// session.ts
export type Topic = 'files' | 'index' | 'place' | 'profile' | 'look' | 'frame' | 'current' | 'disk' | 'going' | 'notice' | 'connection';
export type GoTarget = { number: number } | { fraction: number } | 'first' | 'last';

/** What the data view does for the others. Written by 1f-2; 1f-1 has a stub. */
export interface DataView {
  /** Shows a place at its anchor, with its current line. */
  show(place: Place): void;
  /** Runs a change of folds or look and keeps the top line, or `pin`, where it is on screen. */
  update(change: () => void, pin?: LineRef): void;
  goTo(target: GoTarget): void;
  /** Gives the focus to the rows. */
  focus(): void;
  /** The record at the top, and the scrollbar's place from 0 to 1. */
  readonly top: { record: ViewRecord; fraction: number } | null;
  /** The rows are out of date, because a search takes long. */
  readonly waiting: boolean;
  /** Why no rows are shown: the container is empty, or it cannot be opened. */
  readonly nothing: 'empty' | 'failed' | null;
  /** The line that a row element, or an element in it, shows. The stub gives `null`. */
  lineAt(element: Element): LineRef | null;
  /** `null` when the line is not on screen. The stub always gives `null`. */
  elementOf(line: LineRef): HTMLElement | null;
}

export class Session {
  constructor(client: Client);
  /** Waits for `hello` and the preferences, takes the open files over and shows the first. */
  start(): Promise<void>;
  readonly client: Client;
  readonly files: readonly FileTab[];
  readonly active: FileTab | null;
  readonly place: Place | null;               // of the active file
  readonly look: { wrap: boolean; colours: boolean };
  readonly theme: Theme;
  /** The folder of the command line in which the Open dialog starts. */
  readonly openDialog: string | null;
  /** A "Go to" that waits for the index. */
  readonly going: { number: number } | null;
  /** The newest message for the user. */
  readonly notice: string | null;
  attach(view: DataView): void;
  /** The attached view. 1g reads `top` and `waiting` on the topic `frame`. */
  readonly view: DataView;
  /** `topics` are names with spaces between them, as in the preview. Returns a function that stops the calls. */
  on(topics: string, run: () => void): () => void;
  emit(topic: Topic): void;                    // the data view emits `frame` and `current`

  /** Opens files one after the other; the last one that opens becomes active. Returns the errors by path. */
  openFiles(paths: readonly string[], as?: FileKind): Promise<{ path: string; error: RequestError }[]>;
  activate(file: FileTab): void;
  close(file: FileTab): Promise<void>;
  reload(file: FileTab, as?: FileKind): Promise<void>;

  /** Shows a container. `label` names it in the breadcrumb, if it is new. */
  zoomTo(path: ContainerPath, label?: string): void;
  /** Zooms into the value of a line. Tells the user when it cannot. */
  zoomIn(line: LineRef): void;
  /** One level up. Nothing at the file itself. */
  up(): void;

  toggleFold(line: LineRef, fully?: boolean): void;
  foldAll(expanded: boolean, depth?: number): void;
  showInFull(line: LineRef): void;
  toggleLook(name: 'wrap' | 'colours'): void;
  setTheme(theme: Theme): void;
  goTo(target: GoTarget): void;
  stopGoing(): void;
  /** This and `copyValue` are the only code that writes to the clipboard. Tells `Copied` or `The browser did not allow copying`. Never rejects. */
  copyText(text: string): Promise<void>;
  /**
   * Copies a record, or the value at `path` in it, up to 16 MiB, with `record.get` and `full`.
   * Call it inside the user's click: the write to the clipboard starts before the answer is there.
   * `value`: a string as its decoded text without quotes, everything else as it is in the file.
   * `json`: always as it is in the file. A broken record is copied as its text.
   * Tells the server's message when it refuses. Never rejects.
   */
  copyValue(id: RecordId, path: ValuePath, as: 'value' | 'json'): Promise<void>;
  /** Shows a message: the topic `notice`. */
  tell(message: string): void;
}
```

When a window fails, `Session` hears it through `Windows.onFailure`:

| Code | What `Session` does |
|---|---|
| `not_open` | Opens the view again at the same fraction |
| `container_gone` | Shows the nearest container around it that opens, with a notice |
| `disconnected` | Nothing: the topic `connection` tells it, and the views are opened again after the connection is back |
| every other code | The topic `notice` with the server's message; the rows stay |

When a topic is emitted:

| Topic | When |
|---|---|
| `files` | The list of files, the active file, or the facts of a file changed |
| `index` | `indexed` or `found` of a file, or `records` or `end` of the view on screen changed |
| `place` | Another container is on screen, or its view was opened or failed |
| `profile` | The profile of the place on screen changed |
| `look` | Wrap, colours, theme, depth or "expanded" changed |
| `frame` | The data view drew a frame |
| `current` | The current line changed |
| `disk` | `disk` of a file changed |
| `going`, `notice`, `connection` | `going`, `notice`, or the state of the client changed |

### TypeScript: mounting, and who owns which part of the page

- `web/index.html` and `web/demo.html` have an empty `<body>`. `buildLayout(root: HTMLElement): void` in `web/src/layout.ts` (1f-1) makes the elements of `design/mockup/index.html` with the same ids, without the parts of later phases. The `<code>` element in `#empty` gets the id `empty-command` and stays empty: 1g fills it, because the command holds the name of the npm package.
- `web/src/app.ts` (1f-1): `export function startApp(root: HTMLElement, backend: Backend): Session`. It calls `buildLayout`, makes the client and the session, then `mountDataView`, `mountPanels`, and `session.start()`. `main.ts` calls it with `serverBackend()`, `demo/main.ts` with `demoBackend()`.
- 1f-1 creates these two files as stubs. After its merge, each belongs to one package, and nobody edits `app.ts`, `layout.ts`, `main.ts` or the HTML files for mounting.

```ts
// web/src/dataview.ts — 1f-2. The host is the element `#viewport`.
export function mountDataView(host: HTMLElement, session: Session): DataView;
// web/src/panels.ts — 1g. Finds its elements by id.
export function mountPanels(session: Session): void;
```

- `app.ts` passes the result of `mountDataView` to `session.attach`. The stub of 1f-1 shows the one-line texts of the first window as text nodes, so that the page can be looked at before 1f-2 is there.
- **Style sheets** are linked by both HTML files, in this order: `/src/styles/tokens.css`, `/src/styles/layout.css` (both 1f-1), `/src/styles/data.css` (1f-2), `/src/styles/panels.css`, `/src/styles/layers.css` (both 1g). 1f-1 creates the last three with a comment only.

| Element | Filled by |
|---|---|
| `#viewport` and everything in it, except the row actions and the message when nothing is shown | 1f-2 |
| all others, `.row-actions` and `.nothing` inside `#viewport` | 1g |

**Clicks inside a row.** `render` (1f-2) marks elements with `data-act`: `fold`, `zoom`, `more` (show a long text in full), `open` (open a stub), `copy` (the button `Copy value` of a text that is too large to show; it calls `session.copyValue`), `reopen` (the button `Reopen as JSONL` of the error row). 1f-2 handles these clicks. Every value in a collapsed record has `data-path`, the JSON text of its path. 1g uses it to pick a value for the row actions, and ignores clicks on elements with `data-act`.

**Keys.** The data view handles the keys that the UI reference, section 10, gives to "data view", as long as `#viewport` has the focus. 1g handles the global ones.

### The demo server in phase 1

| Request or event | File under `web/src/demo/` | Package |
|---|---|---|
| `record.get`; `cancel` for it | `handlers/record.ts`; one word in `handlers/cancel.ts` | 1f-1 |
| `view.hint` | `handlers/hint.ts` | 1f-1 |
| `index.progress`, `estimate`, a `pending` end | `indexing.ts`, with changes in `server.ts` and `handlers/view.ts` | 1f-1 |
| `prefs.get`, `prefs.set` | `handlers/prefs.ts` | 1g |
| `fs.list`, `fs.complete`, `fs.recent`, `fs.locate` | `handlers/fs.ts` | 1g |
| `profile.get`, `profile.ready` | `handlers/profile.ts`, `profile.ts` | 1g |
| `file.reload` | `handlers/reload.ts` | 1g |

1f-1's session must work without the handlers of 1g: when `prefs.get` or `profile.get` fails, it goes on with the defaults of `prefs` above, or without a profile, and tells the user nothing.

`DemoOptions` (1f-1) gets one more field. Without it all files are indexed at once, as in phase 0, and the tests of part 4 stay as they are.

```ts
/** Files are indexed in this many steps, `every` milliseconds apart. */
indexing?: { steps: number; every: number };
```

## Package 1a: Bytes and lines

**Goal:** `bigjson-core` reads files, tells their states apart, and finds every line of a JSONL file, indexed or not. At its end the usage tests of `source` and `jsonl` pass, and a benchmark prints how fast a file is indexed.

**Read first:** spec, section 5; section 6 without "Single JSON document" and "How much of a record is sent"; section 18, "Core". Part 1: `source.rs`, `jsonl.rs`, `container.rs`, `cancel.rs`, `limits.rs` with all doc comments (they are the contract), and "Decisions made in this part".

**Files**

- Change: `crates/bigjson-core/src/source.rs`, `crates/bigjson-core/src/jsonl.rs`, `crates/bigjson-core/Cargo.toml`, `Cargo.toml` (criterion only), `Cargo.lock`
- Create: private modules under `crates/bigjson-core/src/jsonl/`, among them the test modules `property_tests.rs` and `cache_tests.rs`; `crates/bigjson-core/benches/index.rs`
- Switch on: `tests/usage_source.rs`, `tests/usage_jsonl.rs`
- Must not touch: `scan`, `doc`, `container.rs`, `limits.rs`, any public signature

**Interfaces**

- Consumes: `ReadAt`, `Container`, `Query`, `Place`, `Found`, `End`, `Extent`, `Progress`, `Cancel`, `Error` as part 1 declares them; `limits::{IDENTITY_PART_BYTES, ENCODING_PROBE_BYTES, CHUNK_BYTES, INDEX_STEP, CACHED_INDEX_MIN_FILE_BYTES, INDEX_CACHE_MAX_BYTES}`.
- Produces, for 1c and 1d: working bodies of `SourceFile::{open, identity, is_intact}`, `source::{compare, first_record_offset}`, `Lines::{new, grow}` and `impl Container for Lines`.
- Private, for its own tests: `Lines` can be made with another chunk size, another smallest cached size and another size of the whole cache, because property tests with chunks of 4 MiB would never cross a chunk border. Tests that need this are inside `src/jsonl/`: files in `tests/` see only the public interface.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-1-1a-lines.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: files and identities.* Switch on `open_read_and_compare` and `refuse_what_cannot_be_read` in `tests/usage_source.rs`. Add unit tests in `source.rs`:

| Test | Input | Result |
|---|---|---|
| `both_hashes_cover_a_short_file` | a file of 10 bytes | `head == tail`, both the SHA-256 of the 10 bytes |
| `the_tail_is_the_last_64_kib` | 64 KiB of `a`, then 64 KiB of `b` | `head` is the hash of the `a` part, `tail` of the `b` part |
| `a_read_past_the_end_is_short` | `read_at` at size − 3 with a buffer of 10 | 3 bytes; at the size: 0 bytes |
| `appended_bytes_are_grown` | JSONL `{}\n`, then `{}\n` appended | `Grown`, whose `identity().size` is 6 |
| `an_appended_document_has_changed` | the same bytes with `FileKind::Json` | `Changed` |
| `an_empty_file_with_new_content_has_grown` | empty, then `1\n` | `Grown` |
| `a_new_start_that_is_refused_has_changed` | `1`, then the file is `1` and three zero bytes | `Changed` |
| `only_the_time_changed` | the modification time is set one hour back | `Changed` |
| `a_shorter_file_has_changed` | 6 bytes, then cut to 3 | `Changed`; `is_intact` of the old handle is `false` |
| `a_replaced_file_leaves_the_handle_intact` | another file is renamed over the path | `Changed`; `is_intact` is `true` and the old bytes can still be read |
| `each_bad_start_has_its_name` | every row of the table at `first_record_offset`, and `EF BB BF 31` | the `found` text of the row; 3 for the last |

*Task 2: neighbours of a line without an index.* Switch on `find_records_before_the_index_exists` and `an_empty_file_has_no_records` in `tests/usage_jsonl.rs`. Unit tests in `jsonl.rs`, with the bytes `a\r\n\nbb\nccc` (lines at 0, 3, 4 and 7):

| Test | Question | Result |
|---|---|---|
| `text_ends_before_the_line_end` | `Record(0)`, inclusive, 1 record | `text_end` is 1, not 2 |
| `a_blank_line_is_a_record` | `Record(3)`, inclusive, 1 record | start 3, empty text |
| `a_last_line_without_a_line_end_counts` | `Offset(5)`, forward | start 7, text 7 to 10, `End::End` |
| `an_offset_past_the_last_start_gives_the_last_line` | `Offset(9)` | start 7 |
| `an_offset_inside_a_line_is_no_record` | `Record(5)` | `Error::BadId` |
| `backward_is_in_file_order` | `Record(7)`, backward, not inclusive, 2 records | starts 3 and 4, `End::More` |
| `a_long_line_ends_the_answer` | three lines of 3 MiB, 10 records asked | 2 records, `End::More` |
| `cancel_stops_the_search_for_a_line_end` | a source of 1 GiB without a newline, made by a `ReadAt` that sets `cancel` after 8 reads | `Error::Cancelled` after at most 8 more reads |

*Task 3: the index.* Switch on `index_and_go_to_a_number`. Create `src/jsonl/property_tests.rs`. The unit tests of this task use a chunk size of 64 bytes where the table says "small chunks".

| Test | Input | Result |
|---|---|---|
| `every_lookup_equals_a_plain_split` (property, 256 cases, small chunks) | up to 400 lines of 0 to 200 bytes, with `\n` or `\r\n`, with and without a last line end, with and without a byte-order mark | for every line: start, text and number by `Record`, `Offset` and `Number` equal those of a plain split of the bytes |
| `the_order_of_chunks_does_not_matter` (property) | the same, with `focus` at a random offset before `index` | the same results; `progress().records` equals the number of lines |
| `numbers_before_the_index_are_estimates` | 1,000 lines of 10 bytes, two of ten chunks indexed | `Estimate` within 10% of the real number; in one answer the estimates go up by one |
| `questions_are_answered_while_the_index_runs` | a `ReadAt` that lets the index read one chunk and then blocks it; another thread asks `Extent::at(1.0)` | the last line comes back while `progress().done` is `false`. This is the core of acceptance point 1 |
| `the_focus_goes_first` | ten chunks, `focus` in chunk 8, a `ReadAt` that notes offsets, a pool with one thread | chunk 8 is read before chunk 1 |
| `cancel_keeps_what_is_there` | cancelled after three chunks, then `index` again | the second call reads only the other chunks |
| `two_callers_both_return` | two threads call `index` | both return `Ok`, each chunk is read once |

*Task 4: growing.* Switch on `go_on_when_the_file_grows`.

| Test | Input | Result |
|---|---|---|
| `the_last_line_goes_on` | `1\n2`, grown to `1\n23\n4\n` | line 2 keeps its start, its text is `23`; 3 records |
| `new_lines_are_counted` | 100 lines indexed, 50 appended, `index` again | `progress().records` goes from 100 to 150 |
| `a_running_index_goes_into_the_new_part` | `grow` while the index is blocked | `index` returns with all lines counted |
| `an_old_window_reads_the_old_source` | `bytes()` taken before `grow` | its size is still the old one |

*Task 5: the cache.* `src/jsonl/cache_tests.rs`, with a smallest cached size of 1 KiB:

| Test | Input | Result |
|---|---|---|
| `a_saved_index_is_used` | index, drop, `Lines::new` with the same entry | `progress().done` is `true` at once, and nothing was read from the file |
| `another_identity_is_not_used` | the same path, another `modified` | `done` is `false` |
| `a_damaged_file_is_deleted` | every single byte of the saved file changed in turn, and the file cut at 20 places | no wrong lookup, no panic; the damaged file is gone and a new index is built |
| `the_oldest_go_first` | a cap for three indexes, four saved | the one that was used longest ago is gone |
| `foreign_files_stay` | `note.txt` in the folder | it is still there |
| `an_unusable_folder_is_no_error` | the folder's path is a file | `index` returns `Ok` |

*Task 6: the benchmark.* `benches/index.rs` with criterion: `index_lines` over a file of 256 MiB of 300-byte lines in the system's folder for temporary files, on a rayon pool of all cores but one, with the throughput in bytes. Put the printed number, the processor and the system into the pull request. The goal is 1 GB a second on a fast disk (spec, section 18); a lower number is reported, not hidden.

**Decisions left to the package:** the format of a cache file, with a version number and a checksum in it; how its file name follows from the path; how a long line that covers several chunks is counted; the size of one read; what happens when two processes save an index for the same file (required: neither reads half a file, so write under another name and rename).

**Pitfalls**

- A record belongs to the chunk in which it starts. A chunk border can lie between `\r` and `\n`, and right after a `\n`.
- `usage_source.rs` deletes a file while it is open. On Windows this works only when the file was opened for shared reading, writing and deleting. The pull request runs on Linux only: test the Windows part by reading the code twice, and say in the report that the run on `main` is its first test.
- `unsafe` is forbidden, so the file is not mapped into memory. The spec does not want that either.
- The working thread belongs to a rayon pool that the caller chose. Never use a second pool.

**Done when**

- `cargo test -p bigjson-core --test usage_source --test usage_jsonl` prints 2 and 4 passed, 0 ignored.
- `cargo test --workspace`, clippy and fmt are clean.
- `cargo bench -p bigjson-core --bench index` prints a throughput.
- Serves acceptance points 1 and 3.

**Model:** Opus. **Needs:** phase 0. **Starts from:** `main` after phase 0. **Branch:** `claude/p1-1a-lines`.

**Must not:** push to `main`, merge, tag, release, publish, change `design/mockup/`, edit generated files by hand, or add an undeclared dependency without reporting it. The full list is in "Rules for every package".

## Package 1b: JSON and documents

**Goal:** `bigjson-core` checks JSON, opens a document of any size as a list of records, zooms into any array or object, and makes the text that a page shows. At its end the usage tests of `scan` and `doc` pass.

**Read first:** spec, section 5 ("Container path", "Duplicate keys", "What a path cannot reach"); section 6 without "JSONL index" and "Index cache"; section 18, "Core". Part 1: `scan.rs`, `doc.rs`, `path.rs`, `container.rs`, `limits.rs` with all doc comments, and "Decisions made in this part".

**Files**

- Change: `crates/bigjson-core/src/scan.rs`, `crates/bigjson-core/src/doc.rs`
- Create: private modules under `src/scan/` and `src/doc/`; `crates/bigjson-core/tests/scan_property.rs`; `crates/bigjson-core/tests/doc_property.rs`
- Switch on: `tests/usage_scan.rs`, `tests/usage_doc.rs`
- Must not touch: `source`, `jsonl`, `formats`, `container.rs`, `limits.rs`, any manifest, any public signature

**Interfaces**

- Consumes: `ReadAt` for `Vec<u8>` (it works in phase 0), the trait `Container`, `limits`. The bodies of `Lines` come from 1a at the same time as yours, so test records of a JSONL file with a small `Container` of your own, in the tests.
- Produces, for 1c, 1d and 2a: `scan::{validate, Picker, children, decode_string, one_line}`, `doc::{detect_kind, Containers, draw, read_value}` with working bodies.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-1-1b-json.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: checking a value.* Switch on `check_a_record` in `tests/usage_scan.rs`. Create `tests/scan_property.rs`.

| Test | Input | Result |
|---|---|---|
| `agrees_with_serde_json` (property, 2,000 cases) | generated JSON values, nested at most 100 deep, exponents of at most 2 digits, no `\u` escape from D800 to DFFF; written compact and with random white space | `validate` is `Ok`, and so is `serde_json` |
| `agrees_with_serde_json_on_damaged_text` (property, 5,000 cases) | the same texts with one byte removed, added or changed | both accept or both refuse. Where they differ, the JSON standard (RFC 8259) decides, and the test names that exception with its reason |
| `each_fault_has_its_place` | one text for each of the 7 `JsonFault` kinds: empty text, byte `FF` in a string, `{"a":`, `[1,]`, `"\q"`, a line break in a string, `1 2` | the kind, and the byte offset of the fault |
| `half_a_surrogate_is_valid` | `"\ud800"` | `Ok`; `decode_string` gives `�` |
| `deep_nesting_needs_no_stack` | 10,000,000 times `[`, then as many `]`, in a thread with a stack of 128 KiB | `Ok`, no crash |
| `numbers_follow_the_standard` | `-0`, `1e400`, `0.5` · `01`, `.5`, `5.`, `+1`, `0x1` | the first three `Ok`, the others refused |

*Task 2: fields and children.* Switch on `pick_fields_in_one_pass`, `walk_through_the_children` and `make_the_one_line_text`.

| Test | Input | Result |
|---|---|---|
| `picking_equals_reading_the_value` (property) | generated objects, up to 5 random paths that exist or not | each found text, parsed by `serde_json`, equals the value at the path |
| `the_last_of_two_names_counts` | `{"a":{"b":1},"a":2}` with the path `a.b` | `None` |
| `names_are_compared_decoded` | `{"\u0061":1}` with the path `a` | `1` |
| `children_cover_the_text` (property) | generated arrays and objects | the spans, in order, hold exactly the texts of the items |
| `one_line_is_cut_between_characters` | a string of 5,000 `é` | at most `ONE_LINE_MAX_BYTES`, valid UTF-8, `cut` is `true` |
| `one_line_equals_compact_json` (property) | values below 4 KiB written with random white space, without line breaks in strings | the text equals the value without the white space outside strings |

*Task 3: the kind of a file and documents.* Switch on `decide_the_kind_of_a_file`, `open_a_document_and_zoom` and `a_syntax_error_ends_the_document` in `tests/usage_doc.rs`. Create `tests/doc_property.rs`.

| Test | Input | Result |
|---|---|---|
| `a_document_equals_its_parsed_value` (property) | generated arrays and objects without repeated names, read through a `ReadAt` that gives at most 7 bytes for each read | count, keys, starts and texts of all records equal those of `serde_json`; every lookup by `Record`, `Offset` and `Number`, in both directions, too |
| `every_error_ends_after_the_records_before_it` (property) | a generated array, cut at a random byte | every item that a comma follows before the cut is a record, and `syntax_error` has the offset at which `validate` fails |
| `records_are_there_before_the_end` | an array of 1,000 items; the `ReadAt` blocks after 100 KiB | `records` answers with the first items; `Offset` behind `reach` ends with `Pending` |
| `the_member_that_is_being_read_is_listed` | `{"orders":[ …` blocked inside the array | `orders` is a record, its `text_end` is `None`, and it can be opened |
| `text_after_the_root_is_an_error` | `[1] x` | one record, fault `Trailing` at offset 4 |
| `a_scalar_root_is_one_record` | `42` | a list with one record |
| `a_bad_byte_in_a_string_breaks_one_record` | `["a", "\xFF", "b"]` as bytes | three records; `draw` of the second is `Broken` with `NotUtf8` |
| `a_bad_byte_in_a_member_name_breaks_nothing` | `{"a\xFF":1,"b":2}` as bytes | two valid records; `draw` gives the first the key `a�`; no `syntax_error` |

*Task 4: zoom.* Switch on `a_name_that_occurs_twice_depends_on_the_size_of_the_object`.

| Test | Input | Result |
|---|---|---|
| `every_path_leads_to_its_value` (property) | a generated value; every array and object in it, by its path | the records of the container equal the items of the parsed value |
| `a_path_to_nothing_is_gone` | `[Inside{record, [Key("no")]}]`; a path to a number; `ContainerPath::File` | `Error::ContainerGone` each |
| `an_unknown_record_is_a_bad_id` | an offset at which no record starts | `Error::BadId` (the server turns it into `container_gone`) |
| `the_same_container_is_shared` | opened twice, both kept | `Arc::ptr_eq` is true. After both are dropped and it is opened again, it is a new one |
| `a_large_inner_list_is_indexed_on_the_way` | a document with an array above `NESTED_INDEX_ABOVE_BYTES`, made by a `ReadAt` that computes its bytes; root indexed first | opening the array gives `progress().done` at once, without a further read |

*Task 5: rows and opened records.* Switch on `draw_rows`, `open_a_record_or_a_value_inside_it`, `open_a_large_record_in_parts` and `the_size_of_an_opened_record_is_its_size_in_the_file`.

| Test | Input | Result |
|---|---|---|
| `drawing_reads_at_most_1_mib` | a record of 100 MiB, a `ReadAt` that counts bytes | at most `DRAW_CHECK_MAX_BYTES` read; `Unchecked`; `cut` is `true` |
| `an_outline_joined_is_the_text` (property) | records of 1 to 3 MiB without repeated names, with values around `STUB_ABOVE_BYTES` | the parts, with each stub replaced by the text at its path, equal the record |
| `an_outline_is_cut_after_a_member` | an object with 300,000 small members, above 1 MiB | `cut` is `true`; the texts have at most `OUTLINE_MAX_BYTES` and end after a whole member, before its comma |
| `copying_has_a_limit` | `full` for 16 MiB, and for 16 MiB + 1 byte | the text; `Error::TooLarge` with both numbers |
| `a_large_broken_record_shows_its_beginning` | a broken line of 2 MiB | `Content::Beginning` with at most `BEGINNING_BYTES` |
| `reading_can_be_cancelled` | a record of 1 GiB made by a `ReadAt` that sets `cancel` | `Error::Cancelled` |

**Decisions left to the package:** the form of the parser state, so that it can stop and go on at any byte; how a container that is being read is told apart from a finished one; when the index of a large inner container is dropped.

**Pitfalls**

- A value can be larger than memory. Only `scan` may ask for the whole text of a record.
- Bytes that are not UTF-8 inside a string of a record's text break that record. Outside strings they are a syntax error of the document. In the name of a member of the container on screen they are shown as `�` and break nothing: the name is not part of the member's text, so the member is a valid record when its value is valid.
- `BadId` from `Containers::open` also covers an offset that the index has not reached.
- In an object above 64 MiB a path names the first member with a name, otherwise the last. `Picker` never meets that case.

**Done when**

- `cargo test -p bigjson-core --test usage_scan --test usage_doc` prints 4 and 8 passed, 0 ignored.
- `cargo test --workspace`, clippy and fmt are clean.
- Serves acceptance point 2.

**Model:** Opus. **Needs:** phase 0. **Starts from:** `main` after phase 0. **Branch:** `claude/p1-1b-json`.

**Must not:** push to `main`, merge, tag, release, publish, change `design/mockup/`, edit generated files by hand, or add an undeclared dependency without reporting it. The full list is in "Rules for every package".

## Package 1e: Command line, file browsing, preferences

**Goal:** the parts of `crates/bigjson` that know the user's disk: options, folders, path checks, listing, completion, finding a dropped file, copies, preferences. At its end each of them works from tests; the program itself still prints only its version.

**Read first:** spec, section 12 ("Access", "File access", "Preferences", and in "Requests" the lines of `fs.*` and `prefs.*`), sections 13, 14 and 17. Part 2: `protocol/files.rs`. In this plan: "Seams", from "Rust: errors" to "Rust: preferences".

**Files**

- Change: `crates/bigjson/src/cli.rs`, `src/browse.rs`, `src/prefs.rs`, `src/lib.rs` (two new modules); `crates/bigjson-core/src/limits.rs`, for exactly one new constant in its part "opening files, section 14": `COPY_NAME_MAX_BYTES: usize = 255`, with the doc comment "Longest name that is kept for an uploaded copy, for display (spec section 12, "Transport")." You are the only package of wave 1 that touches this file.
- Create: `crates/bigjson/src/failure.rs`, `src/folders.rs`, private modules under `src/browse/`; tests `crates/bigjson/tests/{cli,folders,access,browse,locate,upload,prefs}.rs`
- Must not touch: `src/main.rs`, `src/server.rs`, `src/session.rs`, `src/files.rs`, `src/assets.rs`, `src/protocol/`, any manifest

**Interfaces**

- Consumes: `protocol::{FileKind, FsList, FsListAnswer, FsEntry, FsKind, FsComplete, FsCompleteAnswer, FsRecentAnswer, RecentFile, FsLocate, FsLocateAnswer, LocatedFile, Prefs, PrefsSet, Theme, HistoryEntry, ErrorCode}`; `bigjson_core::error::{Error, ErrorCode}`; `limits::{IDENTITY_PART_BYTES, PATH_COMPLETIONS_MAX, FOLDER_ENTRIES_MAX, RECENT_FILES_MAX, FILTER_HISTORY_MAX, LOCATE_TIME_MAX, LOCATE_DEPTH_START_FOLDER, LOCATE_DEPTH_USER_FOLDERS, UPLOADED_COPY_MAX_AGE, COPY_NAME_MAX_BYTES}`; the last one is yours to add.
- Produces: `Failure`, `Folders`, `Options`, `Access`, `Browser`, `Upload`, `shown_name`, `Store`, exactly as in "Seams".
- `bigjson_core::source` has no bodies yet: 1a writes them at the same time. Hash with `sha2` yourself.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-1-1e-files-and-settings.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: failures and folders.* `src/failure.rs` (unit tests), `tests/folders.rs`:

| Test | Input | Result |
|---|---|---|
| `every_code_of_the_core_has_its_code_here` | every entry of `ErrorCode::ALL` of the core | the JSON text of the protocol code equals `as_str()` |
| `the_message_of_the_core_stays` | `Error::NotFound { path: "a.jsonl" }` | code `not_found`, message `No file at a.jsonl` |
| `under_puts_everything_below_one_folder` | `Folders::under(data, start)` | the three paths of "Seams"; `user` empty; `spotlight` `false` |
| `clearing_empties_both_folders` | files in `index` and `copies`, one in `config` | the first two are empty, the third is untouched; a second call is `Ok` |
| `only_old_copies_are_removed` | copies that are 6 days, 7 days and 8 days old at `now` | 2 removed; the first is still there |
| `a_name_file_goes_with_its_copy` | one old copy with its name file | neither is left, and the count is 1 |

*Task 2: the command line.* `tests/cli.rs`:

| Test | Input | Result |
|---|---|---|
| `every_option_has_its_long_and_short_form` | `-p 5000 --host 0.0.0.0 --no-open --read-only --root a --root b --as jsonl --no-cache --clear-cache -v x.json y` | the fields of `Options`, with two roots and two files |
| `nothing_given_is_the_default` | no arguments | `port`, `host`, `kind` are `None`, all flags `false`, no files |
| `wrong_options_have_exit_code_2` | `--nope`; `--port 70000`; `--as csv`; `--host example.com` | an error whose `exit_code()` is 2 |
| `help_lists_every_option` | `--help` | exit code 0, and each option of spec, section 13, is in the text |

*Task 3: which paths are allowed.* `tests/access.rs`, with real folders in a temporary folder:

| Test | Input | Result |
|---|---|---|
| `without_roots_every_path_is_allowed` | a file anywhere | its canonical path |
| `a_path_outside_is_refused` | root `in/`, file `out/a.json` | `outside_root`, message `<path> is outside the folders given with --root` |
| `a_relative_path_starts_at_the_start_folder` | `start` is not the folder of the test process; the path `a.json`, and the root `in` with `in/a.json` | the files below `start`, for both |
| `dots_do_not_lead_out` | `in/../out/a.json` | `outside_root` |
| `a_link_does_not_lead_out` (Unix) | `in/link` to `out/a.json`, and `in/folder` to `out/` with `in/folder/a.json` | `outside_root` for both |
| `a_link_into_the_root_is_allowed` (Unix) | `out/link` to `in/a.json` | the path of `in/a.json` |
| `a_folder_with_a_longer_name_is_outside` | root `in/`, file `in2/a.json` | `outside_root` |
| `the_folder_of_copies_is_always_allowed` | a file in `copies` with root `in/` | its path |
| `a_missing_path_does_not_say_what_is_outside` | root `in/`, `out/no.json` that does not exist | `outside_root`, not `not_found` |
| `a_root_must_be_a_folder` | a root that is a file; one that does not exist | `not_found` for both, with the two messages |

*Task 4: listing and completion.* `tests/browse.rs`:

| Test | Input | Result |
|---|---|---|
| `folders_come_first_then_names` | `b.json`, `A.jsonl`, `z/`, `note.txt`, `all: false` | `z`, `A.jsonl`, `b.json`: case is ignored in the order; `note.txt` is missing |
| `all_shows_every_file` | the same with `all: true` | `note.txt` is there |
| `the_three_extensions_in_any_case` | `a.JSON`, `b.NdJson`, `c.jsonl`, `d.json5` | the first three |
| `an_empty_path_is_the_start_folder` | `path: ""` | the entries of `start`. With roots that do not hold `start`: those of the first root |
| `the_parent_stops_at_a_root` | a root, a folder in it | `parent` is `null` for the root, the root for the folder |
| `ten_thousand_entries_at_most` | a folder with 10,001 files | 10,000 entries, `cut: true` |
| `a_broken_link_is_listed_without_size` (Unix) | a link to nothing, with `all: true` | `kind: "file"`, `size` and `mtime` `null` |
| `completion_ends_folders_with_a_separator` | prefix `<start>/d` with `data/` and `d.json` | both paths, the folder with `/` at its end (`\` on Windows) |
| `completion_gives_twenty_at_most` | 30 files that fit | 20 paths |
| `completion_shows_nothing_outside` | a prefix outside the roots | no paths |
| `recent_files_keep_their_order` | three paths, one deleted, one outside the roots | two entries, the deleted one with `size: null` |

*Task 5: finding a dropped file.* `tests/locate.rs`:

| Test | Input | Result |
|---|---|---|
| `found_by_hashes_is_sure` | name, size, time and both hashes of a file in a folder of `near` | its path, `sure: true` |
| `without_hashes_it_is_not_sure` | the same without `head` and `tail` | its path, `sure: false` |
| `another_content_is_no_match` | same name, size and time, another byte | no match |
| `two_equal_files_are_both_named` | two copies in two folders | two paths, `sure: true` |
| `a_path_is_named_once` | a file that lies in a `near` folder and below `start` | one path |
| `the_depth_is_counted` | files 4 and 5 levels below `start`; 3 and 4 levels below a folder of `user` | 4 and 3 are found, 5 and 4 are not. A file directly in the folder is at level 1 |
| `downloads_is_searched` | `Folders.user` holds a temporary folder `Downloads` with the file | its path. This is the core of acceptance point 3 |
| `roots_limit_the_search` | the file is outside the roots | no match |
| `the_time_is_kept` (a unit test in `src/browse/`) | the function that reads a folder is replaced by one that sleeps for 10 seconds | an answer after at most 2.5 seconds |

*Task 6: copies.* `tests/upload.rs`:

| Test | Input | Result |
|---|---|---|
| `the_header_never_makes_a_path` | the names `..%2F..%2Fx.json`, `%2Fetc%2Fx.json`, `C%3A%5Cx.json`, `CON.json`, 5,000 letters, a name with a zero byte | the copy lies directly in `copies` each time, under a name that the server chose |
| `the_extension_is_kept` | `a.b.JSONL`, `noextension`, `x.exe%00.json` | the copy ends in `.jsonl`; no extension; `.json` |
| `two_uploads_do_not_meet` | the same name twice | two copies, each with its name file |
| `the_name_is_kept_for_display` | the names `ä b.json`; `a/b.json` and `a\b.json`; one with a control character; one of 5,000 letters, among them `ä`; a copy whose name file was deleted | `shown_name` gives `ä b.json`; `b.json` twice; the name without that character; at most `COPY_NAME_MAX_BYTES`, ending between characters; the last part of the path |
| `a_dropped_upload_leaves_nothing` | `write`, then drop | the folder is empty |
| `only_the_user_can_read_it` (Unix) | a finished copy | permission bits 600; the folder 700 |

*Task 7: preferences.* `tests/prefs.rs`:

| Test | Input | Result |
|---|---|---|
| `defaults_without_a_file` | an empty folder | the defaults of "Seams", no `Failure`, no file written |
| `a_value_is_there_in_the_next_run` | each key of `PrefsSet` once, then `open` again | the same values |
| `two_programs_do_not_lose_changes` | two stores on one folder, one sets `wrap`, the other `theme` | a third store has both |
| `a_damaged_file_gives_defaults_once` | `{` in the file | the defaults and a `Failure` with `internal`; `set` then writes a good file |
| `unknown_keys_stay` | a file with `"later": 1`, then `set` | `later` is still in the file |
| `the_history_has_a_limit` | 210 filters, 20 of them starred; 230 filters, 20 of them starred | all 210 stay, because only 190 are not starred; 220 stay: the 200 newest that are not starred, and the 20 starred |
| `twenty_recent_files` | 25 files, then the third again | 20 paths, the third first |
| `only_the_user_can_read_the_file` (Unix) | after `set` | permission bits 600 |
| `a_folder_that_cannot_be_written` | the folder's path is a file | `set` gives `internal`, and `prefs()` has the new value |

**Decisions left to the package:** the names of the copies; the text of `--help`; the query for `mdfind` (spec, section 22: nobody has proved one; if you have no Mac, ask by file name only, check size, time and hashes yourself, and say in the report that it is untested); the order in which the folders are searched, after `near`.

**Pitfalls**

- A path is made canonical first and checked afterwards, never the other way round.
- Compare paths part by part, not as text: `in2` starts with `in`.
- A file that is allowed when it is checked can be replaced by a link before it is opened. Return the canonical path, and let the caller open exactly that.
- On Windows the canonical form of a path can have a prefix that users do not know. Paths that are shown must not have it; the check itself uses the canonical form.
- `mtime` of `fs.locate` is in whole milliseconds. Compare the time of the file after cutting it to milliseconds.
- `getrandom` gives the random names. `rand` is not declared.

**Done when**

- `cargo test -p bigjson` passes with the seven test files above.
- `cargo test --workspace`, clippy and fmt are clean.
- Serves acceptance points 3 and 4.

**Model:** Opus. **Needs:** phase 0. **Starts from:** `main` after phase 0. **Branch:** `claude/p1-1e-files-and-settings`.

**Must not:** push to `main`, merge, tag, release, publish, change `design/mockup/`, edit generated files by hand, or add an undeclared dependency without reporting it. The full list is in "Rules for every package".

## Package 1f-1: What belongs to the tab

**Goal:** the page connects, opens files, keeps windows of records, and remembers a place for each container. At its end `npm run dev` shows the page skeleton on the demo server, with the one-line texts of the first window.

**Read first:** spec, sections 5, 7, 12 (all), 15, and the rows of 17 with `bad_id`, `container_gone`, `not_open` and the lost connection. UI reference, sections 1, 2, 4 and 14. Part 4: tasks 2, 5, 6 and 8, and "Decisions made in this part". The preview modules `session.js`, `files.js`, `dom.js`, `format.js`, the class `FoldState` in `lines.js`, and `design/mockup/index.html` with `css/tokens.css` and `css/app.css`. In this plan: "Between the page and the server" and all TypeScript parts of "Seams".

**Files**

- Create in `web/src/`: `boot.ts`, `app.ts`, `layout.ts`, `dom.ts`, `format.ts`, `paths.ts`, `limits.ts`, `folds.ts`, `backend.ts`, `socket.ts`, `client.ts`, `windows.ts`, `files.ts`, `session.ts`, `styles/tokens.css`, `styles/layout.css`; the stubs `dataview.ts`, `panels.ts`, `styles/data.css`, `styles/panels.css`, `styles/layers.css`; in `web/src/demo/`: `backend.ts`, `indexing.ts`, `handlers/record.ts`, `handlers/hint.ts`
- Create in `web/test/`: `paths.test.ts`, `folds.test.ts`, `format.test.ts`, `client.test.ts`, `socket.test.ts`, `windows.test.ts`, `session.test.ts`, `layout.test.ts`, `demo-indexing.test.ts`, `demo-record.test.ts`
- Change: `web/index.html`, `web/demo.html`, `web/src/main.ts`, `web/src/demo/{main,server}.ts`, `web/src/demo/handlers/{view,cancel}.ts`, `web/test/limits.test.ts`
- Delete: `web/src/demo/page.ts`, `web/src/demo/demo.css`, `web/test/page.test.ts` (the small page of part 4; the product page replaces it)
- Must not touch: `web/src/protocol/`, `web/src/transport.ts`, `web/src/demo/{data,text}.ts`, `crates/`

**Interfaces**

- Consumes: `Transport`, `ConnectionState`, `Op`, `Fields`, `EventName`, `EventOf`, `ServerMessage` of `web/src/transport.ts`; `DemoServer`, `createDemoTransport`, `Handler`, `Handlers`, `Refusal`, `Call` of part 4; all protocol types.
- Produces: everything in the TypeScript code blocks of "Seams" except the bodies of `mountDataView` and `mountPanels`. Also `h()` and the key labels of `dom.js` in `dom.ts`, and the number, size, percent and time texts of `format.js` in `format.ts`, with the same names as in the preview.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-1-1f-1-tab-state.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: small modules.*

| Test | Input | Result |
|---|---|---|
| `a path inside a record`, one for each row of the table in "Seams" | a record of the file, of a list, of an object | the container path of the row; `null` when `number` or `key` is missing |
| `a path as text` | `["user","email"]`, `["items",0]`, `["user-agent"]`, `["a\"b"]` | `user.email`, `items[0]`, `."user-agent"`, `."a\"b"` |
| `folds as in the preview` | depth 2, collapsed; `setOpen`, `openFully`, `setAll`, `showInFull` | `isOpen` and `isFull` as in `design/mockup/js/lines.js`; `setAll` drops what was opened by hand but not what is shown in full |
| `numbers from the file keep their digits` | `9007199254740993` | `9,007,199,254,740,993`, without turning it into a JavaScript number |
| `limits equal the Rust file` | `web/src/limits.ts` | the values of `UI_PREFETCH_SCREENS`, `UI_WINDOW_CACHE_RECORDS`, `UI_ONE_LINE_CHARS`, `UI_ONE_LINE_CHARS_WRAPPED`, `RECONNECT_INTERVAL`, `RECONNECT_TIME_MAX`, `IDENTITY_PART_BYTES` in `limits.rs` |

*Task 2: the client.* With fake timers and a transport made by hand:

| Test | Input | Result |
|---|---|---|
| `hello comes first` | a request before the connection is open | `hello` is the first message, then the request |
| `answers find their request` | two requests, answered in the other order | each promise gets its own answer |
| `an error with re rejects` | `error` with `re` and `not_found` | `RequestError` with that code; listeners of `error` are not called |
| `an abort sends cancel` | `signal` is aborted | one `cancel`; the promise rejects with `cancelled` |
| `late records belong to their window` | an answer with `pending`, two `view.records` | three calls of `part`, the last with `end: null` or `"end"` |
| `records that come before the answer is read are kept` | `view.records` right behind the answer, in the same turn | the parts arrive in order |
| `a lost connection is tried again` | the connection closes; the third try works, the same `run` | tries 1 second apart; waiting requests reject with `disconnected`; the state goes `reconnecting`, then `open` |
| `another run stops the page` | the same with another `run` | `stopped`, no further try |
| `after five seconds it stops` | no try works | `stopped` after 5 seconds |
| `another version reloads once` | `hello` with another `version`, twice | one call of the reload function, none the second time |

*Task 3: the socket and the start of the page.*

| Test | Input | Result |
|---|---|---|
| `the address is that of the page` | `location.host` is `localhost:9999` | `ws://localhost:9999/ws` |
| `an upload sends the name encoded` | a file `ä b.json` | `POST /upload` with `X-File-Name: %C3%A4%20b.json`; the promise gives `path` |
| `a failed upload has its reason` | status 500 with `{"code":"upload","message":"…"}` | `RequestError` with both |
| `an upload can be stopped` | the `signal` is aborted while the request runs | the request is ended; `RequestError` with `cancelled` |
| `the token leaves the address bar` | `/?t=abc` | `/`, through `history.replaceState` |
| `the theme of the system counts without a choice` | no `data-theme`, the system prefers light | `data-theme="light"`; with a `data-theme` from the server nothing changes |
| `the page has every element` (happy-dom) | `buildLayout` | every id of `design/mockup/index.html` that phase 1 needs, once; none of `modes`, `query-box`, `schema-bar`, `bulk-edit`, `filter-error`, `count-progress`, `suggest`, `pending`, `drawer`, `st-filter` |
| `the tag for the theme is there once` | `web/index.html` as text | `<html lang="en">` once |

*Task 4: the demo server answers more.*

| Test | Input | Result |
|---|---|---|
| `indexing in steps` | `new DemoServer({indexing: {steps: 4, every: 10}})` | `index.progress` 4 times, the last with `done: true`; before that, numbers behind the indexed part come with `estimate` |
| `a number that is not indexed is pending` | the same, `{number: 900000}` | `pending`, then `view.records`; `cancel` ends it with `cancelled` |
| `a document shows its indexed part only` | `orders.json` with `indexing` | windows end with `pending` at the indexed part |
| `without the option nothing changes` | `new DemoServer()` | the tests of part 4 pass unchanged |
| `a record opens` | `record.get` for a record, a `path`, a broken line, an unknown id | text; text of the value; text with `reason`; `bad_id` |
| `a large record opens in parts` | a sample record above `openWhole` | an outline with stubs; `record.get` with the `path` of a stub gives its text |
| `cancel stops a record` | `record.get` with a `delay`, then `cancel` | `cancelled` |

*Task 5: the window cache.* On the demo server, with and without `indexing`:

| Test | Input | Result |
|---|---|---|
| `neighbours in file order` | walk 1,000 records down with `next`, then up | the ids that the server has, in order; `end` at both ends |
| `it fetches ahead` | `look` with less than 2 screens left below | one `view.window` in that direction, not two |
| `it forgets far records` | walk over 10,000 records | at most 3,000 in the cache, and always those on screen |
| `the newest search wins` | five `seek` with fractions, one after the other, while the first is on its way | two requests: the first and the fifth; only the fifth calls `found` |
| `a search for a number is cancelled` | `seek` for a number that waits, then a fraction | `cancel`, then the fraction |
| `an unknown record is asked for by fraction` | the server answers `bad_id` | a window at the fraction of the last place, no message to the user |
| `numbers are corrected after the index` | estimates on screen, then `done: true` | the records on screen are asked for again and have exact numbers; estimates that are not on screen are dropped |
| `a cut record is opened once` | `opened` twice for a cut record; `opened` for one that is not cut | one `record.get`; none |
| `an opened record learns whether it is valid` | `opened` for a record with `valid: null`, answered with `valid: false` and a reason, and for another one with `valid: true`; `opened` for a record with `valid: false` and a reason of its own | `record(id)` has `valid` and `reason` of the answer, `valid: true` without a reason, and `onChange` was called for both; the third keeps its own reason |
| `an outline opens its stub` | `opened(id, path)` | the text of the stub |
| `an error row at the end` | a view with a `syntaxError` | `syntaxError` is set when the end was reached |
| `a failed window is reported` | `view.window` is answered with `read_failed`; then `next` 10 times; then `look` with another top record. The same for a `seek` | one call of `onFailure` with that code, no further request for the 10 calls, one after `look`; `found` is not called and `seeking` is `false`. `bad_id` and `cancelled` cause no call |
| `a search that waits is sent after a failure` | `seek` with fraction 0.2, then with 0.9 while the first is on its way; the first is answered with `read_failed` | one call of `onFailure`; the second request is sent; only its `found` is called |

*Task 6: files, places, the session.*

| Test | Input | Result |
|---|---|---|
| `the open files are there at the start` | two files on the server | two tabs, the first is active, its view is open |
| `each container keeps its place` | scroll, zoom into `orders`, scroll, `up`, zoom in again | anchor, current line and folds of both places come back. This is the core of acceptance point 2 |
| `zoom goes through every level` | a list in a member of an item of a list | the breadcrumb has a crumb for each level; `up` goes up one |
| `a container that is gone` | `container_gone` for a place | the nearest container around it that opens, and the notice `This part of the file is gone.` |
| `opening an open file shows it` | `openFiles` with its path | the same tab becomes active |
| `one bad path of three` | `openFiles` with one missing path | two files are open, the last is active; one error is returned |
| `closing shows the next file` | close the active file of three | the file now at that position, or the last |
| `a reload keeps the fraction` | `file.reload` by another tab, so `not_open` | a new view at the same fraction |
| `an error event becomes a notice` | `error` without `re` | the topic `notice` with its message |
| `a failed window becomes a notice` | `read_failed`, `internal`, `disconnected` for a window | the topic `notice` with the server's message for the first two, and the rows stay; no notice for the third |
| `a better profile is fetched again` | `profile.ready` for the container on screen, then for another one | one more `profile.get`, then none |
| `the focus is told to the server` | the page becomes visible and gets the focus, both at once; then the same with no file open | one `view.hint` with `focus: true` for the view on screen; none |
| `a lost connection keeps the places` | the connection is lost and found, the same `run` | the views are opened again; anchors and folds are unchanged |
| `settings are stored` | `toggleLook`, `setTheme`, `foldAll(true, Infinity)` | `prefs.set` with `wrap`, `theme` and `depth: null`; without that handler nothing is shown |
| `the copied text is that of the file` | `copyValue` with `json` for a record and for a string in it | `record.get` with `full: true`; the clipboard has the text unchanged, the string with its quotes |
| `a value is copied without its quotes` | `copyValue` with `value` for the string `"a\"b"`, an object, a broken record | `a"b`; the JSON text as in the file; the text of the line |
| `a fetched text is written inside the click` | `copyValue`, with the answer of `record.get` held back; then a browser that takes no promise there | `navigator.clipboard.write` is called before the answer arrives, and its promise gives the text; then `writeText` after the answer |
| `copying can fail` | the server says `too_large`; the clipboard refuses | the server's message, which names the size and the limit; `The browser did not allow copying` |

**Decisions left to the package:** the size of a window that is asked for; when a view that is not on screen is closed on the server (its place must stay); how topics are put together so that one action draws once.

**Pitfalls**

- `estimate`, `index.progress` and `pending` never occur in the demo of phase 0. All three must work.
- An id is text. Never compare two ids as numbers: from phase 3 on, inserted records have ids such as `n12`.
- A member whose name is not valid UTF-8 cannot always be reached by a path, wherever on the path it stands. In a container that is not the file itself, the same holds for a member whose name is longer than 4 KiB. The request can end in `container_gone`. A record of the file's own container is not affected, because it is named by its id. This limit is accepted: write no code and no test for it.
- The page takes its limits from the answer to `hello`. `web/src/demo/limits.ts` is for the demo only.
- Safari lets a page write to the clipboard only inside the user's click (remembered, not checked on 2026-12-23). `copyValue` first asks the server, so a `writeText` after the answer comes too late there. Start the write inside the click and give it a promise: `navigator.clipboard.write([new ClipboardItem({ 'text/plain': promise })])`. Where a browser does not take a promise there, fall back to `writeText` after the answer. A refusal still gives the notice. When the server refuses, the notice is the server's message, not that of the clipboard.
- `erasableSyntaxOnly` is on: no `enum`, no parameter properties. `exactOptionalPropertyTypes` is on: leave a field out instead of setting it to `undefined`.
- `web/test/page-safety.test.ts` refuses inline scripts and styles, and files outside `index.html` and `assets/`. `web/test/shipped.test.ts` refuses the demo in the bundle.
- Style sheets are linked in the HTML files, not imported from TypeScript.

**Done when**

- In `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build` pass.
- `npm run dev`, then `/demo.html`: the skeleton with the one-line texts of `events-2026-12.jsonl`.
- Serves acceptance points 1 and 2.

**Model:** Opus. **Needs:** phase 0. **Starts from:** `main` after phase 0. **Branch:** `claude/p1-1f-1-tab-state`.

**Must not:** push to `main`, merge, tag, release, publish, change `design/mockup/`, edit generated files by hand, or add an undeclared dependency without reporting it. The full list is in "Rules for every package".

## Package 1h: npm packages and release workflow

**Goal:** `cargo xtask npm` turns built binaries into npm packages that start with `npx`, and a workflow does it for all five platforms. At its end the packed packages run on the session's own system. Nothing is published.

**Read first:** spec, sections 3 and 16; section 18, "CI"; section 19, phase 1, acceptance point 5. Part 5: `ci.yml` and its decisions. `xtask/src/npm.rs` as phase 0 left it. In this plan: "Seams", the rows "Version" and "Page theme".

**Files**

- Create: `npm/names.json`, `npm/launcher/bin/bigjson.js`, `npm/launcher/README.md`, `npm/smoke.mjs`, `npm/registry.mjs`, `npm/test/launcher.test.mjs`, `.github/workflows/release.yml`, `xtask/tests/npm.rs`, private modules under `xtask/src/npm/`
- Change: `xtask/src/npm.rs`, `xtask/Cargo.toml` (`serde_json` becomes a normal dependency), `README.md` (the row `npm/`)
- Must not touch: `ci.yml` (1d changes it), `web/`, `crates/`

**Interfaces**

- Consumes: the binary `bigjson` of `cargo build --release -p bigjson`. In wave 1 it only prints its version, whatever its arguments are.
- Produces:
  - `npm/names.json`: `{"package": "bigjson", "platformScope": "@bigjson"}`. **The only place with the names.** The launcher reads the names of the platform packages from `optionalDependencies` of its own `package.json`: it takes the entry that ends in `/<platform>-<cpu>`.
  - `cargo xtask npm --binaries <DIR> --out <DIR> [--only <PLATFORM>]`. `<DIR>/<PLATFORM>/bigjson` (`bigjson.exe` for Windows) with the platforms `darwin-arm64`, `darwin-x64`, `linux-x64`, `linux-arm64`, `win32-x64`. It writes one folder for each package, ready for `npm pack`: `<out>/bigjson/` and `<out>/<PLATFORM>/`. Exit code 0; 1 when a binary is missing or a file cannot be written; 2 for wrong options.
  - `node npm/smoke.mjs --packages <DIR> --level version|start [--file <FILE>]`. Exit code 0 or 1. 1i uses the level `start`.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-1-1h-npm.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: assembling.* `xtask/tests/npm.rs`, with small text files as binaries:

| Test | Input | Result |
|---|---|---|
| `six_packages_are_written` | five binaries | six folders. Each `package.json` has the version of the workspace, the licence `MIT` and the repository |
| `a_platform_package_holds_only_its_binary` | the same | `package.json`, `LICENSE` and the binary, with `os` and `cpu` as in the table of npm: `darwin`, `linux`, `win32`; `arm64`, `x64`. On Unix the binary has the permission bits 755 |
| `the_main_package_names_the_others` | the same | `optionalDependencies` has the five names with exactly the same version; `bin` is `{"bigjson": "bin/bigjson.js"}`; `engines.node` is `>=18`; there is no key `scripts` |
| `the_names_come_from_one_file` | `names.json` with `@example/bigjson` and `@example` | the names follow; the command is still `bigjson` |
| `a_missing_binary_is_named` | four binaries | exit code 1, the platform in the message, nothing left in `<out>` |
| `one_platform_is_enough_to_try` | `--only linux-x64` | two folders; the main package still names all five |
| `all_versions_are_the_same` | the version in the root `Cargo.toml`, in `web/package.json` and in `web/package-lock.json` | equal |

*Task 2: the launcher.* `npm/launcher/bin/bigjson.js`, plain JavaScript for Node 18, no dependency. `npm/test/launcher.test.mjs`, run with `node --test "npm/test/*.test.mjs"` (the form with a folder fails on Node 24), against a platform package made in a temporary folder whose "binary" is a script:

| Test | Input | Result |
|---|---|---|
| `passes arguments and output on` | `a "b c" --x` | the script gets the three arguments; its output is that of the launcher |
| `returns the exit code` | a script that ends with 3 | 3 |
| `passes signals on` (Unix) | an interrupt signal to the launcher | the script gets it; the launcher ends as the script does |
| `names the platforms when none fits` | no platform package | exit code 1; the message names the five platforms and `https://github.com/nullseal/bigjson/issues` |

CI runs these tests from wave 2 on: 1d adds the step to `ci.yml`.

*Task 3: the smoke test.* `npm/smoke.mjs` packs the folders with `npm pack` and installs them from a registry of its own: `npm/registry.mjs`, a small HTTP server on `127.0.0.1` that answers only for the packages of `<DIR>` and 404 for everything else. It sets the registry, an empty cache folder and an empty folder for global packages through environment variables, so the names of the packages never leave the computer, and nothing stays behind.

- Level `version`: `npx --yes <package> --version` prints `bigjson <version>`. The same after `npm install -g`. Both also with install scripts turned off.
- Level `start`: `npx --yes <package> --no-open <file>` prints a link; the link gives status 200 and a page with a `<script`; an interrupt ends it. On Windows the process is ended instead.
- Both levels fail when a packed platform package is larger than 10 MB.

*Task 4: the workflow.* `.github/workflows/release.yml`, on `workflow_dispatch` and on tags `v*`. Permissions: `contents: read`.

| Job | Runner | Does |
|---|---|---|
| `ui` | `ubuntu-24.04` | builds `web/dist`, uploads it |
| `build` (five) | `macos-26` for `darwin-arm64`, `macos-26-intel` for `darwin-x64`, `ubuntu-24.04` for `linux-x64` (`x86_64-unknown-linux-musl`), `ubuntu-24.04-arm` for `linux-arm64` (`aarch64-unknown-linux-musl`), `windows-2025` for `win32-x64` | downloads `web/dist`, runs `cargo test --workspace --release`, builds with `--release`, uploads the binary. On Linux it fails when the binary is not static |
| `assemble` | `ubuntu-24.04` | downloads the binaries, `cargo xtask npm`, `npm pack`, uploads six `.tgz` files |
| `smoke` (five) | the same five runners | `node npm/smoke.mjs --level version`. 1i raises it to `start` |
| `publish` | `ubuntu-24.04` | see below |

The job `publish` needs `smoke`. It runs only when the repository variable `NPM_PUBLISH` is `yes` **and** the run belongs to a tag `v*`. It uses the environment `npm`, in which the owner sets the required approval. It has the permission `id-token: write`. It publishes the five platform packages first and the main package last. The variable is not set, so the job is skipped until the owner acts. **No session sets it, creates a tag, or creates the environment.**

What changes with the owner's answers (spec, first page):

| Answer | Lines that change |
|---|---|
| a: the name `bigjson` cannot be had | the two values in `npm/names.json`, the command `npx bigjson` in `README.md` and `npm/launcher/README.md`, and, from wave 2 on, `START_COMMAND` in `web/src/banner.ts` |
| a: only the scope `@bigjson` cannot be had | `platformScope` in `npm/names.json` |
| d: the repository becomes public | one line, `NPM_CONFIG_PROVENANCE: 'true'`, in the `env` of the job `publish`; and in `ci.yml` the expression of `matrix.os`, if pull requests shall run on all systems |
| d: it stays private | nothing. The packages then have no provenance |

Write this table into the pull request too, with line numbers.

**Decisions left to the package:** how the main folder is called when the name has a scope (it stays `bigjson`); how the launcher waits for the program; whether the build needs `musl-tools` on the runner (try without, and write down the result).

**Pitfalls**

- Trusted publishing needs npm 11.5.1 or later, Node 22.14.0 or later, a GitHub-hosted runner and `id-token: write`. It is set up in the settings of each package, so a package must exist first. A configuration made after 2026-09-03 allows only `npm stage publish`, unless `npm publish` is ticked. It expires when nothing is published within 2 days.
- Provenance is not supported for a private repository.
- One run of the workflow costs about 2 US dollars while the repository is private, most of it for the two macOS systems (an estimate: 30 macOS minutes at 0.062). Do not start it. The coordinator starts it once, after 1i is merged.
- Never ask npm for the names `bigjson` or `@bigjson`, not even to see whether they are free. That waits for the owner's word.
- The cache action comes after the toolchain is installed.

**Done when**

- `cargo test -p xtask --test npm` and `node --test "npm/test/*.test.mjs"` pass.
- On your own system: `cargo build --release -p bigjson`, put the binary into `target/npm-in/<PLATFORM>/`, `cargo xtask npm --binaries target/npm-in --out target/npm --only <PLATFORM>`, then `node npm/smoke.mjs --packages target/npm --level version` ends with code 0.
- `cargo test --workspace`, clippy and fmt are clean.
- Serves acceptance point 5.

**Model:** Sonnet. **Needs:** phase 0. **Starts from:** `main` after phase 0. **Branch:** `claude/p1-1h-npm`.

**Must not:** push to `main`, merge, tag, release, publish, change `design/mockup/`, edit generated files by hand, or add an undeclared dependency without reporting it. The full list is in "Rules for every package". Above all: publish nothing, and create no tag.

## Package 2a: Conditions engine (phase 2, built alongside)

**Goal:** `bigjson-core` compiles the filter language, tests a record, and analyses a text while it is typed. At the end of its last task all 319 cases of the cases file pass.

**Read first:** the whole Conditions reference; section 14 wins over all others. Spec, section 8, "The language" and "Testing one record". Part 1: `cond.rs`, `truth.rs`, `path.rs`, `profile.rs`, `formats.rs`, `scan.rs` with all doc comments, and `tests/usage_cond.rs`, `tests/conditions.rs`.

**Files**

- Change: `crates/bigjson-core/src/cond.rs`, `crates/bigjson-core/tests/conditions.rs`
- Create: private modules under `src/cond/`, among them the test module `property_tests.rs`; in task 5 `crates/bigjson-core/tests/cond_property.rs`
- Switch on in `tests/usage_cond.rs`, in the first pull request, the three tests that never call `Condition::test`: `say_what_is_wrong` and `say_what_a_condition_reads` (task 2), `analyse_a_text_while_it_is_typed` (task 4)
- Switch on in task 5 the three that do: `test_records`, `test_a_record_that_is_too_large`, `test_a_member_and_an_inserted_record`
- Must not touch: `scan`, `formats`, `profile` (task 5 has an exception), `tests/conditions/cases.json`, any manifest, any public signature

**Interfaces**

- Consumes: `scan::{Picker, validate, children, decode_string}` (body: 1b), `formats::{Format, day_exists}` (body: 1c), `profile::Profile` as plain data, `truth::Truth`, `limits::{CONDITION_MAX_DEPTH, HINT_MAX_DISTANCE, TOP_VALUES_MAX, TESTED_RECORD_MAX_BYTES}`.
- Produces, for phase 2: `cond::{compile, analyze}`, `Condition::{test, reads, highlights}`.

**Two pull requests.** The bodies of `scan` come with 1b in wave 1, and those of `formats` with 1c in wave 2. So tasks 1 to 4 reach both only through one private trait in `src/cond/`, which the unit tests implement with `serde_json` and with simple tables. Until task 5 the real side of the trait has the body `todo!("package 2a, last task")`, so that `Condition::test` compiles and the evaluator is not unused code. Files in `tests/` see only the public interface, so no test there may call `Condition::test` before task 5. Tasks 1 to 4 end in the first pull request, in wave 1. Task 5 is a second one, from `main` after wave 2, on the branch `claude/p1-2a-conditions-join`.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-1-2a-conditions.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: tokens and errors of the lexer.* Unit tests: `every_token_kind` (one text for each kind of Conditions reference, section 2), `the_first_bad_token_wins` (`a # "x` gives the `#`), `a_hyphen_after_a_letter` and `a_hyphen_after_a_digit` (the four rows of the table in 14.1, with their spans), `a_slash_after_an_operand_divides` (`a / 2` and `a matches /2/`), `spans_count_utf16` (`"😀" == #` gives the span 8 to 9).

*Task 2: the parser.* Switch on `say_what_is_wrong` and `say_what_a_condition_reads`. Unit tests: `precedence` (`not a == 1 and b or c`, `-2 * 3 + 4 == -2`, `10 - 1 - 3 == 6`), `every_message_of_section_12` (each row of 12.1 and 12.2 with its trigger, message and span), `the_hints` (the rules of 12.3, with `a is and`, `lenght(a)`, `msg contain "x"`), `two_hundred_levels` (200 parentheses compile, 201 do not), `the_smallest_integer_is_exact` (`-9223372036854775808`).

*Task 3: testing.* Everything here is a unit test below `src/cond/`, with the private trait: `three_values` (all 9 combinations of `and` and `or`, and `not`), `every_operator_with_a_fan` (each row of the table in 7.3 on `[]`, one item and two items), `integers_are_exact` (14.3), `arithmetic_without_a_number` (14.1: `a / 0 != 1` is false, `not (a / 0 == 1)` is true). In `src/cond/property_tests.rs`: `equals_a_plain_evaluation` (property, 2,000 cases): generated conditions on generated records, compared with a slow evaluator in the test that works on parsed values.

*Task 4: the editor.* Switch on `analyse_a_text_while_it_is_typed`. Unit tests: `every_place_of_section_13` (each row of 13.2 with what 13.3 offers), `operators_fit_the_field` (13.4), `it_never_fails` (property: any text and any cursor; no panic, tokens do not overlap), `a_whole_profile_has_exact_shares` (no `≈`).

*Task 5, after wave 2: joining.* The private trait gets its real side: `Picker`, `Format` and `day_exists`. Switch on `test_records`, `test_a_record_that_is_too_large` and `test_a_member_and_an_inserted_record`. Create `tests/cond_property.rs` with `equals_a_plain_evaluation_from_outside`: the same property through `compile` and `Condition::test`. `tests/conditions.rs` gets `every_case_gives_its_result`: all 319 cases, run as record 1 of a list; a failure prints the condition, the record, the expected and the found result. It checks that 164 are true, 112 false and 43 errors. When a case shows a fault in `scan`, `formats` or `profile`, this task may mend it, as a commit of its own that the report names. In wave 3 no other package changes these three modules; the coordinator may pass you a fault that 1i found in them.

**Decisions left to the package:** the form of the syntax tree; how the fields that a condition names are shared out to `Picker`, for paths with `[*]` and negative positions, which `Picker` does not know.

**Pitfalls**

- "No number" is false for every operator, also `!=`. A missing path is true for `!=`, `not in` and `is not`.
- Unknown is decided on the text of the condition, not on the data.
- Offsets are UTF-16 units; Rust counts bytes.
- The Unicode mode of the `regex` crate stays on for `matches`, and off for the formats.
- The core has no `serde_json` outside its tests.

**Done when**

- First pull request: `cargo test --workspace`, clippy and fmt are clean. `cargo test -p bigjson-core --test usage_cond` prints 3 passed and 3 ignored; the passed ones are `say_what_is_wrong`, `say_what_a_condition_reads` and `analyse_a_text_while_it_is_typed`.
- Second pull request: `cargo test -p bigjson-core --test usage_cond --test conditions --test cond_property` passes with 0 ignored.
- Serves acceptance point 1 of phase 2. Phase 1 does not need it.

**Model:** Opus. **Needs:** phase 0; task 5 needs 1b and 1c. **Starts from:** `main` after phase 0; task 5 from `main` after wave 2. **Branch:** `claude/p1-2a-conditions`, then `claude/p1-2a-conditions-join`.

**Must not:** push to `main`, merge, tag, release, publish, change `design/mockup/`, edit generated files by hand, or add an undeclared dependency without reporting it. The full list is in "Rules for every package".

## Package 1c: Formats and field profile

**Goal:** `bigjson-core` says whether a text is an email, a date and so on, and describes the fields of a container from a sample. At its end the usage tests of `formats` and `profile` pass.

**Read first:** spec, section 8, "Field profile and suggestions" and "Object containers"; Conditions reference, sections 6.2, 14.3, 14.7 and 14.8. Part 1: `formats.rs` and `profile.rs` with all doc comments.

**Files**

- Change: `crates/bigjson-core/src/formats.rs`, `crates/bigjson-core/src/profile.rs`
- Create: private modules under `src/profile/`; `crates/bigjson-core/tests/profile_sample.rs`
- Switch on: `tests/usage_formats.rs`, `tests/usage_profile.rs`
- Must not touch: every other file of the core, any manifest

**Interfaces**

- Consumes: `Container` (`index`, `progress`, `extent`, `records`, `bytes`), `Lines::new` (1a), `doc::Containers`, `scan::{validate, children, decode_string}` (1b), `limits::{SAMPLE_PLACES, SAMPLE_RECORDS_PER_PLACE, SAMPLE_PLACE_MAX_BYTES, SAMPLE_AFTER_INDEX_UNDER_BYTES, SAMPLE_MAX_RECORDS, TOP_VALUES_MAX, DISTINCT_VALUES_MAX, PROFILE_FORMAT_MIN_SHARE, NUMBERS_PERCENTILE, LISTED_MEMBERS_MAX, TESTED_RECORD_MAX_BYTES}`.
- Produces, for 1d: `profile::profile(&dyn Container, &Cancel) -> Result<Profile, Error>`. For 2a: `Format::matches`, `formats::day_exists`.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-1-1c-profile.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: formats.* Switch on `test_a_text` and `test_a_day`. Unit tests in `formats.rs`:

| Test | Input | Result |
|---|---|---|
| `only_ascii_digits_count` | `١٢٣` for `int` and `numeric` | `false` |
| `a_date_must_exist` | `2028-02-29`, `2026-02-29`, `2026-02-30` | `true`, `false`, `false` |
| `a_zone_has_limits` | `2026-12-15T08:30:00+23:59`, `…+24:00`, `…08:30:60Z` | `true`, `false`, `true` |
| `an_address_has_no_leading_zeros` | `0.0.0.0`, `01.2.3.4`, `1.2.3.4.`, `256.1.1.1` | `true`, then three times `false` |
| `space_is_that_of_javascript` | `a\u{FEFF}@example.com`, `a\u{0085}@example.com` | `false`, `true` |

*Task 2: the sample.* `tests/profile_sample.rs`:

| Test | Input | Result |
|---|---|---|
| `a_small_container_is_read_whole` | 20,000 records below 64 MiB | `sampled` 20,000, `whole` `true` |
| `one_record_more_is_sampled` | 20,001 records of 100 bytes | `sampled` at most 20,000, `whole` `false` |
| `a_large_file_needs_no_index` | lines above 64 MiB, `index` never called | `Ok`, `provisional` `false`, `progress().bytes` is 0 |
| `a_document_that_is_not_indexed_is_provisional` | a document above 64 MiB whose index is blocked by its `ReadAt` | `provisional` `true`, only records from the start |
| `places_do_not_overlap` | 1,000 records of 100 KiB | no record is counted twice; no place has more than 1 MiB |
| `the_sample_can_be_cancelled` | `cancel` is set before the call | `Error::Cancelled` |

*Task 3: fields, values, members.* Switch on `profile_a_list` and `profile_an_object`. Unit tests in `profile.rs`, each with one JSONL text:

| Test | Input | Result |
|---|---|---|
| `broken_records_count_only_in_sampled` | 3 good lines and 1 broken one | `sampled` 4, `presence` of a common field 1 |
| `shares_inside_an_array_are_of_the_objects` | `{"items":[{"a":1},{"b":1}]}` | `items[].a` has `presence` 0.5; `items[]` is not listed |
| `whole_and_fraction_numbers_are_one_type` | `1` and `1.5` | one type `Number` with share 1; with `1` and `1.0`: `Integer` |
| `numbers_keep_their_text` | `9007199254740993` and `1.0` | `maximum` is `9007199254740993`, `minimum` is `1.0` |
| `too_many_values_list_none` | 51 different texts; 50 different texts | `values` is empty; it has 12 entries |
| `a_format_needs_nine_of_ten` | 9 emails and 1 other text; 8 and 2 | `Some((Email, 0.9))`; `None` |
| `a_thousand_members_are_listed` | an object with 1,000 members, and one with 1,001 | `Some` with 1,000 entries; `None` |

**Decisions left to the package:** the data structure that keeps the first-seen order; how much memory a field with many different values may use before it lists none.

**Pitfalls**

- In the `regex` crate `\d` and `(?i)` match more than ASCII by default. Write the classes out, or turn Unicode mode off (Conditions reference, section 6.2).
- `profile` waits for the index of a small container. The server calls it on a blocking thread.
- `mix` and `≈` are words of the UI. They are not in the core.

**Done when**

- `cargo test -p bigjson-core --test usage_formats --test usage_profile` prints 2 and 2 passed, 0 ignored.
- `cargo test --workspace`, clippy and fmt are clean.
- Serves no acceptance point directly; the field list of the release needs it.

**Model:** Sonnet. **Needs:** 1b, and 1a for tests with lines. **Starts from:** `main` after wave 1. **Branch:** `claude/p1-1c-profile`.

**Must not:** push to `main`, merge, tag, release, publish, change `design/mockup/`, edit generated files by hand, or add an undeclared dependency without reporting it. The full list is in "Rules for every package".

## Package 1d: Server

**Goal:** `bigjson big.jsonl` starts, prints a link, and answers every request of phase 1 over the WebSocket, for that link and for nobody else. At its end the page of `web/` can be opened in a browser on a real file.

**Read first:** spec, sections 4, 5, 6 ("Index cache", "How much of a record is sent", "Changes on disk"), 7, 12, 13, 17, and 18 ("Server"). Part 1: `container.rs`, `doc.rs`, `source.rs`, `jsonl.rs`, `profile.rs`. Part 2: all protocol files and "Decisions made in this part". Part 5: `ci.yml`. In this plan: all of "Seams" except the TypeScript parts.

**Files**

- Change: `crates/bigjson/src/{main,server,session,files,assets}.rs`, `crates/bigjson/Cargo.toml` (rayon, if-addrs), the root `Cargo.toml` (if-addrs), `Cargo.lock`, `crates/bigjson/tests/version.rs` (it runs the program with `--version`), `.github/workflows/ci.yml`, `README.md` (the build order)
- Create: private modules under `src/server/`, `src/session/`, `src/files/`; tests `crates/bigjson/tests/{security,start,requests,windows,watch,assets}.rs` and the helper `crates/bigjson/tests/support/mod.rs`
- Must not touch: what 1e wrote (a fault in it is reported, and mended only when a test shows it), `bigjson-core`, `src/protocol/`, `web/`, with one exception:
- **Two comments of the protocol.** The comment of `FilesUpdated` in `src/protocol/events.rs` gets the fifth cause: a file grew. The comment of `OpenFile.name` in `src/protocol/files.rs` says: the last part of the path, or, for a copy, the name it was dropped with. Then run `cargo protocol-types` and commit `web/src/protocol/index.ts` with them. No type, field or name changes.

**Interfaces**

- Consumes: everything under "Rust: errors" to "Rust: preferences"; the core as in part 1; `limits::{FIRST_PORT, LAST_PORT, TOKEN_BYTES, MESSAGE_MAX_BYTES, WINDOW_MAX_RECORDS, WINDOW_MAX_TEXT_BYTES, PASS_SPARE_CORES, PROGRESS_EVENTS_PER_SECOND, KEPT_IDS_MAX}`.
- Produces: `server::{start, run, Running, StartError}`, `files::{Files, File}`, `assets::{page, asset, Asset}`, and the table "Between the page and the server".
- For its own tests: a module `server::testing`, marked `#[doc(hidden)]`, with `start_with(options, folders, hooks)`. `hooks` can hold an index, turn the watcher off, make a request panic, and make profiles in place of `profile::profile`. Files in `tests/` cannot reach private items, so it is public. `run` never uses it.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-1-1d-server.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: assets and CI.* `assets` embeds `web/dist` with rust-embed.

- Mark the folder with `#[allow_missing = true]`, so that the crate also compiles without it. `page` is then `None`, and `/` answers 200 with the plain text `This bigjson was built without its page. Run "npm ci" and "npm run build" in web/, then build again.`
- In `ci.yml` the job `web` uploads `web/dist` with `actions/upload-artifact@v7`. The job `rust` gets `needs: web` and downloads it with `actions/download-artifact@v8` before the lint step. Reason: the page is then built once on Linux, not on each system; a macOS minute costs ten times a Linux minute. The test step sets `BIGJSON_REQUIRE_PAGE: 1`.
- The job `web` also gets the step `node --test "npm/test/*.test.mjs"`, run at the root of the repository: set `working-directory: .` for it, because the job's default is `web`. The tests come from 1h. If 1h is not on `main` when you start, add this step last, after a rebase.
- **Tests that need the built page** share one helper in `tests/support/mod.rs`. Without `web/dist` it prints a note and the part that needs the page is left out; when `BIGJSON_REQUIRE_PAGE` is set, it fails. These are the first three tests below, and in task 2 the parts with a script in `static_files_need_no_cookie` and `every_answer_has_the_safety_headers`. No other test may need the page.

| Test (`tests/assets.rs`) | Input | Result |
|---|---|---|
| `the_page_is_embedded` | `page(None)` | contains `<html lang="en">` once |
| `the_theme_is_written_into_the_page` | `page(Some(Dark))` | contains `<html lang="en" data-theme="dark">` |
| `assets_have_their_type` | the script named in the page | `text/javascript`, not empty |
| `no_path_leads_out` | `asset("../index.html")`, `asset("/etc/hosts")`, `asset("")` | `None` |

*Task 2: start, access, page safety.* `tests/support/mod.rs` has a small HTTP and WebSocket client over a plain TCP stream: it writes the request line and headers as given, so that a test can send a wrong `Host`, and it can send and read text messages. It needs no new crate. `tests/security.rs`, all against `server::start` with `Folders::under`:

| Test | Request | Result |
|---|---|---|
| `the_link_gives_the_page_and_the_cookie` | `GET /?t=<token>` | 200, no redirect; `Set-Cookie` has `bigjson_<port>=`, `HttpOnly` and `SameSite=Strict` |
| `no_token_is_refused` | `GET /`, `GET /ws` and `POST /upload` without a cookie | 401 with `Open the link that bigjson printed in the terminal.` |
| `a_wrong_token_is_refused` | `/?t=` with one digit changed, with an empty token, with a longer one; a wrong cookie | 401, no `Set-Cookie` |
| `the_link_works_again` | the link a second time | 200 |
| `static_files_need_no_cookie` | `GET /assets/<script>` without a cookie, with the helper; `GET /assets/none.js` without one | 200; 404, not 401 |
| `a_foreign_host_is_refused` | `Host: example.com`, `Host: 127.0.0.1.example.com`, no `Host`, each with a good cookie | 403, a plain page, for `/`, `/assets/x` and `/ws` |
| `a_forwarded_port_is_accepted` | `Host: localhost:9999` and `[::1]:9999` with the link | 200; the cookie is `bigjson_9999` |
| `a_foreign_origin_is_refused` | `/ws` and `POST /upload` with `Origin: http://example.com`, `Origin: null`, `Origin: https://<host>`, another port, none | 403 |
| `every_answer_has_the_safety_headers` | 200, 401, 403, 404, and a script under `/assets/` with the helper | `X-Content-Type-Options: nosniff`, and the policy of spec, section 12, on one line, with `ws://<host>` |
| `a_path_outside_the_root_is_refused` | `file.open`, `fs.list` with a path outside, with `..`, and through a link | `outside_root` |
| `a_file_outside_the_root_on_the_command_line` | `--root in out/a.json` | the program ends with code 1 and names the path |
| `changes_are_refused_in_read_only_mode` | every `change.*`, `save` and `save.as`, with `--read-only` | `read_only`, before anything else is looked at |
| `an_upload_is_not_limited_to_2_mb` | 5 MiB | 200; the copy has the same bytes; a broken connection halfway leaves no file |

`tests/start.rs`:

| Test | Input | Result |
|---|---|---|
| `the_first_free_port_is_taken` | the first port is in use | the next one. If the test cannot take the first port, it says so and checks only the range |
| `a_port_in_use_is_named` | `--port` with a used port | exit code 1 and `Port <n> is in use. Choose another with --port.` |
| `a_folder_opens_the_dialog` | a folder and a file | the file is open, `openDialog` in `hello` is the folder, canonical |
| `one_bad_file_does_not_stop_the_others` | a good file and one that is not there | the terminal names the second; `hello` has the first; the first tab gets the event `error` without `re`, a second tab does not |
| `only_bad_files_end_the_program` | one file that is not there | exit code 1 |
| `clear_cache_alone_ends` | `--clear-cache` | exit code 0, nothing printed on the port |
| `an_open_host_prints_a_warning` | `--host 0.0.0.0` | a warning, and one link for each IPv4 address of `if_addrs::get_if_addrs()`, which the test calls itself; each of these addresses is an accepted `Host`, and so is `localhost:9999` |
| `links_of_an_open_host` (a unit test in `src/server/`) | the addresses `127.0.0.1`, `192.0.2.7`, `::1`, `2001:db8::7`, `fe80::1`, once for `0.0.0.0` and once for `::` | the first two; `[::1]` and `[2001:db8::7]` |
| `an_interrupt_ends_the_program` (Unix) | the program, then an interrupt signal | it ends within 2 seconds |
| `verbose_never_logs_a_record` | `-v`, a file with the text `secret-value` in a record, one window | `secret-value` and the token are not in the log |

*Task 3: open files.* `files` keeps the list, one `Containers` for each file, and one thread for each index that calls `Container::index` inside one shared rayon pool of all cores but `PASS_SPARE_CORES`, at least one. `tests/requests.rs`:

| Test | Request | Result |
|---|---|---|
| `hello_says_what_the_page_needs` | `hello` | `version` of the crate, `run` that differs between two servers, `limits` equal to the constants, `files` |
| `opening_puts_the_file_on_every_list` | `file.open` in one tab | the answer, then `files.updated` in both tabs; the path is the first one of `fs.recent` |
| `an_open_file_is_not_opened_twice` | `file.open` again, through a link, with another `as` | the same `id` and kind, no event |
| `each_failure_has_its_code` | a missing file, a folder, a UTF-16 file | `not_found`, `is_folder`, `encoding` |
| `a_copy_shows_the_name_it_was_dropped_with` | `POST /upload` with the name `ä b.json`, then `file.open` with the path of the answer | `name` in the answer, in `files.updated` and in `fs.recent` is `ä b.json` |
| `a_first_profile_is_announced_to_the_other_tabs` | profiles from `hooks`; tab 1 waits with `profile.get`, tab 2 has not asked | tab 1 gets the answer and no event; tab 2 gets `profile.ready` |
| `a_better_profile_is_announced` | `hooks` give a provisional profile, then a better one when the index is done | `profile.ready` in both tabs; `profile.get` now gives the better one |
| `closing_ends_the_views` | `file.close`, then `view.window` in the other tab | empty; `not_open` |
| `reload_changes_the_kind` | a one-line `.json` file, `file.reload` with `as: "jsonl"` | the same `id`, kind `jsonl`; old views are `not_open`; `files.updated` in both tabs |
| `a_failed_reload_keeps_the_file` | the file was deleted, `file.reload` | `not_found`; the old view still answers |
| `progress_ends_with_done` | a file of 1,000 lines | the last `index.progress` has `done: true`, `records` 1,000 and `bytes` equal to the size |
| `progress_is_not_too_frequent` | a file of 200 MiB | at most 10 events in any second, and the last one |
| `preferences_and_browsing_are_passed_on` | `prefs.get`, `prefs.set`, `fs.list`, `fs.complete`, `fs.recent`, `fs.locate` once each | the answers of `Store` and `Browser` |
| `an_unreadable_message_is_a_bad_request` | `{`; `{"id":1}`; an unknown `op`; a field of the wrong type; a binary message | `bad_request`, with `re` when there was an `id`; the connection stays open |
| `requests_of_later_phases_are_refused` | `analyze`, `export`, `view.open` with a `spec`, `change.list` and the others of phase 2 to 4 | `internal`, message `This version of bigjson cannot do this yet.` |
| `a_panic_is_an_internal_error` | a request whose work panics (a hook for tests) | `internal`; the next request is answered |

*Task 4: views and windows.* `tests/windows.rs`, one test for each rule of spec, section 12, "Rules for windows":

| Test | Input | Result |
|---|---|---|
| `a_window_in_both_directions` | 500 lines; from line 300, `dir` 1 and −1, 200 records | file order both times; `end` `null` |
| `the_end_is_said_with_the_last_record` | the last 10 lines, 10 asked | `end: "end"` in the same answer |
| `the_count_is_lowered` | `count` 1,000 and 0 | 200 records; none with `end: null` |
| `numbers_and_fractions_are_clamped` | `number` 0 and 9,999; `fraction` −1, 0.5 and 2 | first, last; first, the first record at or after the middle, last |
| `not_inclusive_leaves_the_record_out` | each kind of `from` with `inclusive: false` | the neighbour |
| `four_mib_of_text_at_most` | whole texts of 1 MiB each, `whole: true` | 4 records, `end: null` |
| `a_large_line_is_not_checked` | a line of 2 MiB | `valid: null`, `cut: true` |
| `a_broken_line_has_its_reason` | `{"a":`, an empty line, a byte `FF` | `the value is not complete`, `empty line`, `not valid UTF-8` |
| `a_number_waits_for_the_index` | an index that is held (a hook for tests), `{number: 900}` | `pending` at once; `view.records` with record 900 after the index goes on |
| `a_waiting_window_can_be_cancelled` | the same, then `cancel` | the error `cancelled` with the `re` of the window, no records after it |
| `a_document_goes_on_as_it_is_read` | a document whose index is held | `pending`, then `view.records` until `count` or the end |
| `a_syntax_error_comes_with_the_end` | `[1,2,x` | two records, `end: "end"`, `syntaxError` with offset 5 and the context |
| `zoom_by_path` | a document that the test writes: `{"meta":{"count":2},"orders":[{"id":1,"lines":[{"sku":"a"},{"sku":"b"}]},{"id":2,"lines":[]}]}`; the path `[<id of the member orders>, 0, "lines"]` | a list view with two records and exact numbers |
| `every_bad_container_path_is_gone` | an unknown first id, a wrong key, a path to a number | `container_gone` |
| `a_view_belongs_to_its_tab` | the view of one tab in another | `not_open` |
| `an_opened_record_is_whole_or_an_outline` | `record.get` for 500 KiB, 2 MiB, a text of 2 MiB, a broken line of 2 MiB, `path` to a stub, `full` above 16 MiB | `text`; `outline`; `text` with `cut`; `text` with `cut` and `reason`; the value; `too_large` |
| `reading_a_record_can_be_cancelled` | `record.get` on a very large record, then `cancel` | `cancelled` |
| `the_profile_is_passed_on` | unit test: a `Profile` made by hand | every field of `ProfileGetAnswer`; `suggestions` is empty; values are JSON text |
| `the_profile_of_a_file` (switched off with `#[ignore = "package 1c"]` unless 1c is on `main`) | `profile.get` for 1,000 lines that the test writes, each with `user.email` at `example.com` | `user.email` with format `email`; `whole: true` |
| `messages_above_16_mib_pass` | `record.get` with `full` for a text of 16 MiB with a quote in every place | the answer arrives in one message |

*Task 5: changes on disk.* `tests/watch.rs`:

| Test | Input | Result |
|---|---|---|
| `appended_lines_are_reported` | 10 lines, then 5 more | the order of events in "Seams"; `files.updated` has the new size and 15 records, and no earlier list of files says more than 10; `added: 5`; the ids of old records stay |
| `a_replaced_file_has_changed` | another file is renamed over it | `file.changed` with `changed` and `canSaveAs: true` |
| `a_file_changed_in_place` | bytes in the middle are written | `changed`, `canSaveAs: false` |
| `a_deleted_file_is_gone` | the file is deleted | `gone`; `view.window` still answers |
| `the_focus_checks_the_file` | the watcher is off (a hook for tests), `view.hint` with `focus: true` | `file.changed` |
| `many_changes_are_reported_once` | 100 appends within 100 ms | at most 3 events `file.changed` |

*Task 6: the program.* `run` prints the links, reports `failures`, opens the browser unless `--no-open`, prints `Open this link in your browser: <url>` when that fails, and ends on Ctrl+C. `tests/version.rs` runs `bigjson --version` and expects the same text as before.

**Decisions left to the package:** how a slow page is handled (required: the server's memory stays bounded, and no answer is dropped; progress events may be dropped, except the last); how long changes on disk are collected before they are looked at; how many threads answer requests at the same time.

**Pitfalls**

- `WebSocketUpgrade::max_frame_size` is 16 MB by default and `max_message_size` 64 MB. Set both from `MESSAGE_MAX_BYTES`.
- `DefaultBodyLimit` is 2 MB. Remove it for `/upload` only.
- The feature `ws` of axum is declared already.
- Watch the parent folder with `RecursiveMode::NonRecursive`, not the file: a file that is replaced by rename has a new inode. On macOS the number of watched folders has a cap: watch each folder once, also when it holds several open files. When watching fails, go on without it; the focus check remains.
- A debug build of rust-embed reads the folder at run time. Test the release build once by hand.
- `Containers::open` gives `BadId` for an unknown record. For a container path that becomes `container_gone`.
- `profile::profile` has no body until 1c is merged, and opening a file starts it. The panic must stay in its own task: it reaches no page as an event, it does not stop the server, and only a `profile.get` gets `internal`.
- `if-addrs` 0.16.0 was checked on macOS arm64 only (2026-12-23). Its first run on Linux is your pull request, on Windows the run on `main`.
- Work of the core blocks. Never call it on an async thread.
- Compare tokens with `subtle`.

**Done when**

- `cargo test -p bigjson` passes; `cargo test -p bigjson --test security` names the 13 tests above.
- `cd web && npm ci && npm run build`, then `cargo run -p bigjson -- --no-open --root target/gen target/gen/events.jsonl` prints one link after `cargo xtask gen --dataset events --records 1000`, and that link gives status 200.
- The CI run of the pull request is green, with the page built before the Rust job.
- Serves acceptance points 1, 2, 3 and 4.

**Model:** Opus. **Needs:** 1a, 1b, 1e, 1f-1, and 1h for one CI step. **Starts from:** `main` after wave 1. **Branch:** `claude/p1-1d-server`.

**Must not:** push to `main`, merge, tag, release, publish, change `design/mockup/`, edit generated files by hand, or add an undeclared dependency without reporting it. The full list is in "Rules for every package".

## Package 1f-2: The data view

**Goal:** the records on screen: scrolling, scrollbar, folding, wrap, colours, line keys. At its end the demo page scrolls through 1.2 billion records without a jump of the rows.

**Read first:** UI reference, section 4 (all of it is the contract), the rows "data view" of section 10, and sections 1 and 2 for sizes and colours. Spec, sections 6 ("How much of a record is sent", "Broken records"), 7 and 15. The preview modules `scroller.js` (its header first), `scrollbar.js`, `lines.js`, `render.js`, and their rules in `css/app.css`. In this plan: the TypeScript parts of "Seams" from "the window cache" on.

**Files**

- Create in `web/src/`: `jsontext.ts`, `lines.ts`, `render.ts`, `scroller.ts`, `scrollbar.ts`; in `web/test/`: `jsontext.test.ts`, `lines.test.ts`, `render.test.ts`, `scroller.test.ts`, `scrollbar.test.ts`
- Fill: `web/src/dataview.ts`, `web/src/styles/data.css`
- Must not touch: every other file of `web/`. A fault in a module of 1f-1 is reported, and mended only when a test shows it.

**Interfaces**

- Consumes: `Session`, `Place`, `LineRef`, `LineKind`, `Anchor`, `DataView`, `GoTarget`, `Windows`, `Neighbour`, `Opened`, `FoldState`, `keyOf`, `h()`.
- Produces: `mountDataView(host, session): DataView`; the attributes `data-act` and `data-path` (see "Clicks inside a row").

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-1-1f-2-data-view.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: tokens.* `jsontext.ts` turns the text of a record into tokens and members without building values.

| Test | Input | Result |
|---|---|---|
| `tokens cover the text` | 200 records of the demo | the tokens, joined, are the text |
| `a text that was cut` | a record cut at every position | no exception; the tokens, joined, are the cut text; the last token is marked as cut |
| `numbers stay as they are written` | `1e400`, `1.0`, `9007199254740993` | the same text |
| `a name that occurs twice` | `{"a":1,"a":2}` | two members with the same path |
| `deep nesting` | 100,000 times `[` | no exception |

*Task 2: lines.* `lines.ts` turns a record, its folds and its opened text into display lines, with the kinds of `LineKind`.

| Test | Input | Result |
|---|---|---|
| `the lines of the preview` | 50 records of `events` and of `users`, depths 1, 2, 3 and All | the same kinds, depths, keys and texts as `buildLines` of `design/mockup/js/lines.js` for the parsed record; the test imports that file, as `web/test/data.test.ts` imports `data.js`. Differences that the spec wants are listed in the test |
| `repeated names have their own keys` | `{"a":1,"a":2}` | keys `["a"]` and `["a"]#2` |
| `a large list is lazy` | a member with a large list in an object container | one `lazy` line with the number of items |
| `an outline shows stubs` | an outline with a stub for an array and one for a text | two `stub` lines with size and number of items |
| `a stub opens or zooms` | stubs for an array of 300 KiB and one of 2 MiB, for texts of the same sizes | `data-act` is `open`, `zoom`, `open`, `open` |
| `a text that is too large to show` | an opened text of 2 MiB: `Opened` with `cut: true`; the same for a broken record of 2 MiB, whose state comes from `valid` and `reason` of `record(id)` | its first 4 KiB, its size, and the button `Copy value` with `data-act="copy"`; for the broken record also the reason |
| `an outline that was cut` | an outline with `cut: true` | the last line has the kind `more` and the text `Zoom in to see all`, with `data-act="zoom"` for the path of the outline |
| `a text that is on its way` | `Opened` with `pending` | the record's line and one `waiting` line |
| `a broken record` | `valid: false` | one `raw` line with its text and the reason |
| `a document that ends with an error` | `syntaxError` | one `syntax-error` line after the last record, with offset, reason and the next bytes |
| `long texts` | a text of 401 characters | cut at 400, `… +N KB`, a `more` action |
| `the length of a closed record` | a text of 7,000 characters | 700 characters, 6,000 with Wrap, then `…` |

*Task 3: rows.* `render.ts`, with happy-dom:

| Test | Input | Result |
|---|---|---|
| `text stays text` | keys and values with `<img src=x onerror=…>`, `</script>`, `&amp;` | the text of the row is exactly that; the row has no element that is not made by `render` |
| `no style attribute in the markup` | the source of `render.ts` | no `innerHTML`, `insertAdjacentHTML` or `setAttribute('style'` |
| `every value of a closed record has its path` | a closed record | `data-path` for each value, the JSON text of the path |
| `an estimated number has its mark` | a record with `estimate` | `≈` before the number; none for an exact one |
| `a record without a number` | `number: null`, no `estimate` | an empty number |

*Task 4: the scroller.* `scroller.ts`, with line heights given by the test, because happy-dom does not measure:

| Test | Input | Result |
|---|---|---|
| `down and up again` | 500 wheel events down, 500 up, fixed random seed | the anchor is the one from the start |
| `the anchor survives late records` | `next` says `pending`, then the records come | the top line has not moved |
| `the end has no gap` | `goTo('last')` | the last line ends at the bottom of the view |
| `a short container starts at the top` | 3 records | no gap above, the scrollbar is hidden |
| `folding keeps the line` | unfold and fold a line in the middle | that line has the same distance from the top |
| `collapse all keeps the top` | the top line is inside an open record | the record's line takes its place, `px` 0 |
| `wrap keeps the top line` | wrap on and off | the same top line |
| `a resize keeps the top line` | another width with other heights | the same top line; a `px` that is too large becomes 0 |
| `rows get dim after 150 ms` | a search that takes 200 ms, one that takes 100 ms | dimmed; never dimmed |
| `the place comes back` | `show` with a stored anchor and a current line | both are where they were |
| `a jump to a number` | `goTo({number: 500000})` | that record is at the top and is the current line |
| `a jump to a share` | `goTo({fraction: 0.6})` | the record of that window at the top, not current |
| `a jump is cancelled by the wheel` | `goTo` that waits, then a wheel event | the search ends; the view stays |

*Task 5: the scrollbar.* `scrollbar.ts`:

| Test | Input | Result |
|---|---|---|
| `the thumb shows the place in bytes` | a top record at half of the bytes | the thumb is in the middle, whatever the record's number is |
| `the height of the thumb` | the bytes on screen are 1% of the container; then 0.0001% | 1% of the track; 28 px |
| `the thumb stays under the pointer` | a drag over records of very different sizes | the thumb follows the pointer; one request at a time |
| `the bottom is the end` | a drag to the very bottom, with a container that is not indexed | `goTo('last')` |
| `the tip` | the top record has an exact number, an estimate, none | `record 1,204,331 · 60%`, `record ≈1,204,000 · 60%`, `60%` |
| `a document stops at its indexed part` | a drag beyond it | the last indexed record, and a note at the bottom of the view: `reading the file…` |
| `the track pages` | a press above and below the thumb | one page up, one page down |

*Task 6: keys, pointer, joining.* `dataview.ts`. Every key that the UI reference, section 10, gives to "data view" and that phase 1 has: `↑` `↓` `PgUp` `PgDn` `Space` `Shift Space` `Home` `End` `→` `←`, `Alt` click on a record's arrow. Tests in `scroller.test.ts`, with a view of 20 lines:

| Test | Input | Result |
|---|---|---|
| `up and down` | `↑`, `↓` on a current line; `↓` with none, or with one that is off screen | the line above, the line below; the first line on screen |
| `pages` | `PgDn`, `Space`; then `PgUp`, `Shift Space` | each moves the view by 19 lines down; each by 19 lines up |
| `home and end` | `Home`, `End` | the first record at the top; the last line at the bottom |
| `right` | `→` on a folded list, on a lazy list, on a stub | it unfolds; `session.zoomIn` with that line; the action of its `data-act` |
| `left` | `←` on an open line, on a value in a record | it folds; the line that holds the value is current |
| `left on a closed record does nothing` | `←` on a closed record | the same current line, the same folds |
| `keys with a modifier are ignored` | `Ctrl ↓`, `Alt →`, `Meta End` | nothing changes, and the browser may act on the key |
| `a click makes a line current` | a click on a row; a click on its fold arrow | that line is current; the line folds, the current line stays |
| `a click with selected text does not` | text in the row is selected, then the click | the current line stays |
| `alt click unfolds fully` | `Alt` click on the arrow of a closed record, then again | every level is open; it stays open |
| `zoom from a lazy line` | a click on `[…]` | one call of `session.zoomIn` with that line |
| `copy from a large text` | a click on `Copy value` | `session.copyValue(id, path, 'value')` |
| `the button of the error row` | a click on `Reopen as JSONL` | `session.reload(file, 'jsonl')` |

**Decisions left to the package:** how many row elements are kept for reuse; how measured heights are kept and when they are dropped; how a record that is still being opened is drawn, so that the rows do not jump when its text comes.

**Pitfalls**

- Nothing may calculate with ids or with the number of records. `#idAt`, `#updateBar`, `goTo(0)` and `goToEnd` of the preview do; replace them with fractions and the order of the server.
- Browsers change the pixel positions of very tall elements. There is no tall scrolling element (header of `scroller.js`).
- The security policy blocks `style` attributes. Set `element.style.<name>`.
- happy-dom does not lay out the page, so every height is 0 and a `ResizeObserver` never reports. Look at the page in a browser before the pull request, with `delay` and `indexing` set in the demo, and say in the report what you looked at.
- In a hidden or background browser tab, frames are rare. Measure positions, do not judge by watching.

**Done when**

- In `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build` pass.
- In the demo: `clickstream-2026.jsonl` scrolls, jumps and drags to its end; `orders.json` zooms into `orders` and back.
- Serves acceptance points 1 and 2.

**Model:** Opus. **Needs:** 1f-1. **Starts from:** `main` after 1f-1 is merged. **Branch:** `claude/p1-1f-2-data-view`.

**Must not:** push to `main`, merge, tag, release, publish, change `design/mockup/`, edit generated files by hand, or add an undeclared dependency without reporting it. The full list is in "Rules for every package".

## Package 1g: The panels

**Goal:** everything around the records: top bar, sidebar with files and fields, view bar, status bar, Go to, Open dialog, dropping files, row actions, shortcuts, banners. At its end the demo page has every control of phase 1.

**Read first:** UI reference, sections 1, 2, 3, 8, 9, 10, 11 and 13. Spec, sections 13 ("Remote use"), 14, 15 and 17. The preview modules `app.js`, `sidebar.js`, `openfiles.js`, `statusbar.js`, `rowactions.js`, `layers.js`, `help.js`, `profile.js`, and `css/app.css` and `css/layers.css`. Part 4: task 5 (how a demo handler is written). In this plan: the table "Between the page and the server" and the TypeScript parts of "Seams" from "folding, files, session" on.

**Files**

- Create in `web/src/`: `topbar.ts`, `viewbar.ts`, `sidebar.ts`, `statusbar.ts`, `openfiles.ts`, `drop.ts`, `rowactions.ts`, `layers.ts`, `help.ts`, `banner.ts`; in `web/src/demo/`: `handlers/prefs.ts`, `handlers/fs.ts`, `handlers/profile.ts`, `handlers/reload.ts`, `profile.ts`
- Create in `web/test/`: `topbar.test.ts`, `viewbar.test.ts`, `sidebar.test.ts`, `statusbar.test.ts`, `openfiles.test.ts`, `drop.test.ts`, `rowactions.test.ts`, `layers.test.ts`, `help.test.ts`, `banner.test.ts`, `demo-panels.test.ts`
- Fill: `web/src/panels.ts`, `web/src/styles/panels.css`, `web/src/styles/layers.css`
- `web/src/demo/server.ts` finds a new file in `handlers/` by itself. Do not change it.
- Must not touch: every other file of `web/`

**Interfaces**

- Consumes: `Session` with its topics, `FileTab`, `Place`, `LineRef`, `DataView` through `session`, `Client.request`, `Client.upload`, `RequestError`, `Session.copyValue`, `Session.copyText`, `pathText`, `h()`, `format.ts`; `Handler`, `Refusal`, `Call` of the demo.
- `session.view` for the position (topic `frame`), `lineAt` and `elementOf`.
- Produces: `mountPanels(session)`.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-1-1g-panels.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: four demo handlers.* Tests in `demo-panels.test.ts`: `preferences are kept while the server runs` (`prefs.set`, then `prefs.get`), `folders of the preview` (`fs.list` for `/var/log/shop` gives `events-2026-12.jsonl`; for an unknown path `not_found`), `completion` (`/var/l` gives `/var/log/`), `a dropped sample is found` (`fs.locate` with name and size of a sample gives its path with `sure: true`, any other name gives no match), `the profile of a list` (`user.email` with format `email`, `whole: false`, `suggestions` empty), `the profile of an object` (`orders` is a member with 250,000 children), `reload ends the views` (`file.reload`, then `not_open`).

*Task 2: layers.* `layers.ts`: popovers, menus, dialogs, toasts, as in the preview.

| Test | Input | Result |
|---|---|---|
| `one popover at a time` | open two | the first is closed |
| `escape gives the focus back` | open from a button, `Esc` | the button has the focus |
| `arrows go round in a menu` | `↓` on the last entry, `Home`, `End` | first, first, last |
| `notices wait for each other` | two notices at once | the second is shown 3.5 seconds after the first |

*Task 3: top bar, view bar, sidebar, empty screen.* The preview has no menu for a file. The row in the sidebar gets a button `More` (icon `i-more`) before its `×`; both are shown in the same way, and both can be reached with Tab.

| Test | Input | Result |
|---|---|---|
| `the tab title` | a file is active; none is | `<name> · bigjson`; `bigjson` |
| `depth buttons` | click `3`; `Expand all`; `Collapse all` | `session.foldAll` with `(true, 3)`, `(true, depth)`, `(false)`; the button of the depth is pressed |
| `the breadcrumb has every level` | a place three levels deep | four crumbs; a click on the second calls `zoomTo` with its path; the last has `aria-current` |
| `a file row while indexing` | `indexed` 0.42, then 1 | `JSONL · indexing 42%` with a progress bar; `JSONL · 1,000,000 records · 560 MB` |
| `closing by keyboard` | Tab to the `×` of a file, `Enter` | `session.close` |
| `reopen from the file's menu` | the button `More` in the row of a JSONL file, and of a document | the entry `Reopen as JSON` calls `session.reload(file, 'json')`; `Reopen as JSONL` calls it with `'jsonl'` |
| `no file is open` | `session.files` is empty; then a file is opened | `#empty` with `Drop JSON or JSONL files here`, `Open files…` and `or run: `, `START_COMMAND`, ` big.jsonl`; no view bar, no records, no fields, an empty status bar; then the reverse |
| `the field list` | a profile with a field in 3.1% of the records, one with two types, one in all | `≈3.1%`, `mix`, no share. With `whole: true`: `3.1%` |
| `finding a field` | `EMA` | `user.email`; the count of fields stays |
| `the field card` | rest for 350 ms, leave for 200 ms | open, closed. Types, numbers and top values are there as text; the section `Conditions` is not |
| `large numbers keep their digits` | `maximum` is `9007199254740993` | shown with all digits |
| `a member jumps` | a click on the third member of an object | `session.goTo({number: 3})` |
| `a narrow window` | from 1,000 to 800 pixels and back | the sidebar closes, then opens |

*Task 4: status bar and Go to.*

| Test | Input | Result |
|---|---|---|
| `the count` | indexing with 1,234 records found; done; an object | `1,234 records` and `indexing N%`; `N records` and `indexed`; `N members` |
| `the position` | exact, estimated, no number | `record 12 · 3%`, `record ≈12 · 3%`, `3%` |
| `go to reads its input` | `1,204,331`, `1 204 331`, `60%`, `12.5%`, `first`, `last`, `100%`, `abc`, `101%` | `{number: 1204331}` twice, `{fraction: 0.6}`, `{fraction: 0.125}`, `'first'`, `'last'` twice, then twice the red text `Enter a number, a percentage, first or last` |
| `waiting for the index` | `going` is `{number: 900000}` | `Looking for record 900,000…` with `Cancel`; it calls `stopGoing` |

*Task 5: opening files.*

| Test | Input | Result |
|---|---|---|
| `folders, files, selection` | click a folder, two files, another folder | the selection stays; the button says `Open 2 files` |
| `a double click opens` | two clicks and `dblclick` on one row | `openFiles` with that path; the row element is the same for both clicks |
| `a typed file selects it` | a full path | only that file is selected |
| `all files` | the switch | `fs.list` with `all: true` |
| `a folder on the command line` | `session.openDialog` is a folder | the dialog is open there at the start |
| `a file that does not open` | `not_found` | the message is in the dialog, the dialog stays open |
| `a sure match opens` | drop a `File`; one match with `sure: true` | `fs.locate` with name, size, `mtime` and both hashes; then `openFiles` with the path, without a question |
| `several matches are offered` | two matches | a list; the choice is opened |
| `without hashes the user confirms` | no `crypto.subtle`, one match | `fs.locate` without `head` and `tail`; the path with the button `Open` |
| `no match` | an empty list | a path field and `Open a copy (needs <size> free)`, with `Changes go to the copy, not to your file.` |
| `a copy` | that button | `client.upload`, then `openFiles` with the path; on failure the reason and the path field |
| `a copy can be stopped` | `Cancel` in the dialog while the copy is on its way | the `signal` of `client.upload` is aborted; the dialog shows the path field again, without an error |
| `completion while typing` | `/var/l`, then `/var/lo` before the first answer; the answers come in the other order | `fs.complete` twice; only the newest answer is shown, at most 20 paths |
| `recent files are listed` | the dialog opens; one of three recent files is gone | one `fs.recent`; three names, the one that is gone without size; a click selects the file in its folder |
| `both hashes of a short file` | a file of 10 bytes | `head` and `tail` are equal |
| `what is not a file is ignored` | a drop of text | nothing happens |

*Task 6: row actions, keys, banners.* The rows come from 1f-2, which is built at the same time. The view of 1f-1 is a stub: `lineAt` and `elementOf` give `null`, and there are then no row actions. So these tests attach a `DataView` of their own, and build rows with `data-path` and `data-act` as "Clicks inside a row" describes.

The command to start bigjson is one constant, `START_COMMAND = 'npx bigjson'`, exported by `web/src/banner.ts`. The banner and `#empty-command` use it. The tests `no file is open` and `the server stopped` build their expected text from the constant, and never write the command out.

| Test | Input | Result |
|---|---|---|
| `copy value, path and record` | the three actions on `user.email` | `session.copyValue(id, path, 'value')`; `session.copyText('user.email')`; `session.copyValue(id, [], 'json')` |
| `no rows, no actions` | `lineAt` gives `null` | the group stays hidden; no exception |
| `zoom in` | an array that is not empty, an empty one, a number | `Zoom in` is in the menu; it is not |
| `no control of a later phase` | the finished page | no element with the texts `Filter`, `Schema check`, `Bulk edit`, `Save`, `Undo`, `Delete record`, `Edit value` as a button or menu entry |
| `the shortcuts dialog lists what works` | the dialog | every key of UI reference, section 10, that phase 1 has, also the ones the preview leaves out; none of a later phase |
| `global keys` | `?`, `g`, `Backspace`, `⌘O` / `Ctrl O`; the same in a text field; the same while a dialog is open | the action; only Open files; nothing |
| `the banner of a changed file` | `file.changed` with `changed`, `gone`, `grown` and `added: 5` | `This file changed on disk.` with `Reload`; `This file was deleted. bigjson still shows what it had open.`; the notice `5 records were added.` |
| `the server stopped` | the client is `stopped` | `bigjson stopped.` and `Start it again: `, `START_COMMAND`, ` <path>`. While `reconnecting`: `Connecting again…` |

**Decisions left to the package:** where the text of the server start comes from for several open files.

**Pitfalls**

- In the preview the row of a file is built again between two clicks, so a double click may not arrive. Change the row, do not replace it.
- `crypto.subtle` does not exist on a page that came over plain HTTP from another address.
- `File.slice` for the last 64 KiB of a file that is shorter gives the whole file. That is what the server does, too.
- A click on a field writes nothing anywhere in phase 1. In a list it opens the card.
- Every text from the server is put in as a text node.

**Done when**

- In `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build` pass.
- In the demo every control of UI reference, section 3, that phase 1 has can be reached by keyboard. The row actions are the exception: they can be reached once 1f-2 is merged, and 1i checks them.
- Serves acceptance points 2 and 3.

**Model:** Sonnet. **Needs:** 1f-1. **Starts from:** `main` after 1f-1 is merged. **Branch:** `claude/p1-1g-panels`.

**Must not:** push to `main`, merge, tag, release, publish, change `design/mockup/`, edit generated files by hand, or add an undeclared dependency without reporting it. The full list is in "Rules for every package".

## Package 1i: Joining

**Goal:** the real program, the real page and the packed packages work together in three browsers, and each acceptance point is checked or handed to the owner with exact steps.

**Read first:** spec, sections 17, 18 and 19 (phase 1). Part 3 (the generator). In this plan: "Seams", "Acceptance", "Spec coverage", and the pull requests of all packages before you.

**Files**

- Create: `web/test/start-command.test.ts`, `web/playwright.config.ts`, `web/tsconfig.e2e.json`, `web/vitest.contract.config.ts`, `web/e2e/{program.ts,scroll.spec.ts,zoom.spec.ts,open.spec.ts,safety.spec.ts,keys.spec.ts}`, `web/contract/{servers.ts,contract.test.ts}`, `.github/workflows/e2e.yml`
- Change: `web/package.json` (scripts `e2e` and `contract`, `@playwright/test`, and `tsconfig.e2e.json` in the script `typecheck`; `npm test` runs `test/` only and stays so), `web/package-lock.json`, `crates/bigjson/tests/requests.rs` or `windows.rs` (the mark of `the_profile_of_a_file`), `.github/workflows/release.yml` (the smoke level), `README.md` (how to start it)
- May mend: any file except the modules `scan`, `formats` and `profile` of the core (see "Between two waves": 2a's last task changes them at the same time), when one of your tests shows a fault that lies between two packages. Each such change is a commit of its own and is named in the report. A fault that needs a new design goes back to the coordinator.

**Interfaces**

- Consumes: the program with `--no-open`, `--root`, `--no-cache` and `BIGJSON_DATA_DIR`; `cargo xtask gen`; `npm/smoke.mjs --level start`; the demo server.
- Produces: `npm run e2e`, `npm run contract` in `web/`.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-1-1i-joining.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: one test for both servers.* `npm run contract` runs the same requests against the demo server and the real program on files of `cargo xtask gen --records 2000` with seed 0. Both must hold the same data, so the test gives the demo server samples of its own through `DemoOptions.samples`, built from the exported `SAMPLE_FILES`: `events` and `users` with `count: 2000`; `orders` with `count: 2000` in the list and with 2,000 as `count` in the text of `meta`, because the generator writes the real number there. `web/src/demo/data.ts` is not changed. Node's own `WebSocket` sends the cookie, the origin and other headers through its `headers` option (checked on Node 24.22.2, 2026-12-23).

Every comparison waits until the real program has sent `index.progress` with `done: true` for the file, and for a container that the test zoomed into. The one exception: when the answer to `view.open` has a number in `records`, that container is indexed already, and no event follows.

| Test | Input | Result |
|---|---|---|
| `the first and last windows are equal` | 200 records from `fraction` 0 down and from `fraction` 1 up, for `events`, `users` and the list `orders` | equal records, and an equal `end` |
| `windows by number are equal` | `number` 1, 1,000, 2,000 and 9,999 in `events` | equal records |
| `zoom into orders is equal` | a view on the member `orders`, then on `lines` of its first item | the same kind, number of records and texts |
| `an opened record is equal` | `record.get` for 20 records of each file and for one value in them | equal texts without the white space at their end: the demo fills a JSONL line up with blanks, and they are part of the record's text |
| `refusals have the same code` | a view that is not there, a path to a number, an unknown record, a file that is not there | `not_open`, `container_gone`, `bad_id`, `not_found` from both |
| `the profile has the same fields and types` | `profile.get` for `users` | the same paths with the same types |

Compared are `text`, `valid`, `reason`, `number`, `key` and the codes. Not compared are ids, `at` and `bytes`, because the demo gives every record the same room.

*Task 2: end to end.* Each test starts the program with its own `BIGJSON_DATA_DIR` on a free port.

| Test | Steps | Result |
|---|---|---|
| `shows the first screen` | open the link for 100,000 events | record 1 on top; the address has no `t=`; no message in the console |
| `scrolls without a jump` | 200 wheel events down and up | the same top row as at the start |
| `drags to the end while indexing` | a file of 2 GiB, drag the thumb down at once | the last record is on screen while the status bar says `indexing` |
| `goes to a number` | `G`, `50000`, `Enter` | record 50,000 on top and current |
| `zooms in and back` | `orders.json`, scroll in `orders`, `Backspace`, zoom in again | the same top row and the same open records |
| `opens by double click` | the Open dialog, a double click | the file is open |
| `opens a dropped file` | a file from the start folder, given to the page as a dropped `File` | the path of the original is in the top bar, and no copy was made |
| `offers a copy` | a dropped file that is nowhere on the disk, `Open a copy` | its records are shown |
| `shows HTML as text` | a file with `<script>`, `<img onerror>` in keys, values, a broken line and its file name; open, unfold, field list, card, menu | the text is there; `window` has no mark that the fixture would set |
| `the policy holds` | any page | no violation of the security policy in the console |
| `keeps the settings` | theme, wrap and depth, then a new start | the same settings, without a flash of the other theme: `data-theme` is in the HTML |
| `follows a growing file` | 5 lines appended | the notice, and the new last record |
| `reloads a replaced file` | another file renamed over it, `Reload` | the new records |
| `says that it stopped` | the program is ended | `bigjson stopped.` within 7 seconds |
| `row actions` | on a row of `orders`: `Copy value`, `Copy path`, `Copy record as JSON` and `Zoom in` from the menu; the test replaces `write` and `writeText` of `navigator.clipboard` and records the text they get | the value, the path and the record as they are in the file; the breadcrumb has one more level |
| `every shortcut` | each key of the shortcuts dialog | its action |

*Task 3: the workflow.* `e2e.yml`: for a pull request that touches `crates/`, `web/`, `Cargo.*` or itself: Linux, Chromium, and `npm run contract`. For a push to `main` and a manual run: Linux with Chromium, Firefox and WebKit. macOS and Windows only when the manual run asks for them, because a macOS minute costs ten times a Linux minute. The screenshots of a failed test are uploaded.

*Task 4: the memory allocator.* Build for `x86_64-unknown-linux-musl` with and without mimalloc 3.7.3. Run each five times on a 1 GiB file and compare the time until `indexed`, and the time for 1,000 windows through `npm run contract`'s client. Add mimalloc for Linux only when one of the two is at least 10% faster and none is slower. Both tables go into the pull request.

*Task 5: the packages and the acceptance.* Raise the smoke level in `release.yml` to `start`. Add `web/test/start-command.test.ts` with `the start command names the package`: `START_COMMAND` of `web/src/banner.ts` is `npx ` and the value `package` of `npm/names.json`. Switch on `the_profile_of_a_file`. Go through "Acceptance" below, point by point, and write the result of each step into the pull request. List there what is handed to the owner, also the extra check of copying in Safari.

*Task 6: the targets.* Measure the first four rows of the table "Targets" of spec, section 18, on a 2 GiB file: first window after `file.open`, a jump, a window while scrolling, indexing. Write the numbers and the machine into the pull request. A missed target is reported, not mended.

**Decisions left to the package:** which files the tests share; how the test client waits for a finished frame instead of a fixed time.

**Pitfalls**

- `drags to the end while indexing` can be too fast on a small file. When the index is done before the drag, the test fails with that reason instead of passing. `questions_are_answered_while_the_index_runs` (1a) proves the same without a race.
- A cloud session may not be able to download the browsers. If so, run them in `e2e.yml` on the pull request and say so.
- Files of the generator go below `target/`, never into the repository.
- The workflow `release.yml` publishes nothing without the variable and a tag. Do not start it: that is possible only after your pull request is merged. See acceptance point 5.

**Done when**

- In `web/`: `npm run contract` and `npm run e2e` pass; the four checks still pass.
- `e2e.yml` is green on the pull request.
- Every line of "Acceptance" has a result, or says who checks it.
- Serves all acceptance points.

**Model:** Sonnet. **Needs:** 1a to 1h. **Starts from:** `main` after wave 2. **Branch:** `claude/p1-1i-joining`.

**Must not:** push to `main`, merge, tag, release, publish, change `design/mockup/`, edit generated files by hand, or add an undeclared dependency without reporting it. The full list is in "Rules for every package".

## Acceptance

The commands run at the root of the repository, after `npm ci` and `npm run build` in `web/` and `cargo build --release -p bigjson`.

| Point (spec, section 19) | In a cloud session, by 1i | Not possible there, and who checks it |
|---|---|---|
| **1.** 10 GB of JSONL: first screen, and the thumb to the end, while indexing runs | `cargo xtask gen --dataset events --size 2GiB --out target/gen/2g.jsonl`; the test `drags to the end while indexing`; the core test `questions_are_answered_while_the_index_runs` | The 10 GB file. **The owner**, or a local session on the owner's computer: `cargo xtask gen --dataset events --size 10GB --out target/gen/10g.jsonl`, then `target/release/bigjson --no-cache target/gen/10g.jsonl`. Drag the thumb to the bottom at once. Expected: the last record is shown while the status bar still says `indexing`. Delete the file afterwards |
| **2.** Zoom into `orders` and back, the place is kept | `cargo xtask gen --dataset orders --records 250000 --out target/gen/orders.json`; the test `zooms in and back` | nothing |
| **3.** A dropped file from Downloads is opened in place | The tests `opens a dropped file` and `downloads_is_searched`. In the first, the page gets a file object made by the test | A real drop from the real Downloads folder. **The owner**: copy a small `.jsonl` file into Downloads, start `target/release/bigjson` in another folder, drop the file on the page. Expected: the top bar shows the path in Downloads, and the folder of copies is still empty. On a Mac, note whether the system asks for permission |
| **4.** All security tests of section 18 that apply pass | `cargo test -p bigjson --test security --test access --test upload`; the tests of `safety.spec.ts` | nothing |
| **5.** `npx` with the packed packages starts on each platform | Linux x64: the steps under "Done when" of 1h with `--level start --file target/gen/orders.json` | The other four platforms: `release.yml`, started by hand on `main`. It publishes nothing. It costs about 2 US dollars in a private repository, so **the owner** says yes first. After 1i is merged, **the coordinator** (the session that started the packages) starts the run and reads the result |

For point 5, 1i does the Linux part and writes down what is left. `release.yml` with the smoke level `start` is on `main` only after 1i is merged, and then the session of 1i has ended.

**One extra check for the owner, not one of the five points:** in Safari, `Copy record as JSON` on any record must end with `Copied`. Reason: the end-to-end test `row actions` replaces the clipboard function, so it cannot find a refusal.

Release 0.1 itself is no task of this plan. It needs the answers a (npm name) and d (public or private), an npm account, the first publish of each package, and a version other than `0.0.0`. The coordinator plans it with the owner after 1i is merged.

## Spec coverage

| Spec | What | Package and task |
|---|---|---|
| 5 | Records, ids, numbers and estimates | 1a 2, 3; 1b 3; 1f-1 5 |
| 5 | Container paths, repeated names, what a path cannot reach | 1b 4; 1f-1 1, 6; "Container paths for zooming" |
| 6 | Bytes and identity; encoding and kind | 1a 1; 1b 3 |
| 6 | JSONL index | 1a 2, 3 |
| 6 | Single JSON document | 1b 3, 4 |
| 6 | Index cache; `--no-cache`, `--clear-cache` | 1a 5; 1e 1; 1d 2 |
| 6 | How much of a record is sent; outlines and stubs | 1b 5; 1d 4; 1f-1 4, 5; 1f-2 2 |
| 6 | Bytes that are not UTF-8 in a value and in a member's name | 1b 3 |
| 6 | "Reopen as JSONL" and "Reopen as JSON" in the file's menu | 1d 3; 1g 3 |
| 6 | "Zoom in to see all", stubs above 1 MiB, "Copy value" for a large text | 1f-1 6; 1f-2 2, 6 |
| 6 | Broken records; the error row of a document | 1b 1, 3; 1d 4; 1f-2 2, 6 |
| 6 | Changes on disk: grown, changed, gone; reload | 1a 1, 4; 1d 3, 5; 1f-1 6; 1g 6 |
| 7 | Anchor, windows, prefetch, cache of 3,000 records | 1f-1 5; 1f-2 4 |
| 7 | Thumb by bytes, one request at a time | 1f-1 5; 1f-2 5 |
| 7 | Places kept for each container | 1f-1 6; 1f-2 4 |
| 8 | Field profile without suggestions; formats | 1c 1, 2, 3; 1d 4; 1g 3 |
| 12 | Start, port, link, token, cookie, `Host`, `Origin` | 1d 2, 6 |
| 12 | `--host` with `0.0.0.0` or `::`: accepted names and links | 1d 2 |
| 12 | File access under `--root`; relative paths | 1e 3; 1d 2 |
| 12 | `view.hint` with `focus` | 1f-1 6; 1d 5 |
| 12, 14 | The name of a copy | 1e 1, 6; 1d 3 |
| 12 | `files.updated` for a file that grew | 1d 5 |
| 12 | Page safety | 1d 2; 1f-2 3; 1i 2 |
| 12 | Transport: `/ws`, message size, `cancel`, `hello` | 1d 2, 3, 4; 1f-1 2, 3 |
| 12 | `hello`, `cancel`, `file.open`, `file.close`, `file.reload` | 1d 3; 1f-1 2, 6 |
| 12 | `view.open`, `view.window`, `view.close`, `view.hint`, `record.get`; "Rules for windows" | 1d 4; 1f-1 4, 5 |
| 12 | `profile.get`, `profile.ready`, also for the first profile | 1c; 1d 3, 4; 1f-1 6; 1g 1 |
| 12 | `fs.list`, `fs.complete`, `fs.recent`, `fs.locate`, `POST /upload` | 1e 4, 5, 6; 1d 2, 3; 1g 1, 5 |
| 12 | Events `files.updated`, `index.progress`, `view.records`, `file.changed`, `error` | 1d 3, 4, 5; 1f-1 2, 4, 6 |
| 12 | Preferences | 1e 7; 1d 3; 1f-1 6 |
| 13 | Options, exit codes, a folder as an argument, Ctrl+C | 1e 2; 1d 2, 6; 1h 2 |
| 13 | The empty screen without files | 1g 3 |
| 14 | Path completion and recent files in the Open dialog | 1e 4; 1g 1, 5 |
| 14 | Command line, Open dialog, drop, search, copies and their age, stopping a copy | 1e 1, 4, 5, 6; 1d 2; 1g 5; 1i 2 |
| 15 | Modules carried over and new ones | 1f-1, 1f-2, 1g |
| 15 | Breadcrumb with every level, estimates with `≈`, exact shares without | 1f-1 6; 1f-2 3; 1g 3, 4 |
| 15 | Go to with Cancel; copying up to 16 MiB; lost connection; version | 1f-1 2, 6; 1g 4, 6 |
| 15 | Keyboard use and roles, as in the preview | 1f-2 6; 1g 2, 3, 6; 1i 2 (`every shortcut`) |
| 15 | Row actions on the real page | 1g 6; 1i 2 |
| 15 | Four browsers | 1i 2, 3 (Chromium stands for Chrome and Edge, WebKit for Safari) |
| 16 | Packages, launcher, five platforms, size, no install scripts | 1h 1, 2, 3; 1d 1 (its tests in CI); 1i 5 (the start command) |
| 16 | Release workflow | 1h 4; 1i 5 |
| 17 | `not_found`, `no_permission`, `is_folder`, `encoding`, `outside_root`, `read_failed` | 1a 1; 1e 1, 3; 1d 3; 1g 5 |
| 17 | `bad_id`, `container_gone`, `not_open`, `bad_request`, `cancelled`, `internal` | 1d 3, 4; 1f-1 2, 5, 6 |
| 17 | `upload`, `too_large`, `read_only` | 1e 6; 1d 2, 4; 1f-1 3, 6; 1g 5 |
| 17 | A window that fails: `read_failed`, `changed`, `internal` | 1f-1 5, 6 |
| 17 | Port in use, no free port, browser does not open | 1d 2, 6 |
| 17 | 401 and 403 pages; connection lost | 1d 2; 1f-1 2; 1g 6 |
| 18 | Property tests: scanner, index lookups | 1b 1; 1a 3 |
| 18 | Property test: evaluator; the cases file | 2a 3, 5 |
| 18 | Server and security tests | 1d 2 to 5; 1e 3, 6 |
| 18 | UI unit tests, end-to-end tests in three browsers, HTML as text | 1f-1, 1f-2, 1g; 1i 2 |
| 18 | Benchmark of the index; the targets of reading | 1a 6; 1i 6 |
| 18 | CI: `web/dist` before the Rust job | 1d 1 |

## Not in phase 1

| What | Where it comes |
|---|---|
| Filter, count, suggestions, "Filter by this", density marks, `analyze`, `view.count` | phase 2 |
| Conditions in the field card and in the suggestion strip | phase 2. The card shows types, numbers and top values already |
| Editing, undo, Save, Save as, export, bulk changes, the question before closing | phase 3 |
| "Save as" in the banner of a deleted file, "Export pending changes" | phase 3 |
| Schema check | phase 4 |
| Fuzzing, the nightly run on 10 GB, signing, the last gaps in keyboard use | phase 5 |
| The check of contrast at WCAG AA and of reduced motion | phase 5, package 5d. Phase 1 carries over the roles, the keyboard use, the colours and the reduced-motion rule of the preview unchanged. Checked on 2026-12-23 with the colours of `design/mockup/css/tokens.css`: on the main background every text colour has a contrast of at least 4.5, except punctuation (4.3 in the dark theme, 4.2 in the light one); on the highlight background `--bg-active` the faint text has 3.6 and 3.9. So 5d has to change colours |
| Publishing to npm, a tag, a GitHub release | after 1i, with the owner |
| Reading compressed files and standard input | spec, section 21 |
