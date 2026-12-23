# bigjson phase 2: Filter — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Release 0.2: the user filters files of any size with completion, errors and history, sees the count and where the matches are, uses suggestions, shows a match in context, and exports the matches.

**Architecture:** A new module of `bigjson-core`, `pass`, tests the records of a container chunk by chunk on threads that the server gives it, and answers windows, counts and exports from the tested chunks. `crates/bigjson` opens views with a filter on top of it and speaks the messages that phase 0 fixed, with five additions. `web/` gets the filter bar, the suggestion strip, the count, the marks and the export dialog of the approved preview; it is built against the demo server, which learns to filter.

**Tech Stack:** as in phase 1, with one new direct dependency, same-file 1.0.6, which is in the lock file already, and no new npm package. Rust 1.96.0 (edition 2024) with axum 0.8.9, tokio 1.55.0, rayon 1.12.0, regex 1.13.2, memchr 2.8.4, proptest 1.12.0, criterion 0.8.2. TypeScript 7.1.2, Vite 8.4.5, Vitest 5.1.2, happy-dom 21.0.4, Biome 2.6.12, @playwright/test 1.66.1. Node 24 in CI.

## Global Constraints

- Product and command: `bigjson`. Crates: `bigjson-core` (a library with no network and no async code) and `bigjson` (the program). `design/mockup/` holds the approved preview and is never changed.
- The design spec is the authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`. Where this plan and the spec disagree, stop and report it. Do not pick one silently. The one exception is the table "What the spec is to say afterwards": in the points that it names, this plan holds, although the spec still says something else. No package changes the spec.
- Rust: edition 2024, toolchain 1.96.0 as pinned in `rust-toolchain.toml`. `unsafe` code is forbidden by the workspace lints.
- Dependencies: only the crates declared in `[workspace.dependencies]` of the root `Cargo.toml`, at the versions written there. A task that needs another crate says so in its report before it adds one.
- `web/` needs Node 22.12 or later; CI uses Node 24. npm is the package manager. `Cargo.lock` and `web/package-lock.json` are committed.
- Every number that the spec fixes (a size, a count, a time) is a constant in `crates/bigjson-core/src/limits.rs`. No other Rust file repeats such a number. Phase 0 put all numbers of phase 2 there already, so no package changes that file. A limit that only protects the program and that the spec does not name is a private constant of its module, as `FIELDS_MAX` in `profile/fields.rs`.
- Before every commit that touches Rust, these pass: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Before every commit that touches `web/`, these pass, run in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.
- The files under `web/src/protocol/` are generated from the Rust protocol types with `cargo protocol-types` and are never edited by hand.
- Text files have LF line ends (`.gitattributes`). A test file whose exact bytes matter is written by its test, or lies in a folder named `fixtures`.
- No personal data in code, tests or documents: no person's name, no e-mail address outside `example.com`-style domains, no home folder path.
- Commits: one for each step that says "Commit". The message is one line in the imperative with a prefix (`feat:`, `fix:`, `test:`, `chore:`, `docs:`) and carries no attribution trailer of any tool.
- English only, in code, comments, messages and documents.

---

## How to read this plan

This plan holds no production code: code written before its neighbours compile is guesswork, and checking it here would mean building the product twice. Instead it fixes what crosses the border between two packages, and names every test with its input and its result.

- **You are one session with one package.** Read "Global Constraints", "Rules for every package", "Seams" and your own section. The other sections are for your neighbours.
- **First you write your own task list** (see "Rules for every package"), then you work through it test-first.
- **Your work ends with a pushed branch and a report.** You open no pull request. The coordinator (the session that started the packages) opens it, has it reviewed by a separate session on Opus, sends the findings back to you, and merges it with a merge commit.
- "Spec" is `docs/superpowers/specs/2026-12-23-bigjson-design.md`. "UI reference" and "Conditions reference" are the two documents beside it. "Phase 1 plan" is `docs/superpowers/plans/2026-12-23-bigjson-phase-1-viewer.md`; the task lists beside it, `…-phase-1-<id>-<name>.md`, say what each package of phase 1 decided and left open.
- "Decision:" marks a point that the spec leaves open and that this plan settles.

**Words of this plan**

| Word | Meaning |
|---|---|
| chunk | The piece of a container that is tested as one: for lines, the records that start in the same 4 MiB of the file (`CHUNK_BYTES`); inside a document, a run of whole index steps (64 records each) of at least 4 MiB |
| position | The place of a record in its chunk, from 0 |
| pass | The testing of all chunks of one container with one condition |
| wish | A chunk that a window, a search or an export waits for. Wishes go before all other chunks |
| kept result | A pass that no view uses any more and that is still in memory |

## Map

| Package | Files it owns | Needs on `main` | Model | Branch |
|---|---|---|---|---|
| **2s** Seams in Rust | `crates/bigjson/`: `src/protocol/`, `src/prefs.rs`, `tests/protocol/`, `tests/typescript/`, `tests/prefs.rs`; `web/src/protocol/`; core `src/container.rs`, `src/save.rs`, `src/profile.rs` (the types only); small additions listed in its section | phase 1 | Opus: every other package builds on these signatures | `claude/p2-2s-seams` |
| **2a-2** Engine: speed and limits | core: `src/scan.rs`, `src/scan/`, `src/cond.rs`, `src/cond/` (without `complete.rs`), `tests/usage_cond.rs`, `tests/cond_property.rs`, `tests/usage_scan.rs`, `tests/scan_property.rs`, `benches/cond.rs`, core `Cargo.toml` | phase 1 | Opus: a wrong shortcut loses records without a sign | `claude/p2-2a-2-engine` |
| **2b-1** The pass | core: `src/pass.rs`, `src/pass/`, `src/container.rs`, `src/jsonl.rs`, `src/jsonl/`, `src/doc.rs`, `src/doc/`, `src/lib.rs`, `tests/usage_pass.rs`, `tests/pass_property.rs`, `tests/pass_support/`, `tests/doc_property.rs`, `tests/container.rs`, `tests/interfaces.rs`, `benches/pass.rs`, core `Cargo.toml` | 2s, 2a-2 | Opus: many threads share its state | `claude/p2-2b-1-pass` |
| **2b-2** Server beside the pass | `crates/bigjson/`: `src/session/analyze.rs`, `src/files/{convert,hub,profiles,track,watch}.rs`, `src/server/{program,work}.rs`, `tests/requests.rs`, `tests/watch.rs`, new `tests/analyze.rs` | 2s, 2a-2 | Opus: events between threads and tabs | `claude/p2-2b-2-server` |
| **2c** Suggestions | core: `src/profile.rs`, `src/profile/`, `tests/usage_profile.rs`, `tests/profile_sample.rs` | 2s | Sonnet | `claude/p2-2c-suggestions` |
| **2f** Export writer and download | core: `src/save.rs`, `src/save/`, `src/error.rs`, `tests/errors.rs`, new `tests/usage_save.rs`; `crates/bigjson/`: `src/failure.rs`, `src/browse.rs`, `src/browse/access.rs`, `src/server.rs`, `src/server/http.rs`, new `src/server/download.rs`, `src/server/testing.rs` (one function), `tests/access.rs`, `tests/security.rs`, new `tests/download.rs` | 2s | Opus: it writes files and checks paths, a security boundary | `claude/p2-2f-export` |
| **2w** Tab state and demo server | `web/`: the files listed in its section, `src/session.ts`, `src/windows.ts`, `src/layout.ts` and `src/demo/` among them | 2s | Opus: the window cache under a filter decides whether scrolling feels right | `claude/p2-2w-tab-state` |
| **2b-3** Filtered views in the server | `crates/bigjson/`: `src/session/{requests,tab,windows,message}.rs`, `src/session/export.rs`, new `src/session/filter.rs`, `src/session.rs`, `src/files.rs`, `src/files/{hub,track,watch}.rs`, new `src/files/passes.rs`, `src/server.rs`, `src/server/{testing,work}.rs`, `tests/{windows,requests,watch,security}.rs`, new `tests/filter.rs`, `tests/export.rs`, `tests/support/`, `Cargo.toml` and the root `Cargo.toml` (`same-file` only) | 2b-1, 2b-2, 2f | Opus: passes, views and tabs end in every order | `claude/p2-2b-3-filtered-views` |
| **2d** Filter bar and strip | `web/`: `src/filterbar.ts`, `src/completion.ts`, `src/suggestbar.ts`, `src/sidebar.ts`, `src/help.ts`, `src/styles/filter.css`; `e2e/keys.spec.ts` (the list of keys) | 2w | Sonnet | `claude/p2-2d-filter-bar` |
| **2e** Count, marks, context, export dialog | `web/`: `src/statusbar.ts`, `src/scrollbar.ts`, `src/rowactions.ts`, `src/marks.ts`, new `src/markworker.ts`, `src/bulk.ts`, `src/dataview.ts`, `src/scroller.ts`, `src/render.ts`, `src/lines.ts`, `src/topbar.ts`, `src/styles/{data,layout,panels}.css` | 2w | Opus: the data view must keep its place while records come and go | `claude/p2-2e-count-and-marks` |
| **2g** Joining | `web/contract/`, `web/e2e/`, `.github/workflows/e2e.yml`, `README.md` | all of the above | Sonnet | `claude/p2-2g-joining` |

"Core" is `crates/bigjson-core/`. 2a, the conditions engine, is done: it was built alongside phase 1. In `web/`, a package owns the test file of each module it owns: `test/<module>.test.ts`.

```text
phase 1 on main
      |
      |  WAVE 1 (two sessions at the same time)
      +--> 2s    seams in Rust -----------------+
      +--> 2a-2  engine: speed and limits ------+
                                                |
            wave 1 is merged (2s first)         v
      +-----------------------------------------+
      |  WAVE 2 (five sessions at the same time)
      +--> 2b-1  the pass            (2s, 2a-2) +
      +--> 2b-2  server beside it    (2s, 2a-2) +
      +--> 2c    suggestions         (2s) ------+
      +--> 2f    export writer       (2s) ------+
      +--> 2w    tab state and demo  (2s) ------+
                                                |
            wave 2 is merged                    v
      +-----------------------------------------+
      |  WAVE 3 (three sessions at the same time)
      +--> 2b-3  filtered views  (2b-1, 2b-2, 2f)
      +--> 2d    filter bar and strip     (2w) -+
      +--> 2e    count, marks, export     (2w) -+
                                                |
            wave 3 is merged                    v
      +-----------------------------------------+
      |  WAVE 4
      +--> 2g    joining and acceptance
```

**Handovers.** Two packages of one wave never own the same file. These files change hands between waves:

| File | Wave 1 | Wave 2 | Wave 3 |
|---|---|---|---|
| core `src/container.rs`, `tests/interfaces.rs` | 2s | 2b-1 | |
| core `src/save.rs`, `src/error.rs`, `tests/errors.rs` | 2s | 2f | |
| core `src/profile.rs`, `src/profile/fields.rs`, `tests/usage_profile.rs` | 2s (types, listed lines) | 2c | |
| core `Cargo.toml` (`[[bench]]` only) | 2a-2 | 2b-1 | |
| `src/failure.rs` | 2s | 2f | |
| `src/session/analyze.rs`, `src/files/convert.rs` | 2s (stub, listed lines) | 2b-2 | |
| `src/files/{hub,track}.rs` | 2s (listed lines) | 2b-2 | 2b-3 |
| `src/files/watch.rs`, `src/server/work.rs`, `tests/{requests,watch}.rs` | | 2b-2 | 2b-3 |
| `src/server/program.rs` | 2s (`runtime()`) | 2b-2 | |
| `src/server/testing.rs` | 2s (`runtime`) | 2f | 2b-3 |
| `tests/support/server.rs` | 2s (`runtime`) | nobody | 2b-3 |
| `src/server.rs`, `tests/security.rs` | | 2f | 2b-3 |
| `src/session.rs`, `src/session/{requests,tab,windows,export}.rs` | 2s (listed lines, stub) | nobody | 2b-3 |
| `web/src/dataview.ts` | | 2w (`flash`) | 2e |
| `web/src/{filterbar,suggestbar}.ts`, `web/src/styles/filter.css` | | 2w (stubs) | 2d |
| `web/src/{bulk,marks}.ts` | | 2w (stubs) | 2e |

`web/e2e/keys.spec.ts` goes from 2d in wave 3 to 2g in wave 4.

**Between two waves**

- The coordinator merges the pull requests of a wave with a merge commit, each after its review. In wave 1 it merges 2s first; 2a-2 then takes in `main` by a rebase if git asks for it.
- After the last merge of a wave, the runs on `main` must pass on Linux, macOS and Windows before the next wave starts. Each pull request was tested on its own; this run is the first test of them together.
- If a run fails, the fault lies between two packages. The coordinator starts a repair session with a branch of its own, `claude/p2-repair-<n>`, and the next wave waits for it.
- After wave 2, `main` holds a page whose filter works in the demo but not against the program: the program still refuses a view with a spec. After wave 3 both work. No release is made from `main` in between.

## Rules for every package

**Start.** You start from `main`, at the commit that your brief names, on the branch of the map. You push only that branch. You never merge or rebase another session's branch into yours. If something that you need is not on `main`, stop and report it.

**First step, the same for all.**

- [ ] Write `docs/superpowers/plans/2026-12-23-bigjson-phase-2-<id>-<short name>.md`, with `<id>-<short name>` as in the branch name, for example `2026-12-23-bigjson-phase-2-2b-1-pass.md`. It holds your tasks in order, each with its tests by name, input and expected result, and the files it touches. It holds no production code.
- [ ] Add your answers to the points under "Decisions left to the package".
- [ ] Commit it: `docs: add the task list of package <id>`.
- [ ] Work through it test-first: write the test, see it fail, write the code, see it pass, commit.

**Commits.** The brief of your session says how the identity of the author and committer is set. You never change it otherwise, and you change no other git setting. Each message is one line with a prefix and says nothing about how or with what it was made.

**Tests.** A test named in this plan exists under exactly that name. You may add tests. If you think that a given test is wrong, stop and report it.

- **Tests decide by state, not by time.** A test never sleeps and then judges. It waits for the event, the answer or the state it needs, with a long limit, and then looks at what it got. That nothing happens is shown by something that must come after it: send a further request and see that its answer comes first. Two server tests of phase 1 failed in CI because they slept and then judged.
- **Every test must be able to fail.** See it fail before the code is there. A test of a rule that the code already keeps is tried once with the rule broken by hand; say so in your report.
- **A test with threads or servers fails, it never hangs.** Every wait has a limit (`PATIENCE` in `crates/bigjson/tests/support/`, 20 seconds; the same number in the core), after which the test ends with a message that says what it waited for.
- To hold a thread at a certain point, a test uses a gate: `testing::Gate` in the server, a `ReadAt` of its own that blocks in the core, `DemoOptions` in the page. It opens the gate also when it fails.
- A test of a speed is a benchmark and not a test: `cargo bench`, run by hand, its table in the report. A test may have a limit that only a wrong growth can pass, as `many_fields_are_compiled_quickly` has.
- A test of `crates/bigjson` writes the files that it needs itself, into a temporary folder. It never runs `cargo xtask gen` and never reads a file of `xtask`.
- `cargo test --workspace` passes without a web build. CI builds the page first and sets `BIGJSON_REQUIRE_PAGE`; the tests that need the page then fail when it is missing.

**Manifests and lock files.** Only 2b-3 adds a crate: `same-file = "1.0.6"` in `[workspace.dependencies]` of the root `Cargo.toml` and in `[dependencies]` of `crates/bigjson`. It is in `Cargo.lock` already, because `notify` needs it. No package adds an npm package. 2a-2 adds `[[bench]] name = "cond"` and 2b-1 `[[bench]] name = "pass"`, each with `harness = false`, to `crates/bigjson-core/Cargo.toml`. If a lock file has a conflict with `main`: rebase onto `main`, take the version of `main`, run `cargo check --workspace` or `npm install` in `web/`, and commit what the tool wrote.

**Limits.** A number of the spec comes from `bigjson_core::limits` in Rust. In `web/` it comes from the answer to `hello`, or, if `hello` does not have it, from `web/src/limits.ts`, which `limits.test.ts` compares with the Rust file.

**Threads.** A thread that compiles, analyses or tests conditions has a stack of `cond::STACK_BYTES`, also in a test that makes its own threads or its own runtime. The runtime of the server is made in one place, `runtime()` in `crates/bigjson/src/server/program.rs`; tests get it as `server::testing::runtime`, and `tests/support/server.rs` uses it. 2s makes this function, 2b-2 gives it the stack. The threads that `cargo test` itself makes have 2 MiB: that is enough, as `the_worst_nesting_fits_the_stack` shows. A thread that answers a tab never tests a record.

**Done.** Before the last push, run the checks of "Global Constraints" for what you touched. Your report says: what was built, every decision, what could not be checked, what you found in a file of another package, and the measured numbers if your section asks for them.

**You must not:** open a pull request, push to `main` or to another branch, merge, tag, release or publish; change a git setting, except the identity as your brief says; change anything in `docs/superpowers/specs/` or `design/mockup/`; edit a file under `web/src/protocol/` by hand; change a file that another package owns, unless your section says so; add a crate or an npm package, except the one under "Manifests and lock files". If a type of the protocol or a signature under "Seams" must change, stop and report it: several packages build on it.

## Seams

These are the interfaces between packages that phases 0 and 1 did not fix. Names, signatures and meanings are binding. Bodies, private fields and further private items are up to the package. If a signature cannot work, stop and report it.

What phase 0 fixed for filters stays as it is and is used now for the first time: `ViewSpec::Filter`, `ViewCount`, `Analyze` and `AnalyzeAnswer`, `Suggestion` and `SuggestionGroup`, `Export`, `ExportAnswer` and `ExportTarget`, the fields `checked` and `end` of a window, the codes `filter`, `regex`, `exists`, `write_failed`, `no_space` and `internal`; in the core `cond::{compile, analyze, Condition, Reads, Highlight, Subject, Content}` and the constants of `limits.rs`.

`protocol::X` is a type of `crates/bigjson/src/protocol/`. In TypeScript, types without an import come from `web/src/protocol/index.ts`.

### Protocol (written by 2s)

| Type | Change | Meaning |
|---|---|---|
| `View` | new `highlights: Vec<Highlight>`, left out when empty | The texts to mark in the records, in the order of the condition. This settles the first open point of the spec for phase 2 |
| `Highlight` | new type | see below |
| `ErrorReport` | new `span: Option<TextRange>`, left out when absent | Only with the codes `filter` and `regex`: what to underline, in UTF-16 units |
| `TextRange` | new type `{ start: u64, end: u64 }` | `end` is after the last unit |
| `IndexProgress` | new `size: Option<u64>`, left out when absent | The bytes of the container, as soon as its end is known, also before `done`. The page shows a percentage for a zoomed container with it |
| `ProfileGetAnswer` | new `partly: bool`, left out when false | Fields were left out because there are too many |
| `NumberStats` | new `estimated: bool`, left out when false | `median` and `p95` are estimates |
| `PrefsSet` | `History` is gone; new `HistoryUse(String)`, `HistoryStar(HistoryEntry)`, `HistoryClear(Empty)` | One step on the stored list instead of the whole list. This settles the second open point |

```rust
/// A text to mark in the records of a view (Conditions reference, section 9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum Highlight {
    /// `ignoreCase` is true for `icontains`.
    Text { text: String, ignore_case: bool },
    /// What stands between the slashes, and the flags, as typed.
    Pattern { pattern: String, flags: String },
}
```

On the wire: `{"key":"historyUse","value":"level == \"error\""}`, `{"key":"historyStar","value":{"text":"…","starred":true}}`, `{"key":"historyClear","value":{}}`. `Prefs.history` stays the whole list, newest first.

- `historyUse` puts the text in front. If it is there already, it moves and keeps its star. Then the oldest ones without a star are dropped until `FILTER_HISTORY_MAX` without a star are left.
  A text above 1 MiB is refused as a filter of that length is: `filter` and "This filter is too long". Nothing is stored.
- `historyStar` sets the star of a text that is in the list, without moving it. For a text that is not there it does nothing.
- `historyClear` drops every text without a star.
- The page asks for `prefs.get` each time it opens the history, so it sees what another tab added.

### Rules of the protocol that need no new type

| Point | Rule |
|---|---|
| `view.open` with a filter | Compiled first. An error answers with `filter` or `regex`, `message` without the column, and `span`; no view is made, and every other view of the tab stays. A text that is empty or only white space counts as `spec: null` |
| `spec` with `mode: "schema"` | Refused with `internal` and "This version of bigjson cannot do this yet.", as `not_yet()` does now |
| Records of a view with a spec | `from: {id}` may name a record that does not match: the search starts there. `bad_id` only when no record starts at that offset. `{fraction}` and `{number}` lead to a record of the container as without a spec, and the search starts at that record |
| `end` with a spec | An answer or event with no records has `end: "pending"` or `"end"`, never `null`, except for `count: 0`. `"pending"`: the search goes on. `"end"`: every record that way was tested. `null` only comes with records |
| A window that finds fewer than `count` | What is there is answered at once with `"pending"`; the rest follows as `view.records`, which end when `count` records were sent or the end is reached |
| Progress of a search | While nothing is found, `view.records` with no records and `end: "pending"` brings a new `checked`, at most `PROGRESS_EVENTS_PER_SECOND` |
| `checked` | The records that the pass tested since this search began and that lie in its direction. It never goes down in one search |
| `view.count` | The first one follows the answer to `view.open` at once, also when it says 0. Then at most `PROGRESS_EVENTS_PER_SECOND` for each view. The last one, with `done: true` or `cancelled: true`, is always sent. After the file grew, the events go on with `done: false` and end with `done: true` again |
| Stopping a count | `cancel` with `target` = the id of the `view.open`, also long after its answer. The view stays, and its windows still find records. `cancel` for a view without a spec, or one that is closed, does nothing |
| Starting a stopped count again | The page opens the view again. The chunks that are tested already are used |
| A fault in a pass | `error` with `view`, code `internal`, "Something went wrong while filtering". Windows of that view fail with the same. "Try again" opens the view again |
| The file changed in place or is gone | A pass that runs into it stops. `file.changed` says it to the user, as in phase 1; no second message |
| `export` | Works while the count runs, and also after it was stopped: it tests what is missing. With `path` and `--read-only`: `read_only`. `cancel` stops it and leaves no file |
| `total` | The number of records of the container, as soon as its index is done |

### What the spec is to say afterwards (waits for the owner's word)

No package makes these changes, and none waits for them: work by this plan. When the owner agrees, the coordinator puts them into a pull request of their own, each with its row in section 23.

| Section | Change |
|---|---|
| 4 | `roaring` leaves the list of intended crates. Passes run on threads of their own, as many as before, and not on a rayon pool. |
| 8, The pass | "The matches are a compressed bitmap" becomes: for each chunk either a list of positions, or one bit for each record, whichever is smaller |
| 12, Requests | `prefs.set`: the three history keys instead of `history`; `view.open`: `highlights?`; `profile.get`: `partly?`; a newer `analyze` of a tab ends the older ones with `cancelled`; the rules of the table above that the spec does not have yet |
| 12, Preferences | The history changes in steps: a used filter, a star, "Clear history" |
| 12, Events | `index.progress`: `size?`; `error`: `span?` |
| 8, Field profile and suggestions | The profile is taken again when a file has grown by a tenth, or had fewer than 1,000 records |
| 11, Save as and export | A record that spans several lines gets one line; an export of members writes their values; an export never replaces an open file |
| 19, Open points | The two rows of phase 2 leave the table |
| 20 | At most 100 regular expressions in one condition; at most 10,000 fields in the field list, and `partly` tells it; a filter text of at most 1 MiB, also in the history |

### Core: going through the chunks (`container`, written by 2s, bodies by 2b-1)

```rust
/// A piece of a container that a pass tests as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunk {
    /// Its place among the chunks, from 0.
    pub index: u64,
    /// The bytes in which its records start.
    pub span: Span,
    /// The number of its first record, when the index knows it.
    pub first: Option<u64>,
}

/// How many chunks there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunks {
    /// The chunks that can be asked for. For lines: all, indexed or not. Inside a
    /// document: those that the index has finished.
    pub known: u64,
    /// Whether no more will come, except when the file grows.
    pub complete: bool,
}

/// A record on its way through a pass.
#[derive(Clone, Debug)]
pub struct Walked<'a> {
    /// Its number is exact only when the chunk knows its first number.
    pub record: Record,
    /// Its place in the chunk, from 0.
    pub position: u32,
    /// The name of a member, with its escapes decoded.
    pub key: Option<Cow<'a, str>>,
    /// Its text. `None` above `TESTED_RECORD_MAX_BYTES`: it was not read.
    pub text: Option<&'a [u8]>,
}

/// What all walks of one program share.
#[derive(Clone, Copy, Debug)]
pub struct Walk<'a> {
    /// Asked at least once for every `CHUNK_BYTES` that are read.
    pub cancel: &'a Cancel,
    /// Held while a record above `TESTED_ALONE_ABOVE_BYTES` is in memory, so
    /// that there is only one of them at a time.
    pub alone: &'a Mutex<()>,
}

pub trait Container: Send + Sync {
    // … the methods of phase 0, unchanged, and:

    /// The chunks at this moment.
    fn chunks(&self) -> Chunks;
    /// One chunk. `None` when `index` is not below `chunks().known`.
    fn chunk(&self, index: u64) -> Option<Chunk>;
    /// The chunk whose span holds `offset`; an offset outside the container
    /// counts as its nearest end. `None` when that chunk is not known yet, and
    /// when there is none.
    fn chunk_at(&self, offset: u64) -> Option<u64>;
    /// Calls `each` for every record of the chunk, in file order, and returns how
    /// many there are. A chunk of lines that is not indexed yet is indexed on the
    /// way, from the same bytes, unless another thread is at it.
    ///
    /// # Errors
    ///
    /// Those of `each`, and `Cancelled`, `Changed` and `Read`.
    fn walk(
        &self,
        chunk: &Chunk,
        how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error>;
    /// The records at these positions of a chunk. `positions` go up.
    fn pick(&self, chunk: &Chunk, positions: &[u32], cancel: &Cancel) -> Result<Vec<Record>, Error>;
}
```

2s gives the five methods default bodies that say "no chunks" (`known: 0`, `complete: true`, `None`, `None`, `Ok(0)`, an empty list), and writes all five out in `Track` (`crates/bigjson/src/files/track.rs`), which forwards them, and in `HalfRead` (the tests in `crates/bigjson/src/session/windows.rs`). 2b-1 removes the default bodies, so that no container can forget them. It may not touch `crates/bigjson`, so none of the five may be missing there.

### Core: errors (`error`, 2s and 2f)

2s adds `Error::Fault`, "Something went wrong while filtering", with the code `Internal`. In the server, `Failure` (`crates/bigjson/src/failure.rs`) gets `pub span: Option<TextRange>`, which `Failure::new` leaves `None`, and `impl From<ConditionError> for Failure`, which fills it. 2f adds, each with its code before `ErrorCode::Internal`:

| Variant | Sentence | Code |
|---|---|---|
| `Exists { path: PathBuf }` | "{path} exists"; `path` holds only the last part | `exists` |
| `NoSpace { path: PathBuf }` | "There is not enough space for {path}" | `no_space` |
| `Write { path: PathBuf, reason: io::Error }` | "{path} cannot be written: {reason}" | `write_failed` |

### Core: the engine (`cond`, written by 2a-2)

```rust
/// The stack of a thread that compiles, analyses or tests conditions.
pub const STACK_BYTES: usize = 4 * 1024 * 1024;

/// The result of `Condition::test_within`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tested {
    pub truth: Truth,
    /// Whether the text is one valid JSON value. `None` when the condition did
    /// not need to know.
    pub valid: Option<bool>,
}

pub struct Reads {
    pub fields: Vec<FieldPath>,
    pub meta: Vec<MetaField>,
    /// `fields` was cut: the condition reads more than are listed.
    pub more: bool,
}

impl Condition {
    /// As `test`, and it can be stopped. `Error::Cancelled` soon after `cancel`
    /// is set, also inside a comparison of two arrays with each other.
    pub fn test_within(&self, subject: &Subject<'_>, cancel: &Cancel) -> Result<Tested, Error>;
    /// Whether a record with this text surely does not match, found without
    /// reading it as JSON. `false` says nothing. A text with a backslash always
    /// gives `false`.
    pub fn cannot_match(&self, text: &[u8]) -> bool;
}
```

`test`, `reads`, `highlights`, `compile` and `analyze` keep their signatures. `test` is `test_within` with a signal that is never set.

### Core: the pass (`pass`, written by 2b-1, used by 2b-3)

```rust
/// Called when `count`, `failure` or a waiting search may have a new answer. It
/// is called often, from any thread of the pass and without a lock held. It only
/// notes that there is something to ask, and returns at once.
pub type News = Arc<dyn Fn() + Send + Sync>;

/// What a pass asks about each record: a condition now, a schema check in
/// phase 4. The caller makes it; `pass` does not know what it looks for.
pub trait RecordTest: Send + Sync {
    /// Tests one record.
    ///
    /// # Errors
    ///
    /// `Cancelled`, soon after `cancel` is set. Any other error ends the pass.
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error>;
    /// Whether a record with this text surely does not match, found without
    /// reading it as JSON. `false` says nothing.
    fn cannot_match(&self, _text: &[u8]) -> bool {
        false
    }
    /// Whether the result depends on the number of the record. A chunk then
    /// waits until its first number is known. This is all that a pass has to
    /// know about what the test reads.
    fn needs_number(&self) -> bool;
}

/// A record to test.
#[derive(Clone, Copy, Debug)]
pub struct Candidate<'a> {
    /// `None` above `TESTED_RECORD_MAX_BYTES`: it was not read.
    pub text: Option<&'a [u8]>,
    /// The size of its text.
    pub bytes: u64,
    /// Its exact number. `None` when it is not known.
    pub number: Option<u64>,
    /// The name of a member, with its escapes decoded.
    pub key: Option<&'a str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub truth: Truth,
    /// Whether the text is one valid JSON value. `None` when the test did not
    /// need to know.
    pub valid: Option<bool>,
}

/// All passes of the program.
pub struct Passes { /* private */ }

impl Passes {
    pub fn new() -> Arc<Self>;
    /// Tests chunks until `stop` is called. The program calls it on threads of
    /// its own, each with the stack that its tests need.
    pub fn work(&self);
    /// Ends every `work`, soon and for good.
    pub fn stop(&self);
    /// Starts a pass, or goes on with one for the same container, `name` and
    /// `rev` that runs or was kept; `test` is then dropped. So two tests with
    /// the same name must give the same results. `focus` is the offset of the
    /// place on screen. `container` is the same `Arc` each time.
    pub fn open(
        self: &Arc<Self>,
        container: &Arc<dyn Container>,
        name: &str,
        test: Arc<dyn RecordTest>,
        rev: u64,
        focus: u64,
        news: News,
    ) -> Filtered;
    /// After `Lines::grow`: tests the last old chunk again and then the new ones.
    pub fn grown(&self, container: &Arc<dyn Container>);
    /// Drops what is kept of a container and ends its passes with
    /// `Error::Changed`.
    pub fn forget(&self, container: &Arc<dyn Container>);
    /// The bytes that the results of all passes take, those in use included.
    pub fn kept_bytes(&self) -> u64;
}

/// The hold of one view on a pass. When the last hold is dropped, the pass stops
/// and becomes a kept result.
pub struct Filtered { /* private */ }

impl Filtered {
    /// The user looks at this offset now: the chunks near it go first.
    pub fn focus(&self, offset: u64);
    /// This hold needs no count any more. The pass then tests only wishes, unless
    /// another hold still counts.
    pub fn stop_counting(&self);
    pub fn count(&self) -> Count;
    /// Why the pass ended early.
    pub fn failure(&self) -> Option<Error>;
    /// Looks for matching records from the record on that starts at or after
    /// `from` (`Forward`), or at or before it (`Backward`). `inclusive: false`
    /// leaves out a record that starts exactly there.
    pub fn search(&self, from: u64, direction: Direction, inclusive: bool) -> Search;
    /// All matches from the start of the container.
    pub fn in_order(&self) -> InOrder;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Count {
    pub matched: u64,
    pub checked: u64,
    pub total: Option<u64>,
    /// The part of the container's bytes that is done, from 0 to 1.
    pub share: f64,
    pub done: bool,
    /// Records above `TESTED_RECORD_MAX_BYTES` with an unknown result.
    pub too_large: u64,
    /// Matches that are broken records.
    pub broken: u64,
    /// The time in which the pass worked, without its pauses.
    pub elapsed: Duration,
    /// `DENSITY_PARTS` numbers. Their sum is `matched`.
    pub density: Vec<u64>,
}

/// A search. Its wish ends when it is dropped.
pub struct Search { /* private */ }

impl Search {
    /// The next matches, at most `most`, in file order. It tests nothing and does
    /// not wait: `End::Pending` when the next chunk that way is not tested yet,
    /// `End::More` when `most` were found, `End::End` when nothing is left.
    pub fn next(&mut self, most: usize, cancel: &Cancel) -> Result<Found, Error>;
    /// Records tested for this search so far.
    pub fn checked(&self) -> u64;
}

/// All matches in file order. It waits for the pass, and it asks for the chunks
/// that it needs.
pub struct InOrder { /* private */ }
impl save::Matching for InOrder { /* … */ }
```

`pass` names neither `cond` nor `schema` (spec, section 4). For a condition, 2b-3 writes the `RecordTest` in `src/session/filter.rs` of the server: it holds the compiled `Condition`, calls `test_within` and `cannot_match`, turns a `Candidate` without a text into `Content::TooLarge`, and needs the number when `Reads.meta` has `$line`. Its name is `filter:` and the text of the condition. Phase 4 hands in a schema check in the same way, under a name of its own.

`Passes`, `Filtered` and `dyn RecordTest` are `Send + Sync`; `Search` and `InOrder` are `Send`. 2b-1 adds them to `tests/interfaces.rs`.

"Progress is asked for, never reported" stays the rule of the core. `News` is its one exception and carries no number. **Decision:** without it the server would have to ask every view all the time.

### Core: the export (`save`, types by 2s, bodies by 2f)

```rust
/// Where an export gets its records from.
pub trait Matching {
    /// The next records in file order, at least one. `None` after the last.
    /// It may wait for them.
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exported {
    /// Records written.
    pub records: u64,
    /// Broken records left out of a JSON array. 0 for JSONL.
    pub skipped: u64,
}

/// Writes the records to `target`: first to a new file in the same folder, which
/// then takes the name. After an error the folder is as before.
///
/// # Errors
///
/// `Exists` when `target` exists and `overwrite` is false, found before anything
/// is written and again at the end; `NoSpace`, `Write`,
/// `Cancelled`, `Changed`, `Read`, and those of `matches`.
pub fn export(
    container: &dyn Container,
    matches: &mut dyn Matching,
    format: FileKind,
    target: &Path,
    overwrite: bool,
    cancel: &Cancel,
) -> Result<Exported, Error>;
```

### Core: suggestions (`profile`, types by 2s, bodies by 2c)

```rust
pub struct Profile {
    // … the fields of phase 1, and:
    /// Conditions worth trying, by group in the order of `SuggestionGroup`, and
    /// inside a group in the order of `fields`.
    pub suggestions: Vec<Suggestion>,
    /// Fields were left out: see "Limits" at `fields`.
    pub partly: bool,
}
pub struct Numbers {
    // … the fields of phase 1, and:
    /// `median` and `p95` come from a part of the numbers.
    pub estimated: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub group: SuggestionGroup,
    /// The condition. It always compiles.
    pub text: String,
    /// The share of the sampled records that match.
    pub share: f64,
    pub field: Option<FieldPath>,
}
/// In the order of display.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SuggestionGroup { Values, Missing, Types, Formats, Numbers, Empties, Broken, Large }
```

### Server (shared by 2s, 2b-2, 2f and 2b-3)

```rust
// session/analyze.rs — a stub by 2s that answers not_yet(), the body by 2b-2.
pub(super) async fn answer(context: &Context, request: Analyze) -> Result<(), Failure>;
// session/export.rs — a stub by 2s, the body by 2b-3.
pub(super) async fn answer(context: &Context, request: Export) -> Result<(), Failure>;

// browse/access.rs, by 2f.
impl Access {
    /// The full path of a file that is to be written: its folder is resolved as
    /// by `resolve`, and the last step is a plain name. If the file exists and is
    /// a link, the place where the link leads is checked too.
    pub fn resolve_new(&self, path: &Path) -> Result<PathBuf, Failure>;
}

// server/download.rs, by 2f. `App` gets the field `downloads: Downloads`.
pub(crate) struct Downloads { /* private */ }
impl Downloads {
    /// `folder` is made when it is first needed.
    pub fn new(folder: PathBuf) -> Self;
    /// A new path in the folder for a file that `save::export` writes.
    pub fn place(&self) -> Result<PathBuf, Failure>;
    /// Offers a finished file under a random id for `DOWNLOAD_LIFETIME`. `name`
    /// is what the browser calls it. The file is deleted after it was sent, or
    /// when the time is over.
    pub fn offer(&self, file: PathBuf, name: String) -> Result<String, Failure>;
}
```

### TypeScript: files and session (`files.ts`, `session.ts`, written by 2w)

```ts
// files.ts
/** The filter of the view on screen. */
export interface AppliedFilter {
  /** Trimmed. */
  readonly text: string;
  readonly highlights: readonly Highlight[];
}
/** Why the newest text was not applied. `start` and `end` are positions in that text. */
export interface Refused { readonly message: string; readonly start: number; readonly end: number }

export interface Place {
  // … the fields of phase 1, and:
  /** `null`: all records are shown. */
  readonly filter: AppliedFilter | null;
  /** What stands in the input. It stays with the container, as the anchor does. */
  readonly draft: string;
  /** The trimmed draft is not the applied filter. */
  readonly isDraft: boolean;
  /** Set by a refused `Enter`; `null` again as soon as the draft changes. */
  readonly refused: Refused | null;
  /** The newest count of the view. `null` without a filter and before the first one. */
  readonly count: ViewCount | null;
  /** The pass ended with a fault. */
  readonly isBroken: boolean;
  /** The part of the container that is indexed, 0 to 1. `null` while its size is not known. */
  readonly indexed: number | null;
}

// session.ts: `Topic` gets 'filter' (draft, applied, refused, broken), 'count' and 'history'.
class Session {
  // … the members of phase 1, and:
  /** Started with `--read-only`. */
  get readOnly(): boolean;
  get isStripFolded(): boolean;
  foldStrip(isFolded: boolean): void;
  /** What was typed. Nothing is applied. */
  draftFilter(text: string): void;
  /**
   * Applies a text; an empty one removes the filter. `true` when it was applied. A
   * refused text leaves the records and sets `refused`. An applied one goes into the
   * history. The top record stays on top, or the next one that matches, or else the
   * nearest before.
   */
  setFilter(text: string): Promise<boolean>;
  /** `setFilter`, or with `add` the applied filter `and` this text (see `combine`). */
  useCondition(text: string, add: boolean): Promise<boolean>;
  /** Removes the filter and keeps the record of this line where it is on the screen. */
  showInContext(line: LineRef): Promise<void>;
  stopCount(): void;
  /** Opens the view again, after a fault or a stopped count. */
  tryAgain(): void;
  /** For the text in the input. `null` when a newer call was made or it failed. */
  analyze(text: string, cursor: number): Promise<AnalyzeAnswer | null>;
  /** Asks the server each time. */
  history(): Promise<readonly HistoryEntry[]>;
  star(text: string, isStarred: boolean): Promise<void>;
  clearHistory(): Promise<void>;
  /** Rejects with a `RequestError`; an aborted `signal` stops the writing. */
  exportMatches(to: { format: FileKind; path?: string; overwrite?: boolean }, signal: AbortSignal): Promise<ExportAnswer>;
}

// `DataView` gets one method.
interface DataView {
  /** Marks a record for a moment (900 ms; without movement when the system asks for that). */
  flash(id: RecordId): void;
}
```

```ts
// client.ts, by 2w. `RequestError` gets `readonly span?: TextRange`.
interface Client {
  /** Like `request('view.open')`; `stopCount` works as long as the view is open. */
  openView(fields: Fields<'view.open'>): Promise<{ view: View; stopCount(): void }>;
}

// conditions.ts, by 2w. No DOM, no session.
/** `(a or b) and c`: a side with `or` or `||` outside quotes gets parentheses. An empty `applied` gives `text`. */
export function combine(applied: string, text: string): string;
/**
 * What "Filter by this" was called on: the JSON text of the value as it stands in the
 * file, so that no number is rounded; or a value that is not here as a whole; or a
 * record that is not valid JSON.
 */
export type Picked =
  | { is: 'text'; text: string }
  | { is: 'part'; kind: 'array' | 'object' | 'string'; children: number | null }
  | { is: 'broken' };
/** The conditions for "Filter by this", in the order in which they are offered. */
export function conditionsFor(picked: Picked, path: ValuePath): string[];

// windows.ts: the constructor gets a last parameter `isFiltered = false`.
```

### TypeScript: mounting, and who owns which part of the page

2w creates these modules as stubs that do nothing, calls them in `panels.ts`, and puts their elements into `layout.ts` with the ids of the preview. After its merge nobody edits `app.ts`, `layout.ts`, `panels.ts` or the HTML files.

```ts
export function mountFilterBar(session: Session, signal: AbortSignal): void;         // filterbar.ts, 2d
export function mountSuggestBar(session: Session): void;                             // suggestbar.ts, 2d
export function mountExport(session: Session): { open(): void };                     // bulk.ts, 2e
/** The parts of a text to mark for the plain texts, in order, without overlap. Patterns are left out: they are never run on the page's own thread. */
export function marksIn(text: string, highlights: readonly Highlight[]): { start: number; end: number }[]; // marks.ts, 2e
```

`completion.ts` belongs to 2d alone; 2w makes no stub of it.

| Element | Filled by |
|---|---|
| `#query-box` with `#query`, `#query-mirror`, `#filter-summary`, `#filter-clear`, `#filter-history`, `#filter-help`; `#filter-error` | 2d |
| `#suggest` with `#chips`, `#fold-strip` | 2d |
| `#bulk-edit` | 2e |
| `#count-progress`, `#st-filter` with `#st-count`, `#st-cancel` | 2e |
| `.nothing` inside `#viewport` (the message when no record matches), the notes above and below the records | 2e |

- **Decision:** in 0.2 the button `#bulk-edit` reads `Export…` and opens the export dialog; there is no menu with a single entry. In phase 3 it becomes `Bulk edit ▾` with `Export matching records…` as its last entry. The switch `Filter` / `Schema check` (`#modes`) is not in the page before phase 4.
- **Style sheets:** a sixth one, `/src/styles/filter.css`, is linked by both HTML files after `panels.css`. 2w creates it with a comment only.

### The demo server in phase 2 (written by 2w)

| Request or event | What it does |
|---|---|
| `view.open` with a filter, `view.count`, `view.window` and `view.records` under a filter, `cancel` of a count | By the rules above, over the sample records |
| `analyze` | Tokens, errors and completions of a small evaluator, ported from `design/mockup/js/{query,query-parse,query-complete,predicate}.js` to `demo/query.ts` and `demo/evaluate.ts` |
| `profile.get` | `suggestions`, by the rules of `design/mockup/js/profile.js` |
| `prefs.set` | The three history keys |
| `export` | Without `path`: a download whose id is `demo`. With one: remembered in memory, so that a second export to it gets `exists` |

`DemoOptions` gets one field, for tests of slow searches and counts. Without it a filter is counted at once.

```ts
/** Passes test so many records at a time, `every` milliseconds apart; with `step` they go on when the test calls it. */
filtering?: { records: number; every: number } | { records: number; step: Stepper };
export class Stepper { /** Lets every pass test its next records. */ next(): void }
```

The demo knows the language of the preview, not all of the product's: no arithmetic, no `$key`, regular expressions of the browser. It is a stand-in for the tests of the page. What the product answers is tested in Rust and by `web/contract/`.

## Package 2s: Seams in Rust

**Goal:** every signature and message of "Seams" that is written in Rust exists, compiles and is tested for its form. No feature works yet.

**Read first:** "Seams" in this plan, all of it; spec, sections 8, 11, 12 and 19. Phase 0, part 2 (how the protocol types are built and tested).

**Files**

- Change: `crates/bigjson/src/protocol/{views,events,fields,files}.rs` and, if needed, `common.rs`; `crates/bigjson/src/prefs.rs`; `crates/bigjson/tests/protocol/`, `tests/typescript/usage.ts`, `tests/prefs.rs`; core `src/container.rs`, `src/save.rs`, `src/profile.rs` (types only), `src/error.rs` (`Fault`), `tests/interfaces.rs`, `tests/errors.rs`
- Create: `crates/bigjson/src/session/analyze.rs`, `src/session/export.rs` (stubs)
- Generate: `web/src/protocol/index.ts` with `cargo protocol-types`
- Only the lines that the compiler or the seams ask for, in files of others:
  - `crates/bigjson/`: `src/session.rs` (two `mod` lines), `src/session/requests.rs` (two arms in `Context::work`; `not_yet` becomes `pub(super)`), `src/session/windows.rs` (`HalfRead`), `src/session/tab.rs` (`failure_text`; the literal of `IndexProgress` in its tests), `src/files/track.rs` (the forwards; the literals of `IndexProgress` and `ErrorReport`, with `size: None` until 2b-2), `src/files/hub.rs` (the literal of the protocol's `View`, with no `highlights` until 2b-3), `src/files/convert.rs` (`partly`, `estimated`, and the literals in its tests), `src/failure.rs`, `src/server/program.rs`, `src/server/testing.rs` and `tests/support/server.rs` (`runtime()`, see task 4)
  - core: `src/profile/fields.rs` (`Numbers` in `statistics`), `src/cond/complete.rs` (`Numbers` in its tests), `tests/usage_profile.rs` (`Numbers`). The literals of `Profile` that end in `..Profile::default()` need nothing. `TestLines` and `TestRecord` in `tests/doc_property.rs` need nothing either, because of the default bodies
  - `web/`: only what `npm run typecheck` asks for
- Must not touch: `docs/superpowers/specs/`; anything else in `src/cond/`, `src/scan/` and `src/profile/`; `tests/usage_cond.rs`; the bodies of the pass, the export and the suggestions

**Interfaces**

- Consumes: what phase 1 left.
- Produces: all Rust parts of "Seams" that say "by 2s".

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-2-2s-seams.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: the messages.* In `tests/protocol/`, each compares the JSON text in both directions:

| Test | Input | Result |
|---|---|---|
| `a_view_names_the_texts_to_mark` | a `View` with both kinds of `Highlight`; one with an empty list | `{"kind":"text","text":"a","ignoreCase":true}` and `{"kind":"pattern","pattern":"a+","flags":"i"}`; no field `highlights` |
| `an_error_of_a_filter_has_a_span` | an `ErrorReport` with `span` 3 to 7; one without | `"span":{"start":3,"end":7}`; no field `span` |
| `an_index_tells_its_size` | `IndexProgress` with and without `size` | the field is there; it is not there |
| `a_profile_says_what_it_leaves_out` | `partly` and `estimated` true, and false | the fields are there; they are not there |
| `the_history_changes_in_steps` | the three keys as under "Seams" | read and written as shown |
| `the_whole_history_is_not_taken` | `{"key":"history","value":[]}` | refused |

`tests/typescript/usage.ts` uses each new field once, so that `npm run typecheck` covers it.

*Task 2: the history.* `Store::set` does one step under the lock, as every other change, on the list that it read again from the file. The limit for the length of a filter is `pub(crate) const FILTER_MAX_BYTES` (1 MiB) in `src/prefs.rs`, with `pub(crate) fn check_length(filter: &str) -> Result<(), Failure>`. `analyze` (2b-2) and `view.open` (2b-3) call the same function. In `tests/prefs.rs`:

| Test | Input | Result |
|---|---|---|
| `a_used_filter_comes_first` | use `a`, `b`, `a` | `a`, `b` |
| `a_used_filter_keeps_its_star` | use `a`, star it, use `b`, then `a` | `a` first, with its star |
| `a_star_does_not_move_a_filter` | use `a`, `b`; star `a` | `b`, `a` with a star |
| `a_star_for_an_unknown_filter_does_nothing` | star `x` in an empty list | the list is empty |
| `clear_keeps_the_stars` | three filters, one with a star; clear | the one with the star |
| `the_history_has_a_limit` (there already; its input changes to steps) | 201 filters without a star and 3 with one | the 200 newest without a star, and the 3 |
| `a_filter_that_is_too_long_is_not_kept` | use a text of 1 MiB; then one of 1 MiB + 1 byte | the first is kept; the second is refused with `filter` and "This filter is too long", and the list is as before |
| `two_tabs_do_not_overwrite_each_other` | two stores on one folder; each uses a filter of its own | both see both |

*Task 3: the core types.* The types and methods of "Seams" for `container`, `save` and `profile`, with default bodies or empty values. `save::export` answers `Error::Fault` until 2f writes it. In `tests/interfaces.rs`, `what_threads_share_can_be_shared` gets `Chunk` and `Walk`. `tests/errors.rs` gets the row of `Fault`.

*Task 4: the server compiles against them.* `analyze` and `export` still answer `internal` through the stubs, so `requests_of_later_phases_are_refused` stays green unchanged. `runtime()` in `src/server/program.rs` makes the runtime as `run` does now, `src/server/testing.rs` has `pub use super::program::runtime`, and `tests/support/server.rs` calls it instead of `Runtime::new()`. A `Failure` can carry a span, and `failure_text` in `src/session/tab.rs` writes it. In `src/failure.rs`:

| Test | Input | Result |
|---|---|---|
| `an_error_of_a_condition_keeps_its_span` | the `ConditionError` of `level ==`, and that of `a matches /(?=b)/` | `filter` with `span` 8 to 8; `regex` with the span of the literal; the messages of the core |

**Decisions left to the package:** in which protocol file `TextRange` lies; whether the forwards in `Track` go through a macro.

**Pitfalls**

- A trait method with a default body that says "no chunks" hides a container that forgot it. The default bodies are a loan for one wave. Write that at the trait.
- A preferences file of release 0.1 has `history` as a list. It stays readable: only the message changes, not the file.

**Done when**

- `cargo test --workspace` passes, `protocol_typescript` included, and `npm run typecheck` and `npm test` pass in `web/`.

**Model:** Opus. **Needs:** phase 1. **Starts from:** `main` at the commit of the brief. **Branch:** `claude/p2-2s-seams`.

**Must not:** see "Rules for every package".

## Package 2a-2: Engine, speed and limits

**Goal:** a condition on two fields is tested at 300 MB a second or more on one core, also in records with many fields; the engine can be stopped, says which records it can skip, and has a limit for everything that a text of the user can make grow.

**Read first:** Conditions reference, sections 5 to 9, 11, 12 and 14.5; spec, section 8, "Testing one record" and "Speed-ups". The task list `docs/superpowers/plans/2026-12-23-bigjson-phase-1-2a-conditions.md`. The ignored test `many_fields_are_shared_out_quickly` in `src/cond/property_tests.rs`.

**Files** (all in `crates/bigjson-core/`)

- Change: `src/scan.rs`, `src/scan/{pick,text,machine}.rs`, `src/cond.rs`, `src/cond/` (without `complete.rs`), `tests/usage_cond.rs`, `tests/usage_scan.rs`, `tests/scan_property.rs`, `tests/cond_property.rs`, `Cargo.toml` (`[[bench]]` only)
- Create: `benches/cond.rs`
- Must not touch: `src/profile/`, `src/container.rs`, `tests/conditions/`, the cases file; `src/cond/complete.rs`, in which 2s changes a test in the same wave

**Interfaces**

- Consumes: `Cancel`, `Error::Cancelled`, `regex::RegexBuilder`, `memchr`.
- Produces: the engine part of "Seams", for 2b-1 and 2b-2.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-2-2a-2-engine.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: measure.* `benches/cond.rs`, with records of its own making: a line of 40 short fields with a condition on 1, 2, 5 and 10 of them; the same with 10 nested fields; an array of 5 items under `any(items[*], …)`; a text search; a regular expression. Each prints bytes a second for one thread. Phase 1 measured 430, 308, 167 and 94 MB/s for 1, 2, 5 and 10 fields, and 225 MB/s for `any` on short records. Write down your own table first: another machine gives other numbers.

*Task 2: many names.* `Tree` in `src/scan/pick.rs` finds a name in time that does not grow with the number of names, and builds in time that grows with their total length. A name that does not match costs no check for a backslash and no check of its UTF-8: compare the length and the bytes first, and look closer only when the literal has a backslash or a byte that is not UTF-8.

| Test | Input | Result |
|---|---|---|
| `many_fields_are_shared_out_quickly` | as it stands; delete its `#[ignore]` line | passes |
| `many_paths_are_made_quickly` | `Picker::new` with 100,000 different names | within 3 seconds in a debug build |
| `a_name_with_escapes_is_found` | the path `a"b` and `é`; the names `"a\"b"`, `"\u0061\"b"`, `"\u00e9"` | found each time |
| `a_name_that_is_not_utf8_matches_its_shown_form` | a name with the byte FF, the path with `�` | as before the change: compare with a copy of the old `find` in the test |
| `names_of_equal_length_differ` | paths `aaaa`, `aaab`, `baaa` | each finds its own value |
| `picking_equals_a_plain_search` (`tests/scan_property.rs`) | random objects, nested up to 3 levels, with doubled names, and random paths | the same values as a walk with `children` |

*Task 3: `any`, `all` and `count` in one scan.* The items of an array are found and their fields picked while the array is read once. The property test `equals_a_plain_evaluation` guards the results. The benchmark shows the gain.

*Task 4: stopping.* `test_within`. A comparison of two fans asks the signal at least once for every 4,096 pairs, and a scan at least once for every `CHUNK_BYTES`.

| Test | Input | Result |
|---|---|---|
| `a_test_can_be_stopped` | `a[*] == b[*]` on two arrays of 200,000 different numbers; the signal is set from another thread after the test has begun, as a counter in the test's own `Outside` tells | `Error::Cancelled` |
| `a_test_says_whether_the_text_is_valid` | `a = 1` on `{"a":1}` and on `{"a":1`; `$bytes > 1` on both | `Some(true)`, `Some(false)`; `None` twice |

There is no limit for the number of pairs: a filter gives an exact answer or none. **Decision:** what a user can stop needs no limit; a wrong result would be worse than a slow one.

*Task 5: which records can be skipped.* `cannot_match` looks for one text that must stand in every matching record, with `memchr::memmem`. A text is needed when the condition is `field == "text"`, `contains`, `startswith`, `endswith`, a bare `"text"`, `$raw contains "text"`, or an `and` with one of these in it; for `or`, when each side needs one. The left side must be a plain path or `$raw`. Nothing is needed for `$key`, whose name is not in the text of the record, for the other `$` fields, and for a function such as `lower(a)` or `type(a)`. Nothing is needed under `not`, `!=`, `not in`, `missing`, `icontains`, `matches`, `in`, and in anything with a fan of `all` or `count`.

| Test | Input | Result |
|---|---|---|
| `a_record_without_the_text_is_skipped` | `level == "error"` on `{"level":"warn"}`, on `{"level":"error"}`, on `{"level":"\u0065rror"}` | `true`, `false`, `false` |
| `nothing_is_skipped_under_not` | `not (level == "error")`, `level != "error"`, `missing(level)` | `false` for every text |
| `nothing_is_skipped_for_what_is_not_in_the_text` | `$key == "ab"` with that key, `lower(a) == "ab"` on `{"a":"AB"}`, `type(a) == "string"` on `{"a":"x"}` | `false` each time |
| `both_sides_of_or_are_needed` | `a == "x" or b == "y"` on texts with `x`, with `y`, with neither | `false`, `false`, `true` |
| `a_text_with_special_characters_is_not_a_reason` | `a == "x\"y"`, `a == "é"` on records that write them with `\u` and without | never `true` for a record that matches |
| `skipping_never_changes_a_result` (`tests/cond_property.rs`) | random conditions and records, broken ones included | when `cannot_match` is true, `test` is not `True` |

*Task 6: limits.* They are private constants, except `STACK_BYTES`. `tests/cond_property.rs` uses it instead of a constant of its own.

| What | Limit | When it is passed |
|---|---|---|
| Regular expressions in one condition | 100 | code `regex`: "This filter has more than 100 regular expressions". The span is that of the 101st |
| One compiled regular expression | 10 MiB, set at `RegexBuilder` (it is the default of the crate; now it is written down) | the message of the Conditions reference, 14.5 |
| `Reads.fields` | 1,000 fields and 1 MiB of paths | the list ends, `more` is true |

| Test | Input | Result |
|---|---|---|
| `a_hundred_patterns_are_enough` | 100 and 101 conditions `a matches /x<i>/` with `or` | compiles; the error above, at the 101st |
| `the_list_of_fields_has_a_limit` | `any(a.a.a…, f0 or f1 or …)` with 200 steps and 5,000 names | `more` is true, less than 2 MiB held, compiled within 3 seconds |
| `the_worst_nesting_fits_the_stack` | the worst condition of 200 levels, compiled, analysed and tested on a thread with half of `STACK_BYTES` | no overflow |

Every place that reads `Reads.fields` looks at `more`. Nested `lower(…)`, `upper(…)` and `$raw` keep one copy of the text per level; 200 levels bound it, so nothing changes there.

**Decisions left to the package:** the way names are looked up (a hash of the engine's own, a perfect one, or sorted names); from how many names on it is used; whether `cannot_match` looks for one text or several.

**Pitfalls**

- With a duplicate name the last one counts, also when the first one was found by a fast way.
- The hash of a name must not let a file with chosen names make every lookup slow: use a random seed, or no hash.
- `cannot_match` runs over every record. If it is slower than it saves, the benchmark with a text that is in every record shows it.
- The text of a number in a record can be written in many ways, so `status == 500` needs no text.

**Done when**

- `cargo test -p bigjson-core` passes with no ignored test in `src/cond/`; all cases of the cases file pass.
- The report has the table of task 1 before and after. Goal: 300 MB a second or more with 2 fields of 40, and no line slower than before. If the goal is missed, say by how much and where the time goes; do not hide it.
- Serves acceptance point 1, and the target "a filter pass, condition on two fields".

**Model:** Opus. **Needs:** phase 1. **Starts from:** `main` at the commit of the brief. **Branch:** `claude/p2-2a-2-engine`.

**Must not:** see "Rules for every package".

## Package 2b-1: The pass

**Goal:** `bigjson-core` tests every record of a container on several threads, keeps which ones match, and answers windows, counts, density and an export from it, also while the index is being built and while the file grows.

**Read first:** spec, section 6 (indexes, "Changes on disk"), section 8 ("Testing one record", "Speed-ups", "The pass", "Object containers"), section 18 (targets). The doc comments of `src/container.rs`, `src/jsonl.rs`, `src/doc.rs`. The task lists of 1a and 1b.

**Files** (all in `crates/bigjson-core/`)

- Change: `src/container.rs`, `src/pass.rs`, `src/jsonl.rs`, `src/jsonl/`, `src/doc.rs`, `src/doc/`, `src/lib.rs` (the table of modules), `tests/container.rs`, `tests/doc_property.rs`, `tests/interfaces.rs`, `Cargo.toml` (`[[bench]]` only)
- Create: `src/pass/`, `tests/usage_pass.rs`, `tests/pass_property.rs`, `benches/pass.rs`; `tests/pass_support/mod.rs`, for `tests/usage_pass.rs`, `tests/pass_property.rs` and, by `#[path]`, `benches/pass.rs`: `ByCondition`, a `RecordTest` around a `Condition`, and `workers(&passes, count)`, which starts threads in `Passes::work` with `cond::STACK_BYTES`
- Must not touch: `src/cond/`, `src/scan/`, `src/profile/`, `src/save.rs`, `src/error.rs`

**Interfaces**

- Consumes: `truth::Truth`, `scan::validate`, `save::Matching`; only in tests and in the benchmark `cond::{compile, Condition, Subject, Content, STACK_BYTES}`; the limits `CHUNK_BYTES`, `INDEX_STEP`, `NESTED_INDEX_ABOVE_BYTES`, `TESTED_RECORD_MAX_BYTES`, `TESTED_ALONE_ABOVE_BYTES`, `DENSITY_PARTS`, `KEPT_EARLIER_RESULTS`, `KEPT_RESULTS_MAX_BYTES`.
- Produces: for 2b-3, the parts `container` and `pass` of "Seams", and

```rust
impl Containers {
    /// As `document`, and the search for the first byte of the value can be stopped.
    pub fn document_until(&self, bytes: Arc<dyn ReadAt>, start: u64, cancel: &Cancel) -> Result<Arc<dyn Container>, Error>;
}
```

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-2-2b-1-pass.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: findings of phase 1 in `doc`.* `document_until`; `document` calls it with a signal that is never set. `read_value` and `draw` never read behind `text_end` of a record.

| Test | Input | Result |
|---|---|---|
| `opening_over_white_space_can_be_stopped` | a `ReadAt` with 1 GiB of blanks that sets the signal at its third read | `Error::Cancelled`, at most a few more reads |
| `a_broken_line_ends_where_it_ends` | `{"a":` and then `1}` on the next line; `draw` and `read_value` of the first | the text and the fault of the first line alone; the `ReadAt` saw no read behind its end, except to fill a block |

*Task 2: chunks of lines.* A chunk is a chunk of the index. `walk` indexes it if nobody has, with `Index::{claim, commit}` as they are; if another thread holds the claim, it tests the records and leaves the index to that one.

| Test | Input | Result |
|---|---|---|
| `walks_give_every_record_once` | lines of random length, some longer than a chunk, some empty, `\r\n`, no last line end; chunks walked in random order | the records of `records` from start to end; positions from 0 without a gap |
| `a_walk_hands_back_the_index` | walk all chunks, never call `index` | `progress().done`; numbers are exact; a call to `index` reads nothing |
| `a_walk_and_the_index_share_the_work` | `index` on one thread, walks on three | all end, `records` as from a naive split |
| `the_first_number_is_known_when_all_before_are_indexed` | walk chunk 0, 2, 1 | `first` of chunk 2 is `None`, `None`, then a number |
| `a_very_large_line_is_not_read` | a line of 65 MiB from a `ReadAt` that counts | `text` is `None`, and its end is found without holding it in memory |
| `large_lines_are_held_one_at_a_time` | four lines of 17 MiB, four threads | the `alone` lock is held whenever such a text is there; never two at once |

*Task 3: chunks of a document.* A chunk is a run of whole index steps of at least `CHUNK_BYTES`; it is known when the index has finished it. During a walk, a container above `NESTED_INDEX_ABOVE_BYTES` inside a record is indexed by the index run, as now; the walk itself builds no nested index.

| Test | Input | Result |
|---|---|---|
| `chunks_of_a_document_appear_while_it_is_indexed` | a `ReadAt` with a gate in the middle | `known` grows, `complete` is false; after the gate it is true |
| `members_have_their_names` | an object with names with escapes | `key` decoded, `text` only the value |
| `a_document_that_breaks_ends_its_chunks` | a syntax error after 100 records | 100 records in the chunks, `complete` is true |
| `walks_equal_records` (`tests/doc_property.rs`) | random documents | as in task 2 |

*Task 4: the result of a chunk.* The smaller of two forms: a list of positions, or one bit for each record; none and all take nothing. So it never takes more than 1 bit for each record, except for a small fixed head for each chunk. **Decision:** no bitmap crate. Its containers cover 65,536 numbers each, and a chunk of 4 MiB has far fewer records, so its form would often be larger than 1 bit for each record.

| Test | Input | Result |
|---|---|---|
| `a_result_gives_back_its_positions` (property) | random sets among 0 to 100,000 records | the same positions; bytes at most `records / 8` + 32 |

*Task 5: the pass.* Threads in `Passes::work` take one chunk at a time. Order: first the wishes, the oldest search first; then the passes that count, in turn, one chunk each; in each pass the chunk nearest to its focus. The first tests come in `tests/usage_pass.rs`, which shows how the module is used:

| Test | Input | Result |
|---|---|---|
| `count_the_matches` | 100,000 lines, `level == "error"` | `matched` as counted by hand, `checked` and `total` 100,000, `done`, the sum of `density` equals `matched` |
| `find_the_matches_around_a_place` | search forward and backward from the middle | the records that `test` finds by hand, in file order |
| `go_through_all_matches` | `in_order` | all of them, once |

In `src/pass/`, with containers whose `ReadAt` has gates. The conditions in these tables come in through a small `RecordTest` under `#[cfg(test)]`:

| Test | Input | Result |
|---|---|---|
| `chunks_near_the_place_come_first` | one thread, focus in the middle, then at the end | the order of the walks: nearest first, then from the end |
| `a_wish_goes_before_the_count` | a search at the end while the count is at the start | its chunk is the next one walked |
| `a_search_waits_without_testing` | no thread calls `work` | `next` gives `End::Pending` at once |
| `a_search_goes_on_until_it_finds_one` | one match in the last of 50 chunks | pending with a growing `checked`, then the record |
| `a_search_backwards_ends_at_the_start` | no match before the place | `End::End`, no records |
| `a_line_condition_waits_for_the_numbers` | `$line > 1000`; the index holds at the first chunk | no chunk is tested before its first number is known; then all are |
| `a_stopped_count_still_answers_windows` | `stop_counting`, then a search | the wished chunks are tested and no other |
| `two_holds_share_a_pass` | the same text for the same container twice; one stops counting | one walk for each chunk; the count goes on for the other |
| `a_dropped_pass_stops` | drop the only hold while chunks are walked | no new chunk begins; the running one ends early through its `Cancel` |
| `passes_take_turns` | two passes of 10 chunks, one thread | the walks alternate |
| `a_name_stands_for_its_test` | the same name with another test that counts its calls; another name | the first pass goes on and the new test is never called; a pass of its own |
| `a_test_that_is_no_condition_works` | a `RecordTest` that finds texts of even length, with `cannot_match` as given | the matches of a plain loop |
| `a_kept_result_is_used_again` | apply A, B, A | the second A is `done` at once with no walk |
| `a_change_makes_kept_results_useless` | A with `rev` 0, then with `rev` 1 | it is tested again |
| `two_earlier_results_are_kept` | A, B, C, D, then A; then D, C | A is tested again, C is not |
| `kept_results_stay_within_their_limit` | a private limit of 1,000 bytes for the test | the oldest unused goes first; those in use stay; `kept_bytes` says so |
| `a_grown_file_is_tested_on` | a last line without a line end that becomes another record; `grow`, `grown` | the last old chunk is tested again; `done` goes to false and back to true; the count is that of a new pass |
| `a_grown_file_does_not_wake_a_stopped_count` | the same after `stop_counting` | only wishes |
| `forget_ends_the_passes` | `forget` while one runs | `failure` is `Changed`; a waiting `in_order` ends with it |
| `a_fault_ends_only_its_pass` | a `ReadAt` that panics in one container | `failure` is `Fault` with the code `internal`; another pass on another container ends as usual; the threads live on |
| `a_read_error_ends_the_pass` | a `ReadAt` that fails | `failure` is `Read`, each time it is asked |
| `records_too_large_are_counted_apart` | a line above 64 MiB and `a = 1`, `$bytes > 5`, `not (a = 1)` | `too_large` 1, 0, 1; matched 0, 1, 0 for it |
| `broken_matches_are_counted` | `$raw contains "x"` on 2 broken and 3 good lines with `x` | `matched` 5, `broken` 2 |
| `news_comes_without_a_lock` | `news` calls `count` and `search().next` | no deadlock |
| `stop_ends_the_threads` | three threads in `work`, two of them inside a chunk | all return |

*Task 6: density.* Chunks and records are counted on a fine grid of the pass's own, by the offset of the record. `count` draws it onto the `DENSITY_PARTS` equal parts of `extent()` as it is now, so the numbers stay right when the end of a document is found or the file grows.

| Test | Input | Result |
|---|---|---|
| `density_is_of_the_bytes` | matches only in the second half of the bytes | the first 512 numbers are 0 |
| `density_keeps_its_sum` (property) | random files, random growth | the sum is `matched` each time |

*Task 7: against a plain filter.* `tests/pass_property.rs`: `a_pass_equals_a_plain_filter`: random files of lines and documents, random conditions from the cases file, random calls of `focus`, `search`, `stop_counting`, `grown`, with 1 to 4 threads. Result: the same records and the same count as a loop with `Condition::test`.

*Task 8: measure.* `benches/pass.rs`: 1 GiB of lines of about 1 KB with a condition on two fields; one thread, and all cores but one; once with an index and once without; a rare text that `cannot_match` can use; `matched` 0, 1% and 100%.

**Decisions left to the package:** the fine grid of the density; how a wish names its chunk; how `broken` is found when the condition did not need to know (`Tested::valid` is `None`): validate the matches only; how often `checked` moves inside a chunk with one very long record.

**Pitfalls**

- The index pool and the threads of the pass read the same file at the same time. A chunk is read twice only if both start it at the same moment.
- A record belongs to the chunk in which it starts, also when it is longer than the chunk. The density uses its start too.
- `Found::records` are in file order also for a backward search.
- A `Search` that is dropped while its chunk is tested must not make the pass test it again.
- An old result holds no file open: keep a `Weak` to the container.
- `Error` is not `Clone`, because it holds an `io::Error`. But `Filtered::failure` gives it each time it is asked, and to every hold. So keep what is needed to make it anew: the variant, and for `Read` the kind and the text of the `io::Error`.
- `panic = "abort"` would end the program. It is not set today; a test of this package fails if somebody sets it.

**Done when**

- In `src/pass.rs` and `src/pass/`, only code under `#[cfg(test)]` names `cond`, and nothing names `schema`: look with `git grep -nE "cond::|schema::"`.
- The tests above pass 100 times in a row in a release build (`for i in $(seq 100)`), also with `RUST_TEST_THREADS=1`.
- The report has the table of the benchmark. Goals: 300 MB a second for each core with two fields, and at most 300 MB of memory beside the file cache; the run shows the highest resident memory.
- Serves acceptance points 2, 3 and 4.

**Model:** Opus. **Needs:** 2s, 2a-2. **Starts from:** `main` after wave 1. **Branch:** `claude/p2-2b-1-pass`.

**Must not:** see "Rules for every package".

## Package 2b-2: Server beside the pass

**Goal:** the server answers `analyze`, passes the suggestions on, and three faults of phase 1 are gone: a late tab learns of a failed index, the profile follows a file that grows, and a zoomed container tells its size.

**Read first:** spec, section 12 (`analyze`, `profile.get`, events), section 6 ("Changes on disk"), section 8 ("Field profile and suggestions"). The task list `docs/superpowers/plans/2026-12-23-bigjson-phase-1-1d-server.md`.

**Files** (all in `crates/bigjson/`)

- Change: `src/session/analyze.rs`, `src/files/{convert,hub,profiles,track,watch}.rs`, `src/server/program.rs`, `src/server/work.rs`, `tests/requests.rs`, `tests/watch.rs`
- Create: `tests/analyze.rs`
- Must not touch: `src/session/{requests,tab,windows}.rs`, `src/server.rs`, `src/files.rs`, `tests/support/`; the core

**Interfaces**

- Consumes: `cond::{analyze, STACK_BYTES}`; `Profile::{suggestions, partly}`, `Numbers::estimated`; `Context`; `Track`.
- Produces: the body of `session::analyze::answer`; `IndexProgress.size`.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-2-2b-2-server.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: `analyze`.* It runs in `Work` on a thread that may block, uses the profile that is there and never waits for one. A newer `analyze` of the same tab makes the older one useless: only the newest waiting one is worked on, the others end with `cancelled`. What is known of each tab's newest `analyze` lies in `Work` (`src/server/work.rs`) and is taken out when it is done. It is no `static`: tests run several servers in one process. The tokio threads get `thread_stack_size(cond::STACK_BYTES)` in `runtime()` in `src/server/program.rs`, blocking ones included. The tests use the same function, so they get the same stack.

`tests/analyze.rs`:

| Test | Input | Result |
|---|---|---|
| `a_condition_has_its_tokens` | `level == "error"` | `field`, `op`, `string` with their positions, `error` is `null` |
| `positions_count_utf16_units` | `a == "😀" and b` | `b` starts at 14 |
| `an_error_has_its_place` | `level ==` | `start` and `end` 8, the message of the Conditions reference, no column in it |
| `fields_of_the_file_are_offered` | `le`, cursor 2, after `profile.get` | `level` with its detail |
| `nothing_waits_for_the_profile` | `Hooks::profile` holds at a gate | the answer comes, without fields |
| `a_key_is_offered_in_an_object` | `$`, in a file whose root is an object, and in a list | `$key` is offered; it is not |
| `the_deepest_condition_is_analysed` | a condition nested 200 levels deep; then one more level | no error; the error of the Conditions reference; the server goes on |
| `an_empty_text_is_no_error` | the empty text | no tokens, `error` is `null` |
| `a_text_that_is_too_long_is_refused` | 1 MiB + 1 byte | `filter`, "This filter is too long" |
| `every_kind_is_passed_on` (in `src/session/analyze.rs`) | each `TokenKind` and `CompletionKind` of the core | the name of the protocol |

`requests_of_later_phases_are_refused` loses its `analyze`; the other requests in it stay refused.

*Task 2: suggestions.* `convert::profile` passes on `suggestions`, `partly` and `estimated`; the test `the_profile_is_passed_on` gets them. A field is named by the same text as in `fields`.

*Task 3: a failed index.* The server keeps the failure of an index with its `Job`. `Hub::tell_missed` sends it as `error` with `file` to a tab that says `hello` later.

| Test | Input | Result |
|---|---|---|
| `a_later_tab_learns_of_a_failed_index` | `Hooks::index_failure`; a first tab gets the error; then a second tab says `hello` | the second tab gets the same `error` with `file`, after its `hello` |
| `a_closed_file_takes_its_failure_with_it` | the same, `file.close`, then a third tab | the answer to a further request comes with no `error` before it |

*Task 4: the profile of a file that grew.* **Decision:** it is taken again when the part that was added since the last profile is at least a tenth of the size at that time, or when the last profile had fewer than 1,000 records; never twice at once. `profile.ready` tells all tabs. So a log that grows all the time costs one sample for each tenth.

| Test | Input | Result |
|---|---|---|
| `the_profile_follows_a_growing_file` | 10 lines, then 10 lines with a new field | `profile.ready`, then the field is listed |
| `a_little_growth_keeps_the_profile` | 2,000 lines, then 1 more | the second tab's `files.updated` comes, and `Hooks::profile` was called once |

*Task 5: the size, and a test that judged by time.* `report` in `src/files/track.rs` sends `size` once `extent().end_known`. `progress_is_not_too_frequent` no longer measures when events arrive: it counts the events of a run whose length a gate decides, or checks the function that decides with times given to it. It keeps its name.

| Test | Input | Result |
|---|---|---|
| `a_progress_event_tells_the_size` (in `src/files/track.rs`) | the function that makes the event, given an `Extent` with `end_known` true and one with false, and a `Progress` that is not `done` | `size` is the length; no `size` |
| `a_zoomed_container_tells_its_size` | `view.open` on a nested array, events until `done` | the last event has `size`, equal to its `bytes` |

**Decisions left to the package:** how the newest `analyze` is found (the `turn` of a kind of its own needs `src/session/tab.rs`, which is not yours; see task 1).

**Pitfalls**

- `analyze` comes with every key press. It must not take a place in `Work` that a window needs: give it a limit of its own.
- The text of an `analyze` can be 40 MiB, the largest message. It is refused above 1 MiB with `filter` and "This filter is too long". Use `prefs::check_length`, as `view.open` and the history do.

**Done when** the tests above pass, and `cargo test -p bigjson` passes 20 times in a row on a machine with 2 cores. Serves no acceptance point directly; the filter bar needs it.

**Model:** Opus. **Needs:** 2s, 2a-2. **Starts from:** `main` after wave 1. **Branch:** `claude/p2-2b-2-server`.

**Must not:** see "Rules for every package".

## Package 2c: Suggestions

**Goal:** the profile names conditions worth trying, keeps nested fields also in files with very many names, and says when it leaves something out.

**Read first:** spec, section 8, "Field profile and suggestions" and "Object containers"; UI reference, section 5, "Suggestions"; `design/mockup/js/profile.js`; Conditions reference, sections 2.2 (how a path is written), 6 and 11. The doc comment "Limits" in `src/profile.rs`.

**Files** (all in `crates/bigjson-core/`)

- Change: `src/profile.rs`, `src/profile/{fields,sample,members}.rs`, `tests/usage_profile.rs`, `tests/profile_sample.rs`
- Create: `src/profile/suggest.rs`
- Must not touch: every other file

**Interfaces**

- Consumes: the types of "Seams"; `cond::compile` in tests; the limits `DISTINCT_VALUES_MAX`, `TOP_VALUES_MAX`, `NUMBERS_PERCENTILE`, `LARGE_RECORD_PERCENTILE`, `PROFILE_FORMAT_MIN_SHARE`, `SAMPLE_MAX_RECORDS`.
- Produces: filled `suggestions`, `partly` and `estimated`, for 2b-2.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-2-2c-suggestions.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: the conditions.* Fields inside arrays get none. In an object container the conditions speak of the value of the member, as every condition does. A share of 0 gives no suggestion. All shares are of the sampled records, broken ones included, so they can be compared.

| Group | Rule | Condition |
|---|---|---|
| `Values` | 2 to 12 different values; up to 4 of them, rarest first; `null` and `""` left out | `path == value`, the value as JSON |
| `Missing` | in more than 0.5% and less than 99.5% of the records | `missing(path)` |
| `Types` | each type except the most frequent one, `null` left out | `path is TYPE` |
| `Formats` | one type beside `null`, and a format that fits 90% or more, but not all texts | `not (path is FORMAT)` |
| `Numbers` | numbers with more than 50 different values, and the last name is not `id` and does not end in `_id` | `path > p95`, `path == 0`, `path < 0` |
| `Empties` | where they occur | `path == null`; `len(path) == 0` if there are arrays, else `path == ""` |
| `Broken` | the sample has broken records | `$valid == false` |
| `Large` | more than 100 records | `$bytes > N` with the size at percentile 0.99 |

| Test (in `src/profile/suggest.rs`) | Input | Result |
|---|---|---|
| `rare_values_come_first` | 100 records with `level`: 90 `info`, 8 `warn`, 2 `error` | `level == "error"` 0.02, `level == "warn"` 0.08, `level == "info"` 0.9 |
| `thirteen_values_give_none` | 13 different values; 12 | nothing in `Values`; 4 conditions |
| `a_field_that_is_almost_everywhere_is_missed` | a field in 50% , in 99.6%, in 0.4% of 1,000 records | `missing(a)` 0.5; nothing; nothing |
| `another_type_is_an_outlier` | 9 numbers and 1 text; 9 numbers and 1 `null` | `a is string` 0.1; nothing in `Types` |
| `texts_that_do_not_fit_are_an_outlier` | 19 emails and 1 other text | `not (a is email)` 0.05 |
| `numbers_have_an_upper_end` | 1 to 100 | `a > 96` 0.04: `p95` is the number at position 95, counted from 0 |
| `ids_are_not_measured` | the same under `user_id`, `id`, `grid` | nothing, nothing, `grid > 96` |
| `nothing_and_empty` | `null`, `""`, `[]` | `a == null`, `b == ""`, `len(c) == 0` |
| `broken_and_large_records` | 200 records, 10 broken, one of 1 MB | `$valid == false` 0.05; `$bytes > N` whose share is at most 0.01 |
| `fields_in_arrays_get_none` | `items[].price` | nothing |
| `odd_names_are_quoted` | names `a b`, `and`, `x-y`, the empty name, a name with a quote | each text compiles, and `Reads.fields` of it is the path |
| `the_share_is_what_the_condition_finds` (property) | random files that are read whole | for every suggestion, the share equals the share that `Condition::test` finds among the records |

The last test decides all questions of rounding: a share is always that of the records that match, never an estimate of it, as far as the sample was read whole and `estimated` is false.

*Task 2: many names at the top.* With more than 10,000 different names at the top level of the records, every nested field drops out today. **Decision:** the names of the record itself take at most 8,000 of the 10,000 places as long as nested fields want the others. A table with 10,000 flat columns keeps them all.

| Test (in `src/profile.rs`) | Input | Result |
|---|---|---|
| `ids_as_names_leave_room_for_nested_fields` | 20,000 lines `{"id<i>":1,"user":{"email":"a@example.com"},"items":[{"p":1}]}` with a new `id<i>` on each line | `user.email` and `items[].p` are listed; at most 10,000 fields; `partly` |
| `a_large_map_in_a_document_leaves_room_for_the_settings` | a document `{"settings":{"ui":{"theme":"dark"}},"packages":{…}}` with 12,000 packages that are objects | `ui.theme` is listed, counted from the member `settings`; `partly` |
| `a_wide_table_keeps_all_its_columns` (there already) | 10,000 columns | unchanged: all are listed, not `partly` |

*Task 3: what is left out is said.* `partly` is true when a limit under "Limits" left a field out; the doc comment "Nothing in the profile says that one is missing" goes. `estimated` is true when `thin_the_numbers` threw numbers away.

| Test | Input | Result |
|---|---|---|
| `a_cut_list_says_so` | 1,001 names inside one field; 1,000 | `partly`; not |
| `thinned_numbers_say_so` | numbers beyond the budget of the profile; a few numbers | `estimated`; not |

**Decisions left to the package:** how the counts of zero, negative and large numbers survive the thinning of the numbers; how the 99th percentile of the sizes is kept.

**Pitfalls**

- `p95` is the text of a number as it stands in the file. In `a > p95` it must compile: `1E+400` and a number of 4 KiB do not; then there is no suggestion.
- A value with many characters gives a long chip. Values above 60 characters are left out of `Values`.

**Done when** the tests above and all tests of `usage_profile` and `profile_sample` pass, and `cargo bench` for the index is unchanged. Serves no acceptance point directly; the strip needs it.

**Model:** Sonnet. **Needs:** 2s. **Starts from:** `main` after wave 1. **Branch:** `claude/p2-2c-suggestions`.

**Must not:** see "Rules for every package".

## Package 2f: Export writer and download

**Goal:** matching records are written to a new file safely, a path under `--root` is checked before a file is made, and a finished file can be downloaded once.

**Read first:** spec, section 11 ("Save as and export"), section 12 ("Access", "File access", "Page safety", "Transport"), section 17 (`exists`, `write_failed`, `no_space`, `outside_root`, `read_only`), section 18 (security tests). The task lists of 1d and 1e.

**Files**

- Change: core `src/save.rs`, `src/error.rs`, `tests/errors.rs`; `crates/bigjson/`: `src/failure.rs`, `src/browse.rs`, `src/browse/access.rs`, `src/server.rs`, `src/server/http.rs`, `tests/access.rs`, `tests/security.rs`
- Create: core `src/save/`, `tests/usage_save.rs`; `crates/bigjson/`: `src/server/download.rs`, `tests/download.rs`
- One function in `crates/bigjson/src/server/testing.rs`: see task 4
- Must not touch: `src/session/`, `src/files/`, `tests/support/`, `src/pass.rs`

**Interfaces**

- Consumes: `save::Matching`, `Container::bytes`, `Record`, `scan::validate`, `limits::{TESTED_RECORD_MAX_BYTES, DOWNLOAD_LIFETIME}`; `App`, `Folders`.
- Produces: `save::export`, `Access::resolve_new`, `Downloads`, for 2b-3.

Your tests give `export` a `Matching` of their own, a list of records. The pass is built beside you.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-2-2f-export.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: the two formats.*

- **JSONL:** the bytes of the record, then `\n`. A record of a document can span lines: every `\n` in it becomes a blank, which is allowed because a line break in valid JSON stands only between tokens. Nothing else changes. A member is written as its value, without its name. **Decision**, see "Questions for the owner".
- **JSON array:** `[`, `\n`, the records with `,` and `\n` between them, `\n`, `]`, `\n`. An export without records is `[]` and `\n`. Each record is checked with the scanner first; one that is not valid JSON is left out and counted in `skipped`.

| Test (`tests/usage_save.rs`) | Input | Result |
|---|---|---|
| `write_lines` | 5 records of a file with `\r\n`, one of them broken | 5 lines with `\n`, the broken one as it is; `records` 5, `skipped` 0 |
| `write_an_array` | the same | valid JSON with 4 items; `records` 4, `skipped` 1 |
| `an_empty_export` | no record | an empty file; `[]` |
| `records_over_several_lines_get_one` | an indented document | each line is one record and equals it as a value |
| `a_broken_member_of_a_document_stays_one_line` | a document with a text that is not UTF-8 | the bytes stay; one line |
| `an_export_equals_its_source` (property) | random files, both formats, read back with serde_json | the same values in the same order; `records` + `skipped` is the number given |
| `a_record_of_a_gigabyte_is_not_held` | a `ReadAt` that makes a record of 1 GiB, format JSON | written with less than 64 MiB held |

*Task 2: the target.* A new file with a random name in the folder of the target, created so that an existing one is never opened, readable for the user as other new files are; written, flushed to the disk, then given the name. With `overwrite: false` the last step must not replace a file that appeared in the meantime.

| Test | Input | Result |
|---|---|---|
| `an_existing_file_is_not_touched` | the target exists, `overwrite` false | `Exists` before any file is made; its bytes as before |
| `a_file_that_appears_meanwhile_is_not_replaced` | the `Matching` creates the target when it is asked the second time | `Exists`; the bytes of that file as they were; no other file left |
| `an_existing_file_is_replaced` | `overwrite` true | the new content; the permission bits of the old file on Unix |
| `a_stopped_export_leaves_nothing` | the signal is set by the `Matching` | `Cancelled`; the folder as before |
| `a_failure_leaves_nothing` | the `Matching` fails with `Changed`; the folder does not exist; the folder may not be written to (on Unix, not as root) | `Changed`; `Write`; `Write`; the folder as before each time |
| `a_target_that_is_a_folder` | `overwrite` false; true | `Exists`; `Write`; nothing is changed |

*Task 3: `resolve_new`.* In `tests/access.rs`, with `--root` and without:

| Test | Input | Result |
|---|---|---|
| `a_new_file_inside_the_root` | `in/new.jsonl` | the full path |
| `a_new_file_outside_the_root` | `out/new.jsonl`, `in/../out/new.jsonl` | `outside_root`, and nothing tells whether the folder exists |
| `a_link_to_a_folder_outside` | `in/link/new.jsonl`, the link leads out | `outside_root` |
| `a_link_as_the_target` | `in/link.jsonl` leads to a file outside; to one that is not there | `outside_root` for both |
| `a_name_is_needed` | `in/`, `in/..`, the empty path | `not_found` |
| `a_folder_that_is_not_there` | `in/no/new.jsonl` | `not_found`; no folder is made |

*Task 4: downloads.* The files lie in a folder `downloads` beside `Folders::copies`, which only the user can read. `Downloads::offer` makes an id of 16 random bytes. `GET /download/<id>` goes through the same checks of `Host` and cookie as every other route. It answers with `Content-Type: application/octet-stream`, `Content-Disposition: attachment` with the name encoded for all characters, and the headers of `add_safety_headers`. When the server stops, it deletes its files; when it starts, it deletes what is older than a day, so that it does not take the file of another run.

`tests/download.rs`: nothing sends a download before 2b-3, so the tests offer a file through one public function for tests, as `testing::load` is one. Add it to `src/server/testing.rs`; that is your only change there. It gets the bytes and the name, and calls both `place` and `offer`, so that neither is unused code before 2b-3:

| Test | Input | Result |
|---|---|---|
| `a_download_works_once` | the same id twice | 200 with the bytes; 404 |
| `a_download_ends_after_its_time` | the lifetime set to 0 by the test | 404, and the file is gone |
| `an_unknown_download` | another id; `..%2Fa`; an empty one | 404 |
| `a_download_needs_the_cookie` (`tests/security.rs`) | no cookie; a wrong one; a foreign `Host` | 401, 401, 403; the id still works afterwards |
| `the_name_of_a_download_is_only_a_name` | a name with quotes, `\r\n`, `é` and `/` | one header, no line break in it, the name can be read back |
| `the_files_go_when_the_server_stops` | an offered file, `Running::stop` | the folder is empty |
| `a_download_does_not_fill_the_memory` | a file of 200 MiB read slowly | it is sent in pieces: `Body` from a stream |

**Decisions left to the package:** how "do not replace" is done on each system (on Linux and macOS a hard link and then deleting the first name; on Windows a rename that refuses; when a file system has no hard links, create the target with `create_new` and copy); whether a download that broke off keeps its id.

**Pitfalls**

- `NoSpace` is `ErrorKind::StorageFull` on all three systems with Rust 1.96; `QuotaExceeded` counts too.
- The time of a download is a timer in the runtime. A test must not wait for 60 seconds.
- `Error::NoPermission` says "You may not read …". For a target that cannot be written, use `Write`.
- The message of `Exists` names only the last part of the path; the page asks "`<name>` exists. Replace it?".

**Done when** the tests above pass on Linux, and the report says which of them need macOS or Windows to be sure. Serves acceptance point 4.

**Model:** Opus. **Needs:** 2s. **Starts from:** `main` after wave 1. **Branch:** `claude/p2-2f-export`.

**Must not:** see "Rules for every package".

## Package 2w: Tab state and demo server

**Goal:** the page knows filters: a session that applies them, a window cache that searches, a demo server that answers all messages of phase 2, and the elements and stubs that 2d and 2e fill side by side.

**Read first:** UI reference, sections 3 (filter bar, strip), 4 ("What stays in place", "States"), 5 and 7 (export); spec, section 12 ("Rules for windows", `view.count`) and 15; in this plan "Rules of the protocol that need no new type" and all TypeScript seams. `design/mockup/js/{session,conditions,query,query-parse,query-complete,predicate,profile}.js`. The task lists of 1f-1 and 1f-2.

**Files** (all in `web/`)

- Change: `src/{client,session,files,windows,layout,panels,limits}.ts`, `index.html`, `demo.html`, `src/demo/{server,profile,backend,main}.ts`, `src/demo/handlers/{view,cancel,prefs,profile}.ts`; one stub each in `src/dataview.ts` (`flash`); the tests of all of these (`test/views.test.ts` among them), and `test/{view,panels-page}.ts`
- Create: `src/conditions.ts`; the stubs `src/filterbar.ts`, `src/suggestbar.ts`, `src/bulk.ts`, `src/marks.ts`, `src/styles/filter.css`; `src/demo/{query,evaluate,passes}.ts`, `src/demo/handlers/{analyze,export}.ts`; `test/{conditions,filter-session,demo-filter,demo-query}.test.ts`
- Must not touch: `src/{statusbar,scrollbar,rowactions,sidebar,render,scroller,help}.ts`, `web/contract/`, `web/e2e/`

**Interfaces**

- Consumes: the generated types of 2s.
- Produces: all TypeScript seams that say "by 2w", for 2d and 2e.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-2-2w-tab-state.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: the demo filters.* `test/demo-query.test.ts` runs those cases of `docs/superpowers/specs/2026-12-23-bigjson-conditions-cases.json` whose `preview` is `true`: 257 of the 319. `test/demo-filter.test.ts`:

| Test | Input | Result |
|---|---|---|
| `a filtered window holds only matches` | `level == "error"`, 50 records from the start and from the end | only matches, in file order |
| `a refused text has its span` | `level ==` | the code `filter`, `span` 8 to 8; the older view still answers |
| `a sparse search reports how far it is` | one match at the end, `filtering` with steps | `pending`, events with a growing `checked` and no records, then the record |
| `a count can be stopped` | `cancel` with the id of `view.open` | `view.count` with `cancelled`; windows still find records |
| `the first count follows the answer` | any filter | the message after the answer is `view.count` |
| `suggestions are those of the rules` | the sample `events` | each compiles in the demo; the groups come in order |

The test `refuses a spec, which the demo does not know yet` in `test/views.test.ts` becomes one for `mode: "schema"`.

*Task 2: windows under a filter.* `test/windows.test.ts`:

| Test | Input | Result |
|---|---|---|
| `a filtered view goes on after a null end` | an answer with records and `end: null` | `next` past the last one asks again |
| `an empty pending answer keeps the search` | `pending`, three events that move `checked`, then a record | `checked` follows; one search; the record |
| `a search tries the other way` | nothing below the place, records above | the nearest one above |
| `nothing either way is said once` | no match at all | both sides ended; no further request |
| `a new view leaves the old one alone` | a filter is applied while a window of the old view is on its way | its late answer changes nothing |

*Task 3: the session.* `test/filter-session.test.ts`:

| Test | Input | Result |
|---|---|---|
| `a filter keeps the top record` | the top record matches; it does not, the next match is below; the last match is above | that record; the next one; the last one |
| `a refused filter leaves the records` | `level ==` | `false`; the same view and records; `refused` set; the history as before |
| `typing takes the refusal away` | then `draftFilter` | `refused` is `null`, `isDraft` |
| `an empty text removes the filter` | `setFilter("  ")` | `filter` is `null`, all records, no history entry |
| `the last of two filters wins` | two `setFilter` at once, answers in the wrong order | the second; the view of the first is closed; its promise is `false` |
| `each container has its own filter` | a filter in the file, zoom, another one, back | each place has its text, draft and count |
| `a stopped count starts again` | stop, switch to another file and back | the count runs again |
| `add joins with parentheses` | applied `a == 1 or b == 2`, add `c` | `(a == 1 or b == 2) and c` |
| `show in context keeps the row where it is` | the line at 200 px | no filter; the line at 200 px; `flash` was called |
| `a lost connection filters again` | the connection breaks and comes back | the same filter in a new view, no new history entry |
| `a zoomed container knows how far its index is` | `index.progress` of an inner container without `size`; with `size` 1,000 and `bytes` 400 | `indexed` is `null`; 0.4 |
| `a fault can be tried again` | `error` with the view and `internal` | `isBroken`; `tryAgain` opens a new view |
| `a filter that no longer opens is dropped` | `file.reload`, the filter is refused | the records without a filter, the text as a draft with its refusal |

`test/conditions.test.ts`: `combine` with `or` inside a text, inside parentheses, `||`, and an empty side; `conditionsFor` with the rules of `design/mockup/js/conditions.js` for a text, a text above 60 characters, a number above 2^53 (its text stays), `true`, `null`, an array, an object, a value in a list, a part, a broken record, and a whole record (the first 8 short fields).

*Task 4: the elements.* `layout.ts` takes the filter bar, the strip, `#filter-error`, `#count-progress` and `#st-filter` from `design/mockup/index.html`, without `#modes` and the schema controls. In `test/layout.test.ts`, `the page has every element` leaves out only `#pending`, `#drawer`, `#modes` and what lies in `.mode-schema`; the test of the style sheets counts six. In an object container the bar works: the spec wins over the preview here.

**Decisions left to the package:** whether the applied filter of a place survives `file.reload` (planned: yes); how many old views stay open while a new one is opened (at most one for each place).

**Pitfalls**

- `Windows` treats an answer without records and `end: null` as "try the other way". The protocol now forbids it for a view with a spec; the demo must keep to that too.
- A pattern of the product can be no pattern of the browser. The page never compiles a filter; only the worker of `marks.ts` tries, and may fail.
- The page must not hold the count as its own truth: a count of another view, or of the same place before a new filter, is dropped by its `view`.

**Done when**

- `npm run check`, `npm run typecheck`, `npm test` and `npm run build` pass. The page of the demo filters when a test calls `setFilter`; it shows an empty bar until 2d is merged.
- The built page contains nothing of `src/demo/` (`shipped.test.ts`).

**Model:** Opus. **Needs:** 2s. **Starts from:** `main` after wave 1. **Branch:** `claude/p2-2w-tab-state`.

**Must not:** see "Rules for every package".

## Package 2b-3: Filtered views in the server

**Goal:** a tab opens a view with a filter, gets its windows, its count and its export, and everything ends properly: when the filter is replaced, the count is stopped, the tab goes, the file changes or a pass has a fault.

**Read first:** spec, sections 6 ("Changes on disk"), 7, 8 ("The pass"), 11 (export), 12, 17; "Rules of the protocol that need no new type" in this plan. The task lists of 1d, 2b-1, 2b-2 and 2f.

**Files** (all in `crates/bigjson/`)

- Change: `src/session/{requests,tab,windows,message,export}.rs`, `src/session.rs`, `src/files.rs`, `src/files/{hub,track,watch}.rs`, `src/server.rs`, `src/server/{testing,work}.rs`, `tests/{windows,requests,watch,security}.rs`, `tests/support/`, `Cargo.toml` and the root `Cargo.toml` (`same-file` only)
- Create: `src/session/filter.rs`, `src/files/passes.rs`, `tests/filter.rs`, `tests/export.rs`
- Must not touch: the core, `src/protocol/`, `src/browse/`, `src/server/{http,download}.rs`

**Interfaces**

- Consumes: `pass::{Passes, RecordTest, Candidate, Verdict, Filtered, Search, InOrder, Count}`, `cond::{compile, Condition, STACK_BYTES}`, `save::export`, `Containers::document_until`, `Access::resolve_new`, `Downloads`, `limits::{PASS_SPARE_CORES, PROGRESS_EVENTS_PER_SECOND, WINDOW_MAX_RECORDS, WINDOW_MAX_TEXT_BYTES}`.
- Produces: what 2g tests.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-2-2b-3-filtered-views.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: the threads.* `src/files/passes.rs` makes one `Passes` for the program and starts as many threads as there are cores, less `PASS_SPARE_CORES`, at least one, with `cond::STACK_BYTES`. They are started when the first filter is opened, and end with the server. The index of a container goes on beside the pass; both claim chunks of lines, so each chunk is indexed once. `Hooks` gets `pass_gate`, a gate of a new kind, because `Gate` can only open for good. No chunk is read by a pass before it is let through; it lets one chunk through, or all, and counts those that were read. `Hooks` also gets `pass_fault: bool`: the next chunk panics.

*Task 2: opening.* `open_view` compiles in `Work`, never on the thread that answers. It keeps the highlights for the answer and hands the condition to `Passes::open` as a `RecordTest` (see "Seams", the pass). A view holds its `Filtered` and dies with it. `Tab` remembers which request opened which view, as long as the view lives, so that `cancel` finds it.

*Task 3: windows.* A window of a filtered view uses `Search`; it waits for `News` as a window of an unfinished document waits for the index now. Drawing the found records stays as it is. `view.hint` calls `Filtered::focus` beside `Track::focus`.

*Task 4: the count.* One task for each view sends `view.count` when there is news, at most `PROGRESS_EVENTS_PER_SECOND`. In `Tab`, a newer `view.count` of a view takes the place of an older one that was not sent yet, except that `done` and `cancelled` are never lost.

`tests/filter.rs`:

| Test | Input | Result |
|---|---|---|
| `a_filter_shows_only_matches` | 1,000 lines, `n % 10 == 0`, windows from both ends | the 100 matches in file order, `end` as in the rules |
| `a_condition_is_a_record_test` (in `src/session/filter.rs`) | `$line > 1`, `a = 1`, `$bytes > 5`, `$key == "k"`, each on a `Candidate` with a text and on one without | the verdicts of `Condition::test_within`; without a text `a = 1` is unknown; only the first one needs the number |
| `a_filter_names_the_texts_to_mark` | `msg contains "a"`, `level == "a"` | one highlight; none |
| `a_wrong_filter_changes_nothing` | `level ==`, `a matches /(?=b)/`, with an older view open | `filter` with `span`, `regex` with `span`; no new view; the older one answers |
| `a_filter_that_is_too_long_is_refused` | 1 MiB + 1 byte | `filter`, "This filter is too long"; no new view |
| `an_empty_filter_is_none` | `"  "` | all records, no `view.count` before the answer to a further request |
| `a_schema_view_is_refused` | `mode: "schema"` | `internal` |
| `the_count_ends_with_done` | any filter | first event after the answer; the last with `done`, `matched`, `total`, `ticks` with the sum `matched` |
| `counts_are_not_too_frequent` | 200 chunks let through one by one | not more events than the rule allows for the time that the function is given; the last is `done` |
| `a_window_far_away_is_answered_first` | the gate lets one chunk through at a time; a window at the end | its records come while `view.count` has a `share` below a half |
| `a_search_says_how_far_it_is` | one match at the end, one chunk at a time | `pending`, `checked` grows, then the record |
| `a_search_can_be_stopped` | `cancel` for the window | `cancelled`; the count goes on |
| `a_count_can_be_stopped` | `cancel` with the id of the `view.open` after its answer | `view.count` with `cancelled`; a window at the end still finds its records |
| `a_stopped_count_starts_again_with_a_new_view` | then `view.open` with the same text | `checked` begins at what was tested before |
| `a_new_filter_stops_the_old_pass` | open B, close A, with the gate shut | no chunk of A is read any more, as the count of `pass_gate` tells |
| `two_tabs_with_the_same_filter_share_the_work` | two tabs | each chunk is read once; both get `done` |
| `closing_a_tab_ends_its_passes` | the socket is closed while the gate is shut | `testing::load` goes back to what it was |
| `a_fault_is_told_and_the_server_goes_on` | `pass_fault` | `error` with `view`, `internal` and "Something went wrong while filtering"; another view answers; opening it again works |
| `a_filter_on_a_growing_file` | `done`, then 5 lines are added, 2 of them match | `done: false` or a new `total`, then `done` with 2 more; `file.changed` with `grown` |
| `a_file_that_changed_in_place_ends_its_pass` | the file is written over while the gate is shut | `file.changed`; no second `error` for the user; windows fail with `changed` |
| `a_filter_on_members` | an object, `$key startswith "a"` | the members |
| `a_filter_in_a_zoomed_container` | `[id]` of a list inside a record | its items, counted on their own |
| `go_to_a_number_under_a_filter` | `{number: 500}` where 500 does not match | the next match after it |
| `numbers_are_exact_when_the_index_is_done` | a filtered window before and after | an estimate, then the number |
| `too_large_records_are_told` | a line of 65 MiB | `skipped` 1 |

*Task 5: export.* It runs in `Work` with a limit of its own, uses `Filtered::in_order`, and ends with `cancel`. For a view without a filter it exports all records. A path goes through `Access::resolve_new`. **Decision:** a target that is an open file, whatever its name leads to, a hard link included, is refused with `write_failed` and "`<name>` is open here. Choose another name." With `--read-only` a request with `path` is `read_only`.

Whether two paths are one file is asked of the system and not read from the names: `same_file::is_same_file` compares the device and the file number on Unix, the volume and the file index on Windows. Phase 1 has no such helper: `source::Identity` compares size, time and content, so a copy would count as the file itself, and the standard library does not give the file index on Windows in stable Rust. Compare the target with the path of each open file, before the export starts. First see that the target exists and is a regular file, because opening a pipe waits for its writer. An open file that is gone from its path is passed over.

`tests/export.rs`:

| Test | Input | Result |
|---|---|---|
| `the_lines_equal_the_count` | 10,000 lines, 100 of them broken, a filter that also finds broken ones | lines in the file = `records` = `matched` of the last `view.count` |
| `items_and_left_out_equal_the_count` | the same as JSON | items + `skipped` = `matched`; `skipped` = `broken` |
| `an_export_does_not_wait_for_the_count` | started at the first `view.count` | the same numbers |
| `an_export_after_a_stopped_count` | | the same numbers |
| `an_export_can_be_stopped` | `cancel` while the gate is shut | `cancelled`; the folder as before |
| `an_existing_file_needs_a_word` | twice the same path, then with `overwrite` | `exists` with the name; then done |
| `an_open_file_is_never_the_target` | the path of the file itself, a link to it, both with `overwrite` | `write_failed`; the file as before |
| `a_hard_link_to_an_open_file_is_refused` | a hard link to the open file in another folder, with `overwrite`; a copy of the file. Where the file system makes no hard link, the test says so and ends | `write_failed`, and the open file and the link as before; the copy is replaced |
| `an_export_as_a_download` | no `path` | an id; `GET /download/<id>` gives the bytes; the name is `<name of the file without its extension>.filtered.jsonl` |
| `an_export_in_read_only_mode` (`tests/security.rs`) | with a path; without | `read_only`; a download |
| `an_export_outside_the_root` (`tests/security.rs`) | a path outside `--root`, also through a link | `outside_root`; no file |
| `an_export_ends_with_its_tab` | the socket is closed while the gate is shut | no file is left |

*Task 6: what is left in the server.* `src/files.rs` opens a document with `document_until`, so that closing the file or the tab stops it. `requests_of_later_phases_are_refused` keeps the requests of phases 3 and 4 only.

**Decisions left to the package:** whether the index of lines pauses while a pass without `$line` runs over the same container (measure acceptance point 2 both ways, and take the simpler one if the numbers are alike); how many exports run at once (planned: 2).

**Pitfalls**

- `News` comes from a thread of the pass. It must not lock the `Hub`: that lock is held while tabs are told.
- The answer to `view.open` must leave before the first `view.count` and before any `error` of the view.
- The order "the new view opens, then the old one closes" lets a kept result live on. A page that closes first and then opens also works; it only costs a kept result.
- `Lines::grow` first, then `Passes::grown`. A window between the two may show the old last line; the event `file.changed` comes after both.

**Done when** the tests pass 20 times in a row on a machine with 2 cores, and `cargo test --workspace` leaves no file behind in the temporary folder. The report has the times of 1,000 windows while a count runs over 2 GiB: the middle one and the 99th percentile, against the target of 30 ms. Serves acceptance points 2, 3 and 4.

**Model:** Opus. **Needs:** 2b-1, 2b-2, 2f. **Starts from:** `main` after wave 2. **Branch:** `claude/p2-2b-3-filtered-views`.

**Must not:** see "Rules for every package".

## Package 2d: Filter bar and suggestion strip

**Goal:** the filter bar, its colours, errors, completion, history and cheat sheet, the suggestion strip and the conditions of the field card work as in the approved preview.

**Read first:** UI reference, sections 1, 3 (filter bar, strip, sidebar), 5, 10, 11 and 13; spec, section 15 ("Where the product differs from the preview"); `design/mockup/js/{filterbar,completion,suggestbar,sidebar,help}.js` and `design/mockup/css/app.css`.

**Files** (all in `web/`)

- Change: `src/filterbar.ts`, `src/suggestbar.ts`, `src/sidebar.ts`, `src/help.ts`, `src/styles/filter.css`, `test/{sidebar,help}.test.ts`; in `e2e/keys.spec.ts` only the list `LISTED`
- Create: `src/completion.ts`, `test/{filterbar,completion,suggestbar}.test.ts`
- Must not touch: `src/{session,layout,panels,layers}.ts`, `src/demo/`, the files of 2e

**Interfaces**

- Consumes: `Session::{draftFilter, setFilter, useCondition, analyze, history, star, clearHistory, foldStrip, zoomTo}`, `Place::{filter, draft, isDraft, refused, count, profile}`, `openPopover`, `togglePopover`, `arrowKeys`, `formatShare`, `formatPercent`, `formatEstimate`.
- Produces: `mountFilterBar`, `mountSuggestBar`.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-2-2d-filter-bar.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: the input.* A coloured copy lies behind the transparent text. New text stays without colour until its answer comes; answers to older text are dropped. `test/filterbar.test.ts`:

| Test | Input | Result |
|---|---|---|
| `colours come with the answer` | type `a == 1` | at first one plain piece, then spans `t-field`, `t-op`, `t-number` |
| `an answer to older text is dropped` | two texts, answers in the wrong order | the colours of the second |
| `enter applies` | type, `Enter` | `setFilter` with the text; the summary changes from `Enter to apply` |
| `an error in the middle is told at once` | `a === 1` | the underline and `MESSAGE (column N)` with N = `start` + 1, the red border |
| `an unfinished text has patience` | `level ==`, with the clock of the test | the underline at once; the message after 800 ms, and not while the completion list is open |
| `leaving or enter ends the patience` | blur; `Enter` | the message at once |
| `escape goes back in three steps` | list open, draft changed | closes the list; puts the applied text back; the focus goes to `#viewport` |
| `clear empties and removes` | `×` | an empty input and no filter; hidden without a text and a filter |
| `the summary` | the counts of a run; a stopped one | `N so far`, `N match · P%`, empty |
| `a slash focuses the filter` | `/` outside an input | the focus, its text selected |
| `the bar works in an object container` | the sample `orders` | not disabled; the text of the placeholder as in a list |
| `the text of a filter is text` | `"<img onerror=…>"` | text nodes only |

The placeholder is `Filter records, e.g. level == "error" and latency_ms > 500`. The summary uses `matched ÷ checked`.

*Task 2: completion.* `test/completion.test.ts`: `opens while typing`, `opens with arrow down on an empty input`, `the arrows go round`, `tab and enter accept`, `shift takes no key`, `a click keeps the focus`, `accepting is one step of undo`, `a space after an accepted word is swallowed`, `closes when nothing fits`, `closes on blur and when the container changes`. The list is a `listbox` with `role="option"` rows, the input a `combobox` with `aria-expanded` and `aria-activedescendant`. What is offered, and in which order, is the server's.

*Task 3: history and cheat sheet.*

| Test | Input | Result |
|---|---|---|
| `the history has stars first` | three filters, one with a star | that one first, then newest first |
| `a click uses, shift adds` | both, on a history entry and on an example of the cheat sheet | `useCondition(text, false)`, `useCondition(text, true)` |
| `a star keeps the focus` | press the star button by keyboard | the focus is on the same button |
| `clear history keeps the stars` | `Clear history` | as said; the button is not there when nothing can be cleared |
| `an empty history says so` | | `Filters you use appear here.` |
| `every example is a condition` | all examples of the cheat sheet, sent to the demo's `analyze` | none has an error |

The history is asked for each time the popover opens. The cheat sheet is that of the preview, with one group more for what the product adds, `Calculate and names`: `end_ms - start_ms > 1000` numbers, with spaces around the minus, and `$key startswith "user_"` the name, in an object.

*Task 4: the strip.* `test/suggestbar.test.ts`: `at most fourteen, one group in turn`; `more shows all by group`; `a share below a tenth of a percent is a count`; `an exact share has no sign`; `the strip folds and stays folded`; `an object offers to zoom` (members that are lists or objects: `name N items · Zoom in`, and the suggestions after them); `waits for the sample` (`Reading a sample…`); `a chip is applied, with shift added`.

*Task 5: field list and shortcuts.* In `sidebar.ts`: the card gets the section `Conditions`: up to 4 suggestions of the field without those of the group `values`, and `exists(path)` and `missing(path)` if there are fewer than 2. A click on a field puts its path into the input at the caret; in an object container it goes to the member, as now. Under the list stands `Only a part of the fields is listed.` when `partly` is there, and `median` and `p95` get `≈` when `estimated` is there. In `help.ts` the shortcuts of the UI reference, section 10, that belong to the filter are added; `the shortcuts dialog lists what works` gets them, and so does `LISTED` in `e2e/keys.spec.ts`, which compares the whole list. Otherwise `main` is not green after wave 3. The steps that press the new keys are written by 2g.

**Decisions left to the package:** the form of the row for `Clear history`; whether a request `analyze` is sent for each key or for the last one of a frame.

**Pitfalls**

- The input text and its copy must have the same width in every browser: the same font, no ligatures, the same scroll position.
- While a text is composed (`isComposing`), `Enter` belongs to the input method.
- Styles are set through classes and `element.style`, never through a `style` attribute.

**Done when** the four checks in `web/` pass, and the bar was looked at in the demo in both themes at 1,400 px, 900 px and 700 px beside the preview (`design/mockup/`, read only); the report names what differs. Serves no acceptance point directly.

**Model:** Sonnet. **Needs:** 2w. **Starts from:** `main` after wave 2. **Branch:** `claude/p2-2d-filter-bar`.

**Must not:** see "Rules for every package".

## Package 2e: Count, marks, show in context, export dialog

**Goal:** the user sees the count, where the matches are, why a record matches, and how a search goes; filters by a value; shows a match among its neighbours; and exports the matches. Four faults that phase 1 found in the page are gone.

**Read first:** UI reference, sections 4, 5 ("Filter by this", "Show in context", "Counting"), 7 (export), 9 and 13; spec, sections 11 (export), 15 and 17; `design/mockup/js/{statusbar,scrollbar,rowactions,scroller,render,bulk}.js`. The task lists of 1f-2 and 1g.

**Files** (all in `web/`)

- Change: `src/{statusbar,scrollbar,rowactions,marks,bulk,dataview,scroller,render,lines,topbar}.ts`, `src/styles/{data,layout,panels}.css`, `test/{statusbar,scrollbar,rowactions,scroller,render,lines,topbar}.test.ts`
- Create: `src/markworker.ts`, `test/{marks,bulk,states}.test.ts`
- Must not touch: `src/{session,windows,conditions,layout,panels,layers}.ts`, `src/demo/`, the files of 2d

**Interfaces**

- Consumes: `Place::{count, filter, isBroken, refused, indexed}`, `Session::{stopCount, tryAgain, showInContext, useCondition, exportMatches, readOnly}`, `Windows::checked`, `conditionsFor`, `openMenu`, `openDialog`, `toast`.
- Produces: `mountExport`, `marksIn`, `DataView::flash`.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-2-2e-count-and-marks.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: the count.*

| Test | Input | Result |
|---|---|---|
| `the status bar counts` | counts of a run | `counting… 40%` with `Cancel`; `counting stopped at 40%`; `1,234 match · 1.2% · counted in 3.1 s` |
| `records too large are told` | `skipped` 2; 1 | `2 records too large to test`; `1 record too large to test` |
| `a rare match is not nothing` | 1 of 1,000,000 | `<0.01%` |
| `the line under the bar shows the progress` | a run | `#count-progress` has the width of `share`; it is gone at the end |
| `marks on the scrollbar` | `ticks` with 0, 1 and 100 | no mark; opacity 0.12; opacity 0.55 |
| `a filter does not move the thumb` | apply one with the top record kept | the same fraction |

*Task 2: marks in the records.* Marks are drawn inside values and raw lines on the JSON text as it stands; names are not marked. A plain text is looked for as it is written in JSON (`"` as `\"`), by `marksIn`, at once.

A pattern of the browser can take very long, which the product's never does. **Decision:** the page never runs a pattern of the user on its own thread. `src/markworker.ts` does it in a worker, which gets the texts of the rows on screen and sends the marks back; the rows are drawn without them first. A job is one text with all patterns of the filter. It has 200 ms from the moment at which the worker, which is loaded by then, begins it. After that the worker is ended with `terminate`, no pattern of this filter is marked any more, and the status bar says quietly `Matches of the pattern are not marked`. Plain texts stay marked. The next filter starts a new worker. Marks from the server would need a new message.

A pattern is tried as `RegExp` with the flag `u`, then without it. The marks of a line stop at 1,000 places, and a pattern is used only on texts up to 4 KiB.

`test/marks.test.ts`: `plain text`, `case ignored`, `a pattern with flags`, `a pattern that the browser does not know` (`(?x) a`: no marks, no message), `an empty match marks nothing`, `marks that touch are one`, and those below. happy-dom has no worker, so `marks.ts` takes the function that makes one, and the tests give it a stand-in.

| Test | Input | Result |
|---|---|---|
| `a pattern runs only in the worker` | a filter with a pattern | the job is sent to the worker; `marks.ts` makes no `RegExp` from it |
| `a pattern that takes too long is given up` | `.*.*.*.*x` on 4 KiB of `a`, a worker that never answers, the clock of the test | after 200 ms `terminate` was called once; no marks of patterns, those of plain texts stay; the note; no further job for this filter |
| `a late answer changes nothing` | an answer for a row that shows another record now, or for an older filter | dropped |
| `a new filter gets a new worker` | after the one that was given up, a filter with `a+` | its marks; the note is gone |

*Task 3: the states of the view.* `test/states.test.ts`: `a note says how far the search is` (`searching… N records checked`, above or below); `a slow search dims the rows after 150 ms`; `a refused text dims the rows until the next key`; `nothing matches` (`No record matches the filter`, `Clear the filter`); `a finished count with nothing needs no search`; `a fault offers to try again` (`Something went wrong while filtering`, `Try again`); `rows stay while a new view opens`.

*Task 4: row actions.* `Filter by this` opens a menu of `conditionsFor` with the title `Click to use, Shift-click to add with "and"`; it works in object containers too. `Show in context`, with the note `clears the filter`, is in the More menu only under a filter. The test `no control of a later phase` names those of phases 3 and 4 only.

| Test | Input | Result |
|---|---|---|
| `filter by a value` | a number above 2^53 in a closed record, picked | `n == 9007199254740993` as it stands in the file |
| `filter by a broken line` | | `$valid == false` |
| `show in context flashes` | a line under a filter | the same height on the screen, the class for 900 ms, none with reduced motion |

*Task 5: export.* The button `#bulk-edit` reads `Export…` and is enabled when a filter is applied and its count is above 0. The dialog `Export matching records` has `Where FILTER`, `Write to` with the folder and name of the file without its extension + `.filtered.jsonl`, `Format` with `JSONL, one record per line` and `JSON array`, which changes the extension, and the line `N records to export`, live while the count runs, then with `so far`. For a JSON array it also says `N broken records are left out`, or `Broken records are left out` while the count runs. **Decision:** the buttons are `Cancel`, `Download` and `Export`; with `--read-only` there is no path and no `Export`.

`test/bulk.test.ts`: `the format changes the extension`, but not a name that the user typed without one of the two; `an existing file asks` (`matches.jsonl exists. Replace it?` with `Replace` and `Cancel`); `the result is told after the dialog has closed` (`Exported 1,234 records to PATH`, and `, 3 broken records left out`); `an export can be stopped` (`Exporting…`, `Cancel`); `an error stays in the dialog` (`no_space`, `write_failed`, `outside_root`); `read only offers a download`; `a download is a link` (`/download/ID`, clicked once by the page).

*Task 6: what phase 1 left.*

| Test | Input | Result |
|---|---|---|
| `go to first makes it current` | `first`; `last` | the first record is the current line; `last` does not change it (UI reference, section 9) |
| `a zoomed container shows a percentage` | `Place::indexed` is 0.4; `null` | `indexing 40%`; `indexing` as before |
| `the top bar fits in 380 pixels` | widths 380 and 320 | the path is cut with `…`; no two controls overlap. happy-dom knows no layout, so the test checks the classes, and 2g measures the boxes in a browser |
| `a picked list behind the cut can be zoomed` | a closed record above 4 KiB, the picked value begins before the cut and ends behind it | `Zoom in` is offered. If the value turns out to be empty, the container without records opens |

**Decisions left to the package:** whether the marks on the scrollbar are elements or a canvas; how the note above the first row keeps the rows in place.

**Pitfalls**

- Records can come above the top row while a backward search runs. The top row stays where it is.
- The policy of the page has no `worker-src`, so `script-src 'self'` decides: the worker must be a file of its own, made with `new Worker(new URL('./markworker.ts', import.meta.url), { type: 'module' })`, never a `blob:` or `data:` address. See that the build has it under `assets/`.
- `view.count` comes ten times a second. It must not make the rows be drawn again.
- A value behind the cut is not in the page. `conditionsFor` gets the kind `part` for it; `Copy value` works as in phase 1.
- `session.goTo` is in `session.ts`; what `first` does is decided in the function `goTo` in `dataview.ts`, which is yours.

**Done when** the four checks in `web/` pass, and the page was looked at in the demo with `filtering` steps in both themes. Serves acceptance points 2, 3 and 4 on the side of the page.

**Model:** Opus. **Needs:** 2w. **Starts from:** `main` after wave 2. **Branch:** `claude/p2-2e-count-and-marks`.

**Must not:** see "Rules for every package".

## Package 2g: Joining

**Goal:** the real program and the real page work together in three browsers, the demo server says the same as the program, and each acceptance point is checked or handed to the owner with exact steps.

**Read first:** spec, sections 17, 18 and 19 (phase 2); in this plan "Acceptance" and "Spec coverage"; the reports of all packages before you; `docs/superpowers/plans/2026-12-23-bigjson-phase-1-1i-joining.md`.

**Files**

- Change: `web/contract/{contract.test.ts,servers.ts}`, `web/e2e/{program,page}.ts`, `web/e2e/{keys,safety,open}.spec.ts`, `.github/workflows/e2e.yml` (only if the time limit needs it), `README.md` (how to filter and export)
- Create: `web/e2e/{filter,export}.spec.ts`
- May mend: any file, when one of your tests shows a fault that lies between two packages. Each such change is a commit of its own and is named in the report. A fault that needs a new design goes back to the coordinator.

**Interfaces**

- Consumes: everything.
- Produces: the proof for the acceptance.

**First step:** write your task list to `docs/superpowers/plans/2026-12-23-bigjson-phase-2-2g-joining.md`, commit it, then work test-first ("Rules for every package").

**Tasks**

*Task 1: both servers say the same.* In `web/contract/contract.test.ts`:

| Test | Input | Result |
|---|---|---|
| `filtered windows are equal` | ten conditions that both know, on `events` and `orders`, from both ends | equal records and `end` |
| `the last count is equal` | the same | equal `matched`, `total`, `broken` |
| `refused filters have the same code and span` | `level ==`, `(a == 1`, `a matches /(/` | equal |
| `an analysis is equal` | ten texts with a cursor | equal tokens and equal labels of the completions |
| `suggestions are of the same groups` | `users` | the same texts for `values` and `missing` |
| `the history is equal` | the three keys | equal lists |

*Task 2: end to end.* `filter.spec.ts` and `export.spec.ts`, with the real program:

| Test | Steps | Result |
|---|---|---|
| `filters by typing` | `/`, `lev`, accept, ` == "error"`, `Enter` | only such records; the count ends; the marks on the scrollbar are there |
| `keeps the record on top` | scroll to the middle, filter, clear | the top row is the same record, or the next one that matches |
| `finds one match at the end` | a file of 2 GiB whose last line alone matches, filter from the top | `searching…` with a growing number, then the record; the progress in the status bar |
| `stops a search and a count` | the same file; `Cancel` while it counts | `counting stopped at N%` |
| `scrolls while it counts` | the same file, 200 wheel events during a count over a filter that finds many | every window within the limit of the test (1 second); the times go into the report |
| `uses a suggestion and adds another` | a chip, then one with Shift | both conditions with `and` |
| `filters by a value and shows it in context` | `Filter by this`, then `Show in context` | the row stays at its height |
| `keeps the history` | two filters, a star, a new start of the program, `Clear history` | as said |
| `shows an error with its column` | `level ==`, `Enter` | the message with `(column 9)`; the records stay |
| `filters an object` | `$key contains "a"` in `orders.json` | the members |
| `follows a growing file under a filter` | 5 lines added, 2 match | the count is 2 higher |
| `exports lines` | the filter, `Export…` to a path | the lines of the file = the count on the screen |
| `exports an array` | the same as a JSON array | items + left out = the count |
| `downloads the matches` | `Download`; again with `--read-only` | a file with the same lines; no `Export` button |
| `asks before it replaces` | the same path twice | the question; `Replace` |
| `fits a narrow window` | 380 px | no two elements of the top bar overlap |
| `the texts of a filter are text` (`safety.spec.ts`) | a file with HTML in names and values, filtered, in the strip, the card, the history | shown as text; no violation of the policy |
| `a hostile pattern does not hold the page` | a record whose `msg` is 4,000 times `a`, opened so that the whole text is on the screen, the filter `msg contains "a" or msg matches /.*.*.*.*x/`; then `/` and a letter | the letter stands in the input within 2 seconds; the plain text is marked; no violation of the policy. In Chromium and Firefox also the note `Matches of the pattern are not marked`; WebKit may give up such a pattern by itself |
| `marks what a pattern finds` | `msg matches /a+/` | the marks are there in all three browsers, so the worker is allowed by the policy |
| `every shortcut` (`keys.spec.ts`, there already) | the list has the new keys | each does what it says |

*Task 3: the targets.* By hand on the machine of the session, 5 runs each, release build: a pass over a file of 2 GiB with a condition on two fields, one thread and all; 1,000 windows while it runs; the highest resident memory during the pass. The table goes into the report beside the targets of the spec.

**Decisions left to the package:** how the last line that matches is added to a generated file (planned: append it with the test program, not with `xtask`).

**Pitfalls**

- A file of 2 GiB is counted in a second or two. To press `Cancel` in time, the test uses the file from outside the page cache, as `drags to the end while indexing` does; it is skipped on macOS and Windows for that reason.
- The tests with 2 GiB run in all three browsers. Only if that run comes near half of its time limit of 45 minutes, they run in Chromium alone.
- `events` has records that differ between runs of the generator only by the seed; use seed 0.

**Done when** `npm run contract` and `npm run e2e` pass in three browsers, and every row of "Acceptance" has a result.

**Model:** Sonnet. **Needs:** all others. **Starts from:** `main` after wave 3. **Branch:** `claude/p2-2g-joining`.

**Must not:** see "Rules for every package".

## Acceptance

The commands run at the root of the repository, after `npm ci` and `npm run build` in `web/` and `cargo build --release -p bigjson -p xtask`.

| Point (spec, section 19) | In a cloud session | Not possible there, and who checks it |
|---|---|---|
| **1.** Every case of the Conditions cases file passes | `cargo test -p bigjson-core --test conditions`, by 2a-2 and in CI | nothing |
| **2.** While a count runs, scrolling stays within the target for windows (30 ms) | 2b-3 measures 1,000 windows during a count over 2 GiB; 2g runs `scrolls while it counts` and measures again with the page | The feel on a real computer. **The owner:** `cargo xtask gen --dataset events --size 10GB --out target/gen/10g.jsonl`, then `target/release/bigjson target/gen/10g.jsonl`. Type `latency_ms > 100` and `Enter`, and scroll at once with the wheel and the thumb. Expected: rows come as fast as without a filter |
| **3.** A filter with one match at the end of a 10 GB file finds it, shows progress and can be cancelled | 2g: `finds one match at the end` and `stops a search and a count`, with 2 GiB; the core tests `a_search_goes_on_until_it_finds_one` and `a_stopped_count_still_answers_windows` | The 10 GB file. **The owner:** `echo '{"needle":true}' >> target/gen/10g.jsonl`, open it as above, type `needle == true` and `Enter`. Expected: `searching…` with a growing number, `counting… N%` in the status bar, then the last record; the count ends with `1 match`. Do it once more after a new start and press `Cancel` in the middle. Expected: `counting stopped at N%`. Delete the file afterwards |
| **4.** Lines exported as JSONL equal the count; as a JSON array, items plus records left out equal the count | `the_lines_equal_the_count` and `items_and_left_out_equal_the_count` (2b-3); `exports lines` and `exports an array` (2g) | nothing |

The target "memory while filtering a 100 GB file under 300 MB" is measured by 2b-1 and 2g with 2 GiB. The memory of a pass does not grow with the file except for 1 bit for each record; the nightly run with 10 GB comes in phase 5.

Release 0.2 itself is no task of this plan. The coordinator plans it with the owner after 2g is merged.

## Spec coverage

| Spec | What | Package and task |
|---|---|---|
| 4 | `pass`, `save` (export part) in the core; the modules of the page | 2b-1; 2f; 2w, 2d, 2e |
| 6 | A pass that reads a chunk that is not indexed yet indexes it from the same bytes | 2b-1 2 |
| 6 | A nested container above 64 MiB is indexed in the same pass: that of the index, which a filter on a document always needs | 2b-1 3 |
| 6 | A pass goes on over the new part of a file that grew; passes stop after a change in place | 2b-1 5; 2b-3 4 |
| 8 The language | One implementation; tokens, error and completions for the editor; UTF-16 units; column = position + 1 | 2a (done); 2b-2 1; 2d 1 |
| 8 Testing one record | Checked and picked in one pass, never built in memory; the last of two keys counts | 2a-2 2, 3 |
| 8 Testing one record | Three-valued logic for broken records; matches only on true | 2a (done); 2b-1 5, 7 |
| 8 Testing one record | Above 64 MiB only `$line`, `$bytes`, `$key`; "2 records too large to test"; above 16 MiB one at a time | 2b-1 2, 5; 2b-3 4; 2e 1 |
| 8 Speed-ups | Skipping unparsed, exact | 2a-2 5; 2b-1 5, 8 |
| 8 Speed-ups | Only the named fields; all cores but one; a pass stops when its filter is replaced | 2a-2 2; 2b-3 1, 4 |
| 8 The pass, 1 | Nearest to the anchor first; re-orders on a jump | 2b-1 5; 2b-3 3 |
| 8 The pass, 2 | Which match, how many, density for each chunk; numbers within the chunk; only `$line` waits | 2b-1 4, 5 |
| 8 The pass, 3 | Density in 1,024 equal parts; marks on the scrollbar | 2b-1 6; 2e 1 |
| 8 The pass, 4 | Windows from finished chunks; their chunks go to the front | 2b-1 5; 2b-3 3 |
| 8 The pass, 5 | "So far" until every chunk is done | 2b-3 4; 2d 1 |
| 8 The pass | At most 1 bit for each record; the current and 2 earlier results; 256,000,000 bytes; oldest dropped first; those in use stay; reused only without a change | 2b-1 4, 5 |
| 8 The pass | Passes of several tabs take turns | 2b-1 5 |
| 8 The pass | No search or count limits; a search shows how many were checked and can be cancelled; a cancelled count tests only what windows need | 2b-1 5; 2b-3 3, 4; 2e 3 |
| 8 Field profile and suggestions | The eight groups of suggested conditions | 2c 1; 2d 4 |
| 8 Field profile and suggestions | `≈` unless the sample holds every record | 2d 4 |
| 8 Object containers | The filter works on the member's value, `$key` is its name; "Zoom in" in the strip | 2b-1 3; 2b-3 4; 2d 4 |
| 11 | Export: only matching records, to a path or a download, JSONL or JSON array | 2f 1, 2, 4; 2b-3 5; 2e 5 |
| 11 | A broken record as it is, or left out and counted; the dialog says it before, also while counting | 2f 1; 2e 5 |
| 11 | "With pending changes applied and without records marked deleted" | phase 3 |
| 11 | With `--read-only` only as a download | 2b-3 5; 2e 5 |
| 12 File access | For a file that does not exist yet, its folder is checked | 2f 3 |
| 12 Transport | `GET /download/<id>`: random, once, 60 seconds | 2f 4 |
| 12 Requests | `view.open` with a filter; `analyze`; `export`; `cancel` of a count, a search, an export | 2b-3 2 to 5; 2b-2 1 |
| 12 Requests | `profile.get` with suggestions; `total` and the numbers of a view | 2c; 2b-2 2 |
| 12 Rules for windows | `checked`; `end` in a view with a spec; pending windows | 2b-3 3; 2w 1, 2 |
| 12 Events | `view.count`, `view.records` | 2b-3 3, 4; 2w 1 |
| 12 Preferences | History with stars, 200, "Clear history"; the folded strip | 2s 2; 2d 3, 4 |
| 15 Modules | `filterbar`, `completion`, `suggestbar`, `conditions`, `statusbar`, `scrollbar`, `rowactions`, `bulk` | 2w; 2d; 2e |
| 15 Differences | Search and count without limits; filters in object containers; colours from the server; 1,024 marks; export writes a file; history stored; messages after the dialog closed; the shortcuts dialog | 2d 1, 3, 5; 2e 1, 5 |
| 15 Other rules | "Go to" under a filter; a lost connection opens the views again | 2b-3 4; 2w 3 |
| 17 | `filter` and `regex` with the column; the last results stay, dimmed | 2s 1, 4; 2b-3 4; 2d 1; 2e 3 |
| 17 | `internal` in a pass, with Try again; the server goes on | 2b-1 5; 2b-3 4; 2e 3 |
| 17 | `exists`, `write_failed`, `no_space`, `outside_root`, `read_only` for an export | 2f 2, 3; 2b-3 5; 2e 5 |
| 18 Core | "The evaluator against a reference evaluation"; "skipping records never changes a result" | 2a (done); 2a-2 5; 2b-1 7 |
| 18 Conditions | The cases file | 2a (done); 2a-2; 2w 1 |
| 18 Server | Protocol tests, security tests | 2b-2, 2b-3, 2f |
| 18 UI | Unit tests; three browsers; HTML as text | 2w, 2d, 2e; 2g 2 |
| 18 Large files | Benchmark of the pass | 2a-2 1; 2b-1 8 |
| 18 Targets | A pass at 300 MB a second for each core; a window within 30 ms; memory | 2a-2; 2b-1 8; 2b-3; 2g 3 |
| 19 | Packages 2b to 2f; the two traits that 2b extends | 2s 3 and 2b-1 (`Container`); 2a-2 5 (`Condition`) |
| 19 Open points | Which message carries the marks; two tabs overwrite the history | 2s 1, 2 |
| Conditions reference 9 | "Highlighting" | 2s 1; 2b-3 4; 2e 2 |
| Conditions reference 13 | Completion | 2a (done); 2b-2 1; 2d 2 |
| UI reference 3, 4, 5, 7, 9, 10, 13 | Filter bar, strip, states, "Filter by this", "Show in context", export dialog, status bar, keys, roles | 2w; 2d; 2e; 2g 2 |

**What phase 1 found, and where it goes**

| Finding | Goes to |
|---|---|
| `Picker` is slow with many names; `is_name` checks UTF-8 each time; the ignored test | 2a-2 2 |
| `any(items[*], …)` scans three times | 2a-2 3 |
| Two fans take time that grows with their pairs, and cannot be stopped | 2a-2 4 (can be stopped, no limit) |
| No limit for the regular expressions of a condition; `Reads.fields` grows with the square | 2a-2 6 |
| Copies for each level under `lower`, `upper`, `$raw` | "Not in phase 2" |
| 2 MiB of stack | 2a-2 6 (`STACK_BYTES`), 2s 4 (`runtime()`), 2b-2 1, 2b-1 (`tests/pass_support/`), 2b-3 1 |
| The caller answers for records that are too large | 2b-1 2, 5 |
| `not in` over a fan with a "no number" | "Questions for the owner" |
| `read_value` and `draw` read into the next line; `document` cannot be cancelled | 2b-1 1; 2b-3 6 |
| The profile loses nested fields; nothing says what is left out or estimated | 2c 2, 3; 2s 1; 2b-2 2; 2d 5 |
| A later tab does not learn of a failed index | 2b-2 3 |
| The profile is not taken again when a file grows | 2b-2 4 |
| `progress_is_not_too_frequent` measures time | 2b-2 5 |
| No percentage for a zoomed container | 2s 1; 2b-2 5; 2w 3; 2e 6 |
| "Go to" `first`; the top bar at 380 px; "Zoom in" behind the cut | 2e 6 |
| Port 4190 | "Questions for the owner" |
| Tests that slept and then judged | "Rules for every package" |

## Not in phase 2

| What | Where it comes, or why not |
|---|---|
| Filters over pending changes, inserted and deleted records; counts that adjust after a change; "Show in context" for records that no longer match | phase 3. The pass takes `rev` already |
| Set, remove, rename, delete for all matches; the menu `Bulk edit ▾` | phase 3 |
| `$line` of an inserted record | phase 3; the engine knows it already |
| The profile again after a bulk change and Save | phase 3 |
| `Schema check`, its switch, `schema.infer`, exports of a schema check | phase 4 |
| A limit for the pairs of two fans | Not needed: a pass, a window and an export can be stopped |
| Fewer copies of a text under nested `lower`, `upper` and `$raw` | Not needed: 200 levels bound it, and nobody writes more than two |
| The comparison of memory allocators for musl, which 1i could not do | It needs a machine with the musl target and a C compiler. The coordinator can give it to a session of its own at any time; phase 5 at the latest, because threads that test records allocate |
| Saving results of a pass between runs | Not in the spec |
| The nightly run on 10 GB, fuzzing of the conditions parser, contrast at WCAG AA | phase 5 |
| Another default port | It waits for the owner |
| Publishing 0.2 | after 2g, with the owner |

## Questions for the owner

This plan goes on with the proposed answers. Another answer changes only the package named.

| # | Question | Proposed answer | Changes |
|---|---|---|---|
| 1 | `not in` over several values. The Conditions reference says in 5.4 that `not in` is always the opposite of `in`. In 14.1 it says that every test with a "no number", such as the result of a division by zero, is false, `not in` included. So when an array gives one "no number" and no value of the list, both `in` and `not in` are false. Which rule wins? | 14.1, as it is built: a calculation that failed proves nothing. 5.4 gets the words "except with a "no number", see 14.1" | the text of the Conditions reference; else one line in 2a-2 |
| 2 | bigjson starts at port 4190, and Firefox and Safari refuse this port: it is on their list of blocked ports. Users of these browsers see an error page at the first start. Which port? | A range that no browser blocks, decided apart from this plan. Nothing in this plan depends on it, but release 0.2 should not go out with it | nothing here |
| 3 | The preview has a button `Bulk edit ▾` whose menu holds four changes and the export. In 0.2 only the export exists. What does the button say? | `Export…`, which opens the dialog at once; in 0.3 it becomes `Bulk edit ▾`. The switch `Filter` / `Schema check` comes with 0.4 | 2e |
| 4 | The preview's dialog has `Cancel` and `Export`. The spec wants a path or a download. How does the user choose? | A third button, `Download` | 2e |
| 5 | An object container is exported: are the names of the members kept? The spec says "one record per line", and a member's value is its record | Only the values. The names would need an object as the output, which is no list. If they are wanted, a third format `JSON object` can follow | 2f |
| 6 | May an export replace a file that is open in bigjson, after the question "Replace it?" | No, never: the export holds only a part of the file. The user gets a message and chooses another name | 2b-3 |
| 7 | How many regular expressions may one filter have? Each takes memory, up to 10 MiB | 100, with the message "This filter has more than 100 regular expressions" | 2a-2 |
| 8 | Files with more than 10,000 different names at the top: which fields are listed? | At most 8,000 of the record's own names, so that nested fields have room, and the note "Only a part of the fields is listed." A flat table keeps up to 10,000 columns | 2c, 2d |
| 9 | The spec names `roaring` for the matches and also says "at most 1 bit per record". For the small chunks of a pass its form can take more | A small form of our own, and no new crate | 2b-1 |
| 10 | A download needs the whole file on the disk of the server before the browser gets it, because the answer tells how many records it has. So it needs the space twice for a moment | Accepted. Writing to a path needs it only once | 2f |
