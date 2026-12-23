# bigjson phase 0, part 1: Core — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Create the repository base and fix the interfaces of `bigjson-core`, so that the packages of phases 1 and 2 can be built at the same time.

**Architecture:** One cargo workspace with a core library, the program and developer commands. The core is synchronous: it reads through the trait `ReadAt`, and everything that shows or tests records asks the trait `Container` where they lie. Shared words, limits and errors are finished here; the bodies of the other modules are left to named packages, each with tests that show its use.

**Tech Stack:** Rust 1.96.0, edition 2024. In the core: regex 1.13.2 and thiserror 2.0.23 are used now; memchr 2.8.4, rayon 1.12.0 and sha2 0.11.3 are ready for package 1a. In tests: proptest 1.12.0, serde_json 1.0.157, tempfile 3.27.0.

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

### Task 1: Repository base

**Files:**
- Create: `Cargo.toml`
- Create: `.gitignore`
- Create: `.gitattributes`
- Create: `rust-toolchain.toml`
- Create: `.cargo/config.toml`
- Create: `crates/bigjson-core/Cargo.toml`
- Create: `crates/bigjson-core/src/lib.rs`
- Create: `crates/bigjson/Cargo.toml`
- Create: `crates/bigjson/src/lib.rs`
- Create: `crates/bigjson/src/main.rs`
- Create: `crates/bigjson/src/assets.rs`
- Create: `crates/bigjson/src/browse.rs`
- Create: `crates/bigjson/src/cli.rs`
- Create: `crates/bigjson/src/files.rs`
- Create: `crates/bigjson/src/prefs.rs`
- Create: `crates/bigjson/src/protocol.rs`
- Create: `crates/bigjson/src/server.rs`
- Create: `crates/bigjson/src/session.rs`
- Create: `xtask/Cargo.toml`
- Create: `xtask/src/main.rs`
- Create: `xtask/src/generate.rs`
- Create: `xtask/src/npm.rs`
- Create: `Cargo.lock` (a copy of `docs/superpowers/plans/locks/Cargo.lock`)
- Test: `crates/bigjson/tests/version.rs`

**Interfaces:**
- Consumes: nothing from other tasks. The repository already holds `docs/` and `design/`, and in `docs/` the lock file `docs/superpowers/plans/locks/Cargo.lock`.
- Produces: the crates `bigjson-core`, `bigjson` and `xtask`; the command `cargo xtask <gen|npm>`; `generate::Args`, `generate::run(args: Args) -> ExitCode` and the same two names in `npm`, which packages 0d and 1h fill; an empty module file for each module of `crates/bigjson`.

- [ ] **Step 1: Create the files of the workspace**

All crate versions are declared once, in the root `Cargo.toml`. `rust-toolchain.toml` makes `rustup` install Rust 1.96.0 at the first cargo command.

**File: `Cargo.toml`**

```toml
[workspace]
resolver = "3"
members = ["crates/bigjson-core", "crates/bigjson", "xtask"]

[workspace.package]
version = "0.0.0"
edition = "2024"
rust-version = "1.96"
license = "MIT"
repository = "https://github.com/nullseal/bigjson"
publish = false

# Every outside crate is declared here, once, with its version. The members
# already list the crates that the packages of phase 1 will need, so packages
# that are built at the same time do not all edit the same manifest.
[workspace.dependencies]
bigjson-core = { path = "crates/bigjson-core" }

anyhow = "1.0.105"
axum = { version = "0.8.9", features = ["ws"] }
clap = { version = "4.6.10", features = ["derive"] }
directories = "6.0.0"
futures-util = "0.3.34"
getrandom = "0.4.4"
libm = { version = "0.2.16", default-features = false }
memchr = "2.8.4"
notify = "9.0.1"
open = "5.4.5"
percent-encoding = "2.3.2"
proptest = "1.12.0"
rayon = "1.12.0"
regex = "1.13.2"
rust-embed = { version = "8.14.0", features = ["interpolate-folder-path", "mime-guess"] }
serde = { version = "1.0.230", features = ["derive"] }
serde_json = { version = "1.0.157", features = ["raw_value"] }
sha2 = "0.11.3"
subtle = "2.6.1"
tempfile = "3.27.0"
thiserror = "2.0.23"
tokio = { version = "1.55.0", features = ["fs", "io-util", "macros", "net", "rt-multi-thread", "signal", "sync", "time"] }
tracing = "0.1.45"
tracing-subscriber = "0.3.24"
ts-rs = "12.0.1"

[workspace.lints.rust]
unsafe_code = "forbid"
```

**File: `rust-toolchain.toml`**

```toml
[toolchain]
channel = "1.96.0"
profile = "minimal"
components = ["rustfmt", "clippy"]
```

**File: `.cargo/config.toml`**

```toml
[alias]
xtask = "run --package xtask --release --"

[env]
# Where `cargo test -p bigjson` writes the TypeScript protocol types.
TS_RS_EXPORT_DIR = { value = "web/src/protocol", relative = true }
# Sizes and offsets are below 2^53, so they are plain numbers in TypeScript.
TS_RS_LARGE_INT = "number"
```

**File: `.gitignore`**

```text
/target/
node_modules/
/web/dist/
.DS_Store
```

**File: `.gitattributes`**

```text
# Text files have LF line ends on every system.
* text=auto eol=lf

# Data files are never converted: their bytes are what the tests are about.
*.jsonl -text
*.ndjson -text
**/fixtures/** -text
```

- [ ] **Step 2: Create the core crate**

**File: `crates/bigjson-core/Cargo.toml`**

```toml
[package]
name = "bigjson-core"
description = "Reads, indexes, filters and edits very large JSON and JSONL files. No network, no async."
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true
repository.workspace = true
publish.workspace = true

[lints]
workspace = true

[dependencies]
memchr.workspace = true
rayon.workspace = true
regex.workspace = true
sha2.workspace = true
thiserror.workspace = true

[dev-dependencies]
proptest.workspace = true
serde_json.workspace = true
tempfile.workspace = true
```

**File: `crates/bigjson-core/src/lib.rs`**

```rust
//! Everything bigjson knows about files and records. No network, no async.
```

- [ ] **Step 3: Write the test of the program**

**File: `crates/bigjson/tests/version.rs`**

```rust
//! The program starts and says which version it is.

use std::process::Command;

#[test]
fn prints_its_name_and_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_bigjson"))
        .output()
        .expect("the bigjson program starts");
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).expect("the output is UTF-8");
    assert_eq!(
        text.trim_end(),
        format!("bigjson {}", env!("CARGO_PKG_VERSION"))
    );
}
```

- [ ] **Step 4: Create the program crate**

Each module file holds only its doc comment. Later packages replace these files.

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
ts-rs.workspace = true

[dev-dependencies]
tempfile.workspace = true
```

**File: `crates/bigjson/src/lib.rs`**

```rust
//! The library half of the `bigjson` program: command line, HTTP and WebSocket
//! server, file browsing, preferences and the embedded UI.
//!
//! `main.rs` calls into this library. Tests use it to start a server in the
//! test process.

pub mod assets;
pub mod browse;
pub mod cli;
pub mod files;
pub mod prefs;
pub mod protocol;
pub mod server;
pub mod session;
```

**File: `crates/bigjson/src/main.rs`**

```rust
//! The `bigjson` program. Until phase 1 it only prints its version.

fn main() {
    println!("bigjson {}", env!("CARGO_PKG_VERSION"));
}
```

**File: `crates/bigjson/src/assets.rs`**

```rust
//! The UI files built from `web/`, embedded in the program. Written in phase 1, package 1d.
```

**File: `crates/bigjson/src/browse.rs`**

```rust
//! File browsing for the Open dialog, finding a dropped file, uploads (`fs.*`). Written in phase 1, package 1e.
```

**File: `crates/bigjson/src/cli.rs`**

```rust
//! The command line of section 13 of the design spec. Written in phase 1, package 1e.
```

**File: `crates/bigjson/src/files.rs`**

```rust
//! The open files, shared by all tabs. Written in phase 1, package 1d.
```

**File: `crates/bigjson/src/prefs.rs`**

```rust
//! Preferences, filter history and recent files, stored in the user's configuration folder. Written in phase 1, package 1e.
```

**File: `crates/bigjson/src/protocol.rs`**

```rust
//! The messages between the server and the UI. Written in phase 0, package 0b.
```

**File: `crates/bigjson/src/server.rs`**

```rust
//! HTTP routes and access checks. Written in phase 1, package 1d.
```

**File: `crates/bigjson/src/session.rs`**

```rust
//! One session per WebSocket: its requests and views. Written in phase 1, package 1d.
```

- [ ] **Step 5: Create the developer commands**

**File: `xtask/Cargo.toml`**

```toml
[package]
name = "xtask"
description = "Developer commands for bigjson: cargo xtask gen, cargo xtask npm."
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

clap.workspace = true
libm.workspace = true

[dev-dependencies]
serde_json.workspace = true
tempfile.workspace = true
```

**File: `xtask/src/main.rs`**

```rust
//! Developer commands, run as `cargo xtask <command>`.

use std::process::ExitCode;

use clap::{Parser, Subcommand};

// `gen` is a reserved word in edition 2024, so the module has the long name.
mod generate;
mod npm;

#[derive(Parser)]
#[command(name = "xtask", about = "Developer commands for bigjson")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write a synthetic test file.
    Gen(generate::Args),
    /// Assemble the npm packages.
    Npm(npm::Args),
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Gen(args) => generate::run(args),
        Command::Npm(args) => npm::run(args),
    }
}
```

**File: `xtask/src/generate.rs`**

```rust
//! `cargo xtask gen`: writes synthetic test files. Written in phase 0, package 0d.

use std::process::ExitCode;

/// Options of `cargo xtask gen`.
#[derive(clap::Args)]
pub struct Args {}

/// Runs the command and returns its exit code.
pub fn run(_args: Args) -> ExitCode {
    eprintln!("cargo xtask gen is not written yet (phase 0, package 0d)");
    ExitCode::from(2)
}
```

**File: `xtask/src/npm.rs`**

```rust
//! `cargo xtask npm`: assembles the npm packages. Written in phase 1, package 1h.

use std::process::ExitCode;

/// Options of `cargo xtask npm`.
#[derive(clap::Args)]
pub struct Args {}

/// Runs the command and returns its exit code.
pub fn run(_args: Args) -> ExitCode {
    eprintln!("cargo xtask npm is not written yet (phase 1, package 1h)");
    ExitCode::from(2)
}
```

- [ ] **Step 6: Build**

Run:

```bash
cp docs/superpowers/plans/locks/Cargo.lock Cargo.lock
cargo build --workspace
cmp Cargo.lock docs/superpowers/plans/locks/Cargo.lock
```

The first command takes the lock file that this plan was tested with, so that the build uses the same version of every crate. Cargo leaves it as it is, and `cmp` prints nothing. If `cmp` reports a difference, stop and report it: the manifests and the lock file no longer agree. `Cargo.lock` is committed and never edited by hand.

Expected:

```text
Finished `dev` profile [unoptimized + debuginfo]
```

- [ ] **Step 7: Run the program and a developer command**

Run:

```bash
cargo run -q -p bigjson
cargo xtask gen
```

The second command ends with exit code 2 until package 0d is done. Cargo prints its own build lines before the text.

Expected:

```text
bigjson 0.0.0
cargo xtask gen is not written yet (phase 0, package 0d)
```

- [ ] **Step 8: Run all checks**

Run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The counts are the sums over all test programs. Expected:

```text
cargo fmt: no output
cargo clippy: Finished, no warning
cargo test: 1 passed, 0 ignored, 0 failed
```

- [ ] **Step 9: Commit**

```bash
git add Cargo.toml .gitignore .gitattributes rust-toolchain.toml .cargo/config.toml crates/bigjson-core/Cargo.toml crates/bigjson-core/src/lib.rs crates/bigjson/Cargo.toml crates/bigjson/src/lib.rs crates/bigjson/src/main.rs crates/bigjson/src/assets.rs crates/bigjson/src/browse.rs crates/bigjson/src/cli.rs crates/bigjson/src/files.rs crates/bigjson/src/prefs.rs crates/bigjson/src/protocol.rs crates/bigjson/src/server.rs crates/bigjson/src/session.rs xtask/Cargo.toml xtask/src/main.rs xtask/src/generate.rs xtask/src/npm.rs crates/bigjson/tests/version.rs Cargo.lock
git commit -m "chore: add the workspace and the crate skeletons"
```

### Task 2: Limits

**Files:**
- Create: `crates/bigjson-core/src/limits.rs`
- Modify: `crates/bigjson-core/src/lib.rs` (the whole file is replaced)
- Test: `crates/bigjson-core/tests/limits.rs`

**Interfaces:**
- Consumes: nothing.
- Produces: `bigjson_core::limits`, one constant for each number:
  - `u64`: `KIB`, `MIB`, `GIB`, `IDENTITY_PART_BYTES`, `ENCODING_PROBE_BYTES`, `KIND_PROBE_BYTES`, `CHUNK_BYTES`, `INDEX_STEP`, `NESTED_INDEX_ABOVE_BYTES`, `CACHED_INDEX_MIN_FILE_BYTES`, `INDEX_CACHE_MAX_BYTES`, `ONE_LINE_MAX_BYTES`, `WHOLE_TEXT_MAX_BYTES`, `STUB_ABOVE_BYTES`, `OUTLINE_MAX_BYTES`, `BEGINNING_BYTES`, `DRAW_CHECK_MAX_BYTES`, `SYNTAX_ERROR_CONTEXT_BYTES`, `WINDOW_MAX_TEXT_BYTES`, `TESTED_RECORD_MAX_BYTES`, `TESTED_ALONE_ABOVE_BYTES`, `KEPT_RESULTS_MAX_BYTES`, `SAMPLE_PLACES`, `SAMPLE_PLACE_MAX_BYTES`, `SAMPLE_AFTER_INDEX_UNDER_BYTES`, `SAMPLE_MAX_RECORDS`, `RAW_EDIT_MAX_BYTES`, `DUPLICATE_MAX_BYTES`, `MESSAGE_MAX_BYTES`, `COPY_MAX_BYTES`
  - `usize`: `WINDOW_MAX_RECORDS`, `UI_PREFETCH_SCREENS`, `UI_WINDOW_CACHE_RECORDS`, `PASS_SPARE_CORES`, `DENSITY_PARTS`, `KEPT_EARLIER_RESULTS`, `CONDITION_MAX_DEPTH`, `HINT_MAX_DISTANCE`, `SAMPLE_RECORDS_PER_PLACE`, `LISTED_MEMBERS_MAX`, `TOP_VALUES_MAX`, `DISTINCT_VALUES_MAX`, `VIOLATION_KINDS_MAX`, `VIOLATIONS_PER_RECORD_MAX`, `INFERRED_ENUM_MAX_VALUES`, `BULK_PREVIEW_RECORDS`, `TOKEN_BYTES`, `PATH_COMPLETIONS_MAX`, `FOLDER_ENTRIES_MAX`, `KEPT_IDS_MAX`, `CHANGE_TEXT_MAX_CHARS`, `RECENT_FILES_MAX`, `FILTER_HISTORY_MAX`, `LOCATE_DEPTH_START_FOLDER`, `LOCATE_DEPTH_USER_FOLDERS`, `UI_ONE_LINE_CHARS`, `UI_ONE_LINE_CHARS_WRAPPED`
  - `f64`: `NUMBERS_PERCENTILE`, `LARGE_RECORD_PERCENTILE`, `PROFILE_FORMAT_MIN_SHARE`, `INFERRED_TYPE_MIN_SHARE`, `INFERRED_FORMAT_MIN_SHARE`
  - `u16`: `FIRST_PORT`, `LAST_PORT`
  - `Duration`: `DOWNLOAD_LIFETIME`, `LOCATE_TIME_MAX`, `UPLOADED_COPY_MAX_AGE`, `RECONNECT_INTERVAL`, `RECONNECT_TIME_MAX`
  - `u32`: `PROGRESS_EVENTS_PER_SECOND`

- [ ] **Step 1: Write the failing test**

The constants are checked by the compiler, inside `const { }` blocks.

**File: `crates/bigjson-core/tests/limits.rs`**

```rust
//! Relations between limits that must hold.
//!
//! The limits are constants, so the compiler checks these relations: when one
//! does not hold, this file does not compile, and the message shows which.

use bigjson_core::limits::*;

/// JSON writes a control character as six bytes, such as `\u0001`. Nothing
/// grows more than that when it is put into a message.
const WORST_GROWTH: u64 = 6;

/// Room for the other fields of one record in a window: ids, numbers, names
/// of fields, a reason.
const FIELDS_OF_A_RECORD: u64 = 4 * KIB;

#[test]
fn a_full_window_fits_in_one_message() {
    const {
        let text = WINDOW_MAX_TEXT_BYTES * WORST_GROWTH;
        let fields = WINDOW_MAX_RECORDS as u64 * FIELDS_OF_A_RECORD;
        assert!(text + fields <= MESSAGE_MAX_BYTES);
    }
}

#[test]
fn a_window_holds_all_its_records_as_one_line_texts() {
    const { assert!(WINDOW_MAX_RECORDS as u64 * ONE_LINE_MAX_BYTES <= WINDOW_MAX_TEXT_BYTES) }
}

#[test]
fn a_window_holds_at_least_one_whole_record() {
    const { assert!(WHOLE_TEXT_MAX_BYTES <= WINDOW_MAX_TEXT_BYTES) }
}

#[test]
fn a_copied_record_of_quotes_only_fits_in_one_message() {
    const { assert!(COPY_MAX_BYTES * 2 + FIELDS_OF_A_RECORD <= MESSAGE_MAX_BYTES) }
}

#[test]
fn an_outline_and_a_whole_record_fit_in_one_message() {
    const {
        assert!(OUTLINE_MAX_BYTES * WORST_GROWTH <= MESSAGE_MAX_BYTES);
        assert!(WHOLE_TEXT_MAX_BYTES * WORST_GROWTH <= MESSAGE_MAX_BYTES);
    }
}

#[test]
fn a_stub_is_smaller_than_what_is_sent_whole() {
    const {
        assert!(STUB_ABOVE_BYTES < WHOLE_TEXT_MAX_BYTES);
        assert!(BEGINNING_BYTES < STUB_ABOVE_BYTES);
    }
}

#[test]
fn whatever_is_opened_whole_can_be_checked_edited_and_copied() {
    const {
        assert!(WHOLE_TEXT_MAX_BYTES <= DRAW_CHECK_MAX_BYTES);
        assert!(WHOLE_TEXT_MAX_BYTES <= RAW_EDIT_MAX_BYTES);
        assert!(RAW_EDIT_MAX_BYTES <= COPY_MAX_BYTES);
        assert!(COPY_MAX_BYTES <= TESTED_RECORD_MAX_BYTES);
        assert!(TESTED_ALONE_ABOVE_BYTES < TESTED_RECORD_MAX_BYTES);
    }
}

#[test]
fn a_filter_never_reads_an_object_in_which_a_path_takes_the_first_name() {
    // See `path::PathStep::Key`.
    const { assert!(TESTED_RECORD_MAX_BYTES <= NESTED_INDEX_ABOVE_BYTES) }
}

#[test]
fn the_even_sample_is_as_large_as_the_largest_sample() {
    const { assert!(SAMPLE_PLACES * SAMPLE_RECORDS_PER_PLACE as u64 == SAMPLE_MAX_RECORDS) }
}

#[test]
fn one_place_of_the_sample_is_read_with_one_question() {
    // `Container::records` stops after `CHUNK_BYTES`.
    const { assert!(SAMPLE_PLACE_MAX_BYTES <= CHUNK_BYTES) }
}

#[test]
fn listed_values_are_a_part_of_the_distinct_values() {
    const {
        assert!(TOP_VALUES_MAX <= DISTINCT_VALUES_MAX);
        assert!(INFERRED_ENUM_MAX_VALUES <= TOP_VALUES_MAX);
    }
}

#[test]
fn the_ports_are_a_range_of_one_hundred() {
    const { assert!(LAST_PORT - FIRST_PORT == 99) }
}
```

- [ ] **Step 2: Run it and see it fail**

Run:

```bash
cargo test -p bigjson-core --test limits
```

Expected:

```text
error[E0432]: unresolved import `bigjson_core::limits`
```

- [ ] **Step 3: Write the constants**

**File: `crates/bigjson-core/src/limits.rs`**

```rust
//! Every number that the design spec fixes: sizes, counts and times.
//!
//! No other Rust file of the workspace repeats one of these numbers. "Spec"
//! means `docs/superpowers/specs/2026-12-23-bigjson-design.md`, "Conditions
//! reference" and "UI reference" the two documents beside it.
//!
//! Sizes are in bytes and typed `u64`, like file offsets. Counts are `usize`
//! where they are the length of a list in memory, otherwise `u64`. "At most"
//! and "or fewer" include the number itself; "above" does not.
//!
//! The performance targets of spec section 18 are goals to measure, not
//! limits, so they are not here.

use std::time::Duration;

/// 1 KiB in bytes: a power of 1,024 (spec, "Words used here").
pub const KIB: u64 = 1024;
/// 1 MiB in bytes (spec, "Words used here").
pub const MIB: u64 = 1024 * KIB;
/// 1 GiB in bytes (spec, "Words used here").
pub const GIB: u64 = 1024 * MIB;

// ------------------------------------------------- opening a file, section 6

/// The first and the last part of a file that its identity hashes, each this
/// long. For a shorter file both hashes cover the whole file (spec section 6,
/// "Bytes and identity"). The page hashes the same parts of a dropped file
/// (spec section 14).
pub const IDENTITY_PART_BYTES: u64 = 64 * KIB;

/// The first bytes of a file that show a UTF-16 or UTF-32 file (spec section
/// 6, "Encoding and kind", step 1).
pub const ENCODING_PROBE_BYTES: u64 = 4;

/// How far from the start of a file the end of its first line is looked for,
/// to decide whether it is JSONL (spec section 6, "Encoding and kind").
pub const KIND_PROBE_BYTES: u64 = 64 * MIB;

// ------------------------------------------------------- the index, section 6

/// Size of one chunk of a JSONL file, and the least size of one chunk of a
/// container in a document (spec section 6, "JSONL index" and "Single JSON
/// document").
pub const CHUNK_BYTES: u64 = 4 * MIB;

/// The index keeps the offset of every record whose place is a multiple of
/// this (spec section 6, "JSONL index" and "Single JSON document").
pub const INDEX_STEP: u64 = 64;

/// A container inside a value that is larger than this is indexed by any pass
/// that reads the value (spec section 6, "Single JSON document").
pub const NESTED_INDEX_ABOVE_BYTES: u64 = 64 * MIB;

/// Files of this size or more have their index saved in the cache folder
/// (spec section 6, "Index cache").
pub const CACHED_INDEX_MIN_FILE_BYTES: u64 = 256 * MIB;

/// Most bytes that all saved indexes take together (spec section 6, "Index
/// cache").
pub const INDEX_CACHE_MAX_BYTES: u64 = GIB;

// --------------------------------------- how much of a record is sent, section 6

/// Longest one-line text of a record (spec section 6, "How much of a record is
/// sent").
pub const ONE_LINE_MAX_BYTES: u64 = 4 * KIB;

/// Largest record or value that is sent whole when it is opened (spec section
/// 6, "How much of a record is sent").
pub const WHOLE_TEXT_MAX_BYTES: u64 = MIB;

/// A value inside an opened record that is larger than this is sent as a stub
/// (spec section 6, "How much of a record is sent").
pub const STUB_ABOVE_BYTES: u64 = 256 * KIB;

/// Longest outline (spec section 6, "How much of a record is sent").
pub const OUTLINE_MAX_BYTES: u64 = MIB;

/// How much is shown of a text value that is too large to open (spec section
/// 6, "How much of a record is sent").
pub const BEGINNING_BYTES: u64 = 4 * KIB;

/// Largest record that is checked for validity just to draw it (spec section
/// 6, "How much of a record is sent").
pub const DRAW_CHECK_MAX_BYTES: u64 = MIB;

/// How many bytes after a syntax error in a document are shown (spec section
/// 6, "Broken records").
pub const SYNTAX_ERROR_CONTEXT_BYTES: u64 = 200;

// ----------------------------------------------------------- windows, section 7

/// Most records in one window (spec section 7).
pub const WINDOW_MAX_RECORDS: usize = 200;

/// A window is cut after this much text (spec section 7).
pub const WINDOW_MAX_TEXT_BYTES: u64 = 4 * MIB;

/// The UI asks for the next window when fewer than this many screens of
/// records are left on one side (spec section 7).
pub const UI_PREFETCH_SCREENS: usize = 2;

/// Most records that the UI keeps in its window cache (spec section 7).
pub const UI_WINDOW_CACHE_RECORDS: usize = 3_000;

// ---------------------------------------- conditions and the pass, section 8

/// A record above this size is not read by a filter or a schema check (spec
/// section 8, "Testing one record").
pub const TESTED_RECORD_MAX_BYTES: u64 = 64 * MIB;

/// Records above this size are tested one at a time (spec section 8, "Testing
/// one record").
pub const TESTED_ALONE_ABOVE_BYTES: u64 = 16 * MIB;

/// Processor cores that a pass leaves free. It uses at least one (spec
/// section 4).
pub const PASS_SPARE_CORES: usize = 1;

/// Equal parts of a container's bytes in which the density of matches is
/// counted (spec section 8, "The pass").
pub const DENSITY_PARTS: usize = 1_024;

/// Earlier results that are kept for each container, besides the current one
/// (spec section 8, "The pass").
pub const KEPT_EARLIER_RESULTS: usize = 2;

/// Memory for the kept results of all files together (spec section 8, "The
/// pass"). The spec writes MB, so this is decimal.
pub const KEPT_RESULTS_MAX_BYTES: u64 = 256_000_000;

/// Deepest nesting of parentheses, calls, `not` and unary minus in a condition
/// (Conditions reference, section 14.6).
pub const CONDITION_MAX_DEPTH: usize = 200;

/// Largest edit distance at which an error message still suggests a known word
/// (Conditions reference, section 12.3).
pub const HINT_MAX_DISTANCE: usize = 2;

// -------------------------------------------------- the field profile, section 8

/// Evenly spaced places at which a container is sampled (spec section 8,
/// "Field profile and suggestions").
pub const SAMPLE_PLACES: u64 = 200;

/// Most records read at one place (spec section 8, "Field profile and
/// suggestions").
pub const SAMPLE_RECORDS_PER_PLACE: usize = 100;

/// A place ends after this many bytes (spec section 8, "Field profile and
/// suggestions").
pub const SAMPLE_PLACE_MAX_BYTES: u64 = MIB;

/// A container under this size is indexed before its profile is taken (spec
/// section 8, "Field profile and suggestions").
pub const SAMPLE_AFTER_INDEX_UNDER_BYTES: u64 = 64 * MIB;

/// Most records in a sample. A small container with this many records or fewer
/// is read whole; the first sample of a large document has this many (spec
/// section 8, "Field profile and suggestions").
pub const SAMPLE_MAX_RECORDS: u64 = 20_000;

/// The high percentile of the numbers of a field (spec section 8, "Field
/// profile and suggestions").
pub const NUMBERS_PERCENTILE: f64 = 0.95;

/// The percentile of record sizes above which a record counts as very large
/// (spec section 8, "Field profile and suggestions").
pub const LARGE_RECORD_PERCENTILE: f64 = 0.99;

/// An object with this many members or fewer reports its members in the
/// profile (spec section 8, "Object containers").
pub const LISTED_MEMBERS_MAX: usize = 1_000;

/// Most frequent values that the profile lists for a field (Conditions
/// reference, section 13.3).
pub const TOP_VALUES_MAX: usize = 12;

/// A field with more distinct sampled values than this lists none (UI
/// reference, section 5, "Suggestions").
pub const DISTINCT_VALUES_MAX: usize = 50;

/// Least share of a field's texts that fit a format for the profile to name it
/// (UI reference, section 5, "Suggestions").
pub const PROFILE_FORMAT_MIN_SHARE: f64 = 0.9;

// ------------------------------------------------------ schema check, section 9

/// Violation kinds that are counted separately (spec section 9).
pub const VIOLATION_KINDS_MAX: usize = 1_000;

/// Most violations listed for one record (spec section 12, "Requests").
pub const VIOLATIONS_PER_RECORD_MAX: usize = 20;

/// Least share of the sampled values that have a type for an inferred schema
/// to name that type alone (spec section 9).
pub const INFERRED_TYPE_MIN_SHARE: f64 = 0.99;

/// Most distinct sampled texts for an inferred `enum` (spec section 9).
pub const INFERRED_ENUM_MAX_VALUES: usize = 12;

/// Least share of the sampled values that fit a format for an inferred
/// `format` (spec section 9).
pub const INFERRED_FORMAT_MIN_SHARE: f64 = 0.99;

// ---------------------------------------------------------- editing, section 10

/// Largest record that can be edited as raw text (spec section 10, "The
/// overlay").
pub const RAW_EDIT_MAX_BYTES: u64 = MIB;

/// Largest record that can be duplicated (spec section 10, "The overlay").
pub const DUPLICATE_MAX_BYTES: u64 = 16 * MIB;

/// Records shown before and after in the dialog of a bulk change (spec section
/// 10, "Bulk changes").
pub const BULK_PREVIEW_RECORDS: usize = 3;

// ---------------------------------------------- server and protocol, section 12

/// First port that is tried without `--port` (spec section 12, "Start").
pub const FIRST_PORT: u16 = 4190;

/// Last port that is tried without `--port` (spec section 12, "Start").
pub const LAST_PORT: u16 = 4289;

/// Length of the random access token: 128 bits (spec section 12, "Access").
pub const TOKEN_BYTES: usize = 16;

/// Longest message on the WebSocket (spec section 12, "Transport").
pub const MESSAGE_MAX_BYTES: u64 = 40 * MIB;

/// How long the link of a download works (spec section 12, "Transport").
pub const DOWNLOAD_LIFETIME: Duration = Duration::from_secs(60);

/// Most paths in an answer to `fs.complete` (spec section 12, "Requests").
pub const PATH_COMPLETIONS_MAX: usize = 20;

/// Most entries in an answer to `fs.list` (spec section 12, "Requests").
pub const FOLDER_ENTRIES_MAX: usize = 10_000;

/// Most record ids in `keep` of a `view.hint` (spec section 12, "Requests").
pub const KEPT_IDS_MAX: usize = 1_000;

/// Largest record or value that is sent whole for copying (spec section 12,
/// "Requests", `full`; section 15, "Other rules").
pub const COPY_MAX_BYTES: u64 = 16 * MIB;

/// `before` and `after` in `change.list` are cut after this many characters
/// (spec section 12, "Requests").
pub const CHANGE_TEXT_MAX_CHARS: usize = 400;

/// Most events of one kind in a second, for `index.progress` and `view.count`
/// (spec section 12, "Events").
pub const PROGRESS_EVENTS_PER_SECOND: u32 = 10;

/// Recent files that are remembered (spec section 12, "Preferences").
pub const RECENT_FILES_MAX: usize = 20;

/// Filters that the history keeps, starred ones not counted (spec section 12,
/// "Preferences").
pub const FILTER_HISTORY_MAX: usize = 200;

// ---------------------------------------------------- opening files, section 14

/// How long the server looks for a dropped file (spec section 14).
pub const LOCATE_TIME_MAX: Duration = Duration::from_secs(2);

/// Folder levels searched below the folder in which bigjson was started (spec
/// section 14).
pub const LOCATE_DEPTH_START_FOLDER: usize = 4;

/// Folder levels searched below Downloads, Desktop and Documents (spec section
/// 14).
pub const LOCATE_DEPTH_USER_FOLDERS: usize = 3;

/// Age at which an uploaded copy is deleted: 7 days (spec section 14).
pub const UPLOADED_COPY_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

// --------------------------------------------------------------- UI, section 15

/// Characters of the one-line text that the UI draws without Wrap (spec
/// section 15, "Where the product differs from the preview").
pub const UI_ONE_LINE_CHARS: usize = 700;

/// The same with Wrap (spec section 15).
pub const UI_ONE_LINE_CHARS_WRAPPED: usize = 6_000;

/// Time between two attempts of the page to connect again (spec section 15,
/// "Other rules").
pub const RECONNECT_INTERVAL: Duration = Duration::from_secs(1);

/// How long the page tries to connect again (spec section 15, "Other rules").
pub const RECONNECT_TIME_MAX: Duration = Duration::from_secs(5);
```

**File: `crates/bigjson-core/src/lib.rs`**

```rust
//! Everything bigjson knows about files and records. No network, no async.
//!
//! Every function here blocks. The program calls them on threads of its own,
//! and stops a long one with a cancel signal. Progress is asked for, never
//! reported.
//!
//! | Module | Does |
//! |---|---|
//! | [`limits`] | Holds every number of the design spec |

#![warn(missing_docs)]

pub mod limits;
```

- [ ] **Step 4: Run the test and see it pass**

Run:

```bash
cargo test -p bigjson-core --test limits
```

Expected:

```text
test result: ok. 12 passed; 0 failed
```

- [ ] **Step 5: Run all checks**

Run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The counts are the sums over all test programs. Expected:

```text
cargo fmt: no output
cargo clippy: Finished, no warning
cargo test: 13 passed, 0 ignored, 0 failed
```

- [ ] **Step 6: Commit**

```bash
git add crates/bigjson-core/src/limits.rs crates/bigjson-core/src/lib.rs crates/bigjson-core/tests/limits.rs
git commit -m "feat: add the limits of the design spec"
```

### Task 3: Spans, three-valued logic, kinds and the cancel signal

**Files:**
- Create: `crates/bigjson-core/src/span.rs`
- Create: `crates/bigjson-core/src/truth.rs`
- Create: `crates/bigjson-core/src/kind.rs`
- Create: `crates/bigjson-core/src/cancel.rs`
- Modify: `crates/bigjson-core/src/lib.rs` (the whole file is replaced)
- Test: `crates/bigjson-core/tests/vocabulary.rs`

**Interfaces:**
- Consumes: `limits::CHUNK_BYTES`, in a doc comment.
- Produces: 

  ```rust
  // bigjson_core::span
  pub struct Span {
      pub start: u64,
      pub end: u64,
  }
  impl Span {
      pub fn new(start: u64, end: u64) -> Self;
      pub fn len(self) -> u64;
      pub fn is_empty(self) -> bool;
      pub fn contains(self, offset: u64) -> bool;
      pub fn moved(self, by: u64) -> Self;
      pub fn range(self) -> Range<usize>;
  }
  ```
  ```rust
  // bigjson_core::truth
  pub enum Truth {
      True,
      False,
      Unknown,
  }
  impl Truth {
      pub fn is_true(self) -> bool;
      pub fn and(self, other: Self) -> Self;
      pub fn or(self, other: Self) -> Self;
  }
  impl std::ops::Not for Truth {
      type Output = Self;
      fn not(self) -> Self;
  }
  impl From<bool> for Truth {
      fn from(value: bool) -> Self;
  }
  ```
  ```rust
  // bigjson_core::kind
  pub enum FileKind {
      Jsonl,
      Json,
  }
  pub enum ContainerKind {
      List,
      Object,
  }
  pub enum ValueKind {
      String,
      Number,
      Boolean,
      Null,
      Array,
      Object,
  }
  impl ValueKind {
      pub fn name(self) -> &'static str;
  }
  ```
  ```rust
  // bigjson_core::cancel
  pub struct Cancel(Arc<AtomicBool>);
  impl Cancel {
      pub fn new() -> Self;
      pub fn cancel(&self);
      pub fn is_cancelled(&self) -> bool;
  }
  ```

- [ ] **Step 1: Write the failing test**

**File: `crates/bigjson-core/tests/vocabulary.rs`**

```rust
//! Spans, three-valued logic, kinds and the cancel signal.

use bigjson_core::cancel::Cancel;
use bigjson_core::kind::ValueKind;
use bigjson_core::span::Span;
use bigjson_core::truth::Truth::{self, False, True, Unknown};

#[test]
fn a_span_holds_its_start_but_not_its_end() {
    let span = Span::new(3, 5);
    assert_eq!(span.len(), 2);
    assert!(!span.contains(2));
    assert!(span.contains(3));
    assert!(span.contains(4));
    assert!(!span.contains(5));
}

#[test]
fn an_empty_span_holds_nothing() {
    let span = Span::new(3, 3);
    assert!(span.is_empty());
    assert_eq!(span.len(), 0);
    assert!(!span.contains(3));
}

#[test]
fn a_span_in_a_text_becomes_a_span_in_the_file() {
    let file = b"[10, 20]";
    let text = &file[4..];
    let span = Span::new(1, 3);
    assert_eq!(&text[span.range()], b"20");
    assert_eq!(span.moved(4), Span::new(5, 7));
    assert_eq!(&file[span.moved(4).range()], b"20");
}

#[test]
#[should_panic(expected = "a span cannot end before it starts: 5..3")]
fn a_span_that_ends_before_it_starts_is_refused() {
    let _ = Span::new(5, 3);
}

#[test]
fn logic_follows_the_tables_of_the_conditions_reference() {
    // Section 11: left, right, `and`, `or`.
    let table = [
        (True, True, True, True),
        (True, False, False, True),
        (True, Unknown, Unknown, True),
        (False, True, False, True),
        (False, False, False, False),
        (False, Unknown, False, Unknown),
        (Unknown, True, Unknown, True),
        (Unknown, False, False, Unknown),
        (Unknown, Unknown, Unknown, Unknown),
    ];
    for (left, right, both, either) in table {
        assert_eq!(left.and(right), both, "{left:?} and {right:?}");
        assert_eq!(left.or(right), either, "{left:?} or {right:?}");
    }
    assert_eq!(!True, False);
    assert_eq!(!False, True);
    assert_eq!(!Unknown, Unknown);
}

#[test]
fn a_record_matches_only_on_true() {
    assert!(Truth::from(true).is_true());
    assert!(!Truth::from(false).is_true());
    assert!(!Unknown.is_true());
}

#[test]
fn value_kinds_have_the_names_of_the_filter_language() {
    let kinds = [
        ValueKind::String,
        ValueKind::Number,
        ValueKind::Boolean,
        ValueKind::Null,
        ValueKind::Array,
        ValueKind::Object,
    ];
    assert_eq!(
        kinds.map(ValueKind::name),
        ["string", "number", "boolean", "null", "array", "object"]
    );
}

#[test]
fn a_clone_shares_the_cancel_signal_also_with_another_thread() {
    let signal = Cancel::new();
    let other = signal.clone();
    assert!(!signal.is_cancelled());
    std::thread::spawn(move || other.cancel())
        .join()
        .expect("the thread ends");
    assert!(signal.is_cancelled());
    assert!(!Cancel::new().is_cancelled());
}
```

- [ ] **Step 2: Run it and see it fail**

Run:

```bash
cargo test -p bigjson-core --test vocabulary
```

Expected:

```text
error[E0432]: unresolved import `bigjson_core::cancel`
error[E0432]: unresolved import `bigjson_core::kind`
error[E0432]: unresolved import `bigjson_core::span`
error[E0433]: cannot find `truth` in `bigjson_core`
```

- [ ] **Step 3: Write the four modules**

**File: `crates/bigjson-core/src/span.rs`**

```rust
//! A run of bytes.

use std::ops::Range;

/// A run of bytes: `start` is the first byte, `end` the one after the last.
///
/// Offsets count from the start of the file or from the start of a text. Each
/// function that returns a span says which. A text in memory is a part of a
/// file, so [`Span::moved`] turns the one into the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    /// Offset of the first byte.
    pub start: u64,
    /// Offset after the last byte. Never below `start`.
    pub end: u64,
}

impl Span {
    /// The bytes from `start` up to, but not including, `end`.
    ///
    /// # Panics
    ///
    /// When `end` is below `start`.
    #[must_use]
    pub fn new(start: u64, end: u64) -> Self {
        assert!(
            start <= end,
            "a span cannot end before it starts: {start}..{end}"
        );
        Self { start, end }
    }

    /// Number of bytes.
    #[must_use]
    pub fn len(self) -> u64 {
        self.end - self.start
    }

    /// Whether the span holds no byte.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// Whether the byte at `offset` is in the span. The byte at `end` is not.
    #[must_use]
    pub fn contains(self, offset: u64) -> bool {
        self.start <= offset && offset < self.end
    }

    /// The same bytes, counted from a place that lies `by` bytes earlier. A
    /// span in a text that starts at offset `by` of a file becomes a span in
    /// the file.
    #[must_use]
    pub fn moved(self, by: u64) -> Self {
        Self::new(self.start + by, self.end + by)
    }

    /// The span as an index into a slice: `&text[span.range()]`.
    ///
    /// # Panics
    ///
    /// When an end does not fit in `usize`, which cannot happen for a span in
    /// a text that is in memory.
    #[must_use]
    pub fn range(self) -> Range<usize> {
        let index = |offset: u64| usize::try_from(offset).expect("the text is in memory");
        index(self.start)..index(self.end)
    }
}
```

**File: `crates/bigjson-core/src/truth.rs`**

```rust
//! Three-valued logic for tests on records.

/// The result of a test on a record.
///
/// `Unknown` is the result of a test that cannot be answered: it reads a field
/// of a broken record, or the content of a record that is too large to test
/// (design spec, section 8; Conditions reference, section 11). A record
/// matches only on `True`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Truth {
    /// The test holds.
    True,
    /// The test does not hold.
    False,
    /// The test cannot be answered.
    Unknown,
}

impl Truth {
    /// Whether a record with this result matches: only `True` does.
    #[must_use]
    pub fn is_true(self) -> bool {
        self == Self::True
    }

    /// Both. `False` on one side decides, whatever the other side is.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::False, _) | (_, Self::False) => Self::False,
            (Self::True, Self::True) => Self::True,
            _ => Self::Unknown,
        }
    }

    /// Either. `True` on one side decides, whatever the other side is.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::True, _) | (_, Self::True) => Self::True,
            (Self::False, Self::False) => Self::False,
            _ => Self::Unknown,
        }
    }
}

/// `!truth`: `Unknown` stays `Unknown`.
impl std::ops::Not for Truth {
    type Output = Self;

    fn not(self) -> Self {
        match self {
            Self::True => Self::False,
            Self::False => Self::True,
            Self::Unknown => Self::Unknown,
        }
    }
}

impl From<bool> for Truth {
    fn from(value: bool) -> Self {
        if value { Self::True } else { Self::False }
    }
}
```

**File: `crates/bigjson-core/src/kind.rs`**

```rust
//! Kinds of files, containers and values.

/// How a file is read (design spec, section 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileKind {
    /// One record on each line.
    Jsonl,
    /// One JSON value: a single document.
    Json,
}

/// What a container holds (design spec, section 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContainerKind {
    /// The lines of a JSONL file, the items of an array, or the one value of a
    /// document whose root is neither an array nor an object.
    List,
    /// The members of an object. Its records have a key.
    Object,
}

/// The type of a JSON value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValueKind {
    /// Text.
    String,
    /// Any number, whole or not.
    Number,
    /// `true` or `false`.
    Boolean,
    /// `null`.
    Null,
    /// A list of values.
    Array,
    /// Members with names.
    Object,
}

impl ValueKind {
    /// The name that Conditions uses after `is` and as the result of `type()`:
    /// `string`, `number`, `boolean`, `null`, `array` or `object`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::Null => "null",
            Self::Array => "array",
            Self::Object => "object",
        }
    }
}
```

**File: `crates/bigjson-core/src/cancel.rs`**

```rust
//! Stopping a long operation from another thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A signal to stop. Clones share it: one thread keeps a clone and calls
/// [`Cancel::cancel`], the operation asks [`Cancel::is_cancelled`] at least
/// once for every [`CHUNK_BYTES`](crate::limits::CHUNK_BYTES) it reads.
///
/// A signal stays set. Every operation gets a new one.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    /// A signal that is not set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the signal, for all clones. Setting it again changes nothing.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Whether the signal is set.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}
```

**File: `crates/bigjson-core/src/lib.rs`**

```rust
//! Everything bigjson knows about files and records. No network, no async.
//!
//! Every function here blocks. The program calls them on threads of its own,
//! and stops a long one with a [`cancel::Cancel`]. Progress is asked for, never
//! reported.
//!
//! | Module | Does |
//! |---|---|
//! | [`limits`] | Holds every number of the design spec |
//! | [`span`], [`truth`], [`kind`], [`cancel`] | The words that the other modules share |

#![warn(missing_docs)]

pub mod cancel;
pub mod kind;
pub mod limits;
pub mod span;
pub mod truth;
```

- [ ] **Step 4: Run the test and see it pass**

Run:

```bash
cargo test -p bigjson-core --test vocabulary
```

Expected:

```text
test result: ok. 8 passed; 0 failed
```

- [ ] **Step 5: Run all checks**

Run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The counts are the sums over all test programs. Expected:

```text
cargo fmt: no output
cargo clippy: Finished, no warning
cargo test: 21 passed, 0 ignored, 0 failed
```

- [ ] **Step 6: Commit**

```bash
git add crates/bigjson-core/src/span.rs crates/bigjson-core/src/truth.rs crates/bigjson-core/src/kind.rs crates/bigjson-core/src/cancel.rs crates/bigjson-core/src/lib.rs crates/bigjson-core/tests/vocabulary.rs
git commit -m "feat: add spans, three-valued logic, kinds and cancelling"
```

### Task 4: Record ids, record numbers and paths

**Files:**
- Create: `crates/bigjson-core/src/record.rs`
- Create: `crates/bigjson-core/src/path.rs`
- Modify: `crates/bigjson-core/src/lib.rs` (the whole file is replaced)
- Test: `crates/bigjson-core/tests/ids.rs`

**Interfaces:**
- Consumes: two constants of `limits`, in a doc comment.
- Produces: 

  ```rust
  // bigjson_core::record
  pub enum RecordId {
      File(u64),
      Inserted {
          after: Option<u64>,
          sequence: u64,
      },
  }
  impl RecordId {
      pub fn file_offset(self) -> Option<u64>;
  }
  impl fmt::Display for RecordId {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result;
  }
  pub struct NotARecordId(pub String);
  impl FromStr for RecordId {
      type Err = NotARecordId;
      fn from_str(text: &str) -> Result<Self, Self::Err>;
  }
  pub enum RecordNumber {
      Exact(u64),
      Estimate(u64),
      Unknown,
  }
  impl RecordNumber {
      pub fn exact(self) -> Option<u64>;
  }
  ```
  ```rust
  // bigjson_core::path
  pub enum PathStep {
      Key(String),
      Position(u64),
  }
  pub enum ContainerPath {
      File,
      Inside {
          record: u64,
          steps: Vec<PathStep>,
      },
  }
  impl ContainerPath {
      pub fn inside(record: RecordId, steps: Vec<PathStep>) -> Option<Self>;
  }
  pub enum FieldStep {
      Key(String),
      Position(i64),
      Each,
  }
  pub struct FieldPath(pub Vec<FieldStep>);
  impl fmt::Display for FieldPath {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result;
  }
  ```

- [ ] **Step 1: Write the failing test**

**File: `crates/bigjson-core/tests/ids.rs`**

```rust
//! Record ids and numbers, container paths and field paths.

use bigjson_core::path::FieldStep::{Each, Key, Position};
use bigjson_core::path::{ContainerPath, FieldPath, FieldStep, PathStep};
use bigjson_core::record::{NotARecordId, RecordId, RecordNumber};
use proptest::prelude::*;

#[test]
fn ids_travel_as_text() {
    let cases = [
        (RecordId::File(0), "0"),
        (RecordId::File(8_421_376), "8421376"),
        (
            RecordId::Inserted {
                after: Some(8_421_376),
                sequence: 3,
            },
            "8421376+3",
        ),
        (
            RecordId::Inserted {
                after: None,
                sequence: 12,
            },
            "start+12",
        ),
        (RecordId::File(u64::MAX), "18446744073709551615"),
    ];
    for (id, text) in cases {
        assert_eq!(id.to_string(), text);
        assert_eq!(text.parse(), Ok(id));
    }
}

#[test]
fn any_other_text_is_not_an_id() {
    let texts = [
        "",
        " 1",
        "1 ",
        "-1",
        "+1",
        "1+",
        "01",
        "1+02",
        "1+2+3",
        "start",
        "start+",
        "Start+1",
        "1.0",
        "1e3",
        "٣",
        "18446744073709551616",
    ];
    for text in texts {
        assert_eq!(
            text.parse::<RecordId>(),
            Err(NotARecordId(text.to_owned())),
            "{text:?}"
        );
    }
    assert_eq!(
        NotARecordId("x".to_owned()).to_string(),
        "`x` is not a record id"
    );
}

#[test]
fn only_a_record_of_the_file_has_an_offset() {
    assert_eq!(RecordId::File(7).file_offset(), Some(7));
    assert_eq!(
        RecordId::Inserted {
            after: Some(7),
            sequence: 1
        }
        .file_offset(),
        None
    );
}

#[test]
fn only_an_exact_number_is_given_as_exact() {
    assert_eq!(RecordNumber::Exact(7).exact(), Some(7));
    assert_eq!(RecordNumber::Estimate(7).exact(), None);
    assert_eq!(RecordNumber::Unknown.exact(), None);
}

#[test]
fn a_container_path_starts_at_a_record_of_the_file() {
    let steps = vec![PathStep::Key("items".to_owned()), PathStep::Position(3)];
    assert_eq!(
        ContainerPath::inside(RecordId::File(8_421_376), steps.clone()),
        Some(ContainerPath::Inside {
            record: 8_421_376,
            steps: steps.clone()
        })
    );
    let inserted = RecordId::Inserted {
        after: None,
        sequence: 1,
    };
    assert_eq!(ContainerPath::inside(inserted, steps), None);
    assert_eq!(ContainerPath::default(), ContainerPath::File);
}

fn key(name: &str) -> FieldStep {
    Key(name.to_owned())
}

#[test]
fn field_paths_are_written_as_in_a_filter() {
    let cases = [
        (vec![], "."),
        (vec![key("level")], "level"),
        (vec![key("user"), key("email")], "user.email"),
        (vec![key("items"), Each, key("price")], "items[].price"),
        (vec![key("items"), Position(0)], "items[0]"),
        (vec![key("items"), Position(-1), key("id")], "items[-1].id"),
        (vec![key("user-agent")], ".\"user-agent\""),
        (
            vec![key("headers"), key("user-agent")],
            "headers.\"user-agent\"",
        ),
        (vec![key("2fa")], ".\"2fa\""),
        (vec![key("")], ".\"\""),
        (vec![key("and")], ".and"),
        (vec![key("Null")], ".Null"),
        (vec![key("a"), key("and")], "a.and"),
        (vec![key("größe")], "größe"),
        (vec![key("a\"b\\c\n\u{1}")], ".\"a\\\"b\\\\c\\n\\u0001\""),
    ];
    for (steps, text) in cases {
        assert_eq!(FieldPath(steps).to_string(), text);
    }
}

proptest! {
    #[test]
    fn every_id_survives_its_text_form(after in any::<Option<u64>>(), sequence: u64, inserted: bool) {
        let id = match after {
            Some(offset) if !inserted => RecordId::File(offset),
            after => RecordId::Inserted { after, sequence },
        };
        prop_assert_eq!(id.to_string().parse(), Ok(id));
    }

    #[test]
    fn a_text_that_is_accepted_is_the_text_that_is_written(text in "(start|[0-9]{0,3})[+]?[0-9]{0,3}") {
        if let Ok(id) = text.parse::<RecordId>() {
            prop_assert_eq!(id.to_string(), text);
        }
    }
}
```

- [ ] **Step 2: Run it and see it fail**

Run:

```bash
cargo test -p bigjson-core --test ids
```

Expected:

```text
error[E0432]: unresolved import `bigjson_core::path`
error[E0432]: unresolved import `bigjson_core::record`
```

- [ ] **Step 3: Write the two modules**

**File: `crates/bigjson-core/src/record.rs`**

```rust
//! Ids and numbers of records.

use std::fmt;
use std::str::FromStr;

/// The id of a record (design spec, section 5).
///
/// It travels as text: `8421376` for a record of the file, `8421376+3` for a
/// record inserted after that one, `start+3` for a record inserted at the
/// start. `Display` writes this form and `FromStr` reads it.
///
/// Ids have no order in Rust on purpose. The order of inserted records is kept
/// by the overlay, so comparing two ids says nothing about their places.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RecordId {
    /// A record of the file as it was opened: the offset of its first byte in
    /// the file. For a line that is the first byte of the line, for an array
    /// item the first byte of the value, for an object member the opening quote
    /// of its key.
    File(u64),
    /// A record that is not in the file yet.
    Inserted {
        /// The offset of the record of the file that it follows, or `None` at
        /// the start. Never another inserted record.
        after: Option<u64>,
        /// Its number in the sequence of inserted records of this file.
        sequence: u64,
    },
}

impl RecordId {
    /// The offset of a record of the file, or `None` for an inserted record.
    #[must_use]
    pub fn file_offset(self) -> Option<u64> {
        match self {
            Self::File(offset) => Some(offset),
            Self::Inserted { .. } => None,
        }
    }
}

impl fmt::Display for RecordId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(offset) => write!(f, "{offset}"),
            Self::Inserted {
                after: Some(offset),
                sequence,
            } => write!(f, "{offset}+{sequence}"),
            Self::Inserted {
                after: None,
                sequence,
            } => write!(f, "start+{sequence}"),
        }
    }
}

/// The text is not the text form of a record id.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a record id")]
pub struct NotARecordId(pub String);

impl FromStr for RecordId {
    type Err = NotARecordId;

    /// Reads the text form. Only the form that `Display` writes is accepted:
    /// no sign, no white space, no leading zero, nothing above `u64::MAX`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let id = match text.split_once('+') {
            None => decimal(text).map(Self::File),
            Some(("start", sequence)) => decimal(sequence).map(|sequence| Self::Inserted {
                after: None,
                sequence,
            }),
            Some((after, sequence)) => {
                decimal(after)
                    .zip(decimal(sequence))
                    .map(|(after, sequence)| Self::Inserted {
                        after: Some(after),
                        sequence,
                    })
            }
        };
        id.ok_or_else(|| NotARecordId(text.to_owned()))
    }
}

/// A number in its only written form: two texts never mean the same id.
fn decimal(text: &str) -> Option<u64> {
    let only_digits = text.bytes().all(|byte| byte.is_ascii_digit());
    let leading_zero = text.len() > 1 && text.starts_with('0');
    if only_digits && !leading_zero {
        text.parse().ok()
    } else {
        None
    }
}

/// The number of a record in its container, counted from 1 (design spec,
/// section 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RecordNumber {
    /// The index has reached the record.
    Exact(u64),
    /// The index has not reached the record. The number is its distance from
    /// the start in bytes, divided by the average record size so far, plus 1.
    Estimate(u64),
    /// There is no number: nothing is indexed yet, or the record is an inserted
    /// one.
    Unknown,
}

impl RecordNumber {
    /// The number, only when it is exact.
    #[must_use]
    pub fn exact(self) -> Option<u64> {
        match self {
            Self::Exact(number) => Some(number),
            Self::Estimate(_) | Self::Unknown => None,
        }
    }
}
```

**File: `crates/bigjson-core/src/path.rs`**

```rust
//! Paths: to a value, to a container, and to a field in many records.

use std::fmt;
use std::sync::LazyLock;

use regex::Regex;

use crate::record::RecordId;

/// One step from a value to a value inside it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PathStep {
    /// To the member with this name, after decoding escapes.
    ///
    /// When the name occurs twice in the object, the step leads to the last
    /// member with it. There is one exception: in an object whose text is larger
    /// than [`NESTED_INDEX_ABOVE_BYTES`](crate::limits::NESTED_INDEX_ABOVE_BYTES)
    /// it leads to the first one. The text of an object is everything from `{`
    /// to `}`, both included. So the rule depends only on the bytes of the file,
    /// never on how far an index is, and a path always means the same value.
    ///
    /// To find the member, read the object from its start. If it ends within the
    /// limit, the last member with the name counts. If it does not, the first
    /// one counts, and reading goes on past the limit only while no member with
    /// the name was seen.
    ///
    /// A path and a filter, which always takes the last member, never disagree
    /// about a record that both can read: a record above
    /// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES) is
    /// not tested, and that limit is not above the other one.
    Key(String),
    /// To the item of an array at this position, from 0.
    Position(u64),
}

/// The way from a file down to a container (design spec, section 5, "Container
/// path"). Keys are the names in the opened file, before pending changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum ContainerPath {
    /// The file itself: `[]`.
    #[default]
    File,
    /// A container in a record of the file: `["8421376", "items", 3]`.
    Inside {
        /// The offset of that record. It is always a record of the file,
        /// because a record that exists only in memory cannot be zoomed into.
        record: u64,
        /// The steps from the value of the record to the container. Empty when
        /// that value is the container.
        steps: Vec<PathStep>,
    },
}

impl ContainerPath {
    /// The path to the value of a record, or to a value inside it. `None` for
    /// an inserted record: it cannot be zoomed into before Save.
    #[must_use]
    pub fn inside(record: RecordId, steps: Vec<PathStep>) -> Option<Self> {
        record
            .file_offset()
            .map(|record| Self::Inside { record, steps })
    }
}

/// One step of a [`FieldPath`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FieldStep {
    /// The member with this name.
    Key(String),
    /// The item at this position. A negative one counts from the end: -1 is the
    /// last item.
    Position(i64),
    /// Every item: `[*]` or `[]`.
    Each,
}

/// A path as the filter language writes it. It names a field in every record,
/// while [`PathStep`]s lead to one value of one record. Without steps it is the
/// record itself.
///
/// `Display` writes the canonical text: `user.email`, `items[].price`,
/// `items[0]`, `."user-agent"`, `.` for the record itself. A name that is not a
/// word is quoted. A keyword at the start gets a dot: `.and`. The profile, the
/// completions and the messages all use this one form.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FieldPath(pub Vec<FieldStep>);

/// Words that are not field names at the start of a path (Conditions reference,
/// section 2.1).
const RESERVED: [&str; 13] = [
    "and",
    "or",
    "not",
    "in",
    "is",
    "contains",
    "icontains",
    "startswith",
    "endswith",
    "matches",
    "true",
    "false",
    "null",
];

/// A word of the filter language (Conditions reference, section 2.1).
static WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\p{L}_][\p{L}\p{N}_]*$").expect("the expression is valid"));

impl fmt::Display for FieldPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str(".");
        }
        for (at, step) in self.0.iter().enumerate() {
            match step {
                FieldStep::Each => f.write_str("[]")?,
                FieldStep::Position(position) => write!(f, "[{position}]")?,
                FieldStep::Key(name) if !WORD.is_match(name) => write_quoted(f, name)?,
                FieldStep::Key(name) if at > 0 || is_reserved(name) => write!(f, ".{name}")?,
                FieldStep::Key(name) => f.write_str(name)?,
            }
        }
        Ok(())
    }
}

fn is_reserved(name: &str) -> bool {
    RESERVED.iter().any(|word| word.eq_ignore_ascii_case(name))
}

/// Writes `."name"` with the escapes of JSON.
fn write_quoted(f: &mut fmt::Formatter<'_>, name: &str) -> fmt::Result {
    f.write_str(".\"")?;
    for character in name.chars() {
        match character {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\n' => f.write_str("\\n")?,
            '\r' => f.write_str("\\r")?,
            '\t' => f.write_str("\\t")?,
            control if control < ' ' => write!(f, "\\u{:04x}", u32::from(control))?,
            other => write!(f, "{other}")?,
        }
    }
    f.write_str("\"")
}
```

**File: `crates/bigjson-core/src/lib.rs`**

```rust
//! Everything bigjson knows about files and records. No network, no async.
//!
//! Every function here blocks. The program calls them on threads of its own,
//! and stops a long one with a [`cancel::Cancel`]. Progress is asked for, never
//! reported.
//!
//! | Module | Does |
//! |---|---|
//! | [`limits`] | Holds every number of the design spec |
//! | [`span`], [`truth`], [`kind`], [`cancel`], [`record`], [`path`] | The words that the other modules share |

#![warn(missing_docs)]

pub mod cancel;
pub mod kind;
pub mod limits;
pub mod path;
pub mod record;
pub mod span;
pub mod truth;
```

- [ ] **Step 4: Run the test and see it pass**

Run:

```bash
cargo test -p bigjson-core --test ids
```

Expected:

```text
test result: ok. 8 passed; 0 failed
```

- [ ] **Step 5: Run all checks**

Run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The counts are the sums over all test programs. Expected:

```text
cargo fmt: no output
cargo clippy: Finished, no warning
cargo test: 29 passed, 0 ignored, 0 failed
```

- [ ] **Step 6: Commit**

```bash
git add crates/bigjson-core/src/record.rs crates/bigjson-core/src/path.rs crates/bigjson-core/src/lib.rs crates/bigjson-core/tests/ids.rs
git commit -m "feat: add record ids, record numbers and paths"
```

### Task 5: Errors and their codes

**Files:**
- Create: `crates/bigjson-core/src/error.rs`
- Modify: `crates/bigjson-core/src/lib.rs` (the whole file is replaced)
- Test: `crates/bigjson-core/tests/errors.rs`

**Interfaces:**
- Consumes: nothing from earlier tasks.
- Produces: 

  ```rust
  // bigjson_core::error
  pub enum ErrorCode {
      NotFound,
      NoPermission,
      IsFolder,
      Encoding,
      BadId,
      ContainerGone,
      Filter,
      Regex,
      TooLarge,
      Changed,
      Cancelled,
      ReadFailed,
      Internal,
  }
  impl ErrorCode {
      pub const ALL: [Self; 13] = [
          Self::NotFound,
          Self::NoPermission,
          Self::IsFolder,
          Self::Encoding,
          Self::BadId,
          Self::ContainerGone,
          Self::Filter,
          Self::Regex,
          Self::TooLarge,
          Self::Changed,
          Self::Cancelled,
          Self::ReadFailed,
          Self::Internal,
      ];
      pub fn as_str(self) -> &'static str;
  }
  pub enum Error {
      NotFound {
          path: PathBuf,
      },
      NoPermission {
          path: PathBuf,
      },
      IsFolder {
          path: PathBuf,
      },
      Encoding {
          found: &'static str,
      },
      BadId {
          place: String,
      },
      ContainerGone,
      TooLarge {
          bytes: u64,
          limit: u64,
      },
      Changed,
      Cancelled,
      Read(io::Error),
  }
  impl Error {
      pub fn code(&self) -> ErrorCode;
  }
  ```

- [ ] **Step 1: Write the failing test**

**File: `crates/bigjson-core/tests/errors.rs`**

```rust
//! The codes and the texts of errors.

use std::collections::HashSet;
use std::io;
use std::path::PathBuf;

use bigjson_core::error::{Error, ErrorCode};

#[test]
fn every_error_has_its_code_and_its_sentence() {
    let path = || PathBuf::from("data/big.jsonl");
    let cases = [
        (
            Error::NotFound { path: path() },
            "not_found",
            "No file at data/big.jsonl",
        ),
        (
            Error::NoPermission { path: path() },
            "no_permission",
            "You may not read data/big.jsonl",
        ),
        (
            Error::IsFolder { path: path() },
            "is_folder",
            "data/big.jsonl is a folder",
        ),
        (
            Error::Encoding { found: "UTF-16" },
            "encoding",
            "This file is UTF-16. bigjson reads UTF-8 only.",
        ),
        (
            Error::BadId {
                place: "8421376".to_owned(),
            },
            "bad_id",
            "There is no record or value at 8421376",
        ),
        (
            Error::ContainerGone,
            "container_gone",
            "This list is no longer there",
        ),
        (
            Error::TooLarge {
                bytes: 20,
                limit: 16,
            },
            "too_large",
            "This has 20 bytes. The limit is 16 bytes.",
        ),
        (
            Error::Changed,
            "changed",
            "The file changed since it was opened",
        ),
        (Error::Cancelled, "cancelled", "This was cancelled"),
        (
            Error::from(io::Error::other("the disk is gone")),
            "read_failed",
            "The file cannot be read: the disk is gone",
        ),
    ];
    for (error, code, sentence) in cases {
        assert_eq!(error.code().as_str(), code);
        assert_eq!(error.to_string(), sentence);
    }
}

#[test]
fn the_codes_of_a_condition_are_spelled_as_in_the_spec() {
    assert_eq!(ErrorCode::Filter.as_str(), "filter");
    assert_eq!(ErrorCode::Regex.as_str(), "regex");
}

#[test]
fn all_codes_are_listed_in_order_and_spelled_differently() {
    for (at, code) in ErrorCode::ALL.into_iter().enumerate() {
        assert_eq!(code as usize, at, "{code:?}");
    }
    assert_eq!(ErrorCode::ALL.last(), Some(&ErrorCode::Internal));
    let spellings: HashSet<_> = ErrorCode::ALL.map(ErrorCode::as_str).into_iter().collect();
    assert_eq!(spellings.len(), ErrorCode::ALL.len());
}

#[test]
fn errors_can_be_sent_to_another_thread() {
    fn sendable<T: Send + Sync + 'static>() {}
    sendable::<Error>();
}
```

- [ ] **Step 2: Run it and see it fail**

Run:

```bash
cargo test -p bigjson-core --test errors
```

Expected:

```text
error[E0432]: unresolved import `bigjson_core::error`
```

- [ ] **Step 3: Write the module**

**File: `crates/bigjson-core/src/error.rs`**

```rust
//! What can go wrong, and the codes that the user interface knows.

use std::io;
use std::path::PathBuf;

/// The code of an error in the protocol (design spec, sections 12 and 17).
///
/// These are the codes that the core gives. The program has more, for example
/// for paths outside `--root`. Later phases add codes together with the modules
/// that give them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    /// `not_found`: there is no file at the path.
    NotFound,
    /// `no_permission`: the user may not read the file.
    NoPermission,
    /// `is_folder`: the path leads to a folder.
    IsFolder,
    /// `encoding`: the file is not UTF-8.
    Encoding,
    /// `bad_id`: the record or value is not there.
    BadId,
    /// `container_gone`: the container is not there.
    ContainerGone,
    /// `filter`: the condition does not parse.
    Filter,
    /// `regex`: the condition has a regular expression that is not supported.
    Regex,
    /// `too_large`: the record or value is too large for what was asked.
    TooLarge,
    /// `changed`: the file changed on disk.
    Changed,
    /// `cancelled`: the operation was stopped on request.
    Cancelled,
    /// `read_failed`: the system reports an error while reading, for example
    /// because the disk was unplugged.
    ReadFailed,
    /// `internal`: a fault in the program. It stays the last code: the test of
    /// [`ErrorCode::ALL`] then notices a new code that is missing there.
    Internal,
}

impl ErrorCode {
    /// All codes, in the order of the enum.
    pub const ALL: [Self; 13] = [
        Self::NotFound,
        Self::NoPermission,
        Self::IsFolder,
        Self::Encoding,
        Self::BadId,
        Self::ContainerGone,
        Self::Filter,
        Self::Regex,
        Self::TooLarge,
        Self::Changed,
        Self::Cancelled,
        Self::ReadFailed,
        Self::Internal,
    ];

    /// The code as it is spelled in the protocol.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::NoPermission => "no_permission",
            Self::IsFolder => "is_folder",
            Self::Encoding => "encoding",
            Self::BadId => "bad_id",
            Self::ContainerGone => "container_gone",
            Self::Filter => "filter",
            Self::Regex => "regex",
            Self::TooLarge => "too_large",
            Self::Changed => "changed",
            Self::Cancelled => "cancelled",
            Self::ReadFailed => "read_failed",
            Self::Internal => "internal",
        }
    }
}

/// An error while opening or reading a file. Its text is a full sentence for
/// the user. The errors of a condition are in `cond`, because they carry a
/// place in the text.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// There is no file at the path.
    #[error("No file at {path}")]
    NotFound {
        /// The path as it was given.
        path: PathBuf,
    },
    /// The system refuses to open the file.
    #[error("You may not read {path}")]
    NoPermission {
        /// The path as it was given.
        path: PathBuf,
    },
    /// The path leads to a folder.
    #[error("{path} is a folder")]
    IsFolder {
        /// The path as it was given.
        path: PathBuf,
    },
    /// The first bytes show that the file is not UTF-8.
    #[error("This file is {found}. bigjson reads UTF-8 only.")]
    Encoding {
        /// `UTF-16`, `UTF-32` or `not text`.
        found: &'static str,
    },
    /// No record, or no value inside the record, is at the place that was
    /// named.
    #[error("There is no record or value at {place}")]
    BadId {
        /// The record id, or the id and the steps inside the record.
        place: String,
    },
    /// The steps of a container path lead to nothing, or to a value that is
    /// neither an array nor an object.
    #[error("This list is no longer there")]
    ContainerGone,
    /// The record or value is larger than what was asked allows.
    #[error("This has {bytes} bytes. The limit is {limit} bytes.")]
    TooLarge {
        /// Its size.
        bytes: u64,
        /// The limit, from [`limits`](crate::limits).
        limit: u64,
    },
    /// The file is shorter than it was when it was opened.
    #[error("The file changed since it was opened")]
    Changed,
    /// The cancel signal was set.
    #[error("This was cancelled")]
    Cancelled,
    /// The system reports an error while reading.
    #[error("The file cannot be read: {0}")]
    Read(#[from] io::Error),
}

impl Error {
    /// The code for the protocol.
    #[must_use]
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::NotFound { .. } => ErrorCode::NotFound,
            Self::NoPermission { .. } => ErrorCode::NoPermission,
            Self::IsFolder { .. } => ErrorCode::IsFolder,
            Self::Encoding { .. } => ErrorCode::Encoding,
            Self::BadId { .. } => ErrorCode::BadId,
            Self::ContainerGone => ErrorCode::ContainerGone,
            Self::TooLarge { .. } => ErrorCode::TooLarge,
            Self::Changed => ErrorCode::Changed,
            Self::Cancelled => ErrorCode::Cancelled,
            Self::Read(_) => ErrorCode::ReadFailed,
        }
    }
}
```

**File: `crates/bigjson-core/src/lib.rs`**

```rust
//! Everything bigjson knows about files and records. No network, no async.
//!
//! Every function here blocks. The program calls them on threads of its own,
//! and stops a long one with a [`cancel::Cancel`]. Progress is asked for, never
//! reported.
//!
//! | Module | Does |
//! |---|---|
//! | [`limits`] | Holds every number of the design spec |
//! | [`span`], [`truth`], [`kind`], [`cancel`], [`record`], [`path`], [`error`] | The words that the other modules share |

#![warn(missing_docs)]

pub mod cancel;
pub mod error;
pub mod kind;
pub mod limits;
pub mod path;
pub mod record;
pub mod span;
pub mod truth;
```

- [ ] **Step 4: Run the test and see it pass**

Run:

```bash
cargo test -p bigjson-core --test errors
```

Expected:

```text
test result: ok. 4 passed; 0 failed
```

- [ ] **Step 5: Run all checks**

Run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The counts are the sums over all test programs. Expected:

```text
cargo fmt: no output
cargo clippy: Finished, no warning
cargo test: 33 passed, 0 ignored, 0 failed
```

- [ ] **Step 6: Commit**

```bash
git add crates/bigjson-core/src/error.rs crates/bigjson-core/src/lib.rs crates/bigjson-core/tests/errors.rs
git commit -m "feat: add the errors and their codes"
```

### Task 6: Interface of `source`

**Files:**
- Create: `crates/bigjson-core/src/source.rs`
- Modify: `crates/bigjson-core/src/lib.rs` (the whole file is replaced)
- Test: `crates/bigjson-core/tests/source.rs`
- Test: `crates/bigjson-core/tests/usage_source.rs`

**Interfaces:**
- Consumes: `error::Error`, `kind::FileKind`, `span::Span`.
- Produces: 

  ```rust
  // bigjson_core::source
  pub trait ReadAt: Send + Sync {
      fn size(&self) -> u64;
      fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error>;
      fn read_span(&self, span: Span) -> Result<Vec<u8>, Error>;
  }
  impl ReadAt for Vec<u8> {
      fn size(&self) -> u64;
      fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error>;
  }
  pub struct Identity {
      pub size: u64,
      pub modified: SystemTime,
      pub head: [u8; 32],
      pub tail: [u8; 32],
  }
  pub struct SourceFile { /* private */ }
  impl SourceFile {
      pub fn open(path: &Path) -> Result<Self, Error>;
      pub fn identity(&self) -> &Identity;
      pub fn is_intact(&self) -> Result<bool, Error>;
  }
  impl ReadAt for SourceFile {
      fn size(&self) -> u64;
      fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error>;
  }
  pub enum DiskState {
      Same,
      Grown(SourceFile),
      Changed,
      Gone,
  }
  pub fn compare(path: &Path, known: &Identity, kind: FileKind) -> Result<DiskState, Error>;
  pub fn first_record_offset(bytes: &dyn ReadAt) -> Result<u64, Error>;
  ```

- [ ] **Step 1: Write the failing test for bytes in memory**

`Vec<u8>` as a source is finished here, because every later test reads through it.

**File: `crates/bigjson-core/tests/source.rs`**

```rust
//! Reading bytes in memory. The file on disk is tested in `usage_source.rs`.

use bigjson_core::error::Error;
use bigjson_core::source::ReadAt;
use bigjson_core::span::Span;

#[test]
fn bytes_in_memory_are_read_at_an_offset() {
    let bytes = b"0123456789".to_vec();
    assert_eq!(bytes.size(), 10);
    let mut buffer = [0; 4];
    assert_eq!(bytes.read_at(3, &mut buffer).expect("it reads"), 4);
    assert_eq!(&buffer, b"3456");
}

#[test]
fn a_read_at_the_end_is_short() {
    let bytes = b"0123456789".to_vec();
    let mut buffer = [b'x'; 4];
    assert_eq!(bytes.read_at(8, &mut buffer).expect("it reads"), 2);
    assert_eq!(&buffer, b"89xx");
    assert_eq!(bytes.read_at(10, &mut buffer).expect("it reads"), 0);
    assert_eq!(bytes.read_at(u64::MAX, &mut buffer).expect("it reads"), 0);
}

#[test]
fn a_span_is_read_whole_or_not_at_all() {
    let bytes = b"0123456789".to_vec();
    assert_eq!(bytes.read_span(Span::new(7, 10)).expect("it reads"), b"789");
    assert_eq!(bytes.read_span(Span::new(10, 10)).expect("it reads"), b"");
    assert!(matches!(
        bytes.read_span(Span::new(7, 11)),
        Err(Error::Changed)
    ));
}

#[test]
fn a_source_can_be_shared_by_threads() {
    let bytes: std::sync::Arc<dyn ReadAt> = std::sync::Arc::new(b"0123456789".to_vec());
    let other = std::sync::Arc::clone(&bytes);
    let size = std::thread::spawn(move || other.size())
        .join()
        .expect("the thread ends");
    assert_eq!(size, bytes.size());
}
```

- [ ] **Step 2: Run it and see it fail**

Run:

```bash
cargo test -p bigjson-core --test source
```

Expected:

```text
error[E0432]: unresolved import `bigjson_core::source`
```

- [ ] **Step 3: Write the module**

The bodies that touch a file on disk are left to package 1a.

**File: `crates/bigjson-core/src/source.rs`**

```rust
//! Reads bytes at an offset, and takes and compares the identity of a file
//! (design spec, section 6).
//!
//! Everything in this crate reads through [`ReadAt`]. A file on disk is a
//! [`SourceFile`]; a `Vec<u8>` works in the same way, so tests need no file.

use std::path::Path;
use std::time::SystemTime;

use crate::error::Error;
use crate::kind::FileKind;
use crate::span::Span;

/// Bytes that can be read at any offset, from several threads at once.
///
/// The size never changes. When a file on disk grows, [`compare`] opens it
/// again and gives a new source, and the old one still ends where it ended.
pub trait ReadAt: Send + Sync {
    /// Number of bytes, as it was when the source was opened.
    fn size(&self) -> u64;

    /// Fills `buffer` with the bytes from `offset` on and returns how many it
    /// read. That is less than the length of `buffer` only when the source ends
    /// before, and 0 when `offset` is at or past the end.
    ///
    /// # Errors
    ///
    /// [`Error::Changed`] when bytes below [`size`](Self::size) are no longer
    /// there, [`Error::Read`] when the system reports an error.
    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error>;

    /// All bytes of `span`. The caller keeps the span small enough for memory.
    ///
    /// # Errors
    ///
    /// Those of [`read_at`](Self::read_at), and [`Error::Changed`] when the
    /// span reaches past the end.
    fn read_span(&self, span: Span) -> Result<Vec<u8>, Error> {
        if span.end > self.size() {
            return Err(Error::Changed);
        }
        let mut bytes = vec![0; span.range().len()];
        let read = self.read_at(span.start, &mut bytes)?;
        if read == bytes.len() {
            Ok(bytes)
        } else {
            Err(Error::Changed)
        }
    }
}

/// Bytes in memory.
impl ReadAt for Vec<u8> {
    fn size(&self) -> u64 {
        self.len() as u64
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let start = usize::try_from(offset).map_or(self.len(), |offset| offset.min(self.len()));
        let count = buffer.len().min(self.len() - start);
        buffer[..count].copy_from_slice(&self[start..start + count]);
        Ok(count)
    }
}

/// What tells one state of a file from another (design spec, section 6, "Bytes
/// and identity"). Two equal identities mean the same content.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Identity {
    /// Size in bytes.
    pub size: u64,
    /// Modification time, as exact as the system gives it.
    pub modified: SystemTime,
    /// SHA-256 of the first
    /// [`IDENTITY_PART_BYTES`](crate::limits::IDENTITY_PART_BYTES), or of the
    /// whole file when it is shorter.
    pub head: [u8; 32],
    /// SHA-256 of the last
    /// [`IDENTITY_PART_BYTES`](crate::limits::IDENTITY_PART_BYTES), or of the
    /// whole file when it is shorter.
    pub tail: [u8; 32],
}

/// A file on disk, open for reading. Dropping it closes the file.
///
/// On Windows the handle is shared for reading, writing and deleting, so other
/// programs can still change, replace or delete the file.
pub struct SourceFile {
    _private: (),
}

impl SourceFile {
    /// Opens a file and takes its identity. A symbolic link is followed.
    ///
    /// The encoding is not looked at: see [`first_record_offset`].
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`], [`Error::NoPermission`], [`Error::IsFolder`] (on
    /// every system, also where opening a folder works), or [`Error::Read`] for
    /// anything else that the system reports.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let _ = path;
        todo!("package 1a")
    }

    /// The identity taken by [`open`](Self::open). It is not read again.
    #[must_use]
    pub fn identity(&self) -> &Identity {
        todo!("package 1a")
    }

    /// Whether this handle still reads the bytes that it read when it was
    /// opened: its identity, taken again through the open handle and not
    /// through the path, is the same. True after the file was deleted or
    /// replaced by another file, false after it was changed in place. This
    /// decides whether Save as is offered (design spec, section 11).
    ///
    /// # Errors
    ///
    /// [`Error::Read`]. A file that became shorter gives `false`, not an error.
    pub fn is_intact(&self) -> Result<bool, Error> {
        todo!("package 1a")
    }
}

impl ReadAt for SourceFile {
    fn size(&self) -> u64 {
        todo!("package 1a")
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let _ = (offset, buffer);
        todo!("package 1a")
    }
}

/// What happened to a file on disk since its identity was taken.
pub enum DiskState {
    /// Nothing: the identity is the same.
    Same,
    /// Bytes were appended to a JSONL file. This is the file opened again, with
    /// its new size and identity. Hand it to
    /// [`Lines::grow`](crate::jsonl::Lines::grow).
    Grown(SourceFile),
    /// The content is different, or only the modification time is.
    Changed,
    /// There is no file at the path.
    Gone,
}

/// Compares the file at `path` with an identity that was taken before (design
/// spec, section 6, "Changes on disk").
///
/// With `S` for the size in `known` and `P` for
/// [`IDENTITY_PART_BYTES`](crate::limits::IDENTITY_PART_BYTES) or `S`,
/// whichever is smaller, the first rule that fits decides:
///
/// 1. No file at the path: `Gone`. A folder there: `Changed`.
/// 2. The identity is equal: `Same`.
/// 3. `kind` is JSONL, the file is larger than `S`, the SHA-256 of its first
///    `P` bytes is `known.head`, and the SHA-256 of the `P` bytes that end at
///    `S` is `known.tail`: `Grown`. A file that was empty has grown, whatever
///    was written to it.
/// 4. Anything else: `Changed`. So a document that grew has changed, and so has
///    a file of which only the modification time differs.
///
/// One exception to rule 3: when [`first_record_offset`] of the larger file
/// fails, or differs from that of its first `S` bytes, the file has changed.
/// This can only happen when `S` is below
/// [`ENCODING_PROBE_BYTES`](crate::limits::ENCODING_PROBE_BYTES).
///
/// Whether pending changes on the last record turn `Grown` into a change is the
/// caller's question.
///
/// # Errors
///
/// [`Error::NoPermission`] and [`Error::Read`].
pub fn compare(path: &Path, known: &Identity, kind: FileKind) -> Result<DiskState, Error> {
    let _ = (path, known, kind);
    todo!("package 1a")
}

/// Refuses a file that is not UTF-8, and finds where its first record may start
/// (design spec, section 6, "Encoding and kind", steps 1 and 2).
///
/// Returns 3 when the file starts with the UTF-8 byte-order mark `EF BB BF`,
/// otherwise 0. The mark stays in the file; it belongs to no record.
///
/// Only the first [`ENCODING_PROBE_BYTES`](crate::limits::ENCODING_PROBE_BYTES)
/// are looked at, or fewer in a shorter file. An empty file is accepted.
///
/// # Errors
///
/// [`Error::Encoding`] for the first line that fits, and [`Error::Read`]:
///
/// | First bytes | `found` |
/// |---|---|
/// | `FF FE 00 00` or `00 00 FE FF` | `UTF-32` |
/// | `FF FE` or `FE FF` | `UTF-16` |
/// | exactly three of four bytes are zero | `UTF-32` |
/// | the bytes 0 and 2, or the bytes 1 and 3, are zero and the other two are not | `UTF-16` |
/// | any other zero byte | `not text` |
pub fn first_record_offset(bytes: &dyn ReadAt) -> Result<u64, Error> {
    let _ = bytes;
    todo!("package 1a")
}
```

**File: `crates/bigjson-core/src/lib.rs`**

```rust
//! Everything bigjson knows about files and records. No network, no async.
//!
//! Every function here blocks. The program calls them on threads of its own,
//! and stops a long one with a [`cancel::Cancel`]. Progress is asked for, never
//! reported.
//!
//! | Module | Does |
//! |---|---|
//! | [`limits`] | Holds every number of the design spec |
//! | [`span`], [`truth`], [`kind`], [`cancel`], [`record`], [`path`], [`error`] | The words that the other modules share |
//! | [`source`] | Reads bytes at an offset; takes and compares identities |

#![warn(missing_docs)]

pub mod cancel;
pub mod error;
pub mod kind;
pub mod limits;
pub mod path;
pub mod record;
pub mod source;
pub mod span;
pub mod truth;
```

- [ ] **Step 4: Run the test and see it pass**

Run:

```bash
cargo test -p bigjson-core --test source
```

Expected:

```text
test result: ok. 4 passed; 0 failed
```

- [ ] **Step 5: Write the usage test**

This step only declares interfaces, so there is no failing test to see first. 

**File: `crates/bigjson-core/tests/usage_source.rs`**

```rust
//! How a caller uses `source`: open a file, read it, and later learn what
//! happened to it on disk.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use bigjson_core::error::ErrorCode;
use bigjson_core::kind::FileKind;
use bigjson_core::source::{DiskState, ReadAt, SourceFile, compare, first_record_offset};
use bigjson_core::span::Span;

#[test]
#[ignore = "package 1a"]
fn open_read_and_compare() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("small.jsonl");
    fs::write(&path, "\u{feff}{\"a\":1}\n").expect("the file is written");

    let file = SourceFile::open(&path).expect("it opens");
    assert_eq!(file.size(), 11);
    assert_eq!(file.identity().size, 11);
    // A file below 64 KiB is hashed whole, twice.
    assert_eq!(file.identity().head, file.identity().tail);
    assert_eq!(first_record_offset(&file).expect("it is UTF-8"), 3);
    assert_eq!(
        file.read_span(Span::new(3, 10)).expect("it reads"),
        b"{\"a\":1}"
    );

    let state = compare(&path, file.identity(), FileKind::Jsonl).expect("it compares");
    assert!(matches!(state, DiskState::Same));

    let mut appender = OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("it opens");
    appender.write_all(b"{\"a\":2}\n").expect("it writes");
    drop(appender);
    let state = compare(&path, file.identity(), FileKind::Json).expect("it compares");
    assert!(
        matches!(state, DiskState::Changed),
        "a document that grew has changed"
    );
    let state = compare(&path, file.identity(), FileKind::Jsonl).expect("it compares");
    let DiskState::Grown(grown) = state else {
        panic!("a JSONL file that grew has grown")
    };
    assert_eq!(grown.size(), 19);
    assert_eq!(
        file.size(),
        11,
        "the first source still ends where it ended"
    );
    assert!(
        !file.is_intact().expect("it reads"),
        "the file was changed in place"
    );

    fs::remove_file(&path).expect("the file is deleted");
    let state = compare(&path, grown.identity(), FileKind::Jsonl).expect("it compares");
    assert!(matches!(state, DiskState::Gone));
    assert!(
        grown.is_intact().expect("it reads"),
        "the open handle still reads the old bytes"
    );
}

#[test]
#[ignore = "package 1a"]
fn refuse_what_cannot_be_read() {
    let folder = tempfile::tempdir().expect("a folder");
    let code = |path: &Path| SourceFile::open(path).err().map(|error| error.code());
    assert_eq!(code(&folder.path().join("none")), Some(ErrorCode::NotFound));
    assert_eq!(code(folder.path()), Some(ErrorCode::IsFolder));

    let refused = |bytes: &[u8]| {
        first_record_offset(&bytes.to_vec())
            .expect_err("it is refused")
            .to_string()
    };
    assert_eq!(
        refused(b"\xff\xfe{\0"),
        "This file is UTF-16. bigjson reads UTF-8 only."
    );
    assert_eq!(
        refused(b"\xff\xfe\0\0{\0\0\0"),
        "This file is UTF-32. bigjson reads UTF-8 only."
    );
    assert_eq!(
        refused(b"{\0\"\0"),
        "This file is UTF-16. bigjson reads UTF-8 only."
    );
    assert_eq!(
        refused(b"ab\0c"),
        "This file is not text. bigjson reads UTF-8 only."
    );
    assert_eq!(
        first_record_offset(&Vec::new()).expect("an empty file is fine"),
        0
    );
}
```

- [ ] **Step 6: Run the usage test**

Run:

```bash
cargo test -p bigjson-core --test usage_source
```

It compiles, which proves that the calls fit together. Its tests wait for package 1a: that package removes the `#[ignore]` lines when it writes the bodies.

Expected:

```text
test open_read_and_compare ... ignored, package 1a
test refuse_what_cannot_be_read ... ignored, package 1a

test result: ok. 0 passed; 0 failed; 2 ignored
```

- [ ] **Step 7: Run all checks**

Run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The counts are the sums over all test programs. Expected:

```text
cargo fmt: no output
cargo clippy: Finished, no warning
cargo test: 37 passed, 2 ignored, 0 failed
```

- [ ] **Step 8: Commit**

```bash
git add crates/bigjson-core/src/source.rs crates/bigjson-core/src/lib.rs crates/bigjson-core/tests/source.rs crates/bigjson-core/tests/usage_source.rs
git commit -m "feat: add the interface of source"
```

### Task 7: Interface of `scan`

**Files:**
- Create: `crates/bigjson-core/src/scan.rs`
- Modify: `crates/bigjson-core/src/lib.rs` (the whole file is replaced)
- Test: `crates/bigjson-core/tests/usage_scan.rs`

**Interfaces:**
- Consumes: `kind::ValueKind`, `path::PathStep`, `span::Span`.
- Produces: 

  ```rust
  // bigjson_core::scan
  pub enum JsonFault {
      Empty,
      NotUtf8,
      Incomplete,
      Unexpected,
      Escape,
      Control,
      Trailing,
  }
  pub struct JsonError {
      pub fault: JsonFault,
      pub offset: u64,
  }
  pub enum Validity {
      Valid,
      Broken(JsonError),
      Unchecked,
  }
  pub struct Value {
      pub span: Span,
      pub kind: ValueKind,
  }
  pub fn validate(text: &[u8]) -> Result<Value, JsonError>;
  pub struct Picker { /* private */ }
  impl Picker {
      pub fn new(paths: &[Vec<PathStep>]) -> Self;
      pub fn pick(&self, text: &[u8], found: &mut Vec<Option<Value>>) -> Result<(), JsonError>;
  }
  pub struct Child {
      pub key: Option<Span>,
      pub value: Value,
  }
  pub fn children(text: &[u8]) -> Children<'_>;
  pub struct Children<'a> { /* private */ }
  impl Iterator for Children<'_> {
      type Item = Result<Child, JsonError>;
      fn next(&mut self) -> Option<Self::Item>;
  }
  pub fn decode_string(literal: &[u8]) -> Cow<'_, str>;
  pub struct OneLine {
      pub text: String,
      pub cut: bool,
  }
  pub enum Spacing {
      Remove,
      Keep,
  }
  pub fn one_line(text: &[u8], spacing: Spacing) -> OneLine;
  ```

- [ ] **Step 1: Write the module**

This step only declares interfaces, so there is no failing test to see first. 

**File: `crates/bigjson-core/src/scan.rs`**

```rust
//! The JSON scanner over bytes in memory.
//!
//! It never builds a value. It answers with spans into the text that it was
//! given, and spans here always count from the start of that text. It accepts
//! exactly the JSON of RFC 8259, in UTF-8. Nesting has no limit, so it must not
//! use the call stack for it.
//!
//! White space around a value is allowed everywhere: space, tab, line feed and
//! carriage return.
//!
//! Texts here fit in memory. Values larger than that are the business of
//! [`doc`](crate::doc).

use std::borrow::Cow;

use crate::kind::ValueKind;
use crate::path::PathStep;
use crate::span::Span;

/// Why a text is not one valid JSON value. The text of each is the reason that
/// the user sees beside a broken record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum JsonFault {
    /// Nothing but white space.
    #[error("empty line")]
    Empty,
    /// Bytes that are not UTF-8, anywhere in the text.
    #[error("not valid UTF-8")]
    NotUtf8,
    /// The text ends inside the value.
    #[error("the value is not complete")]
    Incomplete,
    /// A character that cannot stand here. Also a number or a word that is not
    /// written as JSON asks: `01`, `+1`, `True`.
    #[error("unexpected character")]
    Unexpected,
    /// A backslash in a string that starts no escape of JSON.
    #[error("escape that JSON does not allow")]
    Escape,
    /// A control character inside a string, such as a line break.
    #[error("control character in a string")]
    Control,
    /// More text after the end of the value.
    #[error("text after the end of the value")]
    Trailing,
}

/// The first fault in a text, and where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
#[error("{fault}")]
pub struct JsonError {
    /// What is wrong.
    pub fault: JsonFault,
    /// Offset of the first byte that does not fit. For `Empty` and
    /// `Incomplete` it is the length of the text. For `Escape` it is the
    /// backslash.
    pub offset: u64,
}

/// Whether a record is one valid JSON value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Validity {
    /// It is.
    Valid,
    /// It is not, with the reason. The offset counts from the start of the
    /// record's text.
    Broken(JsonError),
    /// Nobody has looked yet, because the record is large.
    Unchecked,
}

/// Where a value lies in a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Value {
    /// Its bytes, without white space around it. A string includes its quotes.
    pub span: Span,
    /// Its type.
    pub kind: ValueKind,
}

/// Checks that `text` is one valid JSON value and says where it lies.
///
/// # Errors
///
/// The first fault from the start of the text. When a byte sequence that is not
/// UTF-8 stands at the same place as another fault, it is
/// [`JsonFault::NotUtf8`].
pub fn validate(text: &[u8]) -> Result<Value, JsonError> {
    let _ = text;
    todo!("package 1b")
}

/// Checks records and picks the same values out of each, in one pass over the
/// text. Made once for a condition and used for every record, by several
/// threads at once.
///
/// It is for texts up to
/// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES), so the
/// exception for large objects at [`PathStep::Key`] never applies here.
pub struct Picker {
    _private: (),
}

impl Picker {
    /// A picker for these paths. A path without steps picks the whole value.
    /// The same path may occur twice, and one path may lead into another.
    #[must_use]
    pub fn new(paths: &[Vec<PathStep>]) -> Self {
        let _ = paths;
        todo!("package 1b")
    }

    /// Checks `text` as [`validate`] does and puts one entry for each path into
    /// `found`, in the order of [`new`](Self::new). What `found` held before is
    /// removed, so one vector serves for many records.
    ///
    /// An entry is `None` when the path leads to nothing: the member does not
    /// exist, the position is past the last item, or a step meets a value of
    /// another type. When a name occurs twice in an object, the last member
    /// counts, also when the rest of the path leads to nothing there. Names are
    /// compared after decoding escapes.
    ///
    /// # Errors
    ///
    /// As [`validate`]. `found` is then empty.
    pub fn pick(&self, text: &[u8], found: &mut Vec<Option<Value>>) -> Result<(), JsonError> {
        let _ = (text, found);
        todo!("package 1b")
    }
}

/// One item of an array or one member of an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Child {
    /// The name of a member with its quotes, as it is written; `None` for an
    /// item. [`decode_string`] turns it into text.
    pub key: Option<Span>,
    /// The value.
    pub value: Value,
}

/// The children of the array or object in `text`, in the order of the text.
/// Members with the same name are all listed. A value that is neither an array
/// nor an object has no children.
///
/// `text` may have white space around the value. It is checked on the way: the
/// iterator gives the first fault as its last element. After a text that
/// [`validate`] accepts there is never a fault.
#[must_use]
pub fn children(text: &[u8]) -> Children<'_> {
    let _ = text;
    todo!("package 1b")
}

/// The iterator of [`children`]. It reads the text as it goes and keeps no list.
pub struct Children<'a> {
    _text: &'a [u8],
}

impl Iterator for Children<'_> {
    type Item = Result<Child, JsonError>;

    fn next(&mut self) -> Option<Self::Item> {
        todo!("package 1b")
    }
}

/// The text that a JSON string stands for. `literal` is the string with its
/// quotes, as a span of this module gives it. Borrowed when there is no escape.
///
/// Half of a surrogate pair, such as `\ud800` alone, is read as U+FFFD
/// (Conditions reference, section 14.6).
///
/// # Panics
///
/// May panic, or give any text, when `literal` is not a valid JSON string.
#[must_use]
pub fn decode_string(literal: &[u8]) -> Cow<'_, str> {
    let _ = literal;
    todo!("package 1b")
}

/// The one-line text of a record (design spec, section 6, "How much of a record
/// is sent").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OneLine {
    /// At most [`ONE_LINE_MAX_BYTES`](crate::limits::ONE_LINE_MAX_BYTES), and
    /// never a line break.
    pub text: String,
    /// Whether `text` leaves out something at the end other than white space.
    pub cut: bool,
}

/// How [`one_line`] treats white space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Spacing {
    /// Leaves out white space outside strings. For JSON.
    Remove,
    /// Keeps every character, but writes each line break (`\r\n`, `\n` or `\r`)
    /// as one space. For a text that is not JSON.
    Keep,
}

/// Makes the one-line text of a record. `text` may be the first part of a
/// longer record; the caller then sets `cut` itself.
///
/// Everything but white space stays as written: digits, escapes, the order of
/// members. A byte sequence that is not UTF-8 becomes `�` (U+FFFD). The text is
/// cut between two characters, never inside one. It never fails, whatever the
/// bytes are.
#[must_use]
pub fn one_line(text: &[u8], spacing: Spacing) -> OneLine {
    let _ = (text, spacing);
    todo!("package 1b")
}
```

**File: `crates/bigjson-core/src/lib.rs`**

```rust
//! Everything bigjson knows about files and records. No network, no async.
//!
//! Every function here blocks. The program calls them on threads of its own,
//! and stops a long one with a [`cancel::Cancel`]. Progress is asked for, never
//! reported.
//!
//! | Module | Does |
//! |---|---|
//! | [`limits`] | Holds every number of the design spec |
//! | [`span`], [`truth`], [`kind`], [`cancel`], [`record`], [`path`], [`error`] | The words that the other modules share |
//! | [`source`] | Reads bytes at an offset; takes and compares identities |
//! | [`scan`] | Scans JSON in memory |

#![warn(missing_docs)]

pub mod cancel;
pub mod error;
pub mod kind;
pub mod limits;
pub mod path;
pub mod record;
pub mod scan;
pub mod source;
pub mod span;
pub mod truth;
```

- [ ] **Step 2: Write the usage test**

**File: `crates/bigjson-core/tests/usage_scan.rs`**

```rust
//! How a caller uses `scan`: check a record, pick fields from it, walk through
//! its children, and make its one-line text.

use bigjson_core::kind::ValueKind;
use bigjson_core::path::PathStep;
use bigjson_core::scan::{
    JsonError, JsonFault, OneLine, Picker, Spacing, Value, children, decode_string, one_line,
    validate,
};
use bigjson_core::span::Span;

const RECORD: &[u8] = br#" {"a": {"b": [10, 20]}, "a": {"b": [30]}, "n\u0061me": "x\ty"} "#;

fn text_of(value: Value) -> &'static str {
    std::str::from_utf8(&RECORD[value.span.range()]).expect("the record is UTF-8")
}

#[test]
#[ignore = "package 1b"]
fn check_a_record() {
    let value = validate(RECORD).expect("it is valid");
    assert_eq!(
        value,
        Value {
            span: Span::new(1, 62),
            kind: ValueKind::Object
        }
    );

    let fault = |text: &[u8]| validate(text).expect_err("it is broken");
    assert_eq!(
        fault(b" \r"),
        JsonError {
            fault: JsonFault::Empty,
            offset: 2
        }
    );
    assert_eq!(
        fault(b"[1, 2"),
        JsonError {
            fault: JsonFault::Incomplete,
            offset: 5
        }
    );
    assert_eq!(
        fault(b"[1, x]"),
        JsonError {
            fault: JsonFault::Unexpected,
            offset: 4
        }
    );
    assert_eq!(
        fault(br#"["a\q"]"#),
        JsonError {
            fault: JsonFault::Escape,
            offset: 3
        }
    );
    assert_eq!(
        fault(b"[\"\xff\"]"),
        JsonError {
            fault: JsonFault::NotUtf8,
            offset: 2
        }
    );
    assert_eq!(
        fault(b"{} {}"),
        JsonError {
            fault: JsonFault::Trailing,
            offset: 3
        }
    );
    assert_eq!(fault(b"").to_string(), "empty line");
}

#[test]
#[ignore = "package 1b"]
fn pick_fields_in_one_pass() {
    let key = |name: &str| PathStep::Key(name.to_owned());
    let picker = Picker::new(&[
        vec![key("a"), key("b"), PathStep::Position(0)],
        vec![key("a"), key("b"), PathStep::Position(1)],
        vec![key("name")],
        vec![],
    ]);
    let mut found = Vec::new();
    picker.pick(RECORD, &mut found).expect("it is valid");
    // The last of two equal names counts, so position 1 leads to nothing.
    assert_eq!(found[0].map(text_of), Some("30"));
    assert_eq!(found[1], None);
    assert_eq!(found[2].map(text_of), Some(r#""x\ty""#));
    assert_eq!(found[3].map(|value| value.kind), Some(ValueKind::Object));
    assert_eq!(found.len(), 4);

    picker
        .pick(b"{\"a\": ", &mut found)
        .expect_err("it is broken");
    assert_eq!(found, []);
}

#[test]
#[ignore = "package 1b"]
fn walk_through_the_children() {
    let members: Vec<_> = children(RECORD)
        .collect::<Result<_, _>>()
        .expect("the record is valid");
    let names: Vec<_> = members
        .iter()
        .filter_map(|member| member.key)
        .map(|key| decode_string(&RECORD[key.range()]).into_owned())
        .collect();
    assert_eq!(names, ["a", "a", "name"]);
    assert_eq!(text_of(members[1].value), r#"{"b": [30]}"#);
    assert_eq!(
        decode_string(&RECORD[members[2].value.span.range()]),
        "x\ty"
    );

    assert_eq!(children(b"5").count(), 0);
    assert_eq!(children(b"[]").count(), 0);
    assert_eq!(decode_string(br#""\ud800!""#), "\u{fffd}!");
}

#[test]
#[ignore = "package 1b"]
fn make_the_one_line_text() {
    let whole = |text: &str| OneLine {
        text: text.to_owned(),
        cut: false,
    };
    assert_eq!(
        one_line(b"{\n  \"a b\": [1.0, 2]\n}", Spacing::Remove),
        whole(r#"{"a b":[1.0,2]}"#)
    );
    assert_eq!(
        one_line(b"ERROR at\r\n5 \xff", Spacing::Keep),
        whole("ERROR at 5 \u{fffd}")
    );

    let long = format!("\"{}\"", "é".repeat(4000));
    let line = one_line(long.as_bytes(), Spacing::Remove);
    // 1 byte for the quote and 2 for each letter: the last whole letter ends at 4,095.
    assert_eq!(line.text.len(), 4095);
    assert!(line.cut);
}
```

- [ ] **Step 3: Run the usage test**

Run:

```bash
cargo test -p bigjson-core --test usage_scan
```

It compiles, which proves that the calls fit together. Its tests wait for package 1b: that package removes the `#[ignore]` lines when it writes the bodies.

Expected:

```text
test check_a_record ... ignored, package 1b
test make_the_one_line_text ... ignored, package 1b
test pick_fields_in_one_pass ... ignored, package 1b
test walk_through_the_children ... ignored, package 1b

test result: ok. 0 passed; 0 failed; 4 ignored
```

- [ ] **Step 4: Run all checks**

Run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The counts are the sums over all test programs. Expected:

```text
cargo fmt: no output
cargo clippy: Finished, no warning
cargo test: 37 passed, 6 ignored, 0 failed
```

- [ ] **Step 5: Commit**

```bash
git add crates/bigjson-core/src/scan.rs crates/bigjson-core/src/lib.rs crates/bigjson-core/tests/usage_scan.rs
git commit -m "feat: add the interface of scan"
```

### Task 8: The container trait and the interface of `jsonl`

**Files:**
- Create: `crates/bigjson-core/src/container.rs`
- Create: `crates/bigjson-core/src/jsonl.rs`
- Modify: `crates/bigjson-core/src/lib.rs` (the whole file is replaced)
- Test: `crates/bigjson-core/tests/container.rs`
- Test: `crates/bigjson-core/tests/usage_jsonl.rs`

**Interfaces:**
- Consumes: `cancel::Cancel`, `error::Error`, `kind::ContainerKind`, `record::{RecordId, RecordNumber}`, `scan::JsonError`, `source::{Identity, ReadAt}`, `span::Span`.
- Produces: 

  ```rust
  // bigjson_core::container
  pub trait Container: Send + Sync {
      fn kind(&self) -> ContainerKind;
      fn bytes(&self) -> Arc<dyn ReadAt>;
      fn extent(&self) -> Extent;
      fn progress(&self) -> Progress;
      fn syntax_error(&self) -> Option<SyntaxError>;
      fn focus(&self, offset: u64);
      fn index(&self, cancel: &Cancel) -> Result<(), Error>;
      fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error>;
  }
  pub struct Extent {
      pub span: Span,
      pub end_known: bool,
  }
  impl Extent {
      pub fn at(self, fraction: f64) -> u64;
  }
  pub struct Progress {
      pub bytes: u64,
      pub records: u64,
      pub done: bool,
      pub reach: u64,
  }
  pub struct SyntaxError {
      pub error: JsonError,
      pub context: String,
  }
  pub struct Record {
      pub start: u64,
      pub number: RecordNumber,
      pub key: Option<Span>,
      pub text_start: u64,
      pub text_end: Option<u64>,
  }
  impl Record {
      pub fn id(&self) -> RecordId;
      pub fn text(&self) -> Option<Span>;
  }
  pub struct Query {
      pub from: Place,
      pub direction: Direction,
      pub count: usize,
      pub inclusive: bool,
  }
  pub enum Place {
      Record(u64),
      Offset(u64),
      Number(u64),
  }
  pub enum Direction {
      Forward,
      Backward,
  }
  pub struct Found {
      pub records: Vec<Record>,
      pub end: End,
  }
  pub enum End {
      More,
      End,
      Pending,
  }
  ```
  ```rust
  // bigjson_core::jsonl
  pub struct Lines { /* private */ }
  pub struct CacheEntry {
      pub folder: PathBuf,
      pub file: PathBuf,
      pub identity: Identity,
  }
  impl Lines {
      pub fn new(bytes: Arc<dyn ReadAt>, start: u64, cache: Option<CacheEntry>) -> Self;
      pub fn grow(&self, bytes: Arc<dyn ReadAt>, identity: Identity);
  }
  impl Container for Lines {
      fn kind(&self) -> ContainerKind;
      fn bytes(&self) -> Arc<dyn ReadAt>;
      fn extent(&self) -> Extent;
      fn progress(&self) -> Progress;
      fn syntax_error(&self) -> Option<SyntaxError>;
      fn focus(&self, offset: u64);
      fn index(&self, cancel: &Cancel) -> Result<(), Error>;
      fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error>;
  }
  ```

- [ ] **Step 1: Write the failing test**

**File: `crates/bigjson-core/tests/container.rs`**

```rust
//! The parts of `container` that are not left to a later package.

use bigjson_core::container::{Extent, Record};
use bigjson_core::record::{RecordId, RecordNumber};
use bigjson_core::span::Span;

#[test]
fn a_fraction_is_a_place_in_the_bytes_of_the_container() {
    let extent = Extent {
        span: Span::new(100, 300),
        end_known: true,
    };
    assert_eq!(extent.at(0.0), 100);
    assert_eq!(extent.at(0.5), 200);
    assert_eq!(extent.at(0.999), 299);
    assert_eq!(extent.at(1.0), 300);
}

#[test]
fn a_fraction_outside_the_container_counts_as_its_end() {
    let extent = Extent {
        span: Span::new(100, 300),
        end_known: false,
    };
    assert_eq!(extent.at(-1.0), 100);
    assert_eq!(extent.at(f64::NAN), 100);
    assert_eq!(extent.at(7.0), 300);
    let empty = Extent {
        span: Span::new(100, 100),
        end_known: true,
    };
    assert_eq!(empty.at(0.5), 100);
}

#[test]
fn a_record_has_an_id_and_sometimes_an_end() {
    let member = Record {
        start: 10,
        number: RecordNumber::Exact(1),
        key: Some(Span::new(10, 18)),
        text_start: 20,
        text_end: None,
    };
    assert_eq!(member.id(), RecordId::File(10));
    assert_eq!(member.text(), None);
    let finished = Record {
        text_end: Some(25),
        ..member
    };
    assert_eq!(finished.text(), Some(Span::new(20, 25)));
}
```

- [ ] **Step 2: Run it and see it fail**

Run:

```bash
cargo test -p bigjson-core --test container
```

Expected:

```text
error[E0432]: unresolved import `bigjson_core::container`
```

- [ ] **Step 3: Write the two modules**

**File: `crates/bigjson-core/src/container.rs`**

```rust
//! One trait for every list of records: the lines of a file, the items of an
//! array, the members of an object.
//!
//! [`jsonl::Lines`](crate::jsonl::Lines) and the containers that
//! [`doc::Containers`](crate::doc::Containers) opens implement it. The server
//! and the filter pass use containers only through this trait.
//!
//! A container answers where records lie. What a record says is read by
//! [`doc::draw`](crate::doc::draw) and [`doc::read_value`](crate::doc::read_value).
//! All of this is about the file as it is on disk: pending changes are laid
//! over it by `overlay`, in phase 3.
//!
//! All offsets here count from the start of the file.

use std::sync::Arc;

use crate::cancel::Cancel;
use crate::error::Error;
use crate::kind::ContainerKind;
use crate::record::{RecordId, RecordNumber};
use crate::scan::JsonError;
use crate::source::ReadAt;
use crate::span::Span;

/// A list of records in a file.
///
/// Every method may be called from any thread at any time, also while
/// [`index`](Self::index) runs on another one, and none waits for it to end.
/// The answers can differ from call to call as long as it runs.
pub trait Container: Send + Sync {
    /// Whether the records are members with a key. It never changes.
    fn kind(&self) -> ContainerKind;

    /// The file that the container lies in. After
    /// [`Lines::grow`](crate::jsonl::Lines::grow) it is the new source.
    fn bytes(&self) -> Arc<dyn ReadAt>;

    /// The bytes that the container covers.
    fn extent(&self) -> Extent;

    /// How far the index is.
    fn progress(&self) -> Progress;

    /// The syntax error that ends this container (design spec, section 6,
    /// "Broken records"). `None` when there is none, or when the index has not
    /// reached it. Always `None` for the lines of a file: a broken line is a
    /// record.
    ///
    /// The container then ends with the last record before the error.
    fn syntax_error(&self) -> Option<SyntaxError>;

    /// Says that the user looks at the record that holds `offset`. A running
    /// [`index`](Self::index) goes on with the chunk there and then with the
    /// nearest ones. A container inside a document is indexed from its start,
    /// so there this has no effect. An offset outside the container counts as
    /// its nearest end.
    fn focus(&self, offset: u64);

    /// Builds the index and returns when it is complete. It continues where an
    /// earlier call stopped, and returns at once when nothing is left to do.
    ///
    /// The caller gives it a thread of its own. Work that can be shared runs on
    /// the rayon pool that the calling thread belongs to. When two threads call
    /// this, both return when the index is complete.
    ///
    /// A syntax error in a document completes the index; it is not an error of
    /// this call.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] soon after `cancel` is set; what is indexed stays.
    /// [`Error::Changed`] and [`Error::Read`] when the file cannot be read.
    fn index(&self, cancel: &Cancel) -> Result<(), Error>;

    /// Finds up to `query.count` neighbouring records.
    ///
    /// Lines are found anywhere in a file, indexed or not. Records inside a
    /// document are found up to [`Progress::reach`]; what lies behind it is
    /// answered with [`End::Pending`].
    ///
    /// The answer can hold fewer records than asked for: it stops after the
    /// record with which the found ones cover more than
    /// [`CHUNK_BYTES`](crate::limits::CHUNK_BYTES). `end` is then
    /// [`End::More`], and the caller asks again from the last record. At least
    /// one record is found if there is one.
    ///
    /// # Errors
    ///
    /// [`Error::BadId`] when [`Place::Record`] names an offset at which no
    /// record starts, or, in a document, one that the index has not reached.
    /// [`Error::Cancelled`] soon after `cancel` is set: looking for the end of
    /// a very long line takes time. [`Error::Changed`] and [`Error::Read`] when
    /// the file cannot be read.
    fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error>;
}

/// The bytes that a container covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// For a file of lines: from the first record to the end of the file. For
    /// a value inside a document: the whole value, brackets included. As long
    /// as its end is not known, `span.end` is the end of the file.
    pub span: Span,
    /// Whether `span.end` is the real end.
    pub end_known: bool,
}

impl Extent {
    /// The offset at a fraction of the container: `start + fraction * length`,
    /// rounded down. A fraction below 0, or one that is not a number, counts as
    /// 0, and one above 1 as 1. Use the result with [`Place::Offset`].
    #[must_use]
    pub fn at(self, fraction: f64) -> u64 {
        let fraction = if fraction.is_nan() {
            0.0
        } else {
            fraction.clamp(0.0, 1.0)
        };
        // File sizes are below 2^53, so this is exact.
        let distance = (self.span.len() as f64 * fraction) as u64;
        self.span.start + distance.min(self.span.len())
    }
}

/// How far an index is. A snapshot: the caller asks again when it wants to know
/// more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// Bytes of the container that are indexed. They need not be neighbours.
    pub bytes: u64,
    /// Records found in these bytes. The number of all records when `done`.
    pub records: u64,
    /// Whether the index is complete.
    pub done: bool,
    /// Records that start below this offset can be asked for. For the lines of
    /// a file it is always the end of the file.
    pub reach: u64,
}

/// A syntax error in a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    /// The fault. Its offset counts from the start of the file.
    pub error: JsonError,
    /// The [`SYNTAX_ERROR_CONTEXT_BYTES`](crate::limits::SYNTAX_ERROR_CONTEXT_BYTES)
    /// bytes from that offset on, or fewer at the end of the file. Bytes that
    /// are not UTF-8, and a character that is cut at the end, are `�`.
    pub context: String,
}

/// Where a record lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    /// Offset of its first byte: the first byte of a line or of an array item,
    /// the opening quote of the key of a member.
    pub start: u64,
    /// Its number in the container. In one answer the estimates go up by one
    /// from record to record.
    pub number: RecordNumber,
    /// The key with its quotes, in an object container.
    pub key: Option<Span>,
    /// First byte of its text: of the line, or of the value of an item or a
    /// member.
    pub text_start: u64,
    /// The end of its text. For a line it is before the line end, `\n` or
    /// `\r\n`. White space inside a line stays, also at its start and end.
    /// `None` when the index of a document is still inside this value.
    pub text_end: Option<u64>,
}

impl Record {
    /// The id of the record.
    #[must_use]
    pub fn id(&self) -> RecordId {
        RecordId::File(self.start)
    }

    /// The bytes of its text, when the end is known.
    #[must_use]
    pub fn text(&self) -> Option<Span> {
        self.text_end.map(|end| Span::new(self.text_start, end))
    }
}

/// A question for neighbouring records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Query {
    /// The record to start from.
    pub from: Place,
    /// Which way to go from there.
    pub direction: Direction,
    /// Most records in the answer. With 0 the answer has none, and its `end` is
    /// [`End::More`].
    pub count: usize,
    /// Whether the record that `from` leads to may be in the answer.
    pub inclusive: bool,
}

/// Names a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The record that starts at this offset.
    Record(u64),
    /// The first record that starts at or after this offset; past the last
    /// record start, the last record. In a document that is still being indexed
    /// "last" means the last one found so far.
    Offset(u64),
    /// The record with this number, from 1. 0 counts as 1, and a number past
    /// the last record as the last record. When the index does not know the
    /// record yet, the answer has no records and ends with [`End::Pending`]: it
    /// does not wait. The caller asks again when [`Progress`] has moved.
    Number(u64),
}

/// A direction in a container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Towards the end of the file.
    Forward,
    /// Towards the start of the file.
    Backward,
}

/// The answer to a [`Query`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The records in file order, in both directions.
    pub records: Vec<Record>,
    /// What lies behind the last record in the direction of the question: after
    /// `records.last()` going forward, before `records.first()` going backward.
    pub end: End,
}

/// What lies further on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// There may be more records.
    More,
    /// There is nothing further that way. An empty container answers this.
    End,
    /// The index has to go on before this can be answered.
    Pending,
}
```

**File: `crates/bigjson-core/src/jsonl.rs`**

```rust
//! The lines of a JSONL file: finding them, counting them, and keeping that
//! index between runs (design spec, section 6, "JSONL index" and "Index
//! cache").

use std::path::PathBuf;
use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::{Container, Extent, Found, Progress, Query, SyntaxError};
use crate::error::Error;
use crate::kind::ContainerKind;
use crate::source::{Identity, ReadAt};

/// The records of a JSONL file.
///
/// Every line is a record, also a blank or a broken one. A line ends with `\n`
/// or `\r\n`. A final line end does not start one more record, and a file
/// without one ends with its last line. A file with no byte after its
/// byte-order mark has no records.
///
/// Its [`Container`] answers as follows, beyond what the trait says:
///
/// - `kind` is [`ContainerKind::List`], and no record has a key.
/// - `extent` starts at `start` and ends at the end of the file, always known.
/// - `records` needs no index for [`Place::Record`](crate::container::Place::Record)
///   and [`Place::Offset`](crate::container::Place::Offset), and every record in
///   an answer has its `text_end`. Only
///   [`Place::Number`](crate::container::Place::Number) can be pending.
/// - A number is exact when all chunks up to the record are indexed. Otherwise
///   it is an estimate; it is unknown as long as no chunk is indexed.
pub struct Lines {
    _private: (),
}

/// Where the index of a file is kept between runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheEntry {
    /// The cache folder. It is created when it is not there.
    pub folder: PathBuf,
    /// The path of the indexed file, canonical, so that one file has one entry.
    pub file: PathBuf,
    /// The identity of the indexed file.
    pub identity: Identity,
}

impl Lines {
    /// The lines of `bytes` from offset `start` on, which
    /// [`first_record_offset`](crate::source::first_record_offset) gives.
    ///
    /// With a `cache`, and for a file of
    /// [`CACHED_INDEX_MIN_FILE_BYTES`](crate::limits::CACHED_INDEX_MIN_FILE_BYTES)
    /// or more, a saved index with the same path and identity is taken over, and
    /// [`progress`](Container::progress) is then done at once. A complete
    /// [`index`](Container::index) saves it, and removes the oldest files of the
    /// folder's indexes until they take at most
    /// [`INDEX_CACHE_MAX_BYTES`](crate::limits::INDEX_CACHE_MAX_BYTES). Other
    /// files in the folder are left alone.
    ///
    /// The cache never causes an error. A damaged file in it is deleted and the
    /// index is built again; a folder that cannot be used is as good as none.
    #[must_use]
    pub fn new(bytes: Arc<dyn ReadAt>, start: u64, cache: Option<CacheEntry>) -> Self {
        let _ = (bytes, start, cache);
        todo!("package 1a")
    }

    /// Goes on with a file that has grown
    /// ([`DiskState::Grown`](crate::source::DiskState::Grown)). `bytes` is the
    /// file opened again and `identity` its new identity, which replaces the one
    /// in the cache entry.
    ///
    /// The index of the old part stays. If the old file had no final line end,
    /// its last record is read again, because the new text can continue it: its
    /// id stays and its end moves. `progress` is no longer done. A running
    /// [`index`](Container::index) goes on into the new part; otherwise the
    /// caller calls it again. When the index was complete before, the difference
    /// in `progress().records` is the number of records that were added.
    pub fn grow(&self, bytes: Arc<dyn ReadAt>, identity: Identity) {
        let _ = (bytes, identity);
        todo!("package 1a")
    }
}

impl Container for Lines {
    fn kind(&self) -> ContainerKind {
        todo!("package 1a")
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        todo!("package 1a")
    }

    fn extent(&self) -> Extent {
        todo!("package 1a")
    }

    fn progress(&self) -> Progress {
        todo!("package 1a")
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        todo!("package 1a")
    }

    fn focus(&self, offset: u64) {
        let _ = offset;
        todo!("package 1a")
    }

    fn index(&self, cancel: &Cancel) -> Result<(), Error> {
        let _ = cancel;
        todo!("package 1a")
    }

    fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error> {
        let _ = (query, cancel);
        todo!("package 1a")
    }
}
```

**File: `crates/bigjson-core/src/lib.rs`**

```rust
//! Everything bigjson knows about files and records. No network, no async.
//!
//! Every function here blocks. The program calls them on threads of its own,
//! and stops a long one with a [`cancel::Cancel`]. Progress is asked for, never
//! reported.
//!
//! | Module | Does |
//! |---|---|
//! | [`limits`] | Holds every number of the design spec |
//! | [`span`], [`truth`], [`kind`], [`cancel`], [`record`], [`path`], [`error`] | The words that the other modules share |
//! | [`source`] | Reads bytes at an offset; takes and compares identities |
//! | [`scan`] | Scans JSON in memory |
//! | [`container`] | The trait for a list of records |
//! | [`jsonl`] | The lines of a JSONL file as records |

#![warn(missing_docs)]

pub mod cancel;
pub mod container;
pub mod error;
pub mod jsonl;
pub mod kind;
pub mod limits;
pub mod path;
pub mod record;
pub mod scan;
pub mod source;
pub mod span;
pub mod truth;
```

- [ ] **Step 4: Run the test and see it pass**

Run:

```bash
cargo test -p bigjson-core --test container
```

Expected:

```text
test result: ok. 3 passed; 0 failed
```

- [ ] **Step 5: Write the usage test**

**File: `crates/bigjson-core/tests/usage_jsonl.rs`**

```rust
//! How a caller uses `jsonl`: show a window before anything is indexed, build
//! the index, go to a number, and go on when the file grows.

use std::sync::Arc;
use std::time::SystemTime;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Found, Place, Progress, Query, Record};
use bigjson_core::error::ErrorCode;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::ContainerKind;
use bigjson_core::record::RecordNumber;
use bigjson_core::source::Identity;
use bigjson_core::span::Span;

/// Lines at 0, 8, 9 and 18: valid, blank, ended by `\r\n`, without a line end.
const FILE: &[u8] = b"{\"a\":1}\n\n{\"a\":2}\r\n{\"a\":3}";

fn ask(lines: &Lines, from: Place, direction: Direction, count: usize, inclusive: bool) -> Found {
    let query = Query {
        from,
        direction,
        count,
        inclusive,
    };
    lines.records(&query, &Cancel::new()).expect("it reads")
}

fn starts(found: &Found) -> Vec<u64> {
    found.records.iter().map(|record| record.start).collect()
}

#[test]
#[ignore = "package 1a"]
fn find_records_before_the_index_exists() {
    let lines = Lines::new(Arc::new(FILE.to_vec()), 0, None);
    assert_eq!(lines.kind(), ContainerKind::List);
    assert_eq!(lines.extent().span, Span::new(0, 25));
    assert!(lines.extent().end_known);
    assert_eq!(
        lines.progress(),
        Progress {
            bytes: 0,
            records: 0,
            done: false,
            reach: 25
        }
    );

    let first = ask(&lines, Place::Offset(0), Direction::Forward, 3, true);
    assert_eq!(first.end, End::More);
    let record = |start, text_end| Record {
        start,
        number: RecordNumber::Unknown,
        key: None,
        text_start: start,
        text_end: Some(text_end),
    };
    assert_eq!(first.records, [record(0, 7), record(8, 8), record(9, 16)]);

    let next = ask(&lines, Place::Record(9), Direction::Forward, 3, false);
    assert_eq!((starts(&next), next.end), (vec![18], End::End));
    let back = ask(&lines, Place::Record(9), Direction::Backward, 1, false);
    assert_eq!((starts(&back), back.end), (vec![8], End::More));
    let all = ask(&lines, Place::Record(18), Direction::Backward, 9, true);
    assert_eq!((starts(&all), all.end), (vec![0, 8, 9, 18], End::End));

    // A place between two records leads to the next one, past the last to the last.
    let middle = ask(
        &lines,
        Place::Offset(lines.extent().at(0.5)),
        Direction::Forward,
        1,
        true,
    );
    assert_eq!(starts(&middle), [18]);
    let last = ask(&lines, Place::Offset(25), Direction::Forward, 1, true);
    assert_eq!((starts(&last), last.end), (vec![18], End::End));

    let number = ask(&lines, Place::Number(3), Direction::Forward, 1, true);
    assert_eq!((starts(&number), number.end), (vec![], End::Pending));

    let inside = Query {
        from: Place::Record(10),
        direction: Direction::Forward,
        count: 1,
        inclusive: true,
    };
    let error = lines
        .records(&inside, &Cancel::new())
        .expect_err("no record starts there");
    assert_eq!(error.code(), ErrorCode::BadId);
}

#[test]
#[ignore = "package 1a"]
fn index_and_go_to_a_number() {
    let lines = Lines::new(Arc::new(FILE.to_vec()), 0, None);
    lines.focus(20);
    let stopped = Cancel::new();
    stopped.cancel();
    let error = lines.index(&stopped).expect_err("it stops");
    assert_eq!(error.code(), ErrorCode::Cancelled);

    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(
        lines.progress(),
        Progress {
            bytes: 25,
            records: 4,
            done: true,
            reach: 25
        }
    );
    let third = ask(&lines, Place::Number(3), Direction::Forward, 9, true);
    assert_eq!((starts(&third), third.end), (vec![9, 18], End::End));
    assert_eq!(third.records[0].number, RecordNumber::Exact(3));
    let past = ask(&lines, Place::Number(99), Direction::Backward, 1, true);
    assert_eq!((starts(&past), past.end), (vec![18], End::More));
}

#[test]
#[ignore = "package 1a"]
fn go_on_when_the_file_grows() {
    let lines = Lines::new(Arc::new(FILE.to_vec()), 0, None);
    lines.index(&Cancel::new()).expect("it reads");

    let longer = [FILE, b" \n{\"a\":4}\n"].concat();
    // Only the size matters here. A real identity comes from `source::compare`.
    let identity = Identity {
        size: longer.len() as u64,
        modified: SystemTime::UNIX_EPOCH,
        head: [0; 32],
        tail: [0; 32],
    };
    lines.grow(Arc::new(longer), identity);
    assert!(!lines.progress().done);
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(
        lines.progress(),
        Progress {
            bytes: 35,
            records: 5,
            done: true,
            reach: 35
        }
    );
    // The last record of the old file had no line end, so the space belongs to it.
    let end = ask(&lines, Place::Record(18), Direction::Forward, 9, true);
    assert_eq!(starts(&end), [18, 27]);
    assert_eq!(end.records[0].text(), Some(Span::new(18, 26)));
}

#[test]
#[ignore = "package 1a"]
fn an_empty_file_has_no_records() {
    let lines = Lines::new(Arc::new(b"\xef\xbb\xbf".to_vec()), 3, None);
    let nothing = ask(&lines, Place::Offset(0), Direction::Forward, 9, true);
    assert_eq!(
        nothing,
        Found {
            records: vec![],
            end: End::End
        }
    );
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(
        lines.progress(),
        Progress {
            bytes: 0,
            records: 0,
            done: true,
            reach: 3
        }
    );
}
```

- [ ] **Step 6: Run the usage test**

Run:

```bash
cargo test -p bigjson-core --test usage_jsonl
```

It compiles, which proves that the calls fit together. Its tests wait for package 1a: that package removes the `#[ignore]` lines when it writes the bodies.

Expected:

```text
test an_empty_file_has_no_records ... ignored, package 1a
test find_records_before_the_index_exists ... ignored, package 1a
test go_on_when_the_file_grows ... ignored, package 1a
test index_and_go_to_a_number ... ignored, package 1a

test result: ok. 0 passed; 0 failed; 4 ignored
```

- [ ] **Step 7: Run all checks**

Run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The counts are the sums over all test programs. Expected:

```text
cargo fmt: no output
cargo clippy: Finished, no warning
cargo test: 40 passed, 10 ignored, 0 failed
```

- [ ] **Step 8: Commit**

```bash
git add crates/bigjson-core/src/container.rs crates/bigjson-core/src/jsonl.rs crates/bigjson-core/src/lib.rs crates/bigjson-core/tests/container.rs crates/bigjson-core/tests/usage_jsonl.rs
git commit -m "feat: add the container trait and the interface of jsonl"
```

### Task 9: Interface of `doc`

**Files:**
- Create: `crates/bigjson-core/src/doc.rs`
- Modify: `crates/bigjson-core/src/lib.rs` (the whole file is replaced)
- Test: `crates/bigjson-core/tests/usage_doc.rs`

**Interfaces:**
- Consumes: `container::{Container, Record}`, `path::{ContainerPath, PathStep}`, `scan::{OneLine, Validity}`, `source::ReadAt`, `cancel::Cancel`, `error::Error`, `kind::{FileKind, ValueKind}`.
- Produces: 

  ```rust
  // bigjson_core::doc
  pub fn detect_kind(
      bytes: &dyn ReadAt,
      start: u64,
      path: &Path,
      wanted: Option<FileKind>,
  ) -> Result<FileKind, Error>;
  pub struct Containers { /* private */ }
  impl Default for Containers {
      fn default() -> Self;
  }
  impl Containers {
      pub fn new() -> Self;
      pub fn document(
          &self,
          bytes: Arc<dyn ReadAt>,
          start: u64,
      ) -> Result<Arc<dyn Container>, Error>;
      pub fn open(
          &self,
          file: &dyn Container,
          path: &ContainerPath,
          cancel: &Cancel,
      ) -> Result<Arc<dyn Container>, Error>;
  }
  pub struct Drawn {
      pub key: Option<String>,
      pub bytes: Option<u64>,
      pub validity: Validity,
      pub line: OneLine,
  }
  pub fn draw(container: &dyn Container, record: &Record, whole: bool) -> Result<Drawn, Error>;
  pub struct Opened {
      pub validity: Validity,
      pub bytes: u64,
      pub content: Content,
  }
  pub enum Content {
      Text(String),
      Outline(Outline),
      Beginning(String),
  }
  pub struct Outline {
      pub parts: Vec<OutlinePart>,
      pub cut: bool,
  }
  pub enum OutlinePart {
      Text(String),
      Stub(Stub),
  }
  pub struct Stub {
      pub path: Vec<PathStep>,
      pub kind: ValueKind,
      pub bytes: u64,
      pub children: u64,
  }
  pub fn read_value(
      container: &dyn Container,
      record: &Record,
      path: &[PathStep],
      full: bool,
      cancel: &Cancel,
  ) -> Result<Opened, Error>;
  ```

- [ ] **Step 1: Write the module**

This step only declares interfaces, so there is no failing test to see first. 

**File: `crates/bigjson-core/src/doc.rs`**

```rust
//! JSON values inside a file, of any size: the kind of a file, containers
//! inside a document or a record, and the text of records.
//!
//! A value here can be larger than memory. It is read in pieces.
//!
//! Design spec: section 5 ("Container path"), section 6 ("Encoding and kind",
//! "Single JSON document", "How much of a record is sent", "Broken records").

use std::path::Path;
use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::{Container, Record};
use crate::error::Error;
use crate::kind::{FileKind, ValueKind};
use crate::path::{ContainerPath, PathStep};
use crate::scan::{OneLine, Validity};
use crate::source::ReadAt;

/// Decides how a file is read (design spec, section 6, "Encoding and kind",
/// steps 3 to 5). `start` is what
/// [`first_record_offset`](crate::source::first_record_offset) gives, `path` is
/// used for its extension only, and `wanted` is `--as` or the user's choice.
///
/// The first rule that fits decides:
///
/// 1. `wanted`, if given.
/// 2. No byte from `start` on: JSONL.
/// 3. The first line, without its line end, is one valid JSON value, and
///    something other than white space follows after the line end: JSONL. Only
///    the first [`KIND_PROBE_BYTES`](crate::limits::KIND_PROBE_BYTES) from
///    `start` on are read. When they hold no line end, or only white space after
///    it, this rule does not fit.
/// 4. The extension `.jsonl` or `.ndjson`, in any case: JSONL.
/// 5. Anything else: a document.
///
/// # Errors
///
/// [`Error::Changed`] and [`Error::Read`].
pub fn detect_kind(
    bytes: &dyn ReadAt,
    start: u64,
    path: &Path,
    wanted: Option<FileKind>,
) -> Result<FileKind, Error> {
    let _ = (bytes, start, path, wanted);
    todo!("package 1b")
}

/// The containers inside the JSON values of one open file, of either kind. The
/// server keeps one for each open file; all tabs share it.
///
/// It keeps the index of a nested container that was found on the way (larger
/// than [`NESTED_INDEX_ABOVE_BYTES`](crate::limits::NESTED_INDEX_ABOVE_BYTES)),
/// so opening that one reads nothing again. It does not keep other containers
/// alive: a container closes when its last [`Arc`] is dropped. As long as it is
/// open, opening it again gives the same one.
pub struct Containers {
    _private: (),
}

impl Default for Containers {
    fn default() -> Self {
        Self::new()
    }
}

impl Containers {
    /// For a file that was just opened.
    #[must_use]
    pub fn new() -> Self {
        todo!("package 1b")
    }

    /// The root value of a document, from offset `start` on, as a container.
    /// Nothing is indexed yet.
    ///
    /// Its records are the items of an array or the members of an object. Any
    /// other value is a list with that value as its only record. When there is
    /// no value, or none that starts like one, the container is a list without
    /// records, and its [`syntax_error`](Container::syntax_error) is known when
    /// [`index`](Container::index) has run. Text after the root value is a
    /// syntax error too, and all records stand before it.
    ///
    /// Bytes inside a string that are not UTF-8 are no syntax error: they break
    /// the record they are in, and the container goes on after it. Outside
    /// strings they are one.
    ///
    /// # Errors
    ///
    /// [`Error::Changed`] and [`Error::Read`].
    pub fn document(
        &self,
        bytes: Arc<dyn ReadAt>,
        start: u64,
    ) -> Result<Arc<dyn Container>, Error> {
        let _ = (bytes, start);
        todo!("package 1b")
    }

    /// Opens the container at `path`: zoom. `file` is the container of the
    /// file itself, a [`Lines`](crate::jsonl::Lines) or the result of
    /// [`document`](Self::document).
    ///
    /// The caller then runs [`index`](Container::index) on it, as for a file.
    /// Its records have exact numbers, because it is indexed from its start. An
    /// empty array or object is a container without records.
    ///
    /// [`PathStep::Key`] says which member counts when a name occurs twice.
    ///
    /// # Errors
    ///
    /// [`Error::BadId`] when no record of `file` starts at the offset in `path`.
    /// In a document that is still being indexed this includes an offset that
    /// the index has not reached; the user cannot have seen that record.
    /// [`Error::ContainerGone`] when the steps lead to nothing or to a value
    /// that is neither an array nor an object, when the value cannot be read
    /// because the record is broken before it, and when `path` is
    /// [`ContainerPath::File`]. [`Error::Cancelled`], [`Error::Changed`] and
    /// [`Error::Read`] as in [`Container::records`].
    pub fn open(
        &self,
        file: &dyn Container,
        path: &ContainerPath,
        cancel: &Cancel,
    ) -> Result<Arc<dyn Container>, Error> {
        let _ = (file, path, cancel);
        todo!("package 1b")
    }
}

/// A record as a row of a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    /// The name of the member as text, in an object container. A name above
    /// [`ONE_LINE_MAX_BYTES`](crate::limits::ONE_LINE_MAX_BYTES) is cut there
    /// and ends with `…`. Bytes that are not UTF-8 are `�`.
    pub key: Option<String>,
    /// Size of the record's text, or `None` when its end is not known yet.
    pub bytes: Option<u64>,
    /// `Unchecked` for a record above
    /// [`DRAW_CHECK_MAX_BYTES`](crate::limits::DRAW_CHECK_MAX_BYTES) and for one
    /// whose end is not known.
    pub validity: Validity,
    /// The text, and whether it was cut.
    pub line: OneLine,
}

/// Reads a record that `container` gave and makes its row. At most
/// [`DRAW_CHECK_MAX_BYTES`](crate::limits::DRAW_CHECK_MAX_BYTES) of its text are
/// read, whatever its size.
///
/// With `whole` the text of a record up to
/// [`WHOLE_TEXT_MAX_BYTES`](crate::limits::WHOLE_TEXT_MAX_BYTES) is given as it
/// is written, line breaks and all, and `cut` is false; bytes that are not UTF-8
/// are `�`. A larger record gets its one-line text also with `whole`.
///
/// The one-line text is made with
/// [`Spacing::Keep`](crate::scan::Spacing::Keep) when the part that was read has
/// a fault other than [`Incomplete`](crate::scan::JsonFault::Incomplete) or
/// [`NotUtf8`](crate::scan::JsonFault::NotUtf8), otherwise with
/// [`Spacing::Remove`](crate::scan::Spacing::Remove). For a record that was read
/// only in part, `cut` is true.
///
/// The caller adds up the lengths of the texts, and ends its window at
/// [`WINDOW_MAX_TEXT_BYTES`](crate::limits::WINDOW_MAX_TEXT_BYTES).
///
/// # Errors
///
/// [`Error::Changed`] and [`Error::Read`]. A broken record is not an error.
pub fn draw(container: &dyn Container, record: &Record, whole: bool) -> Result<Drawn, Error> {
    let _ = (container, record, whole);
    todo!("package 1b")
}

/// A record or a value that was opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    /// Whether the whole record, not only the value, is valid JSON. Never
    /// `Unchecked`.
    pub validity: Validity,
    /// Size of the record's text in the file, or of the value at `path`. It can
    /// differ from the length of the text in `content`, where bytes that are not
    /// UTF-8 are `�`.
    pub bytes: u64,
    /// What to show.
    pub content: Content,
}

/// What an opened record or value shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    /// The whole text as it is written. Bytes that are not UTF-8 are `�`.
    Text(String),
    /// Its parts, for an array or object above
    /// [`WHOLE_TEXT_MAX_BYTES`](crate::limits::WHOLE_TEXT_MAX_BYTES).
    Outline(Outline),
    /// Only its beginning, for a text value or a broken record above that size:
    /// they have no parts that could be opened one by one. These are the first
    /// [`BEGINNING_BYTES`](crate::limits::BEGINNING_BYTES) as they are written,
    /// cut between two characters. A string starts with its quote.
    Beginning(String),
}

/// A large value in parts: every value inside it that is larger than
/// [`STUB_ABOVE_BYTES`](crate::limits::STUB_ABOVE_BYTES) is a stub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outline {
    /// Texts and stubs in the order of the file. Joined, with each stub replaced
    /// by the text of its value, they are the text of the value as it is
    /// written. Two texts never stand side by side.
    pub parts: Vec<OutlinePart>,
    /// Whether the end is missing, because the texts reached
    /// [`OUTLINE_MAX_BYTES`](crate::limits::OUTLINE_MAX_BYTES). The last text
    /// then ends after a whole item or member, before its comma. Only the texts
    /// count towards the size, not the stubs.
    pub cut: bool,
}

/// A part of an [`Outline`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutlinePart {
    /// Text as it is written.
    Text(String),
    /// A closed stand-in for a large value.
    Stub(Stub),
}

/// A closed stand-in for a large value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stub {
    /// The steps from the record to the value, also when the outline is one of a
    /// value inside the record. When a name occurs twice in an object, the path
    /// leads to the member that [`PathStep::Key`] says, which can be another one
    /// than this stub stands for.
    pub path: Vec<PathStep>,
    /// Array, object or string.
    pub kind: ValueKind,
    /// Size of its text.
    pub bytes: u64,
    /// Number of items or members, 0 for a string. Members with the same name
    /// all count.
    pub children: u64,
}

/// Reads a record that `container` gave, or the value at `path` inside it. No
/// steps mean the record itself; in an object container that is the value of the
/// member. [`PathStep::Key`] says which member counts when a name occurs twice.
///
/// Without `full` the answer is meant for the screen: [`Content::Text`] up to
/// [`WHOLE_TEXT_MAX_BYTES`](crate::limits::WHOLE_TEXT_MAX_BYTES), otherwise
/// [`Content::Outline`] or [`Content::Beginning`]. With `full` it is meant for
/// copying: always [`Content::Text`], up to
/// [`COPY_MAX_BYTES`](crate::limits::COPY_MAX_BYTES).
///
/// The text of a record is its whole text, white space around the value
/// included. The text of a value inside it has none around it.
///
/// The whole record is read, also when its end is not known yet. That takes time
/// for a very large one.
///
/// # Errors
///
/// [`Error::BadId`] when `path` leads to nothing, also because the record is
/// broken. [`Error::TooLarge`] with `full` for a larger record or value.
/// [`Error::Cancelled`] soon after `cancel` is set. [`Error::Changed`] and
/// [`Error::Read`].
pub fn read_value(
    container: &dyn Container,
    record: &Record,
    path: &[PathStep],
    full: bool,
    cancel: &Cancel,
) -> Result<Opened, Error> {
    let _ = (container, record, path, full, cancel);
    todo!("package 1b")
}
```

**File: `crates/bigjson-core/src/lib.rs`**

```rust
//! Everything bigjson knows about files and records. No network, no async.
//!
//! Every function here blocks. The program calls them on threads of its own,
//! and stops a long one with a [`cancel::Cancel`]. Progress is asked for, never
//! reported.
//!
//! | Module | Does |
//! |---|---|
//! | [`limits`] | Holds every number of the design spec |
//! | [`span`], [`truth`], [`kind`], [`cancel`], [`record`], [`path`], [`error`] | The words that the other modules share |
//! | [`source`] | Reads bytes at an offset; takes and compares identities |
//! | [`scan`] | Scans JSON in memory |
//! | [`container`] | The trait for a list of records |
//! | [`jsonl`] | The lines of a JSONL file as records |
//! | [`doc`] | Containers inside JSON values; the text of records |

#![warn(missing_docs)]

pub mod cancel;
pub mod container;
pub mod doc;
pub mod error;
pub mod jsonl;
pub mod kind;
pub mod limits;
pub mod path;
pub mod record;
pub mod scan;
pub mod source;
pub mod span;
pub mod truth;
```

- [ ] **Step 2: Write the usage test**

**File: `crates/bigjson-core/tests/usage_doc.rs`**

```rust
//! How a caller uses `doc`: decide the kind of a file, open a document, zoom
//! into a container, draw rows, and open a record.

use std::path::Path;
use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Found, Place, Query, Record};
use bigjson_core::doc::{Containers, Content, OutlinePart, Stub, detect_kind, draw, read_value};
use bigjson_core::error::ErrorCode;
use bigjson_core::kind::{ContainerKind, FileKind, ValueKind};
use bigjson_core::limits::NESTED_INDEX_ABOVE_BYTES;
use bigjson_core::path::{ContainerPath, PathStep};
use bigjson_core::record::RecordNumber;
use bigjson_core::scan::{JsonFault, Validity};
use bigjson_core::span::Span;

/// `"v"` starts at 1 and `"orders"` at 9. The list is at 19, its items at 20, 31
/// and 41.
const DOCUMENT: &str = "{\"v\": 2,\n\"orders\": [{\"id\": 1}, {\"id\":2}, 7]}\n";

fn all(container: &dyn Container) -> Found {
    let query = Query {
        from: Place::Offset(0),
        direction: Direction::Forward,
        count: 100,
        inclusive: true,
    };
    container.records(&query, &Cancel::new()).expect("it reads")
}

fn document(text: &str) -> Arc<dyn Container> {
    let root = Containers::new()
        .document(Arc::new(text.as_bytes().to_vec()), 0)
        .expect("it opens");
    root.index(&Cancel::new()).expect("it reads");
    root
}

fn key(name: &str) -> PathStep {
    PathStep::Key(name.to_owned())
}

#[test]
#[ignore = "package 1b"]
fn decide_the_kind_of_a_file() {
    let kind = |text: &str, path: &str| {
        detect_kind(&text.as_bytes().to_vec(), 0, Path::new(path), None).expect("it reads")
    };
    assert_eq!(kind("{\"a\":1}\n{\"a\":2}\n", "a.json"), FileKind::Jsonl);
    assert_eq!(kind("{\"a\":1}\n", "a.json"), FileKind::Json);
    assert_eq!(kind("{\"a\":1}\n", "a.JSONL"), FileKind::Jsonl);
    assert_eq!(kind("broken\n{\"a\":2}\n", "a.ndjson"), FileKind::Jsonl);
    assert_eq!(kind("[\n1]", "a.txt"), FileKind::Json);
    assert_eq!(kind("", "a.json"), FileKind::Jsonl);
    let bytes = b"{\"a\":1}\n{\"a\":2}\n".to_vec();
    let wanted = detect_kind(&bytes, 0, Path::new("a.jsonl"), Some(FileKind::Json));
    assert_eq!(wanted.expect("it reads"), FileKind::Json);
}

#[test]
#[ignore = "package 1b"]
fn open_a_document_and_zoom() {
    let containers = Containers::new();
    let bytes = Arc::new(DOCUMENT.as_bytes().to_vec());
    let root = containers.document(bytes, 0).expect("it opens");
    assert_eq!(root.kind(), ContainerKind::Object);
    root.index(&Cancel::new()).expect("it reads");
    assert!(root.progress().done);
    assert_eq!(root.progress().records, 2);
    assert_eq!(root.extent().span, Span::new(0, 44));
    assert_eq!(root.syntax_error(), None);

    let members = all(&*root);
    assert_eq!(members.end, End::End);
    assert_eq!(
        members.records[1],
        Record {
            start: 9,
            number: RecordNumber::Exact(2),
            key: Some(Span::new(9, 17)),
            text_start: 19,
            text_end: Some(43),
        }
    );

    let path = ContainerPath::inside(members.records[1].id(), vec![]).expect("it is in the file");
    let orders = containers
        .open(&*root, &path, &Cancel::new())
        .expect("it opens");
    assert_eq!(orders.kind(), ContainerKind::List);
    orders.index(&Cancel::new()).expect("it reads");
    assert_eq!(orders.extent().span, Span::new(19, 43));
    let starts: Vec<_> = all(&*orders)
        .records
        .iter()
        .map(|record| record.start)
        .collect();
    assert_eq!(starts, [20, 31, 41]);

    let gone = |steps| {
        let path = ContainerPath::Inside { record: 9, steps };
        containers
            .open(&*root, &path, &Cancel::new())
            .err()
            .map(|error| error.code())
    };
    assert_eq!(gone(vec![PathStep::Position(0)]), None);
    assert_eq!(
        gone(vec![PathStep::Position(2)]),
        Some(ErrorCode::ContainerGone)
    );
    assert_eq!(gone(vec![key("x")]), Some(ErrorCode::ContainerGone));
    let path = ContainerPath::Inside {
        record: 2,
        steps: vec![],
    };
    let error = containers
        .open(&*root, &path, &Cancel::new())
        .err()
        .expect("no record at 2");
    assert_eq!(error.code(), ErrorCode::BadId);
}

#[test]
#[ignore = "package 1b"]
fn draw_rows() {
    let root = document(DOCUMENT);
    let orders = draw(&*root, &all(&*root).records[1], false).expect("it reads");
    assert_eq!(orders.key.as_deref(), Some("orders"));
    assert_eq!(orders.bytes, Some(24));
    assert_eq!(orders.validity, Validity::Valid);
    assert_eq!(orders.line.text, r#"[{"id":1},{"id":2},7]"#);
    assert!(!orders.line.cut);
    let whole = draw(&*root, &all(&*root).records[1], true).expect("it reads");
    assert_eq!(whole.line.text, r#"[{"id": 1}, {"id":2}, 7]"#);
}

#[test]
#[ignore = "package 1b"]
fn a_syntax_error_ends_the_document() {
    let root = document("[1, 2, x, 4]");
    let found = all(&*root);
    assert_eq!((found.records.len(), found.end), (2, End::End));
    let error = root.syntax_error().expect("there is one");
    assert_eq!(
        (error.error.fault, error.error.offset),
        (JsonFault::Unexpected, 7)
    );
    assert_eq!(error.context, "x, 4]");
}

#[test]
#[ignore = "package 1b"]
fn open_a_record_or_a_value_inside_it() {
    let root = document(DOCUMENT);
    let orders = all(&*root).records[1];
    let read = |path: &[PathStep]| read_value(&*root, &orders, path, false, &Cancel::new());
    let first = read(&[PathStep::Position(0)]).expect("it is there");
    assert_eq!(first.content, Content::Text("{\"id\": 1}".to_owned()));
    assert_eq!(first.validity, Validity::Valid);
    assert_eq!(first.bytes, 9);
    let error = read(&[PathStep::Position(9)]).expect_err("there is no such item");
    assert_eq!(error.code(), ErrorCode::BadId);
}

#[test]
#[ignore = "package 1b"]
fn open_a_large_record_in_parts() {
    // The string is above 1 MiB, so its record is an outline with one stub.
    let long = format!("\"{}\"", "x".repeat(2_000_000));
    let root = document(&format!("[{{\"a\": 1, \"b\": {long}}}]"));
    let record = all(&*root).records[0];
    let read = |path: &[PathStep], full| read_value(&*root, &record, path, full, &Cancel::new());

    let whole = read(&[], false).expect("it is there");
    // `{"a": 1, "b": ` and `}` around the string.
    assert_eq!(whole.bytes, 2_000_017);
    let Content::Outline(outline) = whole.content else {
        panic!("a large record is an outline")
    };
    assert!(!outline.cut);
    let stub = Stub {
        path: vec![key("b")],
        kind: ValueKind::String,
        bytes: 2_000_002,
        children: 0,
    };
    assert_eq!(
        outline.parts,
        [
            OutlinePart::Text("{\"a\": 1, \"b\": ".to_owned()),
            OutlinePart::Stub(stub),
            OutlinePart::Text("}".to_owned()),
        ]
    );

    let value = read(&[key("b")], false).expect("it is there");
    assert_eq!(value.bytes, 2_000_002);
    let Content::Beginning(text) = value.content else {
        panic!("a large text shows its beginning")
    };
    assert_eq!(text.len(), 4096);
    let copy = read(&[key("b")], true).expect("it is below 16 MiB").content;
    assert_eq!(copy, Content::Text(long));
}

#[test]
#[ignore = "package 1b"]
fn a_name_that_occurs_twice_depends_on_the_size_of_the_object() {
    let limit = usize::try_from(NESTED_INDEX_ABOVE_BYTES).expect("it fits in memory");
    for (size, expected) in [(limit, "[2]"), (limit + 1, "[1]")] {
        let (before, after) = (r#"{"n":[1],"x":""#, r#"","n":[2]}"#);
        let fill = "x".repeat(size - before.len() - after.len());
        let text = format!("{{\"a\":{before}{fill}{after}}}");
        let containers = Containers::new();
        let root = containers
            .document(Arc::new(text.into_bytes()), 0)
            .expect("it opens");
        let path = ContainerPath::Inside {
            record: 1,
            steps: vec![key("n")],
        };
        root.index(&Cancel::new()).expect("it reads");
        let record = all(&*root).records[0];
        assert_eq!(record.text().map(Span::len), Some(size as u64));

        let opened = containers
            .open(&*root, &path, &Cancel::new())
            .expect("it opens");
        let list = root
            .bytes()
            .read_span(opened.extent().span)
            .expect("it reads");
        assert_eq!(list, expected.as_bytes(), "zoom, {size} bytes");
        let value = read_value(&*root, &record, &[key("n")], false, &Cancel::new());
        let content = value.expect("it is there").content;
        assert_eq!(
            content,
            Content::Text(expected.to_owned()),
            "read, {size} bytes"
        );
    }
}

#[test]
#[ignore = "package 1b"]
fn the_size_of_an_opened_record_is_its_size_in_the_file() {
    let bytes = b"[{\"a\":\"\xff\"}, 2]".to_vec();
    let root = Containers::new()
        .document(Arc::new(bytes), 0)
        .expect("it opens");
    root.index(&Cancel::new()).expect("it reads");
    // A byte that is not UTF-8 breaks its record, not the document.
    assert_eq!(root.syntax_error(), None);
    let records = all(&*root).records;
    assert_eq!(records.len(), 2);

    let opened = read_value(&*root, &records[0], &[], false, &Cancel::new()).expect("it reads");
    assert!(matches!(opened.validity, Validity::Broken(_)));
    // The replacement character takes three bytes, the byte in the file is one.
    assert_eq!(
        opened.content,
        Content::Text("{\"a\":\"\u{fffd}\"}".to_owned())
    );
    assert_eq!(opened.bytes, 9);
}
```

- [ ] **Step 3: Run the usage test**

Run:

```bash
cargo test -p bigjson-core --test usage_doc
```

It compiles, which proves that the calls fit together. Its tests wait for package 1b: that package removes the `#[ignore]` lines when it writes the bodies.

Expected:

```text
test a_name_that_occurs_twice_depends_on_the_size_of_the_object ... ignored, package 1b
test a_syntax_error_ends_the_document ... ignored, package 1b
test decide_the_kind_of_a_file ... ignored, package 1b
test draw_rows ... ignored, package 1b
test open_a_document_and_zoom ... ignored, package 1b
test open_a_large_record_in_parts ... ignored, package 1b
test open_a_record_or_a_value_inside_it ... ignored, package 1b
test the_size_of_an_opened_record_is_its_size_in_the_file ... ignored, package 1b

test result: ok. 0 passed; 0 failed; 8 ignored
```

- [ ] **Step 4: Run all checks**

Run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The counts are the sums over all test programs. Expected:

```text
cargo fmt: no output
cargo clippy: Finished, no warning
cargo test: 40 passed, 18 ignored, 0 failed
```

- [ ] **Step 5: Commit**

```bash
git add crates/bigjson-core/src/doc.rs crates/bigjson-core/src/lib.rs crates/bigjson-core/tests/usage_doc.rs
git commit -m "feat: add the interface of doc"
```

### Task 10: Interfaces of `formats` and `profile`

**Files:**
- Create: `crates/bigjson-core/src/formats.rs`
- Create: `crates/bigjson-core/src/profile.rs`
- Modify: `crates/bigjson-core/src/lib.rs` (the whole file is replaced)
- Test: `crates/bigjson-core/tests/formats.rs`
- Test: `crates/bigjson-core/tests/usage_formats.rs`
- Test: `crates/bigjson-core/tests/usage_profile.rs`

**Interfaces:**
- Consumes: `container::Container`, `path::FieldPath`, `cancel::Cancel`, `error::Error`; the usage test also uses `doc::Containers`.
- Produces: 

  ```rust
  // bigjson_core::formats
  pub enum Format {
      Email,
      Uuid,
      DateTime,
      Date,
      Ipv4,
      Url,
      Int,
      Numeric,
  }
  impl Format {
      pub const ALL: [Self; 8] = [
          Self::Email,
          Self::Uuid,
          Self::DateTime,
          Self::Date,
          Self::Ipv4,
          Self::Url,
          Self::Int,
          Self::Numeric,
      ];
      pub fn name(self) -> &'static str;
      pub fn matches(self, text: &str) -> bool;
  }
  pub fn day_exists(year: u32, month: u32, day: u32) -> bool;
  ```
  ```rust
  // bigjson_core::profile
  pub struct Profile {
      pub sampled: u64,
      pub whole: bool,
      pub provisional: bool,
      pub fields: Vec<Field>,
      pub members: Option<Vec<Member>>,
  }
  pub struct Field {
      pub path: FieldPath,
      pub presence: f64,
      pub types: Vec<(SeenType, f64)>,
      pub values: Vec<SeenValue>,
      pub numbers: Option<Numbers>,
      pub format: Option<(Format, f64)>,
  }
  pub enum SeenType {
      String,
      Integer,
      Number,
      Boolean,
      Null,
      Array,
      Object,
  }
  pub struct SeenValue {
      pub value: Scalar,
      pub share: f64,
  }
  pub enum Scalar {
      Null,
      Boolean(bool),
      Number(String),
      String(String),
  }
  pub struct Numbers {
      pub minimum: String,
      pub median: String,
      pub p95: String,
      pub maximum: String,
  }
  pub struct Member {
      pub start: u64,
      pub name: String,
      pub seen: SeenType,
      pub children: Option<u64>,
  }
  pub fn profile(container: &dyn Container, cancel: &Cancel) -> Result<Profile, Error>;
  ```

- [ ] **Step 1: Write the failing test**

**File: `crates/bigjson-core/tests/formats.rs`**

```rust
//! The names of the formats.

use bigjson_core::formats::Format;

#[test]
fn formats_have_the_names_of_the_filter_language_in_its_order() {
    assert_eq!(
        Format::ALL.map(Format::name),
        [
            "email",
            "uuid",
            "date-time",
            "date",
            "ipv4",
            "url",
            "int",
            "numeric"
        ]
    );
}
```

- [ ] **Step 2: Run it and see it fail**

Run:

```bash
cargo test -p bigjson-core --test formats
```

Expected:

```text
error[E0432]: unresolved import `bigjson_core::formats`
```

- [ ] **Step 3: Write the two modules**

**File: `crates/bigjson-core/src/formats.rs`**

```rust
//! Tests on text such as "is this an email address". Conditions, the field
//! profile and Schema check all use these, so they never disagree (design spec,
//! section 9; Conditions reference, sections 6.2, 14.7 and 14.8).
//!
//! The kind `json` of the filter language is not here: it is
//! [`scan::validate`](crate::scan::validate).

/// A format that a text can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// `email`.
    Email,
    /// `uuid`: version and variant are not checked.
    Uuid,
    /// `date-time`: with seconds and a zone, on a day that exists.
    DateTime,
    /// `date`: a day that exists.
    Date,
    /// `ipv4`: four numbers without leading zeros.
    Ipv4,
    /// `url`.
    Url,
    /// `int`: digits with an optional sign.
    Int,
    /// `numeric`: a decimal number, also `.5` and `5.`.
    Numeric,
}

impl Format {
    /// All formats, in the order in which the filter language offers them.
    pub const ALL: [Self; 8] = [
        Self::Email,
        Self::Uuid,
        Self::DateTime,
        Self::Date,
        Self::Ipv4,
        Self::Url,
        Self::Int,
        Self::Numeric,
    ];

    /// The name in the filter language and, for the first five, in a JSON
    /// Schema.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Email => "email",
            Self::Uuid => "uuid",
            Self::DateTime => "date-time",
            Self::Date => "date",
            Self::Ipv4 => "ipv4",
            Self::Url => "url",
            Self::Int => "int",
            Self::Numeric => "numeric",
        }
    }

    /// Whether the whole of `text` has this format, by the expressions of the
    /// Conditions reference: section 6.2, with 14.7 for `date` and `date-time`
    /// and 14.8 for `ipv4`. `\d` means the ten ASCII digits, and "ignoring case"
    /// covers ASCII letters only. The empty text has no format.
    #[must_use]
    pub fn matches(self, text: &str) -> bool {
        let _ = text;
        todo!("package 1c")
    }
}

/// Whether the day exists in the Gregorian calendar, which is applied to all
/// years (Conditions reference, section 14.7). Months and days count from 1; 0
/// and numbers that are too large give `false`. The formats use it, and `cond`
/// uses it for date literals and for texts that are read as moments.
#[must_use]
pub fn day_exists(year: u32, month: u32, day: u32) -> bool {
    let _ = (year, month, day);
    todo!("package 1c")
}
```

**File: `crates/bigjson-core/src/profile.rs`**

```rust
//! The field profile: which fields the records of a container have, and what is
//! in them, seen in a sample (design spec, section 8, "Field profile and
//! suggestions" and "Object containers").
//!
//! The result is plain data. `cond` takes it for completions, and the server
//! sends it to the UI. Suggested conditions are added in phase 2, inferred
//! schemas in phase 4.

use crate::cancel::Cancel;
use crate::container::Container;
use crate::error::Error;
use crate::formats::Format;
use crate::path::FieldPath;

/// What a sample of a container shows. Shares are between 0 and 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    /// Records that were read, broken ones included.
    pub sampled: u64,
    /// Whether these are all records of the container. Then the shares are
    /// exact, otherwise the UI marks them with `≈`.
    pub whole: bool,
    /// Whether the container was not yet indexed far enough for the final
    /// sample. The caller takes the profile again when the index is complete.
    pub provisional: bool,
    /// The fields, depth first: each field before the fields inside it, and
    /// siblings in the order in which they were first seen.
    ///
    /// The items of an array are a field with [`FieldStep::Each`] at the end of
    /// its path. It is left out when fields inside the items were seen:
    /// `items[].price` is listed and `items[]` is not. The record itself is not
    /// listed.
    ///
    /// [`FieldStep::Each`]: crate::path::FieldStep::Each
    pub fields: Vec<Field>,
    /// The members of an object container, in the order of the file. `None` for
    /// a list, and for an object in which more than
    /// [`LISTED_MEMBERS_MAX`](crate::limits::LISTED_MEMBERS_MAX) members were
    /// found. While `provisional`, the members found so far.
    pub members: Option<Vec<Member>>,
}

/// One field of the records.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// Where it is. Its text form is what the filter and the UI show. In an
    /// object container the path starts at the value of the member.
    pub path: FieldPath,
    /// Share of the valid sampled records that have the field. For a field
    /// inside the items of an array: share of the objects around it that have
    /// it. 1 for the items themselves.
    pub presence: f64,
    /// The types seen, most frequent first, with the share of the field's values
    /// that have it. The shares add up to 1. Never empty. Whole numbers and
    /// other numbers are one type, [`SeenType::Number`], when both occur.
    pub types: Vec<(SeenType, f64)>,
    /// The most frequent values that are not arrays or objects, most frequent
    /// first, at most [`TOP_VALUES_MAX`](crate::limits::TOP_VALUES_MAX). On a
    /// tie, the one seen first. Empty when more than
    /// [`DISTINCT_VALUES_MAX`](crate::limits::DISTINCT_VALUES_MAX) different
    /// ones were seen, or a text above
    /// [`ONE_LINE_MAX_BYTES`](crate::limits::ONE_LINE_MAX_BYTES).
    pub values: Vec<SeenValue>,
    /// Statistics of the numbers, if there are any.
    pub numbers: Option<Numbers>,
    /// The format that fits most of the field's texts, if it fits a share of at
    /// least [`PROFILE_FORMAT_MIN_SHARE`](crate::limits::PROFILE_FORMAT_MIN_SHARE).
    /// Only `email`, `uuid`, `date-time`, `url` and `int` are tried; on a tie
    /// the first of them in this order.
    pub format: Option<(Format, f64)>,
}

/// The type of a value as the field list shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SeenType {
    /// Text.
    String,
    /// Only whole numbers, by the rule of the Conditions reference, section
    /// 14.3: `1.0` and `1e2` are whole.
    Integer,
    /// Numbers, not all of them whole.
    Number,
    /// `true` or `false`.
    Boolean,
    /// `null`.
    Null,
    /// A list of values.
    Array,
    /// Members with names.
    Object,
}

/// A value and how often it occurs.
#[derive(Clone, Debug, PartialEq)]
pub struct SeenValue {
    /// The value.
    pub value: Scalar,
    /// Share of the records that have this value in the field; inside the items
    /// of an array, share of the objects around the field. For the items
    /// themselves, share of the arrays, which can be above 1.
    pub share: f64,
}

/// A value that is neither an array nor an object.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Scalar {
    /// `null`.
    Null,
    /// `true` or `false`.
    Boolean(bool),
    /// A number as it is written in the file, so that no digit is lost. Equal
    /// numbers, such as `1` and `1.0`, count as one value, written as it was
    /// first seen.
    Number(String),
    /// A text, with its escapes decoded.
    String(String),
}

/// Statistics of the numbers of a field. Each is a number that occurs in the
/// sample, as it is written in the file.
///
/// The number at percentile `p` of `n` sorted numbers is the one at position
/// `floor(p * n)`, counted from 0, and at most `n - 1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Numbers {
    /// The smallest.
    pub minimum: String,
    /// The number at percentile 0.5.
    pub median: String,
    /// The number at percentile
    /// [`NUMBERS_PERCENTILE`](crate::limits::NUMBERS_PERCENTILE).
    pub p95: String,
    /// The largest.
    pub maximum: String,
}

/// A member of an object container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// The offset of the record, for jumping to it and zooming into it.
    pub start: u64,
    /// The name, with its escapes decoded.
    pub name: String,
    /// The type of the value.
    pub seen: SeenType,
    /// Number of items or members of the value. `None` when it has none because
    /// of its type, and when the index has not reached its end.
    pub children: Option<u64>,
}

/// Samples a container and describes its fields.
///
/// 1. **Under
///    [`SAMPLE_AFTER_INDEX_UNDER_BYTES`](crate::limits::SAMPLE_AFTER_INDEX_UNDER_BYTES):**
///    this calls [`Container::index`] first and so waits for it. With
///    [`SAMPLE_MAX_RECORDS`](crate::limits::SAMPLE_MAX_RECORDS) records or fewer
///    it then reads all of them, otherwise it samples evenly.
/// 2. **Larger, and [`Progress::reach`](crate::container::Progress::reach) is
///    the end of the container:** it samples evenly. This holds for a JSONL file
///    at once, and for a document when it is indexed.
/// 3. **Larger, and not indexed to the end:** it reads the first
///    [`SAMPLE_MAX_RECORDS`](crate::limits::SAMPLE_MAX_RECORDS) records, or as
///    many as are found so far. The profile is `provisional`.
///
/// An even sample has [`SAMPLE_PLACES`](crate::limits::SAMPLE_PLACES) places.
/// Place `i` starts at [`Extent::at`](crate::container::Extent::at) of
/// `i / SAMPLE_PLACES`. From there on it reads the records that start before the
/// next place, at most
/// [`SAMPLE_RECORDS_PER_PLACE`](crate::limits::SAMPLE_RECORDS_PER_PLACE), and
/// none that starts
/// [`SAMPLE_PLACE_MAX_BYTES`](crate::limits::SAMPLE_PLACE_MAX_BYTES) or more
/// after the first one of the place.
///
/// Broken records, records above
/// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES) and
/// records whose end is not known count in `sampled` and in nothing else. When a
/// name occurs twice in an object, the last member counts.
///
/// # Errors
///
/// [`Error::Cancelled`] soon after `cancel` is set, [`Error::Changed`] and
/// [`Error::Read`].
pub fn profile(container: &dyn Container, cancel: &Cancel) -> Result<Profile, Error> {
    let _ = (container, cancel);
    todo!("package 1c")
}
```

**File: `crates/bigjson-core/src/lib.rs`**

```rust
//! Everything bigjson knows about files and records. No network, no async.
//!
//! Every function here blocks. The program calls them on threads of its own,
//! and stops a long one with a [`cancel::Cancel`]. Progress is asked for, never
//! reported.
//!
//! | Module | Does |
//! |---|---|
//! | [`limits`] | Holds every number of the design spec |
//! | [`span`], [`truth`], [`kind`], [`cancel`], [`record`], [`path`], [`error`] | The words that the other modules share |
//! | [`source`] | Reads bytes at an offset; takes and compares identities |
//! | [`scan`] | Scans JSON in memory |
//! | [`container`] | The trait for a list of records |
//! | [`jsonl`] | The lines of a JSONL file as records |
//! | [`doc`] | Containers inside JSON values; the text of records |
//! | [`formats`] | Tests a text for a format, such as email |
//! | [`profile`] | Samples a container and describes its fields |

#![warn(missing_docs)]

pub mod cancel;
pub mod container;
pub mod doc;
pub mod error;
pub mod formats;
pub mod jsonl;
pub mod kind;
pub mod limits;
pub mod path;
pub mod profile;
pub mod record;
pub mod scan;
pub mod source;
pub mod span;
pub mod truth;
```

- [ ] **Step 4: Run the test and see it pass**

Run:

```bash
cargo test -p bigjson-core --test formats
```

Expected:

```text
test result: ok. 1 passed; 0 failed
```

- [ ] **Step 5: Write the usage tests**

**File: `crates/bigjson-core/tests/usage_formats.rs`**

```rust
//! How a caller uses `formats`.

use bigjson_core::formats::{Format, day_exists};

#[test]
#[ignore = "package 1c"]
fn test_a_text() {
    let fits = [
        (Format::Email, "ada@example.com"),
        (Format::Uuid, "00000000-0000-0000-0000-00000000000A"),
        (Format::DateTime, "2026-12-15T08:30:60Z"),
        (Format::Date, "2028-02-29"),
        (Format::Ipv4, "255.0.10.1"),
        (Format::Url, "https://example.com/a"),
        (Format::Int, "+05"),
        (Format::Numeric, ".5e3"),
    ];
    for (format, text) in fits {
        assert!(format.matches(text), "{} {text}", format.name());
        assert!(!format.matches(""), "{} and the empty text", format.name());
        assert!(
            !format.matches(&format!("{text}\n")),
            "the whole text must fit"
        );
    }
    let does_not_fit = [
        (Format::Email, "ada@example"),
        (Format::DateTime, "2026-12-15T08:30Z"),
        (Format::DateTime, "2026-12-15T08:30:00+24:00"),
        (Format::Date, "2026-02-29"),
        (Format::Ipv4, "01.2.3.4"),
        (Format::Int, "٣"),
    ];
    for (format, text) in does_not_fit {
        assert!(!format.matches(text), "{} {text}", format.name());
    }
}

#[test]
#[ignore = "package 1c"]
fn test_a_day() {
    assert!(day_exists(2000, 2, 29));
    assert!(!day_exists(1900, 2, 29));
    assert!(day_exists(2026, 12, 31));
    assert!(!day_exists(2026, 13, 1));
    assert!(!day_exists(2026, 4, 31));
    assert!(!day_exists(2026, 4, 0));
}
```

**File: `crates/bigjson-core/tests/usage_profile.rs`**

```rust
//! How a caller uses `profile`: take the profile of a list and of an object.

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::doc::Containers;
use bigjson_core::formats::Format;
use bigjson_core::profile::{
    Field, Member, Numbers, Profile, Scalar, SeenType, SeenValue, profile,
};

fn profile_of(text: &str) -> Profile {
    let bytes = Arc::new(text.as_bytes().to_vec());
    let root = Containers::new().document(bytes, 0).expect("it opens");
    profile(&*root, &Cancel::new()).expect("it reads")
}

fn field<'a>(profile: &'a Profile, path: &str) -> &'a Field {
    profile
        .fields
        .iter()
        .find(|field| field.path.to_string() == path)
        .expect("it is listed")
}

fn value(value: Scalar, share: f64) -> SeenValue {
    SeenValue { value, share }
}

#[test]
#[ignore = "package 1c"]
fn profile_a_list() {
    let profile = profile_of(
        r#"[
            {"level": "info", "ms": 10, "items": [{"id": 1}, {"id": 2, "x": null}]},
            {"level": "warn", "ms": 2.50, "items": []},
            {"level": "info", "ms": 30, "mail": "ada@example.com"},
            {"level": "info", "ms": 20}
        ]"#,
    );
    assert_eq!(
        (profile.sampled, profile.whole, profile.provisional),
        (4, true, false)
    );
    assert_eq!(profile.members, None);
    let paths: Vec<_> = profile
        .fields
        .iter()
        .map(|field| field.path.to_string())
        .collect();
    assert_eq!(
        paths,
        ["level", "ms", "items", "items[].id", "items[].x", "mail"]
    );

    let level = field(&profile, "level");
    assert_eq!(level.presence, 1.0);
    assert_eq!(level.types, [(SeenType::String, 1.0)]);
    let text = |text: &str| Scalar::String(text.to_owned());
    assert_eq!(
        level.values,
        [value(text("info"), 0.75), value(text("warn"), 0.25)]
    );
    assert_eq!((&level.numbers, level.format), (&None, None));

    let ms = field(&profile, "ms");
    assert_eq!(ms.types, [(SeenType::Number, 1.0)]);
    let expected = Numbers {
        minimum: "2.50".to_owned(),
        median: "20".to_owned(),
        p95: "30".to_owned(),
        maximum: "30".to_owned(),
    };
    assert_eq!(ms.numbers, Some(expected));

    // Inside an array the share is one of the objects around the field.
    assert_eq!(field(&profile, "items").presence, 0.5);
    assert_eq!(
        field(&profile, "items[].id").types,
        [(SeenType::Integer, 1.0)]
    );
    let x = field(&profile, "items[].x");
    assert_eq!(
        (x.presence, &x.values[..]),
        (0.5, &[value(Scalar::Null, 0.5)][..])
    );
    assert_eq!(field(&profile, "mail").format, Some((Format::Email, 1.0)));
}

#[test]
#[ignore = "package 1c"]
fn profile_an_object() {
    let profile = profile_of(r#"{"v": 2, "orders": [{"id": 1}, {"id": 2}]}"#);
    let member = |start, name: &str, seen, children| Member {
        start,
        name: name.to_owned(),
        seen,
        children,
    };
    assert_eq!(
        profile.members,
        Some(vec![
            member(1, "v", SeenType::Integer, None),
            member(9, "orders", SeenType::Array, Some(2)),
        ])
    );
    // The fields are those of the members' values: the items of `orders`.
    let paths: Vec<_> = profile
        .fields
        .iter()
        .map(|field| field.path.to_string())
        .collect();
    assert_eq!(paths, ["[].id"]);
}
```

- [ ] **Step 6: Run the usage test**

Run:

```bash
cargo test -p bigjson-core --test usage_formats
```

It compiles, which proves that the calls fit together. Its tests wait for package 1c: that package removes the `#[ignore]` lines when it writes the bodies.

Expected:

```text
test test_a_day ... ignored, package 1c
test test_a_text ... ignored, package 1c

test result: ok. 0 passed; 0 failed; 2 ignored
```

- [ ] **Step 7: Run the usage test**

Run:

```bash
cargo test -p bigjson-core --test usage_profile
```

It compiles, which proves that the calls fit together. Its tests wait for package 1c: that package removes the `#[ignore]` lines when it writes the bodies.

Expected:

```text
test profile_a_list ... ignored, package 1c
test profile_an_object ... ignored, package 1c

test result: ok. 0 passed; 0 failed; 2 ignored
```

- [ ] **Step 8: Run all checks**

Run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The counts are the sums over all test programs. Expected:

```text
cargo fmt: no output
cargo clippy: Finished, no warning
cargo test: 41 passed, 22 ignored, 0 failed
```

- [ ] **Step 9: Commit**

```bash
git add crates/bigjson-core/src/formats.rs crates/bigjson-core/src/profile.rs crates/bigjson-core/src/lib.rs crates/bigjson-core/tests/formats.rs crates/bigjson-core/tests/usage_formats.rs crates/bigjson-core/tests/usage_profile.rs
git commit -m "feat: add the interfaces of formats and profile"
```

### Task 11: Interface of `cond`

**Files:**
- Create: `crates/bigjson-core/src/cond.rs`
- Modify: `crates/bigjson-core/src/lib.rs` (the whole file is replaced)
- Test: `crates/bigjson-core/tests/usage_cond.rs`

**Interfaces:**
- Consumes: `error::ErrorCode`, `kind::ContainerKind`, `path::FieldPath`, `profile::Profile`, `truth::Truth`.
- Produces: 

  ```rust
  // bigjson_core::cond
  pub struct TextSpan {
      pub start: usize,
      pub end: usize,
  }
  pub enum ConditionError {
      Syntax {
          message: String,
          span: TextSpan,
      },
      Pattern {
          message: String,
          span: TextSpan,
      },
  }
  impl ConditionError {
      pub fn code(&self) -> ErrorCode;
      pub fn span(&self) -> TextSpan;
  }
  pub struct Condition { /* private */ }
  pub enum MetaField {
      Line,
      Bytes,
      Valid,
      Raw,
      Key,
  }
  pub struct Reads {
      pub fields: Vec<FieldPath>,
      pub meta: Vec<MetaField>,
  }
  pub enum Highlight {
      Text {
          text: String,
          ignore_case: bool,
      },
      Pattern {
          pattern: String,
          flags: String,
      },
  }
  pub struct Subject<'a> {
      pub content: Content<'a>,
      pub number: Option<u64>,
      pub key: Option<&'a str>,
  }
  pub enum Content<'a> {
      Text(&'a [u8]),
      TooLarge {
          bytes: u64,
      },
  }
  pub fn compile(text: &str) -> Result<Condition, ConditionError>;
  impl Condition {
      pub fn test(&self, subject: &Subject<'_>) -> Truth;
      pub fn reads(&self) -> &Reads;
      pub fn highlights(&self) -> &[Highlight];
  }
  pub struct Analysis {
      pub tokens: Vec<Token>,
      pub error: Option<ConditionError>,
      pub completions: Vec<Completion>,
  }
  pub struct Token {
      pub span: TextSpan,
      pub kind: TokenKind,
  }
  pub enum TokenKind {
      Field,
      Dot,
      Meta,
      Function,
      Keyword,
      Kind,
      Boolean,
      Null,
      String,
      Number,
      Date,
      Regex,
      Operator,
      Punctuation,
      Error,
  }
  pub struct Completion {
      pub label: String,
      pub kind: CompletionKind,
      pub detail: String,
      pub insert: String,
      pub replace: TextSpan,
  }
  pub enum CompletionKind {
      Field,
      Function,
      Record,
      Operator,
      Value,
      Type,
  }
  pub fn analyze(
      text: &str,
      cursor: usize,
      container: ContainerKind,
      profile: Option<&Profile>,
  ) -> Analysis;
  ```

- [ ] **Step 1: Write the module**

This step only declares interfaces, so there is no failing test to see first. 

**File: `crates/bigjson-core/src/cond.rs`**

```rust
//! Conditions, the filter language: compiling a condition, testing records with
//! it, and analysing its text for the editor.
//!
//! The Conditions reference
//! (`docs/superpowers/specs/2026-12-23-bigjson-conditions-reference.md`) defines
//! the language. Its section 14 wins over the others.

use crate::error::ErrorCode;
use crate::kind::ContainerKind;
use crate::path::FieldPath;
use crate::profile::Profile;
use crate::truth::Truth;

/// A part of the text of a condition, in UTF-16 units from its start, as
/// JavaScript counts. The column that the user sees is `start + 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextSpan {
    /// The first unit.
    pub start: usize,
    /// The one after the last. Equal to `start` when there is nothing to mark,
    /// at the end of the text.
    pub end: usize,
}

/// Why a condition does not compile: the first error by the rules of the
/// Conditions reference, section 12. The text of the error is its message,
/// worded as there.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ConditionError {
    /// The text is not a condition.
    #[error("{message}")]
    Syntax {
        /// The sentence for the user.
        message: String,
        /// What to underline.
        span: TextSpan,
    },
    /// A regular expression in it is refused: every message of the Conditions
    /// reference, section 14.5. `Missing closing "/"` is a `Syntax` error.
    #[error("{message}")]
    Pattern {
        /// The sentence for the user.
        message: String,
        /// The whole literal, with its flags.
        span: TextSpan,
    },
}

impl ConditionError {
    /// The code for the protocol: `filter` or `regex`.
    #[must_use]
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Syntax { .. } => ErrorCode::Filter,
            Self::Pattern { .. } => ErrorCode::Regex,
        }
    }

    /// What to underline.
    #[must_use]
    pub fn span(&self) -> TextSpan {
        match self {
            Self::Syntax { span, .. } | Self::Pattern { span, .. } => *span,
        }
    }
}

/// A compiled condition. Several threads can test records with it at once.
pub struct Condition {
    _private: (),
}

/// A field of the record itself, not of its content (Conditions reference,
/// section 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MetaField {
    /// `$line`.
    Line,
    /// `$bytes`.
    Bytes,
    /// `$valid`.
    Valid,
    /// `$raw`, and also every text search outside `any`, `all` and `count`.
    Raw,
    /// `$key`.
    Key,
}

/// What a condition looks at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reads {
    /// The fields, each once, in the order in which the text names them first.
    /// Inside `any`, `all` and `count` the path of the array and
    /// [`FieldStep::Each`](crate::path::FieldStep::Each) are put in front:
    /// `any(items, price > 1)` reads `items` and `items[].price`. `.` is the
    /// path without steps, or `items[]` inside such a call.
    ///
    /// When this is empty, no result depends on the fields of a record.
    pub fields: Vec<FieldPath>,
    /// The meta fields, each once, in the order of [`MetaField`].
    pub meta: Vec<MetaField>,
}

/// A text that the view marks in the records it shows (Conditions reference,
/// section 9, "Highlighting").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Highlight {
    /// A plain text.
    Text {
        /// The text, with its escapes decoded.
        text: String,
        /// Whether case is ignored: true for `icontains`.
        ignore_case: bool,
    },
    /// A regular expression.
    Pattern {
        /// What stands between the slashes, as it was typed.
        pattern: String,
        /// The flags, as they were typed.
        flags: String,
    },
}

/// A record to test.
#[derive(Clone, Copy, Debug)]
pub struct Subject<'a> {
    /// What the record says.
    pub content: Content<'a>,
    /// `$line`: its number, from 1. `None` when it has none, as an inserted
    /// record; `$line` is then missing. A caller that knows only an estimate
    /// must not test a condition that reads [`MetaField::Line`].
    pub number: Option<u64>,
    /// `$key`: the name of the member as text, in an object container. `None`
    /// in a list; `$key` is then missing.
    pub key: Option<&'a str>,
}

/// The content of a record to test.
#[derive(Clone, Copy, Debug)]
pub enum Content<'a> {
    /// The text of the record as it looks now: without its line end, and for a
    /// member only its value. It need not be valid JSON or UTF-8. `$bytes` is
    /// its length.
    Text(&'a [u8]),
    /// The record is above
    /// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES) and
    /// was not read. Every test is unknown except those on `$line`, `$bytes` and
    /// `$key` alone.
    TooLarge {
        /// `$bytes`: the size of its text.
        bytes: u64,
    },
}

/// Compiles a condition.
///
/// # Errors
///
/// The first error in the text. A text that is empty or only white space is an
/// error too: the caller treats it as "no filter" and does not call this.
pub fn compile(text: &str) -> Result<Condition, ConditionError> {
    let _ = text;
    todo!("package 2a")
}

impl Condition {
    /// Tests one record. It never fails: a test that cannot be answered is
    /// [`Truth::Unknown`], by the rules of the Conditions reference, section 11.
    ///
    /// The text is checked to be one valid JSON value, and the fields are picked
    /// out, in the same pass. A text that is not valid makes every test that
    /// reads a field unknown, and `$valid` false. The check is left out when the
    /// condition reads neither a field nor `$valid`.
    #[must_use]
    pub fn test(&self, subject: &Subject<'_>) -> Truth {
        let _ = subject;
        todo!("package 2a")
    }

    /// What the condition looks at.
    #[must_use]
    pub fn reads(&self) -> &Reads {
        todo!("package 2a")
    }

    /// The texts to mark in the view, in the order of the condition.
    #[must_use]
    pub fn highlights(&self) -> &[Highlight] {
        todo!("package 2a")
    }
}

/// What the editor needs to know about a text that is being typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Analysis {
    /// The tokens in the order of the text. They do not overlap. White space
    /// between them belongs to none.
    pub tokens: Vec<Token>,
    /// What [`compile`] would answer. `None` when the text compiles, and when it
    /// is empty or only white space.
    pub error: Option<ConditionError>,
    /// What can be put in at the cursor, best first.
    pub completions: Vec<Completion>,
}

/// A piece of the text with one colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    /// Where it is.
    pub span: TextSpan,
    /// What it is.
    pub kind: TokenKind,
}

/// Kinds of tokens, as the preview tells them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// A word that is a field name.
    Field,
    /// A `.` of a path.
    Dot,
    /// A name with `$`.
    Meta,
    /// The name of a function.
    Function,
    /// `and`, `or`, `not`, `in`, `is`, `contains` and the like, also written
    /// `&&`, `||` and `!`.
    Keyword,
    /// A word after `is` or `is not`, whether it is a known kind or not.
    Kind,
    /// `true` or `false`.
    Boolean,
    /// `null`.
    Null,
    /// A text in quotes, also as a part of a path.
    String,
    /// A number.
    Number,
    /// A date literal.
    Date,
    /// A regular expression with its flags.
    Regex,
    /// A comparison (`==`, `=`, `!=`, `>`, `>=`, `<`, `<=`) or an operator of
    /// arithmetic (`+`, `-`, `*`, `/`, `%`).
    Operator,
    /// `(`, `)`, `[`, `]`, `,`, and the `*` of `[*]`.
    Punctuation,
    /// A piece that cannot be read. Its span is that of the error.
    Error,
}

/// One offer of the completion (Conditions reference, section 13).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    /// What the list shows.
    pub label: String,
    /// What kind of thing it is.
    pub kind: CompletionKind,
    /// The note at the right. It may be empty.
    pub detail: String,
    /// The text to put in.
    pub insert: String,
    /// The part of the text that `insert` replaces. Empty at the cursor when
    /// nothing is replaced.
    pub replace: TextSpan,
}

/// Kinds of completions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompletionKind {
    /// `field`.
    Field,
    /// `function`.
    Function,
    /// `record`: a meta field.
    Record,
    /// `operator`, also `and` and `or`.
    Operator,
    /// `value`.
    Value,
    /// `type`: a word after `is`.
    Type,
}

/// Analyses a text for the editor. It never fails.
///
/// `cursor` is in UTF-16 units. Past the end it counts as the end, and between
/// the two halves of a character as the place before that character. Only the
/// text before it decides the completions; tokens and the error are those of the
/// whole text.
///
/// `container` decides whether `$key` is offered. Without a `profile`, no fields
/// and no values from the file are offered; everything else is.
///
/// Shares in `detail` are written with `≈`, except 100%, and except all shares of
/// a profile that is [`whole`](Profile::whole).
#[must_use]
pub fn analyze(
    text: &str,
    cursor: usize,
    container: ContainerKind,
    profile: Option<&Profile>,
) -> Analysis {
    let _ = (text, cursor, container, profile);
    todo!("package 2a")
}
```

**File: `crates/bigjson-core/src/lib.rs`**

```rust
//! Everything bigjson knows about files and records. No network, no async.
//!
//! Every function here blocks. The program calls them on threads of its own,
//! and stops a long one with a [`cancel::Cancel`]. Progress is asked for, never
//! reported.
//!
//! | Module | Does |
//! |---|---|
//! | [`limits`] | Holds every number of the design spec |
//! | [`span`], [`truth`], [`kind`], [`cancel`], [`record`], [`path`], [`error`] | The words that the other modules share |
//! | [`source`] | Reads bytes at an offset; takes and compares identities |
//! | [`scan`] | Scans JSON in memory |
//! | [`container`] | The trait for a list of records |
//! | [`jsonl`] | The lines of a JSONL file as records |
//! | [`doc`] | Containers inside JSON values; the text of records |
//! | [`formats`] | Tests a text for a format, such as email |
//! | [`profile`] | Samples a container and describes its fields |
//! | [`cond`] | The filter language |

#![warn(missing_docs)]

pub mod cancel;
pub mod cond;
pub mod container;
pub mod doc;
pub mod error;
pub mod formats;
pub mod jsonl;
pub mod kind;
pub mod limits;
pub mod path;
pub mod profile;
pub mod record;
pub mod scan;
pub mod source;
pub mod span;
pub mod truth;
```

- [ ] **Step 2: Write the usage test**

**File: `crates/bigjson-core/tests/usage_cond.rs`**

```rust
//! How a caller uses `cond`: compile a condition, test records with it, and
//! analyse a text while it is typed.

use bigjson_core::cond::{
    Completion, CompletionKind, Condition, Content, Highlight, MetaField, Reads, Subject, TextSpan,
    TokenKind, analyze, compile,
};
use bigjson_core::error::ErrorCode;
use bigjson_core::kind::ContainerKind;
use bigjson_core::path::{FieldPath, FieldStep};
use bigjson_core::profile::{Field, Profile, Scalar, SeenType, SeenValue};
use bigjson_core::truth::Truth;

fn condition(text: &str) -> Condition {
    compile(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

fn line(text: &str) -> Subject<'_> {
    Subject {
        content: Content::Text(text.as_bytes()),
        number: Some(1),
        key: None,
    }
}

fn key(name: &str) -> FieldStep {
    FieldStep::Key(name.to_owned())
}

fn span(start: usize, end: usize) -> TextSpan {
    TextSpan { start, end }
}

#[test]
#[ignore = "package 2a"]
fn test_records() {
    let errors = condition(r#"level == "error" or $valid == false"#);
    assert_eq!(errors.test(&line(r#"{"level":"error"}"#)), Truth::True);
    assert_eq!(errors.test(&line(r#"{"level":"info"}"#)), Truth::False);
    assert_eq!(
        errors.test(&line(r#"{"level":"#)),
        Truth::True,
        "a broken record"
    );

    let other = condition(r#"level != "error""#);
    assert_eq!(
        other.test(&line("{}")),
        Truth::True,
        "a missing field differs"
    );
    assert_eq!(
        other.test(&line("oops")),
        Truth::Unknown,
        "a broken record has no fields"
    );
}

#[test]
#[ignore = "package 2a"]
fn test_a_record_that_is_too_large() {
    let subject = Subject {
        content: Content::TooLarge { bytes: 70_000_000 },
        number: Some(7),
        key: None,
    };
    assert_eq!(
        condition("$bytes > 1000 and $line == 7").test(&subject),
        Truth::True
    );
    assert_eq!(condition("$valid == true").test(&subject), Truth::Unknown);
    assert_eq!(
        condition("level == 1 and $line == 8").test(&subject),
        Truth::False
    );
}

#[test]
#[ignore = "package 2a"]
fn test_a_member_and_an_inserted_record() {
    let member = Subject {
        key: Some("user_7"),
        ..line("{\"age\":3}")
    };
    assert_eq!(
        condition(r#"$key startswith "user_" and age == 3"#).test(&member),
        Truth::True
    );
    assert_eq!(
        condition(r#"$key != "a""#).test(&line("{}")),
        Truth::True,
        "missing in a list"
    );
    let inserted = Subject {
        number: None,
        ..line("{}")
    };
    assert_eq!(condition("$line > 0").test(&inserted), Truth::False);
    assert_eq!(condition("$line != 5").test(&inserted), Truth::True);
}

#[test]
#[ignore = "package 2a"]
fn say_what_a_condition_reads() {
    let filter = condition(
        r#"any(items, price > 1) and "late" and user.name icontains "ada" and $line > 5"#,
    );
    assert_eq!(
        filter.reads(),
        &Reads {
            fields: vec![
                FieldPath(vec![key("items")]),
                FieldPath(vec![key("items"), FieldStep::Each, key("price")]),
                FieldPath(vec![key("user"), key("name")]),
            ],
            meta: vec![MetaField::Line, MetaField::Raw],
        }
    );
    let text = |text: &str, ignore_case| Highlight::Text {
        text: text.to_owned(),
        ignore_case,
    };
    assert_eq!(
        filter.highlights(),
        [text("late", false), text("ada", true)]
    );
}

#[test]
#[ignore = "package 2a"]
fn say_what_is_wrong() {
    // The first character takes two UTF-16 units, so `b` is unit 10.
    let error = compile(r#""😀" == a b"#)
        .err()
        .expect("it does not compile");
    assert_eq!(error.code(), ErrorCode::Filter);
    assert_eq!(error.span(), span(10, 11));
    assert_eq!(error.to_string(), r#"Expected "and" or "or" before "b""#);

    let error = compile("a matches /(?=x)/")
        .err()
        .expect("it does not compile");
    assert_eq!(error.code(), ErrorCode::Regex);
    assert_eq!(error.span(), span(10, 17));
    assert_eq!(
        error.to_string(),
        "Look-around such as (?=…) is not supported"
    );
}

#[test]
#[ignore = "package 2a"]
fn analyse_a_text_while_it_is_typed() {
    let level = Field {
        path: FieldPath(vec![key("level")]),
        presence: 0.991,
        types: vec![(SeenType::String, 1.0)],
        values: vec![
            SeenValue {
                value: Scalar::String("info".to_owned()),
                share: 0.75,
            },
            SeenValue {
                value: Scalar::String("error".to_owned()),
                share: 0.031,
            },
        ],
        numbers: None,
        format: None,
    };
    let profile = Profile {
        sampled: 1000,
        fields: vec![level],
        ..Profile::default()
    };
    let ask = |text: &str| {
        analyze(
            text,
            text.encode_utf16().count(),
            ContainerKind::List,
            Some(&profile),
        )
    };

    let start = ask("lev");
    assert_eq!(start.error, None);
    assert_eq!(
        start.completions,
        [Completion {
            label: "level".to_owned(),
            kind: CompletionKind::Field,
            detail: "str · ≈99.1%".to_owned(),
            insert: "level ".to_owned(),
            replace: span(0, 3),
        }]
    );

    let value = ask("level == ");
    let kinds: Vec<_> = value
        .tokens
        .iter()
        .map(|token| (token.kind, token.span))
        .collect();
    assert_eq!(
        kinds,
        [
            (TokenKind::Field, span(0, 5)),
            (TokenKind::Operator, span(6, 8))
        ]
    );
    let error = value.error.expect("a value is needed");
    assert_eq!(
        (error.span(), error.to_string()),
        (span(8, 8), "Expected a value after \"==\"".to_owned())
    );
    let offers: Vec<_> = value
        .completions
        .iter()
        .map(|offer| (offer.insert.as_str(), offer.detail.as_str(), offer.replace))
        .collect();
    assert_eq!(
        offers,
        [
            ("\"info\"", "≈75%", span(9, 9)),
            ("\"error\"", "≈3.1%", span(9, 9))
        ]
    );

    let blank = ask("  ");
    assert_eq!((blank.tokens, blank.error), (vec![], None));
}
```

- [ ] **Step 3: Run the usage test**

Run:

```bash
cargo test -p bigjson-core --test usage_cond
```

It compiles, which proves that the calls fit together. Its tests wait for package 2a: that package removes the `#[ignore]` lines when it writes the bodies.

Expected:

```text
test analyse_a_text_while_it_is_typed ... ignored, package 2a
test say_what_a_condition_reads ... ignored, package 2a
test say_what_is_wrong ... ignored, package 2a
test test_a_member_and_an_inserted_record ... ignored, package 2a
test test_a_record_that_is_too_large ... ignored, package 2a
test test_records ... ignored, package 2a

test result: ok. 0 passed; 0 failed; 6 ignored
```

- [ ] **Step 4: Run all checks**

Run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The counts are the sums over all test programs. Expected:

```text
cargo fmt: no output
cargo clippy: Finished, no warning
cargo test: 41 passed, 28 ignored, 0 failed
```

- [ ] **Step 5: Commit**

```bash
git add crates/bigjson-core/src/cond.rs crates/bigjson-core/src/lib.rs crates/bigjson-core/tests/usage_cond.rs
git commit -m "feat: add the interface of cond"
```

### Task 12: Modules of later phases, and a check of all interfaces

**Files:**
- Create: `crates/bigjson-core/src/schema.rs`
- Create: `crates/bigjson-core/src/overlay.rs`
- Create: `crates/bigjson-core/src/pass.rs`
- Create: `crates/bigjson-core/src/save.rs`
- Modify: `crates/bigjson-core/src/lib.rs` (the whole file is replaced)
- Test: `crates/bigjson-core/tests/interfaces.rs`

**Interfaces:**
- Consumes: `cancel::Cancel`, `cond::Condition`, `container::Container`, `doc::Containers`, `error::Error`, `jsonl::Lines`, `profile::Profile`, `scan::Picker`, `source::{ReadAt, SourceFile}`.
- Produces: the empty modules `schema`, `overlay`, `pass` and `save`. Their interfaces are defined in the phases that their doc comments name. `lib.rs` is now complete.

- [ ] **Step 1: Write the four files**

They hold a doc comment only.

**File: `crates/bigjson-core/src/schema.rs`**

```rust
//! Schema check: compiles a JSON Schema and lists the violations of a record
//! (design spec, section 9). Its interface is defined in phase 4, package 4a.
```

**File: `crates/bigjson-core/src/overlay.rs`**

```rust
//! Pending changes, undo and redo, and frozen sets: a record as it looks now
//! (design spec, section 10). Its interface is defined in phase 3, package 3a.
```

**File: `crates/bigjson-core/src/pass.rs`**

```rust
//! The pass: tests every record of a container, chunk by chunk, and keeps which
//! records match, how many, and where they lie (design spec, section 8, "The
//! pass"). Its interface is defined in phase 2, package 2b.
```

**File: `crates/bigjson-core/src/save.rs`**

```rust
//! Writes files: export of the matching records, Save and Save as (design spec,
//! section 11). The interface of the export is defined in phase 2, package 2f,
//! the rest in phase 3, package 3b.
```

**File: `crates/bigjson-core/src/lib.rs`**

```rust
//! Everything bigjson knows about files and records. No network, no async.
//!
//! Every function here blocks. The program calls them on threads of its own,
//! and stops a long one with a [`cancel::Cancel`]. Progress is asked for, never
//! reported.
//!
//! | Module | Does |
//! |---|---|
//! | [`limits`] | Holds every number of the design spec |
//! | [`span`], [`truth`], [`kind`], [`cancel`], [`record`], [`path`], [`error`] | The words that the other modules share |
//! | [`source`] | Reads bytes at an offset; takes and compares identities |
//! | [`scan`] | Scans JSON in memory |
//! | [`container`] | The trait for a list of records |
//! | [`jsonl`] | The lines of a JSONL file as records |
//! | [`doc`] | Containers inside JSON values; the text of records |
//! | [`formats`] | Tests a text for a format, such as email |
//! | [`profile`] | Samples a container and describes its fields |
//! | [`cond`] | The filter language |
//! | [`schema`], [`overlay`], [`pass`], [`save`] | Defined in later phases |

#![warn(missing_docs)]

pub mod cancel;
pub mod cond;
pub mod container;
pub mod doc;
pub mod error;
pub mod formats;
pub mod jsonl;
pub mod kind;
pub mod limits;
pub mod overlay;
pub mod pass;
pub mod path;
pub mod profile;
pub mod record;
pub mod save;
pub mod scan;
pub mod schema;
pub mod source;
pub mod span;
pub mod truth;
```

- [ ] **Step 2: Write the test**

It guards what already holds, so it passes at once. It fails to compile when a later package breaks it.

**File: `crates/bigjson-core/tests/interfaces.rs`**

```rust
//! What every implementation behind the interfaces must keep.
//!
//! The compiler checks this file. It does not compile when a type that threads
//! share stops being shareable, or when a type no longer implements its trait.

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::Condition;
use bigjson_core::container::Container;
use bigjson_core::doc::Containers;
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::profile::Profile;
use bigjson_core::scan::Picker;
use bigjson_core::source::{ReadAt, SourceFile};

#[test]
fn what_threads_share_can_be_shared() {
    fn shared<T: Send + Sync + 'static + ?Sized>() {}
    shared::<Cancel>();
    shared::<Condition>();
    shared::<Containers>();
    shared::<Error>();
    shared::<Lines>();
    shared::<Picker>();
    shared::<Profile>();
    shared::<SourceFile>();
    shared::<dyn Container>();
    shared::<dyn ReadAt>();
}

#[test]
fn files_and_lines_implement_their_traits() {
    fn source<T: ReadAt>() {}
    fn container<T: Container>() {}
    source::<SourceFile>();
    source::<Vec<u8>>();
    container::<Lines>();
}
```

- [ ] **Step 3: Run the test**

Run:

```bash
cargo test -p bigjson-core --test interfaces
```

Expected:

```text
test files_and_lines_implement_their_traits ... ok
test what_threads_share_can_be_shared ... ok
```

- [ ] **Step 4: Build the documentation**

Run:

```bash
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

All links between the modules lead somewhere only now, so this runs here for the first time. A broken link or a missing comment is an error.

Expected:

```text
Finished `dev` profile [unoptimized + debuginfo]
```

- [ ] **Step 5: Run all checks**

Run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The counts are the sums over all test programs. Expected:

```text
cargo fmt: no output
cargo clippy: Finished, no warning
cargo test: 43 passed, 28 ignored, 0 failed
```

- [ ] **Step 6: Commit**

```bash
git add crates/bigjson-core/src/schema.rs crates/bigjson-core/src/overlay.rs crates/bigjson-core/src/pass.rs crates/bigjson-core/src/save.rs crates/bigjson-core/src/lib.rs crates/bigjson-core/tests/interfaces.rs
git commit -m "feat: add the modules of later phases"
```

### Task 13: Cases of the filter language (package 0e)

**Files:**
- Create: `crates/bigjson-core/tests/conditions/cases.json`
- Test: `crates/bigjson-core/tests/conditions.rs`

**Interfaces:**
- Consumes: `docs/superpowers/specs/2026-12-23-bigjson-conditions-cases.json`, `serde_json`.
- Produces: `crates/bigjson-core/tests/conditions/cases.json`, an array of 319 objects with `condition`, `record`, `expect`, `note` and `preview`. Package 2a runs every case.

- [ ] **Step 1: Write the failing test**

**File: `crates/bigjson-core/tests/conditions.rs`**

```rust
//! The cases of the filter language (Conditions reference, section 17).
//!
//! The file is a copy of the one beside the reference. Package 2a adds the test
//! that runs every case through `cond`.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

fn here(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn cases() -> Vec<Value> {
    let text = fs::read_to_string(here("tests/conditions/cases.json")).expect("the file is there");
    serde_json::from_str(&text).expect("it is a JSON array")
}

#[test]
fn the_copy_is_the_same_as_the_original() {
    let copy = fs::read(here("tests/conditions/cases.json")).expect("the copy is there");
    let original = here("../../docs/superpowers/specs/2026-12-23-bigjson-conditions-cases.json");
    let original = fs::read(original).expect("the original is there");
    assert!(
        copy == original,
        "copy the file from docs/superpowers/specs/ again"
    );
}

#[test]
fn every_case_has_the_fields_of_the_reference() {
    let names = HashSet::from(["condition", "record", "expect", "note", "preview"]);
    for (at, case) in cases().iter().enumerate() {
        let case = case
            .as_object()
            .unwrap_or_else(|| panic!("case {at} is an object"));
        let found: HashSet<_> = case.keys().map(String::as_str).collect();
        assert_eq!(found, names, "case {at}");
        for name in ["condition", "record", "note"] {
            assert!(case[name].is_string(), "case {at}: {name} is a text");
        }
        assert!(
            case["preview"].is_boolean(),
            "case {at}: preview is true or false"
        );
        let expect = &case["expect"];
        assert!(
            expect.is_boolean() || expect == "error",
            "case {at}: expect is {expect}"
        );
    }
}

#[test]
fn the_number_of_cases_is_that_of_the_reference() {
    let mut counts = BTreeMap::new();
    for case in cases() {
        *counts
            .entry((case["expect"].to_string(), case["preview"] == true))
            .or_insert(0) += 1;
    }
    let expected = [
        (("\"error\"".to_owned(), false), 7),
        (("\"error\"".to_owned(), true), 36),
        (("false".to_owned(), false), 23),
        (("false".to_owned(), true), 89),
        (("true".to_owned(), false), 32),
        (("true".to_owned(), true), 132),
    ];
    assert_eq!(counts, BTreeMap::from(expected));
    assert_eq!(counts.values().sum::<i32>(), 319);
}
```

- [ ] **Step 2: Run it and see it fail**

Run:

```bash
cargo test -p bigjson-core --test conditions
```

Expected:

```text
test every_case_has_the_fields_of_the_reference ... FAILED
test the_copy_is_the_same_as_the_original ... FAILED
test the_number_of_cases_is_that_of_the_reference ... FAILED
```

- [ ] **Step 3: Copy the file**

```bash
mkdir -p crates/bigjson-core/tests/conditions
cp docs/superpowers/specs/2026-12-23-bigjson-conditions-cases.json crates/bigjson-core/tests/conditions/cases.json
```

- [ ] **Step 4: Run the test and see it pass**

Run:

```bash
cargo test -p bigjson-core --test conditions
```

Expected:

```text
test result: ok. 3 passed; 0 failed
```

- [ ] **Step 5: Run all checks**

Run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The counts are the sums over all test programs. Expected:

```text
cargo fmt: no output
cargo clippy: Finished, no warning
cargo test: 46 passed, 28 ignored, 0 failed
```

- [ ] **Step 6: Commit**

```bash
git add crates/bigjson-core/tests/conditions/cases.json crates/bigjson-core/tests/conditions.rs
git commit -m "test: add the cases of the filter language"
```

## Decisions made in this part

The points below are open in the design spec. Each is written into the doc comment of the item it concerns.

**Structure**

- The shared words are modules of their own: `span`, `truth`, `kind`, `cancel`, `record`, `path`, `error` and `container`. Reason: `source`, `scan`, `jsonl` and `doc` all need them, and none of these four may depend on all the others.
- `doc::detect_kind` holds steps 3 to 5 of opening a file, and `source::first_record_offset` steps 1 and 2. Reason: step 4 needs the JSON scanner, and `source` depends on `limits` only.
- `doc::draw` and `doc::read_value` make the text of records for both kinds of files, and the outline is in `doc`, not in `scan`. Reason: a record can be larger than memory, and `scan` works on bytes in memory.
- The kind `json` of the filter language is `scan::validate` and not a `Format`. Reason: `formats` depends on no other module.
- A limit that only the UI uses is in `limits` too. The performance targets of section 18 are not, because nothing in the code obeys them.

**Reading**

- A source never changes its size. A file that grew is opened again, and `Lines::grow` takes the new source. Reason: a window that is being read never sees two sizes, and it also works when another program replaced the file by a longer one.
- An empty file that gets content has grown. A file below 4 bytes whose new start is refused, or has a new byte-order mark, has changed.
- A zero byte among the first 4 bytes gives the message for UTF-16 or UTF-32 when the pattern fits, otherwise "This file is not text".
- `--as` wins over "an empty file is JSONL". A file with only a byte-order mark counts as empty.
- White space after the first line is looked at only within the first 64 MiB.
- The core gives the code `changed` when bytes of the file are missing, and `read_failed` when the system reports a read error. Reason: a disk that was unplugged is something the user can act on, while `internal` means a fault in the program.

**Containers**

- `Container::index` blocks, continues after a cancel, and may be called again. The caller chooses the thread and the rayon pool. An error comes back from the call, so no error is hidden in a progress snapshot.
- A question for a record number that is not indexed yet is answered with `Pending` at once. It does not block. Reason: the server decides how long to wait and can cancel.
- A number past the last record leads to the last record, and 0 to the first.
- An answer stops after 4 MiB of records (`CHUNK_BYTES`), so a window over very long lines stays fast.
- The end of a record is optional. In `{"orders": [ … ]}` the member `orders` can be shown and zoomed into while the index is still inside it.
- Closing a container means dropping its last `Arc`.
- When a name occurs twice in an object, a path leads to the last member, but in an object above 64 MiB to the first one. Reason: finding the last one there means reading the whole object before the zoom opens. The rule depends only on the bytes of the file, so a path always means the same value. No filter reads such an object, so a path and a filter never disagree. `path::PathStep::Key` states the rule.

**Text of records**

- A broken record keeps its white space in the one-line text, with line breaks as spaces. Reason: a line of a plain log would lose the spaces between its words.
- `Opened::bytes` is the size in the file, because the length of a text differs from it where bytes are not UTF-8.
- In a document, bytes in a string that are not UTF-8 break their record and do not end the container. Reason: the structure around them can still be read.
- A key above 4 KiB is cut and ends with `…`.
- A broken record above 1 MiB opens like a large text: its first 4 KiB and its size.
- An outline is cut after a whole item or member. Its limit counts the texts, not the stubs.
- The reasons for broken records are the seven texts of `scan::JsonFault`. The spec gives only "empty line".

**Profile and conditions**

- `Profile::provisional` tells the caller to take the profile again when the index is complete.
- Values and statistics of numbers keep the text of the file, so completion puts in the exact digits.
- A field with a text above 4 KiB lists no values. Reason: the profile stays small enough to send.
- `Reads` names the fields inside `any`, `all` and `count` from the record on: `items[].price`.
- `Condition::highlights` is part of the interface, because section 9 of the Conditions reference says that compiling returns these texts.
- "256 MB" in section 8 is read as 256,000,000 bytes, because the spec writes MiB where it means powers of 1,024.

**Left to the package that needs it**

- Package 2b adds to `Container` how a pass goes through the chunks and hands back an index that it made on the way, and to `Condition` the text that a record must hold to match. No package of phase 1 needs either.

## Checked

Run on the finished files, on macOS with Rust 1.96.0:

| Command | Result |
|---|---|
| `cargo fmt --all --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | no warnings |
| `cargo test --workspace` | 46 passed, 28 ignored, 0 failed |
| `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` | no warnings |

- The tasks were carried out in order in an empty copy. After every task the first three commands were clean, and the counts and failures quoted in the steps come from that run.
- That run started from `docs/superpowers/plans/locks/Cargo.lock`. `cmp` found no difference after the first build and none after the tests of the last task.
- The 22 usage tests of `source`, `jsonl`, `scan`, `doc`, `formats` and `profile` were also run against simple throwaway bodies, which keep everything in memory. All 22 passed. So their expected values are right and the interfaces can be implemented. The throwaway bodies are not part of this plan.
- The 6 usage tests of `cond` have not been run against an implementation. The expected tokens, errors, completions and highlights in them, and the results for the records in a list, were compared with the approved preview where it has the same rule. The rest (`$key`, records too large to test, inserted records, `Reads`, the message for look-around) follows the Conditions reference only.
- Not checked: Linux and Windows. `usage_source.rs` deletes a file while it is open, which on Windows depends on the shared handle that package 1a has to open.
- Not checked: that the interfaces are fast enough for the targets of section 18.
