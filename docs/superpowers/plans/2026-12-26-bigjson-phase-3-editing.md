# bigjson phase 3: Editing — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The user changes values, keys and whole records, one by one or all that match, sees every change before it counts, undoes and redoes, and saves. Save writes the new file beside the old one and gives it the name only when it is complete. Whatever goes wrong before that moment, the file of the user is as it was and the changes are still pending.

**Architecture:** Everything that is pending comes down to **splices**: new bytes in the place of a part of the file on the disk. They count in the bytes of the opened file and never overlap. Single changes become splices when they are made. A bulk change stays an action with a frozen set and is applied when a record is read. Readers do not know the list of changes: they ask a small trait, `Laid`, "which records of this chunk are touched, and how does this one look now". The pass of a view is derived from the one before it, so an edit tests one record again and not the file. Save copies the untouched bytes, puts in the splices, and swaps the file with one rename. The changes live in the server and are shared by all tabs.

**Tech Stack:** as in phase 2z, and one new crate, `fs4` 1.1.1, for the free space of a disk (decision 40). No new npm package. Rust 1.96.0 (edition 2024).

## What was tried before this plan was written

The seams were built in a scratch copy of `main` as of `cc5cb28` (it has PRs 118 and 119) with the pull request 120 (`dacdd49`) merged in. The copy is thrown away. After two reviews of the plan the seams were changed and all of this was done again. "Run" means that the code did its work and the result was looked at; "compiled" means only that.

| What | Result |
|---|---|
| `cargo clippy --workspace --all-targets -- -D warnings` with all Rust seams, unused stubs allowed | clean |
| The same clippy for `x86_64-pc-windows-gnu` and `aarch64-apple-darwin`, without the tests | clean. **Compiled only**: nothing ran on Windows or macOS |
| `cargo protocol-types`; in `web/` `npm run typecheck` and `npm run check` with all TypeScript seams | clean |
| The Rust tests that exist, on the tree with the seams | 1,966 pass, 4 fail. The four are closed lists of messages and codes, which s1 makes longer: `the_list_of_changes`, `the_requests_are_those_of_the_spec`, `every_request_has_an_example`, `the_code_of_a_query_is_spelled_as_in_the_spec`. In an earlier full run `an_export_ends_with_its_file` met a race that is on `main` (package s1, task 5); the seam has the cure |
| The page tests that exist, on the tree with the seams | 2,382 of 2,383 pass. `every way leads to its place` (`layout.test.ts`) makes a session by hand, which lacks the new hook `attachEditors` (package s2) |
| `Current::read_at`, the text of a record with its splices, against the text written out: 20,000 random texts, each read from every offset in parts of 1 to 6 bytes | run, no difference. The body and its test are under "Seams" |
| A prototype that joins edits of edited text into splices of the original bytes, against plain string editing: 300,000 random cases of 1 to 6 edits | run, no difference |
| A prototype writer that ends its own process (`abort`) before or after each of 8 steps of a save | run: the file is the old one at every step before the rename, and the complete new one after it. From "create" on one temporary file is left. Its lock is free, so the next program can tell that nobody writes it |
| The same writer on a full disk (a `tmpfs` of 8 MB, a file of 5 MB) | run: the write fails with "storage full", the old file is whole, the temporary file is gone |
| Linux: a handle that was open before the rename | run: it goes on reading the old bytes. So nothing has to wait for the swap |
| Linux: the identity (size, time, inode) taken from the open temporary file **before** the rename | run: the same after it. So nothing that can fail is left after the rename. This is the prototype's own notion of identity: `Identity` in `source.rs` has **no** inode, only size, time and the hashes of both ends |
| The order of a save as it stands in package d now, in a second prototype | run on Linux, below |
| … the file is changed in place while `last_moment` waits | found; the bytes of the other program stay; no temporary file is left |
| … 8 bytes in the middle are changed and the time is put back, while the save writes; another file of the same size and time takes the name, before and during the save | found each time, by the time of the entry (`ctime`) and by device and inode |
| … the same 8 bytes, but **before** the save begins | **not** found by any look; the save takes the new bytes along, because it copies from the open file |
| … a leftover of a crash, and room for one more copy | with the clearing up behind the look at the room: refused each time. Before it: saved |
| … two threads make 40,000 temporary files while a third clears up | without the look after the lock 14,759 were taken away from their writer in one run and 62 in another; with it none in both |
| … a program that never rests appends to the file, 15 saves of 20 MB | each new file is the exact start of the old one. 2,912 bytes were missing at once after the rename and 83,144 after 0.2 s, all 15 times, because that program goes on writing to the old file. **No order prevents this**; it is found by a look at the old handle, at once in 3 of 15 cases and after 0.2 s in all |
| … a line is written between the last copy and the rename, then nothing more | 7 bytes are missing; told when the last look was taken **before** the last copy, not told when after it |
| … during the save a byte in the copied part is changed **and** a line is appended | without reading the copied part again the change is gone and nobody is told; with it `Changed`, and the other program's bytes stay |
| … a line comes while the save writes; later one byte in the copied part is changed, and nothing appended | `Changed`, the byte stays, because the last look compares with the state from just before the second reading |
| … a rewrite at the last look and a line 2 ms later, 200 times | none was saved over |
| … a log that grows all the time, 400 saves of 2 MB, twice | 12 and 9 were refused as `Changed` although the log had only grown: the system moves the time of a file a moment before its size. With up to 5 more looks, 1 ms apart, when only the time has moved: none, in both runs |
| … `fchown` on the open file as root | run |
| Linux: `File::try_lock` on a temporary file; opening a file for appending without writing | run: the lock ends with its holder; the time of the file does not change |
| Bulk `set user.plan` on 1 GB of events: 2,953,052 records, 2,951,523 changed, applied while the file is written | run: 3.7 s and 14 MB with 1 thread, 1.4 s and 30 MB with 3 (1.8 s with the flush to the disk); a plain copy took 0.3 s. The first 250,000 lines were compared by an independent reader: no fault |
| 1 GB, warm in memory, three rounds each, until the flush to the disk is done: `cp` with a flush; a prototype that copies and counts the lines on the way; the same with a bulk change in nearly every record, 3 threads | run: 0.71 to 0.75 s; 0.69 to 0.82 s; 1.67 to 1.76 s. **Prototypes, not the writer of this plan** |
| The shared drawer, `drawers.ts` | run in one test: two panels, one after the other, and the focus goes back. That `Indexes` moves into it was not tried |
| `fs4` 1.1.1, `available_space` | run on Linux. The lock file gains this one package; `rustix` and `windows-sys` are in it already |
| Chromium: `Ctrl S` in a text area can be taken by the page; `Ctrl Z` there is the browser's own undo; `beforeunload` asks only after the user has touched the page | run |
| Chromium: an input that is taken out of the document while it has the focus | run: `blur` fires **before** it is gone. So a row that is drawn again would commit a half-typed value: see package h, "Pitfalls" |

**Not tried:** anything of Save on Windows or macOS, where all of it is compiled only; the requests that wait for each other in `requests.rs` with real steps (with stand-ins they were run: order, `cancel`, a closed tab, a close that stops a step, `begin_save`); a pass that is derived from another one; the list of changes with undo, redo and revert; the refresh of the page; `rename` on Windows while another program holds the file; Save as; anything above 1 GB. The bodies of the packages are new work.

## Global Constraints

- Product and command: `bigjson`. Crates: `bigjson-core` (a library with no network and no async code) and `bigjson` (the program). Nothing under `design/` is changed.
- The design spec is the authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`, above all its sections 10 and 11. Where this plan and the spec disagree and "Points about the spec" does not name it, stop and report it. No package changes the design spec. Only package j adds a section to the UI reference.
- `docs/HANDOFF.md`, "Rules of the owner", binds every session.
- Rust: edition 2024, toolchain 1.96.0 as pinned. `unsafe` code is forbidden by the workspace lints.
- One new crate, `fs4` 1.1.1, added by s1. Nobody else changes `Cargo.toml`, `Cargo.lock` or `web/package-lock.json`, except the `[[bench]]` entries that s1 has written already.
- Every number that is a limit is a constant in `crates/bigjson-core/src/limits.rs`. s1 puts all numbers of this phase there; no other package changes that file.
- **Only `save/replace.rs` and `save/target.rs` may change what the name of a user's file leads to.** No other file of this phase opens a user's file for writing, renames it, deletes it or changes its rights.
- Before every commit that touches Rust, these pass: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast`.
- Before every commit that touches `web/`, these pass, run in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.
- The page is built **before** the program is compiled, or the program holds an old page: `npm run build` in `web/`, then `cargo build --release -p bigjson -p xtask`, then `npm run contract` and `npm run e2e -- --trace off --project=chromium`.
- No package counts on a run on GitHub. Every proof is a local run on Linux with Chromium.
- The files under `web/src/protocol/` are generated with `cargo protocol-types` and are never edited by hand.
- Text files have LF line ends. English only, plain words. No personal data in code, tests or documents.
- Commits: only with the identity that the brief gives; one line in the imperative with a prefix (`feat:`, `fix:`, `test:`, `chore:`, `docs:`); no trailer of any tool, no session link.

---

## How to read this plan

- **You are one session with one package.** Read "Global Constraints", "Rules for every package", "Decided in the plan", "Seams" and your own section. The other sections are for your neighbours.
- **First you write your own task list**, then you work through it test-first.
- **Your work ends with a pushed branch and a report.** You open no pull request. The coordinator opens it, has it reviewed on Opus, sends findings back, and merges it with a merge commit.
- "Spec" is the design spec. "2x plan" and "2z plan" are the plans of 2026-12-24 (sessions and indexes) and 2026-12-25 (stages).
- PR 120 was open when this plan was written, and so were the closing package of phase 2y and package q of phase 2z. If one of them was merged in another form, take the form of `main` and say so in your report.

**Words of this plan**

| Word | Meaning |
|---|---|
| change | One entry of the list that the drawer shows. It has a number, `seq`, that no other change of the file ever had |
| step | One thing that undo takes back: a change made, a revert, a discard |
| splice | A part of the file on the disk (it can be empty) and the bytes that stand there instead |
| overlay | What all changes of a file make of it at one moment. It never changes; each step makes a new one |
| laid | The overlay as it lies over one container: `Laid` |
| touched | A record of the file that is not as in the file: edited or marked deleted |
| new record | One that is not in the file: inserted or duplicated. The spec says "inserted record" |
| frozen set | The records that a bulk change applies to, fixed when it was made |
| kept | A record that no longer matches and stays listed: `no longer matches` in the page |
| `rev` | The number of the change state of a file. It goes up with each step and never down, also when the file is read again |
| swap | The moment of a save at which the name leads to the new file |
| step of a save | One of `SaveStep::ALL`. The text says "step of a save" in full, to keep it apart from a step |

## Map

`CORE` is `crates/bigjson-core`, `PROG` is `crates/bigjson`. A name with a slash at its end is a folder with all that is in it. **Every file has one owner.** s1 and s2 write "seam lines" into files that others own; when they are merged, the file belongs to its owner alone. In the same way two files go from hand to hand between packages that never run side by side: `overlay/changes.rs` and its folder go from b1 to **b2**, and `files/save.rs` from g1 to **g2**. Three helpers of the page tests, `web/test/{backend,view,panels-page}.ts`, have none on purpose: nobody changes them after s2, and a helper that a package needs goes into its own test.

<!-- owners:begin -->
| Package | Files it owns |
|---|---|
| **s1** Seams in Rust | `Cargo.toml`, `Cargo.lock`, `CORE/Cargo.toml`, `CORE/src/{overlay,lib,limits,error}.rs`, `CORE/tests/{limits,errors,interfaces}.rs`, `PROG/src/protocol/`, `PROG/tests/protocol/`, `PROG/tests/typescript/`, `web/src/protocol/`, `PROG/src/{failure,files,session}.rs`, `PROG/src/files/{track,indexes}.rs`, `PROG/src/session/{requests,message,indexes,analyze,stages}.rs`, `PROG/tests/support/`, `PROG/tests/indexes.rs` |
| **s2** Seams in the page | `web/index.html`, `web/demo.html`, `web/src/{layout,panels,help,client,limits,savestate,drawers}.ts`, `web/test/{layout,help,limits,savestate,drawers}.test.ts` |
| **a** Edits of a text | `CORE/src/overlay/text.rs`, `CORE/src/overlay/text/`, `CORE/tests/edits/`, `CORE/tests/{edits,edits_property}.rs` |
| **b1** Single changes and steps | `CORE/src/overlay/changes.rs`, `CORE/src/overlay/changes/{join,steps}.rs`, `CORE/tests/usage_overlay.rs` |
| **b2** Bulk changes and the whole file | `CORE/src/overlay/changes/{bulk,edits,paths}.rs`, `CORE/tests/{usage_bulk,overlay_property}.rs`, `CORE/benches/overlay.rs` |
| **c** The pass with changes | `CORE/src/pass.rs`, `CORE/src/pass/`, `CORE/tests/{usage_pass,pass_property,pass_changes}.rs`, `CORE/tests/pass_support/`, `CORE/benches/pass.rs` |
| **d** The writer | `CORE/src/source.rs`, `CORE/tests/source.rs`, `CORE/src/save.rs`, `CORE/src/save/{replace,target,sink}.rs`, `CORE/src/save/replace/`, `CORE/src/jsonl.rs`, `CORE/src/jsonl/{counted,index}.rs`, `CORE/tests/{usage_save,usage_replace,replace_kill}.rs`, `CORE/benches/save.rs` |
| **e** Exports and the profile in the core | `CORE/src/save/{ordered,records}.rs`, `CORE/src/save/ordered/`, `CORE/src/profile.rs`, `CORE/src/profile/`, `CORE/tests/{usage_ordered,usage_profile,profile_sample,queries}.rs`, `CORE/tests/ordered_support/`, `CORE/benches/{export,query}.rs` |
| **r** Rows | `CORE/src/rows.rs`, `CORE/src/rows/`, `CORE/src/doc.rs`, `CORE/src/doc/show.rs`, `CORE/tests/{usage_rows,rows_property,usage_doc}.rs` |
| **f1** The requests of changes | `PROG/src/files/pending.rs`, `PROG/src/session/{changes,tab}.rs`, `PROG/tests/{changes,requests}.rs` |
| **f2** Views follow changes | `PROG/src/files/{hub,passes,convert}.rs`, `PROG/src/session/{filter,windows,records}.rs`, `PROG/tests/{changed_views,filter,windows}.rs`, and `open_view` in `PROG/src/session/requests.rs`, which s1 has left |
| **p** Bulk preview, exports and the profile in the server | `PROG/src/session/{bulk,query,export}.rs`, `PROG/src/files/profiles.rs`, `PROG/src/export.rs`, `PROG/src/export/`, `PROG/tests/{bulk,export,queries,export_command}.rs` |
| **g1** Save in the server | `PROG/src/files/{save,watch}.rs`, `PROG/src/session/save.rs`, `PROG/src/server/{work,testing}.rs`, `PROG/tests/{saving,watch}.rs` |
| **g2** Save as, copies and sessions | `PROG/src/files/{save_as,restore}.rs`, `PROG/src/session/save_as.rs`, `PROG/tests/save_as.rs` |
| **q** Quitting and leaving | `PROG/src/server.rs`, `PROG/src/server/program.rs`, `PROG/src/files/switch.rs`, `PROG/src/session/{switch,saved}.rs`, `PROG/src/session/saved/`, `PROG/tests/{quitting,start,switching}.rs` |
| **w** Tab state | `web/src/{changes,windows,session,files}.ts`, `web/test/{changes,changes-random,windows,windows-growth,session,files,session-files}.test.ts` |
| **v** The demo server | `web/src/demo/`, `web/test/{demo-changes,demo-save,demo-panels,demo-record,demo-sessions}.test.ts` |
| **h** Editing in the rows | `web/src/{editing,rowactions,dataview,lines,render,scroller,folds}.ts`, `web/src/styles/editing.css`, `web/test/{editing,rowactions,lines,render,scroller,views,states}.test.ts` |
| **m** The JSON editor and Rename | `web/src/recordeditor.ts`, `web/src/styles/recordeditor.css`, `web/test/recordeditor.test.ts` |
| **i** The pending bar, the drawer, Save as and the questions | `web/src/{pending,saveas,banner,sidebar,openfiles,sessionspanel,indexpanel,app}.ts`, `web/src/styles/pending.css`, `web/test/{pending,saveas,banner,sidebar,openfiles,sessionspanel,indexpanel}.test.ts` |
| **k** Bulk edit | `web/src/{bulkedit,bulk}.ts`, `web/src/styles/bulkedit.css`, `web/test/{bulkedit,bulk}.test.ts` |
| **j** Joining | `web/contract/changes.test.ts`, `web/e2e/{editing,saving,bulk,keys}.spec.ts`, `README.md`, `docs/superpowers/specs/2026-12-23-bigjson-ui-reference.md` |
<!-- owners:end -->

| Package | Needs on `main` | Model | Branch |
|---|---|---|---|
| **s1** | PR 120; `sa` and `a` of phase 5 | Opus: all others build on it | `claude/p3-s1-seams` |
| **s2** | s1 | Opus: it touches the core of the page | `claude/p3-s2-page` |
| **a** | s1 | Opus: a wrong splice is a wrong file | `claude/p3-a-text` |
| **b1** | a | Opus: the list decides what is written | `claude/p3-b1-changes` |
| **b2** | b1 | Opus: the same, for a million records at once | `claude/p3-b2-bulk` |
| **c** | s1 | Opus: a wrong count freezes a wrong set | `claude/p3-c-pass` |
| **d** | s1, PR 125 | Opus: it writes the user's file | `claude/p3-d-writer` |
| **e** | c | Opus: a query meets four kinds of records | `claude/p3-e-export` |
| **r** | c | Opus: order and borders in both directions | `claude/p3-r-rows` |
| **f1** | b1 | Opus: locks, order and memory | `claude/p3-f1-requests` |
| **f2** | f1, b2, r | Opus: tabs, views and steps meet here | `claude/p3-f2-views` |
| **p** | f2, e | Opus: exports run while changes come | `claude/p3-p-outputs` |
| **g1** | f2, d | Opus: a fault loses data | `claude/p3-g1-save` |
| **g2** | g1 | Opus: a save into a copy that goes away loses data | `claude/p3-g2-save-as` |
| **q** | g1 | Opus: a fault loses data without a word | `claude/p3-q-quitting` |
| **w** | s2 | Opus: answers and events cross in every order | `claude/p3-w-tabs` |
| **v** | s2, a | Opus: the page is built against it | `claude/p3-v-demo` |
| **h** | w, v | Opus: focus, drawing and typing meet | `claude/p3-h-rows` |
| **m** | h | Sonnet: one form in one place | `claude/p3-m-editor` |
| **i** | w, v | Opus: it asks the questions before something is lost | `claude/p3-i-pending` |
| **k** | w, v | Sonnet: four dialogs of one kind | `claude/p3-k-bulk` |
| **j** | all | Opus: its faults lie between threads, tabs and two programs | `claude/p3-j-joining` |

```text
      |  WAVE 1
      +--> s1  seams in Rust
      |  WAVE 2
      +--> s2  seams in the page          (s1)
      +--> a   edits of a text            (s1)
      +--> c   the pass with changes      (s1)
      +--> d   the writer                 (s1)
      |  WAVE 3
      +--> b1  single changes and steps   (a)
      +--> e   exports and the profile    (c)
      +--> r   rows                       (c)
      +--> w   tab state                  (s2)
      +--> v   the demo server            (s2, a)
      |  WAVE 4
      +--> b2  bulk changes, whole file   (b1)
      +--> f1  the requests of changes    (b1)
      +--> h   editing in the rows        (w, v)
      +--> i   pending bar, questions     (w, v)
      +--> k   bulk edit                  (w, v)
      |  WAVE 5
      +--> f2  views follow changes       (f1, b2, r)
      +--> m   the JSON editor            (h)
      |  WAVE 6
      +--> p   preview, exports, profile  (f2, e)
      +--> g1  save in the server         (f2, d)
      |  WAVE 7
      +--> g2  Save as, copies, sessions  (g1)
      +--> q   quitting and leaving       (g1)
      |  WAVE 8
      +--> j   joining, acceptance        (all)
```

**New files**, not on `main` today. A folder is made only if its owner wants one. s2: `web/src/drawers.ts`, `web/test/drawers.test.ts`; a: `CORE/src/overlay/text.rs`, `CORE/src/overlay/text/`, `CORE/tests/edits/`, `CORE/tests/edits.rs`, `CORE/tests/edits_property.rs`; b1: `CORE/src/overlay/changes.rs`, `CORE/src/overlay/changes/join.rs`, `CORE/src/overlay/changes/steps.rs`, `CORE/tests/usage_overlay.rs`; b2: `CORE/src/overlay/changes/bulk.rs`, `CORE/src/overlay/changes/edits.rs`, `CORE/src/overlay/changes/paths.rs`, `CORE/tests/usage_bulk.rs`, `CORE/tests/overlay_property.rs`, `CORE/benches/overlay.rs`; c: `CORE/tests/pass_changes.rs`; d: `CORE/src/save/replace.rs`, `CORE/src/save/replace/`, `CORE/src/jsonl/counted.rs`, `CORE/tests/usage_replace.rs`, `CORE/tests/replace_kill.rs`, `CORE/benches/save.rs`; r: `CORE/src/rows.rs`, `CORE/src/rows/`, `CORE/tests/usage_rows.rs`, `CORE/tests/rows_property.rs`; f1: `PROG/src/files/pending.rs`, `PROG/src/session/changes.rs`, `PROG/tests/changes.rs`; f2: `PROG/tests/changed_views.rs`; p: `PROG/src/session/bulk.rs`, `PROG/tests/bulk.rs`; g1: `PROG/src/files/save.rs`, `PROG/src/session/save.rs`, `PROG/tests/saving.rs`; g2: `PROG/src/files/save_as.rs`, `PROG/src/session/save_as.rs`, `PROG/tests/save_as.rs`; q: `PROG/tests/quitting.rs`; w: `web/src/changes.ts`, `web/test/changes.test.ts`, `web/test/changes-random.test.ts`; v: `web/test/demo-changes.test.ts`, `web/test/demo-save.test.ts`; h: `web/src/editing.ts`, `web/src/styles/editing.css`, `web/test/editing.test.ts`; m: `web/src/recordeditor.ts`, `web/src/styles/recordeditor.css`, `web/test/recordeditor.test.ts`; i: `web/src/pending.ts`, `web/src/saveas.ts`, `web/src/styles/pending.css`, `web/test/pending.test.ts`, `web/test/saveas.test.ts`; k: `web/src/bulkedit.ts`, `web/src/styles/bulkedit.css`, `web/test/bulkedit.test.ts`; j: `web/contract/changes.test.ts`, `web/e2e/editing.spec.ts`, `web/e2e/saving.spec.ts`, `web/e2e/bulk.spec.ts`. s1 also makes the stubs of the new files in `CORE/src` and `PROG/src`, s2 those in `web/src`.

The packages of one wave run side by side, at most five; so do all others whose "Needs" are met. The six packages of the spec became twenty-two, so that each is the work of one session: 3a is a, b1 and b2; 3b is d; 3c is c, e and r; 3d is f1, f2, p, g1, g2 and q; 3e is h and m; 3f is i and k. The seams, the tab state, the demo server and the joining are added.

**Between two waves** the coordinator merges the pull requests, each after its review, and has all checks of "Global Constraints" run once on `main`. If one fails, a repair session gets the branch `claude/p3-repair-<n>`. **No release is made from `main` while a package is missing.** After s1 the requests of this phase answer `internal`, "This version of bigjson cannot do this yet."

## Beside phases 4 and 5

The last package of phase 4, "a bulk change on the records of one kind", is built after this phase. What it finds here:

| What it asks for | Here |
|---|---|
| The frozen set comes from the finished `Filtered` of the view that the request names, whatever its test is | So: `Filtered::freeze` knows no filter, only matches. f2 takes the view's `Filtered` and never looks at its spec. Test `a_set_of_any_test` (c) |
| A changed record is tested again through `RecordTest::test_noting` | **Different.** That method and `Notes` are not on `main`; phase 4 adds them. This phase tests with `RecordTest::test`, and calls it in **one** place, `Job::ask` in `pass/chunk.rs`, for chunks, touched records and new ones alike. That is where phase 4 puts `test_noting`. `Differs` says which records are not as before. Of each chunk that is not finished, a derived pass keeps the `Laid` with which it was counted, which is not always the one just before. So phase 4 changes the call in one place, and takes the kinds of the counted text out by testing that text once more. Tests `every_record_is_asked_in_one_place`, `the_old_text_is_the_one_that_was_counted` (c) |
| `change.add` of a bulk change names a `view`; `change.list` gives `where` as `BulkWhere` | So. f2 makes the `BulkWhere` from the spec of the view and gives it to the core as the `label`, written as JSON; the core does not read it. Both `Filter` and `Schema` have `within?`, so that a change says its stage. `Schema` gets its values in phase 4, and until then no view has such a spec |
| `bulk.preview` takes any view with a finished count | So, and it also takes one that is still counting, with `complete: false`, because the dialog shows the first three before the count is done |
| The line "Where …" comes from the view | So: k moves the lines that `bulk.ts` makes for the export into one function there, which takes the place, and all five dialogs call it |
| One module shares the element `#drawer` | So: `web/src/drawers.ts`, with the names that the plan of phase 4 gives. s2 writes it whole and moves `Indexes` into it; `Changes` is its second panel, `Schema` can be the third |

**Phase 5 measures Save** and wants "at most twice as long as copying the file".

- **What to expect.** One changed value: about as long as `cp` with a flush (1.0 to 1.1 times in the prototype), so the goal can be met. A bulk change in nearly every record: about 2.4 times with 3 threads, so it misses that goal, which does not speak of bulk changes; with one thread it takes longer still. All on 1 GB that was in memory; on a slower disk the disk decides and both come nearer to 1. A copy **without** a flush is no fair measure: it took 0.3 s here, and Save must flush.
- **Where to measure.** `CORE/benches/save.rs` (d) calls `save` on a file of 1 GB with one change and with one in every record, beside a plain copy of the same file with the same flush, which is the base for "twice as long", and prints the time of each step of a save: it has its own `SaveWatch`, whose `before` notes the time. `CORE/benches/overlay.rs` (b2) measures `edits` alone. In the server, `Hooks::save_watch` gives the same times for a save from the page.

**Who goes first in a shared file.** Part one of phase 5 is built beside this phase. The rule: two packages never have the same file at the same time, and the second starts from the `main` that has the first.

| File | First | Then |
|---|---|---|
| `CORE/src/limits.rs`, `CORE/tests/limits.rs`, `CORE/Cargo.toml` | **`sa` of phase 5** | s1 |
| `Cargo.toml`, `Cargo.lock` | **`a` of phase 5** | s1. The lock file is made by `cargo` and never merged by hand |
| `CORE/src/pass.rs`, `CORE/src/save/ordered.rs`, `PROG/src/session/filter.rs`, `PROG/src/files/track.rs` | s1 | `c1` of phase 5; after it c, e and f2 |
| `CORE/src/profile.rs`, `PROG/src/files/profiles.rs` | s1 | `c2` of phase 5; after it e and p |
| `CORE/src/save/target.rs`, `PROG/src/folders.rs` | PR 125 | d; phase 5 does not touch them |
| `PROG/src/server/work.rs`, `PROG/src/session/saved.rs` | `i1` of phase 5 | g1; q. Both find the length check for the query of a place there, with its test |
| `PROG/src/server/program.rs`, `PROG/src/export/command.rs`, `PROG/tests/{export_command,queries}.rs` | `i1` and `i2` of phase 5 | q; p |
| `web/src/{help,layout,render,session,stages}.ts`, `web/index.html`, `web/demo.html`, `web/src/demo/limits.ts`, `web/test/limits.test.ts`, `web/e2e/keys.spec.ts` | s2 | `h1`, `h2`, `k` and `d2` of phase 5; after them w, v, h, i and j |
| `web/src/{dataview,rowactions,scroller,sessionspanel,bulk}.ts`, `web/src/demo/{query,evaluate}.ts` | `h1`, `h2`, `k` and `d2` of phase 5 | h, i, k and v |

The plan of phase 5, "Beside phases 3 and 4", has the same table with what the second one keeps. When a package of phase 5 is late, the coordinator decides which side waits: no package of this phase needs what those build.

## Rules for every package

"Rules for every package" of the 2x plan hold as they stand (start, task list first, commits, one push at the end, tests that decide by state and can fail, threads, locks, report, "You must not"), with these changes:

- The task list is `docs/superpowers/plans/2026-12-26-bigjson-phase-3-<id>-<short name>.md`; the first commit is `docs: add the task list of package <id>`.
- **A guard is a line that has a test.** Take each guard that you wrote out by hand once (a limit, a check of `rev`, a second look at the file, a `min`), see a test fail, and put it back. The reviewer does the same. The report lists the guards and their tests.
- **A limit is tested at its value and one above it**, and the test fails when the limit is not there. A limit of memory is measured (`tests/memory.rs` shows how), not assumed.
- **The page can be hostile, and so can the file.** A request can name any id, any path, any `rev`, any text; it can come 250 times from a tab that reads no answer; it can come while a save runs, after the file was closed, for a view of another tab. The answer is an error of the protocol, the memory stays within its limit, and the other tabs go on.
- **The file can change under every read.** For each reader that you write: the file grows, is cut, is replaced, is closed, in the middle of it. The result is right or an error; never a mix of two states.
- **Two tabs.** Each behaviour that one tab sees has a test with a second tab, and one with a tab that is a step behind.
- **Names and texts are text.** A name or value with `<img src=x onerror=…>`, with the direction marks U+202E and U+2066, with control characters and with a line break is shown as text, cleaned, in rows, dialogs, toasts, the drawer, banners and the terminal. In the page this is `shownText` (`stagebar.ts`) and text nodes; in the terminal `printable` (`server/program.rs`).
- **The demo server says what the program says.** Package v builds its side; package j compares both. A package that finds a difference writes it down for j.
- A test that ends a process or fills a disk works in a folder of its own and never on a file of the repository. Such tests must not count on refused rights: sessions run as root, and root may write a file of mode 0444. They look at the mode, or use a hook.
- When a seam must change, stop and report it. A seam that is only wider than you need stays.
- **Texts for the user** follow "The texts from now on" in the [plan of the language packages](2026-12-26-bigjson-language-packages.md#the-texts-from-now-on): the page "Before l1" until l1 is on `main`, the page "After l1" from then on.

Every package has the same first and last steps:

- [ ] Write the task list, with an answer to each point under "Decisions left to the package", and commit it.
- [ ] For each task: the tests, see them fail, the code, see them pass, the commit.
- [ ] Take each guard out once and see its test fail.
- [ ] Run all checks, push once, report.

## Decided in the plan

The spec leaves these open, or says them in one line. Those marked **(Q n, answered)** are decided by the owner: see "Questions for the owner".

**What a change is**

1. **Splices.** A single change becomes splices when it is made, on top of the changes before it. Splices lie in the bytes of the file on the disk and never overlap. So an item that was edited in a zoomed list also looks edited from the record around it, without any code for that case.
2. **What the empty splice belongs to.** One at the border of a value belongs to what is around the value. Several at one place keep the order in which they stand on the screen.
3. **A bulk change stays an action.** Its frozen set is kept as the result of the pass (a list or a bitmap for each chunk), and its action is applied each time a record is read. 3,000,000 records cost a few hundred KB of memory, not 3,000,000 changes.
4. **Order.** A record looks like: its bytes, then every change that targets it, in the order of `seq`. A single change that follows a bulk change is computed on the record as that bulk change has left it. For that, the bulk change is fixed into the splices of this one record, or of the smallest value around the change when the record is above 64 MiB.
5. **Undo is a walk over steps**, and each keeps only what differs. A step costs what the change costs, not what the list costs. Readers hold an `Arc<Overlay>` and never wait for a step.
6. **Reverting** a change that others were built on: the list is folded again without it. A later change whose target is not there any more has no effect and stays in the list; it works again after undo. Reverting an insert drops the later edits of that record (spec 10).
7. **No change is recorded** when a new text differs from the old one in spacing only. The answer to `change.add` then has `seq: 0`, which no change ever has, and no event follows.

**Which record, which value**

8. **Container paths** always use the names and positions of the file on the disk (spec 5). **Value paths** in a request and in `changed` go through the record **as it looks now**.
9. **Zooming into a record with pending changes.** The page knows only the path as it looks now, so it asks `container.find` for the path in the file. A value that is only in memory gives `container_gone`; the page says "This list is not in the file yet. Save to open it."
10. **A new record** is recognised by the `+` in its id. The open point of the spec is settled so: the entry in `change.list` needs no other mark. A number after the id counts per file, and no two changes of one opened file have the same. After a reload it starts again at 1 (corrected on 2026-12-29).
11. **Insert and duplicate** are refused in an object, and in a document that is one single value: there is no place beside it.
12. **Renaming a key to a name that exists** answers with the code `exists` and "This object has this key already". Every other reason why a change cannot be made has the new code `change_refused` and a sentence.
13. **An edit of a deleted record** is refused, also from a zoomed list inside it: "Restore the record before editing it".
14. **A broken record** can only be replaced as a whole or deleted.

**Bulk changes**

15. **The set** is what the count counts: matching records as they look now, new ones included, deleted ones not. It can be taken only when the count is done, and exactly then. Otherwise `counting`.
16. **Without a filter there is no bulk change.** A view of all records has no pass, and "delete everything" by mistake is too close. The button is off and says "Apply a filter first". A stage with an empty bar has a filter. **(Q 13, answered)**
17. **Records above 64 MiB** cannot match a filter that reads their content. In the rest of a stage they can be in the set. Set, remove and rename leave them as they are, as broken ones; delete works. The dialog says how many. **(Q 12, answered)**
18. **The preview** computes the first three records of the set with the same function that Save uses.

**Views, counts, filters**

19. **An edit never starts a pass again.** The pass for the new `rev` takes over every result of the old one and tests the records that differ. The old pass goes on as long as an export or a search holds it.
20. **What a view lists**: records that match; deleted records whose content matches, not counted; records that were listed since the filter was applied and do not match any more, not counted, `kept`. A deleted record is never `kept`.
21. **`kept` ends** when the filter is applied again, when all changes are discarded, and with Save. It belongs to the view, so two tabs can differ.
22. **`total`** counts the records as they are now: new ones in, deleted ones out. So do `matched` and `checked`.
23. **Field indexes** answer for the untouched records of a chunk; the touched ones are read. No edit changes an index (spec 8a). A filter whose answer comes from an index keeps the words `· index`.
24. **Kept results** of earlier filters are not used across a `rev`. Undo does not bring them back.
25. **The profile** is taken again after a bulk change, after an undo, redo, revert or discard that takes one away or brings one back, and after Save. `profile.ready` tells it. Single edits do not start it.
26. **An export and a query** take the overlay of the moment at which they start. Changes made meanwhile do not reach them. **A running export goes on over a save**, because the old file is still open and whole; with a reload it ends, as today.
27. **The command `bigjson export`** reads the file on the disk. It knows no pending changes and needs no code for them.

**The server**

28. **Two halves of a step.** The slow half reads the file and holds `steps` of this one file. It looks whether a save runs as soon as it has `steps`, before it reads anything, and once more under the hub. The fast half runs under the hub: the new overlay, the views, the answer, the events, in this order. Lock order: `in_one_step`, `steps`, `trees_turn`, hub, state, `now`. No thread waits for `steps` while it holds one that stands behind it, and no thread of the async runtime ever waits for `steps`. Whoever closes, reads again or leaves a file stops the step that is being prepared first, when the changes may be lost.
29. **While a save runs** every step is refused with `saving`. A step that is being made when Save comes is waited for. **The order of requests:** what changes, saves, closes or reads again one file is worked off for each tab in the order in which it came, as `prefs.*` are today. A reload and a rebuild let the next one begin as soon as they have asked whether changes may be lost: a close ends them. They ask again before the new state takes its place. A save lets the next one begin as soon as it is noted, so that one hears `saving`.
30. **Nothing is lost without a word.** Closing, reloading, "Reopen as", rebuilding: the request carries `drop`, the `rev` that the user was asked about. If changes are pending and `drop` is missing or older, the answer is `busy` and nothing has happened. A tab that is behind therefore cannot drop a change that its user never saw. **(Q 8, answered)**
31. **Leaving a session** is refused with `busy` and the names of the files until `force` comes. `force` says yes to the question that this tab was asked, and to no other: the server keeps the files and their `rev` of the last question of each tab. When another tab has changed something since, the answer is `busy` again, with the new sentence. When the session cannot be written, the code is `unsaved` and no longer `busy`, so the page need not look for words in the message. The page learns the code before the server sends it, so it knows both ways until q is merged.
32. **`changes.updated` for a slow tab** are merged while they wait: the newest numbers, and the union of `touched`; above 1,000 ids it is `null`, "any record". So a tab that reads nothing costs one event for each file.
33. **Limits.** 100,000 changes in a file, of them 1,000 bulk changes, because each read of a record goes through all of these; 512 MiB for all pending changes of all files with undo and redo; 1 MiB for a text, 16 MiB for a duplicate. Above them the step is refused with a sentence. **(Q 6, Q 9, answered)**

**Saving**

34. **The order of the steps** is that of the spec, with one difference: bigjson does not close its handles on the original before the rename (spec 11, step 8). It also clears up before it asks for the free space. It opens the new file for reading and takes its identity while it still has its temporary name. So nothing that can fail comes after the rename, requests go on reading the old bytes meanwhile, and nobody waits. On Windows this rests on two things that were not run: that Rust opens files so that they can be renamed while they are open, and that its `rename` replaces a file that is open here. If one of them is wrong, the user gets `locked` and Save as, and his file is whole.
35. **The last look** is the last thing before the rename, after every wait. It asks for more than `compare` does today: on Unix the path and the open handle must lead to the same device and inode, and the time of the entry (`ctime`) must not have moved since the save began, unless the file has grown. When only the time has moved, the look is taken again, up to 5 times 1 ms apart: the system moves the time of a growing file a moment before its size. **When the file has grown while it was saved, all bytes that were copied are read once more** and compared, before the last wait, and the last look compares with the state from just before that reading, so that growth excuses nothing that comes later without growth. That finds a change in the middle whose time was put back, and another file of the same size and time. What was changed **before** the save began and kept size, time and both ends is not found by looking; for that each change remembers a hash of the bytes around it (`Seen`), and a save whose places do not look as they did is refused with `changed`. **What another program writes between the last look and the rename, and afterwards into the old file, is lost to the new one. No call closes that gap, so it is told:** the save looks at the old handle right after the rename and g1 once more 10 seconds later. If something came, all tabs show "Another program still writes to the old `<name>`. What it writes is not in the saved file."
36. **A file that has grown** since it was opened: Save asks first, "`<name>` is still being written to…", because the program that writes to it can hold the old file. The request answers `busy` until `force` comes. With `force` the lines that were appended until the last look are saved, too. A log that rests just then is not asked about; for it there is the notice of decision 35. **(Q 1, answered)**
37. **Growth and the last record.** If the last record had no line end and it, or the place behind it, is touched, the grown file counts as changed (spec 6). Any other growth keeps the changes.
38. **What cannot be replaced**: more than one hard link, a folder that takes no new file, a target that is no regular file (Save as also refuses a link to a pipe or a device, as exports do since PR 118: both go through `Target::look_at`), a file that is write-protected or that this user may not write. The last is tried by opening it for appending, which changes nothing; a rename would get around it. All lead to Save as. **(Q 4, answered)** **Owner and group:** when root saves the file of somebody else, the new file gets the old owner and group (`std::os::unix::fs::fchown`); where the system refuses, it stays as it is. **(Q 7, answered)**
39. **Left behind by a crash.** While a temporary file is written it is locked, on Linux and macOS. Before the free space is asked for, a save deletes the files whose name has the form of bigjson's for this file and whose lock it gets. A lock that cannot be had, for whatever reason, also "not supported", means: leave it. After a new temporary file is locked, the writer looks whether the name still leads to it, and takes another name if not. **(Q 2, answered)**
40. **Free space** comes from the crate `fs4` 1.1.1 (MIT or Apache-2.0; `default-features = false`, `sync`; it brings no other new package). The standard library has no call for it, and the spec wants both numbers before anything is written. If the system does not tell it, Save goes on and step "write" fails cleanly. **(Q 16, answered)**
41. **Save as** is the same writer with another target. The open file keeps its id and takes the new path; the old one is closed. It is refused onto the path of the file itself ("Use Save") and onto a file that is open here. In a session the entry moves to the new path with its places and stages.
42. **Save into a copy that bigjson will delete** would lose the saved work without a word. So Save answers `cannot_replace` for **every copy that bigjson has made** (`Files::is_copy`): a dropped file without a session (deleted after 7 days, or by "Clear the copies" of another bigjson), a dropped file in a session (deleted when it is closed, and nobody asks), piped data without a session, and a file whose session has a copy of its own (`stand_in`). The page opens Save as with the reason. The one exception is piped data that a session holds as its own copy, after the input has ended. The place of the file is looked at again in `last_moment`: a session can be made while the save writes. **(Q 3, answered)**
43. **After Save** the views are gone, as after a reload. The page opens them again from the anchors of the answer or of the last `save.progress`. The lines are counted while they are written, so a JSONL file has its index at once; a document is indexed again.
44. **Which places are translated**: the views of the moment, with their anchor and up to 1,000 ids of `keep`. Every other place that a tab remembers keeps its share of the bytes. Stages follow their list through `path_after`.
45. **Cancel** works until the last look. `cancel` tells the save, and only the save answers: with `cancelled`, or with its result when the rename was faster. A cancelled save leaves nothing. **A save goes on when its tab closes** or loads the page again; when bigjson ends, `stop_saves` stops it. **(Q 10, answered)**
46. **No backup copy** is kept. The old file is gone after the swap; this rests on decisions 34 to 36. **Save with nothing pending** writes nothing and answers with the file as it is; the page does not even ask. **(Q 11, answered)**

**Quitting**

47. **The first Ctrl+C** with pending changes prints the names and asks: "a.jsonl has pending changes. Press Ctrl+C again to end bigjson without saving them." During a save: "a.jsonl is being saved. Press Ctrl+C again to stop the save and end bigjson." The second one cancels the save, takes the temporary file away and quits. Without either, the first one quits, as now.
48. **Two that are one.** Without a terminal the npm launcher passes on an interrupt that the program got already. So an interrupt within 500 ms after the question was printed counts as the same one. The clock comes from outside, so the test turns it.
49. **SIGTERM, a closed terminal and Ctrl+Break** end bigjson at once: nobody is there to answer. A save that runs is stopped and its temporary file deleted. Ctrl+\ counts as Ctrl+C. **(Q 14, answered)**

**The page**

50. **`Bulk edit`** is a button of its own beside `Export…`. Its menu has the four actions, a divider, and `Export matching records…`.
51. **Keys**: `⌘S`/`Ctrl S` also while typing; `⌘Z`, `⇧⌘Z`, `⌘Y` not while typing, because there they are the browser's; `Enter` and double-click edit.
52. **`⌘S` while a value is being typed** commits the value first, waits for the answer, then saves (`Editing.commit`). When the text is not valid or was refused, nothing is saved and the note stays.
53. **The browser's question** before the page is left comes in every tab, because a page cannot know whether it is the last one. The changes stay in the server, and the text of the question is the browser's. **(Q 15, answered)**
54. **The Changes drawer** asks for the newest 1,000 entries and has "Show older".
55. **Read-only**: no control of this phase is in the page, `Enter` and double-click do nothing, `⌘S` does nothing. The server refuses anyway.

**What the program does not promise**

56. **Save on Windows** answers `cannot_replace`, "Saving in place was never tried on Windows. Use Save as.", until somebody has run the tests of d and g1 there. One constant, `IS_SAVE_TRIED`, in `files/save.rs` switches it. Save as is on there, and it uses a rename too, which with "Replace it?" replaces a file. The README and the release notes say that Save and Save as were compiled for Windows and macOS and never run there. **(Q 5, answered)**
57. **Reading.** With `Grown` the middle of a file is not compared (spec 6). A change in the middle **and** at the end is therefore taken as growth. A change from before the save is kept, because the save copies what is in the file, and `Seen` finds it when it moved the bytes of a pending change. One that comes during the save together with growth is found by reading the copied part once more, also at the last look when the time had moved before the size. **A change inside the file that comes together with growth between that comparison and the rename is not found.**

## Seams

Everything here is on `main` after s1 and s2. It is the scratch copy that compiled, as it stands; bodies that say `Err(Error::Fault)`, `None`, `not_yet()` or `{}` are stubs, and the owner of the file writes them. The blocks marked `diff` are edits in files that exist, made on a `main` with the pull request 120.

### Limits (written by s1)

```diff
--- CORE/src/limits.rs
@@
 pub const BULK_PREVIEW_RECORDS: usize = 3;

+/// Longest JSON text or name in a change, except for a duplicate: as a raw edit.
+pub const CHANGE_TEXT_MAX_BYTES: u64 = RAW_EDIT_MAX_BYTES;
+
+/// Most pending changes of a file. A bulk change is one.
+pub const PENDING_CHANGES_MAX: usize = 100_000;
+
+/// Most bulk changes that are pending in a file.
+pub const BULK_CHANGES_MAX: usize = 1_000;
+
+/// Most bytes around a change that a save compares with those of the moment at which the
+/// change was made.
+pub const SEEN_MAX_BYTES: u64 = 4 * KIB;
+
+/// Most memory for the pending changes of all files together, those for undo and redo
+/// included.
+pub const PENDING_MAX_BYTES: u64 = 512 * MIB;
+
+/// Most entries in an answer to `change.list`, the newest ones.
+pub const CHANGE_LIST_MAX: usize = 1_000;
+
+/// Most ids in `touched` of `changes.updated`. With more it is `null`.
+pub const TOUCHED_IDS_MAX: usize = 1_000;
+
+/// Most paths in `changed` of a record. With more, the record as a whole counts as changed.
+pub const CHANGED_PATHS_MAX: usize = 1_000;
+
+/// A record with more changed places inside can be shown as a row, and not opened.
+pub const CURRENT_SPLICES_MAX: usize = 1_000_000;
+
 // ---------------------------------------------- server and protocol, section 12

```

### Core: errors, modules, dependency (written by s1)

`fs4` stands in the root `Cargo.toml` as `fs4 = { version = "1.1.1", default-features = false, features = ["sync"] }` and in `CORE/Cargo.toml` as `fs4.workspace = true`. The same file gets `[[bench]]` entries, `harness = false`, for `overlay` and `save`.

```diff
--- CORE/src/error.rs
@@
     /// `write_failed`: the system reports another error while writing.
     WriteFailed,
+    /// `cannot_replace`: the file cannot be saved in its place.
+    CannotReplace,
+    /// `locked`: another program holds the file.
+    Locked,
     /// `index_refused`: an index cannot be made or kept.
     IndexRefused,
@@
 impl ErrorCode {
     /// All codes, in the order of the enum.
-    pub const ALL: [Self; 18] = [
+    pub const ALL: [Self; 20] = [
         Self::NotFound,
         Self::NoPermission,
@@
         Self::NoSpace,
         Self::WriteFailed,
+        Self::CannotReplace,
+        Self::Locked,
         Self::IndexRefused,
         Self::Internal,
@@
             Self::NoSpace => "no_space",
             Self::WriteFailed => "write_failed",
+            Self::CannotReplace => "cannot_replace",
+            Self::Locked => "locked",
             Self::IndexRefused => "index_refused",
             Self::Internal => "internal",
@@
         path: PathBuf,
     },
+    /// The new file would not fit on the disk. Nothing was written.
+    TooLittleSpace {
+        /// What the new file takes, about.
+        needed: u64,
+        /// What the disk has.
+        free: u64,
+    },
+    /// The file cannot be saved in its place. Nothing was written.
+    CannotReplace {
+        /// A whole sentence.
+        reason: Text,
+    },
+    /// The system does not let the new file take the name of the old one.
+    Locked,
     /// The system reports another error while writing.
     #[error("{path} cannot be written: {reason}")]
@@
             Self::Write { path, reason } => files::cannot_be_written(path.display(), reason),
+            Self::TooLittleSpace { needed, free } => saving::too_little_space(*free, *needed),
+            Self::CannotReplace { reason } => reason.clone(),
+            Self::Locked => saving::LOCKED.clone(),
@@
             Self::NoSpace { .. } => ErrorCode::NoSpace,
             Self::Write { .. } => ErrorCode::WriteFailed,
+            Self::TooLittleSpace { .. } => ErrorCode::NoSpace,
+            Self::CannotReplace { .. } => ErrorCode::CannotReplace,
+            Self::Locked => ErrorCode::Locked,
             Self::IndexRefused { .. } => ErrorCode::IndexRefused,
             Self::Fault => ErrorCode::Internal,
--- CORE/src/lib.rs
@@
 //! | [`query`] | The language of an export: what it makes of a record |
 //! | [`table`] | The bytes of an output in each format |
+//! | [`overlay`] | Pending changes: a record as it looks now |
+//! | [`rows`] | The records as they stand on the screen, with their changes |
 //! | [`pass`] | Tests all records of a container and keeps which ones match |
 //! | [`save`] | Writes the matching records, or what is made of them |
 //! | [`saved`] | Seals what a session keeps of a file, and knows where it lies |
 //! | [`fields`] | The indexes on fields of a container |
-//! | [`schema`], [`overlay`] | Defined in later phases |
+//! | [`schema`] | Defined in a later phase |

 #![warn(missing_docs)]
@@
 pub mod query;
 pub mod record;
+pub mod rows;
 pub mod save;
 pub mod saved;
```

### Core: what the system says of an open file (`source.rs`, written by s1, then d's)

```diff
--- CORE/src/source.rs
@@
 }

+/// What the system says of a file, without its bytes. For the looks of a save: it is quick,
+/// and tells more than an [`Identity`].
+#[derive(Clone, Copy, Debug, PartialEq, Eq)]
+#[allow(dead_code, reason = "package d reads it")]
+pub(crate) struct Facts {
+    pub size: u64,
+    pub modified: SystemTime,
+    /// Its device and its number there. `None` on Windows.
+    pub place: Option<(u64, u64)>,
+    /// When its entry was changed last, in seconds and nanoseconds. A rename and a `chmod` do
+    /// that, too. `None` on Windows.
+    pub entry_changed: Option<(i64, i64)>,
+}
+
+impl Facts {
+    pub fn of(facts: &Metadata) -> io::Result<Self> {
+        #[cfg(unix)]
+        let (place, entry_changed) = {
+            use std::os::unix::fs::MetadataExt;
+            let place = (facts.dev(), facts.ino());
+            (Some(place), Some((facts.ctime(), facts.ctime_nsec())))
+        };
+        #[cfg(not(unix))]
+        let (place, entry_changed) = (None, None);
+        Ok(Self {
+            size: facts.len(),
+            modified: facts.modified()?,
+            place,
+            entry_changed,
+        })
+    }
+}
+
+impl SourceFile {
+    /// Of the open file, and not of what lies at its path now.
+    pub(crate) fn facts(&self) -> io::Result<Facts> {
+        Facts::of(&self.file.metadata()?)
+    }
+}
+
 impl ReadAt for SourceFile {
     fn size(&self) -> u64 {
@@

 /// Rule 3 of [`compare`], with its exception.
-fn has_grown(file: &File, size: u64, known: &Identity) -> Result<bool, Error> {
+pub(crate) fn has_grown(file: &File, size: u64, known: &Identity) -> Result<bool, Error> {
     if size <= known.size {
         return Ok(false);
```

### Core: the overlay (`overlay.rs`, written whole by s1)

```rust
//! Pending changes, undo and redo, and frozen sets: a record as it looks now
//! (design spec, section 10).
//!
//! Everything that is pending comes down to [`Splice`]s: new bytes in the place of a part
//! of the file. They count in the bytes of the file on the disk, never overlap, and are
//! made anew from the list of changes whenever that changes. So an edit in a list that was
//! zoomed into and one of the record around it are the same thing, and Save writes the
//! file with its splices.
//!
//! | Module | Does |
//! |---|---|
//! | [`text`] | Edits one JSON text: set, remove, rename, spacing |
//! | [`changes`] | The list of changes of a file, undo and redo, and the [`Overlay`](changes::Overlay) made of it |
//!
//! Readers do not know the list. They ask a [`Laid`], which is about one container.

use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::{Chunk, Record};
use crate::error::Error;
use crate::path::PathStep;
use crate::record::RecordId;
use crate::source::ReadAt;
use crate::span::Span;

pub mod changes;
pub mod text;

/// New bytes in the place of a part of the file, or of a text. An empty `span` puts them
/// in before the byte at its start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Splice {
    /// The bytes that go.
    pub span: Span,
    /// What stands there instead.
    pub text: Arc<[u8]>,
}

impl Splice {
    /// Whether it changes the value that lies at `value`. An empty one at either end of it
    /// belongs to what is around the value.
    #[must_use]
    pub fn is_in(&self, value: Span) -> bool {
        if self.span.is_empty() {
            value.start < self.span.start && self.span.start < value.end
        } else {
            value.start <= self.span.start && self.span.end <= value.end
        }
    }
}

/// A text as it looks now: a part of the file with its splices. Offsets count from the
/// start of the text as it looks now.
pub struct Current {
    bytes: Arc<dyn ReadAt>,
    span: Span,
    splices: Arc<[Splice]>,
    /// Where each splice starts in the text as it looks now.
    starts: Vec<u64>,
    size: u64,
}

impl Current {
    /// `splices` are those in `span`, in order.
    #[must_use]
    pub fn new(bytes: Arc<dyn ReadAt>, span: Span, splices: Arc<[Splice]>) -> Self {
        let mut starts = Vec::with_capacity(splices.len());
        let (mut size, mut at) = (0, span.start);
        for splice in &*splices {
            size += splice.span.start - at;
            starts.push(size);
            size += splice.text.len() as u64;
            at = splice.span.end;
        }
        size += span.end - at;
        Self {
            bytes,
            span,
            splices,
            starts,
            size,
        }
    }

    /// The splices in it.
    #[must_use]
    pub fn splices(&self) -> &[Splice] {
        &self.splices
    }
}

impl ReadAt for Current {
    fn size(&self) -> u64 {
        self.size
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        if buffer.is_empty() || offset >= self.size {
            return Ok(0);
        }
        // The last splice that starts at or before the offset. Of several that start at one
        // place only the last can have text there: the others are empty.
        let next = self.starts.partition_point(|start| *start <= offset);
        let (from, at) = match next.checked_sub(1) {
            None => (self.span.start + offset, self.span.start),
            Some(index) => {
                let Splice { span, text } = &self.splices[index];
                let inside = offset - self.starts[index];
                if let Some(rest) = text.get(usize::try_from(inside).unwrap_or(usize::MAX)..)
                    && !rest.is_empty()
                {
                    let count = rest.len().min(buffer.len());
                    buffer[..count].copy_from_slice(&rest[..count]);
                    return Ok(count);
                }
                (span.end + inside - text.len() as u64, span.end)
            }
        };
        debug_assert!(at <= from);
        let end = self
            .splices
            .get(next)
            .map_or(self.span.end, |one| one.span.start);
        let most = usize::try_from(end - from).unwrap_or(usize::MAX);
        let most = most.min(buffer.len());
        self.bytes.read_at(from, &mut buffer[..most])
    }
}

/// What the pending changes have done to a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    /// Something in it is another one.
    Edited,
    /// It is not in the file.
    Inserted,
    /// It is marked deleted.
    Deleted,
}

/// A record that is not in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inserted {
    /// [`RecordId::Inserted`].
    pub id: RecordId,
    /// The record of the file that it follows. `None`: it stands before all.
    pub after: Option<u64>,
    /// As it looks now.
    pub text: Arc<[u8]>,
}

/// The records of a chunk that are not as in the file. Bit `n % 64` of word `n / 64`
/// belongs to record `n` of the chunk. Bits behind the last word are 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    /// These have a [`Mark`].
    pub touched: Vec<u64>,
    /// These are marked deleted. Each is in `touched`, too.
    pub deleted: Vec<u64>,
}

/// How much of a record is looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// All of it.
    Whole,
    /// For a row: of a record above
    /// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES), only what
    /// changes its first [`DRAW_CHECK_MAX_BYTES`](crate::limits::DRAW_CHECK_MAX_BYTES).
    /// Its size is then that in the file.
    Beginning,
}

/// A record of the file as it looks now.
pub struct Now {
    /// [`Mark::Edited`] or [`Mark::Deleted`].
    pub mark: Mark,
    /// Its text. For a deleted one: as it was when it was deleted.
    pub text: Current,
    /// The new name of a member that was renamed.
    pub key: Option<String>,
    /// The ways to what was changed, in the record as it looks now. An empty one: the
    /// whole record. At most [`CHANGED_PATHS_MAX`](crate::limits::CHANGED_PATHS_MAX).
    pub changed: Vec<Vec<PathStep>>,
}

/// The pending changes as they lie over one container, at one moment. It never changes.
pub trait Laid: Send + Sync {
    /// Whether nothing of this container is touched.
    fn is_empty(&self) -> bool;

    /// Which records of a chunk are not as in the file. `None`: all are. For lines the
    /// chunk may have grown at its end since the changes were made.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`], [`Error::Changed`], [`Error::Read`]; [`Error::Fault`] when
    /// this is not a chunk of the container.
    fn marks(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Arc<Marks>>, Error>;

    /// A record of the file. `None`: it is as in the file.
    ///
    /// # Errors
    ///
    /// As [`marks`](Self::marks); [`Error::TooLarge`] when it holds more than
    /// [`CURRENT_SPLICES_MAX`](crate::limits::CURRENT_SPLICES_MAX) changes.
    fn now(&self, record: &Record, look: Look, cancel: &Cancel) -> Result<Option<Now>, Error>;

    /// The records that are not in the file, in their order on the screen.
    fn inserted(&self) -> &[Inserted];

    /// How many records of the file are marked deleted.
    fn deleted(&self) -> u64;
}

/// The records of a container that are not the same at two moments: touched, let go or
/// changed once more between them. Kept by what lies between the two, so that one edit is
/// one record, however many are touched.
pub trait Differs: Send + Sync {
    /// Those of a chunk, as bits like [`Marks`]. `None`: none of them.
    ///
    /// # Errors
    ///
    /// As [`Laid::marks`].
    fn in_chunk(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Arc<Vec<u64>>>, Error>;
}

/// No pending changes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Untouched;

/// [`Untouched`] for those who share it.
#[must_use]
pub fn untouched() -> Arc<dyn Laid> {
    Arc::new(Untouched)
}

impl Laid for Untouched {
    fn is_empty(&self) -> bool {
        true
    }

    fn marks(&self, _chunk: &Chunk, _cancel: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
        Ok(None)
    }

    fn now(&self, _record: &Record, _look: Look, _cancel: &Cancel) -> Result<Option<Now>, Error> {
        Ok(None)
    }

    fn inserted(&self) -> &[Inserted] {
        &[]
    }

    fn deleted(&self) -> u64 {
        0
    }
}

/// A splice for the writer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// The change.
    pub splice: Splice,
    /// For a change that was made of these bytes earlier: they must still be the same.
    pub seen: Option<Seen>,
    /// The inserted records in its text, with the offset in it at which each will start as
    /// a record of the file.
    pub records: Vec<(RecordId, u64)>,
}

/// A part of the file around a change, and what was in it when the change was made. It is
/// how a save finds that the bytes have moved or changed although size and time say no.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// The changed bytes and some around them, at most
    /// [`SEEN_MAX_BYTES`](crate::limits::SEEN_MAX_BYTES).
    pub span: Span,
    /// Their SHA-256.
    pub hash: [u8; 32],
}

/// All splices of a file from its start to its end, those that take out deleted records and
/// put in new ones included. They do not overlap; several empty ones at one place come in
/// the order in which they are written.
pub trait Edits: Send {
    /// The next one. `None` after the last.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`], [`Error::Changed`], [`Error::Read`].
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Edit>, Error>;
}

/// The matches of a pass at the moment at which a bulk change was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frozen {
    pub(crate) chunks: Arc<[(Chunk, crate::pass::Matches)]>,
    pub(crate) inserted: Vec<RecordId>,
    pub(crate) count: u64,
}

impl Frozen {
    /// How many records are in it.
    #[must_use]
    pub fn count(&self) -> u64 {
        self.count
    }

    /// The bytes that it takes.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        let own = size_of_val(&*self.chunks) + size_of_val(&*self.inserted);
        let matches = self.chunks.iter().map(|(_, matches)| matches.bytes());
        own as u64 + matches.sum::<u64>()
    }
}
```

Its test, whole, in the same file:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    /// Every read of a text with splices is what the text written out has.
    #[test]
    fn a_current_text_reads_as_it_is_written_out() {
        let mut state = 7_u64;
        let mut next = move |below: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % below
        };
        for _ in 0..20_000 {
            let file: Vec<u8> = (0..next(24)).map(|n| b'a' + n as u8).collect();
            let (start, len) = (next(file.len() as u64 + 1), file.len() as u64);
            let end = start + next(len - start + 1);
            let (mut at, mut splices, mut naive) = (start, Vec::new(), Vec::new());
            for n in 0..next(5) {
                let from = at + next(end - at + 1);
                let to = from + next(end - from + 1).min(3);
                let text: Arc<[u8]> = vec![b'0' + n as u8; next(4) as usize].into();
                naive.extend_from_slice(&file[at as usize..from as usize]);
                naive.extend_from_slice(&text);
                splices.push(Splice {
                    span: Span {
                        start: from,
                        end: to,
                    },
                    text,
                });
                at = to;
            }
            naive.extend_from_slice(&file[at as usize..end as usize]);
            let now = Current::new(Arc::new(file), Span { start, end }, splices.into());
            assert_eq!(now.size(), naive.len() as u64);
            for from in 0..=naive.len() {
                let size = 1 + next(6) as usize;
                let (mut got, mut at) = (Vec::new(), from);
                loop {
                    let mut part = vec![0; size];
                    let count = now.read_at(at as u64, &mut part).expect("a read");
                    if count == 0 {
                        break;
                    }
                    got.extend_from_slice(&part[..count]);
                    at += count;
                }
                assert_eq!(got, naive[from..], "from {from}");
            }
        }
    }
}
```

### Core: edits of a text (`overlay/text.rs`; bodies by a)

```rust
//! Edits of one JSON text (design spec, section 10, "Spacing of a raw edit" and "Bulk
//! changes"). Nothing here knows a file. A text is never written anew: each edit is a list
//! of splices, and what they do not name stays byte for byte.

use crate::cancel::Cancel;
use crate::error::Error;
use crate::overlay::Splice;
use crate::path::FieldPath;
use crate::scan::JsonError;

/// What is done to the values that a path leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act<'a> {
    /// Puts this JSON in their place. A member that is not there is added at the end of
    /// its object, if there is one.
    Set(&'a [u8]),
    /// Takes the member out. An item of an array stays.
    Remove,
    /// Gives the member this name, unescaped. Another member with it goes.
    Rename(&'a str),
}

/// What a bulk change does to one record. No splice when it changes nothing: also for a
/// text that is not one valid JSON value.
///
/// # Errors
///
/// [`Error::Cancelled`].
pub fn act(
    _record: &[u8],
    _path: &FieldPath,
    _act: Act<'_>,
    _cancel: &Cancel,
) -> Result<Vec<Splice>, Error> {
    Err(Error::Fault)
}

/// How a text is spaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Style {
    /// On one line.
    Line {
        /// A space behind each `:` and `,`.
        is_wide: bool,
    },
    /// Each member and item on a line of its own.
    Pretty {
        /// What a level is indented by.
        indent: String,
        /// What stands before the first character of the line in which the text begins.
        base: String,
        /// `\n` or `\r\n`.
        line_end: &'static str,
    },
}

impl Style {
    /// That of a text. `line_start` is what stands before it on its first line, when it lies
    /// in a document; `None` for a line of a file.
    #[must_use]
    pub fn of(_text: &[u8], _line_start: Option<&[u8]>) -> Self {
        Self::Line { is_wide: false }
    }
}

/// A new text in the spacing of its place. Digits and escapes stay as they are.
///
/// # Errors
///
/// The first fault of a text that is not one valid JSON value.
pub fn respaced(text: &str, _style: &Style) -> Result<Vec<u8>, JsonError> {
    crate::scan::validate(text.as_bytes()).map(|_| text.as_bytes().to_vec())
}

/// Whether two valid texts differ in nothing but white space outside strings.
#[must_use]
pub fn is_same_but_for_space(one: &[u8], other: &[u8]) -> bool {
    one == other
}

/// A name as JSON text with its quotes.
#[must_use]
pub fn name_text(name: &str) -> String {
    format!("\"{name}\"")
}
```

### Core: the list of changes (`overlay/changes.rs`; bodies by b1 and, in modules of their own, b2)

```rust
//! The list of pending changes of a file (design spec, section 10, "The overlay" and "Undo
//! and redo"), and what it makes of the file.
//!
//! A step is made in two halves. [`Changes::prepare`] reads the file and can take long; it
//! changes nothing. [`Changes::apply`] takes the result in at once and cannot fail. Between
//! the two the caller lets no other step in.

use std::num::NonZeroUsize;
use std::sync::Arc;

use bigjson_text::{Text, editing};

use crate::cancel::Cancel;
use crate::container::{Chunk, Container};
use crate::error::Error;
use crate::kind::FileKind;
use crate::overlay::{Differs, Edit, Edits, Frozen, Laid, Untouched};
use crate::path::{ContainerPath, FieldPath, PathStep};
use crate::record::RecordId;
use crate::scan::JsonError;

/// A container and the way to it.
#[derive(Clone)]
pub struct Place {
    /// With the names and positions of the file on the disk.
    pub path: ContainerPath,
    /// It stays open as long as a change needs it.
    pub container: Arc<dyn Container>,
}

/// What a bulk change does to each record of its frozen set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// See [`Act::Set`](super::text::Act::Set). The text is JSON.
    Set {
        /// Which value.
        path: FieldPath,
        /// The new one.
        text: String,
    },
    /// See [`Act::Remove`](super::text::Act::Remove).
    Remove {
        /// Which member.
        path: FieldPath,
    },
    /// See [`Act::Rename`](super::text::Act::Rename).
    Rename {
        /// Which member.
        path: FieldPath,
        /// Its new name.
        to: String,
    },
    /// Marks the record deleted.
    Delete,
}

/// A change to make.
#[derive(Clone)]
pub enum NewChange {
    /// Puts JSON in the place of the value that `path` leads to.
    Set {
        /// The way in the record as it looks now. Never empty.
        path: Vec<PathStep>,
        /// JSON.
        text: String,
    },
    /// Gives a member another name. An empty `path`: the record itself, in an object.
    Rename {
        /// The way in the record as it looks now.
        path: Vec<PathStep>,
        /// The new name, unescaped.
        to: String,
    },
    /// New text for the whole record.
    Replace {
        /// JSON.
        text: String,
    },
    /// A new record after the one that is named.
    Insert {
        /// JSON.
        text: String,
    },
    /// A copy of the record after it.
    Duplicate,
    /// Marks the record deleted.
    Delete,
}

/// A step to make.
#[derive(Clone)]
pub enum Step {
    /// A change of one record.
    Add {
        /// The container on the screen.
        at: Place,
        /// Which record. `None` only for [`NewChange::Insert`]: at the start.
        record: Option<RecordId>,
        /// What to do.
        change: NewChange,
    },
    /// A change of all records in a set.
    Bulk {
        /// The container of the set.
        at: Place,
        /// Which records.
        set: Frozen,
        /// What to do.
        action: Action,
        /// Says which records these are, for the list. The caller knows what it means.
        label: Arc<str>,
    },
    /// Takes back the last step.
    Undo,
    /// Does it again.
    Redo,
    /// Drops the change with this number, and what was made of a record that it inserted.
    Revert(u64),
    /// Drops all changes.
    Discard,
}

/// Why a change cannot be made. The text of each is a sentence for the user.
#[derive(Debug, thiserror::Error)]
#[error("{}", self.text())]
pub enum Refused {
    /// The file cannot be read, or the record, value or list is not there.
    File(#[from] Error),
    /// The new text is not JSON.
    NotJson(JsonError),
    /// The object has this key.
    NameTaken,
    /// The record is marked deleted.
    IsDeleted,
    /// The record is no valid JSON, so there is no value in it to change.
    IsBroken,
    /// Insert and duplicate in an object.
    IsObject,
    /// Insert and duplicate in a document that is one single value.
    IsOneValue,
    /// The change of this number is not pending.
    NoSuchChange,
    /// One more than [`BULK_CHANGES_MAX`](crate::limits::BULK_CHANGES_MAX): each read of a
    /// record goes through all of them.
    TooManyBulk,
    /// More than [`PENDING_CHANGES_MAX`](crate::limits::PENDING_CHANGES_MAX), or they take
    /// more than the caller allows.
    NoRoom,
}

impl Refused {
    /// The sentence for the user, from the catalogue.
    #[must_use]
    pub fn text(&self) -> Text {
        match self {
            Self::File(error) => error.text(),
            Self::NotJson(error) => editing::not_json(&error.fault.text()),
            Self::NameTaken => editing::NAME_TAKEN.clone(),
            Self::IsDeleted => editing::IS_DELETED.clone(),
            Self::IsBroken => editing::IS_BROKEN.clone(),
            Self::IsObject => editing::IS_OBJECT.clone(),
            Self::IsOneValue => editing::IS_ONE_VALUE.clone(),
            Self::NoSuchChange => editing::NO_SUCH_CHANGE.clone(),
            Self::TooManyBulk => editing::TOO_MANY_BULK.clone(),
            Self::NoRoom => editing::NO_ROOM.clone(),
        }
    }
}

/// A step that is ready.
pub struct Prepared {
    overlay: Arc<Overlay>,
    applied: Applied,
}

impl Prepared {
    /// The bytes that all changes of the file take after it, those for undo and redo
    /// included.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.applied.bytes
    }
}

/// What a step has done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    /// The number of the new change.
    pub seq: Option<u64>,
    /// The new record.
    pub id: Option<RecordId>,
    /// `false`: nothing was there to undo, to redo or to discard, or only the spacing would
    /// have changed.
    pub is_changed: bool,
    /// A bulk change came or went.
    pub is_bulk: bool,
    /// See [`Prepared::bytes`].
    pub bytes: u64,
}

/// The pending changes of a file.
pub struct Changes {
    overlay: Arc<Overlay>,
}

impl Changes {
    /// None yet. `file` is the container of the file itself.
    #[must_use]
    pub fn new(_file: Arc<dyn Container>, _kind: FileKind) -> Self {
        Self {
            overlay: Arc::new(Overlay {}),
        }
    }

    /// What they make of the file now.
    #[must_use]
    pub fn overlay(&self) -> Arc<Overlay> {
        Arc::clone(&self.overlay)
    }

    /// Finds out what a step does. Blocks.
    ///
    /// # Errors
    ///
    /// See [`Refused`]. Nothing has changed then.
    pub fn prepare(&self, _step: Step, _cancel: &Cancel) -> Result<Prepared, Refused> {
        Err(Error::Fault.into())
    }

    /// Takes in a step that was prepared since the last one.
    pub fn apply(&mut self, prepared: Prepared) -> Applied {
        self.overlay = prepared.overlay;
        prepared.applied
    }

    /// The changes, the oldest first.
    pub fn list(&self) -> impl DoubleEndedIterator<Item = Entry<'_>> {
        std::iter::empty()
    }

    /// How many there are.
    #[must_use]
    pub fn count(&self) -> usize {
        0
    }

    /// Whether there is a step to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        false
    }

    /// Whether there is a step to do again.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        false
    }
}

/// A change in the list.
#[derive(Clone, Debug)]
pub struct Entry<'a> {
    /// Its number, which no other change of the file ever had.
    pub seq: u64,
    /// The container in which it was made.
    pub container: &'a ContainerPath,
    /// The record. For a new one its own id. `None` for a bulk change.
    pub record: Option<RecordId>,
    /// Its number when the change was made, or that of the record which it follows.
    pub number: Option<u64>,
    /// What it does.
    pub what: What<'a>,
}

/// See [`Entry`]. The texts are cut after
/// [`CHANGE_TEXT_MAX_CHARS`](crate::limits::CHANGE_TEXT_MAX_CHARS) and then end with `…`.
#[derive(Clone, Debug)]
pub enum What<'a> {
    /// A value.
    Set {
        /// The way to it.
        path: &'a [PathStep],
        /// JSON.
        before: &'a str,
        /// JSON.
        after: &'a str,
    },
    /// A key. An empty path: the record itself.
    Rename {
        /// The way to it, with the old name.
        path: &'a [PathStep],
        /// Unescaped.
        before: &'a str,
        /// Unescaped.
        after: &'a str,
    },
    /// The whole record.
    Replace {
        /// Its text.
        before: &'a str,
        /// Its new one.
        after: &'a str,
    },
    /// A new record.
    Insert {
        /// Its text.
        after: &'a str,
        /// It was made as a copy.
        is_copy: bool,
    },
    /// Marked deleted.
    Delete,
    /// A bulk change.
    Bulk {
        /// What it does.
        action: &'a Action,
        /// As it was given.
        label: &'a str,
        /// The size of its set.
        count: u64,
    },
}

/// What the pending changes make of a file at one moment. It never changes.
pub struct Overlay {}

impl Overlay {
    /// As they lie over one container of the file.
    #[must_use]
    pub fn over(self: &Arc<Self>, _place: &Place) -> Arc<dyn Laid> {
        Arc::new(Untouched)
    }

    /// What differs between this moment and an earlier one of the same file. Costs what was
    /// changed between them.
    #[must_use]
    pub fn differs_from(self: &Arc<Self>, _before: &Arc<Self>, _place: &Place) -> Arc<dyn Differs> {
        Arc::new(NothingDiffers)
    }

    /// The records of an open container that differ between two moments of one file. `None`
    /// when there are more than `most`.
    ///
    /// # Errors
    ///
    /// Those of [`Laid::marks`].
    pub fn touched_since(
        &self,
        _before: &Self,
        _place: &Place,
        _most: usize,
        _cancel: &Cancel,
    ) -> Result<Option<Vec<RecordId>>, Error> {
        Ok(None)
    }

    /// The file for the writer. Bulk changes are made on so many threads ahead of it.
    #[must_use]
    pub fn edits(self: &Arc<Self>, _threads: NonZeroUsize) -> Box<dyn Edits> {
        Box::new(NoEdits)
    }

    /// About how many bytes the file will have. Exact without bulk changes.
    #[must_use]
    pub fn size_after(&self, size: u64) -> u64 {
        size
    }

    /// Whether they need the last record of the file as it is: it, or the place behind it,
    /// is touched. When such a file has no last line end and grows, they do not fit it any
    /// more.
    #[must_use]
    pub fn needs_last_record(&self) -> bool {
        false
    }

    /// The way to a container after the changes are in the file. `first` is the new place
    /// of the record in which `path` begins. `None` when it is gone.
    ///
    /// # Errors
    ///
    /// Those of [`Laid::marks`].
    pub fn path_after(
        &self,
        path: &ContainerPath,
        _first: Option<u64>,
        _cancel: &Cancel,
    ) -> Result<Option<ContainerPath>, Error> {
        Ok(Some(path.clone()))
    }

    /// The other way round, before Save: the way in the file on the disk to a value that is
    /// shown in a record. `None` when it is not in the file.
    ///
    /// # Errors
    ///
    /// Those of [`Laid::marks`], and [`Error::BadId`].
    pub fn path_in_file(
        &self,
        _at: &Place,
        _record: RecordId,
        _steps: &[PathStep],
        _cancel: &Cancel,
    ) -> Result<Option<ContainerPath>, Error> {
        Ok(None)
    }
}

struct NothingDiffers;

impl Differs for NothingDiffers {
    fn in_chunk(&self, _chunk: &Chunk, _cancel: &Cancel) -> Result<Option<Arc<Vec<u64>>>, Error> {
        Ok(None)
    }
}

struct NoEdits;

impl Edits for NoEdits {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Edit>, Error> {
        Ok(None)
    }
}
```

### Core: the pass (`pass.rs`, `pass/`; bodies by c)

What is not said by the types: for a pass that was opened over changes, `Search` finds the records that are **listed** (they match, or are deleted and match, or are kept), and `InOrder` those that **count**. Neither gives new records; `new_rows` does.

```diff
--- CORE/src/pass.rs
@@
 use crate::error::Error;
 use crate::limits::KEPT_RESULTS_MAX_BYTES;
+use crate::overlay::{Differs, Frozen, Laid, Untouched};
+use crate::record::RecordId;
 use crate::truth::Truth;

 pub(crate) use self::chunk::{PICKED_MAX, has_bit, ones, read_record};
+pub(crate) use self::matches::Matches;
 pub use self::search::{InOrder, Search};

@@
         news: News,
     ) -> Filtered {
+        let laid = Arc::new(Untouched);
+        let question = Question {
+            name,
+            test,
+            laid,
+            rev,
+            focus,
+        };
+        self.open_over(container, question, news)
+    }
+
+    /// [`open`](Self::open) for records as they look now. What the question says of them,
+    /// `laid`, is the same for the same `rev`.
+    ///
+    /// A record that is touched is read, and tested as it looks now, whatever
+    /// [`cannot_match`](RecordTest::cannot_match) and
+    /// [`whole_chunk`](RecordTest::whole_chunk) say. One that is marked deleted never counts;
+    /// when it matches it is shown. The records that are not in the file are tested as a
+    /// chunk of their own.
+    pub fn open_over(
+        self: &Arc<Self>,
+        container: &Arc<dyn Container>,
+        question: Question<'_>,
+        news: News,
+    ) -> Filtered {
+        let Question {
+            name,
+            test,
+            laid,
+            rev,
+            focus,
+        } = question;
+        drop(laid);
         let needs_number = test.needs_number();
         let is_kept = test.is_kept();
@@
 }

+/// What is asked of every record of a container.
+pub struct Question<'a> {
+    /// Two tests with the same name give the same results.
+    pub name: &'a str,
+    /// The test.
+    pub test: Arc<dyn RecordTest>,
+    /// The pending changes.
+    pub laid: Arc<dyn Laid>,
+    /// Goes up with each change of the file. Results of an older one are not used again.
+    pub rev: u64,
+    /// The offset of the place on the screen.
+    pub focus: u64,
+}
+
 /// Calls each of them, and drops it. The lock is free.
 fn tell(news: Vec<News>) {
@@
     }

+    /// The same view after a change of the file: a pass of its own for `rev`, or the one that
+    /// another view has got already. What this one has found out is taken over, and only the
+    /// records that `differs` names are read and tested again. This one goes on for those
+    /// who hold it, such as an export.
+    ///
+    /// A record that this view listed, and that does not match any more, stays listed in the
+    /// new one ([`Row::is_kept`](crate::rows::Row::is_kept)). With `is_settled` none does,
+    /// also none that was kept before: all changes were discarded.
+    pub fn after_change(
+        &self,
+        _laid: Arc<dyn Laid>,
+        _differs: Arc<dyn Differs>,
+        _rev: u64,
+        _is_settled: bool,
+        news: News,
+    ) -> Self {
+        let _ = &news;
+        let state = self.passes.state();
+        drop(state);
+        Self {
+            passes: Arc::clone(&self.passes),
+            container: Arc::clone(&self.container),
+            pass: self.pass,
+            hold: self.hold,
+        }
+    }
+
+    /// The records that are not in the file and that this view lists, in their order on the
+    /// screen, each with whether it is only kept. They are few, so they are tested here when
+    /// the pass has not come to them.
+    ///
+    /// # Errors
+    ///
+    /// [`Error::Cancelled`].
+    pub(crate) fn new_rows(&self, _cancel: &Cancel) -> Result<Vec<(RecordId, bool)>, Error> {
+        Ok(Vec::new())
+    }
+
+    /// The records that match now, for a bulk change: exactly those that the count counts.
+    /// `None` as long as the count is not done.
+    #[must_use]
+    pub fn freeze(&self) -> Option<Frozen> {
+        None
+    }
+
     /// Why the pass ended early. The same answer each time. Of an error of the
     /// system, its kind and its text are kept.
--- CORE/src/pass/search.rs
@@

 impl Search {
+    /// Whether a record that this search has found is only kept: it is listed and does not
+    /// count.
+    pub(crate) fn is_kept(&self, _record: &Record) -> bool {
+        false
+    }
+
     pub(super) fn new(
         filtered: &Filtered,
--- CORE/src/pass/matches.rs
@@
 /// value itself.
 #[derive(Clone, Debug, PartialEq, Eq)]
-pub(super) enum Matches {
+pub(crate) enum Matches {
     None,
     /// All of so many records.
@@
 impl Matches {
     /// The bytes that it takes besides itself.
-    pub(super) fn bytes(&self) -> u64 {
+    pub(crate) fn bytes(&self) -> u64 {
         let bytes = match self {
             Self::None | Self::All(_) => 0,
```

### Core: rows (`rows.rs`; bodies by r)

```rust
//! The records of a container as they stand on the screen: those of the file with their
//! pending changes, those marked deleted, and between them the ones that are not in the
//! file (design spec, sections 7 and 10).
//!
//! [`rows`] answers for a view without a filter and [`RowSearch`] for one with it. Both give
//! [`Row`]s, which [`draw_row`] and [`read_row`] turn into texts.

use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::{Container, Direction, End, Place, Record};
use crate::doc::{Drawn, Opened};
use crate::error::Error;
use crate::overlay::{Inserted, Laid, Mark};
use crate::pass::{Filtered, Search};
use crate::path::PathStep;
use crate::record::RecordId;

/// A record on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// What it is.
    pub of: RowOf,
    /// `None`: it is as in the file.
    pub mark: Option<Mark>,
    /// It no longer matches the filter, and stays listed because it was changed since the
    /// filter was applied.
    pub is_kept: bool,
}

/// See [`Row`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowOf {
    /// A record of the file.
    File(Record),
    /// One that is not in it.
    New(Inserted),
}

impl Row {
    /// Its id.
    #[must_use]
    pub fn id(&self) -> RecordId {
        match &self.of {
            RowOf::File(record) => record.id(),
            RowOf::New(new) => new.id,
        }
    }
}

/// Where to start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowPlace {
    /// As for a container.
    File(Place),
    /// At a record that is not in the file.
    New(RecordId),
}

/// A question for neighbouring rows, as [`Query`](crate::container::Query).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowQuery {
    /// Where to start.
    pub from: RowPlace,
    /// Which way.
    pub direction: Direction,
    /// Most rows in the answer.
    pub count: usize,
    /// Whether the one at `from` may be in it.
    pub inclusive: bool,
}

/// The answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundRows {
    /// In the order on the screen, in both directions.
    pub rows: Vec<Row>,
    /// What lies further that way.
    pub end: End,
}

/// The rows of a view without a filter.
///
/// # Errors
///
/// Those of [`Container::records`] and of [`Laid::now`]. [`Error::BadId`] also for a new
/// record that is not there any more.
pub fn rows(
    container: &dyn Container,
    _laid: &dyn Laid,
    query: &RowQuery,
    cancel: &Cancel,
) -> Result<FoundRows, Error> {
    let RowPlace::File(from) = query.from else {
        return Err(Error::Fault);
    };
    let found = container.records(
        &crate::container::Query {
            from,
            direction: query.direction,
            count: query.count,
            inclusive: query.inclusive,
        },
        cancel,
    )?;
    let as_row = |record| Row {
        of: RowOf::File(record),
        mark: None,
        is_kept: false,
    };
    Ok(FoundRows {
        rows: found.records.into_iter().map(as_row).collect(),
        end: found.end,
    })
}

/// The rows of a view with a filter, one after the other.
pub struct RowSearch {
    search: Search,
}

impl RowSearch {
    /// From the row on to which `from` leads, which need not match.
    ///
    /// # Errors
    ///
    /// [`Error::BadId`] for a new record that is not there any more.
    pub fn new(
        filtered: &Filtered,
        from: RowPlace,
        direction: Direction,
        inclusive: bool,
    ) -> Result<Self, Error> {
        let RowPlace::File(Place::Offset(from) | Place::Record(from)) = from else {
            return Err(Error::Fault);
        };
        Ok(Self {
            search: filtered.search(from, direction, inclusive),
        })
    }

    /// As [`Search::next`].
    ///
    /// # Errors
    ///
    /// Those of [`Search::next`] and of [`Laid::now`].
    pub fn next(&mut self, most: usize, cancel: &Cancel) -> Result<FoundRows, Error> {
        let found = self.search.next(most, cancel)?;
        let as_row = |record| Row {
            mark: None,
            is_kept: self.search.is_kept(&record),
            of: RowOf::File(record),
        };
        Ok(FoundRows {
            rows: found.records.into_iter().map(as_row).collect(),
            end: found.end,
        })
    }

    /// As [`Search::checked`].
    #[must_use]
    pub fn checked(&self) -> u64 {
        self.search.checked()
    }
}

/// A row as it is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawnRow {
    /// Its text as it looks now, its size and its name.
    pub drawn: Drawn,
    /// The ways to what was changed. An empty one: all of it.
    pub changed: Vec<Vec<PathStep>>,
}

/// Makes the text of a row, as [`draw`](crate::doc::draw) does for a record of the file.
///
/// # Errors
///
/// Those of [`draw`](crate::doc::draw) and of [`Laid::now`].
pub fn draw_row(
    container: &dyn Container,
    _laid: &dyn Laid,
    row: &Row,
    whole: bool,
    _cancel: &Cancel,
) -> Result<DrawnRow, Error> {
    match &row.of {
        RowOf::File(record) => Ok(DrawnRow {
            drawn: crate::doc::draw(container, record, whole)?,
            changed: Vec::new(),
        }),
        RowOf::New(_) => Err(Error::Fault),
    }
}

/// Opens a row, or a value in it, as [`read_value`](crate::doc::read_value) does.
///
/// # Errors
///
/// Those of [`read_value`](crate::doc::read_value) and of [`Laid::now`].
pub fn read_row(
    container: &dyn Container,
    _laid: &dyn Laid,
    row: &Row,
    path: &[PathStep],
    full: bool,
    cancel: &Cancel,
) -> Result<Opened, Error> {
    match &row.of {
        RowOf::File(record) => crate::doc::read_value(container, record, path, full, cancel),
        RowOf::New(_) => Err(Error::Fault),
    }
}

/// The records that an export writes: without those that are marked deleted or only kept,
/// with the new ones at their places.
pub trait RowsInOrder {
    /// The next ones, at least one. `None` after the last.
    ///
    /// # Errors
    ///
    /// Those of [`Matching::next`](crate::save::Matching::next).
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Row>>, Error>;
}

/// All of a container whose records can all be asked for.
#[must_use]
pub fn every_row(container: Arc<dyn Container>, laid: Arc<dyn Laid>) -> Box<dyn RowsInOrder> {
    Box::new(EveryRow { container, laid })
}

/// Those that match.
#[must_use]
pub fn matching_rows(filtered: &Filtered) -> Box<dyn RowsInOrder> {
    let _ = filtered.new_rows(&Cancel::new());
    Box::new(NoRows)
}

struct EveryRow {
    container: Arc<dyn Container>,
    laid: Arc<dyn Laid>,
}

impl RowsInOrder for EveryRow {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Vec<Row>>, Error> {
        let _ = (&self.container, &self.laid);
        Ok(None)
    }
}

struct NoRows;

impl RowsInOrder for NoRows {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Vec<Row>>, Error> {
        Ok(None)
    }
}
```

### Core: the writer (`save/replace.rs`, `jsonl/counted.rs`; bodies by d)

```rust
//! Save and Save as: a new copy of the file with its changes beside it, which then takes
//! its name (design spec, section 11, "Order of steps").
//!
//! The file of the user is only ever read. The one call that changes what its name leads to
//! is the rename, and before that the new file is complete, on the disk, and open for
//! reading.

use std::io;
use std::path::Path;

use crate::cancel::Cancel;
use crate::error::Error;
use crate::jsonl::Counted;
use crate::kind::FileKind;
use crate::overlay::Edits;
use crate::record::RecordId;
use crate::source::SourceFile;

/// The steps of a save, in their order. Each is told **before** it is done, so that whoever
/// ends the program there sees what every earlier step has left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SaveStep {
    /// The identity of the file is compared with the known one.
    Compare,
    /// Links, rights and the kind of the target are looked at.
    Allow,
    /// What a crash has left of an earlier save of this file is deleted.
    Clear,
    /// The free space is asked for.
    Room,
    /// The temporary file is made.
    Create,
    /// So many bytes of it are written, and more follow.
    Write(u64),
    /// It is flushed to the disk.
    Sync,
    /// It is opened for reading and its identity is taken.
    Reopen,
    /// The identity of the old file is compared again. When it has grown meanwhile, all that
    /// was copied is read once more and compared.
    CompareAgain,
    /// `last_moment` has returned, and the old file is looked at once more. What has come
    /// until this look is copied after it.
    LastLook,
    /// It gets the name.
    Rename,
    /// The entry in the folder is flushed. An error here is no failure of the save.
    SyncFolder,
    /// The old handle is asked whether somebody has written to it since the last look.
    /// An error here is no failure of the save.
    LookBack,
}

impl SaveStep {
    /// One of each, for tests that go through all.
    pub const ALL: [Self; 13] = [
        Self::Compare,
        Self::Allow,
        Self::Clear,
        Self::Room,
        Self::Create,
        Self::Write(0),
        Self::Sync,
        Self::Reopen,
        Self::CompareAgain,
        Self::LastLook,
        Self::Rename,
        Self::SyncFolder,
        Self::LookBack,
    ];
}

/// Sees each step before it is done, and can let it fail. The program has [`Unwatched`];
/// a test makes errors, changes the file, waits, or ends the process here.
pub trait SaveWatch: Send + Sync {
    /// An error counts as one of the system in this step.
    ///
    /// # Errors
    ///
    /// What the test wants to happen.
    fn before(&self, step: SaveStep) -> io::Result<()>;

    /// The free space, when a test decides it.
    fn free_space(&self) -> Option<u64> {
        None
    }
}

/// Nobody looks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unwatched;

impl SaveWatch for Unwatched {
    fn before(&self, _step: SaveStep) -> io::Result<()> {
        Ok(())
    }
}

/// What is written.
pub struct NewContent<'a> {
    /// The file as it was opened. All bytes come from this handle.
    pub source: &'a SourceFile,
    /// Decides whether lines are counted.
    pub kind: FileKind,
    /// Its changes.
    pub edits: Box<dyn Edits + 'a>,
    /// About how many bytes will be written.
    pub size: u64,
    /// Lines that another program has appended are written, too, also those that come while
    /// the file is written. Without it, and for a document, growth is [`Error::Changed`].
    pub may_grow: bool,
    /// Offsets in the old file, going up: the caller wants to know where these bytes are in
    /// the new one.
    pub wanted: &'a [u64],
}

/// How it is done.
pub struct SaveHow<'a> {
    /// Told how many bytes are written, and about how many there will be.
    pub progress: &'a mut dyn FnMut(u64, u64),
    /// Called once, after all that takes long: the last moment to refuse. From then on
    /// `cancel` is not looked at. It can wait for locks and hold them until the save returns;
    /// so the old file is looked at once more after it.
    pub last_moment: &'a mut dyn FnMut() -> Result<(), Error>,
    /// See [`SaveWatch`].
    pub watch: &'a dyn SaveWatch,
    /// Accepted until `last_moment` has returned.
    pub cancel: &'a Cancel,
}

/// The new file, which has its name now.
pub struct Written {
    /// Open, with its identity.
    pub source: SourceFile,
    /// For each of `wanted`: its new place. `None`: the byte is gone.
    pub places: Vec<Option<u64>>,
    /// Where each inserted record is now.
    pub records: Vec<(RecordId, u64)>,
    /// The index of its lines. `None` for a document.
    pub lines: Option<Counted>,
    /// How the old file was at the last look before the rename.
    pub last_look: LastLook,
    /// Somebody has written to the old file since then. Those bytes are not in the new one.
    pub is_late: bool,
}

/// The size and time of an open file at one moment. Not when its entry was changed: the
/// rename does that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastLook {
    /// In bytes, as the system says it now and not as it was opened.
    pub size: u64,
    /// The modification time.
    pub modified: std::time::SystemTime,
}

impl LastLook {
    /// Looks now.
    ///
    /// # Errors
    ///
    /// [`Error::Read`].
    pub fn at(source: &SourceFile) -> Result<Self, Error> {
        let facts = source.facts()?;
        Ok(Self {
            size: facts.size,
            modified: facts.modified,
        })
    }
}

/// Writes the file with its changes into its own place. `path` is canonical: links in it
/// were followed. After an error the file is as before, and so is its folder.
///
/// # Errors
///
/// [`Error::Changed`], [`Error::CannotReplace`], [`Error::TooLittleSpace`],
/// [`Error::NoSpace`], [`Error::Locked`], [`Error::Write`], [`Error::Read`],
/// [`Error::Cancelled`], and those of `last_moment`.
pub fn save(_path: &Path, _new: NewContent<'_>, _how: SaveHow<'_>) -> Result<Written, Error> {
    Err(Error::Fault)
}

/// Writes it to another path, which must not be that of the file. Only the bytes that the
/// open handle has are asked for, so it also works when the file is gone from its path or
/// has grown.
///
/// # Errors
///
/// As [`save`]; [`Error::Exists`] when there is something and `overwrite` is false.
pub fn save_as(
    _target: &Path,
    _overwrite: bool,
    _new: NewContent<'_>,
    _how: SaveHow<'_>,
) -> Result<Written, Error> {
    Err(Error::Fault)
}
```

```rust
//! An index that is made while the lines are written.

/// Counts lines in bytes that come one after the other from the first line on.
pub struct Counter {
    counted: Counted,
}

/// What a [`Counter`] has found: the whole index of a file of lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counted {
    pub(super) bytes: u64,
}

impl Counter {
    /// `start` is where the first line starts in the file.
    #[must_use]
    pub fn new(_start: u64) -> Self {
        Self {
            counted: Counted::default(),
        }
    }

    /// The next bytes.
    pub fn add(&mut self, bytes: &[u8]) {
        self.counted.bytes += bytes.len() as u64;
    }

    /// After the last one.
    #[must_use]
    pub fn finish(self) -> Counted {
        self.counted
    }
}
```

```diff
--- CORE/src/jsonl.rs
@@
 #[cfg(test)]
 mod cache_tests;
+mod counted;
 mod index;
 #[cfg(test)]
@@
 use std::time::{Duration, Instant};

+pub use self::counted::{Counted, Counter};
 use self::index::{Index, Job, scan};
 use self::search::Search;
@@
     }

+    /// The lines of a file that was just written, with the index that was made on the way.
+    /// One that is not about these bytes is not used.
+    #[must_use]
+    pub fn counted(
+        bytes: Arc<dyn ReadAt>,
+        start: u64,
+        kept: Option<Kept>,
+        _counted: Counted,
+    ) -> Self {
+        Self::new(bytes, start, kept)
+    }
+
     /// With small chunks and reads, so that few bytes cross many borders.
     #[cfg(test)]
--- CORE/src/save.rs
@@
 mod ordered;
 mod records;
+mod replace;
 mod sink;
 mod target;
@@

 pub use self::ordered::{
-    AsIs, Choice, Counted, First, Made, Maker, Ordered, Preview, To, export_made, export_to,
-    first_outputs,
+    AsIs, Choice, Counted, First, Made, Maker, Ordered, Preview, To, export_made, export_rows,
+    export_to, first_of_rows, first_outputs,
+};
+pub use self::replace::{
+    LastLook, NewContent, SaveHow, SaveStep, SaveWatch, Unwatched, Written, save, save_as,
 };
 pub use self::target::{Left, delete_unfinished};
@@
                     let made = Ordered {
                         container: &container,
+                        laid: &crate::overlay::untouched(),
                         choice: Choice::Every,
                         maker: &Copies,
```

### Core: exports and the profile (`save/ordered.rs`, `profile.rs`; bodies by e)

```diff
--- CORE/src/save/ordered.rs
@@
 use crate::error::Error;
 use crate::kind::FileKind;
+use crate::overlay::Laid;
 use crate::pass::{Candidate, Filtered, RecordTest, read_record};
+use crate::rows::RowsInOrder;
 use crate::scan::validate_within;
 use crate::source::ReadAt;
@@
     /// that was told to forget the container ends it by itself.
     pub container: &'a Arc<dyn Container>,
+    /// The pending changes. A record that is marked deleted is left out, and those that are
+    /// not in the file are made at their places. When the choice knows a pass, it is one of
+    /// these changes.
+    pub laid: &'a Arc<dyn Laid>,
     /// Which of its records.
     pub choice: Choice<'a>,
@@
     let Ordered {
         container,
+        laid: _,
         choice,
         maker,
@@
 }

+/// [`export_to`] with the records as they look now. The bytes of a record that is not touched
+/// are the same.
+///
+/// # Errors
+///
+/// As [`export`](super::export).
+pub fn export_rows(
+    container: &dyn Container,
+    laid: &dyn Laid,
+    rows: &mut dyn RowsInOrder,
+    format: FileKind,
+    to: To<'_>,
+    progress: &mut dyn FnMut(f64),
+    cancel: &Cancel,
+) -> Result<Exported, Error> {
+    let _ = (container, laid, format, to, progress);
+    rows.next(cancel)?;
+    Err(Error::Fault)
+}
+
+/// [`first_outputs`] with the records as they look now.
+///
+/// # Errors
+///
+/// As [`first_outputs`].
+pub fn first_of_rows(
+    container: &dyn Container,
+    laid: &dyn Laid,
+    rows: &mut dyn RowsInOrder,
+    maker: &dyn Maker,
+    frame: &Frame,
+    most: First,
+    cancel: &Cancel,
+) -> Result<Preview, Error> {
+    let _ = (container, laid, maker, frame, most);
+    rows.next(cancel)?;
+    Err(Error::Fault)
+}
+
 /// How much a preview looks at, and how much it shows.
 #[derive(Clone, Copy, Debug, PartialEq, Eq)]
--- CORE/src/profile.rs
@@
 /// [`Error::Read`].
 pub fn profile(container: &dyn Container, cancel: &Cancel) -> Result<Profile, Error> {
+    profile_over(container, &crate::overlay::Untouched, cancel)
+}
+
+/// [`profile`] of the records as they look now. The places of the sample are those of the
+/// file. A record that is marked deleted is left out, and those that are not in the file are
+/// not sampled, except when the sample holds every record.
+///
+/// # Errors
+///
+/// As [`profile`].
+pub fn profile_over(
+    container: &dyn Container,
+    _laid: &dyn crate::overlay::Laid,
+    cancel: &Cancel,
+) -> Result<Profile, Error> {
     let mut tree = fields::Tree::new();
     let mut sizes = Vec::new();
```

### Protocol (written by s1)

```diff
--- PROG/src/protocol/changes.rs
@@
 use super::files::OpenFile;
 use super::queries::{ExportFormat, MissingValue};
+use super::stages::StageFilter;
 use super::views::SchemaShow;

@@
 pub struct ChangeList {
     pub file: FileId,
+    /// Only changes with a lower `seq`: those that the answer before left out.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub before: Option<u64>,
 }

@@
 #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
 pub struct ChangeListAnswer {
-    /// Oldest first.
+    /// Oldest first. With too many, the newest ones.
     pub changes: Vec<ChangeEntry>,
+    /// How many older ones were left out. Absent means none.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub older: Option<u64>,
+    /// The change state that this describes.
+    pub rev: u64,
     /// There is a step to undo.
     pub undoable: bool,
@@
     Filter {
         text: String,
+        /// The stages above `text`, as in the view.
+        #[serde(default, skip_serializing_if = "Vec::is_empty")]
+        #[ts(as = "Option<Vec<StageFilter>>", optional)]
+        within: Vec<StageFilter>,
     },
     Schema {
@@
         #[ts(optional)]
         kind: Option<String>,
+        /// As for a filter.
+        #[serde(default, skip_serializing_if = "Vec::is_empty")]
+        #[ts(as = "Option<Vec<StageFilter>>", optional)]
+        within: Vec<StageFilter>,
     },
 }
@@
 pub struct Save {
     pub file: FileId,
+    /// Save although the file has grown since it was opened. Absent: error `busy` then.
+    #[serde(default, skip_serializing_if = "is_false")]
+    #[ts(as = "Option<bool>", optional)]
+    pub force: bool,
 }

@@
 }

+/// `container.find`: the path in the file on the disk of an array or object that is shown in
+/// a record with pending changes. For any other record the page knows it. Phase 3.
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
+pub struct ContainerFind {
+    pub file: FileId,
+    pub container: ContainerPath,
+    pub record: RecordId,
+    /// As the record looks now. Empty: the record itself.
+    pub path: ValuePath,
+}
+
+/// The answer to `container.find`. A value that is not in the file: error `container_gone`.
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
+pub struct ContainerFindAnswer {
+    pub container: ContainerPath,
+}
+
 /// `save.as`: writes the file with its changes to another path. Phase 3.
 #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
--- PROG/src/protocol/events.rs
@@
     #[serde(rename = "save.progress")]
     SaveProgress(SaveProgress),
+    #[serde(rename = "save.late")]
+    SaveLate(SaveLate),
     #[serde(rename = "session.updated")]
     SessionUpdated(SessionUpdated),
@@
     pub total: u64,
     pub done: bool,
-    /// One for each view of the receiving tab on the file. Only with `done`.
+    /// With `done`: the file was not saved, and its changes are still pending. The tab that
+    /// asked gets the reason as the error of its request.
+    #[serde(default, skip_serializing_if = "is_false")]
+    #[ts(as = "Option<bool>", optional)]
+    pub failed: bool,
+    /// One for each view of the receiving tab on the file. Only with `done`, and not with
+    /// `failed`.
     #[serde(default, skip_serializing_if = "Option::is_none")]
     #[ts(optional)]
@@
 }

+/// `save.late`: another program has written to the old state of a file after a save had
+/// taken its place. What it wrote is not in the saved file. Sent to all tabs, at most once
+/// for each save. Phase 3.
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
+pub struct SaveLate {
+    pub file: FileId,
+}
+
 /// `error`: a request failed, or something went wrong by itself. Phase 1.
 #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
@@
 /// - `bad_name`: a session cannot have this name.
 /// - `index_refused`: an index cannot be made or kept.
+/// - `change_refused`: a change cannot be made: the new text is not JSON, the record is
+///   marked deleted or broken, there is no room.
+/// - `unsaved`: the open session cannot be written, so what has changed in it would be lost.
+///   The answer that asks for `force`, as `busy` does.
 /// - `stage_refused`: a stage cannot be added or changed, or is no longer there.
 #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
@@
     IndexRefused,
     StageRefused,
+    ChangeRefused,
+    Unsaved,
 }
--- PROG/src/protocol/files.rs
@@
 pub struct FileClose {
     pub file: FileId,
+    /// The `rev` of the pending changes that may be lost. Absent, or an older one, while
+    /// there are some: error `busy`.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub drop: Option<u64>,
 }

@@
 pub struct FileReload {
     pub file: FileId,
+    /// As in `file.close`.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub drop: Option<u64>,
     /// Absent: the kind stays.
     #[serde(default, rename = "as", skip_serializing_if = "Option::is_none")]
--- PROG/src/protocol/indexes.rs
@@
 pub struct IndexRebuild {
     pub file: FileId,
+    /// As in `file.close`.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub drop: Option<u64>,
 }

--- PROG/src/protocol/requests.rs
@@
     BulkPreview, BulkPreviewAnswer, ChangeAdd, ChangeAddAnswer, ChangeDiscard, ChangeList,
     ChangeListAnswer, ChangeRedo, ChangeRevert, ChangeUndo, ChangesExport, ChangesExportAnswer,
-    Export, ExportAnswer, Save, SaveAnswer, SaveAs,
+    ContainerFind, ContainerFindAnswer, Export, ExportAnswer, Save, SaveAnswer, SaveAs,
 };
 use super::common::Empty;
@@
     ChangesExport "changes.export" => ChangesExportAnswer;
     BulkPreview "bulk.preview" => BulkPreviewAnswer;
+    ContainerFind "container.find" => ContainerFindAnswer;
     Save "save" => SaveAnswer;
     SaveAs "save.as" => FileAnswer;
```

The codes of this phase:

| Code | When | What the page does |
|---|---|---|
| `change_refused` (new) | Not JSON, deleted, broken, in an object, one single value, no such change, no room | Shows the sentence |
| `exists` | A key gets a name that is there; Save as onto a file that is there | The sentence at the field; "`<name>` exists. Replace it?" |
| `saving` | Any step, close, reload or a second save while a save runs | "Wait until the save is done" |
| `counting` | A bulk change before the count is done | "Still counting" on the button |
| `busy` | Changes would be lost and `drop` does not say that this is known; Save of a file that has grown | Asks, then sends the request again with `drop` or `force` |
| `too_large` | A text above 1 MiB, a duplicate above 16 MiB, a record with more than 1,000,000 changed places | The sentence |
| `unsaved` (new) | The open session cannot be written, and it is to be left | Its own dialog; `force` |
| `changed` | Save or an edit after the file was changed in place | "The file changed since it was opened", Reload, Export pending changes |
| `no_space`, `cannot_replace`, `locked` | Save | The sentence, and Save as |
| `write_failed` | Save | The reason, "Your file is unchanged and your changes are still pending" |
| `read_only` | Every request of this phase that changes or saves | Never seen: no controls |

### Server (hooks written by s1; bodies by f1, f2, p, g1 and g2)

`files/pending.rs`:

```rust
//! The pending changes of an open file, shared by all tabs (design spec, section 10).
//!
//! A step reads the file, so it is prepared under [`FilePending::steps`] and without the
//! hub. What readers see changes under the hub, in one go with the count of each view and
//! with what the tabs are told. The order of the locks: `steps`, then the hub, then `now`.

#![allow(dead_code, reason = "packages f and g fill it in")]

use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container;
use bigjson_core::error::Error;
use bigjson_core::kind;
use bigjson_core::overlay::Laid;
use bigjson_core::overlay::changes::{Applied, Changes, Overlay, Place, Refused, Step};
use bigjson_text::{Text, editing};

use super::{File, Files, Hub, Track, convert, lock};
use crate::failure::Failure;
use crate::protocol::{ErrorCode, FileId};

/// How long a close waits before it looks again whether the step has ended.
pub(super) const STEP_PAUSE: Duration = Duration::from_millis(2);

/// What a file has of it.
pub(super) struct FilePending {
    /// Held while a step is prepared and taken in, and by a save while it begins. Never
    /// waited for under the hub.
    steps: Mutex<Changes>,
    /// Stops the step that is being prepared.
    preparing: Mutex<Option<Cancel>>,
    /// Changed only under the hub, except for `saving`: that is set under `steps`.
    now: Mutex<PendingNow>,
}

/// What readers see at one moment.
#[derive(Clone)]
pub(crate) struct PendingNow {
    pub overlay: Arc<Overlay>,
    /// The number of the change state. It goes on when the file is read again.
    pub rev: u64,
    pub count: u64,
    pub is_undoable: bool,
    pub is_redoable: bool,
    /// A save runs. This stops it.
    pub saving: Option<Cancel>,
}

impl FilePending {
    /// `rev` is that of the state of the file before, plus one.
    pub fn new(root: Arc<dyn Container>, kind: kind::FileKind, rev: u64) -> Self {
        let changes = Changes::new(root, kind);
        let overlay = changes.overlay();
        Self {
            steps: Mutex::new(changes),
            preparing: Mutex::default(),
            now: Mutex::new(PendingNow {
                overlay,
                rev,
                count: 0,
                is_undoable: false,
                is_redoable: false,
                saving: None,
            }),
        }
    }
}

/// As long as it is there, no step of the file is made.
pub(crate) struct NoStep<'a>(
    #[expect(dead_code, reason = "it is only held")] MutexGuard<'a, Changes>,
);

/// A step is being prepared. Whoever has to end it finds its `cancel` until this is dropped.
struct Preparing<'a>(&'a File);

impl<'a> Preparing<'a> {
    fn new(file: &'a File, cancel: &Cancel) -> Self {
        *lock(&file.pending.preparing) = Some(cancel.clone());
        Self(file)
    }
}

impl Drop for Preparing<'_> {
    fn drop(&mut self) {
        *lock(&self.0.pending.preparing) = None;
    }
}

/// A save runs until this is dropped, in whatever way it ends.
#[allow(dead_code, reason = "package g1 holds it")]
pub(super) struct Saving<'a>(&'a File);

impl Drop for Saving<'_> {
    fn drop(&mut self) {
        lock(&self.0.pending.now).saving = None;
    }
}

impl File {
    pub(crate) fn pending_now(&self) -> PendingNow {
        lock(&self.pending.now).clone()
    }

    /// Stops the step that is being prepared, before the file goes. A step takes the lock first
    /// and says afterwards how it is stopped, so whoever waits for it calls this again and
    /// again.
    pub(super) fn stop_step(&self) {
        if let Some(step) = &*lock(&self.pending.preparing) {
            step.cancel();
        }
    }

    /// Before the file goes, if the changes that are there may be lost: lets no step in as
    /// long as the result is held. Taken before the hub. Never waits. `None`: a step is being
    /// made.
    ///
    /// # Errors
    ///
    /// Those of [`may_be_dropped`](Self::may_be_dropped).
    pub(crate) fn last_step_now(
        &self,
        dropped: Option<u64>,
    ) -> Result<Option<NoStep<'_>>, Failure> {
        self.may_be_dropped(dropped)?;
        let steps = match self.pending.steps.try_lock() {
            Ok(steps) => steps,
            Err(TryLockError::Poisoned(steps)) => steps.into_inner(),
            Err(TryLockError::WouldBlock) => return Ok(None),
        };
        self.may_be_dropped(dropped)?;
        Ok(Some(NoStep(steps)))
    }

    /// Notes that a save runs, after the step that is being made. From then on every step is
    /// refused. Blocks. `stop` ends the save.
    ///
    /// # Errors
    ///
    /// `saving`: another one runs.
    #[allow(dead_code, reason = "package g1 calls it")]
    pub(super) fn begin_save(&self, stop: &Cancel) -> Result<(PendingNow, Saving<'_>), Failure> {
        let _steps = lock(&self.pending.steps);
        let mut now = lock(&self.pending.now);
        if now.saving.is_some() {
            return Err(saving());
        }
        let before = now.clone();
        now.saving = Some(stop.clone());
        Ok((before, Saving(self)))
    }

    /// For the last moment of a save, which refuses all steps itself.
    #[allow(dead_code, reason = "package g1 calls it")]
    pub(super) fn steps_of_save(&self) -> NoStep<'_> {
        NoStep(lock(&self.pending.steps))
    }

    /// This is the new state of an open file, which is not in the hub yet: its `rev` is
    /// above any that the pages have heard of the old one.
    pub(crate) fn goes_on_after(&self, before: &Self) {
        let rev = before.rev() + 1;
        let mut now = lock(&self.pending.now);
        now.rev = now.rev.max(rev);
    }

    /// The changes over a container of this file, and the `rev` that they belong to.
    pub(crate) fn laid(&self, track: &Arc<Track>) -> (Arc<dyn Laid>, u64) {
        let PendingNow { overlay, rev, .. } = self.pending_now();
        (overlay.over(&Self::place(track)), rev)
    }

    /// The container as the core names it.
    pub(crate) fn place(track: &Arc<Track>) -> Place {
        let path = convert::container_path(track.job().path());
        Place {
            // One that is open has a path that can be read.
            path: path.unwrap_or_default(),
            container: Arc::<Track>::clone(track),
        }
    }

    /// Whether the pending changes may be lost: there are none, or `rev` says that the user
    /// was asked about just these. [`last_step_now`](Self::last_step_now) asks it.
    ///
    /// # Errors
    ///
    /// `busy`; `saving` while a save runs.
    pub(crate) fn may_be_dropped(&self, rev: Option<u64>) -> Result<(), Failure> {
        let now = self.pending_now();
        if now.saving.is_some() {
            return Err(saving());
        }
        if now.count == 0 || rev == Some(now.rev) {
            return Ok(());
        }
        let text = editing::would_be_lost(now.count, self.name());
        Err(Failure::said(ErrorCode::Busy, text))
    }
}

impl Files {
    /// Makes a step of a file and brings all views on it up to date. `answer` is called in
    /// the same step, before the tabs are told. Blocks.
    ///
    /// # Errors
    ///
    /// Those of [`refused`]; `not_open`; `saving`; `changed` when the file is another one on
    /// the disk.
    pub(crate) fn change(
        &self,
        id: FileId,
        _step: impl FnOnce(&Arc<File>) -> Result<Step, Failure>,
        _answer: impl FnOnce(&Applied),
        cancel: &Cancel,
    ) -> Result<(), Failure> {
        let file = self.get(id)?;
        let _steps = lock(&file.pending.steps);
        if let Some(gate) = &self.hooks().step_gate {
            gate.wait(cancel);
        }
        let _preparing = Preparing::new(&file, cancel);
        // Before anything is read, and again under the hub.
        if file.pending_now().saving.is_some() {
            return Err(saving());
        }
        if file.is_known_changed() {
            return Err(Error::Changed.into());
        }
        if let Some(prepare) = &self.hooks().prepare {
            prepare(cancel);
        }
        if cancel.is_cancelled() {
            return Err(Error::Cancelled.into());
        }
        self.profile_again(&file);
        Err(Failure::not_yet())
    }

    /// The files that have pending changes, by name, for a question to the user.
    pub(crate) fn unsaved_names(&self) -> Vec<String> {
        unsaved_in(&self.hub())
    }
}

pub(super) fn unsaved_in(hub: &Hub) -> Vec<String> {
    let files = hub.files().iter();
    let unsaved = files.filter(|file| file.pending_now().count > 0);
    unsaved.map(|file| file.name().to_owned()).collect()
}

/// What to ask before all files are closed. `None`: nothing would be lost.
pub(super) fn question_for(hub: &Hub) -> Option<Text> {
    let names = unsaved_in(hub);
    let (first, others) = names.split_first()?;
    Some(match others.len() {
        0 => editing::discard_and_switch(first),
        others => editing::discard_all_and_switch(first, others as u64),
    })
}

/// While a save runs, no step is made.
pub(crate) fn saving() -> Failure {
    Failure::said(ErrorCode::Saving, editing::WAIT_FOR_SAVE.clone())
}

/// The code of each reason.
pub(crate) fn refused(refused: Refused) -> Failure {
    let code = match refused {
        Refused::File(error) => return error.into(),
        Refused::NameTaken => ErrorCode::Exists,
        Refused::NotJson(_)
        | Refused::IsDeleted
        | Refused::IsBroken
        | Refused::IsObject
        | Refused::IsOneValue
        | Refused::NoSuchChange
        | Refused::TooManyBulk
        | Refused::NoRoom => ErrorCode::ChangeRefused,
    };
    Failure::said(code, refused.text())
}
```

`files/save.rs`:

```rust
//! Save of an open file (design spec, section 11).

#![allow(dead_code, reason = "packages f2 and g1 fill it in")]

use std::sync::Arc;

use bigjson_core::cancel::Cancel;

use super::{File, Files};
use crate::failure::Failure;
use crate::protocol::{Anchor, FileId, RecordId};

/// What a view wants to have translated: the last `view.hint`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Hinted {
    pub anchor: Option<RecordId>,
    pub keep: Vec<RecordId>,
}

/// A file that was saved, with the anchors of each tab.
pub(crate) struct Saved {
    pub file: Arc<File>,
    /// By the number of the tab.
    pub anchors: Vec<(u64, Vec<Anchor>)>,
}

impl Files {
    /// Writes the file and puts the new one into its place, in one step with the answer and
    /// the events. `force`: also when it has grown since it was opened. Blocks for as long as it takes to write the file.
    ///
    /// # Errors
    ///
    /// `not_open`, `saving`, `busy`, and those of [`bigjson_core::save::save`]. Nothing has
    /// changed then.
    pub(crate) fn save_file(
        &self,
        id: FileId,
        _asker: u64,
        _force: bool,
        _answer: impl FnOnce(&Saved),
        _cancel: &Cancel,
    ) -> Result<(), Failure> {
        self.get(id)?;
        Err(Failure::not_yet())
    }

    /// Names of the files that are being saved now.
    pub(crate) fn saving_names(&self) -> Vec<String> {
        let hub = self.hub();
        let files = hub.files().iter();
        let saving = files.filter(|file| file.pending_now().saving.is_some());
        saving.map(|file| file.name().to_owned()).collect()
    }

    /// Stops all saves that can still be stopped. Their temporary files are gone when
    /// [`Work::saves_ended`](crate::server::work::Work) returns.
    pub(crate) fn stop_saves(&self) {
        let hub = self.hub();
        for file in hub.files() {
            if let Some(cancel) = file.pending_now().saving {
                cancel.cancel();
            }
        }
    }
}
```

`files/save_as.rs`:

```rust
//! Save as of an open file, and what may not be saved in its place (design spec, sections 11
//! and 14).

#![allow(dead_code, reason = "packages g1 and g2 fill it in")]

use std::path::Path;

use bigjson_core::cancel::Cancel;

use super::save::Saved;
use super::{File, Files};
use crate::failure::Failure;
use crate::protocol::FileId;

impl Files {
    /// Writes the file with its changes to another path, which then takes its place here. The
    /// old file is closed as it is. Blocks.
    ///
    /// # Errors
    ///
    /// Those of [`save_file`](Self::save_file) and `exists`.
    pub(crate) fn save_file_as(
        &self,
        id: FileId,
        _asker: u64,
        _target: (&Path, bool),
        _answer: impl FnOnce(&Saved),
        _cancel: &Cancel,
    ) -> Result<(), Failure> {
        self.get(id)?;
        Err(Failure::not_yet())
    }

    /// Why a file cannot be saved in its place whatever is on the disk: it is a copy that
    /// bigjson has made and will delete. The caller holds `in_one_step`.
    pub(super) fn no_place_to_save(&self, _file: &File) -> Option<Failure> {
        None
    }
}
```

The files of the handlers have one function for each request, all of this form until their owners fill them in. `session/changes.rs` (f1) has `add`, `undo`, `redo`, `discard`, `revert`, `list` and `find`; `session/bulk.rs` (p) has `preview` and `export`; `session/save.rs` (g1) has `save`; `session/save_as.rs` (g2) has `save_as`.

```rust
//! `save` (design spec, sections 11 and 12).

use super::requests::Context;
use crate::failure::Failure;
use crate::protocol::Save;

pub(super) async fn save(context: &Context, _request: Save) -> Result<(), Failure> {
    context.stub("save").await
}
```

```diff
--- PROG/src/files.rs
@@
 use passes::PassLinks;
+use pending::{NoStep, STEP_PAUSE};
 use restore::{InSession, Matched, Seat, Since, can_be_rebuilt, match_with_folder, not_cleared};
@@
+/// What has become of a try to do something while no step of a file is made. Without success
+/// it is given back.
+enum AtRest<T, F> {
+    Done(T),
+    /// A step is being made.
+    StepRuns(F),
+    /// The file was read again just now: another state of it is open.
+    OtherState(F),
+}
+
 /// A copy that was made for a file that is being opened. Deleted when it does not open.
@@
 pub(crate) mod indexes;
 mod passes;
+pub(crate) mod pending;
 mod profiles;
 mod restore;
+pub(crate) mod save;
+pub(crate) mod save_as;
 mod switch;
 mod track;
@@
     is_unkept: AtomicBool,
     indexes: FileIndexes,
+    pending: pending::FilePending,
     /// Only in a test that counts them.
     _handle: Option<FileHandle>,
@@
     /// What is kept of it is of no use: it is read in another way now.
     is_anew: bool,
+    /// Its first change state.
+    rev: u64,
+    /// One of the handles that a test counts. [`Files::read`] takes it.
+    handle: Option<FileHandle>,
 }

@@
             session: current.cloned().zip(place.map(|place| place.seat)),
             is_anew: is_known && kind.is_some() && kind != known_kind,
+            rev: 0,
+            handle: None,
         };
         // Before it is open: when this is stopped, nothing has changed.
@@
     /// `not_open`.
     pub fn close(&self, id: FileId) -> Result<(), Failure> {
-        let gone = self.take_out(id, || ())?;
+        let dropped = Some(self.get(id)?.rev());
+        let gone = self.take_out(id, dropped, || ())?;
         self.hub().tell_files();
         self.closed(gone);
@@
     /// # Errors
     ///
-    /// `not_open`.
-    pub(crate) fn take_out(&self, id: FileId, answer: impl FnOnce()) -> Result<hub::Gone, Failure> {
+    /// `not_open`, and those of [`File::may_be_dropped`]. Nothing has changed then.
+    pub(crate) fn take_out(
+        &self,
+        id: FileId,
+        dropped: Option<u64>,
+        answer: impl FnOnce(),
+    ) -> Result<hub::Gone, Failure> {
-        let _step = self.in_one_step();
+        self.at_rest(id, dropped, |file, no_step| {
+            self.take_out_now(file, no_step, answer)
+        })
+    }
+
+    /// The same on a thread that must not wait. `None`: a step of the file is being made, and
+    /// nothing has changed.
+    ///
+    /// # Errors
+    ///
+    /// Those of [`take_out`](Self::take_out).
+    pub(crate) fn try_to_take_out(
+        &self,
+        id: FileId,
+        dropped: Option<u64>,
+        answer: impl FnOnce(),
+    ) -> Result<Option<hub::Gone>, Failure> {
+        let _step = self.in_one_step();
+        let mut act = |file: &File, no_step: &NoStep<'_>| self.take_out_now(file, no_step, answer);
+        loop {
+            match self.if_at_rest(&*self.get(id)?, dropped, act)? {
+                AtRest::Done(gone) => return Ok(Some(gone)),
+                AtRest::StepRuns(_) => return Ok(None),
+                AtRest::OtherState(again) => act = again,
+            }
+        }
+    }
+
+    /// Does something with an open file while no step of it is made, and stops the one that
+    /// is being made. `act` is called in one step with the session.
+    ///
+    /// Blocks, but holds nothing while it waits: whoever wants to change the session would
+    /// wait for the step, too, and everybody else for them.
+    fn at_rest<T>(
+        &self,
+        id: FileId,
+        dropped: Option<u64>,
+        mut act: impl FnOnce(&File, &NoStep<'_>) -> Result<T, Failure>,
+    ) -> Result<T, Failure> {
+        loop {
+            {
+                let _step = self.in_one_step();
+                let file = self.get(id)?;
+                match self.if_at_rest(&file, dropped, act)? {
+                    AtRest::Done(done) => return Ok(done),
+                    AtRest::OtherState(again) => {
+                        act = again;
+                        continue;
+                    }
+                    AtRest::StepRuns(again) => act = again,
+                }
+                file.stop_step();
+            }
+            thread::sleep(STEP_PAUSE);
+        }
+    }
+
+    /// One try of [`at_rest`](Self::at_rest) with the state that was open a moment ago. Never
+    /// waits for a step.
+    fn if_at_rest<T, F>(
+        &self,
+        file: &File,
+        dropped: Option<u64>,
+        act: F,
+    ) -> Result<AtRest<T, F>, Failure>
+    where
+        F: FnOnce(&File, &NoStep<'_>) -> Result<T, Failure>,
+    {
+        let Some(no_step) = file.last_step_now(dropped)? else {
+            return Ok(AtRest::StepRuns(act));
+        };
+        if !self.is_open_state(file) {
+            return Ok(AtRest::OtherState(act));
+        }
+        act(file, &no_step).map(AtRest::Done)
+    }
+
+    /// Whether this state of a file is the one that is open. Another tab can have had it read
+    /// again while somebody waited for its steps, and the new state has changes of its own.
+    /// As long as its steps are held, it stays the one.
+    fn is_open_state(&self, file: &File) -> bool {
+        let now = self.get(file.id());
+        now.is_ok_and(|now| std::ptr::eq(&*now, file))
+    }
+
+    /// Until the file is gone, no step comes between the question and its loss.
+    fn take_out_now(
+        &self,
+        file: &File,
+        _no_step: &NoStep<'_>,
+        answer: impl FnOnce(),
+    ) -> Result<hub::Gone, Failure> {
+        let id = file.id();
         // Before the answer: whoever hears it can rely on it.
-        self.forget(&*self.get(id)?);
+        self.forget(file);
         let mut hub = self.hub();
         let gone = hub.remove_file(id)?;
@@
         loop {
             let read = self.read_again(id, kind, &Cancel::new())?;
-            if self.put_back(&read, kind, |_| ())? {
+            let dropped = Some(self.get(id)?.rev());
+            if self.put_back(&read, kind, dropped, |_| ())? {
                 return Ok(read.file);
             }
@@
     /// # Errors
     ///
-    /// `not_open`.
+    /// `not_open`, and those of [`File::may_be_dropped`]. Nothing has changed then.
     pub(crate) fn put_back(
         &self,
         read: &ReadAgain,
         kind: Option<FileKind>,
+        dropped: Option<u64>,
         answer: impl FnOnce(&File),
     ) -> Result<bool, Failure> {
@@
-        let file = &read.file;
-        let gone = {
-            let _step = self.in_one_step();
+        let gone = self.at_rest(read.file.id, dropped, |before, no_step| {
+            self.replace(read, kind, (before, no_step), answer)
+        })?;
+        let Some(gone) = gone else {
+            return Ok(false);
+        };
+        let file = &read.file;
@@
         self.start_again(file);
         Ok(true)
     }

+    /// The part of [`put_back`](Self::put_back) that nobody may come between. `None`: a
+    /// session was made meanwhile. What stood in the block of `put_back` goes on here.
+    fn replace(
+        &self,
+        read: &ReadAgain,
+        kind: Option<FileKind>,
+        (before, _no_step): (&File, &NoStep<'_>),
+        answer: impl FnOnce(&File),
+    ) -> Result<Option<hub::Gone>, Failure> {
+        let file = &read.file;
+        let session = read.session.as_ref();
             // Until the state has the lists where they are now, too.
@@
-                return Ok(false);
+                return Ok(None);
             }
+            file.goes_on_after(before);
             let gone = hub.replace_file(Arc::clone(file))?;
             if read.is_other_kind {
@@
-            gone
-        };
+        Ok(Some(gone))
+    }
@@
             session: session.cloned().zip(seat),
             is_anew: is_rebuild || kind != old.kind,
+            // Until it is put back, the old state can go on.
+            rev: old.rev() + 1,
+            handle: None,
         };
         let (file, since) = self.read(reading, cancel)?;
@@
             session,
             is_anew,
+            rev,
         } = reading;
         let is_detected = kind.is_none();
@@
         };
         let progress = container.progress();
+        let root = Arc::clone(&container);
         let file = Arc::new_cyclic(|file| File {
             id,
@@
             is_unkept: AtomicBool::new(is_unkept),
             indexes: FileIndexes::default(),
+            pending: pending::FilePending::new(root, kind, rev),
             _handle: handle,
             files: Arc::downgrade(&self.shared),
@@
     }

-    /// The number of the latest change state. 0 in phase 1.
+    /// The number of the latest change state. It never goes down for one [`FileId`].
     #[must_use]
     pub fn rev(&self) -> u64 {
-        0
+        self.pending_now().rev
     }

@@
             kind: self.kind,
             size,
-            pending: 0,
+            pending: self.pending_now().count,
             records,
             input: self
--- PROG/src/files/switch.rs
@@
     fn reason_in(&self, hub: &Hub) -> Option<Failure> {
         let busy = |text: &str| Some(Failure::new(ErrorCode::Busy, text));
+        if let Some(question) = super::pending::question_for(hub) {
+            return Some(Failure::said(ErrorCode::Busy, question));
+        }
         if hub.has_export() {
             return busy("An export is running. Stop it and switch?");
--- PROG/src/files/restore.rs
@@
             )),
             is_anew: false,
+            rev: 0,
+            handle: None,
         };
         match self.read(reading, current.stopping()) {
--- PROG/src/files/profiles.rs
@@
 }

+impl Files {
+    /// A bulk change of this file came or went, or it was saved: its profiles are taken again
+    /// from the records as they look now. Called without a lock. Does not block.
+    pub(crate) fn profile_again(&self, _file: &Arc<super::File>) {
+        let _ = self.passes();
+    }
+}
+
 #[cfg(test)]
 mod tests {
--- PROG/src/files/hub.rs
@@
 use std::collections::HashMap;
 use std::path::Path;
-use std::sync::Arc;
 use std::sync::atomic::{AtomicU64, Ordering};
+use std::sync::{Arc, Mutex};

+use bigjson_core::overlay::changes::Applied;
+
+use super::save::Hinted;
 use super::{File, Track, lock, not_open};
 use crate::failure::Failure;
@@
     /// `None` when it shows all records.
     pub filter: Option<Filter>,
+    /// The last `view.hint`, for the next save. It goes with the view.
+    pub hinted: Mutex<Hinted>,
 }

@@
     }

+    /// A step was made: each view of the file gets its pass for the new `rev`. The caller has
+    /// put the new state into the file, and tells the tabs afterwards.
+    #[allow(dead_code, reason = "package f1 calls it")]
+    pub(super) fn follow_change(&mut self, _file: &Arc<File>, _applied: &Applied) {
+        let _ = self.views.len();
+    }
+
+    /// The same after a save: the bytes of the old state are still there, so its exports go
+    /// on to their end.
+    #[allow(dead_code, reason = "package g1 calls it")]
+    pub fn replace_saved(&mut self, new: Arc<File>) -> Result<Gone, Failure> {
+        self.replace_file(new)
+    }
+
     fn end_file(&mut self, file: Arc<File>, is_read_again: bool) -> Gone {
         file.close();
--- PROG/src/files/watch.rs
@@

 impl File {
+    /// Whether it was changed in its place, as far as was noticed: the open handle does not
+    /// read the bytes any more for which the changes were made. Not so when it is gone or
+    /// another file has its name.
+    pub(super) fn is_known_changed(&self) -> bool {
+        lock(&self.disk).told == Some((FileChange::Changed, false))
+    }
+
     /// `file.changed` for a file that is no longer the one that was opened. The
     /// caller holds the hub.
--- PROG/src/server/testing.rs
@@
 use bigjson_core::error::Error;
 use bigjson_core::profile::Profile;
+use bigjson_core::save::SaveWatch;
 use tokio::sync::watch;

@@
 pub type BeforeRequest = dyn Fn(&str) + Send + Sync;

+/// Called while a step is prepared, with what stops it.
+pub type Prepare = dyn Fn(&Cancel) + Send + Sync;
+
+/// Called with the name of a request, with what stops it, and with what lets the next request
+/// of its file begin. When it returns, the request is answered: with `cancelled` when it was
+/// stopped.
+pub type Stub = dyn Fn(&str, &Cancel, &dyn Fn()) + Send + Sync;
+
 /// Stands in for `bigjson_core::profile::profile`.
 pub type MakeProfile = dyn Fn(&dyn Container, &Cancel) -> Result<Profile, Error> + Send + Sync;
@@
     /// So many bytes all indexes on fields may take together.
     pub field_indexes_max: Option<u64>,
+    /// A step of changes has the lock of its file, and nobody can stop it before this gate is
+    /// open.
+    pub step_gate: Option<Gate>,
+    /// Called while a step is prepared, with what stops it.
+    pub prepare: Option<Arc<Prepare>>,
+    /// In the place of a request whose handler is not written yet. It goes with the last of
+    /// them.
+    pub stub: Option<Arc<Stub>>,
+    /// So many bytes the pending changes of all files may take together.
+    pub pending_max: Option<u64>,
+    /// Sees each step of a save.
+    pub save_watch: Option<Arc<dyn SaveWatch>>,
 }

--- PROG/src/session/tab.rs
@@
     load: watch::Sender<Load>,
     calls: Mutex<Calls>,
+    asked: Mutex<Vec<(FileId, u64)>>,
     /// One for each [`Kind`].
     turns: [Arc<Semaphore>; 5],
@@
     /// The `id` that the page gave it.
     id: u64,
-    /// What `cancel` can stop.
-    is_stoppable: bool,
+    stops: Stops,
     /// What it ends with, apart from its tab.
     holder: Mutex<Option<Holder>>,
@@
 }

+/// What `cancel` and the end of its tab do to a request.
+#[derive(Clone, Copy, Debug, PartialEq, Eq)]
+pub(crate) enum Stops {
+    /// `cancel` does nothing.
+    Never,
+    /// It is answered with `cancelled`, and its work is dropped.
+    AtOnce,
+    /// Its work is told, and gives the one answer: it knows what was done already.
+    WhenItCan,
+    /// The same, but the end of the tab does not stop it: a save goes on when the page is
+    /// loaded again.
+    WhenItCanAndOnlyIfTold,
+}
+
 /// Something without which a request makes no sense.
 #[derive(Clone, Copy, Debug, PartialEq, Eq)]
@@
             load: watch::Sender::new(Load::default()),
             calls: Mutex::default(),
+            asked: Mutex::default(),
             turns: std::array::from_fn(|_| Arc::new(Semaphore::new(WORKING_MAX))),
         }
@@

     /// Notes a request. `None` when there are too many: it was answered then.
-    pub fn begin(&self, id: u64, is_stoppable: bool) -> Option<Arc<Call>> {
+    pub fn begin(&self, id: u64, stops: Stops) -> Option<Arc<Call>> {
         let mut calls = lock(&self.calls);
         if calls.open.len() >= OPEN_MAX {
@@
             serial: calls.last,
             id,
-            is_stoppable,
+            stops,
             holder: Mutex::new(None),
             cancel: Cancel::new(),
@@
     pub fn stop(&self, id: u64) -> bool {
         let failure = Failure::new(ErrorCode::Cancelled, "This was cancelled");
-        self.stop_all(&failure, |call| call.is_stoppable && call.id == id)
+        let calls: Vec<Arc<Call>> = lock(&self.calls).open.values().cloned().collect();
+        let mut is_told = false;
+        for call in calls.iter().filter(|call| call.id == id) {
+            if matches!(call.stops, Stops::WhenItCan | Stops::WhenItCanAndOnlyIfTold) {
+                call.cancel.cancel();
+                is_told = true;
+            }
+        }
+        let ends = |call: &Call| call.stops == Stops::AtOnce && call.id == id;
+        self.stop_all(&failure, ends) || is_told
     }

@@
     }

+    /// The server has asked this tab whether the changes of these files may be lost.
+    #[allow(dead_code, reason = "package q calls it")]
+    pub fn was_asked(&self, files: Vec<(FileId, u64)>) {
+        *lock(&self.asked) = files;
+    }
+
+    /// Whether this tab was asked about these changes of a file, and no newer ones. `force`
+    /// says yes to that question and to no other.
+    #[allow(dead_code, reason = "package q calls it")]
+    pub fn knows_of(&self, file: FileId, rev: u64) -> bool {
+        lock(&self.asked).contains(&(file, rev))
+    }
+
     /// Ends the exports as `cancel` does.
     pub fn stop_exports(&self) {
@@
         let mut is_any = false;
         for call in calls {
-            call.cancel.cancel();
+            // In this order: work that sees its `cancel` would answer first.
             is_any |= self.fail(&call, failure);
+            call.cancel.cancel();
         }
         is_any
@@
         }
         self.news.notify_one();
-        self.stop_all(&not_open("tab"), |_| true);
+        let goes_on = Stops::WhenItCanAndOnlyIfTold;
+        self.stop_all(&not_open("tab"), |call| call.stops != goes_on);
         // Whoever waits for room finds out that its request has ended.
         self.load.send_modify(|load| load.unsent_bytes = 0);
@@
     fn a_request_ends_once() {
         let tab = Tab::new(1);
-        let call = tab.begin(7, true).expect("there is room");
+        let call = tab.begin(7, Stops::AtOnce).expect("there is room");
         assert!(tab.answer_in_part(&call, &serde_json::json!({ "part": 1 })));
         tab.stop(7);
--- PROG/src/session/filter.rs
@@
 use bigjson_core::error::Error;
 use bigjson_core::limits::PROGRESS_EVENTS_PER_SECOND;
+use bigjson_core::overlay::changes::Step;
 use bigjson_core::pass::{Answered, Candidate, Count, Filtered, News, RecordTest, Search, Verdict};
 use tokio::sync::watch;
@@
 use crate::files::indexes::Reader;
 use crate::files::{Files, InUse, Track, View, is_walking, lock, not_open};
+use crate::protocol::BulkAction;
 use crate::protocol::{ErrorCode, ErrorReport, Highlight, ServerEvent, ViewCount, ViewId};
 use crate::server::work::Work;
@@
 }

+/// A bulk change of what a view counts now: its frozen set, the action, and as the label the
+/// `where` of the view as JSON. Called while no other step can be made. Blocks.
+///
+/// # Errors
+///
+/// `counting`; `change_refused` for a view of all records or an action that cannot be read.
+#[allow(dead_code, reason = "package f1 calls it")]
+pub(super) fn bulk_step(
+    _view: &View,
+    _action: &BulkAction,
+    _cancel: &Cancel,
+) -> Result<Step, Failure> {
+    Err(Failure::not_yet())
+}
+
 #[cfg(test)]
 mod tests {
@@
         fn call(&self) -> Arc<Call> {
             self.requests.set(self.requests.get() + 1);
-            let call = self.tab.begin(self.requests.get(), true);
+            let call = self
+                .tab
+                .begin(self.requests.get(), crate::session::tab::Stops::AtOnce);
             call.expect("there is room")
         }
@@
                 track,
                 filter: Some(filter),
+                hinted: std::sync::Mutex::default(),
             }
         }
--- PROG/src/session/indexes.rs
@@
 pub(super) async fn rebuild(context: &Context, request: IndexRebuild) -> Result<(), Failure> {
+    context.begin_anew(request.file, request.drop)?;
     let _turn = context.tab.turn(Kind::Open).await;
-    let files = &context.app.files;
-    {
-        let hub = files.hub();
-        hub.file(request.file)?;
-        // One that is closed need not be read again.
-        context.call.end_with(Holder::AnyStateOf(request.file));
-    }
+    // Once more, just before the indexes are deleted: when this is refused, nothing has
+    // changed.
+    let file = context.app.files.get(request.file)?;
+    file.may_be_dropped(request.drop)?;
+    drop(file);
     loop {
@@
-        let answer = |_: &File| {
-            context.answer(&Empty {});
-        };
-        if files.put_back(&read, None, answer)? {
+        let how = (None, request.drop);
+        if context.put_back(read, how, |_| Empty {}).await? {
             return Ok(());
         }
--- PROG/src/session.rs
@@

 mod analyze;
+mod bulk;
 pub(crate) mod chain;
+mod changes;
 mod export;
 pub(crate) mod filter;
@@
 mod records;
 mod requests;
+mod save;
+mod save_as;
 pub(crate) mod saved;
 mod stages;
--- PROG/src/session/requests.rs
@@
 //! can be stopped is dropped then.

+use std::collections::HashMap;
 use std::panic::AssertUnwindSafe;
 use std::path::Path;
-use std::sync::Arc;
 use std::sync::atomic::Ordering;
+use std::sync::{Arc, Mutex};

 use axum::extract::ws::Utf8Bytes;
@@
 use futures_util::FutureExt;
 use serde::Serialize;
+use tokio::sync::oneshot::error::TryRecvError;
 use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};

@@
 use super::filter::{self, CompiledFilter, Filter};
 use super::message::{self, LARGE_BYTES, Received, bad_request};
-use super::tab::{Call, Holder, Kind, Tab};
-use super::{analyze, export, indexes, query, records, saved, stages, storage, switch, windows};
+use super::tab::{Call, Holder, Kind, Stops, Tab};
+use super::{
+    analyze, bulk, changes, export, indexes, query, records, save, save_as, saved, stages, storage,
+    switch, windows,
+};
 use crate::browse::shown_path;
 use crate::failure::Failure;
 use crate::files::conditions::List;
 use crate::files::convert::record_offset;
-use crate::files::{Ended, File, Histories, Hub, ReadAgain, Track, View};
+use crate::files::{Ended, File, Files, Histories, Hub, ReadAgain, Track, View, lock};
 use crate::protocol::{
     ClientRequest, ContainerPath, Empty, ErrorCode, FileAnswer, FileClose, FileId, FileOpen,
@@
     /// off one after the other, because the newest value has to win.
     last_prefs: Option<oneshot::Receiver<()>>,
+    /// The same for what changes, saves or closes a file, for each file.
+    last_steps: HashMap<FileId, oneshot::Receiver<()>>,
 }

@@
             intake: Arc::new(Semaphore::new(INTAKE_BYTES)),
             last_prefs: None,
+            last_steps: HashMap::new(),
         }
     }
@@
             filter::stop_counts(&self.app.files, &self.tab, cancel.target);
         }
-        let is_stoppable = matches!(
-            request,
-            ClientRequest::ViewWindow(_)
-                | ClientRequest::ViewOpen(_)
-                | ClientRequest::RecordGet(_)
-                | ClientRequest::ProfileGet(_)
-                | ClientRequest::Export(_)
-                | ClientRequest::ExportPreview(_)
-        );
-        let Some(call) = self.tab.begin(id, is_stoppable) else {
+        let stops = stops(&request);
+        let Some(call) = self.tab.begin(id, stops) else {
             return;
         };
@@
             done = Some(sender);
         }
+        if let Some(file) = in_order(&request) {
+            let (sender, receiver) = oneshot::channel::<()>();
+            // Of a file that has none at work any more, nothing is kept.
+            self.last_steps
+                .retain(|_, last| matches!(last.try_recv(), Err(TryRecvError::Empty)));
+            before = self.last_steps.insert(file, receiver);
+            done = Some(sender);
+        }
+        let done = Arc::new(Mutex::new(done));
         let context = Context {
+            turn: done,
             app: Arc::clone(&self.app),
             tab: Arc::clone(&self.tab),
@@
         };
         tokio::spawn(async move {
-            // Until the request has ended.
-            let _done = done;
             let work = async {
                 if let Some(before) = before {
@@
             };
             let work = AssertUnwindSafe(work).catch_unwind();
-            let outcome = if is_stoppable {
+            let outcome = if stops == Stops::AtOnce {
                 tokio::select! {
                     outcome = work => outcome,
@@
     /// Of a `session.save`: which one it is.
     pub number: u64,
+    /// The next request that has to wait for this one begins when it is dropped.
+    turn: Arc<Mutex<Option<oneshot::Sender<()>>>>,
+}
+
+/// How a request ends before its time.
+fn stops(request: &ClientRequest) -> Stops {
+    match request {
+        ClientRequest::ViewWindow(_)
+        | ClientRequest::ViewOpen(_)
+        | ClientRequest::RecordGet(_)
+        | ClientRequest::ProfileGet(_)
+        | ClientRequest::Export(_)
+        | ClientRequest::ExportPreview(_) => Stops::AtOnce,
+        ClientRequest::ChangeAdd(_)
+        | ClientRequest::ChangeUndo(_)
+        | ClientRequest::ChangeRedo(_)
+        | ClientRequest::ChangeRevert(_)
+        | ClientRequest::ChangeDiscard(_) => Stops::WhenItCan,
+        ClientRequest::Save(_) | ClientRequest::SaveAs(_) => Stops::WhenItCanAndOnlyIfTold,
+        _ => Stops::Never,
+    }
+}
+
+/// The file whose requests of this kind are worked off in the order in which they came.
+/// Each has done or refused its work before the next one begins; a save lets it begin when
+/// it has noted that it runs, so that the next one hears `saving`.
+fn in_order(request: &ClientRequest) -> Option<FileId> {
+    match request {
+        ClientRequest::ChangeAdd(request) => Some(request.file),
+        ClientRequest::ChangeUndo(request) => Some(request.file),
+        ClientRequest::ChangeRedo(request) => Some(request.file),
+        ClientRequest::ChangeRevert(request) => Some(request.file),
+        ClientRequest::ChangeDiscard(request) => Some(request.file),
+        ClientRequest::Save(request) => Some(request.file),
+        ClientRequest::SaveAs(request) => Some(request.file),
+        ClientRequest::FileClose(request) => Some(request.file),
+        ClientRequest::FileReload(request) => Some(request.file),
+        ClientRequest::IndexRebuild(request) => Some(request.file),
+        _ => None,
+    }
 }

 impl Context {
+    /// Lets the next request of this file begin. A save calls it once it is noted.
+    pub fn next_may_begin(&self) {
+        drop(lock(&self.turn).take());
+    }
+
+    /// Until a handler is written: `internal`, or what a test does in its place.
+    pub async fn stub(&self, op: &'static str) -> Result<(), Failure> {
+        let Some(stub) = self.app.hooks.stub.clone() else {
+            return Err(Failure::not_yet());
+        };
+        let (cancel, turn) = (self.call.cancel.clone(), Arc::clone(&self.turn));
+        apart(move || stub(op, &cancel, &|| drop(lock(&turn).take()))).await;
+        if self.call.cancel.is_cancelled() {
+            return Err(bigjson_core::error::Error::Cancelled.into());
+        }
+        self.answer(&Empty {});
+        Ok(())
+    }
+
     /// Answers the request, or gives the reason why it cannot be answered.
     /// `charge` is given back when the message is no longer needed.
@@
             ClientRequest::FsLocate(request) => self.locate(request).await,
             ClientRequest::FileOpen(request) => self.open(request).await,
-            ClientRequest::FileClose(request) => self.close(&request),
+            ClientRequest::FileClose(request) => self.close(request).await,
             ClientRequest::FileReload(request) => self.reload(request).await,
             ClientRequest::ViewOpen(request) => self.open_view(request).await,
@@
             ClientRequest::StagesChange(request) => stages::change(self, request).await,
             ClientRequest::StagesText(request) => stages::text(self, request).await,
+            ClientRequest::ChangeAdd(request) => changes::add(self, request).await,
+            ClientRequest::ChangeUndo(request) => changes::undo(self, request).await,
+            ClientRequest::ChangeRedo(request) => changes::redo(self, request).await,
+            ClientRequest::ChangeDiscard(request) => changes::discard(self, request).await,
+            ClientRequest::ChangeRevert(request) => changes::revert(self, request).await,
+            ClientRequest::ChangeList(request) => changes::list(self, request).await,
+            ClientRequest::BulkPreview(request) => bulk::preview(self, request).await,
+            ClientRequest::ContainerFind(request) => changes::find(self, request).await,
+            ClientRequest::ChangesExport(request) => bulk::export(self, request).await,
+            ClientRequest::Save(request) => save::save(self, request).await,
+            ClientRequest::SaveAs(request) => save_as::save_as(self, request).await,
             // Done when it was read.
             ClientRequest::Cancel(_) => {
@@
     }

-    fn close(&self, request: &FileClose) -> Result<(), Failure> {
+    /// Hundreds of files are closed at once, so this does not wait for a thread. Only when a
+    /// step of the file is being made does it go on where it may wait for that.
+    async fn close(&self, request: FileClose) -> Result<(), Failure> {
+        let (id, dropped) = (request.file, request.drop);
+        let closed = |files: &Files, gone| {
+            files.tell_files_soon();
+            files.closed(gone);
+        };
         let files = &self.app.files;
-        let gone = files.take_out(request.file, || {
+        let answer = || {
             self.answer(&Empty {});
-        })?;
-        files.tell_files_soon();
-        files.closed(gone);
-        Ok(())
+        };
+        if let Some(gone) = files.try_to_take_out(id, dropped, answer)? {
+            closed(files, gone);
+            return Ok(());
+        }
+        let app = Arc::clone(&self.app);
+        let (tab, call) = (Arc::clone(&self.tab), Arc::clone(&self.call));
+        let work = tokio::task::spawn_blocking(move || {
+            let gone = app.files.take_out(id, dropped, || {
+                tab.answer(&call, &Empty {});
+            })?;
+            closed(&app.files, gone);
+            Ok(())
+        });
+        work.await.unwrap_or_else(|_| Err(internal()))
     }

@@
     async fn reload(&self, request: FileReload) -> Result<(), Failure> {
+        self.begin_anew(request.file, request.drop)?;
         let _turn = self.tab.turn(Kind::Open).await;
-        {
-            let hub = self.app.files.hub();
-            hub.file(request.file)?;
-            // One that is closed need not be read again.
-            self.call.end_with(Holder::AnyStateOf(request.file));
-        }
-        let files = &self.app.files;
         loop {
@@
-            let answer = |file: &File| {
-                let file = file.info();
-                self.answer(&FileAnswer { file });
-            };
-            if files.put_back(&read, request.kind, answer)? {
+            let answer = |file: &File| FileAnswer { file: file.info() };
+            let how = (request.kind, request.drop);
+            if self.put_back(read, how, answer).await? {
                 return Ok(());
             }
         }
     }

+    /// For what reads a file again. Asked before it is read: that can take long, and would be
+    /// for nothing. From then on a close of the file ends the request, also one of the same
+    /// tab, which therefore need not wait for it. [`put_back`](Self::put_back) asks again.
+    pub fn begin_anew(&self, file: FileId, dropped: Option<u64>) -> Result<(), Failure> {
+        {
+            let hub = self.app.files.hub();
+            hub.file(file)?.may_be_dropped(dropped)?;
+            self.call.end_with(Holder::AnyStateOf(file));
+        }
+        self.next_may_begin();
+        Ok(())
+    }
+
+    /// [`Files::put_back`] on a thread that may wait: a step of the file can be at work.
+    /// The answer is that of this request.
+    pub async fn put_back<T: Serialize>(
+        &self,
+        read: ReadAgain,
+        (kind, dropped): (Option<FileKind>, Option<u64>),
+        answer: impl FnOnce(&File) -> T + Send + 'static,
+    ) -> Result<bool, Failure> {
+        let app = Arc::clone(&self.app);
+        let (tab, call) = (Arc::clone(&self.tab), Arc::clone(&self.call));
+        let work = tokio::task::spawn_blocking(move || {
+            app.files.put_back(&read, kind, dropped, |file| {
+                tab.answer(&call, &answer(file));
+            })
+        });
+        work.await.unwrap_or_else(|_| Err(internal()))
+    }
+
@@
                 track: Arc::clone(&track),
                 filter,
+                hinted: Mutex::default(),
             };
             show(&mut hub, &self.tab, &self.call, view)
@@
         let files = &self.app.files;
         let view = files.hub().view(&self.tab, request.view)?;
+        let keep = request.keep.as_ref();
+        if keep.is_some_and(|keep| keep.len() > KEPT_IDS_MAX) {
+            return Err(bad_request("`keep` has too many ids"));
+        }
+        {
+            let mut hinted = lock(&view.hinted);
+            hinted.anchor.clone_from(&request.anchor);
+            if let Some(keep) = keep {
+                hinted.keep.clone_from(keep);
+            }
+        }
         if let Some(offset) = request.anchor.as_ref().and_then(record_offset) {
             view.track.focus(offset);
--- PROG/src/failure.rs
@@
         ErrorCode::NoSpace => protocol::ErrorCode::NoSpace,
         ErrorCode::WriteFailed => protocol::ErrorCode::WriteFailed,
+        ErrorCode::CannotReplace => protocol::ErrorCode::CannotReplace,
+        ErrorCode::Locked => protocol::ErrorCode::Locked,
         ErrorCode::IndexRefused => protocol::ErrorCode::IndexRefused,
         ErrorCode::Internal => protocol::ErrorCode::Internal,
--- PROG/src/export.rs
@@
                 let work = Ordered {
                     container: &container,
+                    laid: &bigjson_core::overlay::untouched(),
                     choice,
                     maker: &**maker,
```

s1 also cuts `Files::read` in two, without a change of behaviour: the first half takes the handle that a test counts and opens the file, the second one, `Files::file_of(reading, source, counted: Option<Counted>, cancel) -> Result<(Arc<File>, Since), Failure>`, makes the `File` of an open `SourceFile`; it takes no handle. `Reading` also has `rev` and `handle`. g1 builds the saved file with the second.

### TypeScript (hooks written by s2; bodies by the owners)

`changes.ts` (w):

```ts
// The pending changes of the open files as this tab knows them, and what the user can do
// with them. The server has them; all tabs share them.
import type { Client, RequestError } from './client.ts';
import type { FileTab, LineRef, Place, TabFile, TabPlace } from './files.ts';
import type {
  BulkAction,
  BulkPreviewAnswer,
  Change,
  ChangeEntry,
  ChangesUpdated,
  ContainerPath,
  FileId,
  RecordId,
  Anchor as SavedAnchor,
  SaveProgress,
  ValuePath,
} from './protocol/index.ts';

/** What is known of the pending changes of a file. */
export interface Pending {
  readonly count: number;
  /** The newest change state that this tab has heard of. */
  readonly rev: number;
  readonly undoable: boolean;
  readonly redoable: boolean;
  /** `null`: they were not asked for since the last change. Oldest first. */
  readonly entries: readonly ChangeEntry[] | null;
  /** So many older ones are not in `entries`. */
  readonly older: number;
  /** From 0 to 1 while a save runs. */
  readonly saving: number | null;
}

export const NOTHING_PENDING: Pending = {
  ...{ count: 0, rev: 0, undoable: false, redoable: false, entries: null, older: 0, saving: null },
};

/** What is being written in place of a record, or as a new one. */
export interface Editor {
  /** The record, or the one that the new one will follow; `null`: before the first. */
  readonly id: RecordId | null;
  readonly isNew: boolean;
  /** The draft. It lives here, because rows come and go. */
  text: string;
}

/** What the actions need of the session. `Session` makes one; nobody else does. */
export interface ChangeHost {
  readonly client: Client;
  readonly active: TabFile | null;
  readonly place: TabPlace | null;
  fileOf(id: FileId): TabFile | null;
  /**
   * Records are other ones now: `touched` of them, or `null` for any. What the caches of the
   * file hold of an older `rev` is asked for again; `pin` keeps its place on the screen.
   */
  refresh(file: TabFile, rev: number, touched: readonly RecordId[] | null, pin?: LineRef): void;
  /** The file was saved: its places have new ids. The views are gone. */
  moveTo(file: TabFile, anchors: readonly SavedAnchor[]): void;
  /** Topic `changes`: the pending changes, the editor, a save. */
  changed(file: TabFile): void;
  tell(message: string): void;
}

/** What the page can do with changes. None of these rejects, unless it says so. */
export class Changes {
  readonly #host: ChangeHost;

  constructor(host: ChangeHost) {
    this.#host = host;
  }

  /** `changes.updated`. */
  take(_event: ChangesUpdated): void {}

  /** `save.progress`. */
  progress(_event: SaveProgress): void {}

  /** Asks what is pending, when a file is shown whose changes this tab has not heard of. */
  async load(_file: TabFile): Promise<void> {}

  /** Whether the record can be edited now. Tells the reason when not. */
  mayEdit(_id: RecordId): boolean {
    return this.#host.place !== null && false;
  }

  /**
   * Adds a change to a record of the container on the screen. `pin` keeps its place. Resolves
   * with the id of a new record, `''` for any other change, and `null` when it was refused.
   */
  async add(_change: Change, _pin?: LineRef): Promise<RecordId | null> {
    return null;
  }

  /** A bulk change of what the view on the screen counts. Rejects with a `RequestError`, for the dialog. */
  async addBulk(_place: Place, _action: BulkAction): Promise<void> {}

  /** Rejects with a `RequestError`. A newer one makes this one end with `cancelled`. */
  preview(_place: Place, _action: BulkAction): Promise<BulkPreviewAnswer> {
    return Promise.reject(new Error('not yet') as RequestError);
  }

  async undo(): Promise<void> {}
  async redo(): Promise<void> {}
  async discard(): Promise<void> {}
  async revert(_seq: number): Promise<void> {}
  /** Takes back what has deleted a record: its own change, or tells that it was a bulk one. */
  async restore(_id: RecordId): Promise<void> {}

  /** Fills `Pending.entries`, with `more` by the ones before those that are there. */
  async list(_file: FileTab, _more = false): Promise<void> {}

  /** Rejects with a `RequestError`: the dialog that follows depends on its code. */
  async save(_file: FileTab, _force = false): Promise<void> {}
  /** Rejects as `save`. */
  async saveAs(_file: FileTab, _path: string, _overwrite = false): Promise<void> {}
  stopSaving(_file: FileTab): void {}
  /** A download of the changes as JSON. */
  async exportChanges(_file: FileTab): Promise<void> {}

  // ------------------------------------------------------------- the editor

  /** Opens the editor of a record, or of a new one after it. The one before it is dropped. */
  openEditor(_id: RecordId | null, _text: string, _isNew: boolean): void {}
  closeEditor(): void {}

  /**
   * The path in the file of a value that is shown in a record. `null`: it is not in the file
   * yet, which was told.
   */
  async find(_id: RecordId, _path: ValuePath): Promise<ContainerPath | null> {
    return null;
  }
}
```

`drawers.ts`, written whole by s2. `mountIndexes` gets `drawers` from `mountPanels` too, in the object `to`:

```ts
// The one drawer at the right, for several panels: one of them has it at a time.
import { $ } from './dom.ts';

/** A panel that shows itself in the drawer. */
export interface DrawerPanel {
  /** The label of the drawer. */
  readonly label: string;
  /** Fills the drawer and puts the focus into it. Called each time the panel gets the drawer. */
  show(): void;
  /** Another panel gets the drawer, or it closes. What was opened from the panel closes here. */
  leave(): void;
}

export interface Drawers {
  /** Gives the drawer to a panel, or closes it when this one has it. */
  toggle(panel: DrawerPanel): void;
  open(panel: DrawerPanel): void;
  /** Only when this panel has the drawer. The focus goes back to where it was before. */
  close(panel: DrawerPanel): void;
  isOpen(panel: DrawerPanel): boolean;
}

export function makeDrawers(): Drawers {
  let shown: DrawerPanel | null = null;
  /** What had the focus when the drawer was opened. */
  let before: HTMLElement | null = null;
  const element = $('drawer');
  const drawers: Drawers = {
    isOpen: (panel) => shown === panel,
    open(panel) {
      if (shown === panel) return;
      // First: a panel that closes itself in `leave` is told only once.
      const last = shown;
      shown = panel;
      if (last) last.leave();
      else before = document.activeElement as HTMLElement | null;
      // `leave` can have given the drawer to another one.
      if (shown !== panel) return;
      element.setAttribute('aria-label', panel.label);
      element.hidden = false;
      panel.show();
    },
    close(panel) {
      if (shown !== panel) return;
      const hadFocus = element.contains(document.activeElement);
      shown = null;
      panel.leave();
      element.hidden = true;
      if (!hadFocus) return;
      const isThere = before?.isConnected && !before.closest('[hidden]');
      (isThere ? before : $('viewport'))?.focus();
    },
    toggle(panel) {
      if (shown === panel) drawers.close(panel);
      else drawers.open(panel);
    },
  };
  return drawers;
}
```

`editing.ts` (h), `recordeditor.ts` (m), `pending.ts` and `saveas.ts` (i), `bulkedit.ts` (k):

```ts
// Editing in the rows: a value in place, a record as JSON, and what the row actions do with
// whole records.
import type { LineRef } from './files.ts';
import type { ValuePath } from './protocol/index.ts';
import type { RecordEditor } from './recordeditor.ts';
import type { Session } from './session.ts';

export interface Editing {
  /**
   * Ends an edit that is open in a row, as `Enter` does. Resolves when the server has the
   * change. `false`: the text is not valid, or was refused, so nothing may be saved now.
   */
  commit(): Promise<boolean>;
  /** `Enter`, a double-click, or `Edit`: a scalar in place, everything else as JSON. */
  edit(line: LineRef, path: ValuePath): void;
  editRecord(line: LineRef): void;
  insertBelow(line: LineRef): void;
  insertAbove(line: LineRef): void;
  duplicate(line: LineRef): void;
  rename(line: LineRef, path: ValuePath): void;
  remove(line: LineRef): void;
  restore(line: LineRef): void;
}

/** What the data view and the row actions ask `Session.editors` for. */
export interface Editors {
  readonly editing: Editing;
  readonly editor: RecordEditor;
}

export function mountEditing(_session: Session, _editor: RecordEditor): Editing {
  const nothing = () => {};
  return {
    commit: () => Promise.resolve(true),
    ...{ edit: nothing, editRecord: nothing, insertBelow: nothing, insertAbove: nothing },
    ...{ duplicate: nothing, rename: nothing, remove: nothing, restore: nothing },
  };
}
```

```ts
// The JSON editor in place of a record, or as a new one, and the field for a new name.
import type { LineRef } from './files.ts';
import type { ValuePath } from './protocol/index.ts';
import type { Session } from './session.ts';

export interface RecordEditor {
  /** Asks for the text of the record, then opens on it. */
  open(line: LineRef): void;
  /** Opens a new record. With `before` it goes in front of the first one. */
  insert(line: LineRef | null, before: boolean): void;
  /** The element for a line of the kind `editor`. The same one as long as the editor is open. */
  element(): HTMLElement;
  /** Asks for the new name of a member, beside its line. */
  rename(line: LineRef, path: ValuePath): void;
}

export function mountRecordEditor(_session: Session): RecordEditor {
  const element = document.createElement('div');
  return { open: () => {}, insert: () => {}, element: () => element, rename: () => {} };
}
```

```ts
// The pending bar below the records, and the drawer `Changes`.
import type { Drawers } from './drawers.ts';
import type { Session } from './session.ts';

export interface PendingActions {
  /** Opens the dialog `Save as`, with the reason why Save cannot do it, if there is one. */
  saveAs(reason?: string): void;
  /** The drawer `Changes` is one of its panels. */
  readonly drawers: Drawers;
  /** Before a save: `Editing.commit`. With `false` nothing is saved. */
  commit(): Promise<boolean>;
}

/** `save`: the key, the button of the bar and that of the drawer. */
export function mountPending(_session: Session, _actions: PendingActions): { save(): void } {
  return { save: () => {} };
}
```

```ts
// The dialog `Save as`, and the questions before pending changes are lost.
import type { FileTab } from './files.ts';
import type { Session } from './session.ts';

export function mountSaveAs(_session: Session): { open(file?: FileTab, reason?: string): void } {
  return { open: () => {} };
}

/** What becomes of the changes when the user says yes. */
export type Loss = 'close' | 'reload' | 'rebuild' | 'switch';

/**
 * Asks before the pending changes of these files are lost. Runs `run` at once when there are
 * none. The caller hands on `file.pending.rev` as `drop`.
 */
export function askToDrop(_files: readonly FileTab[], _loss: Loss, run: () => void): void {
  run();
}
```

```ts
// The menu `Bulk edit` and its four dialogs. The export dialog is in `bulk.ts`.
import type { Session } from './session.ts';

export function mountBulkEdit(_session: Session, _openExport: () => void): void {}
```

```diff
--- web/src/files.ts
@@
 // What the tab remembers about each open file: which container is shown, and for
 // each container the place, the folds and the profile. No DOM, no requests.
+import { type Editor, NOTHING_PENDING, type Pending } from './changes.ts';
 import type { RequestError } from './client.ts';
 import { FoldState, keyOf } from './folds.ts';
@@
   ProfileGetAnswer,
   RecordId,
+  Anchor as SavedAnchor,
   SessionPlace,
   SessionStage,
@@
   | 'more'
   | 'gone'
-  | 'syntax-error';
+  | 'syntax-error'
+  /** The JSON editor in place of a record, or as a new one. */
+  | 'editor';

 /**
@@
   /** The newest count of the view. `null` without a filter and before the first one. */
   readonly count: ViewCount | null;
+  /** The JSON editor that is open here. */
+  readonly editor: Editor | null;
   /** The pass ended with a fault. */
   readonly isBroken: boolean;
@@
   /** The records found so far; the final number when `indexed` is 1. */
   readonly found: number;
+  readonly pending: Pending;
+  /** Another program goes on writing to the file as it was before the last save. */
+  readonly isLate: boolean;
   /** What happened on disk and was not answered by a reload. */
   readonly disk: FileChanged | null;
@@
   refused: Refused | null = null;
   count: ViewCount | null = null;
+  editor: Editor | null = null;
   isBroken = false;
   /** Of a container inside the file. */
@@
   }

+  /**
+   * The file was saved. `anchors` has an entry for each view that was open: the records have
+   * other ids now. What nobody has translated keeps its share of the bytes.
+   */
+  moveTo(_anchors: readonly SavedAnchor[]): void {
+    this.anchor = null;
+    this.current = null;
+    for (const left of this.left.values()) left.anchor = null;
+  }
+
   /** Lets go of the view. The place itself stays, with its filter. */
   dropView(): void {
@@
   indexed = 0;
   found = 0;
+  pending: Pending = NOTHING_PENDING;
+  isLate = false;
   disk: FileChanged | null = null;
   /** The user has moved what this file shows. */
--- web/src/windows.ts
@@
   #hintTimer: ReturnType<typeof setTimeout> | undefined;

+  #rev = 0;
   #whole = false;
   readonly #openings = new Map<RecordId, Map<string, Opening>>();
@@
   }

+  /** The change state that the records here belong to. */
+  get rev(): number {
+    return this.#rev;
+  }
+
+  /**
+   * Records are other ones since `rev`: these, or any. The rows stay until the new ones are
+   * there. Answers of an older state are dropped, and what was asked is asked again.
+   */
+  refresh(rev: number, _touched: readonly RecordId[] | null): void {
+    this.#rev = Math.max(this.#rev, rev);
+  }
+
   /** A record that is in the cache. */
   record(id: RecordId): ViewRecord | null {
--- web/src/session.ts
@@
 // The state of the page and everything that can be done to it. The panels and the
 // data view call these actions and listen for topics; they never talk to each other.
+import { type ChangeHost, Changes } from './changes.ts';
 import { type Client, RequestError } from './client.ts';
 import { combine } from './conditions.ts';
+import type { Editors } from './editing.ts';
 import { type FileTab, type LineRef, type Place, TabFile, type TabPlace } from './files.ts';
 import { formatCount } from './format.ts';
@@
   /** The tree of the container on the screen, the stage that is shown, what is edited, a count. */
   | 'stages'
+  /** Pending changes, the JSON editor, a save. */
+  | 'changes'
   /** The named session that is open, its name, its files that are missing. */
   | 'session'
@@
   readonly client: Client;
   readonly stages: Stages;
+  readonly changes: Changes;
+  #editors: Editors | null = null;
   readonly look = { wrap: false, colours: true };
   #files: TabFile[] = [];
@@
     this.client = client;
     this.stages = new Stages(this.#stageHost());
+    this.changes = new Changes(this.#changeHost());
     this.#theme = document.documentElement.dataset.theme === 'light' ? 'light' : 'dark';
     client.on('files.updated', ({ files }) => {
@@
       else if (place) this.stages.take(place, stages);
     });
+    client.on('changes.updated', (event) => this.changes.take(event));
+    client.on('save.progress', (event) => this.changes.progress(event));
+    client.on('save.late', ({ file }) => {
+      const late = this.#fileOf(file);
+      if (!late) return;
+      late.isLate = true;
+      this.emit('changes');
+    });
     client.on('index.progress', (event) => this.#indexed(event));
     client.on('file.changed', (event) => this.#changedOnDisk(event));
@@
   }

+  #changeHost(): ChangeHost {
+    const session = this;
+    return {
+      client: this.client,
+      get active() {
+        return session.#active;
+      },
+      get place() {
+        return session.#place;
+      },
+      fileOf: (id) => this.#fileOf(id),
+      refresh: (file, rev, touched, pin) => this.#refresh(file, rev, touched, pin),
+      moveTo: (file, anchors) => {
+        for (const place of file.places) place.moveTo(anchors);
+        this.#reloaded(file, file.info);
+      },
+      changed: () => this.emit('changes'),
+      tell: (message) => this.tell(message),
+    };
+  }
+
+  /** Every place of the file asks again for what it shows. Only that on the screen does it now. */
+  #refresh(file: TabFile, rev: number, touched: readonly RecordId[] | null, pin?: LineRef): void {
+    for (const place of file.places) {
+      if (place !== this.#place) place.windows?.refresh(rev, touched);
+      else this.#view.update(() => place.windows?.refresh(rev, touched), pin);
+    }
+  }
+
   get files(): readonly FileTab[] {
     return this.#files;
@@
   }

+  /** The panels give what the data view and the row actions need to edit. */
+  attachEditors(editors: Editors): void {
+    this.#editors = editors;
+  }
+
+  /** `null` before the panels are mounted. */
+  get editors(): Editors | null {
+    return this.#editors;
+  }
+
   attach(view: DataView): void {
     this.#view = view;
--- web/src/panels.ts
@@
 import { mountBanners } from './banner.ts';
 import { mountExport } from './bulk.ts';
+import { mountBulkEdit } from './bulkedit.ts';
+import { makeDrawers } from './drawers.ts';
 import { mountDrop } from './drop.ts';
+import { mountEditing } from './editing.ts';
 import { mountFilterBar, showNotices } from './filterbar.ts';
 import { mountHelp } from './help.ts';
@@
 import { resetLayers, toast } from './layers.ts';
 import { mountOpenFiles } from './openfiles.ts';
+import { mountPending } from './pending.ts';
+import { mountRecordEditor } from './recordeditor.ts';
 import { mountRowActions } from './rowactions.ts';
+import { mountSaveAs } from './saveas.ts';
 import type { Session } from './session.ts';
 import { mountSessions } from './sessionspanel.ts';
@@
   mountStageBar(session, signal);
   mountSuggestBar(session);
-  mountExport(session);
+  const exports = mountExport(session);
+  const saveAs = mountSaveAs(session);
+  const drawers = makeDrawers();
+  const openSaveAs = (reason?: string) => saveAs.open(undefined, reason);
+  const pending = mountPending(session, { saveAs: openSaveAs, drawers, commit: () => editing.commit() });
+  mountBulkEdit(session, () => exports.open());
+  const editor = mountRecordEditor(session);
+  const editing = mountEditing(session, editor);
+  session.attachEditors({ editing, editor });
   mountSidebar(session, { openIndexes });
   const { focus: focusStages } = mountStagesPanel(session);
@@
   const { open: openFiles } = mountOpenFiles(session);
   mountDrop(session, signal);
-  mountBanners(session);
+  mountBanners(session, openSaveAs);
   mountRowActions(session);
   const storage = mountStorage(session);
@@
   const indexes = mountIndexes(session, { openStorage, saveAs: () => sessions.saveAs() });
   const nextStage = () => void session.stages.next();
-  mountHelp(session, { openFiles, goTo, openSessions, openIndexes, nextStage, focusStages }, signal);
+  const save = () => pending.save();
+  const others = { openSessions, openIndexes, nextStage, focusStages, save, editing };
+  mountHelp(session, { openFiles, goTo, ...others }, signal);
 }
--- web/src/banner.ts
@@
 const GROWTH_PAUSE = 10_000;

-export function mountBanners(session: Session): void {
+export function mountBanners(session: Session, _saveAs: (reason?: string) => void): void {
   mountDiskBanner(session);
   mountSinceBanner(session);
--- web/src/help.ts
@@
 // The keys of the records are handled by the data view.
 import { $, h, isMac, keyLabel } from './dom.ts';
+import type { Editing } from './editing.ts';
 import { openDialog } from './layers.ts';
 import type { Session } from './session.ts';
@@
   nextStage(): void;
   focusStages(): void;
+  /** `⌘S` / `Ctrl S`, also while typing. Undo and redo are asked of the session. */
+  save(): void;
+  /** For `Enter` on the current line. */
+  editing: Editing;
 }

--- web/src/render.ts
@@
     case 'more':
       return [button('zoom', text)];
+    // Drawn by the data view, which has the editor.
+    case 'editor':
     case 'syntax-error':
       return [h('span.fault', {}, line.reason ?? '')];
```

The data view (h) draws the element of `session.editors.editor` for a line of the kind `editor`, and calls `session.editors.editing` for `Enter` and a double-click. The row actions do the same. `mountBanners` hands its second argument to i.

### The demo server (hook by s2; bodies by v)

```ts
// The pending changes of the demo server. It holds its records in memory, so a change is a
// new text for a record; the rules of the texts are those of the program, by the cases of
// `crates/bigjson-core/tests/edits/cases.json`.
import type { BulkAction, Change, ChangeEntry, ContainerPath, FileId, RecordId } from '../protocol/index.ts';
import type { Container, DemoRecord } from './containers.ts';
import type { DemoFile, DemoServer, DemoView } from './server.ts';

/** A record as it looks now. */
export interface DemoRow {
  id: RecordId;
  record: DemoRecord;
  state?: 'edited' | 'inserted' | 'deleted';
  changed: readonly (string | number)[][];
}

export class DemoPending {
  readonly #server: DemoServer;

  constructor(server: DemoServer) {
    this.#server = server;
  }

  /** Throws a `Refusal`. */
  add(_file: DemoFile, _change: Change, _view: DemoView | null): { seq: number; id?: RecordId } {
    throw new Error(`${this.#server.run}: not yet`);
  }

  step(_file: DemoFile, _step: 'undo' | 'redo' | 'discard' | { revert: number }): void {}

  list(_file: DemoFile): ChangeEntry[] {
    return [];
  }

  /** The rows of a container in their order. `null`: none is touched. */
  rowsOf(_file: DemoFile, _path: ContainerPath, _container: Container): DemoRow[] | null {
    return null;
  }

  forget(_file: FileId): void {}
}

/** As `overlay::text::act` in the core. */
export function acted(record: string, _action: Exclude<BulkAction, { op: 'delete' }>): string {
  return record;
}
```

### Elements and names of styles (written by s2)

`layout.ts` gets these elements. s2 writes three empty style sheets and links them in both pages behind `export.css`: `editing.css` (h), `recordeditor.css` (m), `pending.css` (i), and a fourth, `bulkedit.css` (k). A package puts styles only into its own file.

```html
<!-- beside #bulk-edit, which stays the button "Export…" -->
<button class="btn" id="bulk-menu" type="button" aria-haspopup="menu" aria-expanded="false" hidden>Bulk edit <svg class="i"><use href="#i-down"/></svg></button>
<!-- the last child of main, below #viewport -->
<div class="pending" id="pending" role="group" aria-label="Pending changes" hidden>
  <i class="progress" id="pending-progress" hidden></i>
  <span id="pending-text" role="status"></span><span class="grow"></span>
  <button class="btn" id="pending-review">Changes</button>
  <button class="btn" id="pending-undo">Undo</button>
  <button class="btn" id="pending-redo">Redo</button>
  <button class="btn" id="pending-discard">Discard all</button>
  <button class="btn" id="pending-stop" hidden>Cancel</button>
  <button class="btn primary" id="pending-save">Save <kbd></kbd></button>
</div>
```

| Name | On | Written by | Used by |
|---|---|---|---|
| `.bar.edited`, `.bar.inserted`, `.bar.deleted` | The coloured bar at the left of a line | h | j |
| `.row.deleted` | A line of a deleted record: struck through | h | j |
| `.stray` | "no longer matches" | h | j |
| `.value-input`, `.edit-note` | The input of a value, its fault | h | m (the new name), j |
| `.record-editor`, `.editor-box`, `.editor-bar`, `.form-note` | The JSON editor | m | i, k (`.form-note`), j |
| `.changes`, `.change`, `.change-head`, `.change-title`, `code.where`, `code.before`, `code.after` | The drawer | i | k (`code.before`, `code.after`), j |
| `.bulk-form`, `.bulk-sample`, `.count-line` | The bulk dialogs | k | j |

The colours are in `tokens.css` already: `--added`, `--modified` (edited) and `--deleted`.

## Package s1: Seams in Rust

**Goal:** all types, messages, limits and hooks of this phase are on `main`; everything that worked before works as before; a file has a `rev` and an empty list of changes.

**Read first:** "Seams" whole; `CORE/src/{container,pass,error,limits}.rs`; `PROG/src/files.rs` from `take_out` to `read`; `PROG/tests/protocol/`.

**Files:** those of the map, and the seam lines in: `CORE/src/{pass,rows,profile,save,source}.rs`, `CORE/src/pass/{matches,search}.rs`, `CORE/src/save/{ordered,replace}.rs`, `CORE/src/save/ordered/tests.rs`, `CORE/src/jsonl/counted.rs`, `CORE/src/overlay/{text,changes}.rs`, `CORE/benches/{export,query}.rs`, `CORE/tests/{queries,usage_ordered}.rs`, `PROG/src/files/{hub,pending,save,save_as,switch,restore,profiles,watch}.rs`, `PROG/src/session/{tab,filter,changes,bulk,save,save_as,analyze,stages,query}.rs`, `PROG/src/export.rs`, `PROG/src/server/testing.rs`, `PROG/tests/requests.rs`. New benches `overlay.rs` and `save.rs` are an empty `main`.

**Interfaces.** Produces: everything in Rust under "Seams". Consumes: nothing.

**Steps**

- [ ] The task list.

*Task 1: the core* (`overlay.rs` with its tests, `limits.rs`, `error.rs`).

| Test | Input | Result |
|---|---|---|
| `a_current_text_reads_as_it_is_written_out` | as under "Seams" | as under "Seams" |
| `an_empty_splice_at_a_border_is_outside` | value 5..9; empty splices at 5, 7, 9; splices 5..9, 4..6, 8..10 | only 7 and 5..9 are in it |
| `untouched_says_nothing_is_touched` | each method of `Untouched` | empty, `None`, 0 |
| `every_code_is_in_the_table` (exists, longer) | `ErrorCode::ALL` | 20 codes, `cannot_replace` and `locked` among them |
| `the_limits_of_changes` | the nine constants | their numbers; `CHANGE_TEXT_MAX_BYTES` is the raw edit |

- [ ] Commits `feat: name what a pending change is`, `feat: add the limits and errors of saving`

*Task 2: the protocol* (`protocol/`, `tests/protocol/`, `cargo protocol-types`). Three tests that exist are closed lists and get the new entries: `the_list_of_changes`, `the_requests_are_those_of_the_spec`, `every_request_has_an_example`; so does `the_code_of_a_query_is_spelled_as_in_the_spec` in the core. The new event makes the `match` in `name` (`tests/protocol/events.rs`) fail to compile: add `ServerEvent::SaveLate(_) => "save.late"`, its example, and its name in the list below.

| Test | Input | Result |
|---|---|---|
| `older_messages_are_read` | `file.close`, `file.reload`, `index.rebuild`, `save`, `change.list` without the new fields; `bulk` entries without `within` | read, with the meaning of before |
| `absent_fields_are_not_written` | an answer with `older: None`, an event without `failed` | the fields are not there |
| `container_find_goes_round` | the example in "Points about the spec", 4 | the same text |

- [ ] Commit `feat: add the messages of editing`

*Task 3: hooks in the server* (`files.rs`, `files/pending.rs`, handlers that answer `not_yet`).

| Test | Input | Result |
|---|---|---|
| `a_rev_never_goes_down` | open; reload three times; reload as the other kind; rebuild in a session | `rev` of the views goes up each time; the file keeps its id |
| `a_file_without_changes_closes_without_a_word` | `file.close`, with and without `drop` | closed |
| `the_requests_of_this_phase_answer` | each new `op` | `internal`, the sentence, the tab goes on |
| `read_only_refuses_every_change` (`tests/requests.rs`, a running server) | `--read-only`; one of **every** request, from the tables of examples, sorted by a `match` over `ClientRequest` **without `_`**, so that a new request does not compile until somebody has said whether it changes something | `read_only` for `change.*`, `save`, `save.as`; an answer of its own for all others. The tables `REQUESTS` are in another test program today, `tests/protocol/`; s1 moves them to `tests/support/examples.rs`, and `tests/protocol/main.rs` takes that file with `#[path = "../support/examples.rs"] mod examples;`. The refusal is there already, `changes_something` in `session/message.rs`, by the start of the name. `changes_are_refused_in_read_only_mode` (`tests/security.rs`) stays. The handlers of `save` and `save.as` ask `app.read_only` once more, because `Files` does not know the option (g1, g2) |
| `an_open_file_is_made_of_a_source` | the second half of `Files::read` with an open source, with and without counted lines | the same file as `file.open` gives |

- [ ] Commits `feat: give an open file a list of changes`, `refactor: make a file of an open source`

`Hooks` (`server/testing.rs`, seam lines) gets five hooks, as under "Seams": `pending_max`, which stands in the place of `PENDING_MAX_BYTES`, so that f1 can test it with 8 MiB; `save_watch` for g1; `stub`, `step_gate` and `prepare` for task 5.

*Task 4: hints of views.* The last `view.hint` of a view is kept in the view itself, `View::hinted`, so it goes with it. A list `keep` replaces the one before; without it that one stays.

| Test | Input | Result |
|---|---|---|
| `a_hint_is_kept_for_its_view` | two views, hints; one closes | the last hint of the other; nothing of the closed one |
| `a_hint_has_at_most_so_many_ids` | 1,000 and 1,001 ids | taken; `bad_request` |

- [ ] Commit `feat: keep the places that a page wants translated`

*Task 5: the life of a request* (`requests.rs`, `tab.rs`, `pending.rs`; `tests/requests.rs`). The handlers of `change.add`, `undo`, `redo`, `revert`, `discard`, `save` and `save.as` call `Context::stub`, which runs `Hooks::stub` in their place; g2 takes both out, `Context::stub` in `session/requests.rs` and `Hooks::stub` in `server/testing.rs`, with the last of them. `Files::change` has its beginning already: the lock, `preparing`, the refusals; `Hooks::prepare` stands where f1 puts the step. The first four tests go through the server, the others call `Files` in `files/pending.rs`. Those marked * were written and run in the scratch copy in a short form.

| Test | Input | Result |
|---|---|---|
| `requests_of_a_file_keep_their_order` * | `change.add` held at a gate, then `change.undo`, `save`, `file.close`; the same for two files and two tabs | each begins after the one before it has ended; another file and another tab do not wait; after 10,000 files nothing is kept |
| `a_save_lets_the_next_one_begin` * | a stub that calls `next_may_begin` and then waits | the next one begins |
| `a_cancel_is_told_and_not_answered` * | `cancel` for a request that waits in line, for one at work, for one that is done | the work sees `cancel`; **one** answer, by the work itself |
| `a_save_outlives_its_tab` * | the tab closes while `save` and `change.add` wait at a gate | the save is not cancelled; the change is |
| `closing_never_waits_on_the_runtime` | `steps` of 8 files held, 8 `file.close` with a runtime of 2 threads | other tabs get answers; the closes end when `steps` is free |
| `many_files_are_closed_together` (exists) | 300 closes at once | as today: a close of a file at rest is done at once and takes no thread. In the scratch copy this test failed as long as every close went to another thread, because a tab may have 256 requests open |
| `a_close_stops_a_step_that_has_just_begun` * | `step_gate` holds a step that has the lock and has not said how it is stopped; a close comes; the gate opens; `prepare` runs until it is stopped | the step ends with `cancelled`, the file is closed |
| `a_save_is_noted_until_it_ends` * | `begin_save` twice; a step, a close; `steps_of_save`; `stop_saves`; drop | `saving` for all but `steps_of_save`; `stop` is set; free again |
| `a_close_stops_the_step` | a step that is being prepared; close, reload, rebuild with and without the right `drop` | the step ends with `cancelled` and the file goes; `busy`, and the step goes on |

- [ ] Commits `feat: work off the changes of a file in order`, `feat: let a request end by itself when it is stopped`

**A leftover of `main` that belongs here:** `Tab::stop_all` stops the work of a request and answers for it afterwards, so the work can answer `cancelled` first. `an_export_ends_with_its_file` failed once for that reason in a full run. The seam answers first. Test: `the_reason_comes_before_the_stop`, with work that answers as soon as it sees its `cancel`, 1,000 times.

**Decisions left to the package:** how `Files::read` is cut; whether a close wakes up by a `Condvar` in place of looking again every 2 ms.

**Pitfalls**

- `put_back` sets the `rev` of the new state under `steps`, because the old state goes on while the file is read. A test must make a step between the two halves: `rev` of the new state is still higher.
- `may_be_dropped` is asked before the step is stopped, and again under `steps`: a refused close must not stop somebody's change.
- `take_out` and `put_back` wait for `steps`. Nobody calls them on a thread of the runtime. `file.close` tries `try_to_take_out` there, which never waits, and goes to another thread only when a step is being made; `file.reload` and `index.rebuild` call `put_back` today on the runtime and have to do the same: that was **not** done in the scratch copy.
- `Track` is the container that `Place` holds. A `Place` that outlives the file must not keep its indexes: look at what `Track` holds, and say so in the report.

**Done when** all checks pass, and `git grep -n "not_yet()" crates/bigjson/src/session` shows these of this phase and no other: two in `bulk.rs`, two in `changes.rs` (`list`, `find`), one in `filter.rs`, one in `Context::stub`; and those in `requests.rs` that `main` has already.

**Model:** Opus. **Needs:** PR 120; `sa` and `a` of phase 5. **Branch:** `claude/p3-s1-seams`.

## Package s2: Seams in the page

**Goal:** the page has the places, elements and hooks for all page packages, and looks as before.

**Read first:** "Seams", the TypeScript part; `web/src/{session,files,panels,help,layout}.ts`; the UI reference, sections 7 and 10.

**Files:** those of the map, and the seam lines in `web/src/{session,files,windows,render,banner,indexpanel}.ts`, `web/test/{indexpanel,rowactions}.test.ts`, `web/e2e/keys.spec.ts`, `web/src/demo/{server,handler,limits}.ts`; the new stubs `web/src/{changes,editing,recordeditor,pending,saveas,bulkedit}.ts`, `web/src/demo/pending.ts`, four style sheets.

**Interfaces.** Consumes: the generated protocol. Produces: everything in TypeScript under "Seams".

- [ ] The task list.

*Task 1: elements, styles, limits.*

| Test | Input | Result |
|---|---|---|
| `the page has the parts for editing` (`layout.test.ts`) | the layout | `#bulk-menu` and `#pending` are there, hidden, with their roles |
| `no style stands in an attribute` (exists) | the new elements | holds |
| `the limits are those of the program` (`limits.test.ts`) | the constants that the page needs: 1 MiB, 16 MiB, 1,000 entries | equal to `hello.limits` of the demo server |

Two closed lists fail as soon as these parts are there, and s2 mends them: `no control of a later phase` (`rowactions.test.ts`) keeps only `Schema check`, and each package that adds a control has its own test; `LISTED` in `web/e2e/keys.spec.ts` gets the keys of task 3.

- [ ] Commit `feat: add the parts of the page for editing`

*Task 2: hooks of the session.*

| Test | Input | Result |
|---|---|---|
| `an event of changes reaches the changes` | the fake backend sends `changes.updated`, `save.progress` | `take` and `progress` are called with them, also for a file that is not on the screen |
| `another program still writes` | `save.late` | `isLate` of the file, topic `changes`; gone after the next save or reload |
| `an unknown file is no fault` | the same with an id that is not open | nothing |
| `the state of a place stays readable` (`savestate.test.ts`) | a place with an open editor | the saved state has no editor and no draft: pending work is not kept in a session |

- [ ] Commit `feat: hand the changes of a file to the page`

*Task 3: keys* (`help.ts`). `⌘S`/`Ctrl S` also while typing, `⌘Z`, `⇧⌘Z`, `⌘Y`/`Ctrl Y` not while typing; `Enter` on a line stays with the data view. In the dialog of the shortcuts: a group "Edit".

| Test | Input | Result |
|---|---|---|
| `save works while typing` | `Ctrl S` in the filter bar, in a text area, on the body | `save()` each time, and the browser's own save is stopped |
| `undo belongs to the field while typing` | `Ctrl Z` in the filter bar; on the body | nothing taken; `undo()` |
| `a dialog keeps its keys` | a modal dialog is open | none of the four does anything |
| `read-only has no keys of editing` | `readOnly` in `hello` | nothing is called, the group is not in the dialog |

- [ ] Commit `feat: add the keys of editing`

*Task 4: one drawer for several panels* (`drawers.ts`; `indexpanel.ts` takes it in place of `#drawer`, and what it does and shows does not change).

| Test (`drawers.test.ts`) | Input | Result |
|---|---|---|
| `one panel has the drawer` | open A, open B, close A | A is told `leave` once; B has it, with its label |
| `the focus goes back` | open from a button, close; the button is gone or hidden by then; the focus was not in the drawer | the button; the records; it stays |
| `a panel that closes itself when it is left` | `leave` of A calls `close(A)`; then open B | one `leave`; B has the drawer, and it is not hidden |
| `a panel that opens another one` | `show` of A calls `open(B)` | B has it, each was told `leave` at most once |
| the tests of `indexpanel.test.ts` | as they are | pass |

- [ ] Commit `feat: let several panels use the drawer`

**Decisions left to the package:** which of the existing `Actions` in `help.ts` the new ones join.

**Pitfalls:** `Ctrl S` must be stopped (`preventDefault`) also with `--read-only`, or the browser saves the page. Biome forbids unused parameters in some places: the stubs have a leading `_`. `every way leads to its place` (`layout.test.ts`) makes a session by hand and needs `attachEditors`; it failed in the scratch copy for that reason alone.

**Done when** all checks of `web/` pass, and the end-to-end tests that exist pass.

**Model:** Opus. **Needs:** s1. **Branch:** `claude/p3-s2-page`.

## Package a: Edits of a text

**Goal:** given the bytes of one record and what to do, the splices that do it, with every other byte as it was; and a table of cases that the core and the demo server both run.

**Read first:** spec 10, "Spacing of a raw edit" and "Bulk changes"; `CORE/src/scan.rs`, `scan/pick.rs`, `path.rs`; `web/src/conditions.ts` for how a path text is read; `design/mockup/js/changes.js`.

**Files:** those of the map.

**Interfaces.** Consumes: `Splice`, `FieldPath`, the scanner. Produces: `act`, `Act`, `Style`, `respaced`, `is_same_but_for_space`, `name_text` for b1, b2 and p; `CORE/tests/edits/cases.json` for v.

`cases.json` is a list of `{name, record, do, path, text?, to?, after}`; `do` is `set`, `remove`, `rename` or `respace`; `after` equal to `record` means that nothing changes. It also holds cases with `style` and `lineStart` for `respace`.

- [ ] The task list.

*Task 1: one value.* `act` finds what a path leads to and gives splices.

| Test (each a group in `cases.json`) | Input | Result |
|---|---|---|
| `set_replaces_only_the_value` | `{ "a" : 1.0 , "b":2}`, `a` to `"x"` | `{ "a" : "x" , "b":2}` |
| `set_adds_a_member_at_the_end` | `{"a":1, "b":2}`, `c`; `{}`; `{ }`; pretty-printed; the object above is missing | `, "c":…` with the spacing of the member before; `{"c":…}`; `{ "c":… }`; its own line with the same indent; nothing |
| `set_goes_to_the_last_of_doubled_names` | `{"a":1,"a":2}` | the second |
| `a_name_with_escapes_is_found` | `{"\u0061":1}`, path `a` | set, the name stays as written |
| `remove_takes_one_comma` | the first, a middle, the last, the only member; with white space and lines around | valid JSON, the comma and white space beside it gone, all else the same |
| `remove_leaves_items` | `a[0]`, `items[]` | nothing |
| `rename_drops_the_other` | `{"a":1,"b":2,"c":3}`, `a` to `c` | `{"c":1,"b":2}`; also when the other stands before it, and when it is doubled |
| `rename_to_itself_changes_nothing` | `a` to `a`, also when the name in the file has escapes | nothing |
| `a_path_with_brackets_takes_each_item` | `items[].price` on 0, 1, 3 items, items that are no objects, nested `a[].b[].c` | each that has the owner |
| `what_is_not_one_value_stays` | broken, empty, not UTF-8 | nothing |

- [ ] Commits `test: add the cases of edits`, `feat: edit one value of a text`

*Task 2: spacing.*

| Test | Input | Result |
|---|---|---|
| `a_line_keeps_its_habit` | old records `{"a": 1}`, `{"a":1}`, `{"a":1, "b": 2}`, `[1, 2]`, `7`, `{"a: ,":1}` (the first `:` is in a text) | a space after `:` and `,`, or none, by the first one outside a text |
| `a_pretty_text_is_indented_like_its_place` | two spaces, four, a tab; `\r\n`; a record that begins behind other text on its line | the same for the new text |
| `digits_and_escapes_stay` | `1.0`, `1e5`, `12345678901234567890`, `"\u00e9"`, `"\/"` | as typed |
| `a_new_value_with_line_ends_is_one_line` | a value of five lines, in JSONL | one line, no line end left |
| `only_spacing_is_no_change` | the same value in other spacing; a space more inside a text | the same; not the same |

- [ ] Commit `feat: space a new text like its place`

*Task 3: properties* (`edits_property.rs`): 20,000 random texts from the generator of `scan_property.rs`, with doubled names, escapes, deep nesting.

| Test | Result |
|---|---|
| `an_edit_is_what_a_model_does` | the text after `act`, parsed, equals the parsed text with the edit done by a plain model of ordered members |
| `every_other_byte_stays` | bytes outside the splices are the same; splices are in order and do not overlap; each lies in the record |
| `the_result_is_valid` | valid before, valid after |
| `an_edit_can_be_stopped` | `Cancel` in a record of 32 MiB gives `Cancelled` before a tenth of it was read, counted by the source and not by a clock |

- [ ] Commit `test: compare edits with a model`

**Decisions left to the package:** whether the scanner needs a function that gives the place of a member's name; if so in `text/`, not in `scan.rs`.

**Pitfalls**

- A record can be 64 MiB with 1,000,000 items on the path. The splices of one record are bounded by `CURRENT_SPLICES_MAX`; above it `act` stops with `TooLarge`, and a test shows it at the limit and one above.
- White space in JSON is four characters. A no-break space is a fault, not spacing.
- `rename` must find **all** other members with the new name, also those written with escapes.

**Done when** the cases and properties pass, and each case was tried with the rule broken.

**Model:** Opus. **Needs:** s1. **Branch:** `claude/p3-a-text`.

## Package b1: Single changes and steps

**Goal:** a list of single changes with undo, redo, revert and discard, and the overlay that it makes, right in every order and nesting.

**Read first:** spec 10, "The overlay" and "Undo and redo"; decisions 1 to 14; `overlay.rs`; `CORE/src/container.rs` (`Walk`, `Chunk`, `Query`); `CORE/src/doc.rs`; the join of splices below.

**Files:** those of the map.

**Interfaces.** Consumes: `text::*`, `Container`. Produces: `Changes`, `Overlay` with `over`, `differs_from`, `touched_since`, `needs_last_record` for f1; the modules `bulk`, `edits` and `paths` with stubs for b2, which `changes.rs` calls, so that b2 changes no file of b1. Until b2 a bulk change is refused with `Fault`.

**The design**

- *Levels.* The list is folded from the oldest to the newest into a set of splices, sorted by their place, each with the `seq` of its change. A single change is computed on `Current` (the bytes with the splices so far). Its own splices count in that text; joining maps them back to the bytes of the file: a splice that touches older ones swallows them, and takes the parts of their texts that it does not cover. This is the join that was run 300,000 times against plain strings.
- *Bulk changes* (b2) stay beside the splices with their `seq`, sorted. `now` of a record in a set reads the record, applies the splices below that `seq`, then the action, and so on up. When a single change comes above a bulk change, the result of the bulk change for this record is fixed into splices first.
- *Deleted and new records* are lists by offset. A new record has its text, and edits of it change that text.
- *What differs.* Each overlay knows the records that its step has changed, and the one before it. `differs_from` joins these from one moment to the other; it never compares all touched records.
- *`Seen`.* A single change keeps the hash of the bytes around it, from the moment at which it read them.
- *Undo.* Each step keeps what it took away and what it put in. Revert folds again from the first change that is not the same.
- *`edits`* (b2) walks splices, deleted, new and bulk records in the order of the file and gives each splice once. For a deleted item of a document it takes the comma and the white space beside it; for a new one it puts in what stands between its neighbours. Bulk chunks are computed ahead on `threads` threads, at most 2 chunks for each thread in memory.

- [ ] The task list.

*Task 1: single changes and splices* (`usage_overlay.rs`).

| Test | Input | Result |
|---|---|---|
| `an_edit_shows_from_both_sides` | set in a zoomed list; look at the record around it; the other way round | both edited, `changed` with the path of each |
| `edits_of_edits_join` | set `a` to an object, set a value in it, rename a key in it, remove it | after each: the text of a plain model |
| `a_deleted_owner_closes_what_is_inside` | a container in a value that is replaced, deleted | `path_after` is `None`; `over` of that place says nothing is there, no panic |
| `an_edit_of_a_deleted_record_is_refused` | the record itself; a value in it through a zoomed list | `IsDeleted` |
| `a_new_record_stands_at_its_place` | after a record, at the start, after a new one, in an empty container, twice at one place | the order; ids `<id>+<n>`, `start+<n>`, no `n` twice, also after undo |
| `a_duplicate_is_a_copy_of_now` | of an edited record; of a new one; 16 MiB and one byte more | the text as it looks now; `TooLarge` |
| `objects_take_no_new_record` | insert, duplicate in an object; in a document `7` | `IsObject`; `IsOneValue` |
| `a_member_can_be_renamed_and_deleted` | an object on the screen: rename, a name that is there, delete, set | done, `NameTaken`, done, done |
| `a_broken_record_is_replaced_or_deleted` | set, rename; replace; delete | `IsBroken` twice; done; done |
| `the_first_mebibyte` | a text of 1 MiB, one byte more | taken; `TooLarge` |

- [ ] Commits `feat: join edits into splices`, `feat: insert, duplicate and delete records`

*Task 2: steps.*

| Test | Input | Result |
|---|---|---|
| `undo_and_redo_walk_the_states` | 5 steps, among them a revert and a discard; undo all, redo all | the overlay of each moment is the same both ways |
| `a_new_step_ends_redo` | undo twice, add | nothing to redo |
| `reverting_an_insert_takes_its_edits` | insert, edit it twice, another change, revert the insert | only the other one is left; undo brings all back |
| `a_change_without_its_target_rests` | set `a` to `{}`, set `a.b`, revert the first | the second is listed and does nothing; undo: it works |
| `a_step_costs_what_it_changes` | 100,000 changes, then 1,000 undo and redo | the memory grows by less than 1 MiB; `bytes` says what is measured, within a factor of 1.5 |
| `the_list_has_a_limit` | change 100,000 and one more | taken; `NoRoom`; undo, then it is taken again |
| `what_differs_is_what_was_changed` | 100,000 touched records; one more edit of one of them; undo; two moments 50 steps apart; revert of the first | one record; the same one; those of the 50; those that look different, and maybe more, never fewer |
| `a_change_remembers_its_place` | set, delete, insert; look at `Seen` | the bytes around each, at most `SEEN_MAX_BYTES` |
| `prepare_changes_nothing` | `prepare`, look, drop it; `prepare` that is cancelled | the overlay of before |

- [ ] Commit `feat: undo, redo and revert changes`

**Decisions left to the package:** the form of the sorted sets (a persistent tree, or chunks of `Arc`); how far a revert folds again; whether `name_text` or a scanner answers "is this name taken" for objects above 64 MiB.

**Pitfalls**

- A `Place` in a hostile request can have a path that leads into a value that was replaced. Every way down goes through `Container`, never through offsets from the request.
- A file that is changed in place under a `prepare`: the read fails with `Changed`, and nothing is applied.

**Done when** all pass.

**Model:** Opus. **Needs:** a. **Branch:** `claude/p3-b1-changes`.

## Package b2: Bulk changes and the whole file

**Goal:** bulk changes in the list, all changes in the order of the file for the writer, the ways to containers before and after a save, and a model that proves the overlay as a whole.

**Read first:** package b1, "The design", and its code; decisions 3, 4, 15, 17, 18; `CORE/src/container.rs` (`Walk`).

**Files:** those of the map, and `overlay/changes.rs` with its folder, which b1 has left.

**Interfaces.** Consumes: b1, `text::act`, `Frozen`. Produces: bulk steps for f2; `Overlay::{edits,size_after,path_after,path_in_file}` for g1 and f1; the order of `Edits` for d.

- [ ] The task list.

*Task 1: bulk changes* (`usage_bulk.rs`).

| Test | Input | Result |
|---|---|---|
| `a_bulk_change_applies_to_its_set` | a set of every third record; set, remove, rename, delete | only these; `count` is that of the set |
| `the_thousandth_bulk_change` | 1,000 and one more; the time of one `now` with 1,000 | taken; `TooManyBulk`; in the report |
| `later_changes_see_a_bulk_change` | bulk set `a`, single set in `a`, bulk rename `a` | the model |
| `broken_and_too_large_records_stay` | a rest with both; set; delete | as they are; deleted |
| `a_set_outlives_growth` | the last chunk of a JSONL file grows after the set was made | bits of the old records only |
| `reverting_a_bulk_change_brings_its_records_back` | bulk delete over records with edits | the edits are there again |

- [ ] Commit `feat: apply bulk changes when a record is read`

*Task 2: the writer's side* (`usage_bulk.rs`).

| Test | Input | Result |
|---|---|---|
| `every_edit_comes_once_in_order` | all kinds, in a list, an object, a document, nested | in order, not overlapping; bytes with them are the model's text |
| `an_item_goes_with_one_comma` | first, middle, last, only, two beside each other, all of them; pretty-printed | valid JSON; the spacing of spec 11 |
| `a_line_is_new_like_its_neighbour` | `\r\n`; a mix; no line end at the end: insert after the last, delete the last | the line end of the record before; still none at the end |
| `edits_need_little_memory` | bulk set over 1,000,000 records | at most 64 MiB, measured |
| `places_are_found_after_a_save` | `path_after`, `path_in_file` over inserts, deletes, renames, nested lists | those of the written text |

- [ ] Commit `feat: hand all changes to the writer in order`

*Task 3: the model* (`overlay_property.rs`): random files of lines and documents, 1 to 40 random steps of all kinds, undo, redo and revert among them. After each step every record, `marks`, `inserted`, `deleted`, `touched_since` and the whole text through `edits` equal those of a model that keeps every record as a plain string and applies the list from the start. `differs_from` between any two moments names at least every record that looks different.

- [ ] Commit `test: compare the overlay with a model`

**Decisions left to the package:** the size of the cache below; how `edits` shares its threads with a pass that runs.

**Pitfalls**

- `Laid::now` is called by many threads for one record after the other. A cache of the last containers is needed; it has a limit.
- `edits` gives `Seen` for single changes. A bulk change is computed from the bytes that are there, so it needs none.

**Done when** all pass, and `benches/overlay.rs` has in the report: `marks` and `now` on a chunk without touched records (the cost for everybody), a set of 1,000,000, and `edits` over 1 GB.

**Model:** Opus. **Needs:** b1. **Branch:** `claude/p3-b2-bulk`.

## Package c: The pass with changes

**Goal:** counts, matches, density and frozen sets are those of the records as they look now, after each step, without testing the file again.

**Read first:** spec 8, "The pass" and 8a, "With editing"; decisions 15 to 24; `pass.rs`, `pass/{state,chunk,search,matches,density}.rs` whole; the 2x plan on `whole_chunk`.

**Files:** those of the map.

**Interfaces.** Consumes: `Laid`, `Differs`, `Marks`, `Inserted`. Produces: `open_over`, `after_change`, `Search::is_kept`, `new_rows`, `freeze` for r, e, f2, p. Tests use a `Laid` and a `Differs` of their own (a map of texts), so b1 is not needed.

**The design.** A pass for a new `rev` shares the finished chunks of the old one (`Arc` for each slot). `Differs` names the records that are not the same as before. Only these are read and tested; their old answers are taken out of the numbers. The two `Laid` alone would not do: a record that was touched before and is changed again has the same mark in both, so every touched record would have to be read for each edit. Every single record is tested through `Job::ask` in `pass/chunk.rs`, and what it had added to a count can be taken out again there. **What was counted is not always the state just before:** at most two passes are alive, so with quick edits states are skipped, and a chunk can have been counted at an older one. So a derived pass keeps, for each chunk that it took over and has not finished testing again, the `Laid` with which that chunk **was counted**, and the old text comes from that one. The `Differs` for such a chunk must then reach back to the same moment: the pass joins those of the skipped steps. A broken match and a too large record must be known by their place in the chunk for that, so a finished chunk keeps these places. Chunks that are not done are done by the new pass, once, with the changes. New records are a chunk of their own that belongs to no bytes; its density goes to the place of the record before it.

- [ ] The task list.

*Task 1: a pass over changes* (`pass_changes.rs`).

| Test | Input | Result |
|---|---|---|
| `touched_records_are_tested_as_they_look` | an edit that makes a record match; one that ends a match; a delete; a new record of each kind | `matched`, `checked`, `total` of the model; decision 22 |
| `skipping_never_hides_an_edit` | a filter whose text is not in the chunk (`cannot_match`), an edit that brings it | found |
| `an_index_answers_for_the_rest` | `whole_chunk` answers; three touched records | only these three are read (counted by the source); the same numbers as without the index |
| `every_record_is_asked_in_one_place` | a test that writes down each text it gets; a chunk, a touched record, a new one, then an edit | each text of now, each once; the derived pass can give the old text of the edited one too |
| `the_old_text_is_the_one_that_was_counted` | three edits of one record, and one of another record in the second step, while the pass is held at a gate; then it goes on | the old text is that of before the first edit; both records are tested once more; the count is the model's |
| `a_deleted_match_is_listed_and_not_counted` | | found by `Search`, not by `InOrder` |

- [ ] Commit `feat: test records with their changes`

*Task 2: after a change.*

| Test | Input | Result |
|---|---|---|
| `one_edit_reads_one_record` | 1,000 chunks, all done; one edit | one record read; the count is `done` at once, without `done: false` before |
| `one_edit_after_a_large_one` | a bulk change over all 100,000 records, then an edit of one of them; undo of it | one record read, both times |
| `an_edit_while_counting` | 10 of 1,000 chunks done; an edit in a done chunk and one in a later one | each record tested at most once more; the end result is the model's |
| `a_bulk_change_reads_its_set` | a set in 100 of 1,000 chunks | only these chunks are read |
| `what_was_listed_stays` | a listed record that stops matching, by an edit, by a bulk change, in a chunk that nobody listed yet | `kept` for all three: what counts is that it matched when the filter was applied or later |
| `kept_ends` | matches again; `is_settled`; a new view | not kept |
| `a_deleted_record_is_never_kept` | delete a kept record; restore it | listed only if it matches; kept again |
| `an_export_goes_on_over_the_old_state` | an `InOrder` half way, then an edit ahead of it | the old text; its pass ends with its last holder |
| `growth_and_an_edit` | the file grows, then an edit in the last chunk; the other way round | the model |
| `a_hundred_steps_in_a_row` | 100 edits while the pass runs; nobody waits between them | the end result is the model's; at most two passes alive |

- [ ] Commits `feat: take over what a pass has found after a change`, `feat: keep listing what has stopped matching`

*Task 3: frozen sets.*

| Test | Input | Result |
|---|---|---|
| `a_set_is_what_is_counted` | matches, kept, deleted, new, broken, too large | the count of the set is `matched`; the ids are those |
| `a_set_of_any_test` | a `RecordTest` that is no condition; a stage; a rest | the set is what the count counts |
| `a_set_waits_for_the_count` | one chunk is not done; the pass was cancelled; it has failed | `None` each time |
| `a_set_is_small` | 3,000,000 matches of 3,000,000 | below 1 MiB, measured through `bytes` and by the allocator |

- [ ] Commit `feat: freeze the matches of a pass`

*Task 4: properties* (`pass_property.rs`): random files, filters and steps, with and without an index, with 1 and 4 threads: after each step the count, the marks, the listed records in both directions and `new_rows` equal those of a pass from the start over the same overlay (`adjusted counts equal counts made from scratch`, spec 18), and `kept` equals the rule of decision 20.

- [ ] Commit `test: compare adjusted counts with new ones`

**Decisions left to the package:** the form of the places of broken and too large records; when an old pass is given up.

**Pitfalls**

- `after_change` can be called while the old pass is taking a chunk in. Decide by its state under one lock, not by looking twice.
- `cancel` of a count (`view.open` cancelled): the new pass must stay stopped.
- `$line` of a touched record needs its number: the job must know it before the record is tested.
- The cost for views without changes: `benches/pass.rs` before and after, at most 2 % slower, or say so.

**Done when** all pass, the property test failed for each border that was broken by hand, and the bench is in the report.

**Model:** Opus. **Needs:** s1. **Branch:** `claude/p3-c-pass`.

## Package d: The writer

**Goal:** Save and Save as write a complete, right file or change nothing. This is the package that a reviewer attacks first, so its tests go through every step of a save, with every fault, and with a kill.

**Read first:** spec 11 whole; decisions 34 to 46; `CORE/src/save/target.rs` whole, after PR 118 (`Own`, `Temporary`, `delete_unfinished`); `CORE/src/source.rs` (`is_intact`, `has_grown`, `compare`, `identity`); `CORE/src/jsonl/index.rs`.

**Files:** those of the map.

**Interfaces.** Consumes: `Edits`, `Edit`, `SourceFile`, `Facts`, `has_grown`. Produces: `save`, `save_as`, `SaveStep`, `SaveWatch`, `Written`, `Counter`, `Counted` for g1; `delete_unfinished` covers the temporary files of a save too, for q. Tests use an `Edits` of their own (a list), so b1 is not needed.

**The order in `save`**, each step told to `watch.before` first:

1. `Compare`: the path is looked at with `compare`. `Changed` or `Gone`: `Error::Changed`. Grown: goes on with `may_grow` for lines, else `Changed`. On Unix path and open handle must have the same device and inode, else `Changed`. The time of the entry (`ctime`) of the handle is taken **now**, not when the file was opened: a `chmod` of yesterday must not block Save.
2. `Allow`: hard links (Unix), regular file, write-protection by its mode, the folder. `CannotReplace` with a sentence for each.
3. `Clear`: leftovers of this name whose lock is had are deleted. Before the next step, or one leftover on a full disk refuses every later save.
4. `Room`: `size` against `available_space` of the folder. Too little: `TooLittleSpace`. Not known: go on. **Now** the file is opened for appending, which shows whether this user may write it; nothing is written. On an overlay file system, as in a container, that copies a file of the lower layer up as a whole, so it stands behind the look at the room, and the time of the entry is taken again after it, from the path too.
5. `Create`: the temporary file with mode 0600. Unix: lock it, then look whether the name still leads to it; if not, or if the lock is held, take another name. This is done in `Target::create`, so the temporary file of an **export** is locked too, and no `Clear` of another bigjson takes it away. Windows: **no lock**, because locks there also stop the second handle of step 8 from reading; the file is opened with `share_mode(FILE_SHARE_READ)` instead, so nobody can delete or write it as long as it is written.
6. `Write(n)`, in parts of 1 MiB: bytes of the open handle and splices in turn. `Seen` of a change is compared before its splice is written: other bytes are `Changed`. For lines, `Counter` sees every byte; `wanted` and new records get their places. A read that finds fewer bytes than the file had: `Changed`.
7. `Sync`: the permission bits; as root the old owner and group, tried once; then `sync_all`. Windows: the writing handle is closed.
8. `Reopen`: a second handle for reading; the identity from it; its size is what was written. The `is_at` look of `Own`. On Windows this handle shares deletion and guards nothing until the rename: the folder's rights do.
9. `CompareAgain`: path and handle as in 1, and `ctime` must not have moved since the last taken state unless the size did; that of step 1 is the first one. When a time has moved and the size has not, look again up to 5 times, 1 ms apart, before that counts. Each of these is the **whole** look (path, device and inode, identity, `ctime`), not the size alone. With `may_grow`, when there are more bytes: copy them, and 7 to 9 again, at most 10 rounds. **When the file has grown since step 1, size, `mtime` and `ctime` of the handle are taken anew, and then all bytes that were copied from it are read once more** and compared with what was read the first time, by a hash for each part of 1 MiB: others are `Changed`. That is one more read, only for a file that grows while it is saved. **From then on the state that was taken anew is what step 11 compares with**, in place of that of step 1: or one line would excuse every later change.
10. `last_moment()`, **once**. It can wait for locks, and holds them until `save` returns. From here on `cancel` is not looked at.
11. `LastLook`: **`LastLook::at` is taken first**, then the look of 9 once more: `ctime` must not have moved since the state that 9 took last, unless the size has moved since then. When a further look was needed here and the file has grown, the copied part is read once more; otherwise nothing is read again. `Changed` ends the save. If lines have come, they are copied exactly up to `LastLook.size` and flushed. What comes after that look is not in the file, and step 14 finds it.
12. `Rename`. The system refuses: `Locked` for a sharing fault on Windows, else `Write`.
13. `SyncFolder`: its error is dropped.
14. `LookBack`: `LastLook::at` again; if it differs, `is_late`. Not `ctime`: the rename moves it. The result is `Written`.

Until 12 returns, every way out drops `Temporary`, which deletes the file. On Windows it deletes only after the writing handle is closed.

- [ ] The task list.

*Task 1: what is written* (`usage_replace.rs`).

| Test | Input | Result |
|---|---|---|
| `one_value_changes_and_every_other_byte_stays` | 5 MB of lines with odd spacing, `\r\n`, broken lines, bytes that are not UTF-8, a byte-order mark; no line end at the end; a record of 70 MiB; a pretty-printed document; a document with a syntax error at its end; one splice in each | bytes before and after the splice are the same, compared as a whole. **Acceptance 1** |
| `no_change_is_the_same_file` | no edits | the same bytes |
| `edits_at_the_borders` | at 0, at the end, two empty ones at one place, one over a border of the 1 MiB parts | the model |
| `a_file_without_a_last_line_end` | insert after the last, delete the last | still none |
| `places_are_translated` | `wanted` before, in, at the end of and behind splices; new records; 100,000 of them | the right places; `None` for a byte that is gone |
| `the_lines_are_counted_on_the_way` | random lines, blank ones, `\r\n`, a last one without an end, lines of 3 MiB | `Counted` gives the same index as a new `Lines` over the file: same chunks, numbers and searches |
| `the_progress_adds_up` | 10 MiB | goes up, ends with the size of the file |

- [ ] Commits `feat: write a file with its changes`, `feat: count lines while they are written`

*Task 2: every step fails.* A `SaveWatch` that gives an error, for each entry of `SaveStep::ALL` up to `Rename`, and for `Write` at the first, a middle and the last part.

| Test | Input | Result |
|---|---|---|
| `a_fault_at_any_step_changes_nothing` | an I/O error at step k | the file: the same bytes, inode, time and mode; the folder has no other entry; the error is the one of the table in spec 17. **Acceptance 4** |
| `a_fault_after_the_rename_is_no_fault` | an error at `SyncFolder`, at `LookBack` | `Written`, the new file |
| `a_cancel_at_any_step_changes_nothing` | `cancel` set in `before(k)` | up to `CompareAgain` as above, `Cancelled`; from `LastLook` on it is not looked at |
| `a_refusal_at_the_last_moment` | `last_moment` gives an error | as above |
| `a_real_full_disk` | a `tmpfs` of 8 MB, when the test may mount one; else it says that it was left out, and the hook does it | `NoSpace` |
| `too_little_room_is_told_before` | `free_space` one byte below and at the size | `TooLittleSpace` with both numbers and nothing created; written |

*Task 3: the file changes while it is saved.* The watch does it at step k, for every k.

| Test | Input | Result |
|---|---|---|
| `a_change_in_place_is_found` | other bytes of the same length, with a new time; **the same with the time put back**; at each k up to `LastLook` | `Changed`; **the other program's bytes stay** |
| `a_change_while_the_last_moment_waits` | a gate in `last_moment`; the file is changed there; lines are appended there | `Changed`, the other program's bytes stay; the lines are in the new file |
| `the_last_moment_comes_once` | a writer that never rests, `may_grow` | one call |
| `a_quiet_change_before_the_save` | 8 bytes in the middle with the time put back, before `Compare`: at a changed place, elsewhere; and with a longer end | `Changed` through `Seen`; saved, and the other program's bytes are in the new file; the same two |
| `another_file_takes_the_name` | a rename onto the path at each k up to `LastLook`, and before the save; also a file of the same size and time | `Changed`; that file stays |
| `a_change_and_a_line_during_the_save` | at `Write`: a byte in the copied part and a line at the end | `Changed`; the other program's bytes stay |
| `a_line_and_later_a_quiet_change` | a line at `Write`; then one byte in the copied part in `last_moment`, and no line; the same byte during the second reading | `Changed`, both times; the other program's byte stays |
| `a_rewrite_and_a_line_at_the_last_look` | in `last_moment` a byte in the copied part, and a line 2 ms later | `Changed`; the byte stays |
| `a_log_that_grows_is_not_changed` | a program that appends without a rest, 400 saves of 2 MB | none is refused (without the further looks about 10 were) |
| `a_changed_right_is_no_change` | `chmod` before the save; during it | saved; `Changed`, and saved the next time |
| `what_is_written_too_late_is_told` | a line into the old handle after the last copy and then nothing more; at `Rename`; at `LookBack`; after `save` | `is_late` for the first three; `LastLook::at` differs for the fourth |
| `the_file_is_cut` | half of it, at `Write` | `Changed`; no byte of it is lost by us |
| `the_file_grows` | a line more, at each k; with and without `may_grow`; a document; a writer that never rests | with it all lines that were there at the last look are in the new file, behind new records that were put at the old end; without it, and for a document, `Changed`; it ends after 10 rounds, and the new file is the exact start of the old one with its changes |
| `the_name_is_taken_away` | the file is deleted | `Changed`, and it is not made again |
| `somebody_takes_the_temporary_name` | another file under it, before `Reopen` | a fault; that file stays; the original too |

*Task 4: a kill at every step* (`replace_kill.rs`). The test starts itself again as a child (`std::env::current_exe`, a variable that names the step); the child ends with `abort` in `before(k)`.

| Test | Input | Result |
|---|---|---|
| `a_kill_at_any_step_leaves_the_old_or_the_new_file` | each k, `Write` at three places | before and at `Rename`: the old file, byte for byte; at `SyncFolder` and `LookBack`: the complete new one; never anything else under the name |
| `the_next_save_clears_up` | after each kill, a save that goes through | the folder has the file and nothing else |
| `a_leftover_does_not_block_a_save` | `free_space` of the watch is the room minus what the folder holds, with a leftover of the size of the file | saved: `Clear` came first |
| `nobody_takes_a_new_temporary_file` | two threads make 10,000 of them while a third clears up | each still has its file |
| `a_lock_that_cannot_be_had` | a lock that fails with "not supported", from a hook | the leftover stays, the save goes on |
| `a_running_export_keeps_its_file` | an export that waits; another process saves a file of the same name in that folder | the export ends well |
| `a_temporary_file_in_use_stays` | a child that waits in `Write` while another process saves a file of the same name | its temporary file stays; both end well |
| `only_our_leftovers_go` | `.a.jsonl.bigjson-1.tmp`, `.a.jsonl.bigjson-0123456789abcdef.tmp.bak`, a folder and a link of the right name | all stay |

- [ ] Commits `feat: name each step of a save`, `test: fail, change and kill at every step of a save`

*Task 5: links, rights, Save as.*

| Test | Input | Result |
|---|---|---|
| `a_link_stays_a_link` | a symbolic link to the file in another folder; the caller gives the canonical path | the link leads to the new file; the temporary file was in the folder of the target |
| `two_names_are_refused` | a hard link | `CannotReplace`, "This file has 2 names…" |
| `the_bits_stay` | 0644, 0600, 0755, set-user-id | the same; without the set-user-id bit |
| `a_protected_file_is_refused` | mode 0444, looked at by its mode, also as root; a file that opening for appending refuses (a hook) | `CannotReplace` |
| `the_owner_stays` | as root, a file of user 1000; the system refuses (a hook) | the same owner and group; saved all the same |
| `save_as_leaves_the_old_file` | another folder; exists with and without `overwrite`; the path of the file itself through a link; a link to a pipe or a device | the old bytes and time; `Exists`; refused; refused |
| `save_as_of_a_lost_file` | the file was deleted, replaced, has grown, has grown and was moved away; was changed in place | written from the open handle, asked with `is_intact` and `has_grown` and never through the path; `Changed` |

- [ ] Commit `feat: save under another name`

**Decisions left to the package:** the size of a part; whether `clone_file` or `copy_file_range` is used through `std::io::copy` for long untouched ranges (only if the lines need not be counted).

**Pitfalls**

- The time between the last look and the rename stays open, and so does everything that is written into the old file later. Do not say otherwise in a comment.
- On an overlay file system the old handle can go on reading the lower layer after the file was opened for writing by anybody. Compare what the path says and what the handle says; when they differ, `Changed`.
- What is behind `cfg(windows)` is compiled for `x86_64-pc-windows-gnu` and **not run**. Say so in the report, for each step.
- `Temporary` deletes on drop. After the rename its name belongs to nobody: `forget` before anything that can panic.
- A test that looks at "the folder has no other entry" must do so after the error came back, and again after a second look for the lock file, if one was made.
- Two saves of two files of the same first 100 bytes of name have leftovers that look alike: the lock decides, not the name.
- `available_space` of a folder that is gone is an error: it is `Create` that reports it.

**Done when** all pass, the reviewer's list "step × fault" is in the report as a table with a result in every cell, and `benches/save.rs` has 1 GB with one change and with a change in every record, beside a plain copy of the same file with the same flush, with the time of each step of a save ("Beside phases 4 and 5").

**Model:** Opus. **Needs:** s1, PR 125. **Branch:** `claude/p3-d-writer`.

## Package e: Exports and the profile in the core

**Goal:** every export, query, preview and profile sees the records as they look now, and the bytes of a file without changes do not differ from today.

**Read first:** spec 11, "Export", 11a, 8 "Field profile"; `save/ordered.rs`, `ordered/{desk,work,preview}.rs`, `save/records.rs` after PR 119; `profile/sample.rs`.

**Files:** those of the map.

**Interfaces.** Consumes: `Laid`, `RowsInOrder` (tests bring their own), `InOrder`, `new_rows`. Produces: `Ordered.laid`, `export_rows`, `first_of_rows`, `profile_over` for p.

- [ ] The task list.

| Test | Input | Result |
|---|---|---|
| `an_untouched_file_gives_the_same_bytes` | all tests of exports that exist, through the new functions | the same |
| `deleted_records_are_left_out` | JSONL and array; the first, the last, all | valid outputs; the counts |
| `kept_records_are_left_out` | a row with `is_kept` | not written |
| `new_records_stand_at_their_places` | in all four formats and with a query | the order on the screen; `$line` is missing for them |
| `a_query_reads_the_text_of_now` | a set, rename and bulk set of a field that the query names | the new values; the number of records in `skipped` and `failed` |
| `an_edited_broken_record` | a broken one that is mended; a good one that is replaced; both formats | left out only while it is broken |
| `outputs_are_the_same_on_every_number_of_threads` | 1, 2, 8 threads, 50,000 records, a tenth of them touched | the same bytes |
| `the_preview_is_the_start_of_the_export` | with changes in the first records | equal |
| `the_profile_counts_what_is_there` | a bulk rename, a deleted record, new records in a small file (`whole`) and in a large one | the fields of now; `whole` only when every record is in it |
| `memory_stays_within_its_limit` | records of 64 MiB, touched | the limit of today, measured |

- [ ] Commits `feat: export records with their changes`, `feat: run a query over pending changes`, `feat: take the profile of records with their changes`

**Decisions left to the package:** whether new records of a chunk are made by the thread of that chunk or by the desk.

**Pitfalls:** an export holds its `Laid` to its end, and must not hold the pass of an older `rev` longer than it needs. A record whose text now has line ends (from a document) is written on one line, as today.

**Done when** all pass and `benches/{export,query}.rs` are at most 2 % slower without changes.

**Model:** Opus. **Needs:** c. **Branch:** `claude/p3-e-export`.

## Package r: Rows

**Goal:** windows, rows and opened values with changes, in both directions, with new records at their places.

**Read first:** spec 6, "How much of a record is sent", 7; `doc.rs` (`draw`, `read_value`), `doc/show.rs`; `container.rs`; `pass/search.rs`.

**Files:** those of the map.

**Interfaces.** Consumes: `Laid`, `Search::is_kept`, `new_rows`, `Container::records`. Produces: `rows`, `RowSearch`, `draw_row`, `read_row`, `every_row`, `matching_rows` for f2 and p.

- [ ] The task list.

*Task 1: windows.*

| Test | Input | Result |
|---|---|---|
| `new_records_stand_between_the_others` | new ones at the start, after record 3 (two of them), after the last | forward and backward give the same order |
| `a_window_starts_at_a_new_record` | `RowPlace::New`, inclusive and not, both directions; an id that is gone | right; `BadId` |
| `a_window_ends_between_two_new_records` | counts of 1 to 5 over such a place, then the next window | nothing twice, nothing left out; `end` only when nothing follows |
| `an_empty_container_can_have_new_records` | insert into `[]` and an empty file | they are found from any fraction |
| `a_search_gives_what_is_listed` | matches, deleted, kept, new, new and kept | `mark` and `is_kept` of each |

- [ ] Commit `feat: find rows with their changes`

*Task 2: texts.*

| Test | Input | Result |
|---|---|---|
| `a_row_shows_the_text_of_now` | set, rename, bulk; a value behind the first 4 KiB | the text, `bytes`, `cut`; `changed` with the paths, the last of doubled names |
| `a_new_name_of_a_member` | a member of the object on the screen is renamed | `key` is the new name |
| `a_deleted_row_shows_what_was_there` | edited, then deleted | the text of before the delete |
| `a_value_is_read_from_the_text_of_now` | `read_row` with a path that exists only now; one that is gone; `full` | the value; `BadId`; up to 16 MiB |
| `a_large_record_with_changes` | 70 MiB with a set in its first and one in its last MiB; a bulk change over it | drawn at once with the first; opened with both; the memory of today |
| `too_many_places` | 1,000,000 and 1,000,001 splices in one record | opened; `TooLarge`; the row is drawn both times |

- [ ] Commit `feat: draw and open records with their changes`

*Task 3: properties* (`rows_property.rs`): any chain of windows, forward and backward, of any size, gives the list of a model.

- [ ] Commit `test: compare windows with a model`

**Decisions left to the package:** how `draw` and `read_value` take a text that is no part of the file (a `ReadAt` with a span, so that both cases go one way).

**Pitfalls:** a hostile page asks for 200 windows around 100,000 new records at one place: each costs what it shows, not 100,000. `CHANGED_PATHS_MAX`: with more, `changed` is the empty path.

**Done when** all pass and drawing a window without changes costs what it did (`benches/index.rs`).

**Model:** Opus. **Needs:** c. **Branch:** `claude/p3-r-rows`.

## Package f1: The requests of changes

**Goal:** the requests `change.*` for single records and `container.find` work, in order, within their limits, whatever a page sends. Views do not follow yet: that is f2.

**Read first:** decisions 5 to 14, 28 to 33; `files/pending.rs`, `session/{requests,tab}.rs` after s1.

**Files:** those of the map.

**Interfaces.** Consumes: `Changes`, `Overlay`, `next_may_begin`. Produces: `Files::change`, `File::laid`, `changes.updated`. It calls `Hub::follow_change` in each step and `filter::bulk_step` for a bulk change; both are stubs until f2.

**One step:** the handler checks what it can without a lock; a thread for blocking work calls `Files::change`, whose beginning s1 has written: it takes `steps`, puts the `Cancel` into `preparing`, and refuses with `saving` or `changed` before anything is read; the closure reads the request into a `Step`; `prepare`; the sum of bytes of all files against `PENDING_MAX_BYTES`; then under the hub: is the file still open, not saving, not changed on the disk; `apply`; the new `PendingNow`; `follow_change`; the answer; `changes.updated` to all; `files.updated` when the count of the file goes from or to 0.

- [ ] The task list.

*Task 1: single changes* (`tests/changes.rs`).

| Test | Input | Result |
|---|---|---|
| `each_kind_goes_round` | set, rename, replace, insert, duplicate, delete, in a list, an object, a document | the answer, the event, the entry in `change.list`, `pending` in `files.updated` |
| `every_refusal_has_its_code` | each `Refused`, `bad_id`, `container_gone`, `not_open`, `too_large` | the code and the sentence; `rev` as before, no event |
| `the_answer_comes_before_the_events` | the tab that asks | answer, `changes.updated`, `files.updated` |
| `undo_redo_revert_discard` | in a row; on an empty list | the counts and flags; "nothing to undo" is an empty answer without an event |
| `the_list_is_cut_and_goes_on` | 1,001 changes; `before` | 1,000 and `older: 1`; the last one |
| `an_answer_fits_a_message` | 1,000 changes with texts of 1 MiB | each cut after 400 characters; below 2 MiB |
| `find_gives_the_path_in_the_file` | after an insert before it, after a rename above it; a new value | the path of the file; `container_gone` |

- [ ] Commit `feat: take changes from the page`

*Task 2: order, limits, slow pages.*

| Test | Input | Result |
|---|---|---|
| `a_tab_that_reads_nothing` | 250 changes, a second tab that reads nothing | its outbox has one `changes.updated`, with the union of the ids; at 1,001 ids `null` |
| `changes_at_the_limit_of_memory` | the limit from the hook, 8 MiB; texts over two files; undo; close | refused with the sentence; memory measured; room again after closing one file, not after undo (redo keeps it); the hook left out: the limit is `PENDING_MAX_BYTES` |
| `a_step_ends_with_its_tab` | a long `prepare` (a gate); the tab closes, `cancel`, the file closes | the step ends, nothing has changed, `steps` is free |
| `requests_of_every_kind_at_once` | 250 requests of 8 tabs in random order, among them close and reload | every request has one answer; the end state is that of the list of steps in the order of `seq` |
| `a_step_never_begins_while_saving` | a hook sets `saving`; `change.add` with a text of 1 MiB | `saving`, and the file was not read (counted) |

- [ ] Commits `feat: join the events of a slow tab`, `test: send changes from hostile pages`

**Decisions left to the package:** which thread prepares (a place of its own in `Work`, or `run`).

**Pitfalls**

- Never wait for `steps` under the hub.
- A step on a file that is changed on the disk is refused with `changed`; on one that is gone or replaced it is taken, because the open handle still has the old bytes and Save as works.
- `Hub::tell_all` drops into outboxes: merging `changes.updated` is a new kind of `Topic`. Look at how `FileChanged` with `grown` adds up what waits (`Event::after`).
- From the review of s1: `Files::change` takes the file first and then waits for `steps`; after a reload it can hold the steps of a state that is gone although the id is still open. Under the hub, compare with `is_open_state`, not by id, or the change is lost while the answer says that it was made. `change.list` also needs `steps`, so it belongs on a blocking thread.

**Done when** all pass.

**Model:** Opus. **Needs:** b1. **Branch:** `claude/p3-f1-requests`.

## Package f2: Views follow changes

**Goal:** every view in every tab shows the records as they look now, with the right count, after every step; and bulk changes are taken.

**Read first:** decisions 15 to 24; `files/{hub,passes}.rs`, `session/{filter,windows,records}.rs`; package c; `tests/filter.rs`.

**Files:** those of the map.

**Interfaces.** Consumes: f1, `rows`, `RowSearch`, `after_change`, `differs_from`, `freeze`. Produces: `Hub::follow_change`, `filter::bulk_step`, views that hold `(Laid, rev)` for p and g1, `Hub::replace_saved`: a running export goes on over a save (decision 26).

- [ ] The task list.

*Task 1: windows, counts* (`tests/changed_views.rs`, `tests/filter.rs`).

| Test | Input | Result |
|---|---|---|
| `each_kind_is_seen` | set, rename, replace, insert, duplicate, delete, in a list, an object, a document | `view.window` and `record.get` with `state`, `changed`, the text; `view.count` after `changes.updated` |
| `two_tabs_see_the_same_records` | two tabs, two filters, two containers; a change in one | both get the event; both windows are those of a view that was opened anew. **Acceptance 2** |
| `a_window_that_waits_goes_on` | a search under way, then a change ahead of it | its records are of one `rev`, which `view.records` names; never two states in one answer |
| `one_edit_never_restarts_a_count` | done; an edit | one `view.count` with `done: true`; no `done: false` |
| `one_edit_after_a_bulk_change` | 1,000,000 records changed at once, then one edit, 4 views | one record read for each view (counted by the source) |
| `a_stage_and_its_rest_follow` | an edit moves a record from one to the other | both counts |
| `an_index_still_answers` | a field index as in `tests/indexes.rs`; edits, undo | the same as without it; the index files are not touched |
| `growth_with_changes` | the file grows; with a touched last record without a line end | the changes stay, the new records are there; `file.changed` with `changed` |

- [ ] Commit `feat: keep views right after a change`

*Task 2: bulk changes.*

| Test | Input | Result |
|---|---|---|
| `a_bulk_change_needs_the_whole_count` | while counting; when done; after `cancel` | `counting`; taken; `counting` |
| `a_view_that_is_behind_cannot_bulk` | tab B adds a bulk change on its view right after tab A has changed the file | the set is that of the newest `rev` under `steps`; the numbers in the event say so |
| `a_million_records_change_at_once` | 1,000,000 lines; bulk set, undo, redo, revert | each ends; the count is right; the memory is below 100 MiB above that of before. **Acceptance 3**, without the save |
| `hostile_views` | 250 tabs with a view each, 100 steps in a row; a view that is closed during a step; one that is opened during a step | the memory of the passes stays within its limit of today; every view that is left is of the last `rev` |

- [ ] Commit `feat: take bulk changes`

*Task 3: an export and a save.* `replace_saved` ends views and windows as a reload does, and leaves exports alone.

| Test | Input | Result |
|---|---|---|
| `an_export_goes_on_over_a_save` | an export at a gate; `replace_saved` called by the test; then a second one | the bytes of the start; the old file is closed when the last export has ended |
| `an_export_ends_with_its_file` (exists) | reload, close | `not_open`, as today |

- [ ] Commit `feat: let an export outlive a save`

**A leftover that belongs here:** a file of lines that was rewritten in place can answer `bad_id` in `view.window` instead of `changed` (`session/windows.rs`). Test: `a_rewritten_file_says_changed`.

**Decisions left to the package:** how a view that is being opened learns of a step in between.

**Pitfalls**

- `share` and `checked` of a view with new records must not go above 1 and `total`.
- `let_go_of_file` tells the passes to forget the containers of a file. After a save an export still needs its own.
- From the review of s1: `View` is built in `open_view` and in the tests of `filter.rs`; `Filter::open` is also called from `export/command.rs` (p's), so keep its form or add a second function.

**Done when** all pass. **This is the first package that proves a part of acceptance point 3** (add and undo); g1 proves the save. Before wave 5 nothing of that point is proven but the speed of a prototype.

**Model:** Opus. **Needs:** f1, b2, r. **Branch:** `claude/p3-f2-views`.

## Package p: Bulk preview, exports and the profile in the server

**Goal:** what leaves the server besides rows is right with pending changes: previews, exports, queries, the list of changes as a file, the profile.

**Read first:** decisions 18, 25 to 27; `session/{query,export}.rs`, `export.rs` after PR 119, `files/profiles.rs`.

**Files:** those of the map.

**Interfaces.** Consumes: `File::laid`, `export_rows`, `first_of_rows`, `Ordered.laid`, `profile_over`, `text::act`. Produces: `bulk.preview`, `changes.export`; the body of `Files::profile_again`, which f1 calls after a bulk change and g1 after a save.

- [ ] The task list.

| Test | Input | Result |
|---|---|---|
| `a_preview_shows_the_first_three` | each action; none of the first 1,000 matches has the field | `count`, `complete`, `before`, `after`, cut after `CHANGE_TEXT_MAX_CHARS`; deleted records skipped; at most 1,000 records looked at |
| `a_preview_of_a_wrong_action` | a path that does not parse; a text that is no JSON | `change_refused` with the sentence |
| `a_newer_preview_ends_the_older` | two in a row (a gate) | `cancelled` for the first |
| `the_preview_is_what_the_change_does` | 200 random actions and records | `after` equals the record after `change.add` |
| `an_export_has_the_changes` | all formats, with a query, to a path and as a download | the records as they look; deleted and kept ones not |
| `an_export_keeps_the_state_it_began_with` | changes, undo and a bulk change while an export waits at a gate; the file is changed in place | the bytes of the start; `changed`. With a save: f2 and j |
| `an_export_never_writes_over_an_open_file` (exists) | with changes. After a Save as: j | `write_failed` |
| `the_changes_leave_as_json` | names and texts with every kind of character; 100,000 changes; the file has changed on the disk | valid JSON with full texts, `seq` in order, and the bulk actions with their filter; written as a stream, the memory measured |
| `the_command_knows_no_changes` | `bigjson export` beside a running server with changes | the file on the disk |
| `the_profile_follows_a_bulk_change` | bulk set, undo, redo, revert of it, discard with one in it; a single set | `profile.ready` to all tabs once each; none for the single one |
| `a_profile_is_of_one_state` | a bulk change while a profile is being taken | the profile of the last state comes last |

- [ ] Commits `feat: show what a bulk change does`, `feat: export records with pending changes`, `feat: export the list of changes`, `feat: take the profile again after a bulk change`

**Form of `changes.export`:** `{"file": path, "size", "mtime", "changes": [...]}`; each change as in `change.list`, with the full texts in place of the cut ones. Name of the download: `<name>.changes.json`.

**Decisions left to the package:** nothing of weight; whether the profile waits a moment for a second undo.

**Pitfalls:** `bulk.preview` is typed text: it goes through `Typed`, like `analyze`, or 250 of them take all threads.

- From the review of s1: the `MakeProfile` hook knows no `Laid`, and `testing.rs` belongs to g1, which runs beside p.

**Done when** all pass.

**Model:** Opus. **Needs:** f2, e. **Branch:** `claude/p3-p-outputs`.

## Package g1: Save in the server

**Goal:** Save from the page: refused when it must be, safe at every step, and afterwards every tab is where it was.

**Read first:** decisions 28, 29, 34 to 46, 56; package d; `files.rs` `put_back`, `read_again`, `files/{watch,indexes}.rs`; the 2x plan, "Following a file that was read again".

**Files:** those of the map.

**Interfaces.** Consumes: `save`, `LastLook`, `Overlay::{edits,size_after,path_after}`, `Files::file_of`, `Hinted`, `Hub::replace_saved`, `next_may_begin`, `no_place_to_save` (a stub until g2). Produces: `save_file`, `saving_names`, `stop_saves`, `Work::saves_ended` for q; the inner function that puts a written file into the hub, for g2; `Hooks::save_watch` is used.

**A save:** `File::begin_save` waits for `steps`, refuses with `saving`, and sets it; the `Saving` that it gives clears it again in every way out. Look (open, something pending, not a copy, disk state, growth); `next_may_begin`. Write, with progress. **`last_moment`**, called once by the writer: take `in_one_step`, then `steps_of_save`; still open, still this state, not told to stop, still no copy and still the same session. It hands the two locks to a guard that lives until `save` has returned and the hub has the new file. The hub itself is taken only after the rename: a disk that hangs there holds up steps and closes, and no window. After the rename: `file_of` the new source and the counted lines, `replace_saved` with the same id, `rev` + 1, an empty list; the stages follow; the answer; `save.progress` with `done` and the anchors of each tab; `files.updated`. Then the session entry, the new indexes, the profile, the watcher. **Then the old handle is kept for 10 seconds** (the clock comes from `Hooks`), looked at once more with `LastLook::at`, and closed; `is_late`, then or at once, sends `save.late`.

- [ ] The task list.

*Task 1: save* (`tests/saving.rs`).

| Test | Input | Result |
|---|---|---|
| `a_saved_value_is_in_the_file` | one set, `save` | the bytes; the event order: answer, `save.progress` with `done`, `files.updated`; `pending: 0`; undo has nothing |
| `every_fault_keeps_the_changes` | the hook fails each step of a save up to `Rename` | the code of spec 17; the file as before; the list, the count, undo and the views as before; a second save goes through. **Acceptance 4** |
| `a_save_can_be_stopped` | `cancel` at each step of a save, at `Rename` too; before the save has its turn | one answer: `cancelled` up to `CompareAgain`, with `save.progress` and `failed` to the other tab; at `Rename` the answer of a save that is done |
| `nothing_changes_while_saving` | each `change.*`, `save`, `save.as`, close, reload, rebuild while a gate holds `Write` | `saving`; windows, filters and exports work meanwhile |
| `progress_is_told_ten_times_a_second` | the injected clock | at most 10; the last one always |
| `anchors_find_the_same_record` | records inserted and deleted before it; `keep` with 1,000 ids; the anchor deleted; a zoomed list; one that is gone | the new ids; the next record; the new path; `container: null` |
| `a_million_records_are_saved` | bulk set over 1,000,000 | right against an independent reader; memory below 300 MiB. **Acceptance 3** |
| `after_a_save_all_is_one_file` | save, edit, save, 20 times | the model; one entry in the folder; handles counted: no old one stays |
| `a_failed_look_after_the_rename` | `file_of` fails for the new file (too many handles) | the save counts as done; the file is read again by the way of a reload; the changes do not come back |
| `a_save_goes_on_without_its_tab` | the tab that asked is closed at `Write` | the file is saved; the other tab gets `done` |
| `a_save_of_nothing` | no change is pending | the file as it is; nothing is written, no step of a save is told |
| `a_disk_that_hangs` | a gate at `Rename` | windows, counts and other files go on in all tabs |
| `the_real_edits_are_written` | the files of d's first test, with one change of each kind through `change.add` | the model; every untouched byte the same |
| `windows_says_no` | `IS_SAVE_TRIED` is false (a hook) | `cannot_replace` with the sentence; nothing is written |

- [ ] Commits `feat: save a file in its place`, `feat: lead each tab back to its place after a save`

*Task 2: the disk* (`tests/{saving,watch}.rs`).

| Test | Input | Result |
|---|---|---|
| `a_changed_file_is_not_saved` | changed, replaced, deleted by somebody | `changed`; `file.changed` with `canSaveAs` false, true, true |
| `a_change_that_nobody_noticed` | the watcher is off; the file is changed; `save` | `changed`, found by the look of the save itself |
| `a_file_that_grows_is_asked_about` | a line appended before the save; one appended while a gate holds `Write`; without and with `force` | `busy` with the sentence, both times (`Changed` of the writer is looked at again: grown or changed); saved, with both lines |
| `the_watcher_knows_our_own_save` | save | no `file.changed`, no banner |
| `changes_on_a_changed_file` | edits, then a change in place | the list stays and can be exported; `reload` with `drop` empties it |
| `a_change_while_a_step_is_prepared` | a `prepare` that waits at a gate, `save`; the file is changed; the gate opens | the save waited, then `changed`; the other program's bytes stay |
| `what_comes_too_late_is_told` | a program holds the old file and writes at the rename; 5 s after it; never | `save.late` once, to all tabs; the same; none. The old handle is closed after 10 s of the injected clock |

- [ ] Commits `feat: tell a save about a file that has changed`, `feat: tell what another program writes too late`

**Decisions left to the package:** how the old state's handles go when a slow reader holds them; whether `save.progress` of a small file is sent at all before `done`.

**Pitfalls**

- The guard with the two locks lives on the thread that writes. A second call of `last_moment` would lock a `Mutex` that this thread holds; the writer calls it once, and a test of d says so.
- A panic between the rename and the hub must not leave `saving` set: `Saving` is held to the end.
- The handler asks `app.read_only` once more before it does anything.
- `mtime` in whole seconds on some file systems: our own save within the same second as the open must not look like "nothing changed".
- From the review of s1: `begin_save` takes the file first and then waits for `steps`, as `Files::change` does: after a reload it can note the save at a state that is gone. Check `is_open_state` after it. `last_moment` holds `in_one_step` until `save` returns: with a disk that hangs at the rename and a session switch, everybody waits; test `a_disk_that_hangs` with a switch and closes. Take the test handle yourself, and say what happens when `file_of` fails after the rename.

**Done when** all pass.

**Model:** Opus. **Needs:** f2, d. **Branch:** `claude/p3-g1-save`.

## Package g2: Save as, copies and sessions

**Goal:** Save as, no save into a file that bigjson will delete, and a session that follows its file.

**Read first:** decisions 41, 42; spec 14, "Standard input" and the copies, 14a "Copies in a session"; `files/restore.rs` (`stand_in`, `path_in_session`), `files/switch.rs` (`is_copy`), `browse/upload.rs`.

**Files:** those of the map, and `files/save.rs` and `server/testing.rs`, which g1 has left, and `session/requests.rs` for `Context::stub`.

**Interfaces.** Consumes: g1's inner function, `save_as` of d. Produces: `save_file_as`, `no_place_to_save`.

- [ ] The task list.

*Task 1: Save as* (`tests/save_as.rs`).

| Test | Input | Result |
|---|---|---|
| `save_as_moves_the_file` | a new path; exists; `overwrite`; its own path; one that is open; outside `--root`; a folder that is gone | the same id with the new path and name; `exists`; done; refused twice; `outside_root`; `write_failed` |
| `a_target_that_is_opened_meanwhile` | another tab opens the target, also through a link or a second name, while the save writes | refused in `last_moment`, by device and inode on Unix, else by path; that file stays |
| `save_as_with_nothing_pending` | | written: the user wants a copy there |

- [ ] Commit `feat: save under another name`

*Task 2: copies.*

| Test | Input | Result |
|---|---|---|
| `piped_data_is_saved_elsewhere` | standard input, ended and arriving; without and with a session | `cannot_replace` with the sentence, except with a session and ended: there Save works; Save as works in all four |
| `a_dropped_copy_is_saved_elsewhere` | a dropped file without a session; with one; then "Clear the copies" from a second bigjson; then the file is closed | `cannot_replace` with the reason, both times; what Save as has written is not touched |
| `a_file_with_a_copy_in_the_session` | a session is made from open files, so that `stand_in` is set; `save` | `cannot_replace`; Save as |
| `a_session_is_made_while_a_save_writes` | a gate at `Write`, `session.create` with `current` | the save ends in `last_moment` with `cannot_replace` when the file has become a copy, else it is done for the new session |

- [ ] Commit `feat: never save into a copy that goes away`

*Task 3: sessions.*

| Test | Input | Result |
|---|---|---|
| `a_session_follows_a_save` | a session with filters, stages, places, an index; save; save as; end, open again | all there on the new file; the indexes are built again; changes are not in the state |
| `a_kill_after_the_rename` | the hook ends the program (a child) before the session is written; open the session | the file is found as one that has changed; nothing is damaged |

- [ ] Commit `feat: follow a saved file in the session`

**Decisions left to the package:** the sentences for each kind of copy.

**Pitfalls:** `is_copy` goes by the path in the folder of copies; look at what a link to such a file does. The state of a session is written after the swap, so a kill between them must be harmless.

**Done when** all pass.

**Model:** Opus. **Needs:** g1. **Branch:** `claude/p3-g2-save-as`.

## Package q: Quitting and leaving

**Goal:** bigjson never ends, and never leaves a session, with pending changes that nobody was asked about.

**Read first:** spec 13 ("The server runs until Ctrl+C"), 14a "Switching"; decisions 31, 47 to 49; `server/program.rs` after PR 118; `files/switch.rs`; `npm/launcher/bin/bigjson.js`; `tests/start.rs`.

**Files:** those of the map.

**Interfaces.** Consumes: `Tab::{was_asked,knows_of}`, `unsaved_names`, `saving_names`, `stop_saves`, `saves_ended`, `delete_unfinished`. Produces: the behaviour.

- [ ] The task list.

**The rule is a type of its own**, `Ending` in `server/program.rs`: it gets each interrupt with the time and what is pending or being saved, and says "ask with this text", "ignore" or "end". The rows with a clock or a gate below test it, and the server in the process of the test (`tests/support/server.rs`, `Hooks`). The others run the real program; "during a save" there is a file of 300 MiB.

| Test (`tests/quitting.rs`, and in `program.rs`) | Input | Result |
|---|---|---|
| `without_changes_one_interrupt_ends` | Ctrl+C | code 0, as before |
| `with_changes_it_asks_first` | a change, Ctrl+C | the line with the name; it runs on, windows work |
| `the_second_interrupt_ends` | then the clock past the pause, Ctrl+C | code 0; the file is as it was |
| `one_interrupt_that_comes_twice_is_one` | two within 500 ms of the question (the clock stands still) | it runs on |
| `after_the_changes_are_gone_one_is_enough` | asked; then undo; Ctrl+C | code 0 |
| `during_a_save_it_says_so` | a gate at `Write`, two interrupts; and the real program | the line; then the file as before, no temporary file, code 0 |
| `a_save_that_cannot_be_stopped_ends_first` | a gate at `Rename` | the new file is complete |
| `a_system_that_asks_is_obeyed` | SIGTERM and SIGHUP with changes and during a save | ends within 2 seconds, no temporary file |
| `many_and_odd_names` | 12 files with changes; names with a line break, U+202E, an escape sequence | the first 10 "and 2 more"; cleaned by `printable` |

`a_second_interrupt_changes_nothing` (`tests/start.rs`) stays as it is: without changes the second one does nothing.

| Test (`tests/switching.rs`) | Input | Result |
|---|---|---|
| `leaving_asks_for_pending_changes` | open, make, leave, delete a session with changes in one and in three files | `busy` with the sentence of `question_for`; with `force` done |
| `a_name_with_a_full_stop` | a file `a. b.jsonl`, and a session that cannot be written | the whole name is in the sentence: `with_unsaved` cuts at the first ". " today |
| `leaving_while_saving` | a gate at `Write`; without and with `force` | `busy`, "a.jsonl is being saved…"; the save is stopped first, its file is whole |
| `an_export_and_changes_are_told_together` | both | one sentence with both |
| `a_yes_is_for_the_question_that_was_asked` | tab A hears `busy` because of an export; tab B makes a change; A sends `force`; then again | `busy` with the new sentence, nothing is closed; done. The same when B only changes more of a file that A was asked about |
| `a_force_without_a_question` | `force` in the first request, with changes; without any | `busy`; done |
| `a_session_that_cannot_be_written` | alone; with changes; with an export | the code `unsaved`; the message names both reasons |

**A leftover that belongs here:** `session.save` does not look at the length of the query of a place (`session/saved.rs`). Test: `a_place_with_a_query_that_is_too_long`: above the limit the query is left out, the place stays.

- [ ] Commits `feat: ask before quitting with pending changes`, `feat: ask before a session is left with pending changes`, `fix: leave out a query of a place that is too long`

**Decisions left to the package:** the texts beyond those of decision 47.

**Pitfalls:** the question goes to standard error, like every problem; the link line on standard output stays the only one there. The end of the program waits for `saves_ended` with a limit, then calls `delete_unfinished`; `Left::Finishing` means that the rename is under way: wait for it.

- From the review of s1: `switch_to` with `force` does not wait for `steps`.

**Done when** all pass, also through the launcher (`npm/test/launcher.test.mjs` runs as before).

**Model:** Opus. **Needs:** g1. **Branch:** `claude/p3-q-quitting`.

## Package w: Tab state

**Goal:** everything that can be done with changes can be done through `session.changes`, in every order of answers and events; the rows on the screen follow without a jump.

**Read first:** `web/src/{session,files,windows,stages}.ts` after s2; decisions 7 to 10, 19 to 24, 43, 44, 52; `web/test/stages-session.test.ts` for the form.

**Files:** those of the map.

**Interfaces.** Consumes: `ChangeHost`, the protocol. Produces: `Changes`, `Pending`, `Editor`, `Windows.refresh`, `TabPlace.moveTo` for h, i, k, m. Tests use the fake backend of `web/test/backend.ts`; v is not needed.

- [ ] The task list.

*Task 1: windows of another `rev`* (`windows.test.ts`).

| Test | Input | Result |
|---|---|---|
| `a touched record is asked for again` | `refresh(5, ['0'])` | one window for the part that holds it; the row stays until the new one is there |
| `any record` | `refresh(5, null)`; several places | the part on the screen; the others only when they are shown |
| `an answer of an older state is dropped` | an answer with `rev` 4 after `refresh(5)` | not shown; asked again once |
| `an answer of a newer state` | `rev` 6 before its event | shown; the later event asks for nothing twice |
| `a pending window of an older state` | `view.records` with an older `rev` | dropped, asked again |
| `new and deleted rows keep the place` | a record is inserted above the top line; the pinned line | the pinned line stays at its height |
| `what is open stays open` | folds, openings in parts, of a record that is not touched, and of one that is | kept; asked again |

- [ ] Commit `feat: show records again after a change`

*Task 2: the actions* (`changes.test.ts`).

| Test | Input | Result |
|---|---|---|
| `save waits for the change before it` | `add`, then `save` at once; `add` is refused | `save` is sent only after the answer; also after a refusal, which was told (`Editing.commit` is what stops a save over a wrong text) |
| `a change reaches the server once` | `add` | one request; `Pending` from the event, not guessed |
| `an answer and an event cross` | either first; an event of another tab between | the numbers of the highest `rev` |
| `a refusal is told and changes nothing` | each code | the sentence through `tell`; `null` |
| `a change while saving is not sent` | `saving` is known | the sentence, no request |
| `only spacing` | `seq: 0` | nothing is told, the list is not asked for |
| `restore takes back its own delete` | a single delete; a bulk delete | `revert` of the newest delete of this record, found through `list`; "A bulk change deletes this record. Revert it in Changes" |
| `an event for a file that is not on the screen` | | its numbers; no window |
| `the first look at a file with changes` | another tab has made them | `load` once |
| `an editor lives with its place` | open, scroll, another file, back; another editor; close the file | the draft; only the newest; gone |
| `find leads into a record with changes` | `find`; `container_gone` | the path; the sentence of decision 9 |

- [ ] Commit `feat: make changes from the page`

*Task 3: save.*

| Test | Input | Result |
|---|---|---|
| `after a save each place is where it was` | anchors with translated ids, `keep`, a list that is gone, a place without an anchor | the same record on top; folds; the list above; the share of the bytes |
| `a save of another tab` | `save.progress` with `done`, no request here | the same; with `failed` only the progress ends |
| `not_open before the event` | a window is refused between the swap and `done` | asked again after the event, no message |
| `saved while an editor is open` | | the draft goes to the new id; without one it stays as a new record's draft is dropped with a sentence |
| `a lost connection` | during a save; the same `run` comes back; another one | `load` again; "Pending changes are lost." |

- [ ] Commit `feat: stay in place after a save`

*Task 4: random orders* (`changes-random.test.ts`, as `stages-random.test.ts`): two tabs, random steps, answers and events delayed in every order: at the end both show what a new tab shows.

- [ ] Commit `test: mix the changes of two tabs at random`

**A leftover that belongs here:** "Show in context" tells typed text from untouched by comparing the text (`session.ts`): typing the applied filter again counts as untouched. Test: `show in context after typing the same text`.

**Decisions left to the package:** how many windows `refresh(…, null)` asks for again at once.

**Pitfalls:** `view.count` and `changes.updated` come apart: between them the count is of the older `rev`; do not flash. `Windows` has ids as keys: a new record's id has a `+`; nothing may parse it.

**Done when** all checks of `web/` pass.

**Model:** Opus. **Needs:** s2. **Branch:** `claude/p3-w-tabs`.

## Package v: The demo server

**Goal:** the page can do all of this phase without the program, and the demo server answers like it.

**Read first:** "Seams", protocol; packages a, f1, f2 and g1 as far as behaviour goes; `web/src/demo/{server,passes,containers,sessions,indexing}.ts`.

**Files:** those of the map. It owns the whole folder `web/src/demo/`.

**Interfaces.** Consumes: `CORE/tests/edits/cases.json`. Produces: the demo server for h, m, i, k and j; `DemoOptions` gets `delay` for `save`, `failSaveAt` (a step of a save) and `changeOnDisk(file)`.

- [ ] The task list.

| Test | Input | Result |
|---|---|---|
| `the cases of edits` | `cases.json` | every one gives `after`, byte for byte |
| `each request of changes` | the table of package f1, task 1 | the same answers, events and codes |
| `counts after a change` | filters, stages, a rest, deleted, new, kept records | those of a view that is opened anew, plus `kept` |
| `undo and redo walk the states` | the table of package b1, task 2, without the memory | the same |
| `a save moves the ids` | insert, delete, save | new ids, anchors, `keep`; the text of the file; the views are gone |
| `a save fails where the test wants` | `failSaveAt`, each code | the changes stay |
| `drop is asked for` | close, reload, rebuild, switch, with and without the right `rev` | `busy`; done |
| `limits are those of the program` | texts, the list | the same codes |
| `the export has the changes` | all formats, a query | the records as they look |

- [ ] Commits `feat: let the demo server edit`, `feat: let the demo server save`

**Decisions left to the package:** whether the demo keeps texts or splices (texts are enough).

**Pitfalls:** the demo's fields, profile and field indexes read records in five places; `rowsOf` must be asked in all of them. The demo page on the web shows sample data: a save there changes only the memory, and the toast is that of the program.

**Done when** all checks of `web/` pass, and `demo.html` can be edited by hand.

**Model:** Opus. **Needs:** s2, a. **Branch:** `claude/p3-v-demo`.

## Package h: Editing in the rows

**Goal:** values are changed in place, records duplicated, deleted and restored, and every state shows as in the UI reference.

**Read first:** the UI reference, section 7 down to "Row styles and badges", 10, 13; `design/mockup/js/{editing,rowactions}.js`; `web/src/{dataview,lines,render,rowactions}.ts`.

**Files:** those of the map.

**Interfaces.** Consumes: `Changes`, `session.editors`, `RecordEditor`, `shownText`. Produces: `Editing` for `help.ts` and the data view; the classes of the table of styles.

- [ ] The task list.

*Task 1: states* (`render.test.ts`, `lines.test.ts`).

| Test | Input | Result |
|---|---|---|
| `the bars of an edited record` | `changed` with a value deep inside, a list, the whole record; folded and open | the bar on the first line and on each line at or under a changed path |
| `new and deleted records` | | green on all lines, number `new`; red on all, struck through; both said to assistive technology ("new record", "deleted"), not by colour alone |
| `no longer matches` | `kept` | the words on the first line, with the tooltip |
| `states are text` | markup and direction marks in names and values | text |

- [ ] Commit `feat: show what has been changed`

*Task 2: a value in place* (`editing.test.ts`).

| Test | Input | Result |
|---|---|---|
| `a value becomes a field` | double-click, `Enter`, `Edit`; on a text, number, `true`, `null` | an input with the JSON text, all selected |
| `Enter commits, Esc does not` | valid, invalid, unchanged | one `set`; the note, no request; none |
| `leaving the field` | valid; invalid | committed; dropped |
| `a row that is drawn again keeps the field` | an event of another tab, a window that comes late, scrolling, while typing | the text, the cursor and the focus stay; **no commit** |
| `a record that goes away` | another tab deletes it, discards all, saves | the field closes with a sentence; nothing is sent |
| `save commits first` | `commit()` with a valid text; an invalid one; one that the server refuses; no field open | `true` after the answer; `false`, the note; `false`; `true` |
| `what is not a scalar opens the editor` | objects, lists, a broken line | `RecordEditor.open` |
| `a long value` | 1 MiB; one byte more; one that is cut on the screen | the whole text is asked for first (`record.get` with `full`); refused with the limit |
| `a deleted record is not edited` | | the sentence |

- [ ] Commit `feat: edit a value in place`

*Task 3: whole records* (`rowactions.test.ts`): `Duplicate record`, `Delete record`, `Restore record`, the entries for m (`Edit record as JSON`, `Insert record below`, `Insert record above` on the first record, `Rename key…`), and what is off when, by the table of the UI reference with the product's differences (spec 15).

| Test | Input | Result |
|---|---|---|
| `the menu knows what is possible` | a list, an object, a broken line, deleted, new, read-only, saving | each entry on or off, as in the table |
| `delete of a new record takes it back` | | `revert` of its insert |
| `zoom into a changed record asks first` | a record with changes; a value that is only in memory | `find`, then the zoom; the sentence |
| `everything has a key` | | the menu key opens the menu; no pointer needed |

- [ ] Commit `feat: duplicate, delete and restore records`

**Decisions left to the package:** where the field lives while its row is off the screen (it is committed or kept; say which).

**Pitfalls:** `blur` fires when the row is taken out of the document, before it is gone. So the field ends its life through one function that knows why: the user left, or the row was drawn. The scroller reuses row elements.

**Done when** all checks of `web/` pass, and by hand in `demo.html`: edit, scroll away and back, with a second tab.

**Model:** Opus. **Needs:** w, v. **Branch:** `claude/p3-h-rows`.

## Package m: The JSON editor and Rename

**Goal:** a record is edited as JSON, a new one written, a key renamed.

**Read first:** the UI reference, 7, "JSON editor" and "Insert…"; `design/mockup/js/editing.js`; `web/src/{jsontext,layers}.ts`.

**Files:** those of the map. **Interfaces.** Consumes: `Changes.{openEditor,closeEditor,add}`, the line kind `editor` that h draws. Produces: `RecordEditor`.

- [ ] The task list.

| Test | Input | Result |
|---|---|---|
| `the editor opens on the record` | a record of the file, a new one, one with changes, a broken one | its text of now, indented by two, the broken one as it is; focus in the text |
| `apply is one change` | `Ctrl Enter`, the button; only spacing; one byte above 1 MiB | `replace`; nothing; off with the size and the limit |
| `the status says what is wrong` | invalid, valid | the message, first line, 90 characters; `Apply` off, on |
| `Esc and Cancel drop it` | | nothing is sent; the focus is on the line |
| `a refusal keeps the draft` | the server refuses; another tab has deleted the record | the text stays, the sentence below it |
| `a record is inserted` | below, above the first, into an empty list and an empty file | the editor with `{`, a blank line, `}`; `insert` with the right `after`; the new record is the current line |
| `the draft survives` | scroll, another file, another tab's event | the same text and cursor |
| `large texts` | a record of 1 MiB; one byte more | opens within the time of the browser try (0.2 s); refused before it is asked for, with "Edit single values" |
| `a key gets a new name` | `Rename key…` on a member, on a member that is a record; a name that is there; an empty one; `Esc` | `rename`; the sentence at the field; allowed; nothing |

- [ ] Commits `feat: edit a record as JSON`, `feat: insert a record`, `feat: rename a key`

**Decisions left to the package:** the height of the text area below 5 and above 22 lines is fixed by the reference; the rest of the form.

**Pitfalls:** the page never writes the text anew with `JSON.stringify` of parsed values: numbers above 2^53 and `1.0` would change. `jsontext.ts` indents the text as it stands. The server does the spacing.

**Done when** all checks of `web/` pass.

**Model:** Sonnet. **Needs:** h. **Branch:** `claude/p3-m-editor`.

## Package i: The pending bar, the drawer, Save as and the questions

**Goal:** the user sees what is pending, takes any of it back, saves, and is asked before something is lost.

**Read first:** the UI reference, 7, "Pending bar" and "Changes drawer", 8, 15; spec 17, the rows of Save; decisions 30, 31, 36, 42, 53, 54; `web/src/{banner,sidebar,sessionspanel,indexpanel}.ts`.

**Files:** those of the map. `app.ts` gets only the `beforeunload` listener.

**Interfaces.** Consumes: `Changes`, `Pending`, `Drawers`, `DemoOptions`. Produces: `mountPending`, `mountSaveAs`, `askToDrop`.

- [ ] The task list.

*Task 1: bar and drawer* (`pending.test.ts`).

| Test | Input | Result |
|---|---|---|
| `the bar says what is pending` | 0, 1, 2, 12,000 | hidden; "1 pending change"; "2 pending changes"; the number formatted |
| `the buttons know what is possible` | nothing to undo; saving; read-only | off; off, with `Cancel` in place of `Discard all`; no bar |
| `discard asks` | | the text of the reference; `Discard all` can be undone |
| `the drawer names each change` | every row of the table "Changes drawer" | title, before, after, filter; newest first |
| `a change leads to its record` | click, `Enter`; one in another list; one that is gone | the record is current; the list opens; the sentence |
| `older ones` | 1,001 changes | "Show older" |
| `another tab adds one` | while the drawer is open, scrolled | the list grows, the place and the focus stay |
| `names in the drawer are text` | markup, U+202E, a line break | text, cleaned |

- [ ] Commit `feat: show, review and take back pending changes`

*Task 2: Save* (`pending.test.ts`, `saveas.test.ts`).

| Test | Input | Result |
|---|---|---|
| `a save shows its progress` | the delayed demo server | "Writing a new copy… N%"; `Cancel`; the toast "Saved" |
| `each failure has its dialog` | each row of spec 17 for Save | the sentence and the buttons of that row; Save as opens with the reason |
| `a file that grows` | `busy` | "`<name>` is still being written to. What is added after the save is lost if that program keeps the file open.", `Cancel`, `Save anyway` |
| `save as` | a path; one that exists; its own; an empty one | the file with its new name; "Replace it?"; the sentences |
| `piped data and copies` | `⌘S` on `stdin`, on a dropped file | Save as with the reason |
| `a save while a value is typed` | `commit` gives `true` late; `false` | the save is asked for after it; not at all |
| `another program still writes` | `isLate` | the banner of decision 35 with the name as text, `Close`; it is gone after the next save or reload |

- [ ] Commit `feat: save and save as`

*Task 3: questions before a loss* (`saveas.test.ts`, `sidebar.test.ts`, `indexpanel.test.ts`, `sessionspanel.test.ts`).

| Test | Input | Result |
|---|---|---|
| `closing asks` | one file; three of five; `stdin` with changes | "Close `<name>`?", "It has 3 pending changes. They will be lost."; one question for all with the names of the first three and "and N more"; one question, not two |
| `reload, reopen and rebuild ask` | each | "Read `<name>` again?", the same text, "Discard changes and reload" |
| `a change of another tab in between` | the dialog is open, `rev` goes up, then "yes" | `busy`; the question again with the new number |
| `switching asks once` | the server's sentence; a second `busy` after "yes"; the code `unsaved` | the dialog that exists; the question again with the new sentence; its own title. Until q is merged the server still sends `busy` with " cannot be saved: ", so the page knows **both** ways; j takes the old one out |
| `leaving the page` | with and without changes | the browser is asked to ask, or not |
| `a changed file with changes` | the banner | that they cannot be applied, `Export pending changes`, `Reload` |
| `a file that is gone` | the banner | `Save as…` |

- [ ] Commit `feat: ask before pending changes are lost`

**Decisions left to the package:** the words of the questions beyond those above; they go into the UI reference by j.

**Pitfalls:** the page never decides alone that nothing is pending: it sends without `drop` and asks when the answer is `busy`, because its number can be behind.

**Done when** all checks of `web/` pass.

**Model:** Opus. **Needs:** w, v. **Branch:** `claude/p3-i-pending`.

## Package k: Bulk edit

**Goal:** four dialogs that show what will happen before it does.

**Read first:** the UI reference, 7, "Bulk edit"; decisions 15 to 18, 50; `web/src/{bulk,queryfield}.ts`; `design/mockup/js/bulk.js`.

**Files:** those of the map. **Interfaces.** Consumes: `Changes.{addBulk,preview}`, the profile for field names. Produces: `mountBulkEdit`.

- [ ] The task list.

| Test | Input | Result |
|---|---|---|
| `the menu` | a filter; none; a stage with an empty bar; read-only; saving | on; off with "Apply a filter first"; on; the button is not there; off |
| `each dialog sends its action` | the four | the action of the protocol; the toast "Added to pending changes" after the dialog has closed |
| `the fields say what is wrong` | a path that does not parse; a new name with a dot; a value that is no JSON; an empty field | the sentences of the reference; the button off |
| `the preview follows the typing` | quick typing; answers out of order | only the last; no flash |
| `it waits for the count` | while counting; done; a count that was stopped | "Still counting"; the number; "The count was stopped. Apply the filter again." |
| `another tab changes the file` | while the dialog is open | the count and the preview of now |
| `records that stay as they are` | broken and too large ones in the set | "N broken records stay as they are" for set, remove and rename |
| `the where line` | a long filter; a chain of stages; direction marks | the lines of the export dialog, from the same function in `bulk.ts` |
| `by keyboard` | | menu, fields, the list of field names, add |

- [ ] Commits `refactor: make the lines of a view in one place`, `feat: change many records at once`

**Decisions left to the package:** the pause before a preview is asked for.

**Pitfalls:** deleting all matching records of a filter that matches everything is possible, and right. The number in the button's dialog must then be the number of all records.

**Done when** all checks of `web/` pass.

**Model:** Sonnet. **Needs:** w, v. **Branch:** `claude/p3-k-bulk`.

## Package j: Joining

**Goal:** the real program and the real page work together, the demo server says the same as the program, and each acceptance point has a result.

**Read first:** spec 10, 11, 19; "Acceptance" below; the reports of all packages.

**Files:** those of the map. May mend any file when a test of its own shows a fault between two packages, each in a commit of its own and named in the report.

**Interfaces.** Consumes: everything. Produces: nothing new.

- [ ] The task list.

*Task 1: both servers say the same* (`web/contract/changes.test.ts`; it starts its own servers with `servers.ts`, which it does not change).

| Test | Input | Result |
|---|---|---|
| `each request goes round` | every `kind` of change, every refusal, undo, redo, revert, discard, list, find, preview | equal answers, events, codes and sentences |
| `200 random steps` | the same steps on both, on lines, a document, an object | after each: equal windows, counts, `kept`, lists |
| `a saved file is the same` | the steps, then `save`; the bytes of the program's file against the text of the demo | equal; equal anchors |
| `what leaves the server` | `changes.export`, `save.as` onto a new, an existing and an open path, `index.rebuild` with changes, `container.find` that is refused | equal texts, codes and sentences |
| `what would be lost is asked for` | close, reload, switch | equal codes |

- [ ] Commit `test: compare the changes of both servers`

*Task 2: end to end* (the real program, Chromium).

| Test (`editing.spec.ts`) | Steps | Result |
|---|---|---|
| `changes, reviews, undoes and redoes by keyboard` | value, record, insert, duplicate, delete, rename | no pointer; the drawer; the bar |
| `the four rules hold in a second tab` | two tabs, two filters; an edit, a delete, a bulk change | counts, badge, struck through, restore; no count starts again. **Acceptance 2** |
| `an edit in a zoomed list` | zoom, edit, back | both rows are marked |
| `read-only has nothing to edit with` | `--read-only`; every control and key; then each request by hand over the socket | none is there; `read_only`; the file is the same. **Acceptance 5** |
| `names and values are text` | the fixture with markup, as keys, values and file name, in rows, drawer, dialogs, toasts | text; no violation of the policy |

| Test (`saving.spec.ts`) | Steps | Result |
|---|---|---|
| `one value, one difference` | change a value, save, compare the files byte by byte | only that value. **Acceptance 1** |
| `the place stays` | scroll to the middle, folds, a filter, save | the same record on top, in both tabs |
| `a changed file is not written over` | another program changes it, `Ctrl S` | the dialog; the other program's bytes |
| `each refusal leads to Save as` | a hard link; piped data; a full disk by a small `tmpfs`, if it can be mounted | the reason; the copy is right |
| `a kill while saving` | 300 MiB, `kill -9` in the middle of the progress; start, save again | the old file, whole; then the new one; one entry in the folder |
| `the terminal asks` | a change, Ctrl+C, Ctrl+C after a second | the line with the name; the end |
| `an export and a save` | an export of 300 MiB, a change, Save, Save as, meanwhile; an export onto the new path | the bytes of the start; refused |
| `another program still writes` | a program that holds the file and appends while it is saved | the banner in both tabs |
| `every kind of file is saved` | the files of d's first test, each with a change, a delete and an insert | an independent reader finds only these |
| `a session comes back after a save` | stages, filters, an index, save, end, start | all there |

| Test (`bulk.spec.ts`) | Steps | Result |
|---|---|---|
| `a million records` | `cargo xtask gen`, 1,000,000 records; set, undo, redo, save | the counts; the file read by an independent reader. **Acceptance 3** |
| `the preview is what happens` | the four dialogs | the rows after "Add" |

`keys.spec.ts`: the new keys in `LISTED`, and that each does what the dialog says.

- [ ] Commit `test: edit and save in the real page`

*Task 3: documents.* README: what pending changes are, what Save does to the file and what it keeps, what happens on a kill, `bigjson export` and pending changes; that Save and Save as were compiled for Windows and macOS and never run there, and that Save as with "Replace it?" replaces a file; what is lost when another program goes on writing. The UI reference: a new section 21, "Editing in the product", with all texts of dialogs and questions as built, and the places where section 7 is no longer right.

- [ ] Commit `docs: describe editing and saving`

*Task 4: large files.* `cargo xtask gen --size 10GB`: one change, a bulk change, save, with times and the most memory. The numbers go into the task list.

**Decisions left to the package:** which of the tests of other packages it does not repeat in the real page.

**Pitfalls:** the page is built before the program is compiled, or every test times out. Copy a generated file before a test that saves it: `target/gen` is shared.

**Done when** `npm run contract` and `npm run e2e -- --trace off --project=chromium` pass, and every row of "Acceptance" has a result in the task list.

**Model:** Opus. **Needs:** all. **Branch:** `claude/p3-j-joining`.

## Acceptance

| Point (spec, section 19, phase 3) | In a cloud session | Not proven there, and who checks it |
|---|---|---|
| **1.** After changing one value and saving, every other byte of the file is the same | `every_other_byte_stays` (a); `one_value_changes_and_every_other_byte_stays` (d); `a_saved_value_is_in_the_file`, `the_real_edits_are_written` (g1); `one value, one difference`, `every kind of file is saved` (j) | Windows and macOS: until the owner turns CI on |
| **2.** The four rules approved in the preview hold, also in a second tab | Rule 1: the property test of c, `one_edit_never_restarts_a_count` (f2). Rule 2: `what_was_listed_stays`, `kept_ends` (c). Rule 3: `a_deleted_match_is_listed_and_not_counted` (c), `restore takes back its own delete` (w). Rule 4: `one_edit_reads_one_record`, `one_edit_after_a_large_one`, `a_bulk_change_reads_its_set` (c). All: `two_tabs_see_the_same_records` (f2), `the four rules hold in a second tab` (j) | Firefox and WebKit |
| **3.** A bulk change on 1,000,000 records can be added, undone and saved | First proven in wave 5, add and undo: `a_million_records_change_at_once` (f2). In wave 6 the save: `a_million_records_are_saved` (g1). As a whole in the page: `a million records` (j). Until then there is only the speed of a prototype | 10 GB on a disk of the owner: `cargo xtask gen --dataset events --size 10GB --out target/gen/10g.jsonl`, then a bulk change and Save. Expected: the page goes on scrolling meanwhile |
| **4.** A failure at any step before the rename leaves the file unchanged and the changes pending | `a_fault_at_any_step_changes_nothing`, `a_change_in_place_is_found`, `a_change_while_the_last_moment_waits`, `a_kill_at_any_step_leaves_the_old_or_the_new_file` (d); `every_fault_keeps_the_changes`, `a_change_while_a_step_is_prepared` (g1); `a kill while saving` (j) | A power failure: only a real machine shows whether the disk keeps the promise of the flush. **All of Save on Windows and macOS**, so Save is off on Windows until somebody has run the tests there (decision 56); network drives |
| **5.** With `--read-only`, no message can change or save a file | `read_only_refuses_every_change` (s1), `read-only has nothing to edit with` (j) | nothing |

Not proven for any point: a screen reader (the owner, or phase 5); Safari and Firefox (`npm run e2e` on the owner's Mac).

### Results

On 2026-12-30, on the commit `f11eccb3`, which is `main` since pull request 209. Linux and Chromium only.

| Point | Result |
|---|---|
| **1.** Every other byte stays | Passed: every test of the table |
| **2.** The four rules, also in a second tab | Passed: every test of the table |
| **3.** A bulk change on 1,000,000 records | Passed: every test of the table. Also by hand on 10 GB with 29.5 million records: the bulk change 0.2 s, its count 77.9 s, Save 15.5 s, at most 113 MiB. The page went to another place in 0.5 s meanwhile |
| **4.** A failure before the rename changes nothing | Passed: every test of the table. Windows, macOS, network drives and a power failure: not run, and Save stays off on Windows |
| **5.** `--read-only` | Passed: every test of the table |

One fault is known and not mended: a wrong value in the saved file after five steps in one order. It stands under "Held faults" in the [hand-off](../../HANDOFF.md).

## Spec coverage

| Spec | Sentence or row | Package |
|---|---|---|
| **6, Changes on disk** | "Gone … Save as is offered" | g1 2; i 3 |
| | "With pending changes, the banner says that they cannot be applied …, and offers 'Export pending changes'" | p; i 3 |
| | "If it has pending changes, the file counts as changed" (the last record without a line end) | b1 (`needs_last_record`); f2 1 |
| | "After a change in place … records on screen can be wrong" | f1 (steps are refused with `changed`) |
| **8** | "A record with pending changes is tested as it looks now. `$raw` … `$bytes` … `$line`"; "An inserted record has no number" | c 1; e |
| | "This is not done for a record with pending changes" (skipping) | c 1 |
| | "The profile is taken again after a bulk change, an undo of one, and Save" | e; p; g1 |
| **8a, With editing** | all four decisions | c 1; f2 1, 2; g2 |
| **8b, 11a** | stages and queries over pending changes: "with pending changes applied (phase 3)" | c; e; p |
| **10, The overlay** | "an ordered list per file. The file is not touched until Save" | b1 1, 2 |
| | set, rename, replace, insert, duplicate, delete, bulk change | a 1; b1 1; b2 1 |
| | "Nested containers" | b1 1; j 2 |
| | "a container inside that value closes … cannot be zoomed into until Save" | b1 1; f1 1; w 2; h 3 |
| | "Object containers … insert and duplicate are not offered" | b1 1; h 3 |
| | "Sizes": 1 MiB, 16 MiB, "value by value" | b1 1; h 2; m |
| **10, Spacing** | valid JSON; digits and escapes; the three rules; a new value with line breaks; "no change is recorded" | a 2; b1 1; m |
| **10, Bulk changes** | the frozen set; "only when the count is complete"; "Still counting"; the number and the first three | c 3; f2 1, 2; p; k |
| | the table set, remove, rename, delete; `items[].price`; "leave broken records as they are; delete works on them" | a 1; b2 1 |
| **10, Undo and redo** | "walk the states"; "A bulk change is one step"; "Reverting an insert"; "Save empties both" | b1 2; g1 1 |
| **10, Rules** | 1 to 4 | "Acceptance", point 2 |
| **10, Who owns what** | shared by all tabs; a tab's own view; closing a tab | f2 1, 2; w |
| | `--read-only`; "export is then offered only as a download" (there since phase 2) | s1 3; j 2 |
| **11, Order of steps** | 1 to 7, 9, 10 | d; g1 1 |
| | 8 "Close bigjson's own handles … Requests that need the file wait" | not built: decision 34, point 1 below |
| | "If anything fails before the rename …"; `cancel`; "If the rename is refused …" | d 2 to 4; g1 1 |
| | "the file can be read and scrolled, and changes to it are refused …"; progress in bytes | g1 1; i 2 |
| **11, What is kept** | the table and its four rules | b2 2; d 1, 5 |
| **11, Save as and export** | Save as; after a change on disk; export with changes; "An export never replaces a file that is open" | d 5; g2; p; e |
| **12** | requests and events of phase 3; `change`; `change.list`; `keep`, `anchors`, `focus` | s1 2, 4; f1 1; g1 1 |
| **13** | "With unsaved changes, the first Ctrl+C prints …"; "During a save …" | q |
| | "The page asks before closing while changes are pending" | i 3 |
| **14** | a copy: "edits change the copy and … Save as writes it elsewhere"; standard input | g2; i 2 |
| **14a** | "Not remembered: pending changes"; "Switching … pending changes too"; Rebuild | s2 2; q; i 3; g2 |
| **15** | modules `bulk`, `editing`, `pending`, `rowactions`; the rows of "Where the product differs" on editing; "every change to that file is refused until the save ends" | h; m; i; k; f1 1 |
| **17** | the rows on Save, `counting`, `too_large`, `saving`, `read_only`, `container_gone`, connection lost | "Seams", table of codes; i 2; w 3 |
| **18** | "a single-value edit leaves every other byte unchanged" | a 3 |
| | "Save against a simple in-memory model" | b2 3; d 1; j 1 |
| | "adjusted counts equal counts made from scratch" | c 4 |
| | "Save safety", each case | d 2 to 5 |
| | "changes in read-only mode"; "Benchmarks cover … save" | s1 3; d |
| **19** | the five acceptance points; the six open points | "Acceptance"; decisions 10, 12, 25, 30, 31 and 42 |
| **20** | the rows on Save, raw edit, hard links, zoom before Save, objects, doubled names, sessions | b1 1; d 5; g2 |

## Not in this phase

| What | Where it comes, or why not |
|---|---|
| Changes that outlive a crash (a journal) | Spec 21 |
| Bulk changes on a schema check | Phase 4: `BulkWhere::Schema` is in the protocol and refused |
| Moving changes to a file that has changed | Spec 20; they can be exported |
| Reading an exported list of changes back in | Not asked for |
| Inserting a member into an object by itself | Spec 10: the record around it is edited |
| Moving or sorting records | Not asked for |
| Owner, access lists, extended attributes | Spec 11, "Not kept" |
| Editing a doubled name that a path does not name, above 1 MiB | Spec 20 |
| `bigjson` commands that change a file | Not asked for |

## Points about the spec

The coordinator settles them with a pull request on the spec. The exact words:

1. **Section 11, steps 7 to 10** become: "7. Open the new file for reading while it still has its temporary name, and take its identity. bigjson's handles on the original stay open: requests go on reading the old bytes until the new file has taken its place. 8. Compare the identity again, after every wait and right before the next step. On Linux and macOS path and handle must also lead to the same file, and the time of its entry must not have moved since the save began. 9. Rename … 10. Put the new file into the place of the old one, empty the pending changes, start the passes of open views again. …" And below: "What another program writes between the last look and the rename, or later into the old file that it still holds open, is not in the saved file. No system call that works everywhere prevents that. bigjson looks at the old file right after the rename and 10 seconds later, and says so in every tab: 'Another program still writes to the old `<name>`. What it writes is not in the saved file.'"
2. **Section 11, step 2** gets: "Also refused: a file that is write-protected or that the user may not write, and a copy that bigjson has made and will delete. On Windows the number of hard links cannot be read without unsafe code, so it is not looked at there."
3. **Section 11, before step 3** gets: "Delete what a crash has left of an earlier save of this file: a temporary file whose lock is free." **Step 4** gets: "While it is written, the temporary file is locked; on Windows it is opened so that nobody else can write or delete it. When root saves, owner and group stay." The table "What is kept" then says: "Owner, group (when root saves they are kept)".
4. **Section 12, Requests**, new row: "`container.find` | `file`, `container`, `record`, `path` | `container` | 3", with the detail: "gives the path in the file of an array or object that is shown in a record with pending changes; for a value that is not in the file `container_gone`." Example: `{"id": 7, "op": "container.find", "file": 1, "container": [], "record": "120", "path": ["items"]}` gives `{"container": ["120", "lines"]}` when `lines` was renamed to `items`.
5. **Section 12**: `file.close`, `file.reload` and `index.rebuild` get `drop?`: "the `rev` of the pending changes that may be lost. Without it, or with an older one, the answer is `busy` while there are any." `save` gets `force?`: "save although the file has grown since it was opened; without it `busy`." `change.list` gets `before?`, and its answer `older?` and `rev`: "at most the newest 1,000 entries; `older` says how many were left out." `where` of a bulk entry gets `within?`, for a filter and for a schema check. The answer to `change.add` has `seq: 0` when only the spacing would have changed.
6. **Section 12, Events**: `save.progress` gets `failed?`: "with `done`: the file was not saved". A new event `save.late` | `file` | "to all tabs, at most once for each save: another program has written to the old file after the save. Phase 3." `changes.updated`: "Events that a tab has not read yet are joined; `touched` is `null` above 1,000 ids." `profile.ready`: "… or because a bulk change was made or taken back, or the file was saved."
7. **Section 17** gets the code `unsaved` in the row on the state of the open session, in place of `busy`; section 14a, "Switching", 2, too, with: "`force` says yes only to the question that this tab was asked. When something else would be lost by now, the answer is `busy` again." It gets the code `change_refused`: "A change that cannot be made | The reason, such as 'Restore the record before editing it' | Refuses; nothing has changed", and "A key gets a name that its object has (`exists`) | 'This object has this key already' | Refuses".
8. **Section 10** gets, under "Bulk changes": "A view without a filter offers no bulk change." and "Records above 64 MiB stay as they are, except for delete." Under "The overlay": "Insert and duplicate are not offered in a document that is one single value."
9. **Section 10, rule 1**, is silent on the numbers: "`total`, `checked` and `matched` count records as they are now: inserted ones in, deleted ones out."
10. **Section 6** says that growth never hurts pending changes but for the last record. Add: "Save of a file that has grown asks first, because the program that writes to it goes on writing to the old file. What was appended until the last look is in the new file." And: "What the last look cannot find: a change that was made before the save began, somewhere else than at a pending change, and that keeps size, time, and the first and last 64 KiB; on Windows also another file of the same size and time. In the first case that change is still in the new file, because it is copied from the open one. And a change inside the file that comes together with growth in the last moment, between the comparison of what was copied and the rename."
11. **Section 13** gets: "An interrupt within half a second of the question counts as the same one. SIGTERM, a closed terminal and Ctrl+Break end bigjson without a question; a save that runs is stopped, and the file stays as it was."
12. **Section 12, `cancel`**: "For `change.*`, `save` and `save.as` the request itself answers: with `cancelled`, or with its result when it was done already." **Exports**: "A running export goes on when its file is saved." **Requests**: "What changes, saves, closes or reads again a file is done for each tab in the order in which it was sent." **Section 14** and **14a**: "Save on a copy leads to Save as. The one exception is standard input in a session, after it has ended."
13. **Section 19, open points for phase 3**: all six are settled by decisions 10, 12, 25, 42 and 30 (reload and "Reopen as" ask) and 31 (leaving, rebuilding).
14. **Section 20** gets: "At most 100,000 pending changes in a file, of them 1,000 bulk changes; 512 MiB for all of them, with undo and redo" and "A record with more than 1,000,000 changed places can be seen as a row, and not opened", and "Save in place is off on Windows until it was tried there".
15. **Section 15** says that Insert, duplicate and others are refused during a save, and the UI reference, section 7, tells the behaviour of the preview. Package j adds the new section 21 there; section 7 stays as the record of the preview.

## Questions for the owner

**Answered by the owner on 2026-12-26.** These are decided:

| # | Question | Answer |
|---|---|---|
| 1 | A log is still being written to, and the user saves changes in it. What the other program writes afterwards goes into the old file, which nobody sees any more; nothing can prevent that. Should bigjson ask, or refuse? | **Ask** when the file has grown: "`<name>` is still being written to…", with "Save anyway". And when something is written too late, say so |
| 2 | A crash in the middle of a save leaves a file `.<name>.bigjson-<number>.tmp`. May the next save of that file delete it, when no program holds its lock? **It can hold the only copy of the edits**: after a crash in the short time between "written" and "renamed", the edits are complete in it, and nowhere else | **Yes.** Nobody can tell a complete one from a half one by its name, and a crash during a save of 10 GB would cost 10 GB until the user finds it |
| 3 | Dropped files and piped data are copies in bigjson's own folders, which it deletes. Save there would lose the work without a word. May Save lead to Save as for all of them, also for a dropped file in a session? The exception: piped data that a session keeps, once it has ended | **Yes** |
| 4 | A file that is write-protected, or that belongs to somebody else in the user's own folder, could be replaced all the same. Should Save refuse it and offer Save as? | **Refuse**, and lead to Save as |
| 5 | Save on Windows was compiled and never run. Should it be off there, with Save as in its place, until somebody has run the tests? | **Off**, until it has been run there. On macOS it is on: it uses the same calls as Linux. README and release notes say that it was not run there |
| 6 | At most 100,000 single changes in a file and 512 MiB for all changes with undo. Enough? | **Yes** |
| 7 | When root saves a file of another user, should the new file belong to that user again? | **Try it**; where the system refuses, go on. Otherwise a service can lose the right to its own file |
| 8 | Closing, reloading, "Reopen as" and Rebuild ask when changes are pending, and the server refuses a request that does not show that the user was asked. Right? | **Yes** |
| 9 | Of the changes of a file at most 1,000 may be bulk changes, because each record that is read goes through all of them. Enough? | **Yes**; Save makes room |
| 10 | A save goes on when its browser tab is closed or loaded again. Right? | **Yes**: the user asked for it, and the file is whole either way |
| 11 | Should Save keep the old file as a backup, for example `<name>.bak`? | **No**: it takes the space twice, and nobody clears it up. **Without a backup, a fault in Save, or a change by another program that no look can find, cannot be undone** |
| 12 | In "The rest" of a stage there can be records above 64 MiB and broken ones. A bulk set, remove or rename leaves them as they are, and the dialog says how many. Right? | **Yes**; delete works on them |
| 13 | Without a filter, "Bulk edit" is off. Who wants to change every record applies a filter such as `$bytes > 0`. Right? | **Yes, off**: it guards against a delete of everything |
| 14 | Ctrl+C asks once. When the system ends bigjson (SIGTERM, a closed terminal), it ends at once and the changes are lost. Right? | **Yes.** The program ends at once; a save that runs is stopped, its temporary file is deleted, and the changes are lost: nobody is there to answer, and a program that does not end is killed |
| 15 | Closing a browser tab asks when changes are pending, although they stay in bigjson as long as it runs. Keep the question? | **Yes**: many users close the tab and then the terminal |
| 16 | One new library, `fs4` (MIT or Apache-2.0), only to read the free space before a save. Allowed? | **Yes**, only for that. Without it a full disk is noticed only while writing; that is safe, too, but late |

No question is open.
