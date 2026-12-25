# bigjson phase 2y: Queries — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The user exports what a query makes of the records of a view, as JSONL, JSON, CSV or TSV, sees the first outputs before they are written, and does the same from the command line without the page.

**Architecture:** A query is text in a language of bigjson's own that looks like JavaScript. The core reads it into a tree, runs it on one record at a time, and writes the outputs into bytes; several threads do this for different chunks of the file, and one writer puts their bytes in the order of the file. The page and the command line call the same function, so they write the same bytes. The demo server has a second implementation in TypeScript. Both implementations, and a JavaScript engine where the language agrees with JavaScript, are held together by files of cases.

**Tech Stack:** as in phase 2x. No new crate and no new npm package. Rust 1.96.0 (edition 2024). The JavaScript engine of the tests is the Node that runs the web tests (`node:vm`).

## Global Constraints

- Product and command: `bigjson`. Crates: `bigjson-core` (a library with no network and no async code) and `bigjson` (the program). `design/` holds the approved preview and is never changed.
- The design spec is the authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`, above all its section 11a. Where this plan and the spec disagree, stop and report it. Only package s1 writes in `docs/superpowers/specs/`, and only the files that its section names.
- Rust: edition 2024, toolchain 1.96.0 as pinned in `rust-toolchain.toml`. `unsafe` code is forbidden by the workspace lints.
- No new crate and no new npm package. `Cargo.lock` and `web/package-lock.json` do not change.
- Every number that the spec or the Queries reference fixes is a constant in `crates/bigjson-core/src/limits.rs`. Package s2 puts all numbers of this phase there, so no other package changes that file. A limit that only protects the program is a private constant of its module.
- Before every commit that touches Rust, these pass: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Before every commit that touches `web/`, these pass, run in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.
- The files under `web/src/protocol/` are generated with `cargo protocol-types` and are never edited by hand.
- Text files have LF line ends. A test file whose exact bytes matter is written by its test, or lies in a folder named `fixtures`.
- No personal data in code, tests or documents: no person's name, no e-mail address outside `example.com`-style domains, no home folder path.
- Commits: one for each step that says "Commit". The message is one line in the imperative with a prefix (`feat:`, `fix:`, `test:`, `chore:`, `docs:`) and carries no attribution trailer of any tool.
- English only, in code, comments, messages and documents.

---

## How to read this plan

This plan holds no production code. It fixes the language, and what crosses the border between two packages, and names every test with its input and its result.

- **You are one session with one package.** Read "Global Constraints", "Rules for every package", "The language", "Seams" and your own section. The other sections are for your neighbours.
- **First you write your own task list** (see "Rules for every package"), then you work through it test-first.
- **Your work ends with a pushed branch and a report.** You open no pull request. The coordinator (the session that started the packages) opens it, has it reviewed by a separate session on Opus, sends the findings back to you, and merges it with a merge commit.
- "Spec" is the design spec, "11a" its section 11a. "Conditions reference" and "UI reference" are the documents beside it. "Queries reference" is `docs/superpowers/specs/2026-12-25-bigjson-queries-reference.md`, which package s1 writes from the part "The language" of this plan. Once it is on `main`, it wins over that part.
- **Decision D*n*** points to the row with that number in the block "Decided in the plan", near the end.

**Words of this plan**

| Word | Meaning |
|---|---|
| query | The text `$…`, and what is read from it |
| step | `.filter(f)`, `.map(f)` or `.flatMap(f)` behind the `$` |
| output | What a query makes: one line of a JSONL file, one item of an array, one row of a table |
| not there | The value `undefined`: what a member, an item or a calculation gives that does not exist |
| made value | A list, an object, a text or a number that the query has built. The others are handed on as they are written in the file |
| form | Format, setting for values that are not there, guard and mark for Excel together: how an output becomes bytes |
| maker | What makes the bytes of one record, on any thread |
| the cases | `docs/superpowers/specs/2026-12-25-bigjson-queries-cases.json` |
| the generated outputs | `crates/bigjson-core/tests/queries/generated.json`: queries, records, and what Node makes of them |

## Map

The spec names the packages s, a, b, c, d, e, f and j. Five of them are too large for one session or would hold up others, so they are split: s into s1, s2 and s3, a into a1 and a2, d into d1, d2 and d3, e into e1 and e2, f into f1a, f1b, f2 and f3.

| Package | Files it owns | Needs on `main` | Model | Branch |
|---|---|---|---|---|
| **s1** Queries reference and cases | `docs/superpowers/specs/2026-12-25-bigjson-queries-reference.md`, `docs/superpowers/specs/2026-12-25-bigjson-queries-cases.json`, a new section 19 in `docs/superpowers/specs/2026-12-23-bigjson-ui-reference.md`; core: new `tests/queries/cases.json`, new `tests/queries_files.rs`; `web/`: new `test/queries/{cases,engine}.ts`, new `test/query-files.test.ts`; one line in `.github/workflows/ci.yml` | phase 2x | Opus: two implementations are built on these words | `claude/p2y-s1-reference` |
| **s2** Seams | core: `src/limits.rs`, `src/error.rs`, `src/lib.rs`, new `src/query.rs` and stubs in `src/query/`, new stubs `src/table.rs`, `src/save/ordered.rs`, `benches/{export,query}.rs`, `Cargo.toml`, `tests/{errors,interfaces,limits}.rs`; `crates/bigjson/`: `src/protocol/`, `src/failure.rs`, `src/lib.rs`, new stub `src/export.rs`, `src/files/switch.rs`, `tests/requests.rs`, `tests/protocol/`, `tests/typescript/`; `web/src/protocol/`; the listed lines of its section | phase 2x | Opus: every other package builds on these signatures | `claude/p2y-s2-seams` |
| **s3** Outputs of a JavaScript engine | core: new `tests/queries/generated.json`; `web/`: new `test/queries/{engine,generate}.ts`, new `test/query-generated.test.ts` | phase 2x | Opus: what it gets wrong looks like a fault of two implementations | `claude/p2y-s3-engine` |
| **a1** Reading a query | core: `src/query.rs`, `src/query/{lexer,parser,tree,columns}.rs`, new `src/query/hint.rs`, new `tests/queries_errors.rs` | s1, s2 | Opus: every error message and the tree come from here | `claude/p2y-a1-parser` |
| **c** Forms of an output | core: `src/table.rs`, new `src/table/`, new `tests/usage_table.rs` | s1, s2 | Opus: a wrong quote damages a table without a sign | `claude/p2y-c-forms` |
| **d1** Outputs in the order of the file | core: `src/save.rs`, `src/save/`, `src/pass.rs`, `src/pass/`, `tests/usage_save.rs`, `tests/usage_pass.rs`, new `tests/usage_ordered.rs`, `benches/export.rs` | s2 | Opus: threads share the work, and nothing may be lost, doubled or out of order | `claude/p2y-d1-ordered` |
| **d2** History and sessions | `crates/bigjson/`: `src/prefs.rs`, `src/session/{saved,switch}.rs`, `src/server.rs`, `tests/{prefs,sessions}.rs`; one function in `src/session/requests.rs` | s2, 2z seams | Opus: two lists, two owners, and changes that wait for a write | `claude/p2y-d2-history` |
| **f1a** The language in the demo server | `web/`: new `src/demo/queries/{lexer,parser,number,values,run,table}.ts`, `src/demo/query.ts` (`hint` only), new `test/demo-queries.test.ts` | s1, s2, s3 | Opus: it is the second implementation of the language | `claude/p2y-f1a-demo-language` |
| **f1b** Requests in the demo server | `web/`: new `src/demo/queries/analysis.ts`, `src/demo/{server,sessions}.ts`, `src/demo/handlers/{cancel,export,prefs}.ts`, new `src/demo/handlers/query.ts`, new `test/demo-query-requests.test.ts`, `test/demo-{filter,panels,sessions}.test.ts` | f1a, 2z seams | Opus | `claude/p2y-f1b-demo-requests` |
| **f2** Query field | `web/`: new `src/queryfield.ts`, `src/completion.ts`, `src/session.ts`, new `src/styles/export.css` and its line in `index.html` and `demo.html`, and their tests | s2, 2z seams | Opus: answers come in any order while somebody types | `claude/p2y-f2-query-field` |
| **a2** Analysis for the editor | core: `src/query/analysis.rs`, new `src/query/analysis/`, new `tests/queries_analysis.rs` | a1 | Opus | `claude/p2y-a2-analysis` |
| **b** Running a query | core: `src/query.rs`, `src/query/{run,value,outputs}.rs`, new `src/query/run/`, new `tests/{queries,queries_property}.rs`, `benches/query.rs` | a1, c, d1 | Opus: exact numbers, limits and speed meet here | `claude/p2y-b-running` |
| **f3** Export dialog | `web/`: `src/bulk.ts`, `src/paths.ts`, `src/help.ts`, `src/styles/export.css`, `test/{bulk,paths}.test.ts`, one line of `contract/contract.test.ts` | f1b, f2 | Sonnet: page work against a finished demo server | `claude/p2y-f3-dialog` |
| **d3** Queries in the server | `crates/bigjson/`: `src/export.rs`, `src/session/{export,filter,requests,analyze}.rs`, `src/session/query.rs`, `src/files/profiles.rs`, `src/server/{work,testing}.rs`, `tests/{export,requests}.rs`, new `tests/queries.rs` | a2, b, c, d1, d2, 2z seams | Opus: views, passes, exports and cancelling meet here | `claude/p2y-d3-server` |
| **e1** Words of the command | `crates/bigjson/`: `src/cli.rs`, `src/main.rs`, `tests/cli.rs` | s2 | Opus | `claude/p2y-e1-words` |
| **e2** `bigjson export` | `crates/bigjson/`: `src/main.rs`, `src/lib.rs`, `src/server.rs` and `src/server/program.rs` (what they hand out), new `src/export/command.rs`, `src/export.rs` (one `mod` line), `src/pipe.rs`, new `tests/export_command.rs` | d3, e1 | Opus: signals, pipes and exit codes on three systems | `claude/p2y-e2-command` |
| **j** Joining | `web/contract/`, `web/e2e/`, `README.md` | all of the above | Opus: its faults lie between two programs | `claude/p2y-j-joining` |

"Core" is `crates/bigjson-core/`. In `web/`, a package owns the test file of each module it owns.

```text
phase 2x on main
      |
      |  WAVE 1 (three sessions at the same time)
      +--> s1    reference, cases                      ---+
      +--> s2    seams                                 ---+
      +--> s3    outputs of a JavaScript engine        ---+
                                                          v
      +---------------------------------------------------+
      |  WAVE 2 (five sessions; they share no file with the seams of 2z)
      +--> a1    reading a query           (s1, s2)    ---+
      +--> c     forms of an output        (s1, s2)    ---+
      +--> d1    outputs in order          (s2)        ---+
      +--> e1    words of the command      (s2)        ---+
      +--> f1a   language in the demo      (s1, s2, s3)---+
      |                                                   |
      +==> PHASE 2z: its seams (s1, s2) are built on a    |
           `main` with s2 of 2y, and are merged           |
                                                          v
      +---------------------------------------------------+
      |  WAVE 3 (five sessions; those marked * need the seams of 2z on `main`)
      +--> a2    analysis                  (a1)        ---+
      +--> b     running a query           (a1, c, d1) ---+
      +--> d2 *  history of queries        (s2)        ---+
      +--> f1b * requests in the demo      (f1a)       ---+
      +--> f2 *  query field               (s2)        ---+
                                                          v
      +---------------------------------------------------+
      |  WAVE 4
      +--> d3 *  queries in the server     (a2, b, d2) ---+
      +--> f3 *  export dialog             (f1b, f2)   ---+
                                                          v
      +---------------------------------------------------+
      |  WAVE 5
      +--> e2 *  bigjson export            (d3, e1)    ---+
                                                          v
      +---------------------------------------------------+
      |  WAVE 6
      +--> j  *  joining and acceptance
```

**The order with phase 2z.** (1) s1, s2 and s3 of 2y are merged. (2) The two seams packages of 2z start from that `main` and are merged; meanwhile a1, c, d1, e1 and f1a of 2y run. They may, because they own only files that the seams of 2z do not change (for d1, s2 of 2y puts the lines for its benchmark into `Cargo.toml`; for e1 and f1a, their part is split off for this reason): core `src/query*`, `src/table*`, `src/save*`, `src/pass*`, their tests and benches; `src/cli.rs` and `src/main.rs`; new files of the demo. a2 and b own such files too, and start as soon as what they need is there. (3) d2, d3, e2, f1b, f2, f3 and j start from a `main` that has the seams of 2z. From then on the packages of both phases run side by side.

**Handovers.** Two packages of one wave never own the same file, but for `web/test/queries/engine.ts`: s1 and s3 both create it, with the bytes that stand in "Seams". These files change hands between waves:

| File | Wave 1 | Wave 2 | Wave 3 | Wave 4 | Wave 5 |
|---|---|---|---|---|---|
| core `src/query.rs` | s2 | a1 | b | | |
| core `src/query/{lexer,parser,columns}.rs` | s2 (stubs) | a1 | | | |
| core `src/query/analysis.rs` | s2 (stub) | | a2 | | |
| core `src/query/{run,value,outputs}.rs` | s2 (stubs, types) | | b | | |
| core `src/table.rs` | s2 (stub) | c | | | |
| core `src/save.rs`, `src/save/ordered.rs`, `src/pass.rs` | s2 (stubs, listed lines) | d1 | | | |
| core `benches/export.rs`, `benches/query.rs` | s2 (stubs, with their `[[bench]]`) | d1 | b | | |
| `src/prefs.rs` | s2 (listed lines) | | d2 | | |
| `src/session/requests.rs` | s2 (listed lines) | | d2 (`prefs`) | d3 | |
| `src/session/{export,analyze}.rs` | s2 (listed lines) | | | d3 | |
| `src/export.rs` | s2 (stub) | | | d3 | e2 (one line) |
| `src/main.rs`, `src/lib.rs` | s2 (`lib.rs`) | e1 (`main.rs`) | | | e2 |
| `src/server.rs` | | | d2 | | e2 |
| `tests/requests.rs` | s2 | | | d3 | |
| `web/src/styles/export.css` | | | f2 | f3 | |
| `web/src/completion.ts` | s2 (listed lines) | | f2 | | |
| `web/src/demo/{server.ts,handlers/export.ts}` | s2 (listed lines) | | f1b | | |
| `web/test/bulk.test.ts` | s2 (listed lines) | | | f3 | |
| `web/contract/contract.test.ts` | | | | f3 (one line), then j in wave 6 | |

**Beside phase 2z.** Phase 2z (stages, spec section 8b) is built at the same time. Its two seams packages start from a `main` that has s2 of this phase (see "The order with phase 2z"). So s2 makes every edit that this phase needs in a file of types, numbers or stored state, and no later package touches `cond`, `limits.rs`, `error.rs`, `src/protocol/`, `src/saved_sessions/`, `files.ts`, `savestate.ts`, a `limits.ts` or core `Cargo.toml` (s2 puts both `[[bench]]` in, with stubs, so d1 and b need not). These files are left. The seams of 2z change them before the 2y package named here starts; after that no package of 2z does, but for the last row. The plan of 2z has the same table from its side, with what its seams leave in each file:

| File | 2y | What 2y changes there | What stages may change |
|---|---|---|---|
| core `src/pass.rs`, `src/pass/` | d1 | One question, `Filtered::tested`, and its test; no line of `Job::run` | The test of a chain, if it is not a `RecordTest` alone |
| `src/session/filter.rs` | d3 | An open filter keeps the name, the test and the revision of its pass, for `Taken` | `CompiledFilter::new(files, work, chain, list)` takes a `Chain` in place of a text: `Chain::of(text, Vec::new())?` is a filter alone |
| `src/session/requests.rs` | d2, d3 | `prefs`; two lines in the table of requests, two in the list of those that can be stopped | `open_view` with `within` |
| `src/session/saved.rs`, `src/session/switch.rs`, `src/server.rs` | d2 | The history of queries: `change_history`, and the starred ones for a new session | `show`, which takes over the places |
| `src/session/{analyze,export}.rs`, `src/files/profiles.rs`, `src/server/{work,testing}.rs` | d3 | The three requests; `final_profile`; a slot for typed queries | Nothing known |
| `web/src/session.ts` | f2 | The calls of `SessionAdditions`, beside those that are there | `#open`, `setFilter`, and what a place shows |
| `web/src/demo/server.ts`, `web/src/demo/sessions.ts`, `web/src/demo/handlers/prefs.ts` | f1b | `queries` in the settings and in a session | `within` in `handlers/view.ts`, the trees of a session; `demo/stages.ts` and `demo/handlers/stages.ts` belong to 2z alone |
| `web/src/completion.ts` | f2 | It takes a `textarea` too; nothing changes for the filter bar | Nothing known |
| `web/index.html`, `web/demo.html`, `web/test/layout.test.ts`, `web/src/help.ts` | f2, f3 | One style sheet, one line for a key. `web/src/layout.ts` is not touched | The chain, the panel, new keys |
| `web/src/bulk.ts` | f3 | The whole dialog | A line `In <chain>` before `Where <filter>`: see the table in f3 |
| `web/contract/`, `web/e2e/`, `README.md`, UI reference | j; s1 for section 19 | New files; `keys.spec.ts` for `Ctrl Enter`; the README | 2z has spec files of its own, also for its keys. The README, and the numbers of sections in the UI reference, are merged one after the other |

`filterbar.ts`, `sidebar.ts`, `statusbar.ts` and `suggestbar.ts` are not touched by 2y. When two packages of the two phases meet in one file, the one that is merged second takes `main` into its branch before its review; the coordinator says so in the brief.

`$` is the records of the view on the screen. With stages that is the view of the stage, and it reaches `export` as a view with a filter like any other: there is nothing to build for it here. d3 and f3 only never ask for the *text* of the filter bar to know whether a view is filtered: they ask for the filter of the view.

**Between two waves**

- **For the coordinator, in wave 1:** s1 and s3 both add `web/test/queries/engine.ts`. Before the second of the two is merged, compare `git rev-parse <branch>:web/test/queries/engine.ts` of both branches: the two must be equal. A fix to this file goes into both.
- The coordinator merges the pull requests of a wave with a merge commit, each after its review.
- The owner wants no test runs on GitHub: the workflows are off. So after the last merge of a wave the coordinator, or a session that it starts for this, runs all checks of "Global Constraints" on `main`, once, and the next wave waits for the result.
- If a check fails, the fault lies between two packages. The coordinator starts a repair session with a branch of its own, `claude/p2y-repair-<n>`, and the next wave waits for it.
- Until d3 is merged the program answers `query.analyze`, `export.preview`, and an `export` with a field of this phase with `internal`, "This version of bigjson cannot do this yet." The page can have the new dialog before that. No release is made from `main` in between.

## Rules for every package

**Start.** You start from `main`, at the commit that your brief names, on the branch of the map. You push only that branch. You never merge or rebase another session's branch into yours. If something that you need is not on `main`, stop and report it.

**First step, the same for all.**

- [ ] Write `docs/superpowers/plans/2026-12-25-bigjson-phase-2y-<id>-<short name>.md`, with `<id>-<short name>` as in the branch name, for example `2026-12-25-bigjson-phase-2y-a1-parser.md`. It holds your tasks in order, each with its tests by name, input and expected result, and the files it touches. It holds no production code.
- [ ] Add your answers to the points under "Decisions left to the package".
- [ ] Commit it: `docs: add the task list of package <id>`.
- [ ] Work through it test-first: write the test, see it fail, write the code, see it pass, commit.

**Commits and pushes.** The brief of your session says how the identity of the author and committer is set. You never change it otherwise, and you change no other git setting. You push **once, at the end**, after all your local checks have passed. You start no workflow.

**Tests.** A test named in this plan exists under exactly that name. You may add tests. If you think that a given test is wrong, stop and report it.

- **Tests decide by state, not by time.** A test never sleeps and then judges. It waits for the event, the answer or the state it needs, with a long limit, and then looks at what it got. Where a time matters, the module takes a clock or an interval from its caller, and the test turns it.
- **Every test must be able to fail.** See it fail before the code is there. A test of a rule that the code already keeps is tried once with the rule broken by hand; say so in your report.
- **A test with threads or servers fails, it never hangs.** Every wait has a limit (`PATIENCE` in `crates/bigjson/tests/support/` and in `crates/bigjson-core/tests/pass_support/`, 20 seconds), after which the test ends with a message that says what it waited for.
- To hold a thread at a certain point, a test uses a gate: `testing::{Gate, PassGate}` in the server, a `ReadAt` or a `Maker` of its own that blocks in the core, `DemoOptions` in the page. It opens the gate also when it fails.
- A test of a speed is a benchmark and not a test: `cargo bench`, run by hand, its table in the report.
- A test of `crates/bigjson` writes the files that it needs itself, into a temporary folder, and gives the server folders of its own (`Folders::under`). It never runs `cargo xtask gen`.
- **Nobody changes the cases or the generated outputs to make a test pass.** If a case is wrong, stop and report it: the other implementation has it too.

**Threads.** A thread that reads, analyses or runs a query has a stack of `cond::STACK_BYTES`.

**Locks.** No file is read or written, and no `Maker`, `RecordTest`, `News` or `ReadAt` is called, while a lock of the passes, of the hub or of the ordered writer is held.

**Untrusted.** The content of a file, its names included, is untrusted: in the page only as text nodes, in a table behind the guard, in the terminal only through `printable` of `src/server/program.rs`. `--verbose` never logs a query, a filter or an output.

**Done.** Before the push, run the checks of "Global Constraints" for what you touched. Your report says: what was built, every decision, what could not be checked, what you found in a file of another package, and the measured numbers if your section asks for them, with the machine.

**You must not:** open a pull request, push to `main` or to another branch, merge, tag, release or publish; start a workflow; change a git setting, except the identity as your brief says; change anything in `docs/superpowers/specs/` (except s1, as its section says) or `design/`; edit a file under `web/src/protocol/` by hand; change a file that another package owns, unless your section says so; add a crate or an npm package. If a type of the protocol or a signature under "Seams" must change, stop and report it: several packages build on it.

## The language

This part is the content of the Queries reference. Package s1 writes it out there, with examples, in the form of the Conditions reference; nothing in it is s1's to change. Where 11a is silent, the rule was decided here: see "Decided in the plan".

**How the two implementations stay equal.** The program (packages a1, a2, b, c) and the demo server (f1a, f1b) both read the cases file and must pass every case, error messages and positions included. A case that a JavaScript engine must agree with is marked `js`, and Node runs it too. The generated outputs are made by Node alone; both implementations must give them, byte for byte.

### L1. Text

- A query is UTF-8 text of at most 256 KiB. Positions count UTF-16 units from 0, as in Conditions. For the user a place is a line and a column, both from 1; a line ends with `\n`, and the `\r` before it belongs to the line. Every message is shown as `MESSAGE (line 2, column 14)`, in the page and in the terminal, also for a text of one line. **D1.**
- White space is that of Conditions (`\s` of JavaScript). It separates tokens and means nothing else; a line break too.
- Comments: `// …` to the end of the line, and `/* … */`. **D2.**
- The longest symbol wins. `/` divides when the token before it ends a value (a name, a literal, `)`, `]`, `}`), and otherwise starts a regular expression, as in the Conditions reference, 14.1.

| Token | Form |
|---|---|
| word | `[\p{L}_$][\p{L}\p{N}_$]*` after a `.` or as a name in `{…}`; elsewhere without `$` |
| `$` | the start of the query, once |
| `$` name | `$line`, `$key`, `$bytes` |
| number | `(0\|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?`. The minus is an operator. No `01`, `.5`, `5.`, `0x10`, `1_000`, `10n`. One that is too large for a double is an error |
| text | `"…"` or `'…'` without a line break inside; escapes `\n \r \t \b \f \v \0 \\ \' \" \` \/ \$ \xHH \uHHHH \u{H…}`. Any other escape is an error, unlike JavaScript. Half a surrogate pair is U+FFFD |
| template | `` `…${x}…` ``, the same escapes, line breaks allowed (`\r\n` counts as `\n`), templates inside `${…}` allowed |
| regular expression | `/pattern/flags`, by the Conditions reference, 14.5 |
| symbols | `. ?. ( ) [ ] { } , : ? ?? => ... + - * / % ! == != === !== < <= > >= && \|\|` |
| symbols that fit nowhere | `; = += -= *= /= %= ** ++ -- & \| ^ ~ << >>`. They are tokens, and the reader of the grammar refuses them |

A `.` with a digit behind it is a `.` when the token before it ends a value, and else the start of a wrong number: `r.items.0` is `r.items`, `.`, `0`, and `.5` alone is an error. `?.` is always one symbol.

**Colours.** The kind of a token follows from the tokens around it alone, also in a text that cannot be read. The first row that fits counts:

| Token | Kind in the protocol |
|---|---|
| what cannot be read | `error` |
| a comment | `comment` |
| `.` and `?.` | `dot` |
| a word behind `.` or `?.` | `func` when the next token is `(`, else `field` |
| a word whose innermost open bracket is `{`, that stands behind that `{` or a `,`, and before a `:` | `field` |
| `$`, `$line` and every other word that begins with `$` | `meta` |
| `true`, `false` · `null`, `undefined` | `bool` · `null` |
| `in`, `typeof`, `instanceof` and the words of statements in L10 | `keyword` |
| `is Number String JSON Object Array Math` | `func` |
| any other word | `name` |
| a number · a text · a pattern with its flags | `number` · `string` · `regex` |
| each run of characters of a template, with its backquotes | `string` |
| `${` and the `}` that ends it, `( ) [ ] { } , : ;` | `punct` |
| every other symbol | `op` |

### L2. Grammar

```ebnf
query      = "$" , { "." , STEP , "(" , arrow , [ "," ] , ")" } ;
STEP       = "filter" | "map" | "flatMap" ;
arrow      = ( NAME | "(" , NAME , { "," , NAME } , ")" ) , "=>" , value ;

value      = else , [ "?" , value , ":" , value ] ;
else       = or , { "??" , or } ;
or         = and , { "||" , and } ;
and        = equality , { "&&" , equality } ;
equality   = relation , [ ( "==" | "===" | "!=" | "!==" ) , relation ] ;
relation   = sum , [ ( "<" | "<=" | ">" | ">=" | "in" ) , sum ] ;
sum        = product , { ( "+" | "-" ) , product } ;
product    = unary , { ( "*" | "/" | "%" ) , unary } ;
unary      = ( "!" | "-" ) , unary | postfix ;
postfix    = primary , { access } ;
access     = ( "." | "?." ) , WORD
           | [ "?." ] , "[" , value , "]"
           | ( "." | "?." ) , METHOD , "(" , [ argument , { "," , argument } , [ "," ] ] , ")" ;
argument   = value | arrow ;

primary    = NUMBER | TEXT | "true" | "false" | "null" | "undefined"
           | NAME | "$line" | "$key" | "$bytes"
           | list | object | template | call
           | REGEX , "." , "test" , "(" , value , ")"
           | "(" , value , ")" ;
list       = "[" , [ item , { "," , item } , [ "," ] ] , "]" ;
item       = value | "..." , value ;
object     = "{" , [ member , { "," , member } , [ "," ] ] , "}" ;
member     = ( WORD | TEXT ) , ":" , value        (* {a: x, "odd name": x} *)
           | NAME                                 (* {a} is {a: a} *)
           | "..." , value ;
template   = "`" , { CHARACTERS | "${" , value , "}" } , "`" ;
call       = FUNCTION , "(" , [ value , { "," , value } , [ "," ] ] , ")" ;
```

Rules that the grammar does not show:

- **Names.** The function of a step takes exactly one name. That of `map filter flatMap some every find` takes one or two: the item, and its position from 0. That of `reduce` takes two or three: the result so far, the item, its position. A name holds inside its arrow only; an inner one hides an outer one of the same name. **D3.** These words cannot be names: `true false null undefined in is Number String JSON Object Array Math`, and the words of statements in L10.
- **An arrow stands only** as the function of a step, as the first argument of `map filter flatMap some every find`, and as that of `reduce`. A `{` directly behind `=>` is an error that tells to write `({ … })`.
- **`??` beside `&&` or `||`** needs parentheses, as in JavaScript.
- **Comparisons** of one level cannot be chained: `a < b < c` and `a == b == c` are errors. `a < b == c` is allowed.
- **A regular expression** stands only before `.test(…)`.
- **No names in `[ ]` in an object** (`{[x]: 1}`): `Object.fromEntries` makes such objects. No destructuring, no default values, no spread in a call. **D4.**
- At most 200 levels of nesting, counted so: one level for each `( )` around a value, `[ ]` of a list or an access, `{ }`, `${ }`, `!`, unary `-`, and `? :`; and one for a call of a function, a method or a step, with its brackets, its arguments and its arrow together. The step itself is the first level. The token that goes too deep is the opening bracket, the `!`, the `-` or the `?`. A chain is no nesting, however long it is: `a + a + a`, `a && b && c`, `a ?? b ?? c`, `r.a.b.c`, `x.trim().trim()`, and steps behind each other. At most 16 regular expressions. **D5.**

### L3. Values

| Kind | Notes |
|---|---|
| not there | `undefined`. It is a value like the others: it can be compared, stand in a list and in an object, and be handed on |
| `null`, `true`, `false` | |
| number | see L4 |
| text | A row of characters. A character is a Unicode code point, everywhere: `length`, positions, `slice`, `split("")`, `padStart`. **D6** |
| list | |
| object | Members in their order, each name once |

- **A value of the record that is only handed on stays as it is written**: digits, escapes, the order of members, a name that occurs twice. White space outside of texts is left out. **Half a surrogate pair** in a text of the record (`"\ud800"`) is handed on as it is written; whatever looks inside the text (a method, an operator, a cell, a name, a template) finds U+FFFD there, as in Conditions. Being handed on means: through names, members, items, `?? && || ? :`, a list or an object around it, `...`, what a function of `map`, `flatMap` or `reduce` gives, `find`, `at`, `slice` of a list, `filter`, `concat`, `Object.values`, `Object.entries`, `Object.fromEntries`, `JSON.parse`, `Number` of a number, and a cell or a line of the output. **The JSON of such a value** in `JSON.stringify`, `String`, a template, `join` and a cell is the same bytes: `JSON.stringify(r)` keeps `1.0`, `"\u0041"` and a doubled name. Only what is made is written anew: a calculated number, a made text, a name in a made object.
- **A name that occurs twice** in an object of the file: `r.a` gives the last one. `Object.keys`, `values`, `entries` and `...r` have each name once, at its first place, with its last value, as `JSON.parse` of JavaScript does.
- **A made object** keeps the order in which its names came. A later member with the same name takes the place of the earlier one. A member whose value is not there is a member: `"a" in {a: undefined}` is true, `Object.keys` lists it, and only the output leaves it out.
- `...x` in an object adds the members of an object, and nothing for any other value. In a list it adds the items of a list, and nothing for any other value. **D7.**

### L4. Numbers

- As the Conditions reference, 14.3: a number without fractional part from −2^63 to 2^64 − 1 is an exact integer, any other one an IEEE double. The decision is made on the digits: `1.0` and `1e2` are integers.
- `+ - * / %` and unary `-` take numbers, `+` also two texts, which it joins. With any other pair the result is not there: `1 + "a"`, `r.none + 1`, `null + 1`, `true + 1`.
- **Overflow and rounding:** when both sides are exact integers and the exact result is one too, that is the result. In every other case both sides become doubles and so does the result; a calculated double without fractional part in the range is an exact integer again. So `9223372036854775807 + 1` is `9223372036854775808` exactly, and `18446744073709551615 + 1` is `18446744073709552000`. Nothing wraps around.
- A division or a remainder by zero, and a result that is infinite or no number, is not there. There is no `NaN`, no `Infinity` and no `-0`. A number of the file that is too large for a double, such as `1e400`, is handed on as written and compared as infinite; a calculation or a function of L8 whose result would be infinite gives not there: `Number("1e400")`, `Math.floor(r.a)`, `Math.max(r.a, 1)`, while `Math.min(r.a, 1)` is 1.
- `%` has the sign of the left side.
- **How a calculated number is written:** as `JSON.stringify` of JavaScript does, but an exact integer with all its digits. A number in the text of the query counts as calculated: `1.0` there is written `1`. `Number::{written, calculate, to_json}` of `cond` do all this already.

### L5. Comparing, choosing

| Operator | Result |
|---|---|
| `==`, `===` | the same. True when both are of the same kind and have the same value: numbers as the Conditions reference, 14.3 (`1 == 1.0`; two exact integers exactly, any other pair as doubles, so `1e400 == 1e500` is true), texts character by character, lists item by item, objects by names and values in any order. `undefined == undefined` and `null == null` are true, `null == undefined` is false. Never an error, never a conversion. **D8** |
| `!=`, `!==` | the opposite |
| `< <= > >=` | two numbers in the same way; two texts by code points, a prefix first. Any other pair: `false` |
| `"k" in o` | whether the object `o` has the member. `false` when `o` is no object or the left side is no text |
| `!a` | `true` when `a` is *empty*, otherwise `false` |
| `a && b` | `a` when it is empty, otherwise `b` |
| `a \|\| b` | `b` when `a` is empty, otherwise `a` |
| `c ? a : b` | `b` when `c` is empty, otherwise `a` |
| `a ?? b` | `b` when `a` is not there or `null`, otherwise `a` |

**Empty** are: not there, `null`, `false`, a number that equals `0`, `""`. These five operators do as JavaScript does, so that `r.name || "unknown"` and `!r.deleted` mean what everybody expects. **D9.**

**Only `true` keeps.** `filter`, `some`, `every` and `find` ask their function a question, and only `true` is a yes; a number, a text or a value that is not there is a no, unlike JavaScript. For the step `filter` the owner decided so; the four methods follow. **D10.** `!!r.name` turns a value into `true` or `false`.

Of `&& || ?? ? :` only the side that is needed is worked out.

### L6. Reading members and items

| Form | On an object | On a list | On a text | On anything else |
|---|---|---|---|---|
| `v.name`, `v["name"]` | the member, or not there | `length`; otherwise not there | `length`; otherwise not there | not there |
| `v[i]`, `i` a whole number | not there | the item at `i` from 0; not there outside, also for a negative `i` | the character at `i`, in the same way | not there |
| `v[x]`, `x` any other value | not there | not there | not there | not there |
| `?.` | as `.` | as `.` | as `.` | not there |

`length` of an object is its member of that name. `v["0"]` on a list is not there: nothing is converted.

### L7. Methods

"Not there" is the result for a receiver or an argument of another kind than the table names, unless it says something else. A whole number is one without fractional part. So a position or a length such as `1.5` gives not there, in `at`, `slice` and `padStart`, where JavaScript cuts the fraction. The number of arguments is checked when the query is read.

| Method | On a list | On a text |
|---|---|---|
| `map(f)` | a list with `f` of each item; a result that is not there stays in its place | not there |
| `filter(f)` | the items for which `f` is `true` | not there |
| `flatMap(f)` | as `map`, but the items of a result that is a list are put in one by one, one level deep | not there |
| `some(f)` | whether `f` is `true` for one; `false` for an empty list | not there |
| `every(f)` | whether `f` is `true` for all; `true` for an empty list | not there |
| `find(f)` | the first item for which `f` is `true`, or not there | not there |
| `reduce(f, start)` | `f` of the result so far and each item. Without `start`, the first item is the start, and the first position that `f` gets is 1; with `start` it is 0. An empty list without `start` gives not there | not there |
| `includes(x)` | whether an item equals `x` by `==` | whether the text `x` occurs |
| `at(i)` | the item at `i`; a negative one counts from the end | the character, in the same way |
| `slice(from, to)` | the items from `from` up to `to`, without it. Both may be left out; negative ones count from the end; out of range they are cut | the characters, in the same way |
| `concat(x, …)` | the list, and behind it the items of each argument that is a list, and each other argument itself. Any number of arguments | not there |
| `join(s)` | a text: the items with the text `s` between them, `","` without an argument. A text as it is, a number and a truth value as written, `null` and not there as nothing, a list or an object as its JSON | not there |
| `length` | the number of items | the number of characters |
| `startsWith(x)`, `endsWith(x)` | not there | whether the text begins or ends with the text `x` |
| `toLowerCase()`, `toUpperCase()` | not there | the default Unicode mapping, as `lower` and `upper` in Conditions |
| `trim()` | not there | without the white space of L1 at both ends |
| `split(s)` | not there | a list of the parts between the texts `s`. `""` gives the characters. A text without `s` gives a list with itself; an empty text gives `[""]`, and `[]` for `""` |
| `replaceAll(a, b)` | not there | every `a` replaced by `b`, from the left. `$` in `b` has no meaning, unlike JavaScript. An empty `a` puts `b` before each character and at the end |
| `padStart(n, s)` | not there | filled at the start with `s`, `" "` without it, up to `n` characters. As it is when it is long enough or `s` is empty |

On an object, a number, `true`, `false`, `null` and a value that is not there, every method gives not there. **D11.**

### L8. Functions

| Function | Result |
|---|---|
| `Number(x)` | a number as it is. A text, without white space around it, that has the format `numeric` of Conditions: that number, as calculated. `true` is 1, `false` is 0. Anything else, also `""` and `null`: not there |
| `String(x)` | a text as it is; a number as written; `"true"`, `"false"`, `"null"`; a list or an object as its JSON; not there stays not there |
| `` `…${x}…` `` | each `x` as by `String`. When one of them is not there, the whole text is not there; `${r.a ?? ""}` prevents that. **D12** |
| `Object.keys(o)`, `Object.values(o)`, `Object.entries(o)` | for an object, lists in the order of its members; an entry is `[name, value]`. For anything else, a list too: not there |
| `Object.fromEntries(l)` | the object of a list of entries, each a list that begins with a text. A later name replaces an earlier one. Not there when `l` is no list or one entry is something else |
| `JSON.parse(s)` | the value of a text that is valid JSON; numbers keep their digits. Otherwise not there |
| `JSON.stringify(x)` | compact JSON. In an object a member that is not there is left out, in a list it is `null`, as in JavaScript; the setting of the export plays no part. Not there for a value that is not there. One argument only |
| `Array.isArray(x)` | `true` or `false` |
| `Math.floor ceil round trunc abs` | of one number. `round` goes up at a half: `Math.round(-2.5)` is `-2`. An exact integer stays exact |
| `Math.min`, `Math.max` | of one or more numbers; not there when one is no number. The result is written as a calculated number |
| `is(x, "kind")` | `true` when `x` is of that kind (Conditions reference, 6). The kind is a text in the query, one of `string number integer boolean null array object email uuid date-time date ipv4 url json int numeric empty unique`, in lower case. `false` for a value that is not there. A made list or object is judged as `JSON.stringify` would write it: `is({a: undefined}, "empty")` is `true`, `is([undefined, null], "unique")` is `false` |
| `/re/.test(s)` | whether the pattern is found in the text `s`; `false` for anything else |
| `$line`, `$bytes`, `$key` | as in the Conditions reference, 8 and 14.4, of the record that is being worked on, in every step |

**Signatures**, as the messages write them. `[ ]` marks what may be left out here, and is not in the message.

| | |
|---|---|
| Methods | `map(f)` `filter(f)` `flatMap(f)` `some(f)` `every(f)` `find(f)` `reduce(f, start)`, `[start]` · `includes(x)` · `at(i)` · `slice(from, to)`, `[from] [to]` · `concat(x, …)`, none or more · `join(s)`, `[s]` · `startsWith(x)` `endsWith(x)` · `toLowerCase()` `toUpperCase()` `trim()` · `split(s)` · `replaceAll(a, b)` · `padStart(n, s)`, `[s]` |
| Functions | `Number(x)` `String(x)` · `Object.keys(o)` `Object.values(o)` `Object.entries(o)` `Object.fromEntries(l)` · `JSON.parse(s)` `JSON.stringify(x)` · `Array.isArray(x)` · `Math.floor(n)` `Math.ceil(n)` `Math.round(n)` `Math.trunc(n)` `Math.abs(n)` · `Math.min(n, …)` `Math.max(n, …)`, one or more · `is(x, "kind")` · `/…/.test(s)` |

A method that takes a function and has no argument at all gives `Expected a function such as r => r.id`; every other wrong number gives `"X" is written …`, with `X` as `slice`, `Math.min`, `test`.

### L9. Steps

- `$` gives the records. `.filter(f)` hands on the value for which `f` is `true`, `.map(f)` the result of `f`, `.flatMap(f)` each item of a result that is a list, and any other result itself.
- A value that is not there goes through the steps like any other. Only at the end it matters: under "Leave it out" an output that is not there is no output, otherwise it is the chosen value. **D13.**
- A record that is not one valid JSON value never enters the query; it counts in `skipped`. A record above 64 MiB counts in `failed`, and so does one that breaks a limit of L12: then none of its outputs is written.
- An empty text, a text of white space and comments only, and `$` alone are no query: the export is one of spec section 11, or, for a table, one with the query of L11.

### L10. Errors

One error at a time, in the order of the Conditions reference, 12: the first token that cannot be read; otherwise the first place that does not fit; and after that, for a table, the columns. Tokens that cannot be read are those of the first six rows below, a character that starts no token (`#`, `@`, `\`, a control character), and the seventeenth pattern; every other message comes from the reader of the grammar. Of several literals that are never closed, the leftmost one is the error: in `` `a${r.b` `` without its `}` that is the outer template. "End" is the length of the text without the white space and the comments at its end. `X` is a token as typed.

| Message | When | Span |
|---|---|---|
| `Missing closing quote` · ``Missing closing "`"`` · `Missing closing "/"` · `Missing closing "*/"` | | from its start to the end of the text |
| `A text in quotes ends with its line. Write \n, or use backquotes` | a line break in `"…"` | the text up to the line break |
| `This text has an escape that is not known` | | the escape |
| the messages of the Conditions reference, 14.5 | a pattern | the literal |
| `"01" is not a number. Write it as JSON does: 1, 0.5, 1e3` | also `.5`, `0x10`, `1_000`, `10n`: the run of letters, digits, `_` and `.` | the run |
| `"1e400" is too large for a number` | | the number |
| `Unexpected "X"` | a character that starts no token, and a token where none fits and no other message does | it |
| `Expected a query such as $.map(r => r.id)` | the first token is not `$` | it |
| `"X" is no step. The steps are filter, map and flatMap, and each works on one record by itself` | `$.sort(…)`, `$.reduce(…)`, `$.length` | the word |
| `Expected .filter(…), .map(…) or .flatMap(…)` | something other than a `.` directly behind `$`; something other than a word behind the `.` of a step | the token, or end |
| `Expected a function such as r => r.id` | the argument of a step or of a method that takes a function is none, or there is none | its first token, or the `)` |
| `Write a function here, such as x => Number(x)` | the name of a function alone: `.map(Number)`, `.map(Math.floor)` | the name |
| `A function takes plain names, such as r => r.id` | `() =>`, `({a}) =>`, `([a]) =>`, `(a = 1) =>` | the first token that does not fit |
| `"in" cannot be a name` | a word that L2 keeps, and that is none of a statement, as a name of a function | the word |
| `This function has the name "x" twice` | `(x, x) =>` | the second one |
| `This function takes one name` · `… one or two names: the item and its position` · `… two or three names: the result so far, the item and its position` | too many or too few names | the names |
| `Put ( ) around the object: r => ({ … })` | `{` behind `=>` | the `{` |
| `A function can stand only in map, filter, flatMap, some, every, find and reduce` | an arrow elsewhere | the arrow's names |
| `Expected a value after "X"` | | the token found there, or end |
| `Expected a name after "."` | behind `.` or `?.` of a value, not of a step | the `.` or `?.` |
| `Missing "X"` | a bracket, `:` or `(` that must come | the token found there, or end |
| `Unknown name "X".` + hint | also: with `-` touching it before and a member before that, ` Write r["user-agent"] for a name with a hyphen`, with the actual path, stands in place of the hint | the word |
| `Unknown method "X".` + hint | `x.foo(…)` | the word |
| `Unknown function "X".` + hint | `foo(…)`, `Math.pow(…)`, `Object.assign(…)`: `X` with what stands before the dot | the words |
| `"slice" is written slice(from, to)` | a wrong number of arguments, by the table "Signatures" | the word, with what stands before its dot in a function |
| `"is" needs a type in quotes, such as "string"` · `Unknown type "X".` + hint | | the second argument |
| `A regular expression can stand only in /…/.test(text)` | | the literal |
| `Put ( ) around one of the comparisons` | `a < b < c` | the second operator |
| `Put ( ) around "??" or around "X"` | `a ?? b \|\| c` | the second operator |
| `Nothing can be set in a query. Use == to compare` | `=`, `+=`, `++` and the like | the operator |
| `"X" is not part of this language: a query has no statements` | `const let var if else for while do return function class switch throw try new delete await async yield` where a value or a name is expected | the word |
| `Use is(x, "string") in place of typeof` | `typeof`, `instanceof` | the word |
| `The names in an object are fixed. Use Object.fromEntries for others` | `{[x]: 1}` | the `[` |
| `Unknown field "$foo". Use $line, $key, $bytes` | also `$valid`, `$raw` | the word |
| `"$" stands only at the start. Inside a function use its name, such as r` | | the `$` |
| `"$line" needs a name here, such as {line: $line}` | `{$line}`, `{$key}`, `{$bytes}`; the name in the example is that of the word without its `$` | the word |
| `This query is nested too deeply` | | the token that goes too deep |
| `This query has more than 16 regular expressions` | | the one that is too many |
| `Unexpected "X" after the end of the query` | anything but a `.` behind the `)` of a step: `$.map(…);`, `$.map(…))`, `$.map(…) foo` | it |
| `This query is too long` | above 256 KiB; the text is not read | none |
| `A table needs a query that ends in {…} with fixed names.` | L11 | the name of the step that decides by L11, or of the last step when there are only `filter` steps |
| `Two columns have the name "X"` | L11 | the name of the step that decides |

The hint is that of the Conditions reference, 12.3. The known words, in this order: for names the names that hold there, the inner ones first; for methods those of L7 in the order of its table; for functions `Number String Object.keys Object.values Object.entries Object.fromEntries JSON.parse JSON.stringify Array.isArray Math.floor Math.ceil Math.round Math.trunc Math.abs Math.min Math.max is`; for types the list in L8. Case counts for all of them, but the distance is taken in lower case.

### L11. Tables

**Which columns.** The text tells them by this rule, and by nothing else:

1. The steps are looked at from the end. `filter` steps are passed over: they hand on what they get. The last other step decides. Without one there are no columns.
2. For `map(f)`: the body of `f` must be a *fixed object*. For `flatMap(f)`: a fixed object or a *fixed list*.
3. A fixed object is `{…}`, with any parentheses around it, that has at least one member. Its members give the columns in their order. A member whose value is itself a fixed object gives the columns of that one, each with the name in front: `who.id`. Any other member gives one column. `...x` is allowed only when `x` is a fixed object; its columns come at that place. A name that comes twice keeps its first place and takes its last value, as the object does.
4. A fixed list is `[…]` with at least one item, or one of `l.map(f)` and `l.flatMap(f)` with a fixed object, or for `flatMap` also a fixed list, as the body of `f`; and `l.filter(f)` and `l.slice(…)` of a fixed list. Where several objects stand side by side in `[…]`, all of them must give the same columns in the same order.
5. Two columns that would have the same name, such as `{"a.b": 1, a: {b: 2}}`, are an error.

`c ? {…} : {…}` and `x ?? {…}` give no columns: the choice belongs inside the object. **D14.**

**Cells.**

| Value | Cell |
|---|---|
| a text | the text as it is, after the guard |
| a number | as written in the file, or as calculated |
| `true`, `false` | that word |
| `null` | empty. **D15** |
| not there | under "Leave it out" and under "Write `null`" empty; under "Write this value" that value, by this table |
| a list, an object | its JSON, as in a JSONL output: the setting for missing values holds inside |
| a whole output that is not there | "Leave it out": no row. Otherwise a row in which every cell is that of a value that is not there |

- **Guard.** When it is on, a text cell that begins with `=`, `+`, `-` or `@` gets a `'` in front. It holds for CSV and TSV, and for the names in the first line. Numbers are never changed, so `-5` stays. The text of "Write this value" is never changed either: the user has typed it, and a `"-"` there must not become `'-` in every empty cell. **D16.**
- **CSV.** UTF-8. Cells are separated by `,`, and every line, also the last one, ends with `\r\n`. A cell that holds `,`, `"`, `\r` or `\n` stands in `"…"`, with each `"` doubled. Nothing else is quoted, with one exception: when the table has one column, an empty cell is written `""`, because readers pass over an empty line. **D17.**
- **TSV.** Cells are separated by a tab, and every line ends with `\n`. In a cell `\` becomes `\\`, a tab `\t`, a line feed `\n`, a carriage return `\r`, as two characters each. Nothing is quoted. In a table with one column an empty cell is an empty line, and stays one: this format has no sign for it.
- **The mark for Excel** is the three bytes `EF BB BF` before the first line, for both.
- A table without a row is its line of names.

**Without a query.** The table gets the query that is made from the field profile: `$.map(r => ({a: r.a, b: r.b}))`, with every field of the record itself, in the order of the profile, and none that lies inside another one. A name that is no word is written `"user-agent": r["user-agent"]`. The query stands on one line up to three fields, and otherwise has one field on each line, indented by two blanks. Because the profile is a sample, a field that only few records have can be missing; the page and the command line say so when the sample does not hold every record. When the profile knows no field: `The fields of these records are not known. Write a query that ends in {…} with fixed names.` With more than 1,000: `These records have more than 1,000 fields. Write a query with those that you want.` When the query would be longer than `QUERY_MAX_BYTES`, because the names are long: `The names of these fields are too long for one query. Write a query with those that you want.` All three have the code `query` and no span. **D18.**

### L12. JSONL, JSON and the limits

- **Whole records.** The analysis says `whole` when the record itself stands in one of these places: behind `...`; on a side of a calculation or a comparison, `in` included; before `[x]` when `x` is no text and no number of the query; before a method; as an argument of a function, of a method or of `test`; in `${…}`. The record itself is the name of the function of a step, as long as all steps before it are `filter`. In every other place it is `false`: `r => r`, `{all: r}`, `r.a`, `r ?? 1`, `!r`. A record that is put into a list or an object first is not followed.

- **JSONL:** each output compact, and `\n`. **JSON:** `[`, `\n`, the outputs with `,\n` between them, `\n]\n`; without an output `[]\n`. That is the form of today's export.
- A made text is written with the escapes `\" \\ \b \f \n \r \t` and `\u00XX` in lower case for the other control characters, as `JSON.stringify` does. Everything else stands as UTF-8.
- **What is not there** inside an output, at any depth of a made list or object:

| Setting | A member of an object | An item of a list | A cell |
|---|---|---|---|
| Leave it out | is not written | `null`, so that the places stay | empty |
| Write `null` | `null` | `null` | empty |
| Write this value | the value | the value | the value |

The value is written compact, with its own digits. A whole output that is not there: L9, and "Cells" in L11.

| Constant (`limits.rs`) | Value | Beyond it |
|---|---|---|
| `QUERY_MAX_BYTES` | 256 KiB | error: too long |
| `QUERY_MAX_DEPTH` | 200 | error: nested too deeply |
| `QUERY_PATTERNS_MAX` | 16 | error |
| `QUERY_MAX_STEPS` | 10,000,000 for each record | the record counts in `failed` |
| `QUERY_OUTPUT_MAX_BYTES` | 64 MiB for all outputs of a record, as they are written, without line ends and `,` between them | the same |
| `QUERY_VALUE_MAX_DEPTH` | 1,000 levels of made lists and objects around each other | the same |
| `QUERY_FIELDS_MAX` | 1,000 fields in a query from the profile | refused |
| `PREVIEW_RECORDS_MAX`, `PREVIEW_OUTPUTS_MAX`, `PREVIEW_TEXT_MAX_BYTES` | 1,000 records, 20 outputs, 64 KiB | the preview ends there |

**What a step of work is. D19.** One for each part of the query that is worked out, each time it is: a literal, a name, an access, an operator, a call, a list, an object. One for each item or member that a method, a function, `...`, `==` or `in` goes over. One for each KiB begun of a text or of JSON that is read through: decoding, comparing, searching, changing the case. One for each 32 bytes begun of a text that is made. A search with a regular expression counts by the units of `Watch` in `src/cond/watch.rs`; the demo counts one for each KiB. The two implementations need not agree on the exact number, so no case comes closer to the limit than a factor of 3.

So the values of one record take less than about 1 GiB in the worst case that a query can be written for, and about the size of the record in any usual one. Many threads must not do that at the same time: a record that has made more than 64 MiB of texts, lists and objects, counted together, goes on only when no other one is beyond that. So the worst case stays at about 1 GiB, and 64 MiB more for each thread. **D30.** The demo runs one record at a time.

### L13. Where it differs from JavaScript

The reference gets this as one numbered table; the cases show each row at least once with `js: false`, and the generator of L15 avoids every row.

| About | Here | In JavaScript |
|---|---|---|
| `filter`, `some`, `every`, `find` | only `true` is a yes | whatever is not empty |
| `==`, `includes`, `!=` | never convert; lists and objects by content | convert; the same object only |
| `<` and the like between different kinds | `false` | convert |
| A calculation without a result, `1 + "a"`, `1 / 0` | not there, and so left out | `NaN`, `"1a"`, `Infinity`; in JSON `null` |
| Whole numbers above 2^53 | exact | rounded |
| A character; the order of texts; `length`, `slice`, `split("")`, `[...]` of `😀` | code points | UTF-16 units |
| `v["0"]` on a list, `v[0]` on an object | not there | converted |
| `0 in [5]`, `"length" in "ab"` | `false`: `in` asks objects only | `true`; an error |
| Names in an object that look like numbers | keep their place | come first |
| `{__proto__: x}`, and `r.__proto__` | a member like any other | sets, and gives, the prototype |
| `r.constructor`, `r.toString`, `"toString" in r` | the member of the record, or not there, `false` | what every object has |
| A method on the wrong kind of value; `v.name` of `null` | not there | an error, or converted |
| An argument of the wrong kind: `Math.floor("5")`, `"a1".includes(1)`, `[1].join(0)` | not there; for `includes` of a list, `false` | converted |
| `at(1.5)`, `slice(0, 1.5)`, `padStart(5.5)` | not there | the fraction is cut |
| `Object.keys`, `values`, `entries` of a text or a list | not there | those of its characters or items |
| `[..."ab"]`; `...` of a value that is no list | adds nothing | the characters; an error |
| `Number("")`, `Number(null)`, `Number("0x10")` | not there | 0, 0, 16 |
| `String` of a list or an object, and `join` of them | JSON | `1,2` and `[object Object]` |
| `String(undefined)`; a template with a value that is not there | not there | `undefined` in the text |
| `JSON.parse` of a text that is no JSON | not there | an error |
| `JSON.stringify` and the output of what was read | digits, escapes and doubled names stay | written anew |
| Half a surrogate pair | U+FFFD as soon as somebody looks inside | stays |
| `$` in `replaceAll` | has no meaning | `$&` and others |
| `reduce` of an empty list without `start` | not there | an error |
| Escapes in texts | an unknown one is an error | the character itself |
| Regular expressions | Conditions reference, 14.5 | its own syntax |

### L14. The cases file

An array of cases, one on each line, as for Conditions. A field that is not needed is left out.

| Field | Meaning |
|---|---|
| `query` | the text |
| `records` | raw texts, valid JSON or not: records 1, 2, … of a list, so `$key` is not there |
| `format`, `missing`, `guard`, `excel` | as in the request `export`; `jsonl` and the defaults when absent |
| `expect` | the bytes of the whole export, as text |
| `skipped`, `failed` | the numbers; 0 when absent |
| `error` | in place of `expect`: `{"message", "start", "end"}`, without the two numbers when the error is about no place |
| `columns` | the names of the columns, when the case is about them |
| `note` | what the case shows |
| `js` | `true`: Node gives the same |

```json
{"query": "$.map(r => r.a)", "records": ["{\"a\":1.0}", "{\"b\":2}", "{\"a\":null}"], "expect": "1.0\nnull\n", "note": "digits stay; not there gives no output", "js": false}
{"query": "$.map(r => r.name || \"unknown\")", "records": ["{\"name\":\"Ann\"}", "{\"name\":\"\"}", "{}"], "expect": "\"Ann\"\n\"unknown\"\n\"unknown\"\n", "note": "|| as in JavaScript", "js": true}
{"query": "$.filter(r => r.n).map(r => r.n)", "records": ["{\"n\":1}", "{\"n\":true}"], "expect": "true\n", "note": "only true keeps", "js": false}
{"query": "$.map(r => ({a: r.a, b: {c: r.c}}))", "records": ["{\"a\":\"=1+1\",\"c\":\"x,\\\"y\\\"\"}", "{\"a\":-5}"], "format": "csv", "expect": "a,b.c\r\n'=1+1,\"x,\"\"y\"\"\"\r\n-5,\r\n", "columns": ["a", "b.c"], "note": "guard, quotes, an empty cell", "js": false}
{"query": "$.map(r => r.a", "records": [], "error": {"message": "Missing \")\"", "start": 14, "end": 14}, "note": "the end of the text", "js": false}
```

A case whose `query` is no query (`$`, blank, a comment only) is an export without one: whoever runs the cases asks `is_all` first and takes that way.

A case with `js: true` has the format `jsonl`, the setting `omit`, no `$line`, `$key`, `$bytes` and no `is`. Node runs it by `vm.runInNewContext('(' + query + '\n)', {$: records})` with the parsed records as an array, and writes each result with `JSON.stringify`, leaving out `undefined`. 52 examples of L3 to L9 were run through Node 22 in this way when the plan was written; the rules follow what they gave.

### L15. The generated outputs

`crates/bigjson-core/tests/queries/generated.json` is made by `web/test/queries/generate.ts`: `{"records": […], "cases": [{"query", "expect"}, …]}`, one record and one case on each line. All queries run over all records.

- A fixed seed. 40 records with fields of known types: whole numbers, fractions, texts with escapes and characters outside ASCII but none outside the first plane, truth values, `null`, lists of numbers, of texts and of objects, nested objects, and three fields that are only sometimes there.
- 400 queries: 40 written by hand, of the kind that a user writes, and 360 made at random from the grammar with one to three steps and up to four levels, typed, so that every operator, method and function of L5 to L8 stands in at least five of them, except `is`, `$line`, `$key` and `$bytes`, which an engine does not know.
- The generator avoids each row of L13: `==` and `includes` get numbers, texts, truth values and `null` of the same kind and never a list or an object, `in` gets objects and names that no object has by itself, arguments have the kind that L7 and L8 name, positions are whole; numbers stay below 2^53 and every calculation has a result, a field that can be missing is read with `?.` or `??`, functions that decide give `true` or `false`, names in objects never look like numbers. A query for which Node throws is made again.
- `web/test/query-generated.test.ts` makes the file anew and compares it, so it cannot be changed by hand.

## Seams

These are the interfaces between packages. Names, signatures and meanings are binding. Bodies, private fields and further private items are up to the package. If a signature cannot work, stop and report it.

All of them were compiled on 2026-12-25 against the start commit of this plan (`f740167`), and again after the review of this plan: the Rust ones with `todo!()` bodies under `cargo check --workspace`, the TypeScript ones with `tsc` and the strict options of `web/tsconfig.json`. The command line and the messages were also read and written once. A type written `{ /* private */ }` has fields of its package's choice.

### Limits (`limits.rs`, written by s2)

```rust
/// Longest text of a query (Queries reference, "Limits").
pub const QUERY_MAX_BYTES: u64 = 256 * KIB;
/// Deepest nesting of a query (Queries reference, "Limits").
pub const QUERY_MAX_DEPTH: usize = 200;
/// Most regular expressions in a query. Each can need 10 MiB (Queries reference,
/// "Limits").
pub const QUERY_PATTERNS_MAX: usize = 16;
/// Most steps of work on one record (spec section 11a; Queries reference, "Limits").
pub const QUERY_MAX_STEPS: u64 = 10_000_000;
/// Most bytes that the outputs of one record take, as they are written (spec section
/// 11a).
pub const QUERY_OUTPUT_MAX_BYTES: u64 = 64 * MIB;
/// Deepest nesting of a value that a query makes (Queries reference, "Limits").
pub const QUERY_VALUE_MAX_DEPTH: usize = 1_000;
/// Most fields in a query that is made from the field profile.
pub const QUERY_FIELDS_MAX: usize = 1_000;
/// Records of a view that a preview looks at (spec section 11a, "Protocol").
pub const PREVIEW_RECORDS_MAX: u64 = 1_000;
/// Outputs that a preview shows.
pub const PREVIEW_OUTPUTS_MAX: u64 = 20;
/// Longest text of a preview.
pub const PREVIEW_TEXT_MAX_BYTES: u64 = 64 * KIB;
/// Queries that the history keeps, starred ones not counted.
pub const QUERY_HISTORY_MAX: usize = FILTER_HISTORY_MAX;
```

No `as` in a number that the page mirrors: `web/test/limits.test.ts` reads this file as text and knows only numbers, names and `*`.

### Core: errors (`error.rs`, written by s2)

`ErrorCode::Query` (`query`), after `Regex`. `ErrorCode::ALL` has 18 entries then.

### Core: what `cond` hands out (by s2)

```rust
// cond.rs
pub use number::Number;
pub(crate) use lexer::Arithmetic;
pub(crate) use pattern::Pattern;
pub(crate) use tree::Kind;
pub(crate) use value::Val;
pub(crate) use watch::Watch;

/// These four are the functions of `eval` and `value` with the real modules (`Core`) filled in.
/// `equal` and `order` want values that went through `read`.
pub(crate) fn read<'a>(val: Val<'a>, watch: &Watch<'_>) -> Val<'a>;
pub(crate) fn equal(a: &Val<'_>, b: &Val<'_>, watch: &Watch<'_>) -> bool;
pub(crate) fn order(a: &Val<'_>, b: &Val<'_>, watch: &Watch<'_>) -> Option<Ordering>;
/// Whether a value is of a kind, as `is` tests it.
pub(crate) fn is_of_kind(val: &Val<'_>, kind: Kind, watch: &Watch<'_>) -> bool;
// watch.rs
impl<'c> Watch<'c> {
    /// As `new`, and after so many units it says "stop" for good, as if the signal were set.
    pub(crate) fn limited(cancel: &'c Cancel, units: u64) -> Self;
    /// Whether the units are used up. Tells a limit from a signal.
    pub(crate) fn is_spent(&self) -> bool;
}
```

`Number::{written, to_json}` become `pub`; its other functions, `Pattern::new`, `Search`, `Search::is_match`, and `Val` with its `kind`, become `pub(crate)`. So do `Pattern::search`, `Watch::{new, go_on, scans, cancel}`, `Kind::{ALL, name}`, and for the completion, in `cond/complete.rs`: `type_name(field: &Field) -> &'static str`, `percent(share: f64) -> String`, `quoted(text: &str) -> String`, and the text of a share, which leaves its method and becomes `share_text(share: f64, is_exact: bool) -> String`. `cond.rs` hands these four on. No result of a condition changes. a2 and b then need no edit in `cond`. `TokenKind` gets `Name` and `Comment` before `Error`; `CompletionKind` gets `Method` and `Query` at its end. Nothing in `cond` gives these four.

### Core: queries (`query.rs`; types by s2, bodies as noted)

```rust
/// Why a text is no query. The text of the error is its message, without the place.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct QueryError {
    /// The sentence for the user.
    pub message: String,
    /// What to underline, in UTF-16 units. `None` when the error is about no place.
    pub span: Option<TextSpan>,
}
impl QueryError {
    /// The code for the protocol: `query`.
    pub fn code(&self) -> ErrorCode;
}

/// A query that was read. Several threads can run it at once.
pub struct Query { /* private: the tree, and what b makes of it */ }

/// Reads a query. Needs the stack of `cond::STACK_BYTES`. The caller has looked at
/// `is_all` first: a text without a query is an error here.
pub fn compile(text: &str) -> Result<Query, QueryError>;                       // a1
/// Whether the text says no more than `$`, or nothing: the export is one without a query.
pub fn is_all(text: &str) -> bool;                                             // a1
/// The line and the column of a place in a text, both from 1.
pub fn line_and_column(text: &str, at: usize) -> (usize, usize);               // a1

/// A column of a table: the names that lead to its value in an output.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TableColumn {
    /// At least one.
    pub path: Vec<String>,
}
impl TableColumn {
    /// The name in the first line: the names with a dot between them.
    pub fn name(&self) -> String;                                              // s2
}

impl Query {
    /// The columns that the text tells (Queries reference, "Tables").
    ///
    /// # Errors
    ///
    /// The text tells none, or two with one name.
    pub fn columns(&self) -> Result<Vec<TableColumn>, QueryError>;             // a1
    /// Whether a record is built in memory as a whole, by the rule of the Queries reference,
    /// "Whole records".
    pub fn needs_whole_record(&self) -> bool;                                  // a1
    /// Whether it reads `$line`.
    pub fn needs_number(&self) -> bool;                                        // a1
    /// Runs the query on one record and gives each output to `each`, also one that is
    /// not there.
    ///
    /// # Errors
    ///
    /// Those of `each`, and `Cancelled` soon after `cancel` is set.
    pub fn run(
        &self,
        record: &Candidate<'_>,
        each: &mut dyn FnMut(&Value<'_>) -> Result<(), Error>,
        cancel: &Cancel,
    ) -> Result<Ran, Error>;                                                   // b
}

/// How the run on a record has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    /// To its end.
    Done,
    /// The record is not one valid JSON value. `each` was not called.
    Broken,
    /// It was not read for its size, or a limit was reached. `each` may have been called.
    Failed,
}

/// A value while a query runs.
#[derive(Clone, Debug)]
pub enum Value<'a> {
    /// `undefined`.
    Missing,
    /// `null`.
    Null,
    /// `true` or `false`.
    Boolean(bool),
    /// A number that was calculated, or that the query names.
    Number(Number),
    /// A text that was made, or that the query names.
    Text(Cow<'a, str>),
    /// Any value as JSON has it, handed on as it is written.
    Json(ValueKind, Raw<'a>),
    /// A list that was made.
    List(Rc<Vec<Value<'a>>>),
    /// An object that was made. Each name once, in their order.
    Object(Rc<Vec<(Cow<'a, str>, Value<'a>)>>),
}

/// The bytes of one valid JSON value, without white space around it.
#[derive(Clone, Debug)]
pub enum Raw<'a> {
    /// A part of the record.
    Record(&'a [u8]),
    /// A part of a text that `JSON.parse` has read.
    Parsed(Rc<str>, Span),
}
impl Raw<'_> {
    pub fn bytes(&self) -> &[u8];                                              // s2
}

/// Makes the outputs of a query, in a form. It is a `Maker`.
pub struct Outputs { /* private */ }
impl Outputs {
    /// `form` was made with the columns of this query.
    pub fn new(query: Arc<Query>, form: Form) -> Self;                         // b
}
impl Maker for Outputs { /* … */ }                                             // b

/// What the editor needs to know about a text that is being typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Analysis {
    /// In the order of the text. They do not overlap.
    pub tokens: Vec<Token>,
    /// What `compile` would answer, or `Query::columns` when a table is wanted. `None`
    /// for a text without a query.
    pub error: Option<QueryError>,
    /// Best first.
    pub completions: Vec<Completion>,
    /// The names of the columns. `None` when the text tells none.
    pub columns: Option<Vec<String>>,
    /// As `Query::needs_whole_record`. `false` for a text with an error.
    pub whole: bool,
}
/// Analyses a text for the editor. It never fails. `cursor` as in `cond::analyze`.
pub fn analyze(
    text: &str,
    cursor: usize,
    container: ContainerKind,
    is_table: bool,
    profile: Option<&Profile>,
) -> Analysis;                                                                 // a2
/// The first query for a container, from the fields of its records (Queries reference,
/// "Tables").
///
/// # Errors
///
/// No field is known, there are too many, or the text would be longer than
/// `QUERY_MAX_BYTES`. Without a span.
pub fn from_fields(profile: &Profile) -> Result<String, QueryError>;           // a2
```

`pub use crate::cond::{Completion, CompletionKind, Number, TextSpan, Token, TokenKind}`: the types of the editor are those of `cond`.

| File | Written by | Holds |
|---|---|---|
| `query.rs` | s2, a1, b | the types above, `mod` and `pub use` |
| `query/tree.rs` | s2 whole; a1 may add | the tree |
| `query/lexer.rs`, `query/parser.rs`, `query/columns.rs`, `query/hint.rs` | a1 | |
| `query/run.rs`, `query/value.rs`, `query/outputs.rs` | s2 the types; b | |
| `query/analysis.rs`, `query/analysis/` | a2 | |

### Core: the tree (`query/tree.rs`, written by s2)

a1 makes it, b runs it, a2 looks at it. Places are bytes of the text.

```rust
pub(super) struct Tree {
    pub(super) steps: Vec<Step>,
}
/// `.map(r => …)` behind the `$`.
pub(super) struct Step {
    pub(super) kind: StepKind,
    pub(super) function: Function,
    /// The name of the step in the text.
    pub(super) start: usize,
    pub(super) end: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StepKind { Filter, Map, FlatMap }

/// An arrow function. Its names are the last ones of those that its body sees.
pub(super) struct Function {
    pub(super) names: usize,
    pub(super) body: Box<Node>,
}
pub(super) struct Node {
    pub(super) expr: Expr,
    pub(super) start: usize,
    pub(super) end: usize,
}
pub(super) enum Expr {
    Undefined,
    Null,
    Boolean(bool),
    Number(Number),
    Text(String),
    Template(Vec<Part>),
    List(Vec<Item>),
    Object(Vec<Member>),
    /// `Line`, `Key` or `Bytes`.
    Meta(MetaField),
    /// The place of a name among those that hold here, from the outside: 0 is that of
    /// the step.
    Name(usize),
    /// `r.a[0].trim().b`: a value, and what is done with it from the left. At least one link.
    Chain(Box<Node>, Vec<Link>),
    Not(Box<Node>),
    Negative(Box<Node>),
    /// `a + b - c`, `a * b / c`: from the left. At least one more.
    Calculation(Box<Node>, Vec<(Arithmetic, Node)>),
    Test(Test, Box<[Node; 2]>),
    /// `a && b && c`: at least two, as for the next two.
    And(Vec<Node>),
    Or(Vec<Node>),
    /// `a ?? b ?? c`.
    Else(Vec<Node>),
    /// `c ? a : b`.
    Choice(Box<[Node; 3]>),
    Call(Call, Vec<Node>),
    Is(Box<Node>, Kind),
    Matches(Pattern, Box<Node>),
}
/// One link of a chain.
pub(super) struct Link {
    pub(super) kind: LinkKind,
    /// From its `.`, `?.` or `[`.
    pub(super) start: usize,
    pub(super) end: usize,
}
pub(super) enum LinkKind {
    /// `.a`, `["a"]`.
    Member(String),
    /// `[x]`, also `[0]`.
    At(Node),
    Method(Method, Vec<Node>),
    /// A method that asks a function about each item.
    Each(Each, Function),
    Reduce(Function, Option<Node>),
}
pub(super) enum Part { Text(String), Value(Node) }
pub(super) enum Item { One(Node), Spread(Node) }
pub(super) enum Member { Named(String, Node), Spread(Node) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Test { Equal, NotEqual, Less, LessOrEqual, Greater, GreaterOrEqual, In }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Method {
    At, Concat, EndsWith, Includes, Join, PadStart, ReplaceAll, Slice, Split, StartsWith,
    ToLowerCase, ToUpperCase, Trim,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Each { Every, Filter, Find, FlatMap, Map, Some }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Call {
    Number, String, ArrayIsArray, JsonParse, JsonStringify, ObjectEntries,
    ObjectFromEntries, ObjectKeys, ObjectValues, MathAbs, MathCeil, MathFloor, MathMax,
    MathMin, MathRound, MathTrunc,
}
```

**Chains are flat.** `a + a + a`, `&&`, `||`, `??` and `r.a.b[0].trim()` are lists and not boxes inside boxes, as `And`, `Or` and `Calculation` are in the tree of `cond`: a text of 256 KiB holds more than 100,000 links, and L2 does not count them as levels. Whoever reads, runs, looks at or drops the tree goes over a chain with a loop, and calls itself only for the levels that L2 counts. The same rule holds for the tree of the demo.

`length` is a `LinkKind::Member` with the name `length`; what it means is decided when the value is there. `r[-1]` is `At` with a `Negative`.

### Core: forms (`table.rs`, types by s2, bodies by c)

```rust
/// The formats of an export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format { Jsonl, Json, Csv, Tsv }
impl Format {
    pub fn is_table(self) -> bool;                                             // s2
}

/// What stands for a value that is not there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Missing {
    /// Nothing.
    #[default]
    Omit,
    /// This JSON value, compact. Made by `write` only.
    Write(String),
}
impl Missing {
    /// `None` when the text is not one JSON value.
    pub fn write(json: &str) -> Option<Self>;
}

/// How outputs are written.
#[derive(Clone, Debug)]
pub struct Form { /* private */ }
impl Form {
    /// `columns` is empty for JSONL and JSON, and never for a table.
    pub fn new(format: Format, missing: Missing, columns: Vec<TableColumn>) -> Self;
    /// Whether a text cell that a spreadsheet would run gets a `'`. At first it does.
    pub fn with_guard(self, guard: bool) -> Self;
    /// Whether a table begins with the mark that Excel needs. At first it does not.
    pub fn for_excel(self, excel: bool) -> Self;
    /// What stands around the outputs.
    pub fn frame(&self) -> Frame;
    /// Appends one output with its lead and what ends it, and no more than `most` bytes
    /// besides these two. When the answer is not `Yes`, `out` is as before.
    pub fn write(&self, output: &Value<'_>, out: &mut Vec<u8>, most: usize) -> Written;
}
/// What became of an output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    Yes,
    /// It is not there, and is left out.
    LeftOut,
    TooLarge,
}

/// What stands around the outputs in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Before the first output.
    pub head: Vec<u8>,
    /// Each output begins with it. That of the first one in the file is taken away.
    pub lead: &'static [u8],
    /// After the last output.
    pub tail: &'static [u8],
    /// The whole file when there is no output.
    pub empty: Vec<u8>,
}
/// The JSON text of a value, as `JSON.stringify` of the language gives it. `Ok(None)` for
/// one that is not there, `Err(TooLarge)` as soon as it takes more than `most` bytes.
pub(crate) fn json_text(value: &Value<'_>, most: usize) -> Result<Option<String>, TooLarge>;
pub(crate) struct TooLarge;
```

**Why the writer has a limit.** Made values share their parts: `reduce((a, x) => [a, a], 0)` over 40 items is 40 steps and 40 levels, and its text has 2^40 brackets. So whoever writes a value stops at the limit while it writes, and never measures the text afterwards. The same holds for the demo.

| Format | `head` | `lead` | an output ends with | `tail` | `empty` |
|---|---|---|---|---|---|
| JSONL | | | `\n` | | |
| JSON | `[\n` | `,\n` | | `\n]\n` | `[]\n` |
| CSV | mark, names, `\r\n` | | `\r\n` | | as `head` |
| TSV | mark, names, `\n` | | `\n` | | as `head` |

### Core: outputs in order (`save/ordered.rs`, types by s2, bodies by d1)

```rust
/// Makes the bytes of an export from its records, on several threads at once.
pub trait Maker: Send + Sync {
    /// Whether it must know the number of a record.
    fn needs_number(&self) -> bool;
    /// Appends the outputs of one record to `out`. When the answer is not `Outputs`,
    /// `out` is as before.
    ///
    /// # Errors
    ///
    /// `Cancelled` soon after `cancel` is set. Any other error ends the export.
    fn make(&self, record: &Candidate<'_>, out: &mut Vec<u8>, cancel: &Cancel)
        -> Result<Made, Error>;
}
/// What became of a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    /// So many outputs.
    Outputs(u64),
    /// It is broken, and left out.
    Broken,
    /// It is too large, or its work was. It is left out.
    Failed,
}
/// Writes records as `export` does. For the preview of an export without a query.
pub struct AsIs(pub FileKind);
impl Maker for AsIs { /* … */ }

/// Which records an export takes.
#[derive(Clone, Copy)]
pub enum Choice<'a> {
    /// All of them.
    Every,
    /// Those that match. A chunk that `known` has tested is not tested again.
    Matching {
        /// The same test as that of `known`.
        test: &'a dyn RecordTest,
        /// A pass that runs, was stopped or is done.
        known: Option<&'a Filtered>,
    },
}
/// Where an export goes.
pub enum To<'a> {
    /// As `export` does it.
    File { path: &'a Path, overwrite: bool },
    /// Written as it comes, and flushed at the end. `Error::Write` then has the path
    /// `standard output` and the reason of the stream, such as `BrokenPipe`.
    Stream(&'a mut dyn Write),
}
/// What an export with a maker works with.
pub struct Ordered<'a> {
    /// The caller runs its index beside the export.
    pub container: &'a Arc<dyn Container>,
    pub choice: Choice<'a>,
    pub maker: &'a dyn Maker,
    pub frame: &'a Frame,
    /// Threads that make outputs, each with the stack of `cond::STACK_BYTES`.
    pub threads: NonZeroUsize,
    /// Told the part of the bytes that is written, from 0 to 1, now and then, on the
    /// thread that called.
    pub progress: &'a mut dyn FnMut(f64),
    /// Called once on that thread when all bytes are in the new file, and before it takes its
    /// name: the last moment to refuse. An error ends the export without a file. Not called
    /// for a stream.
    pub before_finish: &'a mut dyn FnMut() -> Result<(), Error>,
}
/// What an export with a maker has done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counted {
    /// Outputs that were written.
    pub outputs: u64,
    /// Broken records that were left out.
    pub skipped: u64,
    /// Records that were left out for their size or their work. Also those that the
    /// choice could not test for their size.
    pub failed: u64,
    /// The number of the first one of these.
    pub first_failed: Option<u64>,
}
/// Makes and writes all outputs, in the order of the file.
///
/// # Errors
///
/// As `export`; those of the choice and of the maker; `Fault` when one of them panics.
pub fn export_made(work: Ordered<'_>, to: To<'_>, cancel: &Cancel) -> Result<Counted, Error>;
/// `export`, also to a stream. The bytes are the same. `progress` as in `Ordered`. Whoever
/// wants to refuse at the end does it in `matches`, when no record is left.
pub fn export_to(
    container: &dyn Container,
    matches: &mut dyn Matching,
    format: FileKind,
    to: To<'_>,
    progress: &mut dyn FnMut(f64),
    cancel: &Cancel,
) -> Result<Exported, Error>;

/// How much a preview looks at, and how much it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct First { pub records: u64, pub outputs: u64, pub bytes: u64 }
/// The beginning of an export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    /// The head of the frame and the outputs. One that was cut ends with `…`.
    pub text: String,
    /// The outputs in `text`.
    pub outputs: u64,
    /// The records that were looked at.
    pub looked: u64,
    pub skipped: u64,
    pub failed: u64,
    /// `matches` had no more records. A caller whose `matches` ends early, because the time
    /// is up, knows that itself.
    pub is_all: bool,
}
/// Makes the first outputs, on the thread that calls. It asks `matches` for no more
/// records than it needs. When the maker needs numbers, `matches` gives only records whose
/// number is known.
pub fn first_outputs(
    container: &dyn Container,
    matches: &mut dyn Matching,
    maker: &dyn Maker,
    frame: &Frame,
    most: First,
    cancel: &Cancel,
) -> Result<Preview, Error>;
```

`save` hands all of these on with `pub use`. `export` itself stays as it is.

### Core: what a pass knows of a chunk (`pass.rs`, stub by s2, body by d1)

```rust
impl Filtered {
    /// What the pass has found out about a chunk. `None` when it has not tested it, when
    /// the chunk has other records by now, and when a record in it was too large to test:
    /// nobody knows then which one.
    pub fn tested(&self, chunk: &Chunk) -> Option<TestedChunk>;
}
/// The records of a chunk that match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestedChunk {
    pub records: u32,
    /// The positions of the matches, going up.
    pub matches: Vec<u32>,
}
```

### Protocol (written by s2)

```rust
/// The formats of an export.
#[serde(rename_all = "lowercase")]
pub enum ExportFormat { Jsonl, Json, Csv, Tsv }

/// What stands for a value that is not there: `"omit"`, or `{"value": …}` with JSON text,
/// such as `{"value": "null"}`.
#[serde(rename_all = "lowercase")]
pub enum MissingValue { Omit, Value(String) }

pub struct Export {
    pub view: ViewId,
    pub format: ExportFormat,
    pub path: Option<String>,                  // as before
    pub overwrite: bool,                       // as before
    /// Absent, blank or `$`: the records as they are, or for a table a query that is made
    /// from the field profile.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)]
    pub query: Option<String>,
    /// Absent means `"omit"`.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)]
    pub missing: Option<MissingValue>,
    /// Put a `'` before a text cell that a spreadsheet would run. Absent means yes.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)]
    pub guard: Option<bool>,
    /// Begin a table with the mark that Excel needs to read UTF-8. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")] #[ts(as = "Option<bool>", optional)]
    pub excel: bool,
}
pub struct ExportAnswer {
    /// The number of records written; with a query, of its outputs.
    pub records: u64,
    pub skipped: u64,
    /// The number of records that the query could not finish: too large, or too much work.
    pub failed: u64,
    /// The number of the first of these.
    #[serde(default, rename = "firstFailed", skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub first_failed: Option<u64>,
    #[serde(flatten)]
    pub target: ExportTarget,
}

/// `export.preview`: the beginning of what an `export` with the same fields would write.
pub struct ExportPreview {
    pub view: ViewId,
    pub format: ExportFormat,
    pub query: Option<String>,                 // the last three as in `Export`
    pub missing: Option<MissingValue>,
    pub guard: Option<bool>,
}
pub struct ExportPreviewAnswer {
    /// Ends with `…` when an output was cut.
    pub text: String,
    pub outputs: u64,
    pub looked: u64,
    pub skipped: u64,
    pub failed: u64,
    pub end: PreviewEnd,
}
/// Why a preview ends: `all` records of the view were looked at, a `limit` was reached, or
/// the `time` was up while the next match was still looked for.
#[serde(rename_all = "lowercase")]
pub enum PreviewEnd { All, Limit, Time }

/// `query.analyze`: reads the text of a query for the editor. Positions as in `analyze`.
pub struct QueryAnalyze {
    pub file: FileId,
    pub container: ContainerPath,
    pub text: String,
    pub cursor: u64,
    /// For a table, a query whose columns the text does not tell is an error.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)]
    pub format: Option<ExportFormat>,
}
pub struct QueryAnalyzeAnswer {
    pub tokens: Vec<Token>,
    pub error: Option<FilterError>,
    pub completions: Vec<Completion>,
    /// The names of the columns, when the text tells them.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)]
    pub columns: Option<Vec<String>>,
    /// Each record is built in memory as a whole, which is slower.
    pub whole: bool,
}
```

| Where | What is added |
|---|---|
| `requests!`, after `Export` | `QueryAnalyze "query.analyze" => QueryAnalyzeAnswer; ExportPreview "export.preview" => ExportPreviewAnswer;` |
| `ErrorCode` | `Query`, after `Regex`. `span` of `ErrorReport` comes with it too |
| `TokenKind` | `Name`, `Comment`, before `Error` |
| `CompletionKind` | `Method`, `Query`, at the end |
| `Prefs` | `queries: Vec<HistoryEntry>`, the queries used, newest first |
| `PrefsSet` | `QueryUse(String)`, `QueryStar(HistoryEntry)`, `QueryClear(Empty)`: keys `queryUse`, `queryStar`, `queryClear` |
| `SessionPlace` | `query?: String`, the query of the last export of this container |

The place of a query in a session is `SessionPlace` and not the file, because a query fits a container: that of the list `orders` says nothing about its file. **D20.**

`failure.rs` gets `impl From<QueryError> for Failure`, with the span when there is one. `FilterError` in the answer to `query.analyze` always has a place: 0 to 0 for an error without one.

On the wire:

```json
{"id": 9, "op": "export", "view": 3, "format": "csv", "query": "$.map(r => ({id: r.id}))", "missing": {"value": "null"}, "excel": true, "path": "/tmp/a.csv"}
{"re": 9, "records": 1204, "skipped": 3, "failed": 1, "firstFailed": 17, "path": "/tmp/a.csv"}
{"id": 10, "op": "export.preview", "view": 3, "format": "jsonl", "query": "$.map(r => r.id)", "missing": "omit"}
{"re": 10, "text": "1\n2\n", "outputs": 2, "looked": 2, "skipped": 0, "failed": 0, "end": "all"}
{"ev": "error", "re": 9, "code": "query", "message": "Unknown name \"x\".", "span": {"start": 18, "end": 19}}
```

### Command line (`cli.rs` by e1; `main.rs` by e1, then e2)

```rust
/// What the words of the command line ask for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Show files in the browser.
    Serve(Options),
    /// `export` is the first word.
    Export(ExportOptions),
}
impl Command {
    /// Reads all words, the name of the program included. `Error` is that of clap: a wrong
    /// option, `--help`, `--version`; its `exit` ends the program with the right code.
    pub fn try_from_words(words: impl IntoIterator<Item = OsString>) -> Result<Self, Error>;
}

/// Write the records of a file, or what a query makes of them, without the browser
#[derive(Clone, Debug, PartialEq, Eq, clap::Parser)]
#[command(name = "bigjson export", bin_name = "bigjson export", version)]
pub struct ExportOptions {
    pub file: PathBuf,                         // "-" reads standard input
    pub filter: Option<String>,                // --filter <TEXT>
    pub query: Option<String>,                 // --query <TEXT>
    pub query_file: Option<PathBuf>,           // --query-file <PATH>, conflicts with --query
    pub format: Option<ExportFormat>,          // --format <FORMAT>
    pub missing: String,                       // --missing <omit|JSON>, default "omit",
                                               //   allow_hyphen_values, for `--missing -1`
    pub no_guard: bool,                        // --no-guard
    pub excel: bool,                           // --excel
    pub container: Option<String>,             // --in <PATH>
    pub out: Option<PathBuf>,                  // -o, --out <PATH>
    pub overwrite: bool,                       // --overwrite, requires --out
    pub kind: Option<FileKind>,                // --as <KIND>
    pub no_cache: bool,                        // --no-cache
}
```

`--no-guard` and `--excel` are not in the table of 11a. Without them the command line could not write what the page writes with these two switches, and 11a says that it does. **D21.** `ValueEnum for ExportFormat` is written by hand, as that of `FileKind`. The help of `bigjson` itself ends with: `bigjson export writes records to a file or to standard output. See bigjson export --help.`

### What the page and the command line share (`crates/bigjson/src/export.rs`, stub by s2, bodies by d3)

```rust
/// How to write, as the user has chosen it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    pub format: ExportFormat,
    /// Blank and `$` are as `None`.
    pub query: Option<String>,
    pub missing: MissingValue,
    pub guard: bool,
    pub excel: bool,
}
/// What is to be made of each record.
pub(crate) enum Plan {
    /// Nothing: an export without a query, by section 11 of the spec.
    AsTheyAre(kind::FileKind),
    Made { maker: Arc<Outputs>, frame: Frame },
}
impl Settings {
    /// Whether `plan` needs the field profile: a table without a query.
    pub fn needs_fields(&self) -> bool;
    /// Reads the query. On a thread with the stack of conditions.
    ///
    /// # Errors
    ///
    /// `query` with its span; `bad_request` when `missing` is no JSON.
    pub fn plan(&self, profile: Option<&Profile>) -> Result<Plan, Failure>;
}
/// The records that an export takes. It needs neither the view nor its tab any more.
pub(crate) struct Taken { /* private */ }
impl Taken {
    pub fn every(track: Arc<Track>) -> Self;
    /// Those that match. What the pass of the filter has tested is not tested again.
    ///
    /// # Errors
    ///
    /// `not_open` when the view has ended; those of `PassThreads::open`.
    pub fn matching(files: &Files, track: Arc<Track>, filter: &Filter)
        -> Result<Self, Failure>;
    /// Writes the export. Blocks. The index of the container runs or is done.
    /// `before_finish` as in `Ordered`, also for an export without a query.
    ///
    /// # Errors
    ///
    /// Those of `save::export_made` and `save::export_to`.
    pub fn write(
        &mut self,
        plan: &Plan,
        to: To<'_>,
        progress: &mut dyn FnMut(f64),
        before_finish: &mut dyn FnMut() -> Result<(), Error>,
        cancel: &Cancel,
    ) -> Result<Counted, Error>;
    /// What to tell of an error of `write`.
    pub fn failure_of(&self, error: Error) -> Failure;
}
```

### A new session (`files/switch.rs`, by s2)

```rust
/// What a new session starts with.
pub(crate) struct Histories {
    pub filters: Vec<HistoryEntry>,
    pub queries: Vec<HistoryEntry>,
}
// Files::make_from_open(&self, next, histories: Histories, force, cancel, answer), as before
// but for this parameter; `Making` keeps it, and `fill` puts both lists into the `State`.
```

s2 gives an empty list of queries at the one place that calls it, in `session/switch.rs`; d2 fills it there with the starred ones.

### TypeScript: the page (written by f2)

```ts
// protocol types: ExportFormat, ExportAnswer, ExportPreviewAnswer, HistoryEntry, MissingValue,
// QueryAnalyzeAnswer.

// session.ts
/** What an export and its preview have in common. */
export interface ExportSettings {
  format: ExportFormat;
  query?: string;
  missing?: MissingValue;
  guard?: boolean;
  excel?: boolean;
}
interface SessionAdditions {
  /** As before, with the new fields. Of a query that was used it tells the history. */
  exportMatches(
    to: ExportSettings & { path?: string; overwrite?: boolean },
    signal: AbortSignal,
  ): Promise<ExportAnswer>;
  /** `null` when a newer call was made or it failed. */
  analyzeQuery(text: string, cursor: number, format: ExportFormat): Promise<QueryAnalyzeAnswer | null>;
  /** `null` when a newer call was made. A newer one stops the older one. Rejects with a `RequestError`. */
  previewExport(settings: ExportSettings): Promise<ExportPreviewAnswer | null>;
  queries(): Promise<readonly HistoryEntry[]>;
  starQuery(text: string, isStarred: boolean): Promise<void>;
  clearQueries(): Promise<void>;
  /** Keeps the text for the place on screen; `session.save` sends that of the last export. */
  draftQuery(text: string): void;
}

// files.ts, by s2: `Place` gets
interface PlaceAdditions {
  /** What stands in the query field of the export. It stays with the container. */
  readonly queryDraft: string;
  /** The query of the last export of this container; `null`: none. */
  readonly query: string | null;
}

// queryfield.ts. It knows no session and no dialog.
export interface QueryField {
  /** Label, input, coloured copy and the line for the error. */
  readonly el: HTMLElement;
  readonly text: string;
  /** Replaces the text as typing would, so that the browser's undo brings it back. */
  put(text: string): void;
  setFormat(format: ExportFormat): void;
  /** The answer for the text as it is now; `null` while it is not known. */
  readonly answer: QueryAnalyzeAnswer | null;
  /** Shows a refusal of the server at its place, until the text changes. */
  refuse(message: string, span?: TextRange): void;
  setDisabled(isDisabled: boolean): void;
  focus(): void;
  /** Takes its listeners and its list away. */
  close(): void;
}
export declare function queryField(options: {
  text: string;
  format: ExportFormat;
  analyze(text: string, cursor: number, format: ExportFormat): Promise<QueryAnalyzeAnswer | null>;
  /** The text or the answer has changed. */
  changed(): void;
}): QueryField;
export declare function lineAndColumn(text: string, at: number): { line: number; column: number };

// completion.ts
export type TextField = HTMLInputElement | HTMLTextAreaElement;
// `replaceText` and `CompletionList` take a `TextField`. The constructor gets a third, optional
// parameter `options: { id?: string; host?: Element }`: the list has this id in place of
// `completion`, and stands in this element, because a list outside of an open dialog lies under it.
```

`files.ts`, `savestate.ts` and `limits.ts` (`QUERY_MAX_BYTES`) are done by s2. `paths.ts`, by f3:

```ts
/** The name of an export of a file, as the server calls a download: without its last extension,
 *  and with `.filtered.csv` or `.export.csv` behind it. */
export declare function suggestedName(name: string, format: ExportFormat, isFiltered: boolean): string;
```

### TypeScript: the engine of the tests (`web/test/queries/engine.ts`)

s1 and s3 run at the same time and both need it. So its text is fixed here, and both create it with exactly these bytes: then the two branches merge without a conflict. Nobody changes it.

```ts
// The JavaScript engine that the query language is compared with (Queries reference, "The
// cases").
import { runInNewContext } from 'node:vm';

/** What a JavaScript engine makes of the records, as JSONL. Throws what the engine throws. */
export function runInEngine(query: string, records: readonly string[]): string {
  const values = records.map((text): unknown => JSON.parse(text));
  const outputs = runInNewContext(`(${query}\n)`, { $: values }, { timeout: 10_000 }) as unknown[];
  return outputs
    .map((output): string | undefined => JSON.stringify(output))
    .filter((line) => line !== undefined)
    .map((line) => `${line}\n`)
    .join('');
}
```

### TypeScript: the language in the demo server (`web/src/demo/queries/`, written by f1a; `analyzeQuery` by f1b)

```ts
/** A record as the demo has it. */
export interface QueryRecord {
  text: string;
  number: number;
  key?: string;
}
/** A whole export, in memory. */
export interface Written {
  text: string;
  records: number;
  skipped: number;
  failed: number;
  firstFailed?: number;
}
/** Throws a `QueryError` (`code: 'query'`) when the query does not parse. */
export declare function write(records: Iterable<QueryRecord>, settings: ExportSettings): Written;
export declare function analyzeQuery(
  text: string,
  cursor: number,
  kind: ViewKind,
  isTable: boolean,
  profile: Pick<ProfileGetAnswer, 'fields' | 'whole'> | null,
): QueryAnalyzeAnswer;
```

`ExportSettings` in the demo is made of the protocol types: `Omit<Fields<'export'>, 'view' | 'path' | 'overwrite'>`, so neither f1a nor f1b waits for f2.

### The export dialog (built by f3, described by s1 in the UI reference)

```text
+ Export matching records ---------------------------------------- x +
|  Where level == "error"                                            |
|                                                                    |
|  Query                         [ Start from the fields ] [ clock ] |
|  +--------------------------------------------------------------+  |
|  | $.map(r => ({                                                |  |
|  |   time: r.ts,                                                |  |
|  |   who: { id: r.user.id }                                     |  |
|  | }))                                                          |  |
|  +--------------------------------------------------------------+  |
|  Unknown name "x". (line 2, column 9)                              |
|                                                                    |
|  Format [ CSV, a table with commas  v ]                            |
|  Values that are not there [ Leave them out  v ] [           ]     |
|  [ ] Write texts as they are     [ ] For Excel                     |
|                                                                    |
|  Preview                                                           |
|  +--------------------------------------------------------------+  |
|  | time,who.id                                                  |  |
|  | 2026-12-15T08:30:00Z,u-1                                     |  |
|  +--------------------------------------------------------------+  |
|  The first 20 outputs of 34 records                                |
|  1,204 records to export                                           |
|                                                                    |
|  Write to [ ~/logs/events.filtered.csv                          ]  |
|                              [ Cancel ] [ Download ] [ Export ]    |
+--------------------------------------------------------------------+
```

- **The button `Export…`** is there for every list, also without a filter. **D22.** With a filter that matches nothing it is disabled, as today. The title is `Export matching records` with a filter and `Export records` without; the line `Where …` is then `All records`. In a stage (spec section 8b) the line `In <chain>` stands there too: see f3.
- **Query.** A field of 6 lines that grows up to 14, in the font of the data. Its placeholder is `Optional: what to make of each record, such as $.map(r => ({id: r.id}))`. It starts with the draft of this container, else with the query of its last export. Colours, errors and the completion list are those of the filter bar. An error at the end of the text waits 800 ms, as there. `Enter` starts a new line; `Tab` accepts a completion and otherwise leaves the field; `Ctrl Space` opens the list, and `↓` only on the last line; `Esc` closes the list and otherwise the dialog, whose draft stays. `Ctrl Enter` / `⌘ Enter` presses `Export`, or `Download` with `--read-only`.
- **`Start from the fields`** is enabled as soon as the profile of the container on the screen (`Place.profile`) knows a field of the record itself. A click asks for the query: `analyzeQuery('', 0, format)`. The empty text is asked for only here and when `Ctrl Space` is pressed in an empty field, which shows its offers. When the answer is there, its completion `query` is put into the field. Meanwhile the button is disabled. A key that the user presses in the field before the answer wins: the answer is `null` then, and nothing is put in. When the answer has no such completion, the field says `These records have too many fields for this, or too long names. Write a query with those that you want.`
- **The clock** opens the queries that were used, as the history of filters does: click puts one into the field, the star keeps it, `Clear history`. Empty: `Queries you use appear here.`
- **Format:** `JSONL, one record per line` · `JSON array` · `CSV, a table with commas` · `TSV, a table with tabs`. It changes the ending of `Write to`.
- **The name** of the new file and of a download is that of the file without its last ending, then `.filtered` when the view has a filter and `.export` when it has none, then the ending of the format: `events.filtered.csv`, `events.export.jsonl`. So an export never has the name of the file that it was made from.
- **Values that are not there:** `Leave them out` · `Write null` · `Write this value`, which shows an input for JSON, with the message `The value must be JSON: text needs double quotes`. Shown only with a query or for a table.
- **`Write texts as they are`**, with the note `Texts that begin with = + - @ can run as formulas in a spreadsheet`, and **`For Excel`** are shown only for tables.
- **Preview.** 300 ms after the last change, and not while the query has an error: the last good one stays then, dimmed. Below it `The first N outputs of M records`, or `All N outputs of M records` when `end` is `all`; `None of the first 1,000 records gives an output`; when `end` is `time`, `N outputs so far, still looking for matching records`, and the preview is asked for again when the count of the view has moved, at most once in 2 seconds; with left out ones ` · 3 broken left out · 1 not finished`. For a table without a query the columns are those of the profile as it is at that moment; the preview is asked for again when `Place.profile` changes. It is text in a `<pre>`, with `white-space: pre`, at most 10 lines high, and scrolls both ways.
- **Notes.** With `whole`: `This query needs whole records and is slower`. For a table without a query: `The columns are the fields of the records. Start from the fields to choose them.`, and when the sample is not whole ` A field that only few records have can be missing.`
- **Amount.** As today; with a query `N records go into the query`. Broken ones: `N broken records are left out` for JSON, for tables and with a query.
- **At the end:** `Exported 1,204 records to PATH, 3 broken records left out, 1 not finished: the first is record 17`.
- Narrow windows: at 480px and less the two selects stand below their labels; the field and the preview keep their height; the dialog scrolls.
- Roles: the field is a `textarea` with `role="combobox"`, `aria-multiline="true"` and the label `Query`; the error is `role="alert"`; the line below the preview is `role="status"`; the preview is a `region` with the label `Preview` and can be focused.

### The demo server in phase 2y (written by f1b)

| Request | What it does |
|---|---|
| `export` | All settings. Nothing is written, as before; `records`, `skipped`, `failed` and `firstFailed` are those of the outputs. A query that does not parse is the error `query` with its span |
| `export.preview` | The same function on the first records, with the limits of the program |
| `query.analyze` | A newer one ends the older ones of its tab |
| `prefs.*` | `queries`, by the rules of the filters |
| `session.*` | The queries and the places of the open session keep `query` |

## Package s1: Queries reference and cases

**Goal:** the language stands in a reference of its own, with a cases file that both implementations load.

**Read first:** 11a; "The language" of this plan, all of it; the Conditions reference (its form, sections 6, 12, 14 and 17) with its cases file; UI reference, sections 1, 5, 7 ("Bulk edit") and 18; `web/test/demo-query.test.ts`; `crates/bigjson-core/tests/conditions.rs`.

**Files**

- Create: `docs/superpowers/specs/2026-12-25-bigjson-queries-reference.md`, `docs/superpowers/specs/2026-12-25-bigjson-queries-cases.json`; `crates/bigjson-core/tests/queries/cases.json` (a copy), `crates/bigjson-core/tests/queries_files.rs`; `web/test/queries/{cases,engine}.ts`, `web/test/query-files.test.ts`. `engine.ts` has the bytes of "Seams": s3 creates the same file
- Change: `docs/superpowers/specs/2026-12-23-bigjson-ui-reference.md` (a new section 19 at its end, and the line `Export` in section 7 points to it); `.github/workflows/ci.yml` (the new cases file beside that of Conditions, in both lists of paths)
- Must not touch: the design spec, the Conditions reference and its cases, `crates/*/src/`, `web/src/`.

**Interfaces.** Consumes: nothing. Produces: the reference, for all; `tests/queries/cases.json` for a1, b, c, f1a and f1b; `web/test/queries/cases.ts`, which hands out `interface QueryCase` with the fields of L14 and the cases themselves; `runInEngine`.

**First step:** the task list, `2026-12-25-bigjson-phase-2y-s1-reference.md`.

**Tasks**

*Task 1: the reference.*

- [ ] Write it with these sections: 1 Overview, with ten examples that a user would write; 2 Text (L1); 3 Grammar (L2); 4 Values (L3); 5 Numbers (L4); 6 Operators (L5); 7 Members and items (L6); 8 Methods (L7); 9 Functions (L8); 10 Steps and what is not there (L9); 11 Errors (L10); 12 Tables (L11); 13 JSONL, JSON (L12); 14 Limits (L12), with what counts as a step; 15 Completion ("Completion" in package a2 of this plan); 16 Where it differs from JavaScript (L13), one numbered table; 17 The cases (L14) and the generated outputs (L15; s3 makes them at the same time), with the table of numbers as in the Conditions reference, 17. Every rule of L1 to L15 stands in it. The words "Decided in the plan" do not: what is there is the rule.
- [ ] Each method and function has one example for each column of its table.
- [ ] Commit: `docs: add the Queries reference`

*Task 2: the section of the UI reference.* "19. Export with a query **[product]**", from "The export dialog" of this plan: the sketch, each control with its wording, states, keys, narrow windows, roles, and what the demo server shows. It says that the button `Export…` is there for every list, in place of the condition in section 3.

- [ ] Commit: `docs: describe the export dialog in the UI reference`

*Task 3: the cases.* At least 480, with at least these numbers:

| About | Cases | Must hold among others |
|---|---|---|
| Steps, `filter`, `flatMap`, not there, order | 35 | a number, a text, `null` and `undefined` in `filter`; `flatMap` of a list, of `[]`, of no list, of not there; three steps behind each other; `$`, blank, a comment only |
| Text, comments, templates, escapes | 30 | each escape once; `\ud800` alone; a template in a template; `\r\n` in a template |
| Values that are handed on | 30 | `"\ud800"` handed on, with `length`, in a template and in a cell; `1.0`, `1E5`, `1e400`, `"\u0041"`, a doubled name, white space inside of a value; each of them through a member, a list, `??`, `? :`, `find`, `Object.entries`, `JSON.parse` |
| Numbers | 35 | both borders of 64 bits for `+ - *`; `/` and `%` by zero, with a fraction, with negative ones; `0.1 + 0.2`; `-0`; `1e308 * 10`; each wrong kind on each side |
| Comparing and choosing | 45 | every pair of kinds for `==` and `<`; lists and objects by content; all five empty values and `[]`, `{}`, `"0"` for each of `! && \|\| ? :`; `??` with `null`, `0`, `""` |
| Members and items | 30 | each cell of the table in L6; `__proto__`, `constructor`, `"toString" in r`, `0 in r.list` |
| Methods | 95 | each cell of the table in L7; `at(1.5)`, `padStart(5.5)`; the position in `reduce` with and without `start`; negative and too large positions; an argument of a wrong kind for each argument; `😀` and `é` |
| Functions | 55 | each row of L8, with a value of every kind; `Number` of `"+5"` (5), `".5"` (0.5) and `"5."` (5), as `numeric` of Conditions allows them, `"007"` (7), `"0x10"`; `is` of made values with parts that are not there; `Math.round` of `-2.5`, `2.5`, `0.49999999999999994`; every kind for `is` |
| Missing values and JSON, JSONL | 20 | the three settings, at the top, in an object, in a list, nested; `[]` as a whole file; a control character |
| CSV and TSV | 40 | each row of "Cells"; each sign of the guard, on and off, in a name, in a number; one column with an empty cell; quotes, commas, both line breaks, a tab, a backslash; the mark; no row; nested, doubled and spread columns; `flatMap` with `[{…}, {…}]`, with `.map(…)`, with a `filter` behind it |
| Errors | 60 | each row of L10 at least once, each hint, an error on the second line, two errors of which the first counts, a table without columns, two columns with one name; `r.items.0`, `$.map(r => r.a) foo`, `$.sort(r => r.a = 1)`, a template without its `}`; `{$line}` |
| Limits | 8 | over 40 items: `reduce` that doubles a text, `reduce((a, x) => [a, a], 0)` as an output, and `JSON.stringify` of the same; `padStart(1e9)`: all `failed`, each with a plain neighbour record that is done; 3,000 levels made by `reduce`: `failed`; two loops over 500 items: done; 5,000 links of `+`: done |

Special records count `skipped`: at least 5 cases with a broken line.

- [ ] Write `queries_files.rs`: `the_copy_of_the_query_cases_is_the_same`, `every_query_case_has_the_fields_of_the_reference`, `the_number_of_query_cases_is_that_of_the_reference`.
- [ ] Write `query-files.test.ts`: `every case for JavaScript gives its result there` (all with `js: true` through `runInEngine`; at least 180), `the other cases say why` (each `js: false` without `error` that does run in Node gives something else, or its note names a row of the table of differences), `every difference has a case` (each row of that table is named by at least one).
- [ ] Commit: `test: add the cases of the query language`

**Decisions left to the package:** the examples.

**Pitfalls**

- You have no implementation to try a case on. For `js: true` Node answers. For all others write the expected bytes from the rules, and have each one read a second time by a fresh agent that gets only the reference and the query and works the result out by itself. Every difference is looked at.
- Positions count UTF-16 units: a case with `😀` before the error must be there.
- `JSON.stringify` of JavaScript writes half a surrogate pair as an escape; no `js` case has one.
- `.toLowerCase()` of rare letters depends on the Unicode version of the engine: only Latin, Greek and Cyrillic letters in `js` cases.
- If two rules of "The language" contradict each other, stop and report it. Do not choose.

**Done when** `cargo test -p bigjson-core --test queries_files` and the checks in `web/` pass, and the report names the number of cases for each row and what the second reading found.

**Model:** Opus. **Needs:** phase 2x. **Branch:** `claude/p2y-s1-reference`.

## Package s2: Seams

**Goal:** every signature, message and number of "Seams" that is written in Rust exists, compiles and is tested for its form. No feature works yet.

**Read first:** "Seams", all of it; spec, 11a and 12; phase 2x plan, "Package s", which did the same.

**Files**

- Change and create: those of the map.
- Only the lines that the compiler or the seams ask for, in files of others:
  - core: `src/cond.rs`, `src/cond/{eval,lexer,number,pattern,search,tree,value,watch}.rs` (what "Seams" says), `src/pass.rs` (`TestedChunk`, `Filtered::tested`, which gives `None` until d1), `src/save.rs` (`mod ordered; pub use`), `src/cond/complete.rs` (four functions are handed out), `Cargo.toml` (two `[[bench]]`, `export` and `query`, each with a file in `benches/` that holds an empty `fn main`)
  - `crates/bigjson/`: `src/prefs.rs` (`queries` empty; the three keys are refused), `src/saved_sessions.rs` (`State::queries`), `src/saved_sessions/{content,tests}.rs` and `src/saved_sessions/tests/` (task 5), `src/session/analyze.rs` (the new kinds), `src/session/export.rs` (`failed: 0`; what it cannot do yet is refused), `src/files/switch.rs` (`Histories`; its callers in `src/session/switch.rs` and in the tests of `src/pipe.rs` and `src/files/restore.rs`), `src/session.rs` (`mod query;`, with a stub `src/session/query.rs`), `src/files.rs` (`pub(crate) use passes::threads;`), and the literals of `Prefs`, `SessionPlace`, `Export` and `ExportAnswer` in tests
  - `web/`: `src/completion.ts` (two badges, `method` and `query`), `src/files.ts` (`PlaceAdditions`), `src/savestate.ts` (`query` there and back), `src/limits.ts` (`QUERY_MAX_BYTES`), `test/limits.test.ts` (it expects ten numbers, and gets the eleventh), `src/demo/limits.ts` (the numbers of queries), `src/demo/server.ts` (`queries: []`), `src/demo/handlers/export.ts` (`failed: 0`), and literals in tests
- Must not touch: `docs/superpowers/specs/`; any body that belongs to another package, except those that "Seams" gives to s2.

**Interfaces.** Consumes: what phase 2x left. Produces: all Rust parts of "Seams" but the command line (e1), and `web/src/protocol/`.

**First step:** the task list, `2026-12-25-bigjson-phase-2y-s2-seams.md`.

**Tasks**

*Task 1: the messages.* In `tests/protocol/`; each test compares the JSON text in both directions:

| Test | Input | Result |
|---|---|---|
| `an_export_of_phase_2_is_as_before` | `Export` with `view` and `format` only | no new field; the text of phase 2 is read |
| `an_export_with_a_query` | all fields | as shown under "On the wire" |
| `the_guard_is_on_when_nothing_is_said` | `guard` absent, `true`, `false` | `None`, `Some(true)`, `Some(false)`; written only when it was there |
| `what_is_not_there_has_two_forms` | `"omit"`, `{"value":"1.0"}`; `"other"`, `{"value":1}` | read; refused |
| `an_answer_tells_what_failed` | `failed` 0 and 1 with `firstFailed` | `"failed":0` without `firstFailed`; both |
| `a_table_format_is_a_word` | the four formats | `jsonl`, `json`, `csv`, `tsv` |
| `a_query_is_analysed_for_a_table` | `QueryAnalyze` with and without `format`; an answer with and without `columns` | the fields; no field |
| `a_preview_has_no_path` | `ExportPreview` with a field `path` | read, and `path` is ignored |
| `the_history_of_queries_has_its_keys` | the three `PrefsSet` | `queryUse`, `queryStar`, `queryClear` |
| `a_place_remembers_a_query` | `SessionPlace` with and without `query` | the field; no field |
| `the_code_of_a_query_is_query` | `ErrorCode::Query` | `"query"` |

`tests/typescript/usage.ts` uses each new request and each new field once.

*Task 2: numbers and errors.* `limits.rs`; `tests/limits.rs` gets the relations: `QUERY_MAX_BYTES` is below `MESSAGE_MAX_BYTES` divided by 6, for the escapes; `QUERY_OUTPUT_MAX_BYTES` is not below `TESTED_RECORD_MAX_BYTES`, so that `r => r` never fails for its size; `QUERY_MAX_STEPS` holds one step for each KiB of the largest record. `tests/errors.rs` gets `query`.

*Task 3: the core types.* `Value`, `Raw`, `TableColumn::name`, `Format::is_table`, `Ran`, `Made`, `Preview` and the tree are whole; everything else is a stub that gives an error or an empty value and never panics. `tests/interfaces.rs`: `Query`, `Outputs`, `Form`, `AsIs` can be shared between threads.

*Task 4: requests are refused.* In `crates/bigjson/tests/requests.rs`, `requests_of_later_phases_are_refused` gets `query.analyze`, `export.preview`, an `export` with `query`, with `csv`, with `missing`, all `internal`, "This version of bigjson cannot do this yet." The same for `prefs.set` with `queryUse` stands in `tests/prefs.rs`, as `a_history_of_queries_is_refused_for_now`: d2 owns that file, and takes the test away.

*Task 5: the stored state.* `State` gets `queries: Vec<HistoryEntry>`, `Line` and `PlaceEntry` get their fields, left out when empty. `format` stays: a program that does not know the fields keeps them (`Others`). In the page, `Place` gets `queryDraft` and `query`, and `savestate.ts` carries `query` both ways. `isMoved` there looks at the anchor, the filter and the fraction: a place that has nothing but a `query` counts as moved too, or it is never sent. `State::queries` goes through `Making` in `src/files/switch.rs`, so that a session made from the open files can start with queries.

| Test | Input | Result |
|---|---|---|
| `a_session_keeps_its_queries` (`src/saved_sessions/tests/state.rs`) | three queries, one with a star, places with and without a query | equal after writing and reading |
| `a_state_of_phase_2x_is_read` | the exact bytes of a state without the new fields, with its seal | read; written back the same but for the time |
| `queries_go_before_files_when_the_state_is_full` | a state above its limit | the oldest queries without a star go in the same step as the filters, places next, files never |
| `a query goes with its place` (`test/savestate.test.ts`) | `viewOf` and `placesFor` with `query` and an anchor, with `query` alone, with a draft alone | `query` is there, twice; a draft is not sent |
| `a_new_session_can_start_with_queries` (`src/files/switch.rs`) | `make_from_open` with both `Histories` | both lists are in the state that is written |

*Task 6: `cond` for queries.* `a_limit_ends_a_test_like_a_signal` in `src/cond/watch.rs` (`limited` with 10 units; `is_spent`; a signal without a limit is not `is_spent`). All tests and the benchmark `cond` as before: no line slower by more than 3 in 100.

- [ ] Commits: `feat: add the messages of queries and exports as tables`, `feat: add the numbers of queries`, `feat: add the types of queries, forms and ordered exports`, `feat: keep queries in the state of a session`, `refactor: hand out what queries need of conditions`

**Decisions left to the package:** in which files of `src/query/` the types stand, within the table of "Seams"; in which order filters and queries are dropped when a state is full, beyond the rule of task 5.

**Pitfalls**

- `Step::of` in `prefs.rs` takes every key that it does not know as a plain value and would write `queryUse` into the settings of the user. Refuse the three keys there.
- An `export` whose `query` is ignored writes the wrong file without a word. It must be refused until d3.
- `every_code_of_the_core_has_its_code_here` in `failure.rs` and the order in `ErrorCode::ALL`.

**Done when** all checks pass, `protocol_typescript` included, and the four checks in `web/`.

**Model:** Opus. **Needs:** phase 2x. **Branch:** `claude/p2y-s2-seams`.

## Package s3: Outputs of a JavaScript engine

**Goal:** 400 queries and what Node makes of them lie in the repository, so that both implementations can be compared with a JavaScript engine and not only with each other.

**Read first:** "The language" of this plan, all of it, above all L13 and L15 (the reference is written at the same time); 11a, "Differences".

**Files**

- Create: `web/test/queries/engine.ts` with the bytes of "Seams" (s1 creates the same file), `web/test/queries/generate.ts`, `web/test/query-generated.test.ts`, `crates/bigjson-core/tests/queries/generated.json`
- Must not touch: everything else.

**Interfaces.** Consumes: nothing. Produces: `generated.json` for b, f1a and f1b; `web/test/queries/generate.ts` for j:

```ts
export interface GeneratedCase { query: string; expect: string }
/** The same seed gives the same queries. Each runs in the engine without an error. */
export declare function generateCases(seed: number, count: number, records: readonly string[]): GeneratedCase[];
/** The 40 records of L15. */
export declare function generateRecords(seed: number): string[];
```

**First step:** the task list, `2026-12-25-bigjson-phase-2y-s3-engine.md`.

**Tasks**

*Task 1: the generator.* By L15: typed, so that no expression stands where L13 begins.

| Test (`query-generated.test.ts`) | Input | Result |
|---|---|---|
| `the generator uses every part of the language` | the 400 queries | each operator, method and function of L5 to L8 in at least 5 of them, except `is`, `$line`, `$key`, `$bytes` |
| `a seed gives the same queries` | one seed twice, another one | equal; different |
| `the queries have no difference in them` | the text of each query | none of the words `__proto__`, `constructor`, `toString`; no literal above 2^53; no character above U+FFFF |

*Task 2: the file.*

| Test | Input | Result |
|---|---|---|
| `the generated outputs are those of the engine` | the file, made anew in memory | equal, byte for byte |
| `no generated output rests on a difference` | records and outputs | no number with a fraction that is written otherwise in the records, none above 2^53, no name twice, no character above U+FFFF, no output `null` where a calculation could have given `NaN` |

- [ ] Commits: `test: generate queries for a JavaScript engine`, `test: add outputs of a JavaScript engine for generated queries`

**Decisions left to the package:** how the random queries are typed; the names of the fields in the records; the command that writes the file (a switch of the test, or `node` on `generate.ts`).

**Pitfalls**

- There is no implementation to compare with. Read 100 of the queries yourself, or have a fresh agent do it, with one question: does any rule of L3 to L9 give something else than the file says? Each such query shows a hole in the generator, and not only a bad query.
- `.toLowerCase()` and `.toUpperCase()` get Latin, Greek and Cyrillic letters only, and not `ß` or a final sigma: they depend on the version of Unicode.
- `JSON.stringify` of Node writes `1e21` and small fractions as this language does (L4): keep some of them in.

**Done when** the four checks in `web/` pass, and the report says what the reading of the 100 queries found.

**Model:** Opus. **Needs:** phase 2x. **Branch:** `claude/p2y-s3-engine`.

## Package a1: Reading a query

**Goal:** a text becomes a tree or the one right error, and the tree says which columns a table has.

**Read first:** Queries reference, 2, 3, 11, 12 and 14; `src/cond/{lexer,parser}.rs`, whose shape this follows.

**Files** (all in core): those of the map. Must not touch: `src/cond/`, `src/query/{run,value,outputs,analysis}.rs`.

**Interfaces**

- Consumes: `cond::{Arithmetic, Kind, MetaField, Number, Pattern, TextSpan}`; the tree.
- Produces: `compile`, `is_all`, `line_and_column`, `Query::{columns, needs_whole_record, needs_number}`; for a2 also, `pub(super)`:

```rust
/// Cuts a text into tokens, comments included. It never fails: what cannot be read is a
/// token with its message.
pub(super) fn tokens(text: &str) -> Vec<Lexeme>;
/// The columns that a function body gives, or `None`. Used by `columns` and by the completion.
pub(super) fn shape(node: &Node) -> Option<Vec<TableColumn>>;
```

**First step:** the task list, `2026-12-25-bigjson-phase-2y-a1-parser.md`.

**Tasks**

*Task 1: tokens.* In `src/query/lexer.rs`:

| Test | Input | Result |
|---|---|---|
| `a_text_becomes_tokens` | one example for each row of L1 | kinds and places |
| `a_slash_divides_after_a_value` | `a / b`, `(a) / 2`, `[1] / 2`, `/a/.test(b)`, `x => /a/.test(x)`, `` `${a}` / 2`` | a division or a pattern, in this order: division three times, pattern twice, division |
| `templates_hold_templates` | `` `a${`b${c}`}d` ``; a `}` in a text inside `${…}` | parts in the right order |
| `an_escape_is_read` | each one; `\u{1F600}`, `\u{110000}`, `\q`, `\8` | the character; the error, three times |
| `no_text_is_lost` (proptest) | random text | the tokens lie in order, do not overlap, and only white space lies between them; never a panic |

*Task 2: the tree.* In `src/query/parser.rs`:

| Test | Input | Result |
|---|---|---|
| `operators_bind_as_in_javascript` | `a ?? (b && c)`, `!a == b`, `-a * b + c < d == e && f \|\| g`, `a ? b : c ? d : e` | the tree, written back with all parentheses |
| `names_are_found_from_the_inside` | `r => r.a.map(r => r.b.map((x, i) => [r, x, i]))` | `Name(1)`, `Name(2)`, `Name(3)` |
| `a_name_in_brackets_is_a_member` | `r["a"]`, `r['a']`, ``r[`a`]``, `r[x]`, `r?.["a"]`, `r?.a` | `Member` for all but `r[x]` |
| `what_is_written_back_is_read_again` (proptest) | random trees | the same tree |
| `a_deep_query_fits_the_stack` | 200 and 201 levels, that of the step included, of `(`, `[`, `{a:`, `!`, `` `${ ``, `r.map(x => ` | read, on a thread with `STACK_BYTES`; `This query is nested too deeply`, at the token |
| `a_long_chain_is_flat` | the longest text of each: `a+a+…`, `a&&…`, `a\|\|…`, `a??…`, `r.a.a…`, `r[0][0]…`, `r.trim().trim()…`, `$.map(…).map(…)…`, `` `${r}${r}…` ``; read, `columns` and `needs_whole_record` asked, dropped, in a debug build | done, on a thread with `STACK_BYTES`, each in under a second |
| `a_query_has_limits` | 256 KiB and one byte more; 16 and 17 patterns | read; the errors |
| `nothing_ends_the_reader` (proptest) | random text and sound queries with one character changed | an error or a tree; never a panic; a place inside the text |

*Task 3: errors.* `tests/queries_errors.rs`: `every_error_case_has_its_message_and_its_place`: all cases with `error`, `is_all` asked first, `columns` asked for tables. `every_other_case_is_read`: all others compile, or `is_all` says that they are no query. `a_place_has_a_line_and_a_column`: `\n`, `\r\n`, a character outside the first plane before it, the end of the text.

*Task 4: columns.* In `src/query/columns.rs`: `the_text_tells_the_columns`: the examples of the reference, 12, and each of its five rules once kept and once broken. In `tests/queries_errors.rs`, `the_columns_of_the_cases`: all cases with `columns`.

- [ ] Commits: `feat: cut a query into tokens`, `feat: read a query`, `feat: tell what is wrong with a query`, `feat: tell the columns of a table from a query`

**Decisions left to the package:** what `Lexeme` holds; what else `query/hint.rs` holds. The hint is written there anew: that of `cond` is private and stays so, because nobody but s2 changes `cond`.

**Pitfalls**

- `r.in`, `r.true`, `{in: 1}` and `r.map` without a call are members. A word is a reserved one only where a value or a name of a function is expected.
- Places are kept in bytes and turned into UTF-16 at the end, as `Mistake::into_error` does.
- 200 levels are read and dropped by recursion: measured by `a_deep_query_fits_the_stack`. A chain is never a level: a tree of boxes for `a + a + …` ends the whole program, also for a text that somebody only pastes into the field, because `query.analyze` reads it.
- One level of L2 is about ten calls of the reader, from `value` down to `primary`, in a debug build.

**Done when** all checks pass.

**Model:** Opus. **Needs:** s1, s2. **Branch:** `claude/p2y-a1-parser`.

## Package c: Forms of an output

**Goal:** a value becomes the bytes of a line, an item or a row, exactly as the reference says.

**Read first:** Queries reference, 4, 5, 10, 12 and 13; `src/cond/value.rs` (`compact`) and `Number::to_json`.

**Files** (all in core): those of the map. Must not touch: `src/query/`, `src/save/`.

**Interfaces**

- Consumes: `Value`, `Raw`, `TableColumn`, `Number::to_json`, `scan::{validate, decode_string}`.
- Produces: `Missing::write`, `Form`, `Frame`, `json_text`.

**First step:** the task list, `2026-12-25-bigjson-phase-2y-c-forms.md`.

**Tasks** (`tests/usage_table.rs`; values are made by hand, because nothing can run a query yet)

| Test | Input | Result |
|---|---|---|
| `a_value_is_written_compact` | each kind of `Value`; raw JSON with white space, escapes, `1.0`, a doubled name, a blank inside a text | the bytes; what is raw stays, without white space outside of texts |
| `a_made_text_has_the_escapes_of_javascript` | U+0000 to U+001F, `"`, `\`, `/`, U+007F, U+2028, `😀` | as `JSON.stringify` in Node |
| `what_is_not_there` | the three settings; at the top, in an object, in a list, two levels deep, in a list of a cell | the table of L12, and L9 for a whole output; `LeftOut` and nothing appended only at the top under `Omit` |
| `a_missing_value_must_be_json` | `null`, ` {"a": 1.0} `, `1.0`, `nul`, empty, `1 2` | compact with its digits; `None` for the last three |
| `every_row_of_the_cells` | the table of "Cells" in L11, for CSV and TSV | the bytes |
| `the_guard` | `=1`, `+1`, `-1`, `@a`, `a=1`, ` =1`, empty as texts; `-1` as a number; a name `=x`; a cell that is not there under "Write this value" with `"-"`; each with and without the guard | a `'` for the first four and the name, and never without the guard; `-` stays `-` with it |
| `quotes_of_a_cell` | `,` `"` `\r` `\n` `\t` `\` alone and together, in cells and in names | the bytes for both formats |
| `one_column_and_an_empty_cell` | one column and two, CSV and TSV | `""` only in the first case |
| `the_frames` | the four formats, with and without the mark | the table under "Forms" |
| `a_table_comes_back` (proptest) | the guard off, because it changes texts; random texts with all special signs, numbers, truth values, up to 5 columns | an independent reader in the test, written from RFC 4180 and from the table for TSV, gives the texts of the cells back |
| `a_deep_value_fits_the_stack` | 1,000 made lists around each other; raw JSON with 100,000 levels | written, on a thread with `STACK_BYTES` |
| `json_text_leaves_the_setting_alone` (in `src/table/`) | `{a: undefined, b: [undefined]}` with a `Form` that writes `0` | `{"b":[null]}` |
| `a_shared_value_does_not_explode` (there too) | 60 lists, each with the one before twice; every form and `json_text`, `most` 1 MiB | `TooLarge` in under a second; `out` as before, never above its limit |

- [ ] Commits: `feat: write an output as JSON`, `feat: write an output as a row of a table`

**Decisions left to the package:** how a cell is looked up by its path, and whether `Form` keeps the paths in another form for speed; the buffer for JSON inside a cell.

**Pitfalls**

- With the guard and a quote both, the `'` stands inside the quotes: `"'=a,b"`.
- A raw text is decoded for a cell, but copied for JSON.
- The first line follows the same rules as every other one. A name can come from the file, through the query from the fields.
- `write` appends. It never looks at what is in `out` already.

**Done when** all checks pass, and the report has the time for writing 1,000,000 rows of three cells on one thread (goal: under 200 ms).

**Model:** Opus. **Needs:** s1, s2. **Branch:** `claude/p2y-c-forms`.

## Package e1: The words of `bigjson export`

**Goal:** the words of the command line are read, with their help and their errors. The command itself still says that it cannot do this yet.

**Read first:** 11a, "On the command line"; "Command line" in "Seams"; `src/cli.rs`, `src/main.rs`, `tests/cli.rs`.

**Files** (all in `crates/bigjson/`): `src/cli.rs`, `src/main.rs`, `tests/cli.rs`. Must not touch: everything else.

**Interfaces**

- Consumes: `protocol::ExportFormat` (s2).
- Produces: `Command`, `ExportOptions`, and `ValueEnum for ExportFormat`, for e2.

**First step:** the task list, `2026-12-25-bigjson-phase-2y-e1-words.md`.

**Tasks.** `main.rs` reads the words with `Command::try_from_words`. `bigjson export …` ends with code 1 and "This version of bigjson cannot do this yet." on the error output until e2.

| Test (`tests/cli.rs`) | Input | Result |
|---|---|---|
| `export_is_a_command_only_as_the_first_word` | `export a.jsonl`; `./export`; `--no-open export` | `Export`; `Serve` with one file, twice |
| `the_options_of_an_export` | each option once | its field |
| `a_missing_value_can_be_negative` | `--missing -1`, `--missing null`, `--missing '"-"'`, without it | the text; `omit` |
| `options_that_do_not_go_together` | `--query` with `--query-file`; `--overwrite` without `--out`; no file; two files; `--port 1` | each refused with code 2 |
| `standard_input_is_a_dash` | `export -` | the file `-` |
| `all_options_of_the_server_are_as_before` | the tests that are there | unchanged |
| `the_help_tells_of_the_command` | `--help`, `export --help`, `export --version` | the last line of the first names `bigjson export`; the second lists each option; code 0 |

- [ ] Commit: `feat: read the options of bigjson export`

**Decisions left to the package:** the words of the help for each option.

**Pitfalls**

- `export` counts only as the first word. A file with that name is opened with `./export`.
- clap adds the name of the program to its errors: for the command it is `bigjson export`.
- `--missing -1` needs `allow_hyphen_values`, and must not swallow an option that follows it.

**Done when** all checks pass.

**Model:** Opus. **Needs:** s2. **Branch:** `claude/p2y-e1-words`.

## Package d1: Outputs in the order of the file

**Goal:** many threads make bytes from the chunks of a container, one writer puts them in order into a file or a stream, and the memory for it does not grow with the file.

**Read first:** 11a, "What is read" and "Each record by itself"; spec, 8 "The pass" and 11 "Save as and export"; `src/pass/chunk.rs`, `src/pass/search.rs` (`InOrder`), `src/save/{records,target}.rs`, `src/container.rs`.

**Files** (all in core): those of the map. Must not touch: `src/query/`, `src/table.rs`, `src/cond/`, `src/jsonl/`, `src/doc/`.

**Interfaces**

- Consumes: `Container::{chunks, chunk, walk, pick, progress}`, `RecordTest`, `Frame`, `Target`.
- Produces: everything under "Outputs in order" and "What a pass knows of a chunk".

**How it works.** The threads take the chunks in the order of the file. For a chunk a thread asks `known.tested(chunk)` first; with an answer it reads the matching records only (`pick` for few of them, a `walk` that passes over the others otherwise). Without one it does what `Job::run` does: `whole_chunk`, then `cannot_match`, then `test`, and gives each match to the maker **in the same walk**, while its text is in memory. So a record is read once, and the filter and the query each pick their fields out of the same bytes. **D23.** The thread that called writes: the bytes of the first unfinished chunk go out as they come; a chunk further on may keep up to 8 MiB, and its thread then waits until it is the first one. **D24.**

**First step:** the task list, `2026-12-25-bigjson-phase-2y-d1-ordered.md`.

**Tasks**

*Task 1: what a pass knows.* `Filtered::tested`, in `src/pass/tests.rs`: `a_tested_chunk_tells_its_matches` (none, some, all; not tested yet; after `stop_counting`; after growth, for the chunk that has changed; a chunk with a record above 64 MiB: `None` for the last three where it applies).

*Task 2: in order.* `tests/usage_ordered.rs`, with makers of the test:

| Test | Input | Result |
|---|---|---|
| `the_outputs_come_in_the_order_of_the_file` | 30 chunks; a maker that holds chunk 0 at a gate until chunk 5 is done; 1, 2 and 8 threads | the bytes that one thread gives |
| `every_choice_gives_the_same_bytes` (proptest) | random files (lines, a list and an object in a document) and random conditions; `Every`; `Matching` without `known`, with a pass that is done, that is half done, that was stopped, and with a test that answers whole chunks | as a naive walk with the same test; the numbers too |
| `the_lead_of_the_first_output_is_taken_away` | the frame of JSON; the first three chunks without an output; no output at all | `[\n1,\n2\n]\n`; `empty` |
| `a_failed_record_leaves_nothing` | a maker that appends and then says `Failed`, `Broken` | the other outputs only |
| `the_first_failed_record_is_named` | failed ones in chunks 7 and 3 of a file whose index has not begun; one above 64 MiB that the filter cannot test | the number in the file; both counted |
| `a_number_is_waited_for` | `needs_number`, with the index held at a gate | the right numbers in all candidates |
| `a_document_that_is_still_read` | chunks that become known one after the other | all of them; it does not end early |
| `a_log_that_grows` | lines are appended while it runs | every line that was whole at the start, no line in part, and it ends |
| `memory_stays_bounded` | 200 chunks, each output 20 times its record, the first chunk held at a gate | no more than 8 MiB and one record's outputs for each thread are kept; counted by the maker |
| `it_can_be_stopped` | the signal set in a maker, in `progress`, while the writer waits | `Cancelled` soon; no file; all threads have ended when it returns |
| `a_panic_is_a_fault` | a maker, a test and a `ReadAt` that panic | `Fault`; no file; no thread is left |
| `a_changed_file_ends_it` | the file gets shorter | `Changed`; no file |
| `progress_goes_up` | 10 chunks | from above 0 to 1, never down, on the thread that called |

*Task 3: files and streams.*

| Test | Input | Result |
|---|---|---|
| `the_last_moment_to_refuse` | `before_finish` that gives an error; that counts its calls; a stream | no file, and that error; once, after all bytes and before the new name; never |
| `a_file_is_written_as_by_export` | the target exists, with and without `overwrite`; a full disk | as the tests of 2f |
| `a_stream_gets_the_same_bytes` | both functions, both formats, a `Vec<u8>` | equal to the file; `progress` goes up to 1 in both |
| `a_large_broken_record_does_not_reach_a_stream` | JSON; a record of 3 MiB whose last byte is wrong | it is checked before its first byte is written; the array is sound |
| `a_stream_that_closes` | a stream that says `BrokenPipe` after 10 KiB | `Error::Write` with that reason; all threads have ended |
| `a_stream_that_is_slow` | a stream that waits at a gate | the threads wait; memory as above |

*Task 4: the preview.* `first_outputs` and `AsIs`: `a_preview_is_the_beginning_of_the_export` (all frames, compared with the whole export), `a_preview_ends_at_its_limits` (records, outputs, bytes; a cut inside a character; `matches` that gives `None` early), `a_preview_asks_for_no_more_than_it_needs`, `records_as_they_are_equal_export` (proptest: `AsIs` through `export_made` against `export`, both formats, records up to 64 MiB).

*Task 5: measure.* `benches/export.rs` on 400 MiB of `events` lines: `export`; `export_made` with `AsIs`, `Every`; with `Matching` and a known pass; on 1, 3 and all threads.

- [ ] Commits: `feat: tell what a pass has found in a chunk`, `feat: make outputs on several threads and write them in order`, `feat: export to a stream`, `feat: make the beginning of an export`

**Decisions left to the package:** the 8 MiB, by a measurement; how the threads end when the writer has failed; whether chunks are read through `walk` or in larger pieces.

**Pitfalls**

- The end is fixed at the start: only records that begin before the end that the container had then. Otherwise a log that grows faster than the export never ends.
- A chunk of lines can hold a record that is larger than the chunk. `alone` holds for these threads as for a pass; give it a `Mutex` of its own.
- `known` can be stale: the file can grow between `tested` and `walk`. Compare the span and the number of records of the chunk.
- `Walked::record.number` is exact only when the chunk knows its first number. The number of a failed record is counted by the writer, which sees all chunks in order.
- The passes and this work share the cores with the answers to the page: `threads` is the caller's number.

**Done when** all checks pass, `every_choice_gives_the_same_bytes` has run once with 20,000 cases, and the report has the table of task 5.

**Model:** Opus. **Needs:** s2. **Branch:** `claude/p2y-d1-ordered`.

## Package d2: History and sessions

**Goal:** queries that were used are kept and starred as filters are, for the user and for each session, and a session keeps the last query of each container.

**Read first:** spec, 12 "Preferences" and 14a; `src/prefs.rs`; `src/session/saved.rs` (`history`, `change_history`).

**Files** (all in `crates/bigjson/`): those of the map. In `src/session/requests.rs` only `prefs`. Must not touch: `src/files/`, `src/saved_sessions/`, `src/session/{export,filter}.rs`.

**Interfaces**

- Consumes: `PrefsSet::{QueryUse, QueryStar, QueryClear}`, `Prefs::queries`, `State::queries`, `QUERY_HISTORY_MAX`, `QUERY_MAX_BYTES`.
- Produces: the three keys, `queries` in `prefs.get`; `pub(crate) fn check_query_length(text: &str) -> Result<(), Failure>` in `prefs.rs` for d3 and e2.

**First step:** the task list, `2026-12-25-bigjson-phase-2y-d2-history.md`.

**Tasks**

*Task 1: the history of the user.* The steps `Use`, `Star`, `Clear` work on either list. The file gets the key `queries`.

| Test (`tests/prefs.rs`) | Input | Result |
|---|---|---|
| `queries_have_a_history_of_their_own` | the same text as a filter and as a query; a star on one | two lists; one star |
| `the_history_of_queries_has_its_limits` | 201 queries; starred ones; texts of 2 MiB together and more | the oldest without a star go first; `query`, "The query history is full. Remove a starred query first." |
| `a_query_that_is_too_long_is_refused` | 256 KiB, one byte more | kept; `query`, "This query is too long" |
| `an_older_program_keeps_the_queries` | a settings file with `queries` and one key that nobody knows | both are there after a change of the theme |
| `the_settings_fit_a_message` | both histories full of control characters | `prefs.get` below 40 MiB |

*Task 2: the session.* The state holds the queries already, and `make_from_open` takes them (s2): this package fills `Histories::queries` in `create_from_open`, and `State::queries` in the two other places that start a session: `create_empty` in `src/session/switch.rs`, and `--session` in `src/server.rs`.

| Test | Input | Result |
|---|---|---|
| `a_new_session_starts_with_starred_queries` (`tests/sessions.rs`) | `--session`; `session.create` with the open files and without | the starred ones only |
| `the_history_of_queries_is_that_of_the_session` | a star in one session, another session, none | as for filters |
| `a_duplicate_has_the_queries` | `session.duplicate` | both |

- [ ] Commits: `feat: keep a history of queries`, `feat: keep the queries of a session`

**Decisions left to the package:** how the two lists share the code of the steps.

**Pitfalls**

- 4 MiB of filters and 2 MiB of queries, each byte six when it is escaped, is 36 MiB: that is why the sum for queries is smaller. The 2 MiB are a private constant beside `HISTORY_MAX_BYTES`.
- `unsaved_steps` must tell the two lists apart.
- A star for a query that is not there does nothing, and writes nothing.

**Done when** all checks pass.

**Model:** Opus. **Needs:** s2, and the seams of 2z. **Branch:** `claude/p2y-d2-history`.

## Package f1a: The language in the demo server

**Goal:** the language runs in TypeScript, and gives the same outputs, errors and columns as the program, from the same cases.

**Read first:** Queries reference, 1 to 14, 16 and 17; `web/src/demo/{query,evaluate,text}.ts`; `web/test/queries/{cases,engine}.ts`.

**Files** (all in `web/`): new `src/demo/queries/{lexer,parser,number,values,run,table}.ts`, `src/demo/query.ts` (`hint` is exported, nothing else), new `test/demo-queries.test.ts`. Must not touch: everything else.

**Interfaces**

- Consumes: the cases, the generated outputs, the protocol types.
- Produces: `write`, `QueryRecord` and `Written` of "The language in the demo server" in "Seams"; and for f1b, from `lexer.ts` and `parser.ts`, the tokens of a text and the tree or the error.

**First step:** the task list, `2026-12-25-bigjson-phase-2y-f1a-demo-language.md`.

**Tasks**

*Task 1: read.* A lexer and a parser of its own, written from the reference and not from the Rust code: only then does a case that both pass say something. The tree has flat chains, as that of "Seams", or a long text ends the page with a full stack. `test/demo-queries.test.ts`: `every error case has its message and its place`, `every other case is read`, `the columns of the cases`, `a long chain is flat` (10,000 links of `+`, `&&`, `??`, `.a` and `.trim()`: read, asked for its columns, and run).

*Task 2: run and write.* The value of a record is not made with `JSON.parse`: numbers keep their digits, integers are `bigint`, a doubled name and the order of names stay.

| Test | Input | Result |
|---|---|---|
| `every case gives its result` | all cases without `error` | `text`, `skipped`, `failed` |
| `the generated outputs are given` | `generated.json` | equal, byte for byte |
| `whole numbers are exact` | the borders of 64 bits | as the reference |
| `a query that never ends is stopped` | the cases of the limits | under a second each |

- [ ] Commits: `feat: read queries in the demo server`, `feat: run queries in the demo server`

**Decisions left to the package:** the shape of the tree, within the rule of flat chains; whether steps of work are counted for the same parts as in Rust (the number need not be equal).

**Pitfalls**

- `new Function` and `eval` are not a way to run a query, not even in the demo: the page's policy forbids them, and the language is another one.
- Patterns are those of the browser. The cases hold only patterns that mean the same in both; the messages for look-around, back-references and flags are found by looking at the text of the pattern.
- `toLowerCase`, `trim`, `split('')`, `length` of JavaScript count UTF-16 units: use `Array.from` where the reference says characters.
- Half a surrogate pair of the record stays in a JavaScript string. It must become U+FFFD when the text is decoded, and stay as it is written when the value is handed on.
- A record is not an object of JavaScript: `__proto__`, `constructor` and `toString` are names like any other. Use a `Map` or a list of members.
- The shipped bundle must not hold the demo: `test/shipped.test.ts`.

**Done when** the four checks in `web/` pass, and every case of the cases file and of the generated outputs is given.

**Model:** Opus. **Needs:** s1, s2, s3. **Branch:** `claude/p2y-f1a-demo-language`.

## Package f1b: Queries in the requests of the demo server

**Goal:** the demo server answers `export`, `export.preview` and `query.analyze` as the program does, and keeps the history of queries.

**Read first:** Queries reference, 12, 14 and 15; "Completion" in package a2 of this plan; "The demo server in phase 2y" in "Seams"; `web/src/demo/{server,sessions}.ts`, `web/src/demo/handlers/{analyze,export,prefs}.ts`; f1a's report.

**Files** (all in `web/`): new `src/demo/queries/analysis.ts`, new `src/demo/handlers/query.ts`, `src/demo/handlers/{cancel,export,prefs}.ts` (in `cancel.ts` only `export.preview` in the list of what can be stopped), `src/demo/{server,sessions}.ts`, new `test/demo-query-requests.test.ts`, `test/demo-{filter,panels,sessions}.test.ts`. Must not touch: f1a's files, `test/demo-stages.test.ts` and `src/demo/{stages.ts,handlers/view.ts,handlers/stages.ts}`, which belong to phase 2z, and everything outside of `src/demo/`.

**Interfaces**

- Consumes: `write` and the reader of f1a; the numbers in `src/demo/limits.ts` (s2).
- Produces: `analyzeQuery` and "The demo server in phase 2y" of "Seams"; `queries` in the open demo session.

**First step:** the task list, `2026-12-25-bigjson-phase-2y-f1b-demo-requests.md`.

**Tasks.** `test/demo-query-requests.test.ts`:

| Test | Input | Result |
|---|---|---|
| `a preview can be stopped` | `cancel` while a preview runs; after its answer | `cancelled`; no error |
| `a preview is the beginning of the export` | the three samples, all four formats | the same bytes; at most 20 outputs, 1,000 records |
| `an export counts its outputs` | a `flatMap`, a filter, the two broken lines | `records`, `skipped`, `failed` |
| `a query that does not parse is refused` | `export`, `export.preview` | `query` with the span |
| `a table without a query uses the fields` | `events` as CSV | the names of the fields of the record itself; `orders.json` at its root is refused with the sentence of the reference |
| `an analysis has colours, columns and offers` | the examples of the reference, 15 | tokens, `columns`, `whole`, completions |
| `queries have a history` | as in d2 | the same |

- [ ] Commits: `feat: analyse queries in the demo server`, `feat: export with queries in the demo server`, `feat: keep a history of queries in the demo server`

**Decisions left to the package:** how the places before the cursor are found in a text that cannot be read.

**Pitfalls**

- The names of a download are those of "The export dialog": `.filtered` or `.export`, then the ending of the format.
- `events` has two broken lines: they stay in an export of JSONL without a query, and go in every other one.
- The view of a stage (phase 2z) is a view with a filter and an empty bar. Ask the view, not the text. After the seams of 2z, `FieldIndexes.forFilter` takes a list of texts, those of the whole chain.

**Done when** the four checks in `web/` pass.

**Model:** Opus. **Needs:** f1a, and the seams of 2z. **Branch:** `claude/p2y-f1b-demo-requests`.

## Package f2: The query field

**Goal:** a field of several lines that colours, completes and checks a query with the answers of the server, and what the session of the page needs for exports.

**Read first:** UI reference, 5 and 19; `web/src/{filterbar,completion,session,files,savestate,bulk}.ts` with their tests.

**Files** (all in `web/`): those of the map. `src/filterbar.ts` is read only. `test/layout.test.ts` lists the style files: `export` is added there. Must not touch: `src/bulk.ts`, `src/demo/`, `src/layout.ts`.

**Interfaces**

- Consumes: the protocol types; in the tests a backend that answers by hand (`test/backend.ts`).
- Produces: "TypeScript: the page" of "Seams".

**First step:** the task list, `2026-12-25-bigjson-phase-2y-f2-query-field.md`.

**Tasks**

*Task 1: the completion list for both.* `test/completion.test.ts`: all tests that are there, unchanged; `a list for a field of several lines` (the list stands below the line of the caret, inside the given element; `↓` opens it only on the last line; `Enter` without a list is left alone; `Tab` without a list leaves the field), `two lists do not meet` (filter bar and field: each its own id and `aria-controls`).

*Task 2: the field.* `test/queryfield.test.ts`:

| Test | Input | Result |
|---|---|---|
| `the text is coloured by the answer` | tokens of three lines, a template, a comment | spans `t-…`; the copy has the same lines as the text |
| `an empty field asks only when it is told to` | the field opens empty; its text is deleted; `Ctrl Space` in it | no request, twice; one, and the list with its offers |
| `an older answer is dropped` | two answers in the wrong order | the newer one; `answer` is `null` in between |
| `an error has its line and column` | an error on line 2; at the end of the text; without a place | `(line 2, column 9)`; after 800 ms, or when the field is left; no place |
| `a refusal of the server stays until the text changes` | `refuse` with and without a span, then a key | shown; gone |
| `the format is asked for again` | `setFormat('csv')` | a new request with `csv`; none when it was `csv` already |
| `a pasted text is one step for the browser` | `put` | `insertText`; `changed` once |
| `a very long text is left plain` | 20,001 characters | no copy, no request, as in the filter bar |
| `names are text` | `<img onerror=…>` in the text, in a completion, in a message | text nodes |
| `lines and columns` | `\n`, `\r\n`, `😀`, the end | as `line_and_column` in the core, with the same examples |
| `it scrolls with its copy` | 30 lines, a long line | both at the same place in both directions |

*Task 3: the session.* `test/session.test.ts`, `test/saved-session.test.ts`:

| Test | Input | Result |
|---|---|---|
| `an export sends its settings` | each field; `guard: true` and `excel: false` | as given; the last two are left out, because they mean nothing new |
| `a query that was used goes into the history` | an export that worked, one that was refused, one that was stopped, one without a query | `queryUse` once, for the first |
| `a newer preview stops the older one` | two calls | `cancel` for the first, which gives `null` |
| `a place keeps its query` | an export in one container, zoom, back; `viewOf`, `placesFor` | the query is there; `session.save` holds it; a draft that was never exported is not sent |
| `queries follow the session` | another session is opened | its queries |

- [ ] Commits: `feat: complete in fields of several lines`, `feat: add a field for queries`, `feat: ask for exports with queries, their previews and their history`

**Decisions left to the package:** how the place of the caret is measured in a `textarea` (a hidden copy, as for the colours, is there already).

**Pitfalls**

- `Session.analyze` has one `#analyzed` for the filter bar. The query needs one of its own.
- `replaceText` uses `execCommand`, which works in a `textarea` too, but a line break in `insertText` is not the same in every browser: test with the real ones in j; here the result of the fallback.
- An `Escape` that closes the list must not reach the dialog.

**Done when** the four checks in `web/` pass.

**Model:** Opus. **Needs:** s2, and the seams of 2z. **Branch:** `claude/p2y-f2-query-field`.

## Package a2: Analysis for the editor

**Goal:** the server says for any text and cursor how it is coloured, what is wrong, what fits next, which columns a table has, and gives the first query from the fields.

**Read first:** Queries reference, 12 and 15; Conditions reference, 13; `src/cond/complete.rs`.

**Files** (all in core): those of the map. Must not touch: `src/query.rs`, `src/query/{parser,lexer,columns,run,value,outputs}.rs`, `src/cond/`. If `query.rs` lacks a `pub use`, tell b's session through the coordinator.

**Interfaces**

- Consumes: `tokens`, `shape`, `compile`, `columns` of a1; `Profile`; `cond::{Completion, CompletionKind, Token, TokenKind, Kind, type_name, percent, quoted, share_text}`.
- Produces: `analyze`, `from_fields`.

**Completion** (s1 writes this into the reference, 15). Only the text before the cursor counts. The typed part is the word that touches the cursor, or what stands since the last quote inside a text; it is replaced and filters the list, without regard to case: first what begins with it, then what holds it after a `_`, a `-` or a change from a small to a capital letter. An offer that equals the typed part is left out. At most 100 offers.

| Place | Offers, in this order |
|---|---|
| the text is empty | `query`: the query from the fields, with the label `Start from the fields`, when there is one; `$.map(r => `, `$.filter(r => ` |
| behind `$.` or a step and `.` | the three steps: `map(`, `filter(`, `flatMap(`, kind `method` |
| behind `x.` or `x?.` | the members of `x` that are known, kind `field`, with type and share as in Conditions, 13.3; then the methods that fit its kinds, with their signature, kind `method`. For an object there are no methods |
| inside `x["` | the members |
| where a value can stand | the names that hold there, the inner ones first, kind `field`, detail `record`, `item`, `position` or `result so far`; `$line`, `$bytes`, and in an object container `$key`, kind `record`; the functions of L8, kind `function` |
| behind `==`, `!=` and a member that is known | first the values of the profile, as in Conditions, 13.3, then as above |
| the second argument of `is(` | the kinds, with quotes, kind `type` |
| the first argument of a method that takes a function | `x => `, kind `query`, with a name that is free: `x`, `y`, `z` |
| inside a comment, a text, a number, a pattern | nothing |

What is known of `x`: the name of the first step is the record of the profile; `r.a.b` its fields; the name in `r.items.map(x => …)`, and in the other methods that take a function, the items of `r.items`; behind a `.map(r => ({…}))` the members of that object, each with what is known of its value; the result of `filter`, `find`, `slice`, `at`, `concat` what is known of the receiver or its items. For anything else nothing is known: then all methods are offered and no member. A member whose name is no word is put in as `["user-agent"]`, and the `.` before it is replaced.

**First step:** the task list, `2026-12-25-bigjson-phase-2y-a2-analysis.md`.

**Tasks.** `tests/queries_analysis.rs`:

| Test | Input | Result |
|---|---|---|
| `every_place_has_its_offers` | each row of the table, with a profile of `events` | labels and `insert` in order; the text with the offer put in is what is meant |
| `offers_follow_the_steps` | `$.map(r => ({a: r.user})).map(x => x.a.` | the fields of `user` |
| `items_of_a_list` | `$.flatMap(r => r.items.filter(i => i.qty > 1).map(i => i.` | the fields of `items[]` |
| `a_name_that_is_no_word` | `r.us` with the field `user-agent` | `["user-agent"]` in place of `.us` |
| `an_offer_can_be_taken` (proptest) | random queries cut at every place, each offer put in | the text has no new error before the place |
| `a_long_text_fits_the_stack` | the longest text of `a+a+…`, of `r.a.a…`, and 256 KiB of `(` | an answer, on a thread with `STACK_BYTES` |
| `an_unfinished_text_has_colours` | each case of the cases file, cut at every place | tokens in order, never a panic |
| `the_error_is_that_of_the_reader` | all cases, with and without a table | as `compile` and `columns`; `None` for a blank text |
| `a_query_from_the_fields` | profiles with 1, 3 and 4 fields, `user-agent`, `__proto__`, a name with quotes and a line break, `items[].price`, `user.id`; none; 1,001; 1,000 with names of 200 bytes | the texts of L11; each compiles and gives the columns; the three errors |
| `whole_records` | `r => r`, `{...r}`, `Object.keys(r)`, `r[x]`, `r == 1`, `{...r.a}`, `"a" in r` | `false`, `true` four times, `false`, `true` |

- [ ] Commits: `feat: make a query from the fields`, `feat: analyse a query for the editor`

**Decisions left to the package:** how the text before the cursor is read when it does not parse (the tokens and a stack of open brackets are enough; the parser must not be bent for it).

**Pitfalls**

- 10,000 fields and a request for each key: the profile is walked once for each request at most, and the goal is under 5 ms.
- The names of a file are untrusted, and `from_fields` writes them into a text that is read again: escapes are those of a text in `"…"`.

**Done when** all checks pass, and the report has the time of `analyze` with 10,000 fields.

**Model:** Opus. **Needs:** a1. **Branch:** `claude/p2y-a2-analysis`.

## Package b: Running a query

**Goal:** a query gives for each record exactly the outputs of the reference, within its limits, and fast enough for an export of any size.

**Read first:** Queries reference, 4 to 10, 14 and 16; 11a, "What is read"; `src/cond/{eval,value,watch,number,search}.rs`, `src/scan/pick.rs`.

**Files** (all in core): those of the map. Must not touch: `src/cond/`, `src/query/{lexer,parser,columns,analysis}.rs`, `src/table.rs`, `src/save/`, `src/pass/`.

**Interfaces**

- Consumes: the tree (a1); `Form`, `json_text` (c); `Maker`, `Made`, `export_made` (d1); `scan::{Picker, decode_string}`; `cond::{Number, Val, Watch, read, equal, order, is_of_kind}`.
- Produces: `Query::run`, `Outputs`.

**How it works.** When a query is read, the places in it that begin with the record are gathered: `r.a.b`, `r["a"]`, `r[0]`, in all steps that still see the record itself. `Picker` finds them all in one walk over the text, which also says whether the record is valid. A value is a `Value::Json` with its bytes until something looks inside it; then its children are read with `scan`, one level at a time. Only a query with `needs_whole_record` walks the members of the record itself.

**First step:** the task list, `2026-12-25-bigjson-phase-2y-b-running.md`.

**Tasks**

*Task 1: all cases.* `tests/queries.rs`: `every_case_gives_its_result`: all cases without `error`, through `compile`, `Outputs` and `export_made` on the lines of the records, with 1 and with 3 threads: the bytes, `skipped`, `failed`. Those for which `is_all` is true go through `export` instead; there is no such case for a table. `the_generated_outputs_are_given`: `generated.json`. This is acceptance point 2 for the program.

*Task 2: the parts.* In `src/query/run/`:

| Test | Input | Result |
|---|---|---|
| `only_the_named_fields_are_read` | `r.a`, `r.a.b`, `r["c"][0]`, the same twice, in two steps, behind a `map` | the paths that the picker gets, each once |
| `a_side_that_is_not_needed_is_not_run` | `a && b`, `a \|\| b`, `a ?? b`, `c ? a : b` with a part that would break a limit | no `Failed` |
| `raw_and_made_values_are_one` (proptest) | a value as JSON of the record, through `JSON.parse`, and built from literals; every method, function and operator on it | the same output each time, but for digits and escapes that were made |
| `equal_as_conditions_say` (proptest) | random pairs of JSON values | `r.a == r.b` is `a == b` of `cond`, except when both are missing |
| `kinds_as_conditions_say` (proptest) | random values, all 18 kinds | `is(r.a, "K")` is `a is K` |

*Task 3: limits.*

| Test | Input | Result |
|---|---|---|
| `each_limit_fails_the_record_only` | steps, output, depth, each just below and just above by a factor of 3; the next record is a plain one | `Done`, `Failed`; the next one is done |
| `what_was_made_is_taken_back` | `flatMap` whose 1,000th item breaks a limit | nothing of the record in `out` |
| `a_large_record_that_is_handed_on` | a record of 63 MiB with `r => r`; one above 64 MiB | written; `Failed` without being read |
| `it_can_be_stopped` | a slow pattern on 20 MiB, two loops, a text of 30 MiB; the signal set after the start | `Cancelled` within a second in a debug build |
| `memory_of_one_record` | `reduce` that doubles a text, and one that doubles a list; `split("")` of 60 MiB; `[...a, x]` in `reduce` over 10,000 items and over 1,000 | below 1.5 GiB, measured on Linux; `Failed` but for the last one |
| `a_long_chain_runs` | 20,000 links of `+`, `&&`, `??`, `.a`, `[0]`, `.trim()` and 2,000 steps, in a debug build | done, on a thread with `STACK_BYTES` |
| `one_heavy_record_at_a_time` | four threads, and records that each make 300 MiB, the first one held at a gate beyond its 64 MiB; then the signal | the other three wait at 64 MiB; records that need less go on; after the signal nobody waits |
| `deep_values_fit_the_stack` | a list of 100,000 levels in the record: compared, spread, written; 1,000 made levels | done, on a thread with `STACK_BYTES` |

*Task 4: speed.* `benches/query.rs` on 400 MiB of `events`, through `export_made`: `$.map(r => ({time: r.ts, who: r.user.id, level: r.level}))`, `$.map(r => r)`, `$.map(r => ({...r, x: 1}))`, the example of 11a, a CSV of six fields; against `export` without a query; on 1, 3 and all threads.

- [ ] Commits: `feat: run a query on a record`, `feat: hold a query to its limits`, `feat: make the outputs of a query for an export`

**Decisions left to the package:** whether the tree is run as it is or first turned into a flatter form; where steps are counted, within the reference, 14.

**Pitfalls**

- `Number::written("+5")` gives a wrong number, 2515: it expects the text of a JSON number. `Number(x)` takes the `+` away first; `"+5"`, `".5"`, `"5."` and `"007"` are cases.
- `Watch::scans` counts at most 4 MiB of a text, whatever its length: `==` on two texts of 60 MiB costs about 4,100 units. Charge the whole length before you compare or search.
- The lock for a heavy record (L12) is taken in `make` and given back before `make` ends, never while the writer is waited for. Who waits for it looks at the signal.
- `$line` without a number: `export_made` waits for it, and a preview gets only records that have one. `None` there is a fault of the caller; the value is then not there.
- `Math.round` of Rust goes away from zero at a half. And `(x + 0.5).floor()` is wrong for `0.49999999999999994`.
- `JSON.stringify`, `String`, a template and `join` give `json_text` no more bytes than steps are left for, at 32 bytes each.
- Counting must come before the work: the length of `padStart(1e9)` is known before a byte is made.
- The tree is flat where a text is long: go over a chain with a loop.
- `Rc` chains of made values are dropped by recursion. The limit of 1,000 levels must hold while a value is made, not when it is written.
- A value from `JSON.parse` keeps its whole text alive: `split` or `slice` of it must not copy it for each part.
- A doubled name: `Picker` takes the last one, and `Object.keys` the first place. Both are cases.
- `to_uppercase` can make a text longer.
- In a filter step the record is not built, and what the later steps need is picked already: with a rare match this costs a little. Measure before you split it.

**Done when** all checks pass, the property tests have run once with 100,000 cases, and the report has the table of task 4. Goal on 3 threads and more: the first query takes no more than one and a half times as long as `export` without a query.

**Model:** Opus. **Needs:** a1, c, d1. **Branch:** `claude/p2y-b-running`.

## Package f3: The export dialog

**Goal:** everything of UI reference 19.

**Read first:** UI reference, 1, 3, 5, 7 ("Bulk edit") and 19; `web/src/bulk.ts` with its tests; `web/src/layers.ts` and `web/src/filterbar.ts` (read only); the demo with `npm run dev`.

**Files** (all in `web/`): those of the map. In `src/help.ts` one line for `Ctrl Enter`. In `contract/contract.test.ts` one call, in `a download has the name that the page suggests`: `suggestedName(name)` becomes `suggestedName(name, 'jsonl', true)`, or `npm run typecheck` fails; the rest of that file is j's. Must not touch: `src/queryfield.ts`, `src/completion.ts`, `src/session.ts`, `src/demo/`.

**Interfaces**

- Consumes: `queryField`, `Session.{exportMatches, previewExport, analyzeQuery, queries, starQuery, clearQueries, draftQuery}`, `Place.{queryDraft, query, profile, count}`.
- Produces: `suggestedName` as in "Seams", in `src/paths.ts`.

**What the seams of phase 2z leave in `openExport`, and what the new dialog keeps:**

| The view | Title | Lines at the top |
|---|---|---|
| all records (`place.filter === null`) | `Export records` | `All records` |
| a filter, no stage | `Export matching records` | `Where <filter>` |
| a stage, empty bar | `Export matching records` | `In <chain>` |
| a stage and a filter | `Export matching records` | `In <chain>`, then `Where <filter>` |

The line `In <chain>` is `p.where-line.stage-line`, and its text comes from `wayTo` and `labelOf` of 2z's `stages.ts`. Whether a view is filtered is asked with `place.filter !== null`, and whether there is a line `Where` with `place.filter.text !== ''`. The test `the export says in which stage it is` in `bulk.test.ts` stays as it is.

**First step:** the task list, `2026-12-25-bigjson-phase-2y-f3-dialog.md`.

**Tasks.** `test/bulk.test.ts`. The tests of phase 2 stay, but for their titles, the calls that open the dialog, and two expectations: `the button waits for a match` has the button enabled without a filter, and `the format changes the extension` finds four formats and the new names.

| Test | Input | Result |
|---|---|---|
| `every list can be exported` | no filter; a filter with matches; one with none; no file | enabled, enabled, disabled, disabled; title and first line as in UI reference 19 |
| `a query is sent with its settings` | a query, `csv`, `Write null`, both switches | the fields of `export`; nothing that is at its default |
| `a table shows its switches` | the four formats, with and without a query | the switches and the choice for missing values as in the reference |
| `the value must be JSON` | `Write this value` with `abc`, `"abc"`, empty | the message and a disabled `Export`; sent as JSON text; disabled |
| `the ending follows the format` | each format, a path with another ending, a path that was changed by hand | `.csv` and so on; a name that does not end in one of the five endings stays |
| `the name says what it is` (`test/paths.test.ts`) | `events.jsonl`, `a.b.json`, `.hidden`, a name without an ending; each format; filtered or not | `events.filtered.csv`, `events.export.jsonl`, `a.b.export.json` and so on |
| `a stage is a filtered list` | a view with a filter and an empty bar | the title, `.filtered` and the count of a filtered list; no `Where` |
| `the preview follows the typing` | five keys within 300 ms; an answer that comes late | one request; the newest one is shown |
| `a wrong query keeps the last preview` | an error in the answer | dimmed; no request; `Export` and `Download` are disabled |
| `the preview says what it saw` | the examples of the reference, with each `end` | the lines below it; after `time` one more request when the count has moved, none when it has not; for a table without a query one more when the profile has changed |
| `a refusal of a query goes to the field` | `export` answers `query` with a span | `refuse`; the dialog stays |
| `starting from the fields` | no profile yet, one without fields of the record itself, one with fields; a click, with an answer that has the completion `query`, that has none, that is `null`; a text that is there already | disabled, disabled, enabled; one `analyzeQuery('', 0, …)` for the click and none before it; put in, the sentence, nothing; replaced, and `Ctrl Z` brings it back |
| `the queries that were used` | none, three, one with a star; click; `Clear history` | as the history of filters |
| `the draft stays` | text, `Cancel`, open again; another container; after an export | the draft; its own; the query |
| `the sentence at the end` | the numbers of the reference | the wordings |
| `enter with a modifier exports` | `Ctrl Enter` in the field, in `Write to`; with `readOnly`; while it is disabled | `Export`; `Download`; nothing |
| `closing takes everything along` | close while a preview runs and a list is open | `cancel`; no listener, no list is left |
| `the notes` | `whole`; a table without a query, with a sample that is whole and one that is not | the texts |

- [ ] Commits: `feat: export every list, also without a filter`, `feat: add the query and its preview to the export dialog`, `feat: offer the queries that were used`

**Decisions left to the package:** the layout of the form at widths between 480 and 640 px, within the dialog of UI reference 1.

**Pitfalls**

- Everything in the preview comes from a file: one text node.
- The dialog closes when the filter or the file changes (`isCurrent`). The draft must be kept before that.
- A preview while an export runs would wait for a place: none is asked for then.

**Done when** the four checks in `web/` pass, and the dialog was looked at in the demo in both themes at 1,400, 900 and 380 px, with all four formats, and gone through by keyboard alone; the report says what differs from the sketch.

**Model:** Sonnet. **Needs:** f1b (and so f1a), f2, and the seams of 2z. **Branch:** `claude/p2y-f3-dialog`.

## Package d3: Queries in the server

**Goal:** `export`, `export.preview` and `query.analyze` work for every view, whatever happens to the view, the file and the filter meanwhile.

**Read first:** 11a, "Protocol"; spec, 12 (`export`, `cancel`, `analyze`) and 14a, "Switching"; `src/session/{export,filter,analyze,requests}.rs`, `src/files/{profiles,passes,conditions}.rs`, `src/server/work.rs`.

**Files** (all in `crates/bigjson/`): those of the map. Must not touch: `src/cli.rs`, `src/main.rs`, `src/prefs.rs`, `src/saved_sessions/`.

**Interfaces**

- Consumes: `query::{compile, is_all, from_fields, analyze, Outputs}`, `Form`, `export_made`, `export_to`, `first_outputs`; `check_query_length` (d2).
- Produces: the three requests; "What the page and the command line share" for e2; `CompiledFilter`, `CompiledFilter::new` and `Filter::open` as `pub(crate)`; and for e2 also

```rust
// files/profiles.rs
impl Files {
    /// The profile of a container that holds all that a sample can: waits while it is
    /// taken, and for the better one when the first is provisional.
    pub(crate) async fn final_profile(&self, track: &Track) -> Result<Arc<Profile>, Failure>;
}
```

**First step:** the task list, `2026-12-25-bigjson-phase-2y-d3-server.md`.

**Tasks**

*Task 1: one way to export.* `Records`, `EveryRecord` and the choice move from `session/export.rs` to `export.rs`. Without a query, or with `$`, JSONL and JSON go the old way (`export_to`); all else through `export_made`, with `files::threads()` threads. `Filter` keeps the name, the test and the revision of its pass beside its hold. `Taken::matching(files, track, filter)` opens the pass again with them, `files.passes().open(track, name, test, rev, news)`, and calls `stop_counting` on its new hold at once: an export needs no count, and a pass that nobody else counts must not go on for it. `Watched` becomes the function `before_finish`: it waits at `flush_gate`, and refuses when the target was opened here meanwhile. For `export_to` a wrapper around the matches calls it after the last record, as today.

| Test (`tests/export.rs`; those that are there stay, but `an_export_as_a_download` expects `my.data.export.jsonl` for the view without a filter) | Input | Result |
|---|---|---|
| `a_query_writes_its_outputs` | a file and a filter, all four formats, to a path and as a download | the bytes; the numbers |
| `every_setting_reaches_the_file` | `missing` three times, `guard` three times, `excel` | the bytes |
| `a_dollar_is_no_query` | `$`, ` `, `// all`, for JSONL with a broken line | the same bytes as without `query`; the broken line is there |
| `a_table_without_a_query` | JSONL, a list in a document, a document whose profile is provisional (a hook), an object container, records without a field | the columns of the final profile; the two sentences |
| `records_that_fail_are_counted` | a record above 64 MiB; one that breaks a limit | `failed` and `firstFailed` |
| `the_filter_is_applied_first` | a filter that is counted, half counted at a gate, stopped, and with a field index | the same bytes each time; with a counted one no record that does not match is read, as the `PassGate` tells |
| `every_record_gives_a_line` | `$.map(r => r)` as JSONL, on a file with 7 broken lines, without a filter and with one that matches some of the broken ones too | as many lines as the count of the view, less `skipped`. Acceptance point 6 |
| `a_target_that_was_opened_is_kept` | the target is opened here while an export with a query waits at `flush_gate`; the same without a query | `write_failed`, "… is open here. Choose another name."; the file is as before |
| `the_name_of_a_download` | with and without a filter, all formats | `x.filtered.csv`, `x.export.jsonl` |
| `the_view_may_close_meanwhile` | `view.close` at a gate; another filter in the same tab | the export goes on |
| `a_query_export_can_be_stopped` | `cancel`; `session.open` with `force`; the end of the server | `cancelled`, no file; as for exports of phase 2 |

*Task 2: refusals.*

| Test (`tests/queries.rs`) | Input | Result |
|---|---|---|
| `a_wrong_query_is_refused_before_a_file_is_made` | an error on line 2; a table without columns; two columns with one name; above 256 KiB | `query` with span, span, span, none; the folder is empty |
| `a_missing_value_that_is_no_json` | `{"value":"nul"}` | `bad_request` |
| `read_only_and_roots_hold` | `--read-only` with a path; a path outside of `--root` | `read_only`, `outside_root`, with a query as without |

*Task 3: the preview.* The `Matching` that d3 gives to `first_outputs` waits for the next match as long as the 2 seconds last, and then says `Ok(None)`. `first_outputs` then reports `is_all`; d3 knows better and answers `end: time`. When the query reads `$line`, the same `Matching` hands a record out only when its number is known, and waits for that within the same time. A preview of a table without a query uses the profile as it is, also a provisional one: `final_profile` can wait for the whole index, and only the export waits for it.

| Test | Input | Result |
|---|---|---|
| `a_preview_is_the_beginning` | all formats, with and without a query, with a filter | the bytes of the export up to there |
| `a_preview_of_a_rare_filter` | a match at the end of 30 chunks, the pass at a gate | an answer after 2 seconds of the test's clock with what is there, `looked` 0, `end` `time`; after the gate, the match and `all` |
| `a_preview_with_numbers` | `$line`, with the index held at a gate before the first match | an answer when the time is up, with `end` `time`; never a wrong or a missing number; after the gate the numbers |
| `a_preview_of_a_table_without_a_query` | a profile that is provisional, one that is not there yet | its fields; an empty text with `end` `time` when the 2 seconds are up |
| `a_newer_preview_ends_the_older_one` | three at once in one tab; one in another tab | `cancelled` twice; two answers |
| `a_preview_takes_no_place_of_an_export` | two exports at a gate | the preview is answered |
| `a_preview_can_be_stopped` | `cancel` | `cancelled` |

*Task 4: the analysis.* `a_query_is_analysed`: colours, error, offers from the profile, `columns` and `whole` for `csv`; without a profile; in an object container `$key`; a container that is gone. `an_analysis_of_a_query_leaves_the_filter_bar_alone`: `analyze` and `query.analyze` in one tab at once: two answers. `a_long_analysis_is_cut`, as for `analyze`.

- [ ] Commits: `refactor: share the export between callers`, `feat: export with a query`, `feat: show the beginning of an export`, `feat: analyse queries`

**Decisions left to the package:** whether `query.analyze` runs on the `READERS` of conditions (recommended, with a slot of its own for each tab in `typing`); how many previews run at once (at most 4 for all tabs).

**Pitfalls**

- After the seams of phase 2z, `CompiledFilter::new` takes a `Chain` in place of a text. `CompiledFilter::new(files, work, chain, list)`: a view has its filter already, also that of a stage; a new one is `Chain::of(text, Vec::new())?`, which is `None` for a blank text.
- Nothing in a `Filter` holds the `Files`: they hold the hub, the hub the view, and the view the filter, and nothing would ever be let go. That is why `matching` gets them as a parameter.
- A `Filter` gives its hold away when the view ends. `Taken::matching` keeps an `InUse` and the `Placed` condition: the `Slot` alone does not hold it. A query of 16 large patterns is up to 160 MiB: it is compiled once for an export and dropped with it.
- `ByCondition` lets go of its condition at the end of a chunk (`ChunkEnd`, `is_walking`), which the track counts for its own walks. The threads of `export_made` walk through the `Track` as well: check that it holds for them.
- The index has to run beside `export_made`; today `answer` waits until all records are known when there is no filter. With `export_made` it need not.
- `$line` waits for the index. A file that is closed meanwhile must end the export, not leave it waiting.
- `note_change` after `Changed`, as today.

**Done when** all checks pass, and by hand with a file of 2 GiB from `cargo xtask gen` (deleted afterwards): the time of an export with three fields against one without a query, and the resident memory of both.

**Model:** Opus. **Needs:** a2, b, c, d1, d2, and the seams of 2z. **Branch:** `claude/p2y-d3-server`.

## Package e2: `bigjson export`

**Goal:** the command of 11a, "On the command line": the same bytes as the page, for scripts and pipes.

**Read first:** 11a; spec, 13 and 14 "Standard input"; `src/server/program.rs`, `src/pipe.rs`, `tests/start.rs`, `npm/launcher/bin/bigjson.js`.

**Files** (all in `crates/bigjson/`): those of the map. Must not touch: `src/cli.rs`, `src/session/`, `src/files/`, `src/prefs.rs`.

**Interfaces**

- Consumes: `Command`, `ExportOptions` (e1); `Settings`, `Plan`, `Taken`, `Files::final_profile` (d3); `CompiledFilter`, `Filter::open`, with `Chain::of(text, Vec::new())?` of phase 2z; `Containers::find`; `cond::field_path`; `query::line_and_column`.
- Produces: `pub fn run_export(options: ExportOptions) -> ExitCode` in `src/export/command.rs`, handed on by `lib.rs`. From `src/server/program.rs` it uses `printable`, `complain`, `Interrupts` and the panic hook, which get `pub(crate)` and nothing else.

**What it does, in this order.**

1. It reads `--query-file` (UTF-8, a mark at its start is passed over, at most 256 KiB), the query, `--missing` and the filter. Something wrong: code 2, before the file is opened.
2. The format: `--format`, or the ending of `--out` (`.jsonl`, `.ndjson`, `.json`, `.csv`, `.tsv`, in any case), or `jsonl`.
3. `-`: standard input is copied to a file in the folder of copies to its end, as `--from-pipe` does outside of a session, and that copy goes when the command ends. **D25.** With a terminal as standard input: code 2, `Nothing is piped into bigjson. For example: kubectl logs my-pod | bigjson export - --query '…'`.
4. It opens the file with the cache, unless `--no-cache`, and the list of `--in`. That is a path of names, as `field_path` reads it, in a JSON document: `orders`, `data.orders`, `."odd name"`. Positions, `[]`, a file of lines, and a path that leads to no list or object: code 2 with a sentence.
5. It refuses `--out` when it is the file that is read, under any name: code 1, `NAME is the file that is read. Choose another name.` When it exists without `--overwrite`: code 1, `NAME exists. Add --overwrite to replace it.`
6. It writes. When the error output is a terminal, it shows there `Exporting 40%`, at most 5 times a second, and wipes it at the end.
7. It ends with one sentence on the error output, also when that is no terminal: `Wrote 1,204 records.` · `Wrote 1,204 records. Left out 3 broken ones.` · `Wrote 1,204 records. Left out 3 broken ones and 2 that the query could not finish: the first is record 17.` For a table without a query and a sample that is not whole, before it: `The columns are the fields of a sample. Name them with --query to be sure.`

| Code | When |
|---|---|
| 0 | Done, also with records that were left out; the reader of standard output has stopped |
| 1 | The file, the copy or the target cannot be read or written; the file changed; Ctrl+C or another signal: `Stopped. Nothing was written.`, or without `--out` only `Stopped.` |
| 2 | A wrong option, filter, query, `--missing`, `--in` or `--query-file`: `--query: Unknown name "x". (line 1, column 19)` |

**First step:** the task list, `2026-12-25-bigjson-phase-2y-e2-command.md`.

**Tasks.** `tests/export_command.rs`, with the real program as `tests/start.rs` starts it:

| Test | Input | Result |
|---|---|---|
| `it_writes_to_standard_output` | a file of lines and a document, each format | the bytes; only the sentence on the error output |
| `the_page_and_the_command_write_the_same` | 12 pairs of filter and query with settings, each format; the server in the test against the program | equal files. Acceptance point 4 |
| `the_format_follows_the_name` | the endings, `.CSV`, `.txt`, with and without `--format` | as in step 2 |
| `standard_input_is_exported` | lines, a document, nothing, a pipe that is slow | the outputs; the copy is gone afterwards, also after a kill of the writer |
| `a_list_inside_a_document` | `orders`, `data.orders`, `."a.b"`, `orders[0]`, `nothing`, `name` (a text); a file of lines | exported three times; code 2 four times |
| `what_is_wrong_is_told_with_its_place` | a filter, a query, a query file with an error on line 3, `--missing nul`, a table without columns | code 2; option, message, line and column; no file is made |
| `an_existing_file_is_kept` | `--out` on a file that is there; with `--overwrite`; on the input itself, by a link and by another name | code 1; replaced; code 1, untouched |
| `head_ends_it_quietly` (Unix) | standard output closed after one line | code 0, nothing on the error output |
| `a_full_disk` (Linux) | `/dev/full` as standard output | code 1, the reason |
| `a_signal_leaves_nothing` (Unix) | SIGINT in the middle, held by a slow pipe as input | code 1; no target, no temporary file, no copy |
| `broken_and_failed_records_are_told` | 3 broken ones, one above the limit | the sentence; code 0 |
| `names_do_not_reach_the_terminal_as_they_are` | a file name and a query with escape sequences | without control characters |
| `it_starts_no_server` | while it runs | no port is bound, no session and no recent file is written |
| `the_launcher_hands_it_on` (`npm/test/launcher.test.mjs` is not yours: by hand) | `node npm/launcher/bin/bigjson.js export …` | the same output and code |

- [ ] Commits: `feat: export from the command line`, `feat: export what is piped in`, `feat: end an export cleanly on signals and closed pipes`

**Decisions left to the package:** whether it uses `Files` in a runtime of its own (recommended: the cache, kinds, containers, the profile and the passes are there) or the core alone; how standard output is written on Windows without changing line ends.

**Pitfalls**

- The panic hook of `program.rs` belongs here too: the text of a panic can hold a part of a record.
- Standard output is buffered by the writer already, and `LineWriter` around it would flush for each line: write through a `File` of the handle or a large buffer, and flush before the sentence.
- `Files::new` watches files and starts profiles. The hook `no_watcher` shows how to go without; a profile is only needed for a table without a query.
- A filter that is given as `--filter ""` is none, and `Chain::of` says so.
- `CompiledFilter::new` wants a `List`, the place that a view shows, with the number of its tab. Here there is no tab: make one with the tab 0, the file and the container. It only tells whose room is given back first.
- Drop the `Filter` as soon as `Taken::matching` has returned. `Taken` stops the count of its own hold only; the hold of the `Filter` from `Filter::open` still counts, and the pass would then test each chunk beside the export, so that much work is done twice.
- `Taken::write` calls `progress` for every format, also without a query, and `before_finish`, which has nothing to refuse here: step 5 has looked at the target.

**Done when** all checks pass, on Linux, and `cargo clippy` for Windows and macOS targets if they are installed. By hand: `bigjson export` of 2 GiB into `| head -1`, `| wc -l` and `--out`.

**Model:** Opus. **Needs:** d3, e1. **Branch:** `claude/p2y-e2-command`.

## Package j: Joining

**Goal:** the program, the demo server, a JavaScript engine and an independent reader agree; the real page works in three browsers; each acceptance point is checked or handed to the owner with exact steps.

**Read first:** 11a; spec, 18 and 19 (phase 2y); "Acceptance" and "Spec coverage" below; the reports of all packages; `web/contract/servers.ts`, `web/e2e/program.ts`.

**Files**

- Change: `web/contract/{contract.test.ts,servers.ts}`, `web/e2e/{program,page}.ts`, `web/e2e/{export,keys,safety,sessions}.spec.ts`, `README.md`
- Create: `web/contract/queries.test.ts`, `web/e2e/queries.spec.ts`
- In `web/e2e/keys.spec.ts` you add one test for `Ctrl Enter`; phase 2z has its keys in a file of its own. The README is changed by both phases: start its commit from a `main` that has the other one, if that is there.
- May mend: any file, when one of your tests shows a fault that lies between two packages, but **ask the coordinator first**: a package of phase 2z may be at work in that file. Each such change is a commit of its own and is named in the report. A fault that needs a new design goes back to the coordinator.

**First step:** the task list, `2026-12-25-bigjson-phase-2y-j-joining.md`.

**Tasks**

*Task 1: four that must agree.* `web/contract/queries.test.ts`; the program is `bigjson export`:

| Test | Input | Result |
|---|---|---|
| `the program and the demo write the same` | 2,000 `events` and `orders`, 40 queries, all formats and settings | equal bytes and numbers |
| `the program writes what JavaScript makes` | the same files without their broken lines, 30 of the queries that the reference calls equal, through `runInEngine` | equal lines. Acceptance point 2 on real data |
| `new random queries agree` | 200 queries of `generateCases` (s3) with a seed of this run, which is printed | equal |
| `an analysis of a query is equal` | 25 texts with cursors, for `jsonl` and `csv` | tokens, error, columns, `whole`, labels |
| `a preview is equal` | 10 queries | equal |
| `tables are read back` | CSV and TSV with texts that hold every special sign, made of the outputs as JSONL, with the guard off (it changes texts), and once with it on, where the reader takes the `'` away | a reader in Python (`csv` of the standard library, started with `python3 -I`), and the reader of the test for TSV, give the values. Acceptance point 5 |
| `a name of an export is equal` | the four formats, with and without a filter; the test for the names of downloads that is there gets them too | the program, the demo and `suggestedName` give one name |
| `the history of queries is equal` | use, star, clear, a session | equal |

*Task 2: end to end.* `queries.spec.ts`, with the real program:

| Test | Steps | Result |
|---|---|---|
| `writes a query with completion` | `Export…` without a filter; type `$.map(r => ({id: r.use`; accept; look at the preview | `user`; the outputs |
| `exports a table for a spreadsheet` | filter, `Start from the fields`, CSV, `For Excel`, a path | the file; its first bytes; the line of names |
| `shows where a query is wrong` | an error on line 2 | line and column; `Export` is disabled |
| `keeps queries in a session` | export, stop, start with `--session` | the query stands in the field; it is in the history |
| `stops an export with a query` | 2 GiB, `Cancel` | no file |
| `is used by keyboard alone` | everything of the dialog | each control is reached; `Tab` leaves the field |
| `names in a preview are text` (`safety.spec.ts`) | HTML in names, values and in the query | shown as text; no violation of the policy |
| `fits a narrow window` | 380 px | nothing overlaps or is cut |

*Task 3: ten gigabytes.* A file from `cargo xtask gen`, deleted afterwards: `bigjson export` without a query, and with `$.map(r => ({time: r.ts, who: r.user.id, level: r.level}))`, each three times to `--out`, with the file in memory where it fits and read from the disk; the greatest resident memory of 1 GB, 5 GB and 10 GB.

*Task 4: README.* `bigjson export` with five examples; the language in 20 lines, with a link to the reference; what differs from JavaScript in one paragraph; the guard; that a table without a query takes its columns from a sample.

- [ ] Commits: `test: compare queries in the program, the demo and JavaScript`, `test: export with queries end to end`, `docs: describe queries in the README`

**Pitfalls**

- `python3` is there in cloud sessions and on macOS; on a machine without it the test is skipped with a line that says so.
- Line ends of CSV survive only when files are read as bytes.
- The three browsers put line breaks into a `textarea` in different ways: the undo after `Start from the fields` is tested in each.

**Done when** `npm run contract` and `npm run e2e` pass in three browsers, run on the machine of the session, and every row of "Acceptance" has a result.

**Model:** Opus. **Needs:** all others. **Branch:** `claude/p2y-j-joining`.

## Acceptance

The commands run at the root of the repository, after `npm ci` and `npm run build` in `web/` and `cargo build --release -p bigjson -p xtask`.

| Point (spec, section 19, phase 2y) | In a cloud session | Not possible there, and who checks it |
|---|---|---|
| **1.** Every case passes, in the program and in the demo server | `every_error_case_has_its_message_and_its_place`, `the_columns_of_the_cases` (a1), `every_case_gives_its_result` (b); `every case gives its result` and `every error case has its message and its place` (f1a) | nothing |
| **2.** Outputs equal those of a JavaScript engine | The engine is Node, which runs the web tests. `every case for JavaScript gives its result there` (s1), `the generated outputs are those of the engine` (s3) make the outputs; `the_generated_outputs_are_given` (b) and `the generated outputs are given` (f1a) compare both implementations with them; `the program writes what JavaScript makes`, `new random queries agree` (j) do it again with the finished program | nothing |
| **3.** 10 GB with three fields: at most one and a half times as long, memory does not grow | `memory_stays_bounded` (d1); the benchmarks of d1 and b; j, task 3 | The feel on a real computer. **The owner:** `cargo xtask gen --dataset events --size 10GB --out target/gen/10g.jsonl`; then `time target/release/bigjson export target/gen/10g.jsonl -o target/gen/a.jsonl`, and `time target/release/bigjson export target/gen/10g.jsonl --query '$.map(r => ({time: r.ts, who: r.user.id, level: r.level}))' -o target/gen/b.jsonl`. Expected: the second takes at most one and a half times as long |
| **4.** The page and the command line write the same bytes | `the_page_and_the_command_write_the_same` (e2) | nothing |
| **5.** CSV and TSV are read back by an independent reader | `a_table_comes_back` (c), `tables are read back` (j), both with the guard off: it changes texts on purpose, and `the_guard` (c) tests it alone | **The owner:** open a CSV with `For Excel` in Excel or Numbers: umlauts are right, a cell that began with `=` shows its text |
| **6.** `$.map(r => r)` gives as many lines as the count, less the broken records | `every_record_gives_a_line` (d3): the number of lines against the count of the view less the broken ones | nothing |

## Spec coverage

Each sentence of 11a, in its order.

| 11a | What | Package and task |
|---|---|---|
| Opening | A query writes some fields, other names, another structure, one output for each item | b 1; c |
| The example | It runs as it stands | s1 3 (a case), b 4, j 1 |
| What a query is | `$` is the records of the view: container, filter, order | d1 2; d3 1 |
| | With pending changes | "Not in this phase" |
| | A member of an object container is its value, its name is `$key` | b 1 (cases have lists only), d1 2, d3 1 |
| | Steps in any number and order; `$` alone is section 11 | a1 2, 3; d3 1 `a_dollar_is_no_query` |
| | `filter` keeps only `true` | s1 3; b 1; f1a 2 |
| | `map`, `flatMap` | the same |
| | A step sees what the one before gave; one name | a1 2; b 1 |
| | Each record by itself: no other record, no count, no time, no chance | a1 (nothing in the grammar gives them); d1 |
| | The same output each time; chunks in any order; can be stopped; memory | d1 2 |
| | Beside the filter bar: the bar first, with speed-ups and indexes; a `filter` step without | d1 `Choice`; d3 1 |
| The language | A reference with a cases file | s1 |
| | Values, access, operators, lists, texts, objects, others, meta | L1 to L8; a1, b, f1a |
| Differences | It always ends; an arrow is no value | a1 2, 3 |
| | Nothing fails half way | b 1, 2 |
| | Nothing is converted silently; `1 + "a"`, `"1" == 1` | L4, L5; b |
| | Numbers exact; digits copied | L3, L4; b 2; f1a 2 |
| | Objects keep their order | L3; b; f1a |
| | 64 MiB and a fixed number of steps; `failed`; the first one named | b 3; d1 2; d3 1 |
| What is not there | The table of settings | c |
| | `??`; a whole output that is not there | L5, L9; b; c |
| Left out records | Broken ones in every format, in `skipped`; without a query section 11 | d1; d3 1 |
| | Too large, or above the limit: `failed` | d1 2; b 3 |
| | The dialog and the command line say both numbers | f3; e2 step 7 |
| What is read | Read once before the pass; only the named fields; in the same go as the filter; copied as bytes | b "How it works"; d1 "How it works" |
| | Whole records are slower, and said so | a1 `needs_whole_record`; a2; f3 `the notes` |
| Formats | JSONL, JSON, CSV, TSV | c |
| | Columns from the text; `who.id`; cells; refused otherwise | a1 4; c |
| | Start from the fields; a table without a query | a2 `a_query_from_the_fields`; d3 1; f3 |
| | `'` before `= + - @`; the switch | c; f3; e2 |
| | `\r\n`, `\n`; "For Excel" | c; f3; e2 |
| | Other formats | "Not in this phase" |
| In the page | Field of several lines, colours, completion, line and column | f2; a2 |
| | Preview that follows the typing | d1 4; d3 3; f3 |
| | Recent queries, stars, those of a session | d2; f2 3; f3 |
| | The query used last for a file is remembered | s2 5; f2 3 |
| | A section in the UI reference | s1 2 |
| Command line | `bigjson export`, no server, no browser | e1; e2 |
| | Each option; `-`; `export` as the first word | e1; e2 |
| | Error output, `\| head`, exit codes, line and column | e2 |
| | The same bytes as the page | e2 `the_page_and_the_command_write_the_same` |
| Protocol | `export`, `query.analyze`, `export.preview`, the keys, the code `query` | s2 1; d2; d3 |
| 18 | Tests of the server on roots, read-only | d3 2 |

## Decided in the plan

11a is silent on these points. The owner has agreed to them (see "Decided by the owner on 2026-12-25"); the packages build it so.

| # | Point | Decided | Why |
|---|---|---|---|
| D1 | Line and column | From 1, columns in UTF-16 units, always both: `(line 2, column 14)` | As the filter bar counts, and one form everywhere |
| D2 | Comments | `//` and `/* */` are allowed | Queries live in files (`--query-file`) |
| D3 | A second name in list functions | `(x, i) => …` gives the position in the list; `reduce` a third one. A step has one name only | It says nothing about other records, and is common in JavaScript |
| D4 | What JavaScript writing is left out | No `{[x]: 1}`, no destructuring, no spread in calls, no pattern in `split` and `replaceAll` | A smaller language first; each can be added without breaking a query. The errors say what to write |
| D5 | Limits of the text | 256 KiB, 200 levels, 16 regular expressions | 16 instead of the 100 of a filter: up to 10 MiB each, and no room has to be kept for them |
| D6 | What a character is | A code point, not a UTF-16 unit | As `len` in Conditions; `"😀".length` is 1, in JavaScript 2 |
| D7 | `...x` of a value of another kind | Adds nothing, also for a text in a list | Nothing fails half way |
| D8 | `==` | Compares lists and objects by content. `undefined` is a word of the language, and `undefined == undefined` is true; `null == undefined` is false | Useful, and `===` of JavaScript for all else. In Conditions two missing fields are *not* equal |
| D9 | `&& \|\| ! ? :` | As JavaScript: `0`, `""`, `null`, `false` and not there count as no | `r.name \|\| "unknown"` would otherwise give wrong values without a sign |
| D10 | `some every find` and `filter` of a list | Only `true` counts, as in the step `filter` | One rule for all functions that are asked a question |
| D11 | A method on the wrong kind of value | Not there, never an error, never a conversion. `test`, `is`, `in`, `Array.isArray` always give `true` or `false` | 11a, "Nothing fails half way" |
| D12 | A template with a part that is not there | The whole text is not there | `"id-undefined"` in a million lines is worse than a gap |
| D13 | Values that are not there between steps | They go on like any other; only at the end one is no output | A later step can still replace it |
| D14 | Which queries have columns | The rule of L11: also through `filter` steps at the end, and `flatMap` with `.map(…)`, `.filter(…)`, `.slice(…)` or `[{…}, {…}]`; not through `? :` | Decided by the text alone, so that the answer never depends on the data |
| D15 | `null` in a table | An empty cell | As a value that is not there under "Write `null`" |
| D16 | Where the guard holds | Texts in CSV and TSV, and the names in the first line; never numbers, and never the text of "Write this value" | Names can come from the file. The text of "Write this value" comes from the user: a `"-"` would stand as `'-` in every empty cell |
| D17 | One column and an empty cell in CSV | `""` | Readers pass over an empty line, and a row would be lost |
| D18 | A table without a query | All fields of the record itself, an object as JSON in one cell, from the sample; refused above 1,000. Both programs say that a rare field can be missing | Fields of objects inside would make hundreds of columns |
| D19 | The number of steps | 10,000,000 for each record, counted as in L12; nesting of made values at most 1,000 | Two loops inside each other over 1,000 items need 2 to 5 million; the longest run takes a few seconds at most, but for a slow pattern, which can be stopped |
| D20 | Where the last query is remembered | With the container, as its filter, and only when it was exported. A draft stays as long as the page | A query for `orders` does not fit its file |
| D21 | Two more options of `bigjson export` | `--no-guard`, `--excel` | The page has these switches, and both must be able to write the same |
| D22 | `Export…` without a filter | It is there for every list | A query is useful without a filter |
| D23 | "In the same go as the filter" | One read of each record; the filter and the query then each pick their fields from the same bytes in memory. A filter that has been counted is not tested again | Joining the two into one walk would change the evaluator of Conditions; only matching records are looked at twice |
| D24 | Memory | 8 MiB of outputs for each thread wait for their turn at most, beside the outputs of one record | Bounded, whatever the file |
| D25 | `-` | Standard input is copied to the disk first, and the copy deleted at the end | Every part of bigjson reads files at places; `tail -f \| bigjson export -` therefore writes nothing before the pipe ends |
| D26 | `records` in the answer, "Wrote N records" | Counts outputs | An output is a record of the new file |
| D27 | `missing` in the protocol | `{"value": "…"}` holds JSON **text** | A number keeps its digits on the way |
| D28 | The preview | At most 20 outputs and 64 KiB, answered after 2 seconds with what is there | A rare filter can take minutes to find its first match |
| D29 | History of queries | A list of its own, 200 without a star, 2 MiB of text together | Both histories must fit in one message of 40 MiB |
| D30 | Memory of many threads | Only one record at a time may go beyond 64 MiB of made values | Otherwise 16 threads could need 16 GiB for one query that somebody has written badly; no usual query is slowed down by it |

**What the spec should still say.** 11a and the rows in section 12 leave gaps, but nothing in this plan contradicts them, with one exception (the first row), so the spec was not changed. The owner has agreed; the coordinator adds:

| Section | What is missing, in words that can be taken over |
|---|---|
| 11a, "In the page" | In place of "The query used last for a file is remembered": "The query exported last from a list is remembered with that list, as its filter is; a query for `orders` says nothing about the rest of its file." (D20) |
| 4 | Core: the modules `query` (reads, analyses and runs a query) and `table` (the bytes of a format). Program: the module `export`, which the page and the command line share |
| 11 | A name for the new file: without a filter `events.export.jsonl`, with one `events.filtered.jsonl`, each with the ending of its format. The same for a download |
| 11a, "Formats" | "The `'` is put before texts and before the names in the first line, in CSV and TSV; never before a number, and never before the text that the user gives for values that are not there." A table without a query takes the fields of the record itself from the sample; above 1,000, or when the query would be longer than 256 KiB, it is refused; page and command say that a rare field can be missing |
| 11a, "On the command line" | Two options: `--no-guard`, "Do not put a `'` before texts that begin with `=`, `+`, `-` or `@`", and `--excel`, "Begin a table with the mark that Excel needs". Ctrl+C ends with code 1 and leaves no file. `-` is copied to the disk to its end first, and the copy is deleted when the command ends |
| 12, Requests | `export.preview`: `guard?` too, and in the answer `end: "all" \| "limit" \| "time"`. `missing?` is `"omit"` or `{"value": TEXT}`, where TEXT is JSON as text, so that a number keeps its digits. `records` in the answer to `export` counts outputs. `prefs.get`: `queries`, as `history`. `prefs.set`: `queryUse`, `queryStar`, `queryClear`. `session.save`: `query?` in a place |
| 12, Details | "A newer `query.analyze` ends the older one of its tab, and so does a newer `export.preview`. `cancel` works for `export.preview`. A preview answers after 2 seconds with what is there, and `end` is `time` then." `span` comes with the code `query` too |
| 12, Preferences | "The queries that were exported are kept as the filters are: 200 without a star, 2 MiB of text together. While a session is open, the list is that of the session." |
| 14a | A session keeps its queries, and a new one starts with the starred ones. A place keeps the query exported last |
| 15 | The row "Export": the button is there for every list, not only for a filtered one. The module `queryfield`, a field of several lines with colours and completion |
| 17 | A row for the code `query`: the query cannot be read, or gives no columns; the message has the line and the column |
| 18 | The cases file of queries, which both implementations and Node run, and the generated outputs, which Node makes |
| 20 | A query: 256 KiB, 200 levels of nesting, 16 regular expressions, 10,000,000 steps and 64 MiB of outputs for a record, 1,000 levels of made values. Above 64 MiB of made values one record at a time. A preview: 1,000 records, 20 outputs, 64 KiB. 1,000 fields in a query from the profile |

## Not in this phase

| What | Where it comes, or why not |
|---|---|
| Pending changes in an export with a query | Phase 3 (package 3c). `Candidate` is made from the text of a record as it looks now; `export_made` gets the overlay in the place where it reads a chunk. An inserted record has no `$line` |
| Schema checks as the choice of an export | Phase 4 hands in a `RecordTest`; `Choice` takes any |
| Sorting, grouping, totals over all records; helpers for dates; a `filter` step that uses field indexes; an export from field indexes alone | Spec, section 21 |
| Compressed exports, Parquet, Excel, SQLite, Markdown | Spec, section 21: they need crates |
| Progress of an export in the page | The protocol has no event for it, as before. `export_made` tells it to the command line; an event would be a small change |
| The query language in the filter bar, or as a view | Not asked for |
| `$` as the records of a stage | Phase 2z. The view of a stage is a view with a filter, so nothing is to be built here |
| Several files in one `bigjson export` | Not asked for; a loop of the shell does it |
| Fuzzing the reader of queries | Phase 5, with that of conditions. The property tests of a1 stand in until then |
| The npm packages, a release | With the owner |

## Decided by the owner on 2026-12-25

The questions that this plan and its review left open, as the coordinator passed on the answers.

| # | Question | Answer |
|---|---|---|
| 1 | In `a \|\| b`, `a && b`, `!a` and `c ? a : b`, the values `0`, `""`, `null`, `false` and "not there" count as no, as in JavaScript. Only functions that decide (`filter`, `some`, `every`, `find`) want `true`. Right? (D9, D10) | Yes: otherwise `r.name \|\| "unknown"` would silently give `false` |
| 2 | `==` compares lists and objects by their content, and two values that are not there are equal. In the filter bar two missing fields are not equal. May the two languages differ here? (D8) | Yes: `===` of JavaScript says so for `undefined` |
| 3 | `length`, positions and `slice` count characters as people see them in most cases: `"😀".length` is 1, not 2 as in JavaScript. Right? (D6) | Yes, as `len` in the filter bar |
| 4 | A `null` in a table is an empty cell, like an empty text and a missing value. Or should it be the word `null`? (D15) | Empty |
| 5 | The `'` against formulas is also put before column names and in TSV files. Right? (D16) | Yes |
| 6 | A table without a query takes the fields of the record itself from the sample; a field that few records have can be missing, and bigjson says so. Or should it read the whole file first to find every field? (D18) | From the sample: a second read of 100 GB for a first try is too much |
| 7 | `bigjson export` gets two options that your text does not name: `--no-guard` and `--excel`, for the two switches of the dialog. (D21) | Yes |
| 8 | `Export…` is offered for every list, also without a filter. (D22) | Yes |
| 9 | Ctrl+C during `bigjson export` ends with code 1 and leaves no file. (The server ends with 0.) | Yes: a script must see that the export is not complete |
| 10 | `bigjson export -` first copies all of standard input to the disk. An endless pipe therefore gives nothing. (D25) | Yes for this version |
| 11 | At most 10,000,000 steps for one record, 256 KiB for a query, 16 regular expressions in it. (D5, D19) | Yes |
| 12 | Left out of the first version: `{[x]: 1}`, `([k, v]) => …`, `Math.max(...list)`, patterns in `split` and `replaceAll`. The errors say what to write in their place. (D4) | Yes |
| 13 | Your text says that the fields of the query are picked "in the same go as the filter of the bar". The plan reads each record once from the disk, but looks through its bytes twice when it matches: once for the filter, once for the query. (D23) | Yes: a matching record may be looked through twice in memory. Records that do not match cost nothing more, and the evaluator of the filter stays as it is. It is measured against acceptance point 3 (b, j). An estimate: a filter alone takes about 6 seconds for 10 GB with 4 threads, so the second look costs at most about that when every record matches, and a tenth of it when one in ten does |
| 14 | Your text says that the last query is remembered "for a file". The plan remembers it for each list, as the filter: a query for `orders` does not fit the other lists of its file. A file of lines has one list, so there it is the same. (D20) | Yes, for each list |
| 15 | In `` `${r.first} ${r.last}` `` with one name missing, the whole text is missing, and so the field is left out or its cell is empty. JavaScript would write `Ann undefined`. Or should the missing part be nothing, `Ann `? (D12) | The whole text is missing: a half text looks right and is wrong. `${r.last ?? ""}` gives the other one |
| 16 | With `"-"` as the text for missing values, is an empty cell `-` or, by the rule against formulas, `'-`? (D16) | `-`: the text that the user gives is never changed |
