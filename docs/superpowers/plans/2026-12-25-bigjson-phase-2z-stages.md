# bigjson phase 2z: Stages — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The user filters step by step. Each step is a stage that works on what the one before left; he goes back to any stage, starts another branch from it, sorts "the rest" away, and finds the whole tree again when the session is opened.

**Architecture:** A stage keeps no records. Its view is a view with a filter whose condition is the chain of the stages above it, compiled link by link and joined in the syntax tree, so the pass, windows, counts, marks, exports and field indexes work as for one filter. One new node in that tree, `Rest`, is true exactly where a condition is not true. The trees live in the hub of the server, one for each container, and are changed in steps, so that all browser tabs have the same one; `session.save` carries them into the state file of the session. The page has a chain above the filter bar and a tree in the sidebar, built against the demo server.

**Tech Stack:** as in phase 2x. No new crate and no new npm package. Rust 1.96.0 (edition 2024).

## What was tried before this plan was written

The seams were built in a scratch copy of `main` (`d88fb4d`), which is thrown away. After the first review they were changed there and checked again.

| What | Result |
|---|---|
| `cargo clippy` with warnings as errors on the library part of both crates, with all Rust code under "Seams" (unused stubs allowed) | clean |
| `cargo protocol-types`, then `tsc` for `web/src` and `web/test`, with all TypeScript code under "Seams" | no error |
| 2,000 random chains of 1 to 4 links, each on 9 texts (valid, broken, not UTF-8, empty) and one record that is too large: the chain against its links one by one, and against its copy as one text | no difference |
| A chain with a rest **on the columns of a field index** | compiled, **not run**: package a proves it |
| Trees that follow a file that was read again, the hooks in `restore.rs`, `tab.rs` and `saved.rs` | clippy clean, **not run**: s1 and b test them |
| The page hooks | typechecked, **not run**: s2 and w test them |
| Any existing test suite | not run |

What this showed, and what the plan rests on: **`not (…)` is not the rest.** On a broken record `not (level == "error")` is unknown, so the record is in neither. No text with one more operator turns "unknown" into "true", because every operator of the language keeps unknown at least as unknown. So a rest is a node of the tree, and "Copy as one filter" has to spell out the broken and the too large records.

## Global Constraints

- Product and command: `bigjson`. Crates: `bigjson-core` (a library with no network and no async code) and `bigjson` (the program). Nothing under `design/` is changed.
- The design spec is the authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`, above all its section 8b. Where this plan and the spec disagree, stop and report it. No package changes the design spec or the Conditions reference. Only package j adds a section to the UI reference, its section 20, because spec section 19 of the design spec gives it that.
- `docs/HANDOFF.md`, "Rules of the owner", binds every session.
- Rust: edition 2024, toolchain 1.96.0 as pinned. `unsafe` code is forbidden by the workspace lints.
- No new crate and no new npm package. `Cargo.lock` and `web/package-lock.json` do not change.
- Every number that the spec fixes is a constant in `crates/bigjson-core/src/limits.rs`. Package s1 puts all numbers of this phase there; no other package of 2z changes that file.
- Before every commit that touches Rust, these pass: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Before every commit that touches `web/`, these pass, run in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.
- The files under `web/src/protocol/` are generated with `cargo protocol-types` and are never edited by hand.
- Text files have LF line ends. English only, plain words.
- No personal data in code, tests or documents.
- Commits: only with the identity that the brief gives; one line in the imperative with a prefix (`feat:`, `fix:`, `test:`, `chore:`, `docs:`); no trailer of any tool, no session link.

---

## How to read this plan

- **You are one session with one package.** Read "Global Constraints", "Beside phase 2y", "Rules for every package", "Decided in the plan", "Seams" and your own section. The other sections are for your neighbours.
- **First you write your own task list**, then you work through it test-first.
- **Your work ends with a pushed branch and a report.** You open no pull request. The coordinator opens it, has it reviewed on Opus, sends findings back, and merges it with a merge commit.
- "Spec" is the design spec. "2x plan" is `docs/superpowers/plans/2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`, "2y plan" is `docs/superpowers/plans/2026-12-25-bigjson-phase-2y-queries.md`.

**Words of this plan**

| Word | Meaning |
|---|---|
| tree | All stages of one container. Not the syntax tree of a condition, which is `cond::tree::Tree` |
| top | All records of the container, "All records" in the page. It is no stage, has no id and cannot be deleted |
| chain | The conditions from the top down to a stage |
| link | One condition of a chain: a text, and whether it is a rest |
| bar | The filter bar. What is applied there narrows the stage on the screen and is no stage itself |
| counterpart | A stage and its rest: same parent, same text, one of them `rest` |
| shown stage | The stage on the screen of one tab |

## Map

| Package | Files it owns | Needs on `main` | Model | Branch |
|---|---|---|---|---|
| **s1** Seams in Rust | core and `crates/bigjson/`: every file that "Beside phase 2y" names for s1; new `cond/chain.rs`, `cond/chain/tests.rs`, `src/{protocol/stages,session/chain}.rs`, `src/stages/tests.rs`, `tests/chains.rs`; new stubs `cond/chain/text.rs`, `benches/stages.rs`, `src/stages.rs`, `src/session/stages.rs`, `tests/stages.rs`; the generated `web/src/protocol/` | s2 of 2y | Opus: all others build on it, and lost trees are lost work | `claude/p2z-s1-seams` |
| **s2** Seams in the page | `web/`: every file that "Beside phase 2y" names for s2; new stubs `src/{stages,stagebar,stagespanel}.ts`, `src/demo/stages.ts`, `src/demo/handlers/stages.ts`, `src/styles/stages.css` | s1 | Opus: it touches the core of the page | `claude/p2z-s2-page-seams` |
| **a** A chain as one condition | core: `src/cond/chain.rs`, `src/cond/chain/`, new `tests/{usage_stages,stages_property}.rs`, `benches/stages.rs` | s1 | Opus: a wrong rest loses records without a sign | `claude/p2z-a-chain` |
| **w** Tab state and demo server | `web/`: `src/stages.ts`, `src/demo/stages.ts`, `src/demo/handlers/stages.ts`, new `test/{stages,stages-session,demo-stages}.test.ts` | s2 | Opus: answers, events and views cross in every order | `claude/p2z-w-tab-state` |
| **b** Stages in the server and in the session | `crates/bigjson/`: `src/stages.rs`, `src/stages/tests.rs`, `src/session/stages.rs`, `tests/stages.rs` | a | Opus: a state file can come from anybody, and tabs meet here | `claude/p2z-b-server` |
| **f** The chain, Next stage and the tree | `web/`: `src/stagebar.ts`, `src/stagespanel.ts`, `src/styles/stages.css`, `src/dataview.ts`, `src/rowactions.ts`, new `test/{stagebar,stagespanel}.test.ts`, `test/{states,rowactions}.test.ts` | w | Sonnet: plain page work against the demo server | `claude/p2z-f-page` |
| **j** Joining | new `web/contract/stages.test.ts`, new `web/e2e/stages.spec.ts`, `README.md`, the UI reference (a new section 20) | b, f | Opus: its faults lie between threads, tabs and two programs | `claude/p2z-j-joining` |
| **q** Queries on a stage | new `web/e2e/stages-queries.spec.ts` | j, and package j of **2y** | Opus | `claude/p2z-q-queries` |

"Core" is `crates/bigjson-core/`. The package s of the spec is split into s1 and s2, because it changes about 50 files. `q` is split off from j: it is the only package that needs both phases, so nothing else waits for it.

```text
2y s1, s2, s3 merged   (2y a1, c, d1, e1, f1a run from here on, then a2 and b)
      |  WAVE 1
      +--> s1  seams in Rust
      |  WAVE 2
      +--> s2  seams in the page       (s1)
      +--> a   chain as one condition  (s1)
      |        when s2 is merged, 2y d2, f1b, f2, d3, f3, e2 and j start from that main
      |  WAVE 3
      +--> b   server and session      (a)
      +--> w   tab state, demo server  (s2)
      |  WAVE 4
      +--> f   chain, tree, keys       (w)
      |  WAVE 5
      +--> j   joining, acceptance     (b, f)
      |  WAVE 6, when j of 2y is merged too
      +--> q   a query on a stage
```

**Between two waves** the coordinator merges the pull requests, each after its review, and has all checks of "Global Constraints" run once on `main`. If one fails, a repair session gets the branch `claude/p2z-repair-<n>`. No release is made from `main` while a package is missing: after s1, `stages.*` answers `internal`, "This version of bigjson cannot do this yet."

## Beside phase 2y

Made from the 2y plan as it is on `claude/2y-plan` at `7376c58`; its own table "Beside phase 2z" says the same from the other side.

**Order.**

1. 2y s1, s2 and s3 are merged. (2z s1 needs only s2 of them.)
2. 2z s1 and s2 are built and merged. Meanwhile 2y a1, c, d1, e1 and f1a run, and a2 and b as soon as they can: they own core `src/{query,table,save,pass}*` with their tests and benches, `src/cli.rs`, `src/main.rs` and `tests/cli.rs`, and in the demo `queries/{lexer,parser,number,values,run,table}.ts` and the function `hint` in `query.ts`. **2z s1 and s2 change none of these.**
3. 2y d2, f1b, f2, d3, f3, e2 and j start from a `main` that has 2z s1 and s2.

So in every file of this table nobody else is at work when 2z s1 or s2 changes it. **After them no package of 2z changes a file that a package of 2y changes**, but for the two rows of the j packages.

| Shared file | 2z | What 2z does there | 2y |
|---|---|---|---|
| core `src/limits.rs` | s1 | four constants | s2 (before) |
| core `src/cond.rs`, `src/cond/{tree,eval,lexer}.rs` | s1 | the node `Rest`; `mod chain` | s2 (before): it hands out what queries need. No later package of 2y touches `cond` |
| core `src/cond/{program,facts}.rs`, `src/cond/columns/{plan,decide,sets}.rs` | s1 | the node `Rest` | nobody |
| core `Cargo.toml` | s1 | `[[bench]]` for `stages` | s2 (before): both of its own |
| core `src/pass.rs`, `src/pass/`, `src/scan/`, `src/save.rs`, `src/error.rs`, `src/files/switch.rs`, `src/main.rs`, `src/cli.rs` | nobody | nothing | s2, d1, b, e1, e2 |
| `src/protocol.rs`, `src/protocol/`, `tests/protocol/`, `tests/typescript/usage.ts`, `web/src/protocol/`, `src/failure.rs` | s1 | the messages, `link` | s2 (before) |
| `src/lib.rs` | s1 | `mod stages` | s2 (before), e2 |
| `src/prefs.rs` | s1 | one test beside `FILTER_MAX_BYTES` | s2 (before), d2 |
| `src/server/work.rs` | s1 | `compile_chain` | d3 |
| `src/files.rs` | s1 | `put_back`, `read_for` | s2 (before) |
| `src/files/{conditions,hub,track,restore}.rs`, `src/session/tab.rs` | s1 | a chain is guessed; the trees in the hub, and what follows a file that was read again; the topic of the event | nobody |
| `src/session.rs`, `src/session/requests.rs` | s1 | two `mod` lines; `open_view`, three lines of the table | s2 (before), d2, d3 |
| `src/session/filter.rs` | s1 | `CompiledFilter::new` takes a `Chain` | **d3, e2: see below** |
| `src/session/saved.rs` | s1 | `show` and `save` | d2 (`change_history`) |
| `src/saved_sessions/content.rs`, `src/saved_sessions/tests/state.rs` | s1 | `stages` and `stage` of a place | s2 (before) |
| `web/src/{files,savestate,limits}.ts`, `web/src/demo/limits.ts`, their tests | s2 | the state of a place; the numbers | s2 (before) |
| `web/src/session.ts`, `web/test/{filter-session,saved-session}.test.ts` | s2 | the hooks under "Seams" | f2 |
| `web/src/client.ts`, `web/src/{filterbar,statusbar,indexpanel}.ts` | s2 | `link`; the four places that read `filter.text` | nobody |
| `web/src/bulk.ts`, `web/test/bulk.test.ts` | s2 | two lines: see below | s2 (before, the test), f3 |
| `web/src/layout.ts` | s2 | the elements | nobody |
| `web/index.html`, `web/demo.html`, `web/test/layout.test.ts` | s2 | one style sheet | f2 |
| `web/src/help.ts`, `web/src/panels.ts`, `web/test/help.test.ts` | s2 | the keys, mounting | f3 (`help.ts`) |
| `web/src/demo/{server,sessions}.ts` | s2 | `stages` | s2 (before, `server.ts`), f1b |
| `web/src/demo/{fieldindexes,handler}.ts`, `web/src/demo/handlers/view.ts`, `web/test/demo-indexing.test.ts` | s2 | `within`, `link`, the texts of a chain | nobody. `demo/stages.ts` and `demo/handlers/stages.ts` belong to 2z alone |
| `web/e2e/keys.spec.ts` | s2 | the three keys in `LISTED`, because the dialog shows them. Their steps stand in `stages.spec.ts` | j: a test for `Ctrl Enter` in the dialog |
| UI reference | j | a new section 20 | s1 (before): section 19 |
| `README.md` | j | a part on stages | j. **One after the other**: the second starts from a `main` that has the first |

**For 2y d3 and e2.** After 2z s1, `CompiledFilter::new(files, work, chain, list)` takes a `Chain` and not a text. For a plain text, such as `--filter`:

```rust
let chain = Chain::of(text, Vec::new())?;   // `None`: the text is blank, so there is no filter
```

`Chain` and `CompiledFilter` are both `pub(crate)`. A view of a stage needs nothing: `export` gets its `Filter` from the view.

**For 2y f3.** What 2z s2 leaves in `openExport` in `bulk.ts`, and what the new dialog keeps:

| The view | Title | Lines at the top |
|---|---|---|
| all records (`place.filter === null`) | `Export records` (f3) | `All records` (f3) |
| a filter, no stage | `Export matching records` | `Where <filter>` |
| a stage, empty bar | `Export matching records` | `In <chain>` |
| a stage and a filter | `Export matching records` | `In <chain>`, then `Where <filter>` |

`<chain>` is `['All records', ...wayTo(place.stages, place.stage).map((one) => labelOf(place.stages, one))].join(' › ')`, in `p.where-line.stage-line`. Whether a view is filtered is asked with `place.filter !== null`; whether there is a `Where` line with `place.filter.text !== ''`. The test `the export says in which stage it is` (`bulk.test.ts`, by 2z s2) stays.

**The one functional link:** an export and a query name a `view`, and the view of a stage has only the records of that stage. So `$` is the stage without a line of code in either phase. Package **q** proves it after both phases have joined.

## Rules for every package

"Rules for every package" of the 2x plan hold as they stand (start, task list first, commits, one push at the end, tests that decide by state and can fail, threads, locks, report, "You must not"), with these changes:

- The task list is `docs/superpowers/plans/2026-12-25-bigjson-phase-2z-<id>-<short name>.md`; the first commit is `docs: add the task list of package <id>`.
- The records of a chain are always compared with those of its links tested one by one, never with a list written by hand alone.
- A package that finds that it must change a file of "Beside phase 2y" stops and reports it.

Every package has the same first and last steps:

- [ ] Write the task list, with an answer to each point under "Decisions left to the package", and commit it.
- [ ] For each task: the tests, see them fail, the code, see them pass, the commit.
- [ ] Run all checks, push once, report.

## Decided in the plan

Spec 8b leaves these open. The owner has confirmed those that he was asked about: see "Decided by the owner on 2026-12-25" at the end.

**The chain and the rest**

1. **How a chain becomes one condition.** The links are parsed one by one and joined with `and` in the syntax tree, not as text. So an error is told with its own link and its own span, and one scan of a record picks the fields of all links. They are asked from the top; the first *false* ends it. After an *unknown* the next ones are still asked, as `and` does: it can only cost time on broken records, and never gives another result.
2. **What the rest is.** All records of the parent for which the condition is **not true**: false or unknown. So of a stage and its rest every record of the parent is in exactly one. That is not `not (…)`:

   | Record | `level == "error"` | `not (level == "error")` | the rest |
   |---|---|---|---|
   | valid, `error` | true | false | not in it |
   | valid, `info` | false | true | in it |
   | broken | unknown | unknown, not shown | in it |
   | broken, and the filter is `"panic"`, which stands in its text | true | false | not in it |
   | above 64 MiB | unknown | unknown, not shown | in it |

3. **Records too large to test** that are in a rest are matches there and do not count as "too large to test". Below that rest, a filter that reads a field does not get them, and there they count.
4. **Marked texts** are those of the bar's filter, or with an empty bar those of the last stage of the chain, also when that is a rest.
5. **Limits of a chain.** The limits of one filter hold for all links together: 100 regular expressions (an edit can push a stage *below* over it: that one then does not open, and the message names the link), and 1 MiB for the stages (and 1 MiB for the bar, as before). The filters and names of one tree take at most 1 MiB together.
6. **"Copy as one filter"** puts each link in parentheses, also where none are needed, and joins them with `and`. A rest is written as `(not (C) or $valid == false or $bytes > 67108864)`. Where some tests of `C` can be answered for a broken record, those two parts get `and not (C')`, `C'` being `C` without the tests that cannot be answered: see "A chain as one text" under "Seams". One exception: a member whose *name* is above 16 MiB is not read at all, and the copied text does not find it. A copy that is longer than a filter may be, or too deep, is refused.
7. **Field indexes** answer a chain as they answer one filter. `unindexed` names the fields of the whole chain. A rest is answered from an index too: broken records are sure matches of it when its condition reads a field.
8. **Profile and suggestions** in a stage are those of the container: the field list, the shares and the suggested conditions do not change from stage to stage. A click on one applies it in the bar, so within the stage.
9. **Kept results.** A filter that becomes a stage keeps the name of its pass, so nothing is counted twice. Beyond the current and two earlier results of a container, going back counts again (spec 21).

**The tree**

10. **Ids** are whole numbers from 1, given by the server, unique in one tree. The hub keeps the highest that it has ever given in a tree, so none is given twice while the file is open: the pages know places and counts by it. In every list of stages a parent stands before its children; the rest of the order is that in which they were made.
11. **No stage twice.** A parent has at most one child with the same text and the same `rest`. "Next stage" with a filter that is there already, and "The rest" when it is open already, lead to that one.
12. **A stage and its rest have one filter.** Editing either changes both, and so everything below both. Deleting one leaves the other.
13. **Edit** shows the stage, puts its filter into the bar and marks it as edited. Only `Enter` in the bar changes the stage, then its records are read again; `Esc` and the `×` of the bar end it with the bar empty and nothing changed. A click on a condition elsewhere (history, cheat sheet, suggestion, field card, "Filter by this") puts it into the bar in place of what stands there, or with Shift adds it with `and`, and applies nothing. "Next stage" is off meanwhile. The server parses the text before it changes anything: a filter that does not parse is refused under the bar, as always. An empty text is refused.
14. **Names** have 1 to 64 characters without control characters, and need not be unique. An empty one takes the name away.
15. **What is shown without a name:** the filter; for a rest, `the rest` when it stands below its counterpart in the tree, otherwise, and in the chain, `the rest of <name or filter of the counterpart>`.

**Tabs, sessions, files**

16. **The trees live in the server**, in the hub, also with a session. Otherwise they would not outlive a page that is loaded again, and a second tab could not follow. So there are three requests and an event that spec 8b does not name: `stages.get`, `stages.change`, `stages.text`, `stages.updated`. Changes are steps (`add`, `edit`, `rename`, `delete`), as for the filter history, so two tabs do not overwrite each other. They work with `--read-only`.
17. **What a second tab sees:** the same tree at once, and its own stage on its own screen. When another tab deletes the stage on the screen, the nearest one above it that is still there is shown, with a word. When another tab edits a stage of its chain, its records are read again at the same place.
18. **What `session.save` carries:** what spec 8b lists. The structure (parents, names, texts) is taken from the hub when it has the tree; of the message only the places count then. So a tab that is behind cannot bring a deleted stage back. A tree in a list that this tab does not name stays in the session as long as the hub has it, or has never been asked for it. A tree that the hub knows to be empty is gone from the state too. **A save adds nothing to what the message names**: a file that it does not name keeps all its places, their filters, stages and anchors, and the one that it shows first. A tree for which neither the message nor the state has a place gets one behind the other places of its file.
19. **The format of the state file stays `format: 1`.** `stages` and `stage` are two more optional fields of a place. **An older state** without them has no tree. **An older bigjson** keeps fields that it does not know and writes them back, so it shows all records where a stage was. Two limits: a list that is not on its screen and that nobody has moved there is not sent by its page, so that place goes, and its tree with it; and it changes `filter` and `anchor` but leaves `stage`, so the new bigjson then reads that filter as one inside the stage.
20. **A tree from the disk is checked.** Out go: a stage with id 0 or an id that is there already; one whose parent does not stand before it; one deeper than 20; what comes after 500 stages or 1 MiB; one that doubles another (11); one with a blank text; and everything below such a stage. A bad name is left out, its stage stays. `stage` that leads nowhere is left out. A regular expression is not compiled here; one that is wrong shows when its view is opened.
21. **More than 20 lists of a file, or a state above 64 MiB:** places without a tree are dropped before places with one. When a tree has to go, the page says it once for each file as long as the session is open: "The session has no room for the stages of N lists in `<file>`. They stay until bigjson ends."
22. **"All records"** has no place of its own in the state file. While the page is open its place is remembered; after a new start it begins at the top, unless it was on the screen.
23. **Closing a file** drops its trees, as does reopening it as the other kind; neither comes back from the state of the session. "Rebuild" and growth keep them. **"Reload" of a file that has changed:**

    | The tree of | With a session | Without a session |
    |---|---|---|
    | the file's own container | stays | stays |
    | a list inside | goes with its list, when the session knows the names that lead there and finds it by them (spec 14a, "Opening a session"); otherwise it goes | goes: nothing names the list, and at its old place there can be another one |
    | a list inside, when the file turns out to be the same or has only grown | stays | stays |

    The places in all stages lose their record then and keep their share of the bytes, as the place itself does. The page says "The stages of this list are gone: the file has changed." when it showed one.

**The page**

24. **Where there is no stage, nothing is new** but the button. The chain and the panel come with the first stage and go with the last one.
25. **Next stage** takes what stands in the bar: a text that was not applied yet is applied first, and nothing more happens when it is refused. The records on the screen stay, because they are the same.
26. **Keys:** `N` Next stage and `T` the tree, both not while typing; `⌘Enter` / `Ctrl Enter` in the bar: apply and make it a stage. In the tree: `↑ ↓ Home End` move, `→ ←` open, close and go in or out, `Enter` or `Space` show, `F2` rename, `E` edit, `Delete` delete, `Shift F10` or the menu key the menu.
27. **A count** is known when a stage was on the screen with an empty bar and was counted to the end. It is forgotten when the file grows, changes or is read again, and when a filter of its chain changes. Until then `…`.
28. **"Show in context"** clears the bar's filter and stays in the stage. With an empty bar it shows the record in the stage above.
29. **An empty stage** says "No records are left at this stage" with the button `Back to <parent>`. With a filter in the bar it says "No record matches the filter", as before.

## Seams

Everything here is on `main` after s1 and s2. Rust code is written from the scratch copy that compiled. The blocks marked `diff` show edits in files that exist; line numbers are left out, because 2y s2 changes these files first.

### Limits (`limits.rs`, written by s1)

```rust
// ---------------------------------------------------------- stages, section 8b

/// Most stages in a chain, from the top to the last one (spec section 8b).
pub const STAGE_DEPTH_MAX: usize = 20;

/// Most stages in the tree of one container (spec section 8b).
pub const STAGES_MAX: usize = 500;

/// Most that the filters and names of one tree take together. The spec fixes none; it is
/// as much as one filter may have, so a chain always fits into one.
pub const STAGE_TEXTS_MAX_BYTES: u64 = MIB;

/// Longest name of a stage, in characters: as that of a session.
pub const STAGE_NAME_MAX_CHARS: usize = SESSION_NAME_MAX_CHARS;
```

### Core: a chain (`cond/chain.rs`, written whole by s1; `joined_text` by a)

```rust
//! Several conditions as one: the stages of design spec, section 8b.
//!
//! A chain is no text. Its parts are compiled one by one and joined in the tree, so an
//! error stays in the part that has it. [`joined_text`] writes a chain as one text.

mod text;

use super::facts::facts;
use super::lexer::{Lexical, PATTERNS_MAX, tokens};
use super::needs::Needs;
use super::outside::{Core, Outside};
use super::parser::parse;
use super::program::program;
use super::tree::Tree;
use super::{Condition, ConditionError, TextSpan};

pub use text::joined_text;

/// A condition of a chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link<'a> {
    /// The text of the condition.
    pub text: &'a str,
    /// The records for which the condition is **not true** go on: also those for which
    /// it is unknown.
    pub is_rest: bool,
}

/// Why a chain does not compile.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{error}")]
pub struct ChainError {
    /// The place of the link that has the error, from 0.
    pub link: usize,
    /// Its spans count in the text of that link.
    pub error: ConditionError,
}

/// Compiles a chain. A record matches when every link lets it through; they are asked
/// from the first one on, and the first `false` ends it. The texts to mark are those of
/// the last link. With one link that is no rest it is [`compile`](super::compile).
///
/// The limit for regular expressions holds for the whole chain.
///
/// # Errors
///
/// That of the first link that has one. A chain without links is an error, as an empty
/// text is.
pub fn compile_chain(links: &[Link<'_>]) -> Result<Condition, ChainError> {
    let mut patterns = 0;
    let mut trees = Vec::with_capacity(links.len());
    for (link, Link { text, is_rest }) in links.iter().enumerate() {
        let tree = parsed(text, &mut patterns).map_err(|error| ChainError { link, error })?;
        trees.push(if *is_rest {
            Tree::Rest(Box::new(tree))
        } else {
            tree
        });
    }
    let Some(last) = trees.last() else {
        let error = parsed("", &mut patterns).err();
        let nothing = TextSpan { start: 0, end: 0 };
        let message = "Expected a field or a value".to_owned();
        let error = error.unwrap_or(ConditionError::Syntax {
            message,
            span: nothing,
        });
        return Err(ChainError { link: 0, error });
    };
    let (_, highlights) = facts(last);
    let tree = if trees.len() == 1 {
        trees.remove(0)
    } else {
        Tree::And(trees)
    };
    Ok(Condition {
        program: program::<Core>(&tree),
        reads: facts(&tree).0,
        highlights,
        needs: Needs::new(&tree),
    })
}

/// The tree of one link. `patterns` is how many regular expressions there were before it.
fn parsed(text: &str, patterns: &mut usize) -> Result<Tree, ConditionError> {
    let tokens = tokens(text);
    let mut own = tokens
        .iter()
        .filter(|token| matches!(token.kind, Lexical::Regex(_)));
    let allowed = PATTERNS_MAX.saturating_sub(*patterns);
    if let Some(token) = own.clone().nth(allowed) {
        let units = |end: usize| text[..end].encode_utf16().count();
        return Err(ConditionError::Pattern {
            message: format!("These stages have more than {PATTERNS_MAX} regular expressions"),
            span: TextSpan {
                start: units(token.start),
                end: units(token.end),
            },
        });
    }
    *patterns += own.by_ref().count();
    parse(text, &tokens, Core::DAY_EXISTS).map_err(|mistake| mistake.into_error(text))
}

#[cfg(test)]
mod tests;
```

`joined_text`, in `cond/chain/text.rs`; until a the stub gives a `ConditionError::Syntax` with "This version of bigjson cannot do this yet.":

```rust
/// A chain as one condition that has the same records, for any record: valid, broken or
/// too large to test. The one exception is a member with a name above 16 MiB.
///
/// It can be longer than a filter may be, or have too many regular expressions or
/// levels for one: the caller compiles it to find out.
///
/// # Errors
///
/// As [`compile_chain`].
pub fn joined_text(links: &[Link<'_>]) -> Result<String, ChainError>;
```

**A chain as one text.** The core (a) and the demo server (w) build the same text, byte for byte. A chain of one link that is no rest is its own text, trimmed. Otherwise each link is `(text)` or its rest, trimmed, with exactly these parentheses, joined with ` and `. The rest of `C`:

1. Split `C` into its **tests**, the smallest parts between `and`, `or`, `not` and the parentheses around them (Conditions reference, section 11), each with whether an odd number of `not` stands before it. On the tokens: at depth 0 of `(` and `[` split at `and` and `or`, take off leading `not`s, and go into a part whose first parenthesis closes at its end. `(a) == 5` is a test, `(a == 1) != (b == 1)` too.
2. A test is **answered on a broken record** when no path stands in it, and **on a too large one** when `$line`, `$bytes` or `$key` stands in it and neither a path, `$valid`, `$raw` nor a text search does (`Uses` in `program.rs`).
3. Start with `(not (C)`. For broken records with the words `$valid == false`, then for too large ones with `$bytes > 67108864` (from `TESTED_RECORD_MAX_BYTES`):
   - all tests answered: nothing, `not (C)` is right already;
   - none answered: ` or <words>`;
   - some: ` or <words> and not (C')`. `C'` is `C` with each test that is not answered replaced by `$bytes < 0`, or by `$bytes >= 0` when an odd number of `not` stands before it: both are known of every record, and neither helps to make `C'` true. The rest of the text of `C` stays as it is written.
4. End with `)`.

The cases, which a and w both run (`a_chain_as_text`). The chain is `service == "pay"` and then the rest of …; the text is `(service == "pay") and ` and …:

| The rest of | Text |
|---|---|
| `level == "error"` | `(not (level == "error") or $valid == false or $bytes > 67108864)` |
| `"timeout"` | `(not ("timeout") or $bytes > 67108864)` |
| `$line > 5` | `(not ($line > 5))` |
| `level == "error" or "panic"` | `(not (level == "error" or "panic") or $valid == false and not ($bytes < 0 or "panic") or $bytes > 67108864)` |
| `not (a or "x") and b` | `(not (not (a or "x") and b) or $valid == false and not (not ($bytes >= 0 or "x") and $bytes < 0) or $bytes > 67108864)` |

And without a rest: ` a == 1 ` alone gives `a == 1`; `a` and `b or c` give `(a) and (b or c)`.

### Core: the node `Rest` (files of `cond` that exist, written whole by s1)

```diff
--- crates/bigjson-core/src/cond/tree.rs
@@
+    /// The rest of a stage: true exactly where the inside is not true, so also where it is
+    /// unknown. No text gives it; only `compile_chain` makes it.
+    Rest(Box<Tree>),
--- crates/bigjson-core/src/cond/program.rs
@@
+    /// See [`Tree::Rest`].
+    Rest(Box<Logic<P>>),
@@
+            Tree::Rest(inner) => Logic::Rest(Box::new(self.logic(inner))),
--- crates/bigjson-core/src/cond/eval.rs
@@
+            Logic::Rest(inner) => (!self.logic::<O>(inner).is_true()).into(),
--- crates/bigjson-core/src/cond/facts.rs
@@
-            Tree::Not(inner) | Tree::Group(inner) => self.test(inner, place),
+            Tree::Not(inner) | Tree::Rest(inner) | Tree::Group(inner) => self.test(inner, place),
@@
-            Tree::Or(_) | Tree::And(_) | Tree::Not(_) => self.test(tree, place),
+            Tree::Or(_) | Tree::And(_) | Tree::Not(_) | Tree::Rest(_) => self.test(tree, place),
--- crates/bigjson-core/src/cond/lexer.rs
@@
-const PATTERNS_MAX: usize = 100;
+pub(super) const PATTERNS_MAX: usize = 100;
--- crates/bigjson-core/src/cond/columns/plan.rs
@@
+    Rest(Box<Part>),
@@
+            Logic::Rest(inner) => Part::Rest(Box::new(self.logic(inner))),
@@
-            Logic::Not(inner) => self.logic(inner, in_item),
+            Logic::Not(inner) | Logic::Rest(inner) => self.logic(inner, in_item),
--- crates/bigjson-core/src/cond/columns/decide.rs
@@
+            (Logic::Rest(logic), Part::Rest(part)) => Ok(self.logic(logic, part)?.rest()),
--- crates/bigjson-core/src/cond/columns/sets.rs
@@
+    /// True where the result is false or unknown, false where it is true.
+    pub(super) fn rest(self) -> Self {
+        Self {
+            can_be_true: either(&self.can_be_false, &self.can_be_unknown),
+            can_be_unknown: vec![0; self.can_be_true.len()],
+            can_be_false: self.can_be_true,
+        }
+    }
+
--- crates/bigjson-core/src/cond.rs
@@
+mod chain;
@@
+pub use chain::{ChainError, Link, compile_chain, joined_text};
```

`Needs` needs no change: a node that it does not know says nothing, so a rest never lets a record be skipped, and the other links still do. The pass needs no change either.

### Protocol (written by s1)

New `protocol/stages.rs`:

```rust
//! `stages.*`: filters on filters, as a tree (design spec, section 8b).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::{ContainerPath, FileId, is_false};

/// The number of a stage in the tree of its container, from 1, given by the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
pub struct StageId(pub u32);

/// The filter of a stage, as a link of a chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StageFilter {
    pub text: String,
    /// The records for which `text` is not true, broken ones included. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub rest: bool,
}

/// A stage. In a list of stages a parent stands before its children.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Stage {
    pub id: StageId,
    /// Absent: it lies directly in the container.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parent: Option<StageId>,
    /// Absent when the user gave none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    pub text: String,
    /// As in `StageFilter`.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub rest: bool,
}

/// `stages.get`: the tree of a container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StagesGet {
    pub file: FileId,
    pub container: ContainerPath,
}

/// `stages.change`: one step on the tree of a container, so that two tabs do not
/// overwrite each other's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StagesChange {
    pub file: FileId,
    pub container: ContainerPath,
    pub change: StageChange,
}

/// - `add`: a new stage. When the parent has one with the same `text` and `rest`
///   already, nothing changes, and the answer names that one.
/// - `edit`: another filter for a stage, and for its rest, or for the stage whose rest
///   it is.
/// - `rename`: without `name` it is shown by its filter again.
/// - `delete`: the stage and all below it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum StageChange {
    Add {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        parent: Option<StageId>,
        text: String,
        #[serde(default, skip_serializing_if = "is_false")]
        #[ts(as = "Option<bool>", optional)]
        rest: bool,
    },
    Edit {
        stage: StageId,
        text: String,
    },
    Rename {
        stage: StageId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        name: Option<String>,
    },
    Delete {
        stage: StageId,
    },
}

/// The answer to `stages.get` and `stages.change`: the whole tree as it is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StagesAnswer {
    /// The stage that was added, or was there already. Only after `add`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub stage: Option<StageId>,
    pub stages: Vec<Stage>,
}

/// `stages.text`: a chain as one condition with the same records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StagesText {
    /// From the top.
    pub within: Vec<StageFilter>,
}

/// The answer to `stages.text`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StagesTextAnswer {
    pub text: String,
}

/// `stages.updated`: another tab has changed the tree of a container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StagesUpdated {
    pub file: FileId,
    pub container: ContainerPath,
    pub stages: Vec<Stage>,
}
```

Changes of messages that exist:

```diff
--- crates/bigjson/src/protocol/views.rs
@@
 use super::common::{ContainerPath, FileId, RecordId, ValuePath, ViewId, is_false, nullable};
+use super::stages::StageFilter;

@@
         text: String,
+        /// The chain of stages above `text`, from the top: only their records are
+        /// tested. `text` may be empty then. Absent: all records are.
+        #[serde(default, skip_serializing_if = "Vec::is_empty")]
+        #[ts(as = "Option<Vec<StageFilter>>", optional)]
+        within: Vec<StageFilter>,
     },
--- crates/bigjson/src/protocol/sessions.rs
@@
 use super::events::ErrorCode;
+use super::stages::{Stage, StageId};

@@
     pub fraction: f64,
+    /// Its tree. Absent when there is none.
+    #[serde(default, skip_serializing_if = "Vec::is_empty")]
+    #[ts(as = "Option<Vec<SessionStage>>", optional)]
+    pub stages: Vec<SessionStage>,
+    /// The stage on the screen: `filter`, `anchor` and `fraction` are about it. Absent:
+    /// all records.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub stage: Option<StageId>,
+}
+
+/// A stage with the place at which it was left. The other fields are those of `Stage`.
+#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
+pub struct SessionStage {
+    pub id: StageId,
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub parent: Option<StageId>,
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub name: Option<String>,
+    pub text: String,
+    #[serde(default, skip_serializing_if = "is_false")]
+    #[ts(as = "Option<bool>", optional)]
+    pub rest: bool,
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub anchor: Option<SessionAnchor>,
+    /// 0 for a stage that was never shown.
+    pub fraction: f64,
 }
@@
 }
+
+impl From<SessionStage> for Stage {
+    fn from(stage: SessionStage) -> Self {
+        let SessionStage {
+            id,
+            parent,
+            name,
+            text,
+            rest,
+            ..
+        } = stage;
+        Self {
+            id,
+            parent,
+            name,
+            text,
+            rest,
+        }
+    }
+}
--- crates/bigjson/src/protocol/events.rs
@@
 use super::sessions::SessionUpdated;
+use super::stages::StagesUpdated;
 use super::views::{DocumentError, ViewRecord, WindowEnd};
@@
     IndexUpdated(ContainerIndexes),
+    #[serde(rename = "stages.updated")]
+    StagesUpdated(StagesUpdated),
     #[serde(rename = "error")]
@@
     pub span: Option<TextRange>,
+    /// The place in `within` of the filter that is wrong, from 0; `span` counts in its
+    /// text. Absent: it is `text`, or no stage is concerned.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub link: Option<u64>,
 }
@@
 /// - `index_refused`: an index cannot be made or kept.
+/// - `stage_refused`: a stage cannot be added or changed, or is no longer there.
 #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
@@
     IndexRefused,
+    StageRefused,
 }
--- crates/bigjson/src/protocol/requests.rs
@@
 };
+use super::stages::{StagesAnswer, StagesChange, StagesGet, StagesText, StagesTextAnswer};
 use super::views::{
@@
     IndexDelete "index.delete" => Empty;
+    StagesGet "stages.get" => StagesAnswer;
+    StagesChange "stages.change" => StagesAnswer;
+    StagesText "stages.text" => StagesTextAnswer;
     StorageGet "storage.get" => StorageGetAnswer;
```

| Code | When | Sentence |
|---|---|---|
| `stage_refused` | `view.open`, `stages.change` | "A chain has at most 20 stages" |
| `stage_refused` | `stages.change` | "A list has at most 500 stages. Delete some first." |
| `stage_refused` | `stages.change` | "The filters of these stages are too long together. Delete some stages first." |
| `stage_refused` | `stages.change` with an id that is not there | "This stage is no longer there" |
| `stage_refused` | `edit` to a filter that a stage beside it has | "There is a stage with this filter already" |
| `filter` | `stages.change` with a blank text | "A stage needs a filter" |
| `filter`, `regex` | `stages.change` with a text that does not parse | as for `view.open`, with `span` and without `link` |
| `filter`, `regex` | `view.open`: a link does not parse | the sentence of that link, with `link` and `span` |
| `filter` | `view.open`: the stages have more than 1 MiB | "The filters of these stages are too long together" |
| `regex` | `view.open`: more than 100 in all | "These stages have more than 100 regular expressions" |
| `filter` | `stages.text`: the copy does not compile | "This chain is too long for one filter" |
| `bad_name` | `rename` | "A name has 1 to 64 characters" |

Rules of the messages:

- **`view.open`**: `within` is the chain down to the stage on the screen, that stage included. `text` is what is applied in the bar, `""` when nothing is. Both empty: all records, as `spec: null`.
- **`stages.get`** answers with the tree; an empty list when there is none.
- **`stages.change`** answers the asking tab with the whole tree. `stages.updated` goes to **all other tabs** that have been greeted, under the same lock, so all tabs see the changes in one order. An `add` that found the stage there already sends no event.
- All three work with `--read-only` and without a session. `stages.text` needs no open file.

### Server (written by s1, except the stubs)

`session/chain.rs`, whole:

```rust
//! What a view with a filter tests: the stages above, and the text of the bar.

use bigjson_core::cond::{ChainError, Condition, Link, compile_chain};
use bigjson_core::limits::{STAGE_DEPTH_MAX, STAGE_TEXTS_MAX_BYTES};

use super::filter::{is_blank, trimmed};
use crate::failure::Failure;
use crate::prefs::check_length;
use crate::protocol::{ErrorCode, StageFilter};

/// At least one condition, each of them not blank.
pub(crate) struct Chain {
    links: Vec<StageFilter>,
    /// How many of them are stages. The one behind them is the text of the bar.
    stages: usize,
}

impl Chain {
    /// `None` when all records are to be shown.
    ///
    /// # Errors
    ///
    /// `stage_refused`: too many stages. `filter`: too long, alone or together.
    pub fn of(text: String, within: Vec<StageFilter>) -> Result<Option<Self>, Failure> {
        check_length(&text)?;
        let stages = within.len();
        if stages > STAGE_DEPTH_MAX {
            let message = format!("A chain has at most {STAGE_DEPTH_MAX} stages");
            return Err(Failure::new(ErrorCode::StageRefused, message));
        }
        let bytes: usize = within.iter().map(|link| link.text.len()).sum();
        if bytes as u64 > STAGE_TEXTS_MAX_BYTES {
            let message = "The filters of these stages are too long together";
            return Err(Failure::new(ErrorCode::Filter, message));
        }
        let mut links = within;
        if !is_blank(&text) {
            links.push(StageFilter { text, rest: false });
        }
        Ok((!links.is_empty()).then_some(Self { links, stages }))
    }

    /// Two chains with one name have the same records. A filter that has become a stage
    /// keeps its name, and with it the result of its pass.
    pub fn name(&self) -> String {
        if let [StageFilter { text, rest: false }] = &self.links[..] {
            return format!("filter:{}", trimmed(text));
        }
        let links = self
            .links
            .iter()
            .map(|link| (trimmed(&link.text), link.rest));
        let links: Vec<_> = links.collect();
        format!("stages:{}", serde_json::json!(links))
    }

    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.links.iter().map(|link| link.text.as_str())
    }

    /// On a thread with the stack for it.
    pub fn compile(&self) -> Result<Condition, Failure> {
        let links = self.links.iter().map(|link| Link {
            text: &link.text,
            is_rest: link.rest,
        });
        let links: Vec<_> = links.collect();
        compile_chain(&links).map_err(|ChainError { link, error }| Failure {
            link: (link < self.stages).then_some(link as u64),
            ..error.into()
        })
    }
}
```

New in `server/work.rs`: `Work::compile_chain(&self, chain: Chain) -> Result<Condition, Failure>`. `Work::compile` stays, for b. `Conditions::room` takes `&Chain` in place of the text and adds up the guesses of the links. `CompiledFilter::new` takes a `Chain`. `Failure` gets `link: Option<u64>`.

The hooks:

```diff
--- crates/bigjson/src/files.rs
@@
             let _step = self.in_one_step();
+            let session = read.session.as_ref();
+            // Until the state has the lists where they are now, too.
+            let _turn = session.map(|it| it.trees_turn());
+            // The state can be large: not under the hub. It has the path of the old state
+            // of the file.
+            let old = shown_path(&self.get(file.id)?.path);
+            let known = session.map(|it| it.trees_of(&old)).unwrap_or_default();
             let mut hub = self.hub();
@@
             let gone = hub.replace_file(Arc::clone(file))?;
+            if read.is_other_kind {
+                hub.trees.clear(file.id);
+            } else {
+                for (list, tree) in known {
+                    // One that no page has asked for yet moves, too.
+                    hub.trees.begin(file.id, &list, tree);
+                }
+                hub.trees.follow(file.id, |path| read.moved.of(path));
+                hub.trees.is_all_known(file.id);
+            }
             self.forget_copies_of_others(&hub);
--- crates/bigjson/src/files/hub.rs
@@
 use crate::session::tab::{Event, Load, Tab};
+use crate::stages::Trees;

@@
     views: HashMap<ViewId, Arc<View>>,
+    /// The stages of the containers that some tab has shown.
+    pub trees: Trees,
     last_file: u64,
@@
         file.close();
+        if !is_read_again {
+            self.trees.forget(file.id);
+        }
         for tab in &self.tabs {
--- crates/bigjson/src/files/restore.rs
@@

-    fn of(&self, container: &ContainerPath) -> Option<ContainerPath> {
+    pub(super) fn of(&self, container: &ContainerPath) -> Option<ContainerPath> {
         if container.0.is_empty() {
@@
             move_places(state, &path, &path, &seat.key, moved);
+            if *is_other_kind {
+                // The stages are about the records of before.
+                let places = state.view.places.iter_mut();
+                for place in places.filter(|place| place.file == path) {
+                    place.stages.clear();
+                    place.stage = None;
+                }
+            }
             for known in state.files.iter_mut().filter(|it| it.key == seat.key) {
@@
             place.anchor = None;
+            for stage in &mut place.stages {
+                stage.anchor = None;
+            }
         }
--- crates/bigjson/src/files/conditions.rs
@@
 use crate::protocol::{ContainerPath, ErrorCode, FileId};
+use crate::session::chain::Chain;

@@
     /// the old view and says it at the filter.
-    pub fn room(&self, name: &str, text: &str, list: &List) -> Result<Room, Failure> {
+    pub fn room(&self, name: &str, chain: &Chain, list: &List) -> Result<Room, Failure> {
         if let Some(room) = self.share(name, list) {
@@
         // Without the lock: the text can be long.
-        self.room_for(name, filter_bytes(text, threads()), list)
+        let bytes = chain.texts().map(|text| filter_bytes(text, threads()));
+        self.room_for(name, bytes.fold(0, u64::saturating_add), list)
     }
--- crates/bigjson/src/session/filter.rs
@@

+use super::chain::Chain;
 use super::tab::{Event, Tab};
@@
 use crate::files::{Files, InUse, Track, View, is_walking, lock, not_open};
-use crate::prefs::check_length;
 use crate::protocol::{ErrorCode, ErrorReport, Highlight, ServerEvent, ViewCount, ViewId};
@@

+/// A text without the blanks around it.
+pub(super) fn trimmed(text: &str) -> &str {
+    text.trim_matches(is_space)
+}
+
 /// The byte-order mark is a blank there, and "next line" is not.
@@
         work: &Work,
-        text: String,
+        chain: Chain,
         list: &List,
@@
         // One that is in use is not compiled again, whatever blanks are around it.
-        check_length(&text)?;
-        let name = format!("filter:{}", text.trim_matches(is_space));
+        let name = chain.name();
         // Before it is compiled: that is what takes the memory.
-        let room = files.conditions().room(&name, &text, list)?;
+        let room = files.conditions().room(&name, &chain, list)?;
         let condition = match room.find() {
             Some(condition) => condition,
-            None => room.place(work.compile(text).await?),
+            None => room.place(work.compile_chain(chain).await?),
         };
@@
             span: None,
+            link: None,
         })));
--- crates/bigjson/src/session/requests.rs
@@

+use super::chain::Chain;
 use super::filter::{self, CompiledFilter, Filter};
@@
 use super::tab::{Call, Holder, Kind, Tab};
-use super::{analyze, export, indexes, records, saved, storage, switch, windows};
+use super::{analyze, export, indexes, records, saved, stages, storage, switch, windows};
 use crate::browse::shown_path;
@@
             ClientRequest::IndexRebuild(request) => indexes::rebuild(self, request).await,
+            ClientRequest::StagesGet(request) => stages::get(self, request).await,
+            ClientRequest::StagesChange(request) => stages::change(self, request).await,
+            ClientRequest::StagesText(request) => stages::text(self, request).await,
             // Done when it was read.
@@
             Some(ViewSpec::Schema { .. }) => return Err(not_yet()),
-            Some(ViewSpec::Filter { text }) if filter::is_blank(&text) => None,
-            Some(ViewSpec::Filter { text }) => {
-                let list = List {
-                    tab: self.tab.id,
-                    file: request.file,
-                    container: request.container.clone(),
-                };
-                Some(CompiledFilter::new(&self.app.files, &self.app.work, text, &list).await?)
-            }
+            Some(ViewSpec::Filter { text, within }) => match Chain::of(text, within)? {
+                None => None,
+                Some(chain) => {
+                    let list = List {
+                        tab: self.tab.id,
+                        file: request.file,
+                        container: request.container.clone(),
+                    };
+                    Some(CompiledFilter::new(&self.app.files, &self.app.work, chain, &list).await?)
+                }
+            },
         };
--- crates/bigjson/src/session/tab.rs
@@
     },
+    /// The tree of stages of a container, by the text of its path. Each event has all of it.
+    Stages {
+        file: FileId,
+        container: String,
+    },
     Files,
@@
             },
+            ServerEvent::StagesUpdated(tree) => Topic::Stages {
+                file: tree.file,
+                container: container(&tree.container),
+            },
             ServerEvent::FilesUpdated(_) => Topic::Files,
@@
         span: failure.span,
+        link: failure.link,
     }))
--- crates/bigjson/src/session/saved.rs
@@
 use crate::protocol::{
-    Empty, ErrorCode, Held, HistoryEntry, MendHow, MissingFile, MissingWhy, OpenSession, PrefsSet,
-    SessionMend, SessionPlace, SessionSave, SessionView,
+    ContainerPath, Empty, ErrorCode, FileId, Held, HistoryEntry, MendHow, MissingFile, MissingWhy,
+    OpenSession, PrefsSet, SessionMend, SessionPlace, SessionSave, SessionView, Stage,
 };
@@
 use crate::server::testing::{Clock, Gate, Hooks};
+use crate::stages::KnownTrees;

@@
     fields: OnceLock<Arc<FieldFolders>>,
+    /// Held while trees of stages and the state are brought together, so that no file is
+    /// read again in between. Taken after `Files::in_one_step` and before the hub, never
+    /// the other way round.
+    trees_turn: Mutex<()>,
     /// The number of the newest view.
@@
             fields: OnceLock::new(),
+            trees_turn: Mutex::default(),
             newest_view: Mutex::new(0),
@@
         mut open: HashSet<String>,
+        mut known: KnownTrees,
         names: Vec<NamedContainer>,
@@
             rename(&mut view, &elsewhere);
+            known.rename(&elsewhere);
             open.extend(elsewhere.into_values());
@@
             let shown: HashSet<String> = places.iter().map(|place| place.file.clone()).collect();
+            let named = places.iter();
+            let named = named.map(|it| (it.file.clone(), it.container.clone()));
+            let named: HashSet<_> = named.collect();
+            // A tab does not name a list that only another tab has shown, and a tree is
+            // work of the user. Whether there still is one, the hub knows best.
             let old = std::mem::take(&mut state.view.places);
-            places.extend(old.into_iter().filter(|place| !shown.contains(&place.file)));
+            let old = old.into_iter().map(|mut place| {
+                known.put_into(&mut place);
+                place
+            });
+            places.extend(old.filter(|place| {
+                let is_named = || named.contains(&(place.file.clone(), place.container.clone()));
+                !shown.contains(&place.file) || (!place.stages.is_empty() && !is_named())
+            }));
+            // One that the session does not have, or that is closed by now, gets none.
+            known.add_missing(&mut places);
+            places.retain(|place| files.contains_key(&place.file));
             state.view.places = places;
@@

+    /// As long as this is held, no file of the session is read again, and nobody takes trees
+    /// of stages from the state or puts some there. The caller does not hold the hub, and
+    /// does not call `Files::in_one_step` as long as it holds this.
+    pub fn trees_turn(&self) -> impl Drop + '_ {
+        lock(&self.trees_turn)
+    }
+
+    /// The trees that the state has for a file, as the pages know its path.
+    pub fn trees_of(&self, path: &str) -> Vec<(ContainerPath, Vec<Stage>)> {
+        let places = self.open_session().view.places.into_iter();
+        let places = places.filter(|place| place.file == path && !place.stages.is_empty());
+        places
+            .map(|place| {
+                (
+                    place.container,
+                    place.stages.into_iter().map(Stage::from).collect(),
+                )
+            })
+            .collect()
+    }
+
     /// As long as this is held, nothing is written, and no file is put where the state
@@

+fn ids_of(open: &HashMap<String, Arc<File>>) -> HashMap<String, FileId> {
+    let open = open.iter();
+    open.map(|(path, file)| (path.clone(), file.id())).collect()
+}
+
 /// `session.save`. `context.number` says which view is the newest: two tasks can end in
@@
     }
-    let view = request.view;
-    let open: HashMap<String, Arc<File>> = {
+    let mut view = request.view;
+    let (open, lists): (HashMap<String, Arc<File>>, Vec<_>) = {
         let hub = files.hub();
         let open = hub.files().iter();
-        open.map(|file| (shown_path(file.path()), Arc::clone(file)))
-            .collect()
+        let open: HashMap<_, _> = open
+            .map(|file| (shown_path(file.path()), Arc::clone(file)))
+            .collect();
+        // Only for the names: the trees are looked at again below.
+        let trees = hub.trees.fill(&mut view, &ids_of(&open));
+        (open, trees.lists().cloned().collect())
     };
     // Those that are known need not be looked for.
-    let wanted: Vec<(Arc<File>, &SessionPlace)> = {
+    let wanted: Vec<(Arc<File>, ContainerPath)> = {
         let known = current.locked.state().named;
         let places = view.places.iter();
-        let inside = places.filter(|place| !place.container.0.is_empty());
+        let places = places.map(|place| (place.file.clone(), place.container.clone()));
+        let all: HashSet<_> = places.chain(lists).collect();
+        let inside = all.into_iter().filter(|(_, list)| !list.0.is_empty());
         inside
-            .filter_map(|place| Some((Arc::clone(open.get(&place.file)?), place)))
-            .filter(|(file, place)| {
+            .filter_map(|(file, list)| Some((Arc::clone(open.get(&file)?), list)))
+            .filter(|(file, list)| {
                 let key = file.key();
                 let is_known = |named: &NamedContainer| {
-                    Some(&named.file) == key.as_ref() && named.container == place.container
+                    Some(&named.file) == key.as_ref() && named.container == *list
                 };
@@
     } else {
-        let wanted: Vec<_> = wanted
-            .into_iter()
-            .map(|(file, place)| (file, place.container.clone()))
-            .collect();
         let _turn = context.tab.turn(Kind::Record).await;
@@
     };
-    let open = open.into_keys().collect();
-    // The state can be large, and is copied for a change.
-    current.show(context.number, view, open, names);
+    {
+        // The names can have taken long, and a file can have been read again meanwhile.
+        let _turn = current.trees_turn();
+        let (open, trees) = {
+            let hub = files.hub();
+            // One that was closed meanwhile, and maybe opened again, is another file: what
+            // the message says is about the one of before.
+            let (open, gone): (HashMap<_, _>, HashMap<_, _>) = open
+                .into_iter()
+                .partition(|(_, file)| hub.file(file.id()).is_ok());
+            view.places.retain(|place| !gone.contains_key(&place.file));
+            let trees = hub.trees.fill(&mut view, &ids_of(&open));
+            (open.into_keys().collect(), trees)
+        };
+        // The state can be large, and is copied for a change. Not under the hub.
+        current.show(context.number, view, open, trees, names);
+    }
     context.answer(&Empty {});
--- crates/bigjson/src/saved_sessions/content.rs
@@
 use crate::protocol::{
-    ContainerPath, ErrorCode, FileKind, HistoryEntry, SessionAnchor, SessionPlace, SessionView,
+    ContainerPath, ErrorCode, FileKind, HistoryEntry, SessionAnchor, SessionPlace, SessionStage,
+    SessionView, StageId,
 };
@@
     fraction: f64,
+    #[serde(skip_serializing_if = "Vec::is_empty")]
+    stages: Vec<SessionStage>,
+    #[serde(skip_serializing_if = "Option::is_none")]
+    stage: Option<StageId>,
     #[serde(flatten)]
@@
             drop_oldest(&mut state.history, &mut over, |entry| !entry.starred);
+            // A tree is work of the user, and a place alone is not.
+            drop_oldest(&mut state.view.places, &mut over, |place| {
+                place.stages.is_empty()
+            });
             drop_oldest(&mut state.view.places, &mut over, |_| true);
@@
             fraction: place.need("fraction")?,
+            stages: place.take("stages")?.unwrap_or_default(),
+            stage: place.take("stage")?,
             container,
@@
         fraction: place.fraction,
+        stages: place.stages.clone(),
+        stage: place.stage,
     }
@@
 fn cut(state: &mut State) {
+    // Those with a tree count first: with too many, the others go.
+    let mut trees: HashMap<String, usize> = HashMap::new();
+    for place in &mut state.view.places {
+        crate::stages::make_sound(place);
+        *trees.entry(place.file.clone()).or_default() += usize::from(!place.stages.is_empty());
+    }
     let mut places: HashMap<String, usize> = HashMap::new();
+    let mut seen: HashMap<String, usize> = HashMap::new();
     state.view.places.retain(|place| {
-        let count = places.entry(place.file.clone()).or_default();
+        let kept = trees.get(&place.file).copied().unwrap_or_default();
+        if place.stages.is_empty() {
+            let count = places.entry(place.file.clone()).or_default();
+            *count += 1;
+            return *count + kept.min(SESSION_PLACES_MAX) <= SESSION_PLACES_MAX;
+        }
+        let count = seen.entry(place.file.clone()).or_default();
         *count += 1;
```

What the code above does not do yet, and s1 adds with a test for each:

- The first place of a file is the one that it shows, and always stays, also when it has no tree and 20 others have one.
- `cut` and `fitted` count the trees that they drop, for the sentence of decision 21, but only when a state is written and not when one is read.
- Without a session `read_for` gives `Moved::nothing()`, which says that every list is where it was. It compares the identities of the old and the new file (`source::compare`) and says `Since::Changed` when it is neither the same nor grown, so that `follow` drops the trees of lists inside.

`stages.rs`, by s1 with stubs for `begin`, `change`, `fill`, `put_into` and `make_sound`, whose bodies are b's. `Current::trees_turn` is held by whoever takes trees from the state or brings both together: `put_back` until the state is moved too, `save` from its last look at the hub until the end of `show`, and `stages.get` and `stages.change` while they read the state and `begin`. The order of the locks is `Files::in_one_step` (shared), `trees_turn`, the hub, the state, never the other way round. The hub owns it as `Hub::trees`, so everything in it happens under the lock of the hub, and nothing in it reads a file or compiles a text:

```rust
//! The trees of stages (design spec, section 8b): what may be in one, and the trees of
//! all open files. They live in the hub, because all tabs share them.

use std::collections::{HashMap, HashSet};

use crate::failure::Failure;
use crate::protocol::{
    ContainerPath, ErrorCode, FileId, SessionPlace, SessionView, Stage, StageChange, StageId,
};

/// The tree of a container.
#[derive(Clone, Default)]
pub(crate) struct StageTree {
    stages: Vec<Stage>,
    /// The highest id that was ever given in it. No id is given twice, because the pages
    /// know places and counts by it.
    last: u32,
}

/// The trees of the open files.
#[derive(Default)]
pub(crate) struct Trees {
    files: HashMap<FileId, FileTrees>,
}

#[derive(Default)]
struct FileTrees {
    /// Also those that are empty now.
    trees: HashMap<ContainerPath, StageTree>,
    /// What is not in `trees` has none, whatever a session says: its lists are others now.
    is_all_known: bool,
}

/// What became of a change.
pub(crate) struct Changed {
    /// After `add`: the stage that was added, or was there already.
    pub stage: Option<StageId>,
    /// `false`: the tree is as before, so nobody has to hear of it.
    pub is_changed: bool,
}

/// The trees of the open files at one moment, by the path of the file as it is shown.
#[derive(Default)]
pub(crate) struct KnownTrees {
    trees: HashMap<(String, ContainerPath), Vec<Stage>>,
    /// Files of which every tree is in `trees`.
    whole: HashSet<String>,
}

impl Trees {
    /// `None`: nobody has asked for it yet, so a session can still know one.
    pub fn get(&self, file: FileId, container: &ContainerPath) -> Option<&[Stage]> {
        let file = self.files.get(&file)?;
        let tree = file.trees.get(container).map(|tree| &tree.stages[..]);
        tree.or(file.is_all_known.then_some(&[]))
    }

    /// Takes the tree that the open session knows, unless one is known here.
    pub fn begin(&mut self, _file: FileId, _container: &ContainerPath, _known: Vec<Stage>) {}

    /// Does one step. A failed one changes nothing.
    ///
    /// # Errors
    ///
    /// `stage_refused`, and `bad_name`.
    pub fn change(
        &mut self,
        _file: FileId,
        _container: &ContainerPath,
        _change: StageChange,
    ) -> Result<Changed, Failure> {
        Err(Failure::new(
            ErrorCode::Internal,
            "This version of bigjson cannot do this yet.",
        ))
    }

    /// The file is closed.
    pub fn forget(&mut self, file: FileId) {
        self.files.remove(&file);
    }

    /// The file was read again as the other kind: it has no stages, and none come back
    /// from the session or from a tab that has not heard of it yet.
    pub fn clear(&mut self, file: FileId) {
        let trees = FileTrees {
            trees: HashMap::new(),
            is_all_known: true,
        };
        self.files.insert(file, trees);
    }

    /// The file was read again: `to` says where a container is now, `None` when it is
    /// gone. Its tree goes along, or goes. At the old path there is an empty one then.
    pub fn follow(&mut self, file: FileId, to: impl Fn(&ContainerPath) -> Option<ContainerPath>) {
        let Some(file) = self.files.get_mut(&file) else {
            return;
        };
        let old = std::mem::take(&mut file.trees);
        let paths: Vec<_> = old.keys().cloned().collect();
        for (path, tree) in old {
            if let Some(path) = to(&path) {
                file.trees.insert(path, tree);
            }
        }
        for path in paths {
            file.trees.entry(path).or_default();
        }
    }

    /// Every tree of this file is known here now: what is not has none.
    pub fn is_all_known(&mut self, file: FileId) {
        self.files.entry(file).or_default().is_all_known = true;
    }

    /// Puts the trees that are here into the places that a tab names, and gives them all.
    /// Of the stages of the tab only the places count. No place is added.
    pub fn fill(&self, _view: &mut SessionView, _open: &HashMap<String, FileId>) -> KnownTrees {
        KnownTrees::default()
    }
}

impl KnownTrees {
    /// Gives a place the tree from here, with the anchors that it has. A place whose tree
    /// is not known here stays as it is.
    pub fn put_into(&self, _place: &mut SessionPlace) {}

    /// The lists that have stages, with the path of their file.
    pub fn lists(&self) -> impl Iterator<Item = &(String, ContainerPath)> {
        let trees = self.trees.iter();
        trees
            .filter(|(_, tree)| !tree.is_empty())
            .map(|(list, _)| list)
    }

    /// Adds a place for each tree that has none, behind the other places of its file. The
    /// first place of a file is the one that it shows: without any, that is the file itself.
    pub fn add_missing(&self, places: &mut Vec<SessionPlace>) {
        let mut there: HashSet<_> = places
            .iter()
            .map(|place| (place.file.clone(), place.container.clone()))
            .collect();
        let mut files: HashSet<_> = there.iter().map(|(file, _)| file.clone()).collect();
        for list in self.lists() {
            let itself = (list.0.clone(), ContainerPath(Vec::new()));
            let first = files.insert(list.0.clone()).then_some(&itself);
            for (file, container) in first.into_iter().chain([list]) {
                if !there.insert((file.clone(), container.clone())) {
                    continue;
                }
                let mut place = SessionPlace {
                    file: file.clone(),
                    container: container.clone(),
                    filter: None,
                    anchor: None,
                    fraction: 0.0,
                    stages: Vec::new(),
                    stage: None,
                };
                self.put_into(&mut place);
                places.push(place);
            }
        }
    }

    /// The session has another path for these files: from the one here to that one.
    pub fn rename(&mut self, names: &HashMap<String, String>) {
        let trees = std::mem::take(&mut self.trees).into_iter();
        let new = |path: String| names.get(&path).cloned().unwrap_or(path);
        self.trees = trees
            .map(|((file, at), tree)| ((new(file), at), tree))
            .collect();
        self.whole = std::mem::take(&mut self.whole)
            .into_iter()
            .map(new)
            .collect();
    }
}

/// Takes out of a place what no tree can have: see the rules under "Decided in the plan".
pub(crate) fn make_sound(_place: &mut SessionPlace) {}
```

`session/stages.rs`, a stub by s1: `get`, `change` and `text`, each `pub(super) async fn(&Context, …) -> Result<(), Failure>`, already called from `Context::work`.

### TypeScript (written by s2; the bodies of `stages.ts` by w)

`web/src/stages.ts`. `wayTo`, `chainOf` and `conditionsOf` are done by s2, because opening a view needs them; the rest are stubs with these signatures:

```ts
// The stages of a container: the tree as the server has it, and what the user can do
// with it. The tab knows which stage it shows; the tree is shared by all tabs.
import type { Client } from './client.ts';
import type { Anchor, Place, TabPlace } from './files.ts';
import type { ContainerPath, FileId, Stage, StageFilter, StageId } from './protocol/index.ts';

/** `null` is the top: all records of the container. */
export type Shown = StageId | null;

/** Where a stage was left. */
export interface Left {
  anchor: Anchor | null;
  fraction: number;
}

/** What the actions need of the session. `Session` makes one; nobody else does. */
export interface StageHost {
  readonly client: Client;
  /** The place on the screen. */
  readonly place: TabPlace | null;
  /** The place of a container of an open file, if the tab knows it. */
  placeOf(file: FileId, container: ContainerPath): TabPlace | null;
  /** Opens the view of a stage at the place where it was left. `false`: the old view stays. */
  open(place: TabPlace, stage: Shown): Promise<boolean>;
  /** `Session.enterFilter`. */
  enterFilter(text: string): Promise<boolean>;
  /** Tells `stages`, and what else hangs on them. */
  changed(place: TabPlace): void;
  /** The user did something here: only then the tab saves what it shows. */
  moved(): void;
  tell(message: string): void;
  copyText(text: string | Promise<string>): Promise<void>;
}

/** The stages from the top to this one. Empty for the top, and for one that is not there. */
export function wayTo(stages: readonly Stage[], shown: Shown): Stage[] {
  const known = new Map(stages.map((stage) => [stage.id, stage]));
  const way: Stage[] = [];
  let stage = shown === null ? undefined : known.get(shown);
  // The server puts a parent before its children, so this ends.
  while (stage && way.length < stages.length) {
    way.unshift(stage);
    stage = stage.parent === undefined ? undefined : known.get(stage.parent);
  }
  return way;
}

/** `within` of a view that shows this stage. */
export const chainOf = (stages: readonly Stage[], shown: Shown): StageFilter[] =>
  wayTo(stages, shown).map(({ text, rest }) => ({ text, ...(rest && { rest }) }));

/** All conditions of the view on the screen as they were written, one below the other: to look for the names of fields in. */
export const conditionsOf = ({ stages, stage, filter }: Place): string =>
  [...wayTo(stages, stage).map(({ text }) => text), filter?.text ?? ''].join('\n');

/** A row of the tree. */
export interface StageRow {
  stage: Stage;
  /** From 1. */
  level: number;
  hasChildren: boolean;
}

/** Each stage before those below it. A rest comes directly after its counterpart. */
export function rowsOf(_stages: readonly Stage[]): StageRow[] {
  return [];
}

/** The stage of which this is the rest, or the rest of this stage. */
export function counterpartOf(_stages: readonly Stage[], _stage: Stage): Stage | null {
  return null;
}

/** All stages below one. */
export function belowOf(_stages: readonly Stage[], _id: StageId): Stage[] {
  return [];
}

/** Its name, or its filter, or `the rest of …`. In the tree, `the rest` below its counterpart. */
export function labelOf(_stages: readonly Stage[], _stage: Stage, _isInTree = false): string {
  return '';
}

/** What the page can do with stages. None of these rejects: what fails is told. */
export class Stages {
  readonly #host: StageHost;

  constructor(host: StageHost) {
    this.#host = host;
  }

  /** Asks for the tree, when the place does not have the one of the server. */
  async load(_place: TabPlace): Promise<void> {}

  /** Takes a tree of the server. The stage on the screen follows when it has changed. */
  take(_place: TabPlace, _stages: readonly Stage[]): void {}

  /** Makes the text of the bar a stage and shows that. `false`: nothing is there to make one of. */
  async next(): Promise<boolean> {
    return this.#host.place !== null && false;
  }

  /** Shows a stage of the container on the screen as it was left. */
  async show(_stage: Shown): Promise<void> {}

  /** Shows the counterpart of a stage, and makes it if it is not there. */
  async showRest(_id: StageId): Promise<void> {}

  /** Shows a stage and puts its filter into the bar. The next `Enter` changes the stage. */
  async edit(_id: StageId): Promise<void> {}

  /** The bar is empty again. */
  stopEditing(): void {}

  /** `Enter` while a stage is edited. `false`: it was refused, and `place.refused` says why. */
  async applyEdit(_place: TabPlace, _text: string): Promise<boolean> {
    return false;
  }

  /** An empty name takes it away. Rejects with a `RequestError`, for the dialog. */
  async rename(_id: StageId, _name: string): Promise<void> {}

  /** With all stages below it. When one of them is on the screen, the stage above is shown. */
  async remove(_id: StageId): Promise<void> {}

  /** Copies the chain down to this stage as one condition. Call it inside the click. */
  async copyAsFilter(_id: StageId): Promise<void> {}

  /** The records of a stage. `null`: not counted since it, or the file, has changed. */
  countOf(_place: Place, _stage: Shown): number | null {
    return null;
  }
}
```

**`place.filter` changes its meaning.** It is `null` only when all records of the container are shown. On a stage with an empty bar it is there with `text: ''` and the marks of the stage. So `Boolean(place.filter)` still means "this view has a condition", as the count, the export, the marks and a fault of the pass use it, and `place.filter?.text ?? ''` still is what is applied in the bar.

The code that reads `filter.text` and has to change:

| Where | What s2 does |
|---|---|
| `filterbar.ts`, `paint` | `×` is hidden when the bar is empty and `filter.text` is, too: on a stage alone there is nothing to clear |
| `statusbar.ts`, `showFromIndex` | the names of the indexes come from `conditionsOf(place)`, all conditions of the chain |
| `statusbar.ts`, `showHint` | the key under which an index was offered has the chain in it, so each stage can offer its own |
| `indexpanel.ts`, `showNames` | the fields of `conditionsOf(place)` come first |

`files.ts`, `savestate.ts`, `client.ts` and those above:

```diff
--- web/src/files.ts
@@
   SessionPlace,
+  Stage,
+  StageId,
   ValuePath,
@@
 } from './protocol/index.ts';
+import type { Left, Shown } from './stages.ts';
 import type { Windows } from './windows.ts';
@@

-/** The filter of the view on screen. */
+/** The condition of the view on screen: the text of the bar, and the stage below which it is. */
 export interface AppliedFilter {
-  /** Trimmed. */
+  /** What was applied in the bar, trimmed. Empty: only the stage counts. */
   readonly text: string;
@@
   readonly indexes: ContainerIndexes | null;
-  /** `null`: all records are shown. */
+  /** `null`: all records of the container are shown. */
   readonly filter: AppliedFilter | null;
+  /** The tree of the container. Empty: there is none, or it is not known yet. */
+  readonly stages: readonly Stage[];
+  /** The stage on the screen. `null`: the top. */
+  readonly stage: Shown;
+  /** The stage whose filter stands in the bar. It is `stage` then. */
+  readonly editing: StageId | null;
   /** What stands in the input. It stays with the container, as the anchor does. */
@@
   filter: AppliedFilter | null = null;
+  stages: readonly Stage[] = [];
+  stage: Shown = null;
+  editing: StageId | null = null;
+  /** The server was asked for the tree on this connection. */
+  areStagesKnown = false;
+  /** Counts the changes that this tab has made to the tree, so that they are saved. */
+  stageChanges = 0;
+  /** Where each stage, and the top, was left. That of the stage on the screen is old. */
+  readonly left = new Map<Shown, Left>();
+  /** The records of stages that were counted to the end. */
+  readonly stageCounts = new Map<StageId, number>();
   draft = '';
@@

+  /** Goes to another stage. The view that shows it is there already. */
+  goTo(stage: Shown): void {
+    this.left.set(this.stage, { anchor: this.anchor, fraction: this.fraction });
+    const { anchor, fraction } = this.left.get(stage) ?? { anchor: null, fraction: 0 };
+    Object.assign(this, { stage, anchor, fraction, editing: null, current: null, draft: '', refused: null });
+  }
+
   /** Lets go of the view. The place itself stays, with its filter. */
@@
     // The newest one comes last, and the file shows it.
-    for (const { container, filter, anchor, fraction } of places.toReversed()) {
+    for (const { container, filter, anchor, fraction, stages = [], stage } of places.toReversed()) {
       const place = this.placeAt(container, depth);
       this.place = place;
-      place.filter = filter ? { text: filter, highlights: [], unindexed: [] } : null;
+      place.stages = stages.map(({ anchor: _, fraction: __, ...one }) => one);
+      place.stage = stage ?? null;
+      for (const one of stages) {
+        place.left.set(one.id, { anchor: one.anchor ?? null, fraction: one.fraction });
+      }
+      const isFiltered = Boolean(filter) || place.stage !== null;
+      place.filter = isFiltered ? { text: filter ?? '', highlights: [], unindexed: [] } : null;
       place.draft = filter ?? '';
--- web/src/savestate.ts
@@
 // `session.save`, and back. No DOM, no requests.
-import type { FileTab, Place } from './files.ts';
+import type { Anchor, FileTab, Place, TabPlace } from './files.ts';
 import { SESSION_PLACES_MAX } from './limits.ts';
-import type { SessionPlace, SessionView } from './protocol/index.ts';
+import type { SessionPlace, SessionStage, SessionView, Stage } from './protocol/index.ts';

 /** Whether a place is another one than that of a container nobody has looked at. */
-const isMoved = ({ anchor, filter, fraction }: Place) => anchor !== null || filter !== null || fraction !== 0;
+const isMoved = ({ anchor, filter, fraction, stages }: Place) =>
+  anchor !== null || filter !== null || fraction !== 0 || stages.length > 0;

-function saved({ path, filter, anchor, fraction }: Place, file: string): SessionPlace {
+const savedAnchor = (anchor: Anchor | null) => anchor && { id: anchor.id, line: anchor.line, px: anchor.px };
+
+/** A stage with the place at which it was left. That of the one on the screen is `place` itself. */
+function savedStage(stage: Stage, place: Place): SessionStage {
+  const { left } = place as TabPlace;
+  const { anchor, fraction } =
+    stage.id === place.stage ? place : (left.get(stage.id) ?? { anchor: null, fraction: 0 });
+  const at = savedAnchor(anchor);
+  return { ...stage, ...(at && { anchor: at }), fraction };
+}
+
+function saved(place: Place, file: string): SessionPlace {
+  const { path, filter, anchor, fraction, stages, stage } = place;
+  const at = savedAnchor(anchor);
   return {
     ...{ file, container: path },
-    ...(filter && { filter: filter.text }),
-    ...(anchor && { anchor: { id: anchor.id, line: anchor.line, px: anchor.px } }),
+    ...(filter?.text && { filter: filter.text }),
+    ...(at && { anchor: at }),
     fraction,
+    ...(stages.length > 0 && { stages: stages.map((one) => savedStage(one, place)) }),
+    ...(stage !== null && { stage }),
   };
@@
   if (others.length === 0 && shown.path.length === 0 && !isMoved(shown)) return [];
-  return [shown, ...others].slice(0, SESSION_PLACES_MAX).map((place) => saved(place, info.path));
+  // With too many, those go first that have no tree: a tree is work of the user.
+  const all = [shown, ...others];
+  const drops = all.filter((place) => place !== shown && place.stages.length === 0).toReversed();
+  const dropped = new Set(drops.slice(0, Math.max(0, all.length - SESSION_PLACES_MAX)));
+  const stay = all.filter((place) => !dropped.has(place)).slice(0, SESSION_PLACES_MAX);
+  return stay.map((place) => saved(place, info.path));
 }
--- web/src/client.ts
@@
   readonly span?: TextRange;
+  /** The place in `within` of the filter that is wrong. */
+  readonly link?: number;

-  constructor(code: ErrorCode | 'disconnected', message: string, span?: TextRange) {
+  constructor(code: ErrorCode | 'disconnected', message: string, span?: TextRange, link?: number) {
     super(message);
@@
     if (span) this.span = span;
+    if (link !== undefined) this.link = link;
   }
@@
       if (message.re !== undefined) {
-        this.#fail(message.re, new RequestError(message.code, message.message, message.span));
+        this.#fail(message.re, new RequestError(message.code, message.message, message.span, message.link));
         return;
--- web/src/filterbar.ts
@@
  */
-export async function applyFilter(session: Session, text: string, add = false): Promise<void> {
+/** `enter`: the key in the bar, which alone changes a stage that is edited. */
+export async function applyFilter(
+  session: Session,
+  text: string,
+  how: boolean | 'enter' = false,
+): Promise<void> {
   const { place } = session;
@@
   applications.set(session, (applications.get(session) ?? 0) + 1);
-  const applying = add ? session.useCondition(text, true) : session.setFilter(text);
+  const applying = how === 'enter' ? session.enterFilter(text) : session.useCondition(text, how);
   const { draft } = place; // the text that is applied
@@
     input.classList.toggle('plain', isPlain);
-    clearButton.hidden = !text && !session.place?.filter;
+    clearButton.hidden = !text && !session.place?.filter?.text;
     if (isPlain) {
@@
       isImpatient = true;
-      void applyFilter(session, input.value);
+      void applyFilter(session, input.value, 'enter');
       showError();
--- web/src/statusbar.ts
@@
 import type { GoTarget, Session } from './session.ts';
+import { chainOf, conditionsOf } from './stages.ts';

@@
     const built = session.indexes?.fields.filter(({ share }) => share > 0) ?? [];
-    const text = session.place?.filter?.text ?? '';
+    const text = session.place ? conditionsOf(session.place) : '';
     const named = built.map(({ path }) => path).filter((path) => mentions(text, path));
@@
       // A filter belongs to a container of a file.
-      const filter = JSON.stringify([active.info.path, place.path, place.filter.text]);
+      const filter = JSON.stringify([
+        active.info.path,
+        place.path,
+        chainOf(place.stages, place.stage),
+        place.filter.text,
+      ]);
       if ((offered.get(filter) ?? facts.view) !== facts.view) fields = [];
--- web/src/indexpanel.ts
@@
 import type { Session } from './session.ts';
+import { conditionsOf } from './stages.ts';

@@
     const all = profile?.fields.map(({ path }) => path) ?? [];
-    const filter = place?.filter?.text ?? '';
+    const filter = place ? conditionsOf(place) : '';
     const free = notIndexed(indexes, all);
--- web/src/bulk.ts
@@
 import type { Session } from './session.ts';
+import { labelOf, wayTo } from './stages.ts';

@@
   const filter = place.filter?.text ?? '';
+  /** The way to the stage: `All records › errors › pay`. */
+  const stage = [
+    'All records',
+    ...wayTo(place.stages, place.stage).map((one) => labelOf(place.stages, one)),
+  ].join(' › ');
   const { windows } = place;
@@
     {},
-    h('p.where-line', {}, 'Where ', h('code', {}, filter)),
+    place.stage !== null ? h('p.where-line.stage-line', {}, 'In ', h('strong', {}, stage)) : null,
+    filter ? h('p.where-line', {}, 'Where ', h('code', {}, filter)) : null,
     session.readOnly ? null : field('Write to', path),
```

`session.ts`. Only `Enter` in the bar calls `enterFilter`; every click goes through `setFilter`, which never touches a stage that is edited:

```diff
--- web/src/session.ts
@@
 import { placesFor, viewOf } from './savestate.ts';
+import { chainOf, type Shown, type StageHost, Stages } from './stages.ts';
 import type { Fields } from './transport.ts';
@@
   | 'history'
+  /** The tree of the container on the screen, the stage that is shown, what is edited, a count. */
+  | 'stages'
   /** The named session that is open, its name, its files that are missing. */
@@

+/** How a view is opened, when it is not only for another text in the bar. */
+interface Opening {
+  /** A line that keeps its place on the screen. */
+  held?: LineRef;
+  /** Goes to this stage. */
+  stage?: Shown;
+}
+
 export type GoTarget = { number: number } | { fraction: number } | 'first' | 'last';
@@
 /** What tells that something else may be on the screen. */
-const SCREEN_TOPICS: readonly Topic[] = ['frame', 'files', 'place', 'filter'];
+const SCREEN_TOPICS: readonly Topic[] = ['frame', 'files', 'place', 'filter', 'stages'];

@@
   readonly client: Client;
+  readonly stages: Stages;
   readonly look = { wrap: false, colours: true };
@@
     this.client = client;
+    this.stages = new Stages(this.#stageHost());
     this.#theme = document.documentElement.dataset.theme === 'light' ? 'light' : 'dark';
@@
     client.on('session.updated', ({ session }) => this.#takeSession(session));
+    client.on('stages.updated', ({ file, container, stages }) => {
+      const place = this.#fileOf(file)?.knownPlace(container);
+      if (place) this.stages.take(place, stages);
+    });
     client.on('index.progress', (event) => this.#indexed(event));
@@
   }
+  #stageHost(): StageHost {
+    const session = this;
+    return {
+      client: this.client,
+      get place() {
+        return session.#place;
+      },
+      placeOf: (file, container) => this.#fileOf(file)?.knownPlace(container) ?? null,
+      open: (place, stage) => this.#open(place, '', { stage }),
+      enterFilter: (text) => this.enterFilter(text),
+      changed: (place) => {
+        if (place !== this.#place) return;
+        this.#act(() => {
+          this.emit('stages');
+          this.emit('filter');
+        });
+      },
+      moved: () => this.#moved(),
+      tell: (message) => this.tell(message),
+      copyText: (text) => this.copyText(text),
+    };
+  }
+
   /** Of the active file. */
@@
     const screen = place
-      ? JSON.stringify([place.file.info.path, place.path, place.filter?.text, place.anchor])
+      ? JSON.stringify([
+          place.file.info.path,
+          place.path,
+          place.filter?.text,
+          place.anchor,
+          place.stage,
+          place.stageChanges,
+        ])
       : '';
@@
     this.emit('count');
+    this.emit('stages');
+    void this.stages.load(place);
     if (place.windows) {
@@
    */
-  async #open(place: TabPlace, text = place.filter?.text ?? '', held?: LineRef): Promise<boolean> {
+  async #open(place: TabPlace, text = place.filter?.text ?? '', to: Opening = {}): Promise<boolean> {
+    const { held, stage = place.stage } = to;
     const { client } = this;
@@
     const isWanted = () => place.opening === request;
-    const spec = text ? ({ mode: 'filter', text } as const) : null;
+    const within = chainOf(place.stages, stage);
+    const isFiltered = text !== '' || within.length > 0;
+    const spec = isFiltered ? { mode: 'filter' as const, text, ...(within.length > 0 && { within }) } : null;
     const opened = await this.#openView({ file: info.id, container: place.path, spec }).catch((error) => {
@@
     }
-    const windows = this.#windowsOf(place, view, limits, text !== '');
+    const fraction = stage === place.stage ? place.fraction : (place.left.get(stage)?.fraction ?? 0);
+    const windows = this.#windowsOf(place, view, limits, isFiltered, fraction);
     const isHeld = held !== undefined && (await isLoaded(client, windows, held.id));
@@
     place.takeView(windows, stopCount);
-    place.filter = text ? { text, highlights: view.highlights ?? [], unindexed: view.unindexed ?? [] } : null;
+    if (stage !== place.stage) place.goTo(stage);
+    place.filter = isFiltered
+      ? { text, highlights: view.highlights ?? [], unindexed: view.unindexed ?? [] }
+      : null;
     place.count = early.count ?? null;
@@
       this.emit('count');
+      this.emit('stages');
       this.#tellPartGone();
@@

-  #windowsOf(place: TabPlace, view: View, limits: Limits, isFiltered: boolean): Windows {
+  #windowsOf(place: TabPlace, view: View, limits: Limits, isFiltered: boolean, fraction: number): Windows {
     const { info } = place.file;
-    const last = { fraction: place.fraction, size: info.size };
+    const last = { fraction, size: info.size };
     const windows = new Windows(this.client, info.id, place.path, view, limits, last, isFiltered);
@@
     place.opening = null;
-    const { code, message, span } = error;
+    const { code, message, span, link } = error;
     if (code === 'container_gone' && place.path.length > 0) {
@@
       const isOnScreen = place === this.#place;
-      if (text && (code === 'filter' || code === 'regex')) {
+      if (text && link === undefined && (code === 'filter' || code === 'regex')) {
         // It was applied, but it cannot be opened again: it becomes a draft.
@@
           else place.draft = text;
-          place.filter = null;
+          place.filter = place.stage === null ? null : { text: '', highlights: [], unindexed: [] };
         }
@@
     if (!place) return false;
+    if (place.editing !== null) {
+      // A click somewhere is no answer to the question what the stage is to be.
+      if (text.trim()) this.draftFilter(text);
+      else this.stages.stopEditing();
+      return false;
+    }
     this.draftFilter(text);
@@
     }
-    if (wanted) {
-      this.#changeHistory({ key: 'historyUse', value: wanted }).catch((error) => {
-        // The filter counts for this tab, also when it cannot be stored. Only that the
-        // user has to make room is told, and once: not again with every filter.
-        const { code, message } = asError(error);
-        if (code !== 'filter' || this.#isHistoryFull) return;
-        this.#isHistoryFull = true;
-        this.tell(message);
-      });
-    }
+    if (wanted) this.#remember(wanted);
     return true;
@@

+  /** Puts an applied filter into the history. */
+  #remember(text: string): void {
+    this.#changeHistory({ key: 'historyUse', value: text }).catch((error) => {
+      // The filter counts for this tab, also when it cannot be stored. Only that the
+      // user has to make room is told, and once: not again with every filter.
+      const { code, message } = asError(error);
+      if (code !== 'filter' || this.#isHistoryFull) return;
+      this.#isHistoryFull = true;
+      this.tell(message);
+    });
+  }
+
   /** The newest filter of a place was not applied, and neither the filter nor the server is the reason. */
@@
     const place = this.#place;
+    if (place && place.editing !== null) {
+      this.stages.stopEditing();
+      return;
+    }
     const applying = place?.opening?.text;
@@

-  /** `setFilter`, or with `add` the applied filter `and` this text (see `combine`). */
+  /** `Enter` in the bar: `setFilter`, or the new filter of the stage that is edited. */
+  async enterFilter(text: string): Promise<boolean> {
+    const place = this.#place;
+    if (!place || place.editing === null) return this.setFilter(text);
+    this.draftFilter(text);
+    place.refused = null;
+    const wanted = text.trim();
+    if (!(await this.stages.applyEdit(place, wanted))) return false;
+    this.#remember(wanted);
+    return true;
+  }
+
+  /**
+   * `setFilter`, or with `add` the applied filter `and` this text (see `combine`). While a
+   * stage is edited: what stands in the bar `and` this text, and nothing is applied.
+   */
   useCondition(text: string, add: boolean): Promise<boolean> {
-    return this.setFilter(add ? combine(this.place?.filter?.text ?? '', text) : text);
+    const { place } = this;
+    const before = place?.editing != null ? place.draft : (place?.filter?.text ?? '');
+    return this.setFilter(add ? combine(before, text) : text);
   }
@@
     this.#wishes.delete(place);
-    await this.#open(place, '', line);
+    // Without a filter in the bar it is the stage that hides the neighbours.
+    const above = place.stages.find(({ id }) => id === place.stage)?.parent ?? null;
+    await this.#open(place, '', { held: line, ...(place.filter.text === '' && { stage: above }) });
   }
@@
       this.#hasLostViews = false;
-      for (const file of this.#files) for (const place of file.places) this.#drop(place);
+      for (const file of this.#files)
+        for (const place of file.places) {
+          this.#drop(place);
+          place.areStagesKnown = false;
+        }
       const active = this.#active;
@@
   /** This and `copyValue` are the only code that writes to the clipboard. Never rejects. */
-  async copyText(text: string): Promise<void> {
+  async copyText(text: string | Promise<string>): Promise<void> {
     try {
-      await navigator.clipboard.writeText(text);
+      if (typeof text === 'string') await navigator.clipboard.writeText(text);
+      else await write(text);
       this.tell('Copied');
```

`copyText` with a promise tells the reason of the promise when that is what failed, and "The browser did not allow copying" only when the browser refused. In the code above it does not tell them apart yet.

**Elements** (`layout.ts`, by s2). Above `.filter-row`, inside `.filterbar`:

```html
<nav class="stage-chain" id="stage-chain" aria-label="Stages" hidden></nav>
```

In `.filter-row`, before `#bulk-edit`: `<button class="btn" id="next-stage" type="button" disabled>Next stage</button>`. In the sidebar, before `.fields-head`:

```html
<section class="stages-panel" id="stages-panel" hidden>
  <div class="side-head"><h2 id="stages-title">Stages</h2><span class="count" id="stage-count"></span></div>
  <ul class="stage-tree" id="stage-tree" role="tree" aria-labelledby="stages-title"></ul>
</section>
```

**Mounting and keys** (`panels.ts`, `help.ts`, by s2; the stubs do nothing until f):

```ts
// stagebar.ts
/** The chain, the button "Next stage", and `Ctrl Enter` in the bar. */
export function mountStageBar(session: Session, signal: AbortSignal): void;
// stagespanel.ts
/** The tree in the sidebar. */
export function mountStagesPanel(session: Session): { focus(): void };
```

`HelpActions` gets `nextStage(): void` (key `N`, only with an open file) and `focusStages(): void` (key `T`, only when the tree is not empty). The dialog of the shortcuts gets, under "Filter": `N` "Make the filter a stage", `⌘Enter` / `Ctrl Enter` "Apply and make it a stage"; under "Move": `T` "The tree of stages". `Ctrl Enter` is caught on `#query-box` in the capturing phase, so `filterbar.ts` does not see it.

### The demo server (hooks by s2, bodies by w)

```ts
// demo/stages.ts
/** The trees of the open files, by the id of the file and the path of the container. */
export class DemoStages {
  constructor(server: DemoServer);
  /** Takes the tree of the open session at the first question. */
  get(file: DemoFile, container: ContainerPath): Stage[];
  /** Throws a `Refusal`. */
  change(file: DemoFile, container: ContainerPath, change: StageChange): StagesAnswer;
  forget(file: FileId): void;
  /** As `Trees::fill` in the program: only in the places that `view` names. */
  fill(view: SessionView): SessionView;
  /** As `KnownTrees::put_into`, for a place of the state that stays. */
  putInto(place: SessionPlace): SessionPlace;
  /** As `KnownTrees::add_missing`. */
  addMissing(places: readonly SessionPlace[]): SessionPlace[];
}
/** The condition of `view.open`. `null`: all records. Throws a `Refusal`, with `link`. */
export function conditionOf(text: string, within: readonly StageFilter[]): Condition | null;
/** As `joined_text` in the core. */
export function joinedText(within: readonly StageFilter[]): string;
```

s2 makes `DemoServer.stages`, calls `forget` in `closeFile`, lets `DemoSessions.save` do the same three steps as `show` in the program (`fill`, `putInto` for the old places that stay, `addMissing`), lets `filterOf` in `handlers/view.ts` call `conditionOf`, gives `Refusal` and `report` a `link`, and gives `demo/limits.ts` the four numbers with their rows in `limits.test.ts`. `FieldIndexes.forFilter` takes the texts of the whole chain in place of one, so that a stage with an empty bar names its fields. Until w, `conditionOf` compiles `text` and refuses a `within` with `internal`.

```diff
--- web/src/demo/fieldindexes.ts
@@
   /** What indexes have to do with a filter. */
-  forFilter(text: string, file: DemoFile, path: ContainerPath, container: Container) {
-    const { fields, isWhole } = fieldsOf(text);
+  forFilter(texts: readonly string[], file: DemoFile, path: ContainerPath, container: Container) {
+    const all = texts.map(fieldsOf);
+    // Each field once, those of the first stage first.
+    const fields = all
+      .flatMap(({ fields }) => fields)
+      .filter((one, at, every) => every.findIndex((other) => pathText(other) === pathText(one)) === at);
+    const isWhole = all.some(({ isWhole }) => isWhole);
     const known = this.#at(file, path)?.fields ?? [];
--- web/src/demo/handlers/view.ts
@@
       filter && spec?.mode === 'filter'
-        ? server.fields.forFilter(spec.text, file, path, container)
+        ? server.fields.forFilter(
+            [...(spec.within ?? []), spec].map(({ text }) => text).filter((text) => !isBlank(text)),
+            file,
+            path,
+            container,
+          )
         : { unindexed: [], fromIndex: 0 };
```

---

## Package s1: Seams in Rust

**Goal:** every Rust signature and message of "Seams" exists and is tested for its form; a view with `within` works in the program; a tree is neither lost nor comes back when it should not; and every shared Rust file is done with.

**Read first:** "Seams", "Beside phase 2y", "Decided in the plan"; spec 8b, 14a; the 2y plan's "Seams"; `files/{hub,restore}.rs`, `session/saved.rs`.

**Files:** those that "Beside phase 2y" gives to s1, and the new ones of the map. In `web/` only the generated types, and what `npm run typecheck` asks for. Must not touch: `docs/superpowers/specs/`, `src/pass.rs`, `src/scan/`, `src/save.rs`.

**Interfaces.** Consumes: `main` with s2 of 2y. Produces: all Rust parts of "Seams", and `web/src/protocol/`.

**Steps**

- [ ] The task list: `2026-12-25-bigjson-phase-2z-s1-seams.md`

*Task 1: the messages.* New `tests/protocol/stages.rs` (one `mod` line in `main.rs`), examples in the tables of all requests and events, `tests/typescript/usage.ts`.

| Test | Input | Result |
|---|---|---|
| `a_filter_without_stages_is_as_before` | `{"mode":"filter","text":"a"}` | read; written without `within` |
| `a_chain_is_a_list_from_the_top` | `within` with a stage and a rest | `[{"text":"a"},{"text":"b","rest":true}]` in both directions |
| `each_change_says_its_kind` | the four changes, with and without their optional fields | `"kind":"add"` and so on; no field that says nothing |
| `a_stage_leaves_out_what_it_has_not` | a `Stage` and a `SessionStage` with only what is needed | `id`, `text`, and `fraction` for the second |
| `an_old_place_has_no_stages` | a `SessionPlace` of phase 2x as JSON text | read; written as it was |
| `an_error_names_its_link` | with and without | `"link":1`; no field |

- [ ] Tests, code, `cargo protocol-types`, commit `feat: add the messages of stages`

*Task 2: limits, and the node `Rest`.* In the tests of `prefs.rs`, where the longest filter is: `a_tree_fits_into_one_filter`: `STAGE_TEXTS_MAX_BYTES` is not above `FILTER_MAX_BYTES`. In the tests of `cond/eval.rs`, `cond/columns/tests.rs` and `sets.rs`:

| Test | Input | Result |
|---|---|---|
| `a_rest_is_true_where_the_condition_is_not` | the five rows of decision 2 | as there |
| `a_rest_of_sets` | one record in each of the 7 combinations of possible results | can be true: where false or unknown was possible; never unknown |
| `a_rest_is_decided_from_columns` | `level == "a"` as a rest on a chunk with valid, broken and unread records | broken ones match without being read; unread ones are open |
| `a_rest_lets_nothing_be_skipped` | `a == "x"` as a rest, and as the link before one | `cannot_match` is false; true without `x` |

- [ ] Tests, code, commit `feat: let a condition ask for the rest of another`

*Task 3: a chain is compiled.* `cond/chain.rs`, its tests in `cond/chain/tests.rs`, and `ChainError` in `tests/interfaces.rs`.

| Test | Input | Result |
|---|---|---|
| `one_link_is_a_filter` | 20 texts, as a chain of one and with `compile` | equal results, `reads` and highlights |
| `an_error_stays_in_its_link` | the second of three does not parse; the third has `(?=` | `link` 1 and 2, and the span within that text |
| `patterns_count_in_the_whole_chain` | 60 and 40; 60 and 41 | compiles; `Pattern` at the 41st of link 1 |
| `the_last_link_is_marked` | two links with a text search each; the last one a rest | only the texts of the last one, both times |
| `the_fields_of_all_links_are_read` | `a == 1`, `b == 1` | `reads` names both |

- [ ] Tests, code, commit `feat: compile a chain of conditions`

*Task 4: the program opens a chain.* `session/chain.rs` and the hooks. New `crates/bigjson/tests/chains.rs`, which stays with s1:

| Test | Input | Result |
|---|---|---|
| `a_view_has_the_records_of_its_chain` | a file with valid, broken and blank lines; two stages, one of them a rest, and a text in the bar | windows, count and export are those of a naive test |
| `an_empty_text_shows_the_stage` | `text: ""` with and without `within` | the stage; all records |
| `a_wrong_link_is_named` | the first of two stages does not parse | `filter`, `link: 0`, `span`; no `link` when the bar is wrong |
| `too_many_links_are_refused` | 20; 21 | opens; `stage_refused` |
| `a_filter_that_became_a_stage_is_not_counted_again` | `[a]` + `b`, counted; then `[a, b]` + `""` | the first `view.count` is `done`, and no record is tested |
| `a_stage_goes_on_after_growth` | lines are appended under a chain with a rest | the count of a new view |
| `the_state_keeps_a_tree` (in `saved_sessions/tests/state.rs`) | a place with stages, written and read | equal; without stages the bytes are those of phase 2x |
| `places_with_a_tree_stay` (same file) | 25 places, 3 with trees at the end; a state that is too large | the first place, the 3, and the newest others; places without a tree go first |
| `an_older_bigjson_keeps_the_tree` (same file) | a place with a field `stages2` that nobody knows | it is there after writing: what `stages` was for phase 2x |

New `tests/stages.rs`, which goes to b: `stages_are_refused_for_now`: the three `stages.*` give `internal`. It stands apart from `tests/requests.rs`, which 2y changes.

- [ ] Tests, code, commits `feat: open a view on a chain of stages`, `feat: keep trees of stages in the state of a session`

*Task 5: trees follow their file.* `Trees::{clear, follow}`, `put_back`, `move_places`, `remember_again`, `show`, the topic. `Trees::begin` and `change` are stubs, so the tests put trees in through a function that is there only for tests; those that need the whole way are b's.

| Test | Input | Result |
|---|---|---|
| `a_tree_goes_with_its_list` (`src/stages/tests.rs`, goes to b) | `follow`: one list moves, one moves to where another was, one is gone, one stays | each tree at its new path; an empty one at the old path; the highest id goes along |
| `a_file_of_the_other_kind_has_no_tree` (same file) | `clear`, then `get` for any container | known, and empty |
| `a_changed_file_drops_the_records_of_stages` (tests of `files/restore.rs`) | a state with a place and two stages with anchors; the file has changed; it has only grown | no anchor in place or stages, every `fraction` stays; all stay |
| `the_other_kind_takes_the_stages_out_of_the_state` (same) | `remember_again` with the other kind | the place has neither `stages` nor `stage` |
| `lists_inside_are_not_followed_without_a_session` (same) | a changed document; the same one read again | `follow` drops the inner tree; keeps it |
| `a_save_adds_no_place_to_the_message` (tests of `session/saved.rs`) | the state has X with its first place at the top, `users` without a tree, and `orders` with a tree, a filter, a `stage` and anchors; `show` without X; with only the top of X | nothing of X has changed; `orders` is as it was, and `users` has gone, as before this phase |
| `a_tree_without_a_place_gets_one` (same) | the hub has a tree in a list of which neither the message nor the state has a place; X has places, and none | behind them; behind a place for the file itself |
| `a_reload_and_a_save_take_turns` (same, with a gate between the hub and the state) | `save` begins while `put_back` is at the gate | it waits, and saves the new paths |
| `a_file_that_was_opened_again_is_another_one` (same) | `save` waits for names at a gate; X is closed and opened again; the message has places and a tree of X | nothing of the message about X is in the state, and the hub has no tree for it |
| `the_newest_tree_is_enough` (tests of `session/tab.rs`) | three `stages.updated` of one container and one of another in line | two are sent, the newest of each |
| `a_dropped_tree_is_told_once` (tests of `session/saved.rs`) | 21 lists with trees, saved three times | one sentence; the first 20 stay |

- [ ] Tests, code, commit `feat: let trees of stages follow a file that is read again`

**Decisions left to the package:** the order of the requests and events in their tables.

**Pitfalls**

- `follow` alone does not know a tree that only the state has, of a list that nobody has opened since the start. So `put_back` reads the trees of the file from the state before it takes the hub, lets the hub `begin` those that it does not know, then `follow`, then `is_all_known`: after a reload the hub alone says which trees a file has.
- `remember_again` moves the places in the state after the hub is free again. In between, the state still has the old paths: that is what `trees_turn` is for. `in_one_step` does not help, because it is shared.
- `save` waits for the names of the lists. What it took from the hub before is old by then: it looks again, under `trees_turn`.
- A tree that is gone leaves an empty one behind, or `begin` would take the old one from the state.
- `show` renames files that are open elsewhere than the session has them. `KnownTrees` is renamed with them.
- The chain is not joined as text anywhere in the server. A log line never holds a filter.

**Done when** all checks pass, `protocol_typescript` included, and the four checks in `web/`.

**Model:** Opus. **Needs:** s2 of 2y. **Branch:** `claude/p2z-s1-seams`.

## Package s2: Seams in the page

**Goal:** a place of the page has a stage and a tree, every hook is there, and every shared file of `web/` is done with. Nothing of it can be seen but a button that is off.

**Read first:** "Seams", TypeScript and the demo server; "Beside phase 2y"; "Decided in the plan" 13, 22, 24 to 28; `web/src/{session,files,savestate,filterbar}.ts` with their tests.

**Files:** those that "Beside phase 2y" gives to s2, and the new stubs of the map. Must not touch: `crates/`, `web/src/protocol/`.

**Interfaces.** Consumes: the generated types. Produces: all TypeScript parts of "Seams", for w and f, and what 2y f1b, f2 and f3 find.

**Steps**

- [ ] The task list: `2026-12-25-bigjson-phase-2z-s2-page-seams.md`

*Task 1: the state of a place.* `files.ts`, `savestate.ts`, `client.ts`, `session.ts`, and the four places that read `filter.text`.

*Task 2: the page around it.* Elements, stubs, mounting, keys, `stages.css` in both HTML files after `filter.css`, `LISTED` in `keys.spec.ts`, the line in `bulk.ts`, the demo hooks.

| Test (`web/test/`) | Input | Result |
|---|---|---|
| `a stage without a filter in the bar is a condition` (`filter-session`) | a place put on a stage by hand | the request has `within` and `text: ''`; `filter.text` is `''`; the count and the export are there |
| `a place comes back with its stages` (`saved-session`) | a session whose place has a tree and a `stage` | the first `view.open` has the chain; `left` has the places |
| `what is saved has the tree` (`savestate`) | a place with two stages, the second shown | the anchor of the shown one is that of the place |
| `a tree is not dropped for a place` (`savestate`) | 25 places, 3 with trees | as `places_with_a_tree_stay` of s1 |
| `a wrong stage does not empty the bar` (`filter-session`) | `view.open` fails with `link: 0` | the draft stays, `refused` is `null`, the message is told |
| `leaving a stage remembers its place` (`files.test`) | `goTo` there and back | anchor and fraction of each |
| `only Enter changes a stage that is edited` (`filter-session`) | `place.editing` set by hand; `applyFilter` from a list, with Shift, `useCondition`, `setFilter('')`, then `Enter` | the draft is the text; the draft `and` the text; `stopEditing`; no request until `Enter`, which calls `applyEdit` once |
| `a click still filters` (`filter-session`) | the same without an edit | as before this package |
| `nothing is cleared where nothing stands` (`filterbar`) | a stage with an empty bar | no `×` |
| `the indexes of a chain are named` (`statusbar`, `indexpanel`) | stages on `level` and `service`, an empty bar, both indexed; then `service` not indexed | both in the tooltip; `Index service` on this stage, and again on another one; `service` first in the list |
| `the export says in which stage it is` (`bulk`) | the four views of the table under "Beside phase 2y" | its lines |
| `the demo names the fields of a chain` (`demo-indexing`) | `forFilter` with two texts | `unindexed` of both, each field once |

- [ ] Tests, code, commits `feat: give each place its stages`, `feat: make room for the stages in the page`

**Decisions left to the package:** how `Ctrl Enter` and the keys are tested before f.

**Pitfalls**

- `#show` asks for the tree while the view is being opened. When the tree that comes differs from that of the session state, `Stages.take` opens the view again; s2 only calls it.
- `useCondition` is called without `applyFilter` by "Filter by this". So the rule for an edited stage stands in `setFilter` and not in `applyFilter`.
- `limits.test.ts` counts the limits.

**Done when** the four checks in `web/` pass, and `cargo test -p bigjson --test protocol_typescript`.

**Model:** Opus. **Needs:** s1. **Branch:** `claude/p2z-s2-page-seams`.

## Package a: A chain as one condition

**Goal:** it is proven that a chain has the right records, with and without field indexes, and a chain can be written as one text.

**Read first:** Conditions reference, sections 9, 11, 14.2, 14.6; spec 8a "How a filter uses it"; `cond/chain.rs`; `cond/columns/property_tests.rs` and `cond/property_tests.rs` for their generators.

**Files:** those of the map; `chain.rs` comes from s1, and only `mod` lines are added to it. Must not touch: any other file of `cond`. A fault there is reported, and the coordinator gives it to a repair.

**Interfaces.** Consumes: `Link`, `compile_chain`, `Tree::Rest`. Produces: `joined_text`, for b.

**Steps**

- [ ] The task list: `2026-12-25-bigjson-phase-2z-a-chain.md`

*Task 1: the text of a chain*, as "A chain as one text" under "Seams" says.

| Test (`src/cond/chain/tests.rs`) | Input | Result |
|---|---|---|
| `a_chain_as_text` | the table of cases under "Seams" | as there |
| `one_link_is_its_own_text` | ` a == 1 ` | `a == 1` |
| `parts_are_found` | a field named `."and"`, `a.or`, a text with ` and ` in it, a pattern with `(`, `a not in [1, 2]`, `not not a`, `((a))`, `any(a, b and c)` | the tests, and nothing inside `any` |
| `the_text_can_be_too_much_for_one_filter` | a rest nested 199 deep; one with 60 patterns and a text search | a text that `compile` refuses; no panic |

- [ ] Tests, code, commit `feat: write a chain as one condition`

*Task 2: the property.* `tests/stages_property.rs` (public functions only) and `src/cond/chain/property_tests.rs` (columns). Random chains of 1 to 6 links over all operators, kinds, functions and `$` fields, up to three levels deep, half of the links a rest. Records: valid, broken in each of the seven ways, not UTF-8, blank, members with a key, and too large ones as `Content::TooLarge`.

| Test | Result |
|---|---|
| `a_chain_is_its_links` | true exactly where each link, compiled alone, is true, or not true for a rest |
| `a_chain_is_its_text` | the same records with `compile(joined_text(…))` |
| `a_stage_and_its_rest_make_up_the_parent` | each record of the parent is in exactly one |
| `what_is_skipped_does_not_match` | `cannot_match` never holds for a match |
| `columns_never_change_a_chain` | for every record of a chunk: in `matches` when true and not open; in neither when not true; with columns that are complete, missing, and with values too long to keep |
| `a_pass_finds_the_chain` | a file with 3 chunks, field indexes on half of the fields, a chain with a rest: matches, count, `broken`, density and `too_large` as without an index |

Before the report break these by hand, one after the other, and see a test fail each time: `Sets::rest` without the unknown ones, `Logic::Rest` as `not`, the polarity of the replaced tests, the words for too large records.

- [ ] Tests, commit `test: compare chains with their links, their text and columns`

*Task 3: measure.* `benches/stages.rs`: 400 MiB of `events`, a chain of 5 links against the same as one text; the same with a rest in the middle; `level == "error"` as the first link before 4 slow ones. Goal: within 3 in 100 of the one text.

- [ ] Commit `test: measure a chain against one filter`

**Decisions left to the package:** whether the text keeps parentheses that are not needed; the generators.

**Pitfalls**

- "Too large" makes tests on literals alone unknown (`1 == 1`), "broken" does not.
- A digit may touch `or`: `a == 1or b`. What is put in its place ends in a digit too.
- A regular expression is compiled by `tokens`. Lex each text once for each use, not once for each test.

**Done when** all checks pass and both property tests have run once with 100,000 cases.

**Model:** Opus. **Needs:** s1. **Branch:** `claude/p2z-a-chain`.

## Package w: Tab state and demo server

**Goal:** everything that can be done with stages can be done through `session.stages`, in every order of answers and events, and the demo server answers like the program.

**Read first:** `web/src/{session,files,savestate}.ts` after s2; "Decided in the plan" 10 to 18, 22 to 29; `web/test/{filter-session,saved-session}.test.ts`.

**Files:** those of the map. Must not touch: `session.ts`, `files.ts`, `savestate.ts`, `demo/server.ts`. When a hook is wrong or missing, stop and report it.

**Interfaces.** Consumes: `StageHost`, `TabPlace`, `DemoOptions`. Produces: `Stages`, `rowsOf`, `counterpartOf`, `belowOf`, `labelOf` for f; the demo server for f.

**Steps**

- [ ] The task list: `2026-12-25-bigjson-phase-2z-w-tab-state.md`

*Task 1: the tree without a server* (`test/stages.test.ts`).

| Test | Input | Result |
|---|---|---|
| `a chain goes from the top down` | three levels, a rest in the middle | texts and `rest` in order; `[]` for the top and for an id that is not there |
| `a rest stands below its counterpart` | made in the order A, B, rest of A | A, the rest, B; all below A come before the rest |
| `a stage has a label` | with a name; without; a rest with and without its counterpart, in the tree and in the chain | decision 15 |

- [ ] Commit `feat: order and name the stages of a tree`

*Task 2: the demo server* (`test/demo-stages.test.ts`): `DemoStages`, `conditionOf`, `joinedText`, the three handlers. A chain is a condition whose `test` asks the links in order. `joinedText` follows "A chain as one text" under "Seams", and `a chain as text` runs the same table of cases as package a. The rules of the tree are those of package b, task 1: the same table of tests runs here.

- [ ] Commit `feat: let the demo server keep stages`

*Task 3: the actions* (`test/stages-session.test.ts`), with the demo server and `delay`.

| Test | Input | Result |
|---|---|---|
| `next stage keeps the records` | a filter, counted; `next()` | one `stages.change`, no `view.open`; the bar is empty, the rows and the top line stay, the count of the stage is known |
| `next stage applies what is typed` | a draft; a draft that does not parse | applied, then a stage; `refused`, and no stage |
| `next stage twice is one stage` | the same filter from the same parent | the same id, one stage |
| `going back shows the place` | scroll in two stages and the top, go around | each anchor; the bar is empty; what was applied in it is in the history |
| `a stage that cannot be opened leaves the old one` | `view.open` fails | the stage, its rows and the bar as before; the reason is told |
| `the rest is made once` | `showRest` twice | one `add`; then only `view.open` |
| `edit puts the filter into the bar` | `edit`, `Enter` with another text | `stages.change`, then `view.open` with the new chain; the stages below have it too |
| `a wrong edit changes nothing` | a text that does not parse; an empty one; that of a stage beside it | `refused` with its place, twice without one; the tree as before |
| `Esc ends an edit` | `callBackFilter` while editing; `×` | the bar is empty, the stage as it was, both times |
| `a click while editing changes no stage` | edit, then a filter of the history, with Shift a suggestion, "Filter by this"; then `Enter` | only the draft changes, without a request; one `edit` at the end |
| `an edit can be too much for a stage below` | 60 patterns, below it 40; the first gets one more; show the second | the edit is taken; the second does not open, with `link` and the sentence, and the stage of before stays on the screen |
| `a reload takes the tree along or away` | `stages.get` answers with an empty tree after a reload, while a stage was on the screen | the top is shown; "The stages of this list are gone: the file has changed." |
| `deleting what is on the screen goes up` | the shown stage is below the deleted one | the parent of the deleted one, at its place |
| `an id means one stage` | add, add, delete the second, add | the third has a new id, no place and no count |
| `another tab changes the tree` | two tabs: add, rename, edit above, delete above | the second one has the tree; opens its view again only for the edit; goes up with a notice for the delete |
| `an answer and an event cross` | an event of another tab between the request and its answer | both tabs end with the tree of the server |
| `counts are forgotten` | growth, reload, an edit above | `countOf` is `null`, except that of the stage on the screen after its next count |
| `a lost connection asks again` | the connection is lost and comes back | `stages.get`, and the view of the shown stage |
| `a slow tree does not move the user` | `stages.get` answers after the user went to another list | that list stays |
| `a copy is one filter` | `copyAsFilter`; a chain that is too long | the text in the clipboard; the sentence of the server |

- [ ] Commits `feat: make stages and go between them`, `feat: follow the stages of other tabs`

**Decisions left to the package:** how a tree that comes in the middle of an action of this tab is ordered against its answer.

**Pitfalls**

- `next()` must not go through `goTo`: the records stay, so anchor, folds and current line stay too.
- After an answer to `add` the tree of the answer is taken before the stage is shown: the id is in no older tree.
- `stageChanges` goes up only for changes of this tab: each tab saves its own.

**Done when** all checks of `web/` pass.

**Model:** Opus. **Needs:** s2. **Branch:** `claude/p2z-w-tab-state`.

## Package b: Stages in the server and in the session

**Goal:** the server keeps one tree for each container, all tabs have the same one, and it comes back with the session, whoever wrote the state.

**Read first:** spec 8b "What is kept", 14a "What is trusted"; "Decided in the plan" 10 to 23; `files/hub.rs`, `session/saved.rs`, `session/analyze.rs`, `saved_sessions/content.rs`.

**Files:** those of the map. Must not touch: `session/saved.rs`, `saved_sessions/`, `files/`, `session/requests.rs`, `tests/requests.rs`. The test that s1 left in `tests/stages.rs` goes.

**Interfaces.** Consumes: `Trees` and its callers, `Work::compile`, `joined_text`, `Hub::tell_all_but`, `Current::{open_session, trees_of, trees_turn}`, and the callers of `Trees::{follow, clear, fill}` and `KnownTrees`, which s1 has made. Produces: the three requests, for j.

**Steps**

- [ ] The task list: `2026-12-25-bigjson-phase-2z-b-server.md`

*Task 1: the rules of a tree* (`src/stages/tests.rs`).

| Test | Input | Result |
|---|---|---|
| `a_stage_gets_an_id_of_its_own` | add, add, delete the second, add; delete all, add; `begin` with ids up to 7, add | 1, 2, 3; 4; 8; the parent before its children |
| `a_stage_is_there_once` | the same text with blanks around it, twice; with `rest` | the same id; another one |
| `a_stage_and_its_rest_have_one_filter` | edit either | both texts; a stage beside them with that text refuses it, and nothing has changed |
| `deleting_takes_all_below` | a chain of three, delete the second; the counterpart | one stays; the counterpart stays |
| `names_are_checked` | empty, 64 and 65 characters, a line break | taken away, kept, `bad_name` twice |
| `the_limits_hold` | 20 and 21 deep; 500 and 501; 1 MiB and one byte more, by add, edit and rename | the sentences of "Protocol"; nothing has changed |
| `a_stage_that_is_gone` | each change with an unknown id | "This stage is no longer there" |
| `a_strange_tree_is_made_sound` | each case of decision 20; 100,000 stages; an id of `u32::MAX`, then add | what may stay; done in under a second; `stage_refused`, no overflow |
| `random_steps_keep_a_sound_tree` (proptest) | random steps, also wrong ones | `make_sound` changes nothing |

- [ ] Commit `feat: keep trees of stages`

*Task 2: the requests* (`tests/stages.rs`, a server in the test process). `change` parses the text of `add` and `edit` with `Work::compile` and drops the result; then, under the lock of the hub: is the file still open, `Trees::change`, answer, and `tell_all_but` when `Changed::is_changed`. `get` and `change` first let `Trees::begin` take the tree of the open session, if nobody has asked yet; the state is read before the lock is taken, both under `trees_turn`. `text` runs on the threads that compile, and compiles what it made.

| Test | Input | Result |
|---|---|---|
| `a_second_tab_hears_of_a_change` | two tabs, the four changes | the answer for one, `stages.updated` for the other, in the same order |
| `a_stage_that_is_there_is_no_news` | the same `add` from two tabs | the same id in both answers; one event |
| `two_tabs_at_once` | 50 adds from each of two tabs | 100 stages with ids 1 to 100; both end with the same tree |
| `a_wrong_filter_becomes_no_stage` | `a ==`; `/(?=b)/`; blank | `filter`, `regex`, `filter`; no event |
| `trees_belong_to_a_container` | two lists of a document, two files | each its own |
| `a_page_that_is_loaded_again_finds_the_tree` | the only tab goes, a new one comes, no session | the tree |
| `a_closed_file_has_no_tree` | close and open; reload; reload as the other kind; all three with a session that has saved the tree, and without | empty; the tree; empty; the same with and without |
| `a_change_to_a_closed_file` | close while the text is compiled (a gate) | `not_open` |
| `a_chain_as_one_text` | three stages with a rest; a chain whose copy is too long | the text of `joined_text`, and a view with it has the same count; `filter` |
| `read_only_has_stages` | `--read-only` | all three answer |

- [ ] Commit `feat: change stages in steps that all tabs hear of`

*Task 3: the session.* `Trees::fill` changes only places that the message names: where the container is known here, the tree is that from here, with the places of the message, and `stage` only when it is in it. It adds no place. It gives all known trees, the empty ones included. `show` works out from the message alone which files and lists are named, gives the old places that stay the tree from here through `KnownTrees::put_into`, which keeps their `filter`, `anchor` and the anchors of their stages, and only then calls `add_missing`. An old place whose tree is empty by then stays only when its file is not in the message at all.

| Test | Input | Result |
|---|---|---|
| `a_tree_comes_back` | save a view with a tree, a shown stage and places; leave; open | the same view in the answer; `stages.get` gives it without places |
| `a_tab_that_is_behind_brings_nothing_back` | tab A deletes; tab B, held at a gate, saves the old tree | the stage stays deleted, its place is gone |
| `a_tree_of_another_tab_stays` | tab A has a tree in `orders` of X, with a filter, a shown stage and places in two stages, and has looked at `users` of X; tab B saves once without X, and once with only the top of X | after the first save nothing of X has changed: its first place, `users`, and all of `orders`; after the second one `orders` still has its filter, `stage`, anchor and the anchors of its stages; a new start opens X where the message or A left it, not in `orders` |
| `a_tree_survives_a_kill` | 50 stages, wait for the state on the disk, end without closing | all there |
| `a_new_session_takes_the_trees` | `session.create` with `current`; `session.duplicate` | in both |
| `the_last_stage_stays_deleted` | a tree saved; the last stage deleted; the place is at the top and unmoved, so the page does not send it; save; `stages.get`; a new start | no tree, each time |
| `a_tree_goes_with_a_list_that_is_gone` | the container is gone after a reload, then a save | not in the state |
| `a_reload_keeps_the_tree` | **a live reload** of a changed document: `data.orders` has moved, `data.users` is gone, with a tree in each and in the file itself; with a session | the tree at the new path, in `stages.get` and in the state; the old path has none; the second is gone; that of the file stays; no anchor is left |
| `a_reload_moves_a_tree_that_nobody_has_opened` | the tree is only in the state; a live reload moves its list; then a late `session.save` names the old path with the old tree, and `stages.get` asks for both paths | one tree, at the new path, in the hub and in the state |
| `a_reload_during_a_save` | `save` waits for names at a gate; a reload moves the list; the same with the other kind | the tree at the new path; none |
| `a_reload_without_a_session` | the same without one | only that of the file stays |
| `a_changed_file_keeps_its_tree` | **a new start** with the same change between two runs | as the live reload with a session |
| `a_state_of_somebody_else_is_checked` | a state with the seal of somebody else and a strange tree | opened by the rules of 14a; a sound tree |

- [ ] Commit `feat: keep the stages in the session`

**Decisions left to the package:** the form of a tree in memory; whether `begin` runs in `get` only.

**Pitfalls**

- Whoever holds `trees_turn` does not call `Files::in_one_step`: with a switch of the session waiting for its turn, `stages.get` and `put_back` would wait for each other for ever.
- The state of a session is copied when it is asked for, and it can have 64 MiB: never under the lock of the hub.
- A text that is compiled only to check it can take much memory. `analyze` has the same limit of threads: use the same path.
- Never write a filter or a name into the log.

**Done when** all checks pass.

**Model:** Opus. **Needs:** a (`joined_text`). **Branch:** `claude/p2z-b-server`.

## Package f: The chain, Next stage and the tree

**Goal:** the user sees where he is, and does everything with pointer or keyboard alone.

**Read first:** spec 8b "In the page"; "Decided in the plan" 13 to 15, 24 to 29; the UI reference, sections 1 to 3, 10 and 13; `web/src/{layers,sidebar,statusbar}.ts` for the style.

**Files:** those of the map. `filterbar.ts` and `sidebar.ts`, which spec section 19 names for this package, need no change: s2 has made the room for both parts in `layout.ts`.

**Interfaces.** Consumes: `session.stages`, the topics `stages`, `filter`, `count` and `place`, `openMenu`, `openDialog`. Produces: `mountStageBar`, `mountStagesPanel`.

**The chain**

```text
All records 2,000,000 › errors 41,200 › pay 3,900 › timeout 212
[ filter bar                                                  ] [Next stage] [Export…]
```

A `nav` with buttons; the last one has `aria-current="true"`. Each has label and count (`formatCount`, `…` when unknown), and as its tooltip the whole filter. A label is cut with an ellipsis at 180px. When there is no room, the middle parts go into one button `…` with a menu; the top and the last two stay. While a stage is edited, `Editing <label> · Enter changes it, Esc leaves it` stands behind the chain (`role="status"`). `Next stage` has the tooltip `Make this filter a stage (N)`, and is off when the bar is blank and while a stage is edited.

**The tree**

Rows of 26px, indented 14px for each level up to 6 levels: arrow, label, count at the right. The section takes at most 35% of the sidebar and scrolls. `ul role="tree"`, `li role="treeitem"` with `aria-level`, `aria-expanded` where there are children, `aria-current="true"` on the shown stage, `aria-label` with label and count ("pay, 3,900 records"). One row is in the tab order (roving `tabindex`), at first the shown one. The first row is `All records`, level 1. A button `More` in each row (not in the tab order) and `Shift F10` open the menu: `Show`, `Rename…`, `Edit the filter`, `The rest`, divider, `Copy as one filter`, divider, `Delete…`. `All records` has only `Show`.

**Texts**

| Where | Text |
|---|---|
| Rename | title `Rename the stage`, field `Name`, note `Without a name it is shown by its filter`, `Cancel`, `Rename` |
| Delete, with stages below | title `Delete <label>?`, `The N stages below it are deleted too. The file stays as it is.` (one: `The stage below it is deleted too.`), `Cancel`, `Delete` |
| Delete, with none below | no question |
| Empty stage | `No records are left at this stage`, `Back to <label of the parent>` |
| "Show in context" with an empty bar | hint `shows the stage above` |
| Deleted elsewhere (told by w) | `The stage <label> was deleted in another tab` |

**Steps**

- [ ] The task list: `2026-12-25-bigjson-phase-2z-f-page.md`

*Task 1: the chain and Next stage* (`test/stagebar.test.ts`).

| Test | Result |
|---|---|
| `there is no chain without a stage` | hidden; after `next()` it is there |
| `a part of the chain shows its stage` | click and `Enter`; the last one is `aria-current` |
| `a count is filled when it is known` | `…`, then the number |
| `a long chain keeps its ends` | 20 stages in 400px: the top, `…` with a menu of the others, the last two |
| `next stage is off with an empty bar` | off; on while something is typed |
| `next stage is off while a stage is edited` | the button is off; `Ctrl Enter` and `N` do nothing: no request is sent, and the text stays in the bar |
| `ctrl enter makes a stage` | one stage; `Enter` alone makes none; nothing while the completion list is open but what `Enter` does there |
| `an edit is announced` | the line; gone after `Esc` and after `Enter` |
| `the focus is not lost` | the pressed part is drawn anew: the focus is on its successor |

- [ ] Commit `feat: show the chain of stages`

*Task 2: the tree* (`test/stagespanel.test.ts`).

| Test | Result |
|---|---|
| `the tree has its roles` | roles, levels, one `tabindex="0"` |
| `the arrows walk the tree` | `↑ ↓ Home End`; `→` opens, then goes in; `←` closes, then goes out |
| `keys act on a stage` | `Enter`, `F2`, `E`, `Delete`, `Shift F10` |
| `deleting asks when there is something below` | the question with the number; none for a leaf |
| `after deleting, the focus is on a neighbour` | the next row, else the one above |
| `names are text` | HTML in a name and in a filter |
| `500 stages are drawn at once` | under 100 ms on the machine of the session, in the report and not in the test |

- [ ] Commit `feat: show the stages as a tree`

*Task 3: the records* (`test/states.test.ts`, `test/rowactions.test.ts`): the empty stage with its button; the empty bar and a filter that matches nothing; the hint of "Show in context".

- [ ] Commit `feat: say when a stage is empty`

**Decisions left to the package:** which rows are open at first (proposal: all, and what the user closes stays closed as long as the page is open); the narrow window.

**Pitfalls:** a filter can have 1 MiB: cut it before it goes into an element or a tooltip. Colours come from `tokens.css`; the contrast is WCAG AA.

**Done when** all checks of `web/` pass, and a screenshot of the page with the tree of spec 8b is in the report.

**Model:** Sonnet. **Needs:** w. **Branch:** `claude/p2z-f-page`.

## Package j: Joining

**Goal:** the real program and the real page work together in three browsers, the demo server says the same as the program, and each acceptance point has a result.

**Read first:** spec 8b and 19; "Acceptance" below; the reports of all packages; the 2x plan, "Package j".

**Files:** those of the map. May mend any file when a test of its own shows a fault between two packages, each in a commit of its own and named in the report; a file that 2y owns only after asking the coordinator.

**Steps**

- [ ] The task list: `2026-12-25-bigjson-phase-2z-j-joining.md`

*Task 1: both servers say the same* (`web/contract/stages.test.ts`; it starts its own servers with `servers.ts`, which it does not change).

| Test | Input | Result |
|---|---|---|
| `a tree goes round` | add, rest, edit, rename, delete, each kind of refusal | equal answers, events and codes |
| `a chain has the same records` | 20 chains, with rests, on `events` | equal windows, counts, `skipped` |
| `a chain is copied as the same text` | the same 20 | equal texts; the view of the text has the same count |
| `a session keeps the tree` | save, leave, open | equal `view` |

- [ ] Commit `test: compare the stages of both servers`

*Task 2: end to end* (`web/e2e/stages.spec.ts`, the real program).

| Test | Steps | Result |
|---|---|---|
| `sorts a file by stages` | the tree of spec 8b, "The rest" until nothing is left | the counts add up at each step; the text of the empty stage |
| `does all of it by keyboard` | make, show, rename, edit, delete, copy | no pointer |
| `a second tab follows` | two tabs, add, edit above, delete | the tree, the records, the notice |
| `comes back after a kill` | 50 stages, wait for the state on the disk, kill, start | the tree, the shown stage, its top record |
| `lives without a session` | load the page again; close the file and open it | the tree; none |
| `exports the stage` | a stage with a rest, to a file | as many lines as the count |
| `an index answers a stage` | a file of 300 MiB as in `indexes.spec.ts`, an index on `level` | `· index`, and the count from before |
| `names and filters are text` | HTML in a name | text; no violation of the policy |
| `fits a narrow window` | 380 px | nothing overlaps |

`the keys of stages` in the same file: `N`, `T` and `Ctrl Enter` do what the dialog of the shortcuts says. `keys.spec.ts` is not touched.

- [ ] Commit `test: run stages in the real page`

*Task 3: documents.* README: what stages are good for, what "the rest" is and why it is not `not (…)`, that a tree lives in a session. The UI reference: a new section 20 (19 is that of the export dialog) with "The chain", "The tree", "Texts" and the keys from package f, as built.

- [ ] Commit `docs: describe the stages`

**Done when** `npm run contract` and `npm run e2e -- --trace off` pass in the browsers of the session, and every row of "Acceptance" has a result in the task list.

**Model:** Opus. **Needs:** b, f. **Branch:** `claude/p2z-j-joining`.

## Package q: Queries on a stage

**Goal:** an export with a query, its preview and its formats start from the records of the stage on the screen. **It starts only when package j of 2z and package j of 2y are both on `main`.** It should need no code; what it finds goes to the phase that is at fault.

**Files:** new `web/e2e/stages-queries.spec.ts`.

- [ ] The task list: `2026-12-25-bigjson-phase-2z-q-queries.md`

| Test | Steps | Result |
|---|---|---|
| `a query starts from the stage` | stages `level == "error"`, `service == "pay"`; export `$.map(r => ({service: r.service, level: r.level}))` as JSONL | as many lines as the count, all `pay` and `error` |
| `the preview is that of the stage` | the same in the dialog | its first outputs are the first lines of the file |
| `a rest has broken records that a query leaves out` | a rest with broken lines | `skipped` is the number of broken ones |
| `the copied chain gives the same from the command line` | "Copy as one filter", then `bigjson export --filter <text> --query <text>` | the same bytes as the page wrote |

- [ ] Commit `test: export with a query from a stage`

**Model:** Opus. **Needs:** j of both phases. **Branch:** `claude/p2z-q-queries`.

## Acceptance

| Point (spec, section 19, phase 2z) | In a cloud session | Not possible there, and who checks it |
|---|---|---|
| **1.** The records of a stage equal those of the chain written as one filter, with and without field indexes | `a_chain_is_its_text`, `columns_never_change_a_chain`, `a_pass_finds_the_chain` (a); `a chain is copied as the same text`, `an index answers a stage` (j) | nothing |
| **2.** A stage and its rest are the parent, and no record is in both | `a_stage_and_its_rest_make_up_the_parent` (a); `sorts a file by stages` (j) | nothing |
| **3.** 50 stages on 10 GB are there again after a kill | `a_tree_survives_a_kill` (b), `comes back after a kill` (j), on small files: the tree does not depend on the size of the file | **The owner:** `cargo xtask gen --dataset events --size 10GB --out target/gen/10g.jsonl`, `target/release/bigjson --session big target/gen/10g.jsonl`; make some stages, go to the middle of one, wait 10 seconds, end the program with `kill -9`, start `target/release/bigjson --session big`. Expected: the tree, the stage and its place |
| **4.** By keyboard alone, and a second tab follows | `does all of it by keyboard`, `a second tab follows` (j) | A screen reader: the owner, or phase 5 |

## Spec coverage

| Section 8b | Package and task |
|---|---|
| **What a stage is.** "A stage has a parent, a filter …, and a name if the user gives one. Without a name it is shown by its filter." | s1 1; b 1; w 1; f 2 |
| "Its records are those of its parent that match its filter. The top of each tree is the container itself …" | s1 3, 4; a 2 |
| "The rest … broken ones included." "… until nothing is left." | s1 2; a 1, 2; w 3; j 2 |
| "The stages of one container form a tree. Each container of each file has its own tree." | b 1, 2 |
| "a chain is at most 20 stages deep, and a tree has at most 500 stages" | s1 2, 4; b 1 |
| **How it is answered.** "a stage keeps no list of its records … the conditions of the chain joined" | s1 2, 3, 4 |
| "So windows, the count, the marks on the scrollbar, export, growth of the file and field indexes work as for one filter" | s1 4; a 2; j 2 |
| "a stage is right again by itself after the file has changed" | s1 4; b 3 |
| "A pass tests a record against the chain from the top and stops at the first stage that drops it." | s1 3; a 3; decision 1 |
| "The text that is marked in the rows is that of the stage's own filter." | s1 3; decision 4 |
| "A filter that does not parse cannot become a stage." | b 2; w 3 |
| "A stage whose parent is changed or deleted follows …" | b 1; w 3 |
| "Kept results of earlier stages … are not in this version" | "Not in this phase" |
| **In the page.** "The chain stands above the filter bar … clicked and reached by keyboard; the last is where the user is" | f 1 |
| "Next stage (a button …, and a key) … empties the filter bar. … With an empty filter bar the button is off." | w 3; f 1; s2 2 (keys) |
| "Going back … as it was left, with its place. The filter bar holds nothing" | s2 1; w 3 |
| "Edit … puts its filter back into the bar; applying it changes the stage and all below it." | b 1; w 3; f 1 |
| "Another branch." | b 1; w 3 |
| "The tree is a panel in the sidebar … It is a tree for assistive technology, used with the arrow keys." | f 2 |
| "show, rename, edit, 'The rest', delete (… after a question when there are any), 'Copy as one filter'" | w 3; f 2; a 1; b 2 |
| "A count … shows '…' and is filled when the stage is shown; stages that are not shown are not counted" | w 3; f 1 |
| "When a stage is empty …" | f 3 |
| "The status bar, the count and the export are those of the stage on the screen." | s1 4, 5; s2 1; j 2 |
| "A query … starts from its records: `$` is the stage." | q |
| **What is kept.** "In a session: the trees of every container that the session remembers …" | s1 4, 5; s2 1; b 3; j 2 |
| "Without a session … as long as bigjson runs and the file is open." | b 2; j 2 |
| "On another file … not in this version. 'Copy as one filter' …" | a 1; b 2; w 3 |
| **Protocol.** `within?`; `stages` and `stage?` of a place | s1 1, 4; s2 1 |

## Not in this phase

| What | Where it comes, or why not |
|---|---|
| Kept results, so that a stage tests only its parent's records | Spec 21 |
| A tree used on another file | Spec 21; "Copy as one filter" is there |
| Moving a stage below another one | Not asked for |
| Undo for a deleted stage | Not asked for; there is a question before a branch goes, and the filters are in the history |
| Counting all stages of a tree by itself | Spec 8b says no |
| A profile and suggestions of a stage alone | The owner decided against it: question 1 |
| Stages of a schema check | Phase 4 can take `within` into its `spec` |
| Pending changes | Phase 3: a record that a change touches is tested against the chain as against one filter |

## Points about the spec

Nothing here stops the work; the coordinator settles them with a pull request on the spec.

1. Section 8b, "Protocol", says "The rows are in section 12". They are not there yet. The coordinator adds them, and `stage_refused` in section 17; the exact rows went with the report of this plan.
2. Section 8b says "the condition must not" hold for a rest. This plan reads that as "is not true", which is what "broken ones included" asks for; it is not the `not` of the language.

## Decided by the owner on 2026-12-25

He takes every default that this plan proposed.

| # | Question | Answer |
|---|---|---|
| 1 | In a stage, the field list and the suggested conditions stay those of the whole list. Right? | Yes: a sample of a stage would have to search for its records first |
| 2 | "The rest" also holds records above 64 MiB, which no filter can read. Right? | Yes: otherwise a stage and its rest are not the whole parent, and such a record would never be seen |
| 3 | A stage and its rest share one filter: editing one changes the other, and with it everything below both. Right? | Yes, or they would no longer make up the parent |
| 4 | May the keys `N` (Next stage), `T` (the tree) and `⌘Enter` / `Ctrl Enter` in the filter bar be taken? | Yes |
| 5 | When a file grows, the counts of stages that are not on the screen go back to `…`. Or should the old number stay, marked as old? | `…`: a wrong number is worse than none |
| 6 | Deleting a stage without others below it asks nothing. Right? | Yes: its filter is in the history |
| 7 | Without a session the trees are gone when bigjson ends. Should the page say so once, when the first stage is made? | No |
| 8 | "Copy as one filter" writes a rest longer than `not (…)`: `(not (level == "error") or $valid == false or $bytes > 67108864)`, or broken and too large records would be lost. Right? | Yes: the copy has the same records |
| 9 | "Show in context" on a stage with an empty bar shows the record in the stage above. Right? | Yes, one step up each time |
| 10 | At most 100 regular expressions in a whole chain, as in one filter? | Yes: each takes memory in every thread |
| 11 | When a session is too large, or a file has more than 20 lists with stages, whole trees are left out of the session. A tree is the user's work, so should the page say it? | Yes, once for each file: "The session has no room for the stages of N lists in `<file>`. They stay until bigjson ends." |
