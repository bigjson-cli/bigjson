# bigjson phase 2x: Sessions and field indexes — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The user keeps work in named sessions that remember files, filters, places and indexes, and indexes the fields of his choice, so that filters on them answer without reading the file. All of it is managed in the page.

**Architecture:** A field index is one column for each field and each 4 MiB chunk of the file. The evaluator of the pass runs on these columns, so an index has no operators of its own, and the pass itself reads what the columns cannot decide. A session is a folder with one state file, a lock, and one folder of indexes for each file; the server has at most one open and shares it among all browser tabs. The page gets a session menu, a dialog for sessions, a panel for indexes and a dialog for storage, built against the demo server.

**Tech Stack:** as in phase 2. No new crate and no new npm package. The lock is `File::try_lock` of the standard library. Rust 1.96.0 (edition 2024).

## What field indexes are worth

Measured with a throwaway prototype of this design (columns, summaries, sets of results; without checksums, seals and the bookkeeping of the passes, which will cost a little), on generated `events` data, on a cloud machine with 4 virtual cores (Intel Xeon, 2.1 GHz), Linux, release build, file and indexes in the memory of the system unless it says otherwise. "Pass" is a walk over all chunks with today's engine on 4 threads, its short cut for plain texts included.

| Filter on 1 GB (2,953,052 records) | Pass | With an index |
|---|---|---|
| `level == "error"` | 87 ms | 6 ms |
| `level != "info"` | 504 to 666 ms | 6 to 9 ms |
| `level in ["warn","error"] and latency_ms > 1000` | 552 ms | 18 ms |
| `ts >= 2026-12-15 and ts < 2026-12-16` | 802 ms | 3 ms |
| `latency_ms > 5000` | 577 ms | 17 ms |
| `trace_id == "…"`, one record | 76 ms | 3 ms |
| `user.id startswith "da28"` | 89 ms | 73 ms |
| `path matches /orders.10\d\d$/` | 698 ms | 35 ms |
| `level == "error" and msg contains "lock"`, `msg` not indexed | 90 ms | 62 ms |
| `level == "error" or msg contains "lock"`, `msg` not indexed | 128 to 153 ms | 101 to 145 ms |
| `msg contains "lock"`, `msg` not indexed | 98 ms | the same; no index is used |

| Filter on 10 GB, 4 threads | Pass | With an index |
|---|---|---|
| `level != "info"`, both read from the disk (2 GB a second) | 9.5 s | under 0.3 s, on 1 thread |
| the same, in memory | 5.9 s | 62 ms |
| `level == "error"` | 0.9 s | 69 ms |
| five minutes of `ts` | 7.2 s | 10 ms |
| `path matches …` | 6.9 s | 0.3 s |
| `user.id == "…"`, 1,433 records | 0.7 s | 0.3 s |

| Building an index, 1 GB | 1 thread | 4 threads | Size |
|---|---|---|---|
| `level` (4 values) | 3.1 s | 0.55 s | 3 MB |
| `latency_ms` (numbers) | 2.1 s | 0.68 s | 8 MB |
| `path` (text) | 2.1 s | 0.72 s | 22 MB |
| `ts` (timestamps) | 2.8 s | 0.96 s | 95 MB |
| `user.id` (ids) | 3.8 s | 0.84 s | 98 MB |
| six fields at once | 6.5 s | 1.7 s | 231 MB |
| for all fields of a file together, once | | | 12 MB |

**In plain words.** Field indexes pay off for files from a few GB on, and most of all for files that are larger than the memory: there a filter costs reading the whole file from the disk, and an index costs between a thirtieth and a hundredth of that. They pay off for few-valued fields, numbers and dates most, for ids and patterns less. **They do not pay off** below 256 MiB, where a pass takes 0.03 to 0.21 seconds; for a filter that searches the whole record or a field without an index, alone or with `or`; and little for texts that the pass finds by a plain search anyway, such as `level == "error"` on 1 GB: 87 ms is instant already. For a **rare literal text**, such as `user.id startswith "da28"`, an index saves no computing time at all (a second measurement on one thread: 603 ms with, 597 ms without), because the pass already skips records without the text: there the gain is only that less is read from the disk. An index on ids or timestamps takes about a tenth of the file. So they are never made by themselves.

An independent review built a prototype of its own and measured on 1 GB, one thread, on a busy machine: `level != "info"` 3.3 ms against 1.99 s; `latency_ms > 5000` 103 ms against 2.38 s; one day of `ts` 840 ms against 2.61 s **without** summaries, which shows what the summaries are for.

A sorted list of all values for the whole file was measured as the alternative: 0.8 s for `level` and `ts` and 1.5 s for `user.id`, all in memory (365 MB for 1 GB; a larger file needs a sort on the disk), 33, 91 and 125 MB. It is not smaller, and it does not follow a growing file by itself.

**Exactness.** The prototype was compared with the pass on 780 random conditions over generated files with mixed types, doubled names, broken lines and long numbers: no difference at the end. On the way this found one mistake, which is now a named test of package a. The random files were not hard enough all the same: the review found by reading that a summary was asked about paths **inside** an indexed field, and about values too long to keep, which gives wrong results. Both are named tests now. It also showed that a test file must have chunks with only one to three different values: on well mixed files a border that was broken by hand went unnoticed.

**Saved record indexes.** Opening 10,000 files of 10 KB takes 0.12 s, with indexing 1.17 s, with a saved index for each 0.23 s, and saving costs 0.15 s once. 1,000 files of 1 MB: 0.12, 0.54 and 0.12 s. So below 1 MiB a saved index is worth less than a tenth of a millisecond for each file, and none is saved.

## Global Constraints

- Product and command: `bigjson`. Crates: `bigjson-core` (a library with no network and no async code) and `bigjson` (the program). `design/mockup/` holds the approved preview and is never changed.
- The design spec is the authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`, above all its sections 8a and 14a. Where this plan and the spec disagree, stop and report it. No package changes the spec or the two references.
- Rust: edition 2024, toolchain 1.96.0 as pinned in `rust-toolchain.toml`. `unsafe` code is forbidden by the workspace lints, so there is no memory map.
- No new crate and no new npm package. `Cargo.lock` and `web/package-lock.json` do not change.
- Every number that the spec fixes is a constant in `crates/bigjson-core/src/limits.rs`. Package s puts all numbers of this phase there, so no other package changes that file. A limit that only protects the program is a private constant of its module.
- Before every commit that touches Rust, these pass: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Before every commit that touches `web/`, these pass, run in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.
- The files under `web/src/protocol/` are generated with `cargo protocol-types` and are never edited by hand.
- Text files have LF line ends. A test file whose exact bytes matter is written by its test, or lies in a folder named `fixtures`.
- No personal data in code, tests or documents: no person's name, no e-mail address outside `example.com`-style domains, no home folder path.
- Commits: one for each step that says "Commit". The message is one line in the imperative with a prefix (`feat:`, `fix:`, `test:`, `chore:`, `docs:`) and carries no attribution trailer of any tool.
- English only, in code, comments, messages and documents.

---

## How to read this plan

This plan holds no production code. It fixes what crosses the border between two packages, and names every test with its input and its result.

- **You are one session with one package.** Read "Global Constraints", "Rules for every package", "Seams" and your own section. The other sections are for your neighbours.
- **First you write your own task list** (see "Rules for every package"), then you work through it test-first.
- **Your work ends with a pushed branch and a report.** You open no pull request. The coordinator (the session that started the packages) opens it, has it reviewed by a separate session on Opus, sends the findings back to you, and merges it with a merge commit.
- "Spec" is `docs/superpowers/specs/2026-12-23-bigjson-design.md`. "UI reference" and "Conditions reference" are the two documents beside it. "Phase 2 plan" is `docs/superpowers/plans/2026-12-23-bigjson-phase-2-filter.md`.
- "Decision:" marks a point that the spec leaves open and that this plan settles.
- **Package 2h of phase 2** (on `main` since `edec165`) brought `--from-file`, `--from-dir`, `--from-pipe` and the list for many files. What this plan uses of it, all in `crates/bigjson/`:

  | Name | What for |
  |---|---|
  | `cli::{Sources, Source, Input}`, `Options::sources` | What the command line names, in its order |
  | `sources::steps`, `sources::Step` | The files that these name. e1 adds the origin of each to `Step::Open` |
  | `open_all`, `SpareHandles`, `in_short` in `server.rs` | Opening many files with 64 handles kept back, and telling failures in short |
  | `pipe::{follow, Place, DeletedAtEnd}`, `Browser::begin_named_copy`, `remove_copy` | The copy of standard input, and what deletes it |
  | `Files::{set_own_copy, own_copy_is_complete, write_own_copy, report}` | The open copy while it grows |
  | `OpenFile::input` (`arriving`, `ended`) | How the page knows it |
  | `lock_file` in `folders.rs`, `NamedCopy::lock` | Outside of sessions: keeps another bigjson from deleting the copy of standard input |
  | `Files::tell_files_soon` | One list for the files that are closed within 20 ms |
  | `Store::add_all_recent` | Recent files in one write |
  | `Session.closeAll`, `closeFiles` in `sidebar.ts`, `#file-search`, `#close-listed` | Closing many files, with one question |

**Words of this plan**

| Word | Meaning |
|---|---|
| session | A named session of the user, spec section 14a. In code: `saved_sessions` in Rust, `saved` in TypeScript. The Rust module `session` and the TypeScript class `Session` are one browser tab, as before |
| column | The values of one field in the records of one chunk |
| summary | What is known of a column without reading it |
| records part | Start, size and state of each record of a chunk, kept once for all fields |
| final chunk | A chunk that cannot change any more: see package d |
| open record | A record about which the columns cannot decide |
| run number | What `IndexFolder::stamp` gives: it ties a piece of an index to the run that wrote it |
| held file | A file of a session that somebody else made, which the user has not allowed yet |

## Map

| Package | Files it owns | Needs on `main` | Model | Branch |
|---|---|---|---|---|
| **s** Seams | core: `src/limits.rs`, `src/error.rs`, `src/lib.rs`, new stubs `src/{saved,column,fields}.rs` and `src/cond/columns.rs`, `tests/{errors,interfaces,limits}.rs`, new `tests/usage_saved.rs`; `crates/bigjson/`: `src/protocol.rs`, `src/protocol/`, `src/failure.rs`, `src/lib.rs`, new stub `src/saved_sessions.rs`, `tests/protocol/`, `tests/typescript/`, `tests/requests.rs`; `web/src/protocol/`; the listed lines of its section | phase 2, 2h | Opus: every other package builds on these signatures | `claude/p2x-s-seams` |
| **a** Columns and conditions | core: `src/column.rs`, new `src/column/`, `src/cond.rs`, `src/cond/`, new `tests/usage_columns.rs`, new `benches/columns.rs`, core `Cargo.toml` (`[[bench]]` only) | s | Opus: a wrong short cut loses records without a sign | `claude/p2x-a-columns` |
| **b** Saved record indexes, whole chunks | core: `src/saved.rs`, `src/source.rs`, `src/jsonl.rs`, `src/jsonl/`, `src/doc.rs`, `src/doc/`, `src/pass.rs`, `src/pass/`, `tests/usage_pass.rs`, `tests/pass_property.rs`, `tests/pass_support/`, `tests/doc_property.rs`, `tests/container.rs`, `tests/usage_saved.rs` | s | Opus: threads share the pass, and a stale index gives wrong records | `claude/p2x-b-saved-indexes` |
| **c** Sessions on the disk | `crates/bigjson/`: `src/saved_sessions.rs`, new `src/saved_sessions/`, `src/folders.rs`, `tests/folders.rs` | s | Opus: it reads files that somebody else may have written, and must lose nothing in a crash | `claude/p2x-c-session-store` |
| **w** Tab state and demo server | `web/`: `src/session.ts`, `src/files.ts`, `src/layout.ts`, `src/panels.ts`, `src/limits.ts`, `src/demo/`, new `src/savestate.ts`, new stubs `src/{sessionspanel,indexpanel,storagepanel}.ts`, new `src/styles/{sessions,indexes}.css`, `index.html`, `demo.html`, and the tests of these modules; only the signature lines of `src/{help,sidebar,statusbar,topbar}.ts` | s | Opus: files, views and places end and begin in every order | `claude/p2x-w-tab-state` |
| **d** Field indexes on the disk | core: `src/fields.rs`, new `src/fields/`, new `tests/usage_fields.rs`, new `benches/fields.rs`, core `Cargo.toml` (`[[bench]]` only) | a, b | Opus: threads write one file, and half-written parts must never be used | `claude/p2x-d-field-indexes` |
| **e1** Sessions from the command line | `crates/bigjson/`: `src/cli.rs`, `src/server.rs`, `src/server/{program,testing,work}.rs`, `src/files.rs`, `src/files/{hub,track,watch}.rs`, new `src/files/restore.rs`, `src/session.rs`, `src/session/{requests,tab}.rs`, new `src/session/saved.rs`, `src/browse/{access,upload}.rs`, `src/sources.rs`, `src/pipe.rs`, `src/prefs.rs`, `tests/{cli,start,security,access,prefs,requests,sources,pipe}.rs`, `tests/support/`, new `tests/sessions.rs` | b, c | Opus: paths from a session are a security boundary, and a stale index gives wrong records | `claude/p2x-e1-command-line` |
| **e2** Switching, sessions from open files, storage | `crates/bigjson/`: `src/server.rs`, `src/server/{testing,work}.rs`, `src/files.rs`, `src/files/{hub,track,restore}.rs`, `src/session.rs`, `src/session/{requests,saved,tab}.rs`, `src/pipe.rs`, new `src/session/storage.rs`, `src/browse.rs`, `src/browse/{access,upload}.rs`, `tests/{security,requests,upload,sessions}.rs`, `tests/support/`, new `tests/{switching,storage}.rs` | e1 | Opus: switching ends and starts everything, in every order | `claude/p2x-e2-switching` |
| **f** Sessions and storage in the page | `web/`: `src/sessionspanel.ts`, `src/storagepanel.ts`, `src/sidebar.ts`, `src/topbar.ts`, `src/banner.ts`, `src/openfiles.ts`, `src/help.ts`, `src/styles/sessions.css`; `e2e/keys.spec.ts` (the list of keys) | w | Sonnet | `claude/p2x-f-sessions-page` |
| **g** Indexes in the page | `web/`: `src/indexpanel.ts`, `src/statusbar.ts`, `src/styles/indexes.css` | w | Sonnet | `claude/p2x-g-indexes-page` |
| **h** Field indexes in the server | `crates/bigjson/`: new `src/files/indexes.rs`, `src/files.rs`, `src/files/{hub,track,passes,watch,restore}.rs`, `src/session.rs`, `src/session/{filter,requests,saved,storage}.rs`, new `src/session/indexes.rs`, `src/server/testing.rs`, `tests/{filter,requests,sessions,storage,switching}.rs`, new `tests/indexes.rs` | d, e2 | Opus: builds, filters, growth and switching meet here | `claude/p2x-h-server-indexes` |
| **j** Joining | `web/contract/`, `web/e2e/`, `README.md` | all of the above | Opus: its faults lie between threads, tabs and two programs | `claude/p2x-j-joining` |

"Core" is `crates/bigjson-core/`. In `web/`, a package owns the test file of each module it owns: `test/<module>.test.ts`.

```text
phase 2 and 2h on main
      |
      |  WAVE 1
      +--> s     seams ------------------------------+
                                                     v
      +----------------------------------------------+
      |  WAVE 2 (four sessions at the same time)
      +--> a     columns and conditions      (s) ----+
      +--> b     saved record indexes, pass  (s) ----+
      +--> c     sessions on the disk        (s) ----+
      +--> w     tab state and demo          (s) ----+
                                                     v
      +----------------------------------------------+
      |  WAVE 3 (four sessions at the same time)
      +--> d     field indexes on the disk   (a, b) -+
      +--> e1    sessions, command line      (b, c) -+
      +--> f     sessions in the page        (w) ----+
      +--> g     indexes in the page         (w) ----+
                                                     v
      +----------------------------------------------+
      |  WAVE 4
      +--> e2    switching, storage          (e1) ---+
                                                     v
      +----------------------------------------------+
      |  WAVE 5
      +--> h     field indexes in the server (d, e2) +
                                                     v
      +----------------------------------------------+
      |  WAVE 6
      +--> j     joining and acceptance
```

**Handovers.** Two packages of one wave never own the same file. These files change hands between waves:

| File | Wave 1 | Wave 2 | Wave 3 | Wave 4 | Wave 5 |
|---|---|---|---|---|---|
| core `src/pass.rs`, `src/pass/state.rs`, `src/jsonl.rs`, `src/doc.rs`, `src/source.rs`, `src/saved.rs`, `tests/usage_saved.rs` | s (listed lines) | b | | | |
| core `src/cond.rs` | s (one `mod` line, stub) | a | | | |
| core `Cargo.toml` (`[[bench]]` only) | | a | d | | |
| `src/folders.rs`, `src/saved_sessions.rs` | s (listed lines, stub) | c | | | |
| `src/files.rs`, `src/files/{hub,track}.rs`, `src/session/requests.rs`, `src/session.rs`, `src/server/testing.rs` | s (listed lines) | | e1 | e2 | h |
| `tests/requests.rs` | s | | e1 | e2 | h |
| `src/files/{restore,watch}.rs`, `src/session/saved.rs`, `tests/sessions.rs` | | | e1 | e2 (not `watch`) | h |
| `src/server.rs`, `src/server/work.rs`, `src/browse/access.rs`, `tests/security.rs`, `tests/support/` | | | e1 | e2 | |
| `src/browse/upload.rs`, `src/pipe.rs`, `src/session/tab.rs` | | | e1 | e2 | |
| `src/session/storage.rs`, `tests/{storage,switching}.rs` | | | | e2 | h |
| `src/files/passes.rs`, `src/session/filter.rs` | s (listed lines) | | | | h |
| `web/src/{help,sidebar,topbar}.ts` | | w (signature lines) | f | | |
| `web/src/statusbar.ts` | | w (signature lines) | g | | |
| `web/src/{sessionspanel,storagepanel}.ts`, `web/src/styles/sessions.css` | | w (stubs) | f | | |
| `web/src/indexpanel.ts`, `web/src/styles/indexes.css` | | w (stubs) | g | | |

`web/e2e/keys.spec.ts` belongs to f alone, with the steps for the two new keys.

**Between two waves**

- The coordinator merges the pull requests of a wave with a merge commit, each after its review.
- The owner wants no test runs on GitHub: the workflows are off. So after the last merge of a wave the coordinator, or a session that it starts for this, runs all checks of "Global Constraints" on `main`, once, and the next wave waits for the result.
- If a check fails, the fault lies between two packages. The coordinator starts a repair session with a branch of its own, `claude/p2x-repair-<n>`, and the next wave waits for it.
- After wave 3, `main` has pages for sessions and indexes that the program does not answer yet; after wave 4 only `index.*` is missing: it answers `internal`, "This version of bigjson cannot do this yet." No release is made from `main` in between.

## Rules for every package

**Start.** You start from `main`, at the commit that your brief names, on the branch of the map. You push only that branch. You never merge or rebase another session's branch into yours. If something that you need is not on `main`, stop and report it.

**First step, the same for all.**

- [ ] Write `docs/superpowers/plans/2026-12-24-bigjson-phase-2x-<id>-<short name>.md`, with `<id>-<short name>` as in the branch name, for example `2026-12-24-bigjson-phase-2x-a-columns.md`. It holds your tasks in order, each with its tests by name, input and expected result, and the files it touches. It holds no production code.
- [ ] Add your answers to the points under "Decisions left to the package".
- [ ] Commit it: `docs: add the task list of package <id>`.
- [ ] Work through it test-first: write the test, see it fail, write the code, see it pass, commit.

**Commits and pushes.** The brief of your session says how the identity of the author and committer is set. You never change it otherwise, and you change no other git setting. You push **once, at the end**, after all your local checks have passed. You start no workflow.

**Tests.** A test named in this plan exists under exactly that name. You may add tests. If you think that a given test is wrong, stop and report it.

- **Tests decide by state, not by time.** A test never sleeps and then judges. It waits for the event, the answer or the state it needs, with a long limit, and then looks at what it got. That nothing happens is shown by something that must come after it: send a further request and see that its answer comes first. Where a time of the spec matters (1 second, 5 seconds, a minute), the module takes a clock or an interval from its caller, and the test turns it.
- **Every test must be able to fail.** See it fail before the code is there. A test of a rule that the code already keeps is tried once with the rule broken by hand; say so in your report. For each border in a short cut of package a and d this is a duty: break it by hand, see the property test fail, put it back.
- **A test with threads or servers fails, it never hangs.** Every wait has a limit (`PATIENCE` in `crates/bigjson/tests/support/` and in `crates/bigjson-core/tests/pass_support/`, 20 seconds), after which the test ends with a message that says what it waited for.
- To hold a thread at a certain point, a test uses a gate: `testing::{Gate, PassGate}` in the server, a `ReadAt` of its own that blocks in the core, `DemoOptions` in the page. It opens the gate also when it fails.
- **Whatever a field index answers is compared with the full pass**, never with a list written by hand alone.
- A test of a speed is a benchmark and not a test: `cargo bench`, run by hand, its table in the report.
- A test of `crates/bigjson` writes the files that it needs itself, into a temporary folder, and gives the server folders of its own (`Folders::under`). It never runs `cargo xtask gen`.

**Threads.** A thread that compiles, analyses or tests conditions, also on columns, has a stack of `cond::STACK_BYTES`.

**Locks.** No file is read or written, and no `RecordTest`, `News` or `ReadAt` is called, while a lock of the passes or of the hub is held.

**Done.** Before the push, run the checks of "Global Constraints" for what you touched. Your report says: what was built, every decision, what could not be checked, what you found in a file of another package, and the measured numbers if your section asks for them, with the machine.

**You must not:** open a pull request, push to `main` or to another branch, merge, tag, release or publish; start a workflow; change a git setting, except the identity as your brief says; change anything in `docs/superpowers/specs/` or `design/mockup/`; edit a file under `web/src/protocol/` by hand; change a file that another package owns, unless your section says so; add a crate or an npm package. If a type of the protocol or a signature under "Seams" must change, stop and report it: several packages build on it.

## Seams

These are the interfaces between packages. Names, signatures and meanings are binding. Bodies, private fields and further private items are up to the package. If a signature cannot work, stop and report it.

All of them were compiled on 2026-12-24 against the start commit of this plan: the Rust ones with `todo!()` bodies under `cargo check --workspace`, the TypeScript ones with `tsc` and the strict options of `web/tsconfig.json`. A type written `{ /* private */ }` has fields of its package's choice.

### Limits (`limits.rs`, written by s)

```rust
/// A file of this size or more has its record index saved in its session, and so has
/// a container of this size in a document (spec section 6, "Index cache").
pub const SESSION_INDEX_MIN_FILE_BYTES: u64 = MIB;
/// Least time between two saves of the index of a file that keeps growing (spec
/// section 6, "Index cache").
pub const SESSION_INDEX_SAVE_INTERVAL: Duration = Duration::from_secs(60);
/// Longest name of a session, in characters (spec section 14a).
pub const SESSION_NAME_MAX_CHARS: usize = 64;
/// Most files of a session: as many as can be given at once, because each keeps a
/// handle (spec section 20).
pub const SESSION_FILES_MAX: usize = SOURCE_FILES_MAX;
/// Largest state of a session (spec section 20).
pub const SESSION_STATE_MAX_BYTES: u64 = 64 * MIB;
/// Containers of one file whose place a session remembers (spec section 14a).
pub const SESSION_PLACES_MAX: usize = 20;
/// Most time until a change of the files, the name, the indexes or the history of a
/// session is written (spec section 14a).
pub const SESSION_WRITE_DELAY: Duration = Duration::from_secs(1);
/// Least time between two writes of what is on the screen (spec section 14a).
pub const SESSION_VIEW_INTERVAL: Duration = Duration::from_secs(5);
/// The page sends what it shows this long after the last change (spec section 12).
pub const SESSION_VIEW_DELAY: Duration = Duration::from_secs(2);
/// A folder of a new session that nobody has changed for this long was left behind by a
/// crash (spec section 14a).
pub const SESSION_LEFTOVER_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// A session that was not opened for this long has unused indexes (spec section 14a).
pub const SESSION_UNUSED_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// Smallest container whose fields can be indexed (spec section 8a).
pub const FIELD_INDEX_MIN_BYTES: u64 = 256 * MIB;
/// Most indexed fields of one container (spec section 8a).
pub const FIELD_INDEXES_MAX: usize = 16;
/// Most bytes that all field indexes take together. The spec writes GB, so this is
/// decimal (spec section 8a).
pub const FIELD_INDEXES_MAX_BYTES: u64 = 50_000_000_000;
/// A longer JSON text of a value is not kept in an index (spec section 8a).
pub const FIELD_VALUE_MAX_BYTES: usize = 1_024;
/// An index that takes more than this share of the chunks it covers is given up...
pub const FIELD_INDEX_MAX_SHARE: f64 = 0.5;
/// ... once it covers this many chunks (spec section 8a).
pub const FIELD_INDEX_MIN_CHUNKS: u64 = 64;
/// Fields that a view names in `unindexed` (spec section 12).
pub const UNINDEXED_FIELDS_MAX: usize = 4;
```

`web/src/limits.ts` gets `SESSION_VIEW_DELAY`, `SESSION_VIEW_INTERVAL` and `SESSION_PLACES_MAX` (package w).

### Core: errors (`error.rs`, written by s)

One variant more, with the code `IndexRefused` (`index_refused`) before `ErrorCode::Internal`. `again` in `src/pass/state.rs` copies it, and also `NoSpace` and `Write`, which it turns into `Fault` today: a build that ends for one of these reasons must say so.

```rust
/// An index that cannot be made or kept: too large for what it saves, or no room
/// for it. The reason is a whole sentence.
#[error("{reason}")]
IndexRefused { reason: String },
```

### Core: seals and folders of indexes (`saved.rs`; s writes `Seal` whole and `IndexFolder::{new, path, seal, sizes}`, b the rest)

```rust
/// The secret of this user, with which bigjson seals what it keeps in a session, for
/// one purpose. What has another seal was damaged, somebody else wrote it, or it
/// belongs to another place.
#[derive(Clone)]
pub struct Seal([u8; 32]);

impl Seal {
    pub fn new(secret: [u8; 32]) -> Self;
    /// The seal for a narrower purpose: SHA-256 of this secret, the lengths of both
    /// texts as 8 bytes each, little-endian, and the texts.
    pub fn within(&self, kind: &str, name: &str) -> Self;
    /// SHA-256 of the secret and the SHA-256 of `content`, one behind the other.
    pub fn of(&self, content: &[u8]) -> [u8; 32];
}

/// The folder in a session that holds the saved indexes of one file. Clones share
/// what they know of it.
#[derive(Clone)]
pub struct IndexFolder { /* private */ }

impl IndexFolder {
    /// Nothing is read or made here. `seal` is that of the file: see below.
    pub fn new(path: PathBuf, seal: Seal) -> Self;
    pub fn path(&self) -> &Path;
    pub fn seal(&self) -> &Seal;
    /// The state of the file for which the indexes were saved. `None` when there is
    /// none, or when its seal is wrong.
    pub fn identity(&self) -> Option<Identity>;
    /// The file is now in this state. `Lines` calls it itself after it has saved, with
    /// `Kept::Session`; the server calls it only for an empty folder.
    pub fn set_identity(&self, identity: &Identity) -> Result<(), Error>;
    /// The number of this run, for each piece of a field index that is written. The
    /// first call writes it down beside the identity, on the disk, before it returns.
    /// An error when there is no identity yet.
    pub fn stamp(&self) -> Result<u64, Error>;
    /// Whether a piece with this number, about bytes up to `end`, describes the file
    /// in the state of `identity`. `false` for a number that is not written down.
    pub fn believes(&self, stamp: u64, end: u64) -> bool;
    /// Drops all indexes: the file is another one now, or the user wants new ones.
    /// Gives the folder anew. Whoever still holds this one or a clone of it writes
    /// nothing any more, and is told nothing.
    pub fn clear(&self) -> Result<Self, Error>;
    /// Runs `write` unless the folder was cleared; then the answer is `None`. `clear`
    /// waits for those that run. Every change of a file below `path` goes through this.
    /// Several may run at once. `write` is short, and calls nothing of this folder that
    /// changes it.
    pub fn while_current<T>(
        &self,
        write: impl FnOnce() -> Result<T, Error>,
    ) -> Result<Option<T>, Error>;
    /// The saved record index of a container: its bytes, and when it was saved.
    pub fn record_index(&self, container: &ContainerPath) -> Option<(u64, SystemTime)>;
    /// The bytes of the record indexes, and those of the field indexes.
    pub fn sizes(&self) -> (u64, u64);
}
```

```text
<folder of a file>/
  identity              the state of the file, and the numbers of the runs, sealed
  <16 hex>.index        a record index: of the file itself, or of a container in a document
  <16 hex>/             the field indexes of one container
```

The 16 hex digits are the first 8 bytes of the SHA-256 of the container path, written as in the protocol (`[]` for the file itself).

**Seals have a purpose.** The seal of a file is `secret.within("session", <folder name of the session>).within("file", <key of the file>)`. From it: `within("identity", "")`, `within("records", <16 hex>)`, and `within("field", <16 hex of the container>/<random name of the data file>)`. The state of a session has `secret.within("session", <folder name>).within("state", "")`.

**The numbers of the runs.** The file `identity` holds the state of the file and a list of (number, size). A run that writes a piece gets a random number that is not in the list, once, through `stamp`, and is entered with the size of the state that is saved at that moment. `set_identity` sets the size of **this run's** entry to the new one, and leaves the others as they are. `believes` is true when the number is in the list and `end` is not above its size. So a piece counts only when the very run that wrote it has also saved a state of the file that covers it. This is what the spec calls "lost growth". At most 1,024 numbers. A `stamp` that finds the list full empties it first: then no piece counts any more, and the field indexes are built anew in new files.

### Core: the file as it was (`source.rs`, stub by s, body by b)

```rust
/// The first bytes of a source that has more of them now: the file as it was
/// before it grew.
pub struct FirstBytes { /* private */ }

impl FirstBytes {
    pub fn new(source: Arc<dyn ReadAt>, size: u64) -> Self;
}
impl ReadAt for FirstBytes { /* … */ }
```

### Core: where a record index is kept, and lists by name (`jsonl.rs`, `doc.rs`, types by s, bodies by b)

```rust
/// Where the index of a file is kept between runs. `Lines::new` takes
/// `Option<Kept>` in place of `Option<CacheEntry>`; `CacheEntry` stays as it is.
#[derive(Clone)]
pub enum Kept {
    /// The cache folder: from `CACHED_INDEX_MIN_FILE_BYTES` on, and the oldest go
    /// first when all take more than `INDEX_CACHE_MAX_BYTES`.
    Cache(CacheEntry),
    /// The folder of the file in a session: from `SESSION_INDEX_MIN_FILE_BYTES` on.
    /// It is sealed, and no other file is ever removed. An index for another state
    /// than `identity` is not used.
    Session { folder: IndexFolder, identity: Identity },
}

impl Lines {
    /// From now on the index is kept there. One that is complete is saved before this
    /// returns; one that is not, when it is. It blocks.
    pub fn keep_in(&self, kept: Kept);
}

impl Containers {
    /// As `new`, and complete indexes of containers of
    /// `SESSION_INDEX_MIN_FILE_BYTES` or more are kept in the folder. `identity` is
    /// that of the open file: indexes for another one are not used.
    pub fn saved_in(folder: IndexFolder, identity: Identity) -> Self;
    /// The same for containers that are open already, as `Lines::keep_in`.
    pub fn keep_in(&self, folder: IndexFolder, identity: Identity);
    /// The path of the container that is reached by these names from the root of a
    /// document: the member of the root with the first name, and so on.
    ///
    /// # Errors
    ///
    /// `ContainerGone` when the names lead to nothing, or to no list or object, or
    /// when the root is not an object. `Cancelled`, `Changed`, `Read`. It may read the
    /// file up to that member.
    pub fn find(
        &self,
        file: &dyn Container,
        names: &[String],
        cancel: &Cancel,
    ) -> Result<ContainerPath, Error>;
    /// The other way round. `None` when a step of the path is a position, or when the
    /// file is no object.
    pub fn names_of(
        &self,
        file: &dyn Container,
        path: &ContainerPath,
        cancel: &Cancel,
    ) -> Result<Option<Vec<String>>, Error>;
}
```

### Core: whole chunks in the pass (`pass.rs`, types and default bodies by s, bodies by b)

```rust
pub trait RecordTest: Send + Sync {
    // … the methods of phase 2, unchanged, and:

    /// Does a whole chunk in its own way, for example from an index. `None`: the
    /// pass reads the records of the chunk and tests each. What is said here must be
    /// what `test` would say.
    ///
    /// # Errors
    ///
    /// Those of `test`.
    fn whole_chunk(
        &self,
        _container: &dyn Container,
        _chunk: &Chunk,
        _how: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        Ok(None)
    }
    /// Whether the result is worth keeping when nobody holds the pass any more.
    fn is_kept(&self) -> bool {
        true
    }
}

/// What a test knows of a chunk that it did as a whole. The records are counted
/// from 0; bit `n % 64` of word `n / 64` belongs to record `n`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answered {
    pub records: u32,
    /// These match.
    pub matches: Vec<u64>,
    /// About these it cannot say: the pass reads and tests them. No record is in
    /// both.
    pub open: Vec<u64>,
    /// These are one valid JSON value each.
    pub valid: Vec<u64>,
    /// Where each record starts in the file. May be empty when nothing matches.
    pub starts: Vec<u64>,
    /// The last record ends with the file, so it can go on when the file grows.
    pub is_open_ended: bool,
}

pub struct Count {
    // … the fields of phase 2, and:
    /// The part of the container's bytes that `whole_chunk` answered, from 0 to 1.
    pub from_index: f64,
}
```

A build is a `RecordTest` too: its `whole_chunk` reads the chunk itself with `container.walk`, writes what it keeps, and answers with no match. So turns, wishes, cancel, progress and growth are those of every pass.

### Core: columns (`column.rs`, stub by s, body by a)

```rust
/// What the records of a chunk are, without their content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Records { /* private: start, size and state of each record */ }

/// What is known of a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordState {
    Valid,
    Broken,
    /// Above `TESTED_RECORD_MAX_BYTES`: it was not read.
    Unread,
}

impl Records {
    /// For a chunk that starts at `start`.
    pub fn new(start: u64) -> Self;
    /// The next record: where it starts, the size of its text, what it is.
    pub fn add(&mut self, start: u64, bytes: u64, state: RecordState);
    pub fn len(&self) -> u32;
    pub fn is_empty(&self) -> bool;
    pub fn to_bytes(&self) -> Vec<u8>;
    /// `None` when the bytes are not those of such a chunk.
    pub fn read(start: u64, bytes: &[u8]) -> Option<Self>;
}

/// The values of one field in the records of a chunk: each different JSON text
/// once, and for each record which one it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column { /* private */ }

/// What can be said of all values of a column without reading it. It speaks of the
/// values themselves, never of what lies inside them, and it says when a value was too
/// long to keep: that one is in none of its figures.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary { /* private */ }

/// Makes a column, record by record.
pub struct ColumnBuilder { /* private */ }

impl ColumnBuilder {
    pub fn new() -> Self;
    /// The next record is valid, and this is its field: the kind and the JSON text.
    /// `None`: it is missing. A text above `FIELD_VALUE_MAX_BYTES` is not kept; the
    /// record is then "too long to say".
    pub fn add(&mut self, value: Option<(ValueKind, &[u8])>);
    /// The next record is broken, or was not read.
    pub fn add_unknown(&mut self);
    pub fn finish(self) -> (Summary, Column);
}

impl Column {
    pub fn to_bytes(&self) -> Vec<u8>;
    pub fn read(records: u32, bytes: &[u8]) -> Option<Self>;
}

impl Summary {
    pub fn to_bytes(&self) -> Vec<u8>;
    pub fn read(bytes: &[u8]) -> Option<Self>;
}
```

### Core: conditions on columns (`cond/columns.rs`, stub by s, body by a)

```rust
/// Which of the indexed fields serve a condition.
pub struct Plan { /* private */ }

impl Plan {
    /// The places in the list of fields that `Condition::plan` was given, going up.
    pub fn fields(&self) -> &[usize];
}

/// The columns of one chunk. Each is asked for only when it is needed.
pub trait ChunkColumns {
    fn records(&self) -> &Records;
    /// The number of the first record, when it is known.
    fn first(&self) -> Option<u64>;
    /// `None`: the index of this field does not have the chunk. Every test that reads
    /// the field is then as if it had no index.
    fn summary(&self, field: usize) -> Result<Option<&Summary>, Error>;
    /// The same.
    fn column(&self, field: usize) -> Result<Option<&Column>, Error>;
}

/// What the columns say about the records of a chunk, in the form of `Answered`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decided {
    /// The condition is surely true.
    pub matches: Vec<u64>,
    /// It may be true: only the record itself can tell.
    pub open: Vec<u64>,
}

impl Condition {
    /// `None` when these fields do not help: no test of the condition can be
    /// answered from them.
    pub fn plan(&self, fields: &[FieldPath]) -> Option<Plan>;
    /// # Errors
    ///
    /// Those of `columns`, and `Cancelled` soon after `cancel` is set.
    pub fn on_columns(
        &self,
        plan: &Plan,
        columns: &dyn ChunkColumns,
        cancel: &Cancel,
    ) -> Result<Decided, Error>;
}

/// Reads the path of a field as the field list writes it: `user.id`, `items[].price`,
/// `."user-agent"`.
///
/// # Errors
///
/// As the Conditions reference, section 12.2, says for a lone path: "Expected a field
/// path such as user.email", for the whole text.
pub fn field_path(text: &str) -> Result<FieldPath, ConditionError>;
```

### Core: field indexes (`fields.rs`, stub by s, body by d)

```rust
/// The field that is indexed when the user asks for this one: the names at its
/// start. `items[].price` gives `items`. `None` when it starts with no name, or has
/// more than 64 steps or 4 KiB of names.
pub fn indexed_field(field: &FieldPath) -> Option<FieldPath>;

/// The room that all field indexes of the user may take together.
pub struct Room { /* private */ }

impl Room {
    /// `used` is what lies on the disk already.
    pub fn new(max: u64, used: u64) -> Arc<Self>;
    pub fn used(&self) -> u64;
}

/// The indexes on fields of one container.
pub struct FieldIndexes { /* private */ }

/// One of them, as it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldIndex {
    pub field: FieldPath,
    /// On the disk.
    pub bytes: u64,
    /// The chunks that it holds, of those that can be held.
    pub chunks: u64,
    /// When it was complete the last time.
    pub built: Option<SystemTime>,
}

impl FieldIndexes {
    /// Opens what is in the folder: the pieces that `folder` believes. What is damaged,
    /// not sealed for this place or of another format is deleted, and is not in `list`.
    pub fn open(
        folder: &IndexFolder,
        container: &ContainerPath,
        room: &Arc<Room>,
    ) -> Arc<Self>;
    pub fn list(&self) -> Vec<FieldIndex>;
    /// The test that makes these indexes, for `Passes::open`: it reads each chunk
    /// once for all of them and matches nothing. A chunk that they hold already is
    /// not read again. A field that is new gets its files here.
    ///
    /// # Errors
    ///
    /// `Write`, `NoSpace`.
    pub fn build(self: &Arc<Self>, fields: &[FieldPath]) -> Result<Arc<dyn RecordTest>, Error>;
    /// Writes the lists of chunks, so that the next `open` need not search for them.
    /// After a build, after growth, and when the file is closed.
    pub fn save(&self) -> Result<(), Error>;
    /// Deletes the index of a field. Readers that use it go on without it.
    pub fn remove(&self, field: &FieldPath) -> Result<(), Error>;
    /// `None` when no index here helps this condition.
    pub fn reader(self: &Arc<Self>, condition: &Condition) -> Option<FieldReader>;
}

/// Answers one condition from the indexes.
pub struct FieldReader { /* private */ }

impl FieldReader {
    /// For `RecordTest::whole_chunk`. `None` when the chunk is not in the indexes, or
    /// what is there is damaged. It never gives an error for the index files: they
    /// only save time.
    pub fn answer(
        &self,
        condition: &Condition,
        container: &dyn Container,
        chunk: &Chunk,
        cancel: &Cancel,
    ) -> Result<Option<Answered>, Error>;
}
```

### Protocol (written by s)

Fields, failures and rules are in the spec, section 12, "Sessions, indexes and storage". `protocol/sessions.rs`:

A request names a session in the field `session`, because `id` is the number of the request in the same JSON object. The Rust field is called `id` all the same. In answers and events the field is `id`.

```rust
/// The name of a session's folder. It stays when the session is renamed. Taken from
/// the page only when it has the form of a folder name that bigjson makes; anything
/// else is `not_found` before the disk is touched.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct SessionId(pub String);

/// `session.list`: the sessions in the folder of sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionList {}

/// The answer to `session.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionListAnswer {
    /// The folder that holds them, as a full path.
    pub folder: String,
    /// The one that was used last comes first.
    pub sessions: Vec<SessionInfo>,
}

/// A session in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub id: SessionId,
    /// For a damaged one: the name of its folder.
    pub name: String,
    pub state: SessionState,
    /// The number of its files.
    pub files: u64,
    /// The names of the first three.
    pub first: Vec<String>,
    /// Everything in its folder, in bytes.
    pub bytes: u64,
    /// In milliseconds since 1970, UTC.
    pub used_at: i64,
}

/// - `free`: it can be opened.
/// - `open`: it is the one that is open here.
/// - `elsewhere`: another bigjson has it open.
/// - `damaged`: its state cannot be read. It can only be deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum SessionState {
    Free,
    Open,
    Elsewhere,
    Damaged,
}

/// `session.open`: closes all files and opens those of a session, for all tabs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionOpen {
    /// `null` leaves the session: no session and no file is open then.
    #[serde(rename = "session", deserialize_with = "nullable")]
    pub id: Option<SessionId>,
    /// Stops the exports that run. Without it they are the reason for `busy`.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub force: bool,
}

/// The answer to `session.open` and `session.create`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SessionOpenAnswer {
    pub session: Option<OpenSession>,
}

/// `session.create`: makes a session and opens it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionCreate {
    pub name: String,
    pub files: SessionFiles,
    /// As in `session.open`. Only with `none`: with `current` nothing is closed.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub force: bool,
}

/// What a new session starts with: the files that are open now, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum SessionFiles {
    Current,
    None,
}

/// `session.rename`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionRename {
    #[serde(rename = "session")]
    pub id: SessionId,
    pub name: String,
}

/// `session.duplicate`: a new session with the same files, filters and indexed
/// fields. The indexes themselves are built when it is opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionDuplicate {
    #[serde(rename = "session")]
    pub id: SessionId,
    pub name: String,
}

/// The answer to `session.duplicate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionDuplicateAnswer {
    pub id: SessionId,
}

/// `session.delete`: deletes a session with its indexes and copies, and no file of
/// the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionDelete {
    #[serde(rename = "session")]
    pub id: SessionId,
}

/// `session.save`: what this tab shows. The newest one of all tabs counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SessionSave {
    pub view: SessionView,
}

/// `session.mend`: files of the session that are not open. All of them are done before
/// one `files.updated` and one `session.updated` follow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionMend {
    /// The paths in `missing`.
    pub files: Vec<String>,
    pub how: MendHow,
    /// Where the file is now. Only with `move`, and then `files` has one entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<String>,
}

/// - `open`: try again, or open one that is held.
/// - `move`: the file is somewhere else now.
/// - `remove`: take them out of the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum MendHow {
    Open,
    Move,
    Remove,
}

/// The session that is open.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OpenSession {
    pub id: SessionId,
    pub name: String,
    /// The folder of sessions, only when it was given with `--session-dir`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub folder: Option<String>,
    /// What was on the screen when the session was used last.
    pub view: SessionView,
    /// Its files that are not open, and why.
    pub missing: Vec<MissingFile>,
}

/// What a tab shows. Files are named by their full paths, as in `OpenFile`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct SessionView {
    /// The file on the screen.
    pub active: Option<String>,
    /// The containers that were looked at, at most 20 for each file, the newest
    /// first. The first one of a file is the one that it shows.
    pub places: Vec<SessionPlace>,
}

/// A container and the place in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SessionPlace {
    pub file: String,
    pub container: ContainerPath,
    /// The filter that is applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub filter: Option<String>,
    /// The record at the top, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub anchor: Option<SessionAnchor>,
    /// The same place as a share of the bytes, for when the record is gone.
    pub fraction: f64,
}

/// The top line: a record, a line in it from 0, and the pixels above the edge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SessionAnchor {
    pub id: RecordId,
    pub line: u64,
    pub px: f64,
}

/// A file of the session that is not open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MissingFile {
    pub path: String,
    pub name: String,
    /// `not_found`, `no_permission`, `outside_root`, `encoding`, `read_failed` and so
    /// on. `held`: somebody else wrote this session, and the user has not said yet
    /// that this file may be opened.
    pub why: MissingWhy,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum MissingWhy {
    Failed(ErrorCode),
    Held(Held),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Held {
    Held,
}

/// `session.updated`: another session is open, or none, or it has another name or
/// other missing files. Sent to all tabs, after `files.updated`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SessionUpdated {
    pub session: Option<OpenSession>,
}
```

`protocol/indexes.rs`:

```rust
/// `index.list`: the indexes of a container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct IndexList {
    pub file: FileId,
    pub container: ContainerPath,
}

/// The indexes of a container: the answer to `index.list`, and the event
/// `index.updated`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContainerIndexes {
    pub file: FileId,
    pub container: ContainerPath,
    /// The index of where each record starts.
    pub records: IndexInfo,
    /// The indexes on fields, in the order in which they were asked for.
    pub fields: Vec<FieldIndexInfo>,
    /// Why no field can be indexed here. Absent when one can.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub refused: Option<IndexRefused>,
}

/// - `session`: no session is open, and an index is kept in one.
/// - `small`: filters on so small a container are fast without an index.
/// - `inside`: the container lies in a record of a JSONL file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum IndexRefused {
    Session,
    Small,
    Inside,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct IndexInfo {
    pub state: IndexState,
    /// The part that is done, from 0 to 1.
    pub share: f64,
    /// On the disk. 0 when it is only in memory.
    pub bytes: u64,
    /// In milliseconds since 1970, UTC. `null` until it is saved.
    pub built_at: Option<i64>,
    /// Why it has failed, as a sentence for the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub message: Option<String>,
}

/// - `building`: also when it waits for its turn, or follows a file that grew.
/// - `ready`: it is used.
/// - `stopped`: the user stopped it. What is built is used.
/// - `failed`: see `message`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum IndexState {
    Building,
    Ready,
    Stopped,
    Failed,
}

/// The index of one field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct FieldIndexInfo {
    /// The path, as in the field list.
    pub path: String,
    #[serde(flatten)]
    pub index: IndexInfo,
}

/// `index.create`: indexes fields. One that was stopped or has failed goes on; one that
/// is ready stays as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct IndexCreate {
    pub file: FileId,
    pub container: ContainerPath,
    /// Paths as in the field list. For `items[].price` the field `items` is indexed.
    pub fields: Vec<String>,
}

/// `index.rebuild`: deletes all indexes of a file and reads it again, as `file.reload`
/// does. The fields that were indexed are indexed anew.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct IndexRebuild {
    pub file: FileId,
}

/// `index.stop`: stops the building of indexes. What is built stays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct IndexStop {
    pub file: FileId,
    pub container: ContainerPath,
}

/// `index.delete`: deletes indexes on fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct IndexDelete {
    pub file: FileId,
    pub container: ContainerPath,
    pub fields: Vec<String>,
}

/// `storage.get`: what bigjson keeps on the disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StorageGet {}

/// The answer to `storage.get`. Sizes are in bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StorageGetAnswer {
    /// The folder of the sessions, as a full path.
    pub folder: String,
    /// The index cache of files that were opened without a session.
    pub cache: u64,
    /// Copies of dropped files and of data from a pipe, outside of sessions.
    pub copies: u64,
    pub sessions: Vec<SessionStorage>,
    /// All indexes on fields together, and the most that they may take.
    pub field_indexes: u64,
    pub field_indexes_max: u64,
    /// What `unused` of `storage.clear` would free.
    pub unused: u64,
}

/// What a session takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionStorage {
    pub id: SessionId,
    pub name: String,
    pub state: SessionState,
    pub used_at: i64,
    pub record_indexes: u64,
    pub field_indexes: u64,
    pub copies: u64,
}

/// `storage.clear`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StorageClear {
    pub what: StorageKind,
}

/// - `cache`: the index cache.
/// - `copies`: the copies that no open file uses, outside of sessions.
/// - `unused`: the indexes of sessions that were not opened for 30 days, and those of
///   files that are no longer in their session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum StorageKind {
    Cache,
    Copies,
    Unused,
}

/// The answer to `storage.clear`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StorageClearAnswer {
    /// Bytes.
    pub freed: u64,
}
```

The table of requests, after `"cancel"`, as in the spec:

```rust
SessionList "session.list" => SessionListAnswer;
SessionOpen "session.open" => SessionOpenAnswer;
SessionCreate "session.create" => SessionOpenAnswer;
SessionRename "session.rename" => Empty;
SessionDuplicate "session.duplicate" => SessionDuplicateAnswer;
SessionDelete "session.delete" => Empty;
SessionSave "session.save" => Empty;
SessionMend "session.mend" => Empty;
IndexList "index.list" => ContainerIndexes;
IndexCreate "index.create" => Empty;
IndexRebuild "index.rebuild" => Empty;
IndexStop "index.stop" => Empty;
IndexDelete "index.delete" => Empty;
StorageGet "storage.get" => StorageGetAnswer;
StorageClear "storage.clear" => StorageClearAnswer;
```

| Type | Change | Meaning |
|---|---|---|
| `ServerEvent` | `SessionUpdated(SessionUpdated)` as `session.updated`, `IndexUpdated(ContainerIndexes)` as `index.updated` | |
| `HelloAnswer` | `session: Option<OpenSession>`, left out when absent. It loses `Eq`, because a place has a fraction | What to restore |
| `View` | `unindexed: Vec<String>`, left out when empty | At most `UNINDEXED_FIELDS_MAX` fields that the filter reads and that could be indexed |
| `OpenFile` | `indexes: Option<u64>`, left out when absent | The bytes of the field indexes of the file, so that the page can ask before it closes one. `None` until h fills it, and when there are none |
| `ViewCount` | `from_index: Option<f64>`, written `fromIndex`, left out when absent | The part that indexes answered |
| `ErrorCode` | `SessionBusy`, `SessionDamaged`, `NoSession`, `Busy`, `BadName`, `IndexRefused`, after `Cancelled` | |

### Server (stubs by s, bodies by c and e1)

```rust
// folders.rs
impl Folders {
    // new fields: `pub sessions: PathBuf` (`sessions` in the data folder of the user;
    // `data/sessions` under `BIGJSON_DATA_DIR`) and `pub data: PathBuf` around it
    /// The secret of this user, made at the first call: 32 random bytes in the file
    /// `key` of `data`, which only the user can read. Another process that makes it at
    /// the same time gets the same one.
    pub fn seal(&self) -> Result<Seal, Failure>;
}

// saved_sessions.rs
/// The sessions of one folder. All functions block.
pub(crate) struct SavedSessions { /* private */ }

impl SavedSessions {
    /// `given` is `--session-dir`. Without it, the folder of the user.
    pub fn new(folders: &Folders, given: Option<&Path>) -> Result<Self, Failure>;
    pub fn folder(&self) -> &Path;
    /// The one used last first. Also those that are damaged or open elsewhere.
    pub fn list(&self) -> Result<Vec<Entry>, Failure>;
    /// Compared as [`same_name`] does. Of several, the one used last.
    pub fn find(&self, name: &str) -> Result<Option<SessionId>, Failure>;
    pub fn create(&self, name: &str, state: State) -> Result<Locked, Failure>;
    pub fn open(&self, id: &SessionId) -> Result<Locked, Failure>;
    pub fn rename(&self, id: &SessionId, name: &str) -> Result<(), Failure>;
    pub fn duplicate(&self, id: &SessionId, name: &str) -> Result<SessionId, Failure>;
    pub fn delete(&self, id: &SessionId) -> Result<(), Failure>;
}

pub(crate) struct Entry {
    pub info: SessionInfo,
    pub record_indexes: u64,
    pub field_indexes: u64,
    pub copies: u64,
}

/// A session that is open here. It holds the lock until it is dropped.
pub(crate) struct Locked { /* private */ }

impl Locked {
    pub fn id(&self) -> &SessionId;
    pub fn state(&self) -> State;
    /// Changes the state in memory. It is written by [`write`](Self::write).
    pub fn change(&self, change: impl FnOnce(&mut State));
    /// Writes the state if it was changed since the last time.
    pub fn write(&self) -> Result<(), Failure>;
    /// Whether this user's bigjson wrote what was read.
    pub fn is_own(&self) -> bool;
    /// With the seal of this session and file.
    pub fn indexes_of(&self, file: &FileKey) -> IndexFolder;
    /// Where copies for this session lie. Made at the first call.
    pub fn copies(&self) -> Result<PathBuf, Failure>;
}

/// The name of the folder of a file's indexes: 16 random hex digits.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FileKey(pub String);

/// What a session remembers.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct State {
    pub name: String,
    pub files: Vec<SavedFile>,
    pub view: SessionView,
    /// Newest first.
    pub history: Vec<HistoryEntry>,
    /// The containers in `view` and in `indexed` that are reached by names alone, so
    /// that they are found again when the file has changed.
    pub named: Vec<NamedContainer>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NamedContainer {
    pub file: FileKey,
    pub container: ContainerPath,
    pub names: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SavedFile {
    pub key: FileKey,
    pub place: FilePlace,
    /// The kind that was given: by `--as`, by "Reopen as", or by the `as` of a manifest
    /// entry. For standard input always the kind that it was opened as, because the copy
    /// alone does not tell it.
    pub kind: Option<FileKind>,
    pub origin: Origin,
    /// Somebody else named this file, and the user has not said yet to open it.
    pub is_held: bool,
    pub indexed: Vec<IndexedFields>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FilePlace {
    /// Full, and valid UTF-8. How it is written in the file is said in the spec,
    /// section 14a.
    Path(PathBuf),
    /// The name of a file in the session's own folder of copies, of the form that
    /// bigjson makes. Never a path.
    Copy(String),
}

/// The fields to index in one container.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct IndexedFields {
    pub container: ContainerPath,
    /// As in the field list.
    pub fields: Vec<String>,
}

/// Where a file came from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Origin {
    /// Named by the user: on the command line, in the dialog, or dropped.
    Named,
    Manifest(PathBuf),
    Folder(PathBuf),
    /// Data of a pipe. Only with `FilePlace::Copy`.
    Pipe,
    /// A file that was dropped and copied. Only with `FilePlace::Copy`.
    Dropped,
}

/// Why a name cannot be used, or the name without white space around it.
pub(crate) fn checked_name(name: &str) -> Result<String, Failure>;
/// Whether a text has the form of a session's folder name: up to 32 of `a` to `z`, `0`
/// to `9` and `-`, then `-` and 8 hex digits, or the 8 digits alone.
pub(crate) fn is_folder_name(name: &str) -> bool;
/// Whether two names are the same to the user: in any case of the letters.
pub(crate) fn same_name(one: &str, other: &str) -> bool;
```

```rust
// files.rs, by e1 where nothing else is said; used by e2 and h.
impl Files {
    /// The session that is open.
    pub(crate) fn saved(&self) -> Option<Arc<Locked>>;
    /// Takes the open files over into this session, or into none, without closing one:
    /// their indexes are kept there from now on. A stub by e1, the body by e2.
    pub(crate) fn keep_in(&self, session: Option<Arc<Locked>>);
}
impl File {
    /// Its key in the session. Its path there can be another one than the shown one:
    /// that of a copy which was made for the session.
    pub(crate) fn key(&self) -> Option<FileKey>;
    /// Where the indexes of this file lie. `None` without a session.
    pub(crate) fn index_folder(&self) -> Option<IndexFolder>;
    /// The state of the file that its record index describes now.
    pub(crate) fn identity(&self) -> Identity;
}
```

A state is changed in memory at once and written later: `Locked::write` is called by a task of package e1, by the times of the spec. `Locked` never writes by itself, except when it is dropped with changes that are not written yet.

### TypeScript (written by w)

```ts
// session.ts: `Topic` gets 'session' (the open one, its missing files) and 'indexes'.
interface SessionAdditions {
  /** The named session that is open. `null`: bigjson runs without one. */
  readonly saved: OpenSession | null;
  sessions(): Promise<SessionListAnswer>;
  /** `null` leaves the session. Rejects with a `RequestError`; `busy`: ask, then `force`. */
  openSession(id: SessionId | null, force?: boolean): Promise<void>;
  createSession(name: string, files: SessionFiles, force?: boolean): Promise<void>;
  renameSession(id: SessionId, name: string): Promise<void>;
  duplicateSession(id: SessionId, name: string): Promise<SessionId>;
  deleteSession(id: SessionId): Promise<void>;
  /** Missing files, in one request. `path` only with `move`. */
  mendFiles(files: readonly string[], how: MendHow, path?: string): Promise<void>;
  /** The indexes of the container on screen. `null` until they are known. */
  readonly indexes: ContainerIndexes | null;
  createIndex(fields: readonly string[]): Promise<void>;
  /** Of the active file. Its places stay, as after `reload`. */
  rebuildIndexes(): Promise<void>;
  stopIndexes(): Promise<void>;
  deleteIndex(fields: readonly string[]): Promise<void>;
  storage(): Promise<StorageGetAnswer>;
  clearStorage(what: StorageKind): Promise<number>;
}

// savestate.ts. No DOM, no requests.
/** What `session.save` sends: from what the tab knows of its files. */
export declare function viewOf(files: readonly FileTab[], active: FileTab | null): SessionView;
/** The places of one file, for a tab that opens it. */
export declare function placesFor(view: SessionView, path: string): SessionPlace[];

// The mounts, called by `panels.ts`.
export declare function mountStorage(session: Session): { open(): void }; // storagepanel.ts
export declare function mountSessions(
  session: Session,
  to: { openStorage(): void },
  signal: AbortSignal,
): { open(): void; saveAs(): void }; // sessionspanel.ts
export declare function mountIndexes(
  session: Session,
  to: { openStorage(): void; saveAs(): void },
): { open(): void; add(fields: readonly string[]): void }; // indexpanel.ts

/** What `help.ts` gets besides `openFiles` and `goTo`, for the keys `Shift S` and `I`. */
export interface HelpActions {
  openSessions(): void;
  openIndexes(): void;
}
// The last parameter that these four get, before `signal` where there is one. Without a
// session, `addIndexes` asks for one first (`saveAs`), as `add` of the panel does.
export type SidebarActions = { openIndexes(): void };
export type StatusBarActions = { openIndexes(): void; addIndexes(fields: readonly string[]): void };
export type TopbarActions = { openSessions(): void };
```

- `mountSidebar(session, to: SidebarActions)`, `mountStatusBar(session, to: StatusBarActions)`, `mountTopbar(session, to: TopbarActions, signal)`, `mountHelp(session, actions: Actions & HelpActions, signal)`. The top bar also owns the empty screen. w changes only the lines of these signatures in the four files, and `panels.ts`. It names a parameter that nothing uses yet `_to`, because the type check refuses unused ones; f and g rename it. **The order in `panels.ts` stays**, the top bar first: the sidebar relies on it when the last file is closed. So `panels.ts` hands over functions that look up a later mount when they are called, not when they are made.
- `Session` gets the members of `SessionAdditions`; the interface itself is only how they are written here.
- `AppliedFilter` gets `readonly unindexed: readonly string[]`, empty when the view names none.
- `FileTab` stays the type of an open file; `info.indexes` says whether closing it deletes indexes on fields. Files that are not open come from `Session.saved.missing`.
- `indexpanel.ts` also exports two functions for the sidebar, which f calls and g fills. The stubs by w give `null`.

```ts
/** `Index this field`, `Indexed` or `Indexing 40%` for the field card. `null`: nothing. */
export declare function indexEntry(session: Session, path: string): HTMLElement | null;
/** `indexing level 40%` for the row of a file. `null` when nothing is being built. */
export declare function buildingText(session: Session, file: FileTab): string | null;
```

| Element | Filled by |
|---|---|
| `#session-button` in the top bar; the menu, all dialogs of UI reference 15 and 17 | f |
| `#files`, with the files that are not there; `#go-on` in the empty screen | f |
| The drawer `Indexes`; `#st-from-index` and `#st-index-hint` in the status bar | g |

After the merge of w nobody edits `app.ts`, `layout.ts`, `panels.ts` or the HTML files.

### The demo server in phase 2x (written by w)

| Request or event | What it does |
|---|---|
| `session.*` | Three sessions in memory, as in the UI reference, section 18. Switching closes and opens the samples, with `files.updated` and `session.updated`. `old audit` answers `session_busy` |
| `index.*` | States and sizes in the steps of `DemoOptions.indexing`; without it at once. A filter gives the same records with and without an index; `fromIndex` is 1 when all fields of the filter are indexed |
| `storage.*` | Made-up sizes that follow from the sessions; `clear` sets them to 0 |
| `prefs.*` | The history of the open session |

`DemoOptions` gets `sessions?: readonly DemoSession[]` (default: the three) and `exporting?: boolean` (an export runs, so that leaving a session answers `busy`).

## Package s: Seams

**Goal:** every signature, message and number of "Seams" that is written in Rust exists, compiles and is tested for its form. No feature works yet.

**Read first:** "Seams", all of it; spec, sections 8a, 12 ("Sessions, indexes and storage") and 14a; phase 2 plan, "Package 2s", which did the same for phase 2.

**Files**

- Change and create: those of the map.
- Only the lines that the compiler or the seams ask for, in files of others:
  - core: `src/cond.rs` (`mod columns; pub use`), `src/pass.rs` (two trait methods, `Answered`, `Count::from_index`, which is 0 until b), `src/pass/state.rs` (`again`), `src/jsonl.rs` (`Kept`; `Kept::Session` is treated as no cache, and `keep_in` does nothing, until b), `src/doc.rs` (`saved_in`, which is `new` until b; `keep_in` does nothing, `find` and `names_of` give `ContainerGone` and `None`), `src/source.rs` (`FirstBytes`), and the calls of `Lines::new` and literals of `Count` in tests
  - `crates/bigjson/`: `src/files.rs` (`Kept::Cache`, and `indexes: None` in `File::info`), `src/files/hub.rs` (`unindexed`), `src/session/filter.rs` (`from_index`), `src/session/requests.rs` (`session: None` in `hello`), `src/folders.rs` (the fields `data` and `sessions`; `seal` answers `internal` until c), and the literals of these types in tests
  - `web/`: only what `npm run typecheck` asks for
- Must not touch: `docs/superpowers/specs/`; any body that belongs to another package, except those that "Seams" gives to s.

**Interfaces.** Consumes: what phase 2 left. Produces: all Rust parts of "Seams".

**First step:** the task list, as in "Rules for every package": `2026-12-24-bigjson-phase-2x-s-seams.md`.

**Tasks**

*Task 1: the messages.* In `tests/protocol/`, new files `sessions.rs` and `indexes.rs`; each test compares the JSON text in both directions:

| Test | Input | Result |
|---|---|---|
| `mending_names_files_and_says_how` | `files` with two paths and `open`; `move` with `path` | as shown under "Seams"; no field `path` in the first |
| `a_session_is_left_with_null` | `{"op":"session.open","session":null}`; the same without `session` | read; refused |
| `force_is_left_out_when_it_is_off` | `SessionOpen` with `force` false and true | no field; `"force":true` |
| `a_missing_file_says_why` | `why` as `not_found` and as `held` | `"why":"not_found"`, `"why":"held"`; both read back as they were |
| `a_place_leaves_out_what_it_has_not` | a `SessionPlace` without filter and anchor | neither field |
| `a_field_index_is_flat` | a `FieldIndexInfo` | `path`, `state`, `share`, `bytes`, `builtAt` side by side |
| `why_no_field_can_be_indexed` | `refused` with each of its three values, and absent | `"session"`, `"small"`, `"inside"`, no field |
| `the_new_codes_are_written_as_in_the_spec` | the six codes | `session_busy`, `session_damaged`, `no_session`, `busy`, `bad_name`, `index_refused` |
| `hello_has_the_session` | with and without; the session with and without `folder` | the field; no field, both times |
| `a_file_tells_what_its_indexes_take` | `OpenFile` with and without `indexes` | the field; no field |

`tests/typescript/usage.ts` uses each new request, both events and each new field once.

*Task 2: numbers and errors.* `limits.rs` as under "Seams"; `tests/limits.rs` gets the relations: `SESSION_VIEW_DELAY` is below `SESSION_VIEW_INTERVAL`; `FIELD_INDEX_MIN_BYTES` is at least `FIELD_INDEX_MIN_CHUNKS` chunks; `SESSION_STATE_MAX_BYTES` holds two filter histories. `tests/errors.rs` gets the row of `IndexRefused`. In `src/pass/tests.rs`: `the_reason_of_a_failed_test_is_kept` | a test that fails with `IndexRefused`, `NoSpace` and `Write` | `failure()` gives the same code and sentence each time.

*Task 3: seals.* `Seal` whole, and `IndexFolder::{new, path, seal, sizes}`: c needs them in the next wave. New `tests/usage_saved.rs`, which goes to b afterwards:

| Test | Input | Result |
|---|---|---|
| `a_seal_belongs_to_one_secret` | one content, two secrets; one secret, two contents | all different |
| `a_seal_belongs_to_one_purpose` | `within("a", "bc")` and `within("ab", "c")`; the same kind with two names; one inside the other in both orders | all different; the same call twice is equal |
| `sizes_count_both_kinds` | `<16 hex>.index` and `<16 hex>/` with files of known sizes, a file `notes.txt`, a link | the two sums; the last two count for neither |

*Task 4: the core types and the server compile.* All other stubs. `tests/interfaces.rs`: `Seal`, `IndexFolder`, `FieldIndexes`, `FieldReader`, `Room`, `Column`, `Summary`, `Records` and `Plan` can be shared between threads.

*Task 5: requests are refused.* In `crates/bigjson/tests/requests.rs`, `requests_of_later_phases_are_refused` gets the 15 new requests: `internal`, "This version of bigjson cannot do this yet."

**Decisions left to the package:** in which order the events stand in `ServerEvent`; whether stubs use `Error::Fault` or empty values. No stub panics.

**Pitfalls**

- `MissingWhy` is untagged, and `ErrorCode` has no `held`. The test keeps it so.
- `tests/requests.rs` goes to e1 and e2 and then to h: each takes out the rows that it implements.

**Done when** all checks pass, `protocol_typescript` included, and `npm run typecheck` and `npm test` in `web/`.

**Model:** Opus. **Needs:** phase 2 and 2h. **Branch:** `claude/p2x-s-seams`.

## Package a: Columns, and conditions on them

**Goal:** a column holds the values of a field in one chunk, and a condition says from columns alone which records surely match, which surely do not, and which must be read. What it says is always what `test_within` says.

**Read first:** spec, section 8a; Conditions reference, sections 5, 7.3, 11 and 14.1 to 14.3; `src/cond/{eval,program,value,number,watch}.rs`.

**Files** (all in `crates/bigjson-core/`): those of the map. `src/cond/property_tests.rs` and `src/cond/plain.rs` hold generators that can be used. Must not touch: `src/pass.rs`, `src/jsonl.rs`, `src/scan/`.

**Interfaces**

- Consumes: `scan::{Picker, decode_string}`, the evaluator of `cond`.
- Produces: the parts "columns" and "conditions on columns" of "Seams", for d and h.

**First step:** the task list, `2026-12-24-bigjson-phase-2x-a-columns.md`.

**Tasks**

*Task 1: the column.* The form of the bytes is the package's choice, all numbers little-endian. The prototype had: the texts one behind the other with their lengths; one number for each record, one byte wide with up to 254 different texts and two bytes above; nothing for the records when each has a new text. A chunk can have more than 65,535 records and as many different texts (4 MiB of `1`), so four bytes must be possible too.

| Test (`tests/usage_columns.rs`) | Input | Result |
|---|---|---|
| `a_column_comes_back_as_it_was` | no record; 1; 70,000 records with 3, 300 and 70,000 different texts; missing, unknown and too long ones among them | `read(to_bytes())` is equal |
| `a_records_part_comes_back_as_it_was` | records with sizes 0, 1, 127, 128, 5 GB, in all three states, with gaps of 0 to 300 bytes between them | equal |
| `bytes_of_something_else_are_refused` (proptest) | random bytes; sound bytes with one byte changed, cut at every length, or with one byte more | `None`, or a column of the asked number of records whose every number leads to a text; never a panic, never more memory than 64 times the bytes and the records |
| `a_text_above_the_limit_is_not_kept` | texts of 1,024 and 1,025 bytes | kept; not kept, and the record is too long to say |

*Task 2: the summary.*

| Test (in `src/column/`) | Input | Result |
|---|---|---|
| `numbers_that_are_equal_have_one_key` | `1`, `1.0`, `1e0`; `-0`, `0`; `9007199254740993` and `9007199254740992`; `18446744073709551615` and `18446744073709551616`; `1e400`, `1e999` | equal by `==` gives an equal key. Different ones may share a key |
| `texts_have_the_key_of_what_they_say` | `"a"`, `"\u0061"`; `"\ud800"` and `"\ufffd"` | one key each |
| `the_filter_forgets_nothing` (proptest) | up to 70,000 random values | each is found; of 10,000 others at most 3 in 100 |
| `the_smallest_and_the_largest` | mixed numbers, dates and other texts | as a naive search; dates by their moment, `"2026-02-30"` is no date |

*Task 3: the plan of a condition.* `plan` finds for each path of the program the indexed field that it starts with: `user.id` is served by an index on `user.id` or on `user`, and `tags[0]`, `tags[*]`, `any(tags, …)` by one on `tags`. The longest one wins. `plan` also notes where the path of a test is **exactly** the indexed field: only there may the summary be asked.

| Test | Input | Result |
|---|---|---|
| `what_an_index_serves` | fields `level`, `tags`, `user`; the conditions `level == "a"`, `level matches /a/`, `any(tags, . == "a")`, `user.id is uuid`, `tags[-1] == "a"`, `len(user) > 2` | a plan with the right field |
| `what_no_index_serves` | `"a"`, `$raw contains "a"`, `msg == "a"`, `. == 1`, `$line > 5`, `$key == "a"` | `None` |
| `a_part_is_enough` | `level == "a" and msg == "b"`, `level == "a" or msg == "b"` | a plan |
| `two_fields_in_one_test` | `a < b` with both, and with one of them | a plan; `None` |
| `a_path_is_read_as_the_field_list_writes_it` | `user.id`, `items[].price`, `."user-agent"`, ` a `; `a ==`, `a b`, `"a"`, empty | the `FieldPath`, whose `Display` is the text again; the error |

*Task 4: deciding.* By spec 8a, "How a filter uses it".

- **What a test reads.** `Uses` in `program.rs` has one flag, `content`, for `$valid`, `$raw` and every text search, also for one inside `any`, `all` and `count`, which looks at the item and not at the record. It must tell three things apart: reads `$valid` (known from the records part), reads the record's text (`$raw`, a search outside of `any` and its like: open), reads an item of an indexed list (answered from its values). `uses` is also asked for records that are too large; what it says there must not change.
- **When the summary is asked.** Only when one side is exactly the indexed path, with no further step, function or calculation, and the other side is a literal. The Bloom filter is never asked about a date literal, also not inside `in [...]`. A range of texts has no summary. With a value in the chunk that was too long to keep, the summary decides only for the records whose value was kept. It speaks of valid records only: broken ones are unknown, unread ones open.
- **Once for each different value** only for a test that reads one field and nothing else. A field together with `$line`, `$bytes` or another field is asked record by record.
- **`None` from `ChunkColumns`** is as if the field had no index: the test is open for valid records.

| Test | Input | Result |
|---|---|---|
| `a_broken_record_is_unknown_and_not_missing` | `missing(a)`, `not (a == 1)`, `a != 1` on a chunk with broken lines | no broken record in `matches` or `open` |
| `an_unread_record_is_open` | a record in the state `Unread` under `level == "a"` and `$bytes > 5` | `open`, both times |
| `false_is_not_unknown` | `not (a[*].b and "ppp")` on a chunk where `a` is `null` everywhere, with broken lines without `ppp` | the broken lines are in `open`. An `and` may only stop early when nothing in it can be true **or unknown**. This was the mistake of the prototype |
| `line_numbers_when_they_are_known` | `$line % 2 == 1 and level == "a"` with `first` 101 and `None` | decided; open where `level` fits |
| `a_summary_speaks_only_of_the_field_itself` | indexes on `tags`, `user`, `level`, `x`, `ts`; chunks for which a summary would say no: `tags[*] > 5` on `[9]`, `tags[0] == "a"` on `["a"]`, `user.id == "x"`, `lower(level) == "a"` on `"A"`, `len(x) > 2` on `"abc"`, `x + 1 > 5` on 5, `ts in [2026-12-15]` on `"2026-12-15T00:00Z"` | `column` is called, and the answer is that of the pass |
| `a_value_too_long_to_keep_is_never_decided` | a chunk with one: 200 times `\u0061` against `==` and `in` with 200 times `a`; a number of 1,101 digits against `> 5`; a date range around all other values | that record is open, the others are decided |
| `any_on_an_indexed_list_opens_nothing` | `any(tags, "x")`, `any(tags, /x/)`, `all(tags, . != "x")`, `count(tags, "x") > 1` with an index on `tags`; the same with `$raw contains "x"` inside | no open valid record; all valid ones are open |
| `a_field_without_the_chunk_opens_only_itself` | `level == "a" and ts > 2026-12-15`, `ts` answers `None` | open only where `level` fits |
| `a_summary_saves_the_column` | a range above the largest number; `==` with an absent text; a range of dates around all of them; the same with one missing field, one number and one other text in the chunk | `column` is not called; it is called for the last three |
| `borders` | `>`, `>=`, `<`, `<=` with exactly the smallest and the largest value, for numbers and moments | as record by record |
| `it_can_be_stopped` | the signal set by a `ChunkColumns` at its first question | `Cancelled` |

*Task 5: the property.* `columns_never_change_a_result` in `src/cond/columns/` or `src/column/`: random chunks and random conditions, up to three levels deep, over all operators, kinds and functions of the language. For every record: in `matches` when `test_within` is true and not `open`; in neither when it is not true. 2,000 cases in the normal run.

The chunks: **half of them have one to three different values in the whole chunk**, the others up to 40. The values: at least those of task 2, texts with escapes and above 1 KiB, `null`, `true`, `[]`, `{}`, nested objects, a name that occurs twice in a record, `{"a":{"b":1},"a":{"c":2}}` for the path `a.b`, dates with and without zone, and lists and objects of all these. 3 in 100 records are broken, and 1 in 100 values is too long to keep. **In at least a quarter of the cases the indexed field is the parent of the tested path** (`tags` for `tags[*]`, `user` for `user.id`), and in as many a function or a calculation stands around the field. The conditions use the values of the chunk as literals in 8 of 10 cases, so that borders are met.

Before the report: break each border of the summary, each condition under "When the summary is asked" and the early end of `and` by hand, one after the other, and see this test fail each time. Say in the report how many cases it took.

*Task 6: measure.* `benches/columns.rs`: 12,000 records in one chunk, with 4 and with 12,000 different values, under `==`, `!=`, a range, `matches`, `any`, and two fields with `and`.

**Decisions left to the package:** the bytes of the three parts; how `Summary` hashes; from how many different values on a test is asked record by record; whether the sets of possible results are three bitmaps or something smaller.

**Pitfalls**

- The evaluator reads the values of a test from one text (`Found::In`). With two columns the values must be put side by side first.
- An index on `user` gives the text of the last `user` in a record. For `user.id` the picker does the same, so both agree. The property test must have such records.
- `Number` compares two integers exactly and any other pair as doubles. So the smallest and largest number are kept as doubles, and a border that is equal as a double decides nothing: only `<` and `>` between doubles do.
- A Bloom filter says nothing about a date literal: `ts == 2026-12-15` is asked by moments.
- The goal for many different values needs an evaluator that runs on the value directly. A small record text that is built for each value was too slow in the review's prototype: 3.5 ms for a chunk of `ts`.
- `Watch` counts work. A test on each different value of a large chunk must ask the signal, too.

**Done when** all checks pass, `columns_never_change_a_result` has run once with 100,000 cases, and the report has the table of task 6. Goal: a chunk with 4 different values is decided in under 50 microseconds, one with 12,000 different numbers in under 2 milliseconds, on one thread. (The prototype: 25 and about 250 on `events`, reading included.)

**Model:** Opus. **Needs:** s. **Branch:** `claude/p2x-a-columns`.

## Package b: Saved record indexes, and whole chunks in the pass

**Goal:** the record index of a file or of a container in a document is kept in a folder of a session, is trusted only when this user wrote it and it fits, and goes on after the file has grown. A pass lets its test do a whole chunk.

**Read first:** spec, sections 6 ("Index cache", "Changes on disk"), 8a and 14a; `src/jsonl/cache.rs`, `src/pass/chunk.rs`, `src/doc/{value,marks,chunks}.rs`.

**Files** (all in core): those of the map. Must not touch: `src/cond/`, `src/column.rs`, `src/fields.rs`.

**Interfaces**

- Consumes: `SESSION_INDEX_MIN_FILE_BYTES`, `SESSION_INDEX_SAVE_INTERVAL`, `sha2`.
- Produces: the rest of `IndexFolder`, `FirstBytes`, `Kept::Session`, `Lines::keep_in`, `Containers::{saved_in, keep_in, find, names_of}`, `RecordTest::{whole_chunk, is_kept}`, `Answered`, `Count::from_index`.

**First step:** the task list, `2026-12-24-bigjson-phase-2x-b-saved-indexes.md`.

**Tasks**

*Task 1: the folder.* Files are written under another name, flushed, and renamed.

| Test (`tests/usage_saved.rs`) | Input | Result |
|---|---|---|
| `an_identity_comes_back` | sizes and times before and after 1970, with nanoseconds | equal |
| `a_run_vouches_only_for_itself` | run 1: `set_identity(100)`, `stamp`, end. Run 2, a new `IndexFolder`: `stamp`, `set_identity(200)`. Run 3 | the number of run 1 is believed up to 100 and not up to 101, before and after run 2; that of run 2 up to 200; an unknown one never |
| `a_stamp_is_on_the_disk_first` | `stamp`, then a new `IndexFolder` at once; `stamp` without an identity; twice in one run | believed; an error; the same number |
| `a_cleared_folder_is_a_new_one` | `clear`, then `set_identity`, `stamp` and a save through an old clone and through the new one | only the new one writes |
| `clearing_waits_for_writers` | two threads in `while_current` at a gate; `clear` on a third; a later call through an old clone | both run at once; `clear` returns after them; `None`, and the closure was not called |
| `saving_grown_lines_tells_the_state` | `Kept::Session`, `grow`, index done | `identity()` is the new one; before that the old one |
| `an_identity_of_somebody_else_is_none` | another secret; the seal of another file and of another session; one byte changed; cut; a folder in its place; a link in its place | `None`, and nothing is deleted |
| `clearing_leaves_what_is_not_ours` | the folder with an index, field indexes and a file `notes.txt` | only `notes.txt` stays |
| `a_record_index_tells_its_size_and_time` | saved for the file and for `orders` | each its own; `None` for a third |

*Task 2: lines in a session.* The format of `cache.rs` stays; with `Kept::Session` the checksum is the seal of the content, the name is that of the container path, and nothing else in the folder is removed.

| Test (`src/jsonl/cache_tests.rs`) | Input | Result |
|---|---|---|
| `a_session_keeps_small_files` | files of 1 MiB − 1 byte and of 1 MiB | not saved; saved, and `progress` is done at once the next time |
| `a_session_index_needs_the_seal` | one saved with another secret; one of the cache put into the folder | built again |
| `an_index_goes_on_after_growth` | save; append lines, once after a final newline and once after half a line; open with `FirstBytes` and the old identity, then `grow` | the records of a naive split; a `ReadAt` that counts sees no read of the old part, except the last line and the identity |
| `an_open_file_is_kept_from_now_on` | `keep_in` for a complete index, for one that is still built (a gate), and from one session folder into another | on the disk when it returns; on the disk when the index is done; in both folders, and only the new one is written later |
| `a_growing_file_is_saved_once_a_minute` | ten growths, with a clock of the test | one save, and one more after the clock went on by a minute |
| `the_cache_is_as_before` | all tests of phase 1 with `Kept::Cache` | unchanged |

*Task 3: containers of a document.* Saved when complete, of 1 MiB or more, and without a syntax error: what `Finished` holds. Loaded in `document_until` and `open`.

| Test | Input | Result |
|---|---|---|
| `a_document_opens_with_its_index` (`tests/usage_saved.rs`) | `{"orders":[…]}` with 5 MiB; index root and `orders`; open again | both done at once; the same records, numbers and **the same chunks** |
| `a_document_that_breaks_is_not_saved` | a syntax error at its end | no file |
| `a_list_is_found_by_its_names` | `{"meta":{},"data":{"orders":[…]}}`; the names `data`, `orders`; a changed file with a longer `meta`; a name that is gone; a list as the root; a name that occurs twice | the path, before and after the change; `ContainerGone` twice; the last one, as a path says. `names_of` gives the names back, and `None` for `data`, `orders`, 3 |
| `saved_equals_new` (`tests/doc_property.rs`) | random documents, small chunks | every answer of `Container` is equal |
| `a_wrong_index_is_not_believed` | sound seal, but starts that go down, lie outside the container, or counts that do not fit | built again |

*Task 4: whole chunks.* `Job::run` asks `whole_chunk` first. With an answer it takes the matches, and reads only the open records: up to 16 of them one by one with `pick`, more with a `walk` that passes over the others. `text`, `number` and `key` of a candidate are those of a walk.

| Test (`src/pass/tests.rs`) | Input | Result |
|---|---|---|
| `a_whole_chunk_counts_like_its_records` | a test that answers every second chunk | `matched`, `checked`, `broken`, `too_large`, `density`, windows and `in_order` as without it |
| `open_records_are_tested` | 3 open ones, 17 open ones, all open, one of them above 16 MiB and one above 64 MiB | the same results; the `ReadAt` sees only their parts in the first case |
| `a_chunk_that_is_answered_wrongly_long_is_a_fault` | bitmaps that are too short, a bit behind the last record, a record in both | `Error::Fault` for this pass, and nothing else |
| `an_answered_chunk_is_asked_again_after_growth` | `is_open_ended`, and the last chunk | as `the_pass_goes_on_after_growth` of phase 2 |
| `a_build_is_not_kept` | `is_kept` false, the hold is dropped | the pass is gone; two kept filters stay |
| `from_index_is_the_share_of_the_bytes` | every second chunk | the bytes of these chunks, divided by all |
| `an_answer_can_be_stopped` | `whole_chunk` that waits at a gate; `cancel` | as for a walk |

In `src/pass/property_tests.rs`: `whole_chunks_never_change_a_pass`: random files and a test that answers a random part of the chunks, with random open records.

*Task 5: measure.* `cargo bench --bench pass` before and after: no line slower by more than 3 in 100.

**Decisions left to the package:** the bytes of the index of a document; how `FirstBytes` and `Lines::grow` share the handle; whether the 16 is another number, by a measurement.

**Pitfalls**

- `pick` for lines finds a record by its position in the chunk. For a member of an object the name must be read too: there, walk.
- `Checked` keeps the density at the starts of the matches. They come from `Answered::starts`, and must be exact, or the marks differ.
- A chunk that is answered never indexes its lines on the way. The index run does that, as always.

**Done when** all checks pass and the report has task 5, and the time from `SourceFile::open` to `progress().done` for a file of 2 GiB with a saved index (goal: under 20 ms).

**Model:** Opus. **Needs:** s. **Branch:** `claude/p2x-b-saved-indexes`.

## Package c: Sessions on the disk

**Goal:** sessions can be made, listed, opened, renamed, duplicated and deleted in a folder, by one bigjson at a time; a crash at any moment leaves the old or the new state; and nothing that somebody else wrote can lead bigjson outside of it.

**Read first:** spec, section 14a, all of it, and 12 "File access"; `src/prefs.rs` and `src/folders.rs`, which do the same for smaller things.

**Files** (all in `crates/bigjson/`): those of the map. The tests lie in `src/saved_sessions/tests.rs`, because the module is not public. Must not touch: `src/files.rs`, `src/session/`, `src/server/`.

**Interfaces**

- Consumes: `Seal`, `IndexFolder::{new, sizes}` (their bodies are there already), `HistoryEntry`, `SessionView`, `SESSION_NAME_MAX_CHARS`, `SESSION_FILES_MAX`, `SESSION_STATE_MAX_BYTES`.
- Produces: the server part of "Seams" up to `same_name`.

**First step:** the task list, `2026-12-24-bigjson-phase-2x-c-session-store.md`.

**The state in the file.** First line, without line breaks in it:

```json
{"format":1,"name":"api errors","usedAt":1798114000000,"files":[{"key":"9c1e5b0a77d2f413","path":"./logs/events.jsonl","kind":"jsonl","origin":{"from":"folder","path":"./logs"},"held":true,"indexed":[{"container":[],"fields":["level","ts"]}]}],"view":{"active":"./logs/events.jsonl","places":[]},"history":[{"text":"level == \"error\"","starred":true}]}
```

Second line: `{"seal":"<64 hex digits>"}`, over the bytes of the first line without its line end. `kind`, `held` and `indexed` are left out when they say nothing. `origin.from` is `named`, `manifest`, `folder`, `pipe` or `dropped`. Paths in `view` are written as in `files`, always with `/`. A copy has `"copy":"<name>"` in place of `path`, in `files` and in `view`. `named` stands beside `view` when it is not empty. A field that this version does not know is kept when the state is written again.

**Tasks**

*Task 1: names, folders, secret.*

| Test | Input | Result |
|---|---|---|
| `which_names_are_allowed` | `a`; 64 and 65 characters, also of 4 bytes each; ` a `; empty; blanks; `a/b`; `a\b`; a line break; `CON`; `..`; `é` | allowed as `a`, or refused with `bad_name`; `CON`, `..` and `é` are names like others |
| `a_folder_name_is_safe_everywhere` | `API errors!`, `CON`, `..`, `日本`, 64 times `x` | `api-errors-<8 hex>`, `con-<8 hex>`, `<8 hex>` twice, 32 times `x` and the digits |
| `names_differ_only_by_more_than_case` | make `Audit`, then `audit` | `exists` |
| `the_secret_is_made_once` | `seal` from two threads and two `Folders` at once | one secret; the file has 32 bytes and the permission bits `600` (Unix) |
| `a_name_from_outside_is_no_folder` | `open`, `rename`, `duplicate` and `delete` with `../..`, `/tmp/x`, `a/b-12345678`, `a\b-12345678`, `C:x`, `.deleted-12345678`, `API-12345678`, an empty text, 1 MiB of `a` | `not_found` each time; a folder prepared at each place is untouched |
| `a_damaged_secret_is_not_replaced` | a file `key` of 31 bytes | `internal` with a sentence; the file is unchanged |

*Task 2: the state.*

| Test | Input | Result |
|---|---|---|
| `a_state_comes_back` | states with every field set and with none; names, paths and filters with quotes, line breaks and characters of 4 bytes; 500 files | equal |
| `paths_in_a_project_are_relative` | `--session-dir` at `<p>/sessions`; files in `<p>`, in `<p>/a/b`, beside `<p>`; the project moved to another folder | the first two are found there; the third stays absolute |
| `paths_in_the_users_folder_are_absolute` | without `--session-dir` | absolute |
| `a_relative_path_cannot_climb` | `./../x`, `./a/../../x`, `./` | the state is damaged |
| `a_state_of_somebody_else_holds_files` | sealed with another secret; without a second line; with one byte changed in the first line and still JSON; the sound state of another session of this user; a folder that was renamed by hand | `is_own` is false; files outside the project have `is_held`, those inside not |
| `without_a_project_all_files_are_held` | such a state in the user's own folder; with `--session-dir` at the home folder's child, at the root of a drive | all have `is_held` |
| `a_link_counts_by_its_end` | in the project: a link to a file inside, to one outside, to a link that leads outside, to `//server/x`, in a circle | only the first is not held; the test's own reader of links saw no question about a place outside |
| `a_copy_is_only_a_name` | `"copy"` with `../x`, `/x`, `a/b`, a name bigjson does not make; `origin` `pipe` with a `path` | `session_damaged`; taking such a file out deletes nothing |
| `a_path_that_is_not_utf8_is_not_remembered` (Unix) | such a file is added | the state is as before, and the caller learns it |
| `a_full_state_drops_the_oldest` | filters and places that would pass the limit; then a file that still does not fit | the oldest filters without a star, then the oldest places; the file is refused with a sentence, and the state stays readable |
| `a_held_file_stays_held` | such a session is opened, changed and written | sealed by this user now; the files are still held |
| `what_cannot_be_read_is_not_written_over` | no JSON; `format` 2; 64 MiB + 1 byte; 501 files; two files with one key; a key that is not 16 hex digits | `session_damaged`, with the reason; the file is as before |
| `unknown_fields_stay` | `"later":{"a":1}` in the state and in a file | still there after a write |

*Task 3: one at a time.* `File::try_lock` on `lock`. The test for two programs starts the test program itself again, as `tests/start.rs` does.

| Test | Input | Result |
|---|---|---|
| `listing_does_not_refuse_an_opener` | 1,000 times `list` on one thread and `open` on another, for a session that nobody has | never `session_busy`: `open` tries for 200 ms |
| `a_session_is_open_once` | open it twice, from two `SavedSessions` and from two programs | the second gets `session_busy`; the list says `elsewhere` |
| `a_dead_program_holds_no_lock` | the other program is killed | it opens |
| `without_locks_it_works` | a system that answers `Unsupported`, by a hook | it opens, and a line is logged |

*Task 4: making, renaming, duplicating, deleting.*

| Test | Input | Result |
|---|---|---|
| `other_folders_are_not_sessions` | in the folder: `src`, `.git`, `x-12345678` without a state, a **file** `y-12345678`, `z-12345678` with a state, `Z-12345678` with a state | only `z-12345678` is listed; the others are as before after a new start and after each request |
| `deleting_leaves_what_is_not_ours` | a session with `notes.txt` in it; a leftover `.deleted-12345678` with one; `.deleted-mine` | what is bigjson's is gone, the folders with `notes.txt` stay, `.deleted-mine` is untouched |
| `a_project_keeps_values_out_of_git` | the first session with `--session-dir`; the same with a `.gitignore` there; with a link of that name that leads to nothing; without `--session-dir` | `*/indexes/`, `*/copies/`, `*/lock`; unchanged; the link stays and nothing is made; none |
| `every_step_can_crash` | a hook that stops `create`, `write`, `rename`, `duplicate` and `delete` after each of their steps; then a new start | the old state or the new one; no half session in the list; what is left of a deletion is gone |
| `what_is_being_built_stays_for_a_day` | `SESSION_LEFTOVER_AGE`: a crash in `create` and in `duplicate`; `.new-12345678` changed a minute ago and one changed 25 hours ago, by the clock of the test; `.new-mine` | not listed; the first stays, the second is gone, the third is untouched |
| `a_new_session_is_sealed_for_its_real_name` | `create`, then a new start | `is_own` |
| `a_rename_keeps_the_folder` | rename an open and a closed session | the same id |
| `a_duplicate_has_no_indexes` | a session with indexes and copies | files, view, history, indexed fields and copies; new keys; no index files; `origin` and paths of copies lead into the new folder |
| `deleting_touches_only_the_session` | a link inside the folder to a folder with files; a file of the user in the session's list | both are still there |
| `a_link_is_no_session` | a link among the sessions; `sessions` itself a link in the user's folder; `--session-dir` a link | not listed; refused; the last one is followed once, and its real path is used |
| `the_list_is_quick` | 200 sessions, two of them damaged, one with 500 files | all are listed, the one used last first |

*Task 5: sizes.* `Entry` counts each file once, follows no link, and goes on after a file that vanishes. The session that is open here is marked by e2 from what it knows, and its lock is not tried.

**Decisions left to the package:** whether `duplicate` copies with a hard link where that is possible (planned: no, a copy of a pipe can grow).

**Pitfalls**

- On Windows a file that is locked or open cannot be renamed or deleted. The lock file lies inside the folder that `delete` renames: let the lock go last, and only then rename. Another program can take it in between; then the answer is `session_busy`.
- `rename` over an open file fails on Windows when another program reads it without sharing. Try again for up to a second.
- The state is read with a limit before it is parsed.

**Done when** all checks pass, on Linux; the report names what only a run on macOS or Windows can show.

**Model:** Opus. **Needs:** s. **Branch:** `claude/p2x-c-session-store`.

## Package w: Tab state and demo server

**Goal:** the class `Session` of the page knows the named session, restores and saves what it shows, and offers all actions for sessions, indexes and storage; the demo server answers them.

**Read first:** UI reference, sections 15 to 18; spec, section 12; `src/session.ts`, `src/files.ts`, `src/windows.ts` (read only); the task list of 2w.

**Files** (all in `web/`): those of the map. Must not touch: `src/windows.ts`, `src/client.ts`, `src/dataview.ts`, the panels of others.

**Interfaces**

- Consumes: the protocol.
- Produces: the TypeScript part of "Seams", the demo server, the stubs, the elements.

**First step:** the task list, `2026-12-24-bigjson-phase-2x-w-tab-state.md`.

**Tasks**

*Task 1: the demo server.* A handler file for each group: `handlers/{sessions,indexes,storage}.ts`. `test/demo-sessions.test.ts`:

| Test | Input | Result |
|---|---|---|
| `switching closes and opens the samples` | `session.open` of `march import` | the answer, then `files.updated` with `orders`, then `session.updated`, for two tabs |
| `the history is that of the session` | a filter in one session, then switch and back | not there; there |
| `an export makes it busy` | `exporting`, `session.open`; again with `force` | `busy`; it opens |
| `an index is built in steps` | `indexing` with a `Stepper`, `index.create` | `building` with a growing `share`, then `ready`; `index.stop` in between gives `stopped` |
| `an index changes no record` | the same filter before and after | equal windows and counts; `fromIndex` 1 |

*Task 2: restoring.* A place gets its filter, anchor and fraction before its view is opened, through the way of a changed place (`#open`), so nothing is drawn twice.

| Test (`test/saved-session.test.ts`) | Input | Result |
|---|---|---|
| `a session comes back` | two files, one zoomed with a filter and an anchor in the middle | the active file, its container, the filter in the input, the anchor on top; the first `view.window` asks from that anchor |
| `other files come back when they are activated` | the same | no `view.open` for the second file before that |
| `a record that is gone leads to its share` | an anchor that gets `bad_id` | the window at `fraction` |
| `a container that is gone leads to the file` | a container path that gets `container_gone` | the nearest one around it, as in phase 1 |
| `a filter that does not compile becomes a draft` | `filter` with a span | all records, the text in the input, `refused` set |
| `another tab that did not ask is told` | `session.updated` without a request | the topic `session` and the notice of UI reference 15 |
| `a lost connection keeps the place` | the connection comes back to the same `run` | the tab keeps what it shows; the session does not write over it |

*Task 3: saving.* `savestate.ts` holds two pure functions. `Session` sends `session.save` by `SESSION_VIEW_DELAY` and `SESSION_VIEW_INTERVAL`, and at once when the page becomes hidden. The tab that made a session sends it at once after the answer.

| Test | Input | Result |
|---|---|---|
| `a view of all places` (`test/savestate.test.ts`) | two files, 25 containers of one, filters, drafts | 20 places of that one, the newest first; no draft |
| `it comes back as it was` | `placesFor(viewOf(…))` | equal |
| `scrolling sends little` | 1,000 scroll steps in 20 seconds of a clock of the test | at most 5 messages, the last one after the end |
| `without a session nothing is sent` | the same | none |
| `a hidden page sends at once` | `visibilitychange` | one message |
| `a new session gets the view at once` | `createSession` with `current`, no other action | one message with all places, their filters and anchors; none from a second tab |
| `an old tab does not write` | a tab that is hidden, then `session.updated` | no message until it shows something new |

*Task 4: actions and stubs.* The members of `SessionAdditions`, each a request; `createIndex` and the like act on the container on screen; `indexes` follows `index.updated` and is asked for (`index.list`) when a container is shown. The signature lines of the four modules under "TypeScript", and `panels.ts`. In `test/layout.test.ts`: `every way leads to its place`: with stand-ins for the mounts, each handed-over function calls the right one, also when it was mounted later. The stubs, the two style sheets (linked by both HTML files after `filter.css`), the elements of the table under "Seams", the icon `i-layers`.

**Decisions left to the package:** whether places of files that are not active are created at once or when needed; the markup of the new elements.

**Pitfalls**

- `files.updated` comes before `session.updated`. Until the second one is there, a new file has no place to restore: hold its first view back while a session is being opened.
- A `view` in the answer can name files that are in `missing`.
- Two tabs save in turn. A tab sends only after the user did something in it; making a session is something.

**Done when** the four checks in `web/` pass.

**Model:** Opus. **Needs:** s. **Branch:** `claude/p2x-w-tab-state`.

## Package d: Field indexes on the disk

**Goal:** the indexes on fields of a container are built by a pass, lie in files that can be half written, damaged or old without doing harm, follow a file that grows, and answer a condition chunk by chunk.

**Read first:** spec, section 8a; the parts of a and b in "Seams" and their task lists; `src/pass/chunk.rs`.

**Files** (all in core): those of the map. Must not touch: `src/column/`, `src/cond/`, `src/pass/`.

**Interfaces**

- Consumes: `ColumnBuilder`, `Records`, `Plan`, `on_columns` (a); `IndexFolder`, `Seal`, `whole_chunk`, `Answered` (b); `FIELD_INDEX_MAX_SHARE`, `FIELD_INDEX_MIN_CHUNKS`.
- Produces: `fields.rs` of "Seams", for h.

**First step:** the task list, `2026-12-24-bigjson-phase-2x-d-field-indexes.md`.

**The files of a container.** `records.data` for the records parts and `<8 hex>.data` for each field, each with a list `….list`:

- A data file has a head: format and version, the container path, the field, `CHUNK_BYTES`, `INDEX_STEP`, a random name of 16 bytes (made as `IndexFolder` makes its numbers), and the seal of all that. Then pieces, one behind the other, in the order in which chunks were done. The head is written once.
- A piece has a head of fixed size: a mark, the number of the chunk, the start and end of its span, its number of records, the number of its run (`IndexFolder::stamp`), the sizes of summary and body, the SHA-256 of the body, and a seal over the head with the summary. The seal is that of this data file, with its random name in it. So a piece cannot be forged, and a piece of another field, file or session is none. SHA-256 went through 1.1 GB a second on one thread of the machine above.
- The list names for each chunk its piece, and the size of the data file at that time, sealed, replaced by rename. Without a list, or behind the size in it, the pieces are found by going from head to head. The first one that is not whole ends the search, and the file is cut there before anything is added.
- A piece counts only if the chunk has the same span now **and `IndexFolder::believes` its run number for the end of its span**. If a chunk has two that count, the later one does. One that does not count stays in the file, does no harm, and is written anew.

**A final chunk** is one after which the file goes on and whose last record ends before the end of the file; in a document, any chunk of a complete index. Only final chunks are kept.

**Tasks**

**Every change of a file goes through `IndexFolder::while_current`:** making a file, writing a piece, replacing a list, cutting and deleting. When it says `None`, the folder was cleared: the build answers as if the chunk were done, writes nothing, and `list` is empty.

**When no piece of a data file counts any more,** a build makes a new one with a new random name and drops the old one, so that it does not grow for ever.

*Task 1: writing and reading back.*

| Test (`src/fields/`) | Input | Result |
|---|---|---|
| `pieces_come_back_in_any_order` | 50 chunks written by 4 threads; opened with and without the list | all of them, equal |
| `a_torn_end_is_cut` | the file cut at every byte of its last two pieces | the pieces before it; what is added later is found the next time |
| `a_piece_from_a_lost_growth_never_counts` | run 1 indexes 3 chunks; the file grows by 2 full chunks; their pieces are written, and the run ends before `set_identity`. The file is cut back to the old size, and other lines of the same lengths are added. Run 2 opens it, saves the new state with `set_identity` as the record index does, and ends before it builds. Run 3 filters | the two old pieces are not used in run 2 or 3, with the list and without it; the result is that of the pass; after a build they are written anew |
| `a_piece_belongs_to_its_file` | a piece copied from the index of another field, of another file and of another session of the same user, with its head | not used |
| `a_cleared_folder_gets_nothing_from_an_old_build` | a build held at a gate before a piece, before its list and before `save`; `clear`; a new build in the new folder; then the gate opens | the files are those of the new build, byte for byte; the old pass ends without a failure |
| `a_full_list_of_runs_starts_anew` | 1,025 runs with one piece each | after the last one only its piece counts; the data file is a new one |
| `one_changed_byte_costs_one_chunk` | a byte changed in a summary, in a body, in a head | that chunk is not answered, the others are; `list` counts it as not there |
| `an_index_of_somebody_else_is_deleted` | another secret, another field in the head, a newer version | not in `list`; the files are gone |
| `a_full_disk_ends_the_build` | a file system that says "no space" at the third piece, by a hook | the pass fails with `NoSpace`; what is there is used; a new build goes on |

*Task 2: building.* `build` gives a test whose `whole_chunk` walks the chunk once, picks all its fields at once, and writes the pieces that are missing.

| Test (`tests/usage_fields.rs`) | Input | Result |
|---|---|---|
| `a_build_holds_every_final_chunk` | a file of 30 MiB with two fields | `chunks` is all but the last one; `count().share` went up to 1 |
| `a_second_field_reads_no_records_part` | build `a`, then `b` | the records parts are not written again |
| `a_stopped_build_goes_on` | stopped after 5 chunks by a gate, built again | 5 chunks are not read again |
| `a_build_follows_growth` | build; append 10 MiB; `grown` | the new final chunks are there; the old last chunk is there now |
| `a_file_that_grows_by_lines_is_not_written_all_the_time` | 100 appended lines, each with `grown` | no piece is written until the chunk is final |
| `a_field_that_is_ready_serves_alone` | `a` complete, `b` built for the first half; `a == 1 and b == 2` | the result of the pass; in the second half only records with `a == 1` are read |
| `the_room_is_shared` | a `Room` of 1 MiB, two builds | both fail with `IndexRefused`, "All indexes on fields together take 50 GB…" with the real numbers; `used` never passes the limit; after `remove` it is less |
| `an_index_as_large_as_the_file_is_given_up` | records that are only one text of 200 different bytes, more than 64 chunks (small ones) | `IndexRefused` with "An index on `a` would take more than half as much space as the file"; its files are gone |

*Task 3: answering.*

| Test | Input | Result |
|---|---|---|
| `half_an_index_is_used` | built up to the middle | the first half is answered, `from_index` about 0.5, the result is that of the pass |
| `a_removed_index_is_no_fault` | `remove` while a filter runs at a gate | the filter ends with the right result |
| `an_index_on_a_list_or_an_object` | indexes on `tags` and `user`; the conditions of `a_summary_speaks_only_of_the_field_itself` | as the pass |
| `an_index_before_growth_is_right_after_it` | the saved state, then the file has grown | the old chunks are answered, the others read |
| `the_summary_is_read_first` | a range that fits one chunk of 100, a counting file | 100 summaries and one body are read |
| `a_document_and_an_object` | an index on `customer.id` in `orders`, and on `id` in the members of an object | as the pass |

*Task 4: the property.* `indexes_never_change_a_filter` in `src/fields/property_tests.rs`: random files, with the generator rules of package a, task 5 (use small chunks: `Lines::with_chunks`); random fields; a random part of the index built; a random change after that (none, growth, a damaged byte, a cut file, a lost growth as above). In a quarter of the cases the indexed field is the parent of the tested path. Then random conditions through a whole pass, with and without the reader: equal `matched`, `checked`, `broken`, `too_large`, `density`, and the same records from `in_order`.

*Task 5: measure.* `benches/fields.rs` on its own file of 1 GiB with a level, a number, a timestamp, an id and a text: time to build on 1 thread and on all, size, the highest resident memory (as `benches/pass.rs` reads it) for files of 1 and of 4 GiB, and the times of the filters of "What field indexes are worth".

**Decisions left to the package:** the exact bytes; whether summaries lie in the list as well (planned: no; 24,000 small reads for a file of 100 GB take about 0.1 s in memory); how many bodies a thread keeps.

**Pitfalls**

- Two builds on one container at a time must not write one chunk twice. A chunk that somebody works on is passed over, and asked for again.
- `rename` and cutting a file that is open: on Windows, open for sharing and close before.
- A chunk whose span is the same can still have other bytes when the file was changed in place. The identity finds that, not the span. That, and the run numbers, are asked of `IndexFolder`, never guessed here.

**Done when** all checks pass, the property test has run once with 20,000 cases, and the report has task 5. Goals, on 4 threads for 1 GB, seals included: one field built in the time of 1.5 passes on that field, at most 12% of the file for a timestamp or an id and 1% for a few-valued field; `level != "info"` in under 20 ms, five minutes of `ts` in under 10 ms; the memory for 4 GiB at most 50 MB above that for 1 GiB (the prototype held four fields of 10 GB in 35 MB). Name what was missed.

**Model:** Opus. **Needs:** a, b. **Branch:** `claude/p2x-d-field-indexes`.

## Package e1: Sessions from the command line

**Goal:** a session is opened from the command line, holds the files with their saved record indexes, comes back as it was left, and is written at the right moments.

**Read first:** spec, sections 12, 13, 14a; the task lists of b, c, 2b-3 and 2h; `src/files.rs`, `src/files/track.rs`.

**Files** (all in `crates/bigjson/`): those of the map. Must not touch: `src/saved_sessions/`, `src/session/{filter,windows,export}.rs`, `src/files/passes.rs`.

**Interfaces**

- Consumes: `SavedSessions`, `Locked` (c); `IndexFolder`, `FirstBytes`, `Kept`, `Containers::{saved_in, keep_in, find, names_of}` (b); `sources::steps`, `open_all`, `SpareHandles`, `pipe::follow` (2h); `SESSION_WRITE_DELAY`, `SESSION_VIEW_INTERVAL`, `SESSION_PLACES_MAX`.
- Produces: `hello.session`, `session.save`, `session.mend`, `session.updated`; `Files::saved`, a stub of `Files::keep_in`, `File::{key, index_folder, identity}` for e2 and h. The other `session.*`, `storage.*` and `index.*` still answer `not_yet`.

**First step:** the task list, `2026-12-24-bigjson-phase-2x-e1-command-line.md`.

**Tasks**

*Task 1: the command line.*

| Test (`tests/cli.rs`, `tests/start.rs`) | Input | Result |
|---|---|---|
| `the_session_options` | `--session a f.jsonl`, `--session=a`, `--session` at the end | the name and the file, twice; a usage error, exit code 2 |
| `a_session_is_made_and_found_again` | start with `--session a f.jsonl`, stop, start with `--session A` | the file is open; `hello.session.name` is `a`; `folder` is there only with `--session-dir` |
| `files_are_added_once` | the same file twice, and through a link | one file |
| `sources_go_into_the_session` | `--session a` with a manifest, a folder and a plain file, twice | the files once, each with its origin; the last one is on the screen; more than 100 without `--yes`: exit code 2 and no session is made |
| `a_pipe_goes_into_the_session` | `--session a --from-pipe`, some lines, the end of the input, the end of bigjson; start again without a pipe | the copy lies in the session from its first byte and is still there; the file opens as `stdin`, indexed, with `input: "ended"`. With a first line `Starting server`, and with one JSON line that was opened with `--as jsonl`: the same kind after the new start |
| `two_pipes_in_one_session` | the same session, a second run with a new pipe; then one of the two files is closed | both have `input`, the first one `ended`; only the copy of the closed one is deleted |
| `the_kind_of_a_manifest_comes_back` | a manifest entry with `as`, for a file whose text says another kind; start again without the manifest | the same kind |
| `a_copy_in_a_session_has_no_lock_file` | `--session a --from-pipe`, while it arrives | the copy and its name file, no `.lock`; without a session it is there |
| `copies_that_nobody_names_go` | input that never opens (a document that is cut off by the end of bigjson, text in UTF-16); a session with a copy that its state names, one that it does not, the name files of both, and a `.lock` beside the first | no copy is left; the named copy and its name file stay, the others are gone |
| `a_pipe_without_a_session_leaves_nothing` | the tests of 2h | unchanged |
| `sessions_are_listed` | `--sessions` with none and with two, one with a control character in a file name | exit code 0; the lines, the character replaced |
| `a_busy_session_ends_the_program` | the session is open in another server | exit code 1 and the sentence of spec 17 |
| `a_name_that_is_not_allowed` | `--session a/b` | exit code 2 |
| `without_the_option_nothing_is_made` | start, open files, stop | no folder `sessions`, no `key` |
| `the_cache_options_leave_sessions_alone` | `--clear-cache`, `--no-cache` with a session | the session and its indexes are there and used |

*Task 2: restoring.* `src/files/restore.rs`: for each file `compare` with the identity in its `IndexFolder`: `Same` opens with the saved index; `Grown` opens with `FirstBytes` and then `grow`; `Changed` takes the folder that `clear` gives, and finds the containers of `named` again with `find`. Files open on the threads for opening, those of the view first; the answer waits for all that open or fail. They keep `SpareHandles` as `open_all` does; files that get no handle are in `missing` with `read_failed`.

| Test (`tests/sessions.rs`) | Input | Result |
|---|---|---|
| `a_file_that_has_not_changed_opens_indexed` | 20 MiB, twice, with a gate before every index | the second time `records` is known in `hello` |
| `a_file_that_grew_goes_on` | lines are added between two runs | all records; `added` is not told, because nobody saw the old number |
| `a_file_that_changed_is_indexed_anew` | another content of the same size | the right records |
| `too_few_handles_leave_files_out` | a session with 40 files, a limit of handles that allows 20 more, by a hook | the server answers; the others are in `missing`; `mend` opens one after files were closed |
| `a_list_in_a_changed_document_is_found_by_name` | `orders.json` with a place in `orders` and one in the list of its third record; then a longer first member | the place in `orders` leads to `orders`; the other one is gone |
| `a_file_that_is_gone_is_missing` | deleted; a folder in its place; no permission; UTF-16 | in `missing` with the code; the others are open |
| `missing_files_are_mended` | 500 missing files that are back: `open` for all; `move` for one; `move` with two files; `remove` | all open after **one** `files.updated` and one `session.updated`; it opens from there; `bad_request`; out of the state |
| `what_cannot_be_mended_stays_missing` | `open` for a file that is still gone, `move` to a path outside the root | an empty answer; still in `missing`, with `not_found` and `outside_root` |
| `a_session_of_somebody_else_opens_nothing_outside` | sealed with another secret, files inside and outside the project | the inside ones are open; the outside ones are `held`; a pipe and a device outside are never opened; `mend` opens one |
| `the_root_holds_for_a_session` (`tests/security.rs`) | `--root`, files outside, through `..`, a link, and `mend` | `outside_root` each time, with no word on whether the file exists |

*Task 3: writing.* One task for the open session, with a clock from the hooks.

| Test | Input | Result |
|---|---|---|
| `a_new_file_is_written_within_a_second` | `file.open` | the state on the disk has it after `SESSION_WRITE_DELAY` of the clock |
| `closing_a_file_takes_it_out` | `file.close` | not in the state; its index folder is gone, and its copy if it had one |
| `many_files_are_closed_together` | 300 `file.close` at once, 3 of them copies; the same with a stop between the writing and the deleting, then a new start | fewer than 10 `files.updated`, no `session.updated`, and at most two states written, by the clock of the test; the copies are gone, in the second case after the start |
| `a_view_is_written_every_five_seconds` | 50 `session.save` | one write for each interval, the last one with the last view |
| `the_end_writes` | `Running::stop`; the program with SIGTERM, SIGHUP and SIGQUIT (Unix) | the newest state |
| `a_folder_that_cannot_be_written_is_told_once` | permission taken away | one `error` without `re`, `write_failed`; the server goes on; after it comes back, the state is written |
| `the_history_goes_into_the_session` (`tests/prefs.rs`) | the three history keys, with and without a session | in the state; the preferences file is unchanged |
| `a_place_of_a_strange_file_is_left_out` | `session.save` with 21 places of one file, a path that is not open, a fraction of 7 | 20 places; left out; 1 |

**Decisions left to the package:** where the task that writes lives; how a held pipe path is told from a file without opening it (`metadata`, not `open`).

**Pitfalls**

- The access check of copies (`Access`) has one folder today. The folder of the open session comes and goes, so it needs a lock of its own, and a canonical path that is checked again like the first one.
- `clear` gives a new `IndexFolder`. A `Lines` that still has the old one must not be the one that is shown.
- The secret must not be in the log.
- `DeletedAtEnd` deletes the copy of standard input when the server ends. In a session it must only end the reading. A build of the record index is refused for that copy today (`is_kept` in `Files::read`): in a session it is kept.
- `begin_named_copy` makes a lock file and writes to the folder of the cache. In a session it makes none and writes to `Locked::copies`: `lock` in `NamedCopy` and in `pipe::State::There` becomes an `Option`.
- Copies and index folders are deleted after the state is written, by the task that writes it. `Place` deletes the copy at once, so in a session it does that only for one that was never opened.
- `OwnCopy` knows one copy. `input` of a restored copy comes from its origin in the state (`Pipe`) and is `ended`; `OwnCopy` stays for the one that arrives now.
- Files in `copies` are deleted only after the state was read without a fault and the lock is held, and before new input gets its copy.

**Done when** all checks pass, and by hand: a session with a file of 2 GiB, closed and opened again; the report has the time from the start of the program to the answer of the first `view.window`, with and without the session. Serves acceptance points 1, 5 and 6.

**Model:** Opus. **Needs:** b, c. **Branch:** `claude/p2x-e1-command-line`.

## Package e2: Switching, sessions from open files, storage

**Goal:** the page lists, opens, makes, renames, duplicates, deletes and leaves sessions without a new start of bigjson; a session made from open files has their indexes; storage is counted and cleared.

**Read first:** spec, sections 12 ("Sessions, indexes and storage") and 14a; the task lists of c and e1.

**Files** (all in `crates/bigjson/`): those of the map. Must not touch: `src/saved_sessions/`, `src/cli.rs`, `src/session/{filter,windows,export}.rs`, `src/files/passes.rs`.

**Interfaces**

- Consumes: what e1 produces; `SavedSessions`, `is_folder_name`; `IndexFolder::sizes`; `SESSION_UNUSED_AGE`.
- Produces: the requests `session.{list,open,create,rename,duplicate,delete}` and `storage.*`; the body of `Files::keep_in`.

**First step:** the task list, `2026-12-24-bigjson-phase-2x-e2-switching.md`.

**Tasks**

*Task 1: the simple requests.* `session.list`, `rename`, `duplicate`, `delete`. New `tests/switching.rs`:

| Test | Input | Result |
|---|---|---|
| `a_page_manages_sessions` | the four requests, on the open one, on a closed one, on one open elsewhere, on a damaged one | the answers and codes of spec 12; `state` of each in the list |
| `an_id_is_a_folder_name` (`tests/security.rs`) | `../..`, an absolute path, `a/b-12345678`, `C:x`, an empty text, to `open`, `rename`, `duplicate`, `delete` | `not_found` each time; nothing on the disk has changed |
| `a_rename_reaches_every_tab` | rename the open one | `session.updated` in two tabs |

*Task 2: switching.*

| Test | Input | Result |
|---|---|---|
| `switching_moves_every_tab` | two tabs; one opens another session | the answer, then `files.updated`, then `session.updated`, in this order for both; the views of the old files answer `not_open` |
| `a_refused_switch_changes_nothing` | busy elsewhere, damaged, no such id | the failure; files, views and counts go on |
| `standard_input_is_a_reason_to_ask` | `session.open` while it arrives, in a session and in none; after its end, in none and in a session; each with `force` | `busy` three times, not the fourth; with `force` the reading ends; the copy in the session stays with what has arrived, the other is deleted |
| `an_export_is_a_reason_to_ask` | an export held at a gate | `busy`; with `force` it ends with `cancelled` and leaves no file |
| `leaving_opens_nothing` | `session: null` | no files; the user's own history again; the state has all files |
| `a_close_just_before_a_switch` | `file.close` and `session.open` within 20 ms | no page gets a list with a file of the old session after `session.updated`; the state of the old session does not have the closed file |
| `the_same_session_again_does_nothing` | `open` with the id of the open one | the answer; no event; the views stay |
| `two_switches_at_once` | two tabs ask for two sessions | one after the other; the last one is open; no lock is left behind |

*Task 3: a session from open files.* Spec 14a, "A session from open files". `Files::keep_in` hands each open file its new `IndexFolder`: `set_identity`, then `Lines::keep_in` or `Containers::keep_in`. A copy is copied with `std::fs::copy` to a new name in `copies`, with its name file; the open file stays on the old one, and the state has the new one. **The new copy gets the modification time of the original** (`File::set_modified`): `copy` gives it a new one on Linux, and the identity contains the time. Then it is opened, and **its own identity** goes to `set_identity` and `keep_in`, because a file system can round the time. `file.reload` of such a file reads the new copy.

| Test | Input | Result |
|---|---|---|
| `a_session_from_open_files_opens_indexed` | open 20 MiB of lines and a document with `orders`, wait until both are indexed; `create` with `current`; stop; start with a gate before every index | `records` is known in `hello`, and `orders` is indexed when it is opened |
| `an_index_that_runs_is_saved_too` | the same while the index is held at a gate | the views stay open; the index is on the disk when it is done |
| `a_copy_goes_into_the_session` | a dropped copy; stop; delete the cache; start | the view stays open at first; then the file opens from the session, under the name that it was dropped with; `records` is known in `hello` and no chunk is read |
| `a_view_of_a_copy_is_remembered` | the same, with a filter and a place | they are restored |
| `a_pipe_that_still_runs` | standard input that is `arriving`; `create` with `current`, then with `force`; the same after it has ended | `busy`; the file stays open and is not in the session; copied, and there after a new start with `input: "ended"`. The ended one also with a first line `Starting server`, and with one JSON line that was opened with `--as jsonl`: the same kind after the new start |
| `a_copy_of_an_earlier_session_stays_there` | a session with a copy, `create` with `current` | both sessions have it; the view stays open; "Reload" reads the new one |
| `a_session_from_a_session` | another session is open | the old one has its files and is free; the new one has the same files, filters and places, the names of the indexed fields, and no index of a field yet; the history has the starred filters only |
| `a_refused_name_makes_nothing` | `a/b`; a name that is taken; a folder that cannot be written | `bad_name`, `exists`, `write_failed`; the old session is still open and no half one is left |

In `tests/upload.rs`:

| Test | Input | Result |
|---|---|---|
| `a_dropped_file_lands_in_the_session` | `POST /upload` with a session open, and after leaving it | in its `copies`, and allowed under a `--root`; in the cache again. After a new start the first one opens from the session |

*Task 4: storage.* `src/session/storage.rs`; it adds up in the background class of work, so that it holds up nothing.

| Test (`tests/storage.rs`) | Input | Result |
|---|---|---|
| `sizes_are_those_on_the_disk` | known files in all places | the sums |
| `clearing_spares_what_is_open` | a dropped copy that is open, one that is not, and the copy of standard input of another running bigjson | the second is gone; `freed` is its size, and the third was not in the sizes |
| `unused_is_old_or_orphaned` | sessions used 29 and 31 days ago; an index folder that no file names; one session open elsewhere | the indexes of the second, and the orphan; nothing of the one that is open elsewhere |

**Decisions left to the package:** how a long copying is told and stopped (planned: `cancel` works as for `file.open`).

**Pitfalls**

- Closing the file of standard input ends its `pipe::Place`, which deletes the copy. Leaving a session closes files too, and must not do that for a copy of the session.
- `tell_files_soon` tells what is open when it fires, up to 20 ms after a close, so it can fall into a switch. It must not see half of one: change the hub in one step under its lock, and call `tell_files` for the switch itself.
- An export must end with `cancelled`. The way that ends the requests of a closed file answers `not_open`: stop the exports first, in `src/session/tab.rs`.
- `Files::stop` ends everything. Switching must end files, but not the watcher, the threads of the passes or the tabs.
- The new lock is taken before the old session is let go.
- The path of an open copy and its path in the state differ after `create`. `session.save` names the open one: translate through `File::key`.
- A name for the list can come from a folder that is being renamed at that moment. A session that vanishes is left out, no failure.

**Done when** all checks pass. Serves acceptance point 4.

**Model:** Opus. **Needs:** e1. **Branch:** `claude/p2x-e2-switching`.

## Package f: Sessions and storage in the page

**Goal:** everything of UI reference 15 and 17, the keys of 18, and `Indexes…` in the menu of a file.

**Read first:** UI reference, sections 1, 3, 8, 11, 13 and 15 to 18; `src/layers.ts` (read only); the demo with `npm run dev`.

**Files** (all in `web/`): those of the map, with their tests. Must not touch: `src/session.ts`, `src/layers.ts`, `src/layout.ts`, `src/panels.ts`, `src/demo/`, the files of g.

**Interfaces**

- Consumes: `Session` with `SessionAdditions`, `openMenu`, `openDialog`, `toast`, `indexEntry`, `buildingText`.
- Produces: `mountSessions`, `mountStorage`, and the actions `openSessions` and `openIndexes` where "Seams" hands them over.

**First step:** the task list, `2026-12-24-bigjson-phase-2x-f-sessions-page.md`.

**Tasks**

*Task 1: button, menu, small dialogs.* `test/sessionspanel.test.ts`:

| Test | Input | Result |
|---|---|---|
| `the button names the session` | none; one; a name of 64 characters | `No session`; the name; the whole name in the tooltip |
| `the menu offers what fits` | with and without a session, with and without files | the entries of UI reference 15 |
| `a session is saved from what is open` | `Save as session…`, `Enter` | `createSession(name, 'current')` with the name of the active file |
| `a new session starts as chosen` | both choices; no open file | `current`, `none`; the choice is not shown |
| `a wrong name is told at once` | `bad_name`, `exists` | the sentence below the field; the dialog stays |
| `copies and a running pipe` | an answer that takes long; `busy` with a pipe | `Copying N files…`; the question, `force` |
| `an export asks first` | `busy` | the question; `Stop it and switch` sends `force` |
| `standard input asks first` | `busy` with a file that has `input`: arriving, ended, in the session and not | the texts of UI reference 15; `Switch` sends `force` |

*Task 2: the dialog `Sessions`.* `the list says what each one is` (all four states), `the arrows move and enter opens`, `a session elsewhere cannot be opened`, `deleting says what goes` (the size; the sentence about copies of a pipe), `the focus goes to the next row`, `finding from eight on`, `a name is text` (`<img onerror=…>` as a name and as a file name: text nodes only).

*Task 3: files that are not there, empty screen, closing.* In `sidebar.ts`, `topbar.ts` and `banner.ts`:

| Test | Input | Result |
|---|---|---|
| `missing files stand below the open ones` | three of them with three reasons | the texts of UI reference 15; not `aria-current` |
| `a missing file can be found or taken out` | the menu | `mendFiles` with `move` and the picked path, with `open`, with `remove` |
| `files of somebody else wait for a word` | two that are held | the banner with the number; `Open them all` sends one request with both |
| `the empty screen goes on` | none, two, seven sessions | no list; two; five and `All sessions…` |
| `closing many files asks once` | `Close the others` and `Close N files` with 3 files, 2 of them with indexes; the same with `stdin` among them | one question with the sum; the question of 2h with the sentence about the indexes |
| `several pipes are closed with one question` | a session with two files that have `input`, both `ended`; then one still `arriving`; with another file (`closeFiles` looks for one only) | the texts of UI reference 15; one `closeAll` with all |
| `a stopped bigjson names the session` | the connection is lost, without a session; with the names `a`, `my logs`, `x; rm -rf ~` and `$(x)`; with `folder` | the files as before; `--session=a`, `--session="my logs"`, `--session="x; rm -rf ~"`, and `Start it again with this session.` without a command; also `--session-dir=…`, quoted |
| `the menu of a file leads to its indexes` | `Indexes…`, after `Close the others`, for a file that is not active | the file is active, the file itself is on the screen, `openIndexes` was called |
| `the empty screen leads to all sessions` | `All sessions…` | `openSessions` was called |
| `closing asks only for indexes` | a file with and without field indexes, with and without a session; a dropped copy with an index | asks only for those with an index; the sentence about the copy |
| `the row tells of an index` | `buildingText` gives a text | shown in place of the records |

*Task 4: storage.* `test/storagepanel.test.ts`: `the figures of all parts`, `clearing tells what it freed`, `copies are asked about`, `nothing to clear is disabled`, `waits for the sizes`.

*Task 5: keys.* `Shift S` and `I` in `help.ts` and in `LISTED` of `e2e/keys.spec.ts`. Write the two steps there too: the file demands one for each entry, and it runs against the program, which answers `not_yet` in this wave. So they only look that the dialog and the panel open. j runs them.

**Decisions left to the package:** how the time of the last use is worded beyond the given examples; the layout of rows below 480px within the rule of UI reference 18.

**Pitfalls**

- A row is changed, never made again, so that focus and double-click survive, as in `mountFiles`.
- Names and paths are untrusted: text nodes, and `title` through the property.
- `Shift S` must not fire in an input or while a dialog is open.

**Done when** the four checks in `web/` pass, and every screen was looked at in the demo in both themes at 1,400, 900 and 380 px and gone through by keyboard alone; the report says what differs from the sketches.

**Model:** Sonnet. **Needs:** w. **Branch:** `claude/p2x-f-sessions-page`.

## Package g: Indexes in the page

**Goal:** everything of UI reference 16.

**Read first:** UI reference, sections 1 ("Drawer"), 3 (field card), 9, 16 and 18; `src/statusbar.ts`.

**Files** (all in `web/`): those of the map, with their tests. Must not touch: `src/sidebar.ts` (f calls your two functions), `src/session.ts`, `src/layout.ts`.

**Interfaces**

- Consumes: `Session.{indexes, createIndex, rebuildIndexes, stopIndexes, deleteIndex, saved}`, `openStorage`, `saveAs`, `openIndexes`, `addIndexes`, `Place.{profile, count}`, `AppliedFilter.unindexed`.
- Produces: `mountIndexes`, `indexEntry`, `buildingText`.

**First step:** the task list, `2026-12-24-bigjson-phase-2x-g-indexes-page.md`.

**Tasks.** `test/indexpanel.test.ts` and `test/statusbar.test.ts`:

| Test | Input | Result |
|---|---|---|
| `each state has its line` | the four states, for records and fields | the texts of UI reference 16 |
| `progress moves without drawing anew` | 100 `index.updated` | the same row elements; the focus stays |
| `a field is added` | pick `level`, `Enter` | `createIndex(['level'])`; the input is empty and has the focus |
| `a field in a list names the list` | `items[].price` | the note; `createIndex` with the field as typed |
| `why nothing can be added` | the three reasons, and 16 fields | the texts; the button `Save as session…` in the first case |
| `the menu of a field` | building, ready, stopped, failed | the entries; `Stop` only while it builds, `Go on` only when it is stopped or has failed, which calls `createIndex` |
| `rebuilding asks first` | `Rebuild all…`, with and without a session | the question; `rebuildIndexes`; the button is not there |
| `every way leads on` | `Storage…`, `Save as session…`, the hint in the status bar with and without a session | `openStorage`; `saveAs`; `addIndexes` with the fields; `saveAs` first, and the fields when a session is there |
| `a drawer follows the container` | zoom into a list, another file | the indexes of that one |
| `the field card has one line` | `indexEntry` for a field without, with, and with a growing index; a small file; no session | the three forms; `null` twice |
| `the count says that an index helped` | `fromIndex` 1, 0.5, 0.49, absent | `· index` twice, then not |
| `a slow filter offers an index` | `elapsed` 1,001 and 1,000 with `unindexed` of one and two fields; the same filter again | `Index level`, `Index 2 fields`; nothing at 1,000; not a second time |
| `the end is announced once` | building, then ready | the `role="status"` has `level is indexed` once |

**Decisions left to the package:** how the input offers names (the pattern of `completion.ts` or a plain `datalist`; the first one if it can be reused without a change).

**Pitfalls**

- `index.updated` comes for the container on screen only. After a switch of files the old one must not be shown for the new one.
- `elapsed` counts the work of the pass, also when a kept result answers at once.

**Done when** the four checks in `web/` pass, and the panel was looked at in the demo with `indexing` steps in both themes at 1,400 and 380 px, and used by keyboard alone.

**Model:** Sonnet. **Needs:** w. **Branch:** `claude/p2x-g-indexes-page`.

## Package h: Field indexes in the server

**Goal:** the user indexes fields of a file in a session; filters use what is there at that moment, and stay right whatever happens to the file, the index and the session.

**Read first:** spec, sections 8a, 12, 14a; the task lists of d, e1 and e2; `src/files/{track,passes}.rs`, `src/session/filter.rs`.

**Files** (all in `crates/bigjson/`): those of the map. Must not touch: `src/saved_sessions/`, `src/session/{windows,export}.rs`.

**Interfaces**

- Consumes: `FieldIndexes`, `FieldReader`, `Room`, `indexed_field` (d); `Files::{saved, keep_in}`, `File::{key, index_folder, identity}`, the state with `indexed` and `named` (e1, e2, c); `IndexFolder::{record_index, clear}` (b); `Passes::open`; `FIELD_INDEX_MIN_BYTES`, `FIELD_INDEXES_MAX`, `FIELD_INDEXES_MAX_BYTES`, `UNINDEXED_FIELDS_MAX`.
- Produces: `index.*`, `index.updated`, `unindexed`, `fromIndex`, `OpenFile::indexes`; the real numbers for `fieldIndexes` in `storage.get`.

**First step:** the task list, `2026-12-24-bigjson-phase-2x-h-server-indexes.md`.

**Tasks**

*Task 1: building.* `src/files/indexes.rs`: for each container with indexes one hold on a build pass, as long as the file is open: so growth reaches it by `Passes::grown`. The indexed fields stand in the state of the session, and are opened with the file.

| Test (`tests/indexes.rs`; the files are above `FIELD_INDEX_MIN_BYTES` only where it matters: a hook lowers it) | Input | Result |
|---|---|---|
| `a_field_is_indexed` | `index.create` with `level` | `building`, a growing `share`, `ready` with `bytes` and `builtAt`; at most 10 events a second, the last one is there |
| `an_index_is_there_after_a_new_start` | stop, start | `ready` at once; no chunk is read, as the `PassGate` tells |
| `half_an_index_goes_on` | stopped at a gate, a new start | it goes on, and reads the rest only |
| `what_is_refused` | no session; a small file; a container in a line; 17 fields; a path that starts with `[]`; `level ==`; no room | `no_session`; `index_refused` with a sentence each |
| `a_field_in_a_list_indexes_the_list` | `items[].price` | an entry `items` |
| `a_file_tells_its_indexes` | build, delete, rebuild | `files.updated` with `indexes`, once when a build ends and not for each piece; without the field; with it |
| `stopping_and_deleting` | `index.stop` and `index.delete` while it builds and after it | `stopped`, used; gone from the list, the state and the disk |
| `a_build_leaves_room_for_filters` | a build held at the gate, a filter with a window | the window is answered while the build runs; both end |

*Task 2: filters.* `ByCondition::whole_chunk` asks the `FieldReader`, on a thread with the stack of conditions. The reader is made when the view is opened, and again when an index has become `ready`: the pass then goes on with it.

| Test (`tests/filter.rs`) | Input | Result |
|---|---|---|
| `an_index_changes_no_answer` | 30 conditions on a file with mixed types, before an index, while it is half built, and after | equal counts, `ticks`, windows from both ends and exports |
| `an_index_reads_nothing` | `level == "error"` with a complete index | `fromIndex` 1 except for the last chunk; the count of read chunks is 1 |
| `one_index_serves_while_another_is_built` | `level` ready, `ts` held at a gate; a filter on both | the right count; fewer records are read than the file has |
| `what_could_be_indexed` | filters on indexed and other fields, on `$line`, on 6 fields; without a session | `unindexed` with the right ones, at most 4; without a session too |
| `a_damaged_index_is_repaired` | a byte is changed on the disk | the right count; the index is built again, once |

*Task 3: changes.*

| Test | Input | Result |
|---|---|---|
| `an_index_follows_a_growing_file` | 3 chunks are appended, under an open filter | the count is right at the end; `chunks` goes up; then the same after a new start |
| `a_changed_file_gets_new_indexes` | changed in place, then `file.reload` | the old index answers nothing any more; the new one is built without a request |
| `a_list_in_a_changed_document_is_indexed_again` | indexes on `orders` and on the list of its third record; then a longer first member and `file.reload` | the first one is built again, the second one is dropped |
| `another_kind_gets_none` | `file.reload` with `as` | the indexes are deleted; the list is empty |
| `a_switch_ends_the_builds` | `session.open` while it builds | no file of the old session is open or written any more; back in it, the build goes on |
| `a_session_from_a_session_builds_its_fields` | `create` with `current` from a session with a ready index and one that is being built, under an open filter | the old build ends and nothing is written to the old folder any more; the fields are built in the new one; the count is right before, during and after |
| `a_file_that_is_closed_takes_its_indexes_along` | `file.close` | the folder is gone, the room is free |

*Task 4: rebuilding.* `index.rebuild` ends the views and passes of the file, calls `IndexFolder::clear`, and reads the file with the new folder, as `file.reload` does. The old `File` can live a moment longer: it has the old folder, which writes nothing any more. The indexed fields are built again from the state.

| Test | Input | Result |
|---|---|---|
| `rebuilding_reads_the_file_again` | lines and a field indexed; then, with bigjson running and after a new start, a change in the middle that moves line starts and changes values, with size and time put back; a filter; `index.rebuild` | before: a wrong count is possible and not judged; after: records, numbers, windows and counts are those of a new bigjson without a session; views answer `not_open` |
| `rebuilding_during_a_build` | held at a gate | one index at the end, and nothing of the old one |
| `a_folder_that_cannot_be_cleared` | permission taken away | `write_failed`; the old state is read as before |
| `the_records_tell_their_size_and_time` | `index.list` for the file, for `orders`, for a small file, without a session | `bytes` and `builtAt` of each; 0 and `null` twice |

*Task 5: storage.* The `Room` starts with what all sessions of the folder have. `storage.clear` with `unused`, `session.delete` and a duplicate change it. Two running programs count apart; the spec allows that.

**Decisions left to the package:** when exactly a running pass takes a new reader; whether the build of several fields asked for one after the other is joined.

**Pitfalls**

- The name of a pass stays `filter:` and the text. A kept result was made with or without an index: that must not matter, and it does not, because the results are equal.
- The build pass holds the container. A `Track` closes when its last holder lets it go: the index of a zoomed container must not keep it open for ever. **Decision:** a build holds its container until it is ready; after that, only for the file itself.
- `forget` ends a build with `Changed`. That is no failure to show.
- 16 builds of 16 files are one line: at most two builds run at a time, or the turns of a filter get rare.

**Done when** all checks pass, and by hand on a file of 10 GB from `cargo xtask gen` (deleted afterwards): the time to build `level` and `ts`, the times of `level != "info"` and of five minutes of `ts` as the page gets them (`elapsed`), the resident memory during the build. Goals: under a second for both filters, and for the memory under 300 MB on 4 cores: the rule is 5 MB for each thread and field, beside what a pass takes. On more cores it is more. Serves acceptance points 2 and 3.

**Model:** Opus. **Needs:** d, e2. **Branch:** `claude/p2x-h-server-indexes`.

## Package j: Joining

**Goal:** the real program and the real page work together in three browsers, the demo server says the same as the program, and each acceptance point is checked or handed to the owner with exact steps.

**Read first:** spec, sections 17, 18 and 19 (phase 2x); "Acceptance" and "Spec coverage" below; the reports of all packages; the task list of 2g.

**Files**

- Change: `web/contract/{contract.test.ts,servers.ts}`, `web/e2e/{program,page}.ts`, `web/e2e/safety.spec.ts`, `README.md`
- Create: `web/e2e/{sessions,indexes}.spec.ts`
- May mend: any file, when one of your tests shows a fault that lies between two packages. Each such change is a commit of its own and is named in the report. A fault that needs a new design goes back to the coordinator.

**First step:** the task list, `2026-12-24-bigjson-phase-2x-j-joining.md`.

**Tasks**

*Task 1: both servers say the same.* In `web/contract/contract.test.ts`; ids, paths, sizes and times are left out:

| Test | Input | Result |
|---|---|---|
| `a session goes round` | create from the open files, save a view, leave, open | equal `session` and `files`, the same order of events |
| `refused names have the same code` | `a/b`, empty, a name that is there | equal |
| `an index goes round` | create, wait for `ready`, rebuild, wait, delete | equal states, and equal `refused` without a session |
| `filters agree with an index` | the ten conditions of phase 2 | equal records and counts |
| `the history belongs to the session` | a star in one session, then another session | equal |

*Task 2: end to end.* `sessions.spec.ts` and `indexes.spec.ts`, with the real program:

| Test | Steps | Result |
|---|---|---|
| `comes back to its place` | open two files, filter, scroll to the middle, zoom in the second; `Save as session…`; stop; start with `--session` | active file, filter, count, top record, the zoomed list |
| `switches in two tabs` | two browser tabs, `Shift S`, another session | both follow; the toast in the second |
| `survives a kill` | scroll, wait for the state on the disk, kill the program, start | the place |
| `finds a file that has moved` | move a file between two runs; `Find it…` | it opens with its filter |
| `opens nothing of a stranger` | a session folder written with another secret, a file outside | the banner; `Open them all` opens it |
| `manages sessions by keyboard` | make, rename, duplicate, delete without the pointer | the list at each step |
| `a second program is refused` | the same session twice | exit code 1 and the sentence |
| `indexes a field and uses it` | a file of 300 MiB made by the test; `I`, `level`, `Enter`; then the filter | `ready`; `· index` in the status bar; the same count as before |
| `keeps an index over a new start` | stop, start, the same filter | `· index` at once |
| `follows a growing file with an index` | lines are appended under the filter | the count |
| `clears storage` | `Storage…`, the cache | `Freed …`; `0 B` |
| `names from a session are text` (`safety.spec.ts`) | HTML in a session name, a file name and an indexed field | shown as text; no violation of the policy |
| `fits a narrow window` | 380 px, all dialogs and the drawer | nothing overlaps or is cut |
| `every shortcut` (`keys.spec.ts`, by f) | run as it is | each does what it says |

*Task 3: README.* Sessions; `--session-dir` in a project, and what its `.gitignore` leaves out; that a folder given with `--from-dir` is not read again when a session opens, and that the same command again adds what is new; what an index is good for and for what not, with the numbers of h, and that it saves no computing time for a rare literal text.

**Pitfalls**

- A file of 300 MiB for each browser takes time: make it once for all three.
- `BIGJSON_DATA_DIR` is one for each test, or they meet in one folder of sessions.

**Done when** `npm run contract` and `npm run e2e` pass in three browsers, run on the machine of the session, and every row of "Acceptance" has a result.

**Model:** Opus. **Needs:** all others. **Branch:** `claude/p2x-j-joining`.

## Acceptance

The commands run at the root of the repository, after `npm ci` and `npm run build` in `web/` and `cargo build --release -p bigjson -p xtask`.

| Point (spec, section 19, phase 2x) | In a cloud session | Not possible there, and who checks it |
|---|---|---|
| **1.** A session with a file of 10 GB opens again without indexing | `a_file_that_has_not_changed_opens_indexed` (e1), `a_session_from_open_files_opens_indexed` (e2), `comes back to its place` (j); e1 measures 2 GiB | The feel on a real computer. **The owner:** `cargo xtask gen --dataset events --size 10GB --out target/gen/10g.jsonl`, then `target/release/bigjson --session big target/gen/10g.jsonl`. Wait for `indexed`, filter `level == "error"`, scroll to the middle, Ctrl+C. Start `target/release/bigjson --session big`. Expected: the same rows at once, with exact numbers |
| **2.** The same result with and without indexes | `columns_never_change_a_result` (a), `indexes_never_change_a_filter` (d), `an_index_changes_no_answer` (h), `filters agree with an index` (j) | nothing |
| **3.** Under a second on 10 GB | h, by hand | **The owner,** with the session above: `I`, add `level` and `ts`, wait for `ready`; filter `level != "info"`, then `ts >= 2026-12-15T10:00 and ts < 2026-12-15T10:05`. Expected: complete at once, `· index` in the status bar |
| **4.** Sessions by keyboard, and a second tab follows | `manages sessions by keyboard`, `switches in two tabs` (j) | nothing |
| **5.** A session of somebody else | `a_session_of_somebody_else_opens_nothing_outside`, `the_root_holds_for_a_session` (e1), `an_id_is_a_folder_name` (e2), `an_index_of_somebody_else_is_deleted` (d), `opens nothing of a stranger` (j) | A network path on Windows: the owner, or phase 5 |
| **6.** Killed at any moment | `every_step_can_crash` (c), `a_torn_end_is_cut` (d), `survives a kill` (j) | A power failure |

## Spec coverage

| Spec | What | Package and task |
|---|---|---|
| 6 Index cache | Saved in a session from 1 MiB on; goes on after growth; once a minute | b 2, 3; e1 2 |
| 8a What is kept | Columns, summary, records part; values as written; 1 KiB | a 1, 2; d 1 |
| 8a What is kept | The last chunk is never kept | d 2 |
| 8a How a filter uses it | One evaluator; once for each value; summaries first; sets of results; open records are read | a 3, 4, 5; b 4; d 3; h 2 |
| 8a Which fields | Paths of names, lists, 16 fields, containers, 256 MiB | d (`indexed_field`); h 1 |
| 8a Building | A pass; turns; several fields in one; stop and go on; memory; 50 GB; half the size | d 2; h 1, 5 |
| 8a When the file changes | Growth, change, gone | d 2, 3; h 3 |
| 8a When the file changes | Lost growth; Rebuild; lists by name | b 1, 3; d 1; h 3, 4; g |
| 8a With editing | The rules for phase 3 | "Not in this phase" |
| 8a When an index is damaged | Checksums, versions, seals; built again once | d 1; h 2 |
| 12 | Requests, events, fields, codes; `--read-only`, `--root` | s 1; e1 2, 3; e2 1 to 4; h 1, 2, 4 |
| 12 Preferences | The history of the session | e1 3; w 1 |
| 13 | `--session`, `--session-dir`, `--sessions`; exit codes; the cache options | e1 1 |
| 14 | Copies in a session | c 2, 4; e2 3 |
| 14a What it remembers | Files, screen, history, indexes, copies | c 2; e1 2, 3; w 2, 3 |
| 14a On the disk | Folder, name, state, paths, permission bits, times of writing, damage, what is a session, `.gitignore` | c 1, 2, 4; e1 3 |
| 14a One bigjson at a time | The lock | c 3; e1 1 |
| 14a Opening | Same, grown, changed, gone, lists by name | b 3; e1 2; f 3 |
| 14a A session from open files | Indexes, copies, a running pipe, another session | b 2, 3; e2 3; f 1 |
| 14a Switching | Order, `force`, all tabs | e2 2; w 1, 2; f 1 |
| 14a What is trusted | Seals and their purposes, held files, the project, roots, links, copies, ids, limits | s 3; b 1; c 1, 2, 4; d 1; e1 2; e2 1 |
| 14a Storage | Sizes, clearing, deleting | c 4, 5; e2 4; h 5; f 4 |
| 17 | The nine new rows | c; e1; e2; h; f 1; g |
| 18 | The property tests; crashes; security; the three targets | a 5; d 4, 5; c 4; e1 2; h |
| 20 | The new rows | s 2; c 2; h 1 |
| UI reference 15 | Button, menu, dialogs, switching, restoring, missing files, empty screen, closing | f 1 to 3; w 2 |
| UI reference 16 | Panel, field card, sidebar, status bar | g; f 3 |
| UI reference 17 | Storage | f 4 |
| UI reference 18 | Keys, narrow windows, wording, roles, demo | f 5; g; w 1; j 2 |

## Not in this phase

| What | Where it comes, or why not |
|---|---|
| Pending changes in a session | Phase 3 at the earliest; the spec says that they live in memory only |
| Indexes beside pending changes | Phase 3 (packages 3c and 3d) keeps the rules of spec 8a, "With editing": `whole_chunk` answers for the file, and every record that a change touches is moved to `open` and tested as it looks now. An edit never writes an index. Save ends with new indexes on the same fields. `Answered::open` is made for this: no signature has to change |
| Pending changes as a reason for `busy` | Phase 3; `force` is there |
| Schema checks from indexes | Phase 4 can hand in a `whole_chunk` of its own; nothing is planned |
| Indexes on fields inside a list (`items[].price`) as such | The list is indexed as a whole, which answers the same filters |
| A sorted view by a field | Not asked for. Columns do not give an order over the file |
| An index for searching texts (`contains` on a field with long texts, a bare `"text"`) | Not asked for, and it would be larger than the file. `contains` on an indexed field with short texts is fast already |
| Compressing the columns | It needs a crate. Timestamps and ids would shrink by about half; the reading would get slower |
| Sharing a session between two running programs | See question 7 |
| Reading a folder or a manifest again when a session opens | The same command again does it |
| The npm packages, a release | With the owner |

## Questions for the owner

This plan goes on with the proposed answers. Another answer changes only the package named.

| # | Question | Proposed answer | If you say no |
|---|---|---|---|
| 1 | May the two keys `Shift S` (sessions) and `I` (indexes) be taken? | Yes | Two rows in f and j |
| 2 | Without a session, the copy of what was piped in is deleted when bigjson ends (package 2h). In a session it is kept until you close the file, whatever its size. Right? | Yes: keeping things is what a session is for, and there is no other copy | It is deleted there too, and the session loses the file: e1 |
| 3 | Does a new session start with your starred filters? | Yes, with the starred ones only | One line in e2 |
| 4 | Two browser tabs show different things. Which one does the session remember? | The one in which you did something last | Remembering each tab needs a list of windows: w, e1 and the protocol |
| 5 | Below 256 MiB no index on fields is offered: a filter takes 0.2 seconds there at most. Is that right? | Yes | One number in s |
| 6 | "The open tabs" of your request is read as: the open files, the active one, and in each file the containers that were zoomed into. Right? | Yes | w and e1 |
| 7 | A session is open in one bigjson at a time; the second one is refused. Or should it open for reading only? | Refused: simple, and nothing is lost | A second mode without writing, in c, e1, e2 and f; about one package more |
| 8 | A file that has changed (not only grown), or was saved in phase 3, gets its indexes built again by itself. Or only when you ask? | By itself: 1 to 2 seconds for each GB, in the background | A state `out of date` in s, h and g |
| 9 | All indexes on fields in one folder of sessions together take at most 50 GB. Then building stops; nothing is deleted by itself. Is that the right size? An index on a timestamp takes a tenth of its file: 10 GB for a file of 100 GB | Yes | One number in s, or an option `--index-limit` in e1 |
| 10 | Duplicating a session does not copy its indexes: they are built again when it is opened. So it is quick and takes no space twice | Yes | c 4 copies them |
| 11 | Closing a file takes it out of the session and deletes its indexes, after a question when it has indexes on fields. Or should a session keep files that are closed? | Taken out: what you see is what the session has | A list of closed files in s, e1 and f |
| 12 | A session folder made by somebody else, for example in a shared project: files **inside** the project (the folder around the folder of `--session-dir`) are opened without asking; files outside are listed, but opened only after your word; indexes are built anew | Yes. A path in a file from a stranger can lead anywhere, and a forged index can hide records | The seal goes; c, d and e1 get simpler and trust more |
| 13 | With `--session-dir` in a project, indexes and copies hold values from your logs and could be committed by accident. Should bigjson write a `.gitignore` there that leaves them out? | Yes, unless there is one already. The state, with paths and filters, is not left out, so that a session can be shared on purpose | One step less in c |
| 14 | Sessions lie in bigjson's data folder and hold values from your files, unencrypted, readable only by your user. Enough? | Yes, as with the copies today | Encryption needs a crate and a password |
| 15 | May this phase come before editing (phase 3)? | Yes: phase 3 can keep every rule here | The order of the coordinator; nothing in the plan |
