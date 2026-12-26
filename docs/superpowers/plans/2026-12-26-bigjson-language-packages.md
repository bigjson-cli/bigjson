# bigjson: the language packages — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every text that a user can see is defined once, in one catalogue, in words of one dictionary. A text that is not in the catalogue does not compile. A word that is not in the dictionary or in the list of plain words fails a test. The demo server and the program say the same sentence.

**Architecture:** A crate `bigjson-text` holds the texts as TOML files, one for each area, and a type `Text` that only it can make. `cargo texts` writes them as Rust and as TypeScript. The functions that show something get a strict door that takes a `Text`; the old doors stay beside them until all texts have moved, and a test lets their use only go down. A second crate, `bigjson-text-tools`, has the generator and the checks.

**Tech Stack:** as before. One new crate from outside, `toml` 1, for tests only. No new npm package.

Date: 2026-12-26. Tried on `main` at `81fe4fa`. The research behind it: [the language of the product](../specs/2026-12-26-bigjson-language-research.md), called "the research" here.

---

## What was tried before this plan was written

All of it in a scratch copy of `main` at `81fe4fa`. Nothing of it is on a branch: the files stand in this plan.

| What | Result |
|---|---|
| The two crates, `cargo texts`, both generated sides | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `npm run typecheck` and `npm run check` pass |
| **919 real messages** (all of today's texts but 59 with alternatives inside), put into the catalogue by a script | Both sides compile. `cargo texts` takes 0.1 s when it is built and 1 s after a change. The page's bundle stays at 217 kB: what the page does not use is not in it |
| Numbers: 200,000 random values in five formats, Rust against the page | No difference, after one mend: JavaScript rounds 1.25 up, Rust rounds it to the even digit |
| The strict doors of the page | Ten kinds of wrong use do not compile. `web/test/doors.test.ts` holds each with `@ts-expect-error` |
| **A real move:** all texts of `web/src/banner.ts` and of `browse/access.rs`, one option of `--help`, one error of `thiserror`, one line of the terminal | 2,350 of 2,351 page tests, and the tests of `cli`, `start` and `browse` pass. The one failure was the new test itself, which named a message that had been moved; it is mended |
| The script that shows a reviewer that no word changed | On that move: 18 texts paired. It printed 5 on each side that a person has to look at: plurals, and one that stood in the catalogue before |
| The word checker on the 919 messages | 291 of them break a rule: 78 forbidden words, 65 full stops after one sentence, 12 missing ones, 159 small first letters. Many of the small letters are right (reasons behind a colon, explanations in the completion list), so these got rules of their own afterwards |
| The word checker on the README and the log lines | 16 hits, one false ("drop them on it"); the rule is narrower now |
| The counting test on `main` | 576 uses of old doors in 94 files: page 175, demo 184, program 91, core 126 |

**Four things that the trial changed**

1. **The generator cannot live in the crate that it writes.** After a merge with a conflict in a generated file, `bigjson-text` does not compile, and then its own tests cannot run and write the file again. `xtask` has the same fault, because it uses the core. So there is `bigjson-text-tools`, which uses no crate of the workspace.
2. **No rule in Clippy.** `clippy.toml` holds for the whole workspace. It named about 40 places in tests, benchmarks and `xtask`, where printing is right. The counting test looks at the source of the program alone and finds `println!` there too.
3. **No plugin in Biome.** It worked in the research, but the counting test sees the same places (`textContent`, `title`, `as Text`), and one list is easier to keep than two.
4. **Signs that turn the direction of a text** do not compile in a Rust comment. A name of the user that needs them gets the type `apart`, and the generator writes them as escapes.

**Not tried:** the contract test that compares sentences (it needs both servers running; the 25 differences were found by reading); the end-to-end tests; Windows and macOS; moving a whole area.

---

## Global Constraints

- The design spec is the authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`. `docs/HANDOFF.md`, "Rules of the owner", binds every session.
- **The owner's answers** to section 10 of the research, all as recommended: American spelling; "record"; "key" and not "member"; 1 KB is 1,000 bytes; "Fits" and "Does not fit"; codes of the protocol keep their names; the demo differs only where it cannot do the same; log lines and README are checked for words and are not in the catalogue; `xtask` is outside; the crate `toml` for tests only; the strict list of words; l1 and l2 start now.
- **Packages never change the spec, a reference, a case file or another plan.** Such a change is a docs pull request of its own: l0 and l6d here.
- New: `toml` 1 without its default features. No other crate and no npm package. Nobody but l1 changes a `Cargo.toml` for this plan.
- **A move changes no word.** l3, l4 and l5 change where a text stands. l6 changes words.
- Files that `cargo texts` writes (`crates/bigjson-text/src/areas*`, `web/src/texts/`) are never edited by hand and never merged by hand.
- Before every commit that touches Rust: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast`.
- Before every commit that touches `web/`, in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.
- The page is built before the program: `npm run build`, then `cargo build --release -p bigjson -p xtask`, then `npm run contract` and `npm run e2e -- --trace off --project=chromium`.
- No run on GitHub counts. LF line ends, English, plain words, no personal data.
- Commits: only with the identity that the brief gives; one line in the imperative with a prefix; no trailer of any tool, no session link.

---

## How to read this plan

- **You are one session with one package.** Read "Global Constraints", "The texts from now on", "Rules for every package", "Decided in the plan", "Seams" and your own section.
- First you write your own task list, then you work through it test-first. Your work ends with a pushed branch and a report. You open no pull request.
- The files under "Seams" are written by the tool of the plans: `node docs/superpowers/plans/tools/write-files.mjs docs/superpowers/plans/2026-12-26-bigjson-language-packages.md --task 1`.

**Words of this plan**

| Word | Meaning |
|---|---|
| catalogue | `crates/bigjson-text/texts/`: all messages |
| message | One entry of it, with an id such as `banners.reload` |
| area | One file of the catalogue. The first half of the id |
| place | A value inside a message: `{count:record}` |
| door | A function through which a text reaches the user |
| strict door | One that takes a `Text` and nothing else |
| old door | One that takes any words |
| move | To put a text into the catalogue as it is |
| old text | One that was moved and still breaks a rule. Its id stands in `old.txt` |

---

## Map

`TEXT` is `crates/bigjson-text`, `TOOLS` is `crates/bigjson-text-tools`, `CORE` is `crates/bigjson-core`, `PROG` is `crates/bigjson`.

| Package | Files it owns | Needs on `main` | Model | Branch |
|---|---|---|---|---|
| **l0** Words of phases 3 to 5 (docs) | the lines named in its section, in the plans of phases 3, 4, 5 and in the UI reference, sections 6, 7 and 11 | nothing | Opus: the packages of three phases copy these words | `claude/lang-l0-words` |
| **l1** Catalogue | `TEXT/`, `TOOLS/` but the files of l2; `.cargo/config.toml`; root `Cargo.toml`, `Cargo.lock`, `CORE/Cargo.toml`, `PROG/Cargo.toml`; `web/biome.json`, `web/src/{text,doors,banner}.ts`, `web/src/texts/`, `web/test/{doors,texts-values}.test.ts`; `PROG/src/failure.rs`, `PROG/src/server/program.rs`, `PROG/src/{server,cli}.rs`, `PROG/src/browse/access.rs` (the lines of the patch) | `sa` and `a` of phase 5 | Opus: everybody builds on it | `claude/lang-l1-catalogue` |
| **l2** Dictionary | `TEXT/{words.toml,plain.txt,old.txt,old-elsewhere.txt}`, `TOOLS/tests/words.rs`, `TOOLS/tests/support/words.rs`, new `docs/superpowers/specs/2026-12-26-bigjson-style-guide.md` | l1 | Opus: judgement about words | `claude/lang-l2-dictionary` |
| **l3a** Program and core, first half | `CORE/src/cond/{parser,lexer,chain}.rs`, `CORE/src/cond/chain/`, `CORE/src/query.rs`, `CORE/src/query/{lexer,parser,columns}.rs`, `CORE/src/query/analysis/first.rs`, `CORE/src/{fields.rs,fields/,scan.rs}`; `PROG/src/{browse/,cli.rs,folders.rs,pipe.rs,saved_sessions.rs,saved_sessions/,sources.rs,stages.rs}`, `PROG/src/server/{http,upload,download,addresses}.rs` | l1 | Sonnet: a mechanical move | `claude/lang-l3a-program` |
| **l4a** Page, first half | `web/src/{backend,drop,filterbar,format,paths,queryfield,stagebar,statusbar,storagepanel,suggestbar,topbar,viewbar}.ts` and their tests | l1 | Sonnet: the same | `claude/lang-l4a-page` |
| **l5a** The query language in the demo | `web/src/demo/queries/` and its tests | l3a | Sonnet, reviewed on Opus | `claude/lang-l5a-demo-queries` |
| **l3b** Program and core, the rest | every file of `PROG/src` and `CORE/src` that `old-doors.txt` still names | l3a; its owner in phases 3 and 5 is merged | Sonnet | `claude/lang-l3b-program` |
| **l4b** Page, the rest | every file of `web/src/*.ts` that the list still names | l4a; the same | Sonnet | `claude/lang-l4b-page` |
| **l5b** Demo, the rest; the contract | every file of `web/src/demo/` that the list still names; `web/contract/{contract.test,servers}.ts` | l3b, l5a; v of phase 3 | Opus: it decides which of two sentences is right | `claude/lang-l5b-demo` |
| **l6d** References (docs) | the design spec, the three references, `README.md` | the review of l6 | Opus | `claude/lang-l6d-references` |
| **l6** New words | `TEXT/texts/`, `TEXT/{old.txt,old-elsewhere.txt}`; `TEXT/src/format.rs`, `TEXT/tests/values.json`, `web/src/format.ts`; `PROG/src/server.rs` (sizes), `PROG/src/files/switch.rs`, `CORE/src/fields/room.rs`, `web/src/{indexpanel,sessionspanel}.ts` (the lines named); tests that hold old words | l2, l3b, l4b, l5b | Opus: it changes what every user reads | `claude/lang-l6-new-words` |
| **l7** Closing | `web/src/{dom,layers,doors}.ts`, `PROG/src/failure.rs`, `PROG/src/server/program.rs`, `TOOLS/tests/doors.rs`, `TEXT/old*.txt` | l6; phase 4; part two of phase 5 but its `q`, `r`, `z` | Opus | `claude/lang-l7-close` |

```text
NOW            l0  words of phases 3 to 5 (docs)
sa, a of p5 -> l1  catalogue  -> l2  dictionary
                |
                +--> s1 of phase 3 --> s2 --> all of phase 3
                |
                +--> l3a  program, core      --> l5a  demo, queries
                +--> l4a  page
   file by file, when its owner is merged:
                     l3b      l4b      l5b (after v of phase 3)
   then              l6d + l6  new words
   last              l7  closing
```

### The order, and why

**l1 comes after `sa` and `a` of phase 5 and before `s1` of phase 3.** The wish of the coordinator holds:

- s1 waits for `sa`, `a` and pull request 120 in any case. l1 can be written now, beside them. It has to be merged after `sa` and `a` only because all three change manifests. So s1 loses the time of one review and no more.
- What l1 and s1 both touch is small. s1 starts from a `main` that has l1, so there is nothing to merge by hand:

| File | l1 | s1 finds and keeps |
|---|---|---|
| root `Cargo.toml` | two members, `bigjson-text`, `toml` | adds `fs4` |
| `CORE/Cargo.toml`, `PROG/Cargo.toml` | one line each, `bigjson-text.workspace = true` | adds its own |
| `Cargo.lock` | made by cargo | made by cargo, never merged by hand |
| `PROG/src/failure.rs` | `Failure::said` | two diffs of its plan move by 6 lines |

- s2 finds `web/src/{text,doors}.ts`, `web/src/texts/` and `!src/texts` in `web/biome.json`. No file of s2 is touched by l1, but `web/src/banner.ts`, where s2 writes one seam line: it stands in the import lines, which are other ones now.
- **What changes for s1 and s2:** their seams bring sentences, for example the 12 of `Refused` in `overlay/changes.rs`. They write them into `texts/editing.toml` and `texts/saving.toml`, in the form `#[error("{}", editing::not_json(.0))]`. The table "Areas" below says who owns which file. Everything else of the seams stays as it is written.
- **If l1 is late:** s1 does not wait longer than one day after its other needs are there. Then the page of rules "before" holds for s1 and s2, and l1 moves their texts files into the catalogue itself.

**l2 follows l1 at once** and does not stop s1. Its checks look at each message that is not in `old.txt`, so what phase 3 has written by then is checked when l2 is merged. l2 mends such a message or asks its package.

**l3, l4, l5: a file moves when nobody else has it.** The first half is the files that no open package of phases 3 and 5 owns, by the maps of both plans on 2026-12-26. The second half goes file by file: the coordinator names the files that are free, from `old-doors.txt`. When the last package of phase 3 is merged, all are free but those of phase 4. No file waits for phase 4: what phase 4 finds is moved already.

---

## The texts from now on

Two pages for the briefs of all packages. One of them holds at a time.

### Before l1 is on `main`

> **Texts of bigjson: rules for your package**
>
> 1. **All your new texts stand in one file of your own.** Rust: `src/texts/<area>.rs` of the crate. Page: `web/src/texts-<area>.ts` (the folder `web/src/texts/` belongs to the catalogue). A text without values is a constant; one with values is a function with named values.
> 2. **No other file has words for a user:** no button, tooltip, `aria-label`, error, toast or line in the terminal.
> 3. **A text is whole.** Do not join sentences. Do not add a full stop, an "s" or a unit outside of that file.
> 4. **Never read a sentence in code.** Use the code of the error. If there is none, report it.
> 5. **Words and style:** as in the rules 5 to 7 of the page "After l1".
> 6. **Your report has a table "Texts":** a proposed id (`saving.no_space`), the kind, the words, where they appear, and the sentence of the demo beside that of the program.

### After l1 is on `main`

> **Texts of bigjson: rules for your package**
>
> 1. **A text is born in the catalogue.** Write it into `crates/bigjson-text/texts/<area>.toml`, run `cargo texts`, and commit the TOML file together with what it wrote. The plan of the language packages says which area is yours; two packages never write the same file at the same time.
>
>    ```toml
>    [no_space]
>    kind = "error"
>    code = "no_space"
>    where = "dialog of a save that failed"
>    text = "Saving needs {needed:bytes}, and {free:bytes} are free"
>    ```
>
>    Kinds: `action`, `title`, `label`, `hint`, `placeholder`, `status`, `empty`, `notification`, `question`, `warning`, `error`, `reason` (behind a colon), `help`, `reader`. Places: `{name}` for data, `{name:apart}` for a name of the user inside a sentence that can turn its direction, `{count:record}` for a number with its unit, `{x:number}`, `{x:bytes}`, `{x:percent}`, `{x:seconds}`, `{x:plain}`, `{x:text}` for another message, `{x:system}` for the words of the system. A brace is written twice.
> 2. **Show it through a strict door.** Rust: `Failure::said(code, saving::no_space(…))`, `say_problem(&…)`, `#[error("{}", …)]`, `help = terminal::PORT.as_str()`. Page: `h`, `say`, `sayAs`, `toast`, `openDialog`, `openMenu`, `openPopover` from `./doors.ts`. Data of the user goes through `data(…)`, a sentence of the server through `told(…)`. Never `as Text`.
> 3. **The old doors are counted.** `old-doors.txt` says how often each file uses them. A new file has none. If you use fewer, run `cargo old-doors` and commit the list. If the test says that you use more, move the text; do not change the number.
> 4. **Never read a sentence in code.** Use the code of the error. If there is none, report it.
> 5. **These words:** record (not row, line, entry) · item (not element) · key (not member) · filter (not condition) · regular expression (not pattern) · list (not container, view) · stages (not chain, tree) · new record (not inserted record) · pending change · discard changes (not drop) · remove from a group, delete for good, clear an input or a cache · stop work, `Cancel` a dialog · continue (not go on) · fold, unfold (not collapse, expand, close, open) · save (not store) · cannot (not could not) · is not allowed to (not may not) · piped data (not the pipe; "standard input" only in the terminal) · copy (not upload) · fits, does not fit (schema) · untested · left out · too large (a size), too long (a text) · American spelling: color, canceled.
> 6. **Style:** the first letter is a capital, the rest as in a sentence. A `reason` begins small. One sentence alone has no full stop; two or more all have one. A question ends with `?`. A button is a verb, with `…` when a dialog follows. An error says what happened, why, and what to do. A question before a loss names the thing, what is lost and what stays, and its button repeats the verb. No "please", "sorry", "we" or "!". `Ctrl Enter`, `Shift click`.
> 7. **A new word** that the test does not know: is there one in `words.toml` that says the same? If not, and it is a plain word, put it into `plain.txt` at its place. If it names a thing of the product, stop and report it.
> 8. **The demo says the same sentence.** It uses the same message.
> 9. **When you merge or rebase:** take either side of a generated file and run `cargo texts`; take either side of `old-doors.txt` and run `cargo old-doors`; in `plain.txt` keep both sides, sorted. Never mend them by hand.
> 10. **Exact words of a plan** that break rule 5 or 6: use the words of these rules, and list them in your report under "Texts". (l0 has corrected those of phases 3 to 5 that are known.)

### Areas

One file, one owner at a time. A package that needs a message of another area uses it and does not change it. What is said in many places (`Cancel`, `Close`, `Delete`, `Rename`, `More`, `Try again`, …) comes into `common.toml` with l4a; until then each area has its own.

| Area | What | Written by |
|---|---|---|
| `units` | what is counted | l1; then whoever needs a unit adds a line |
| `banners`, `paths`, `terminal` | as in l1 | l1, then l3a |
| `editing` | why a change cannot be made (`Refused`), the texts in the rows | s1, then b1, f1, h of phase 3 |
| `record_editor` | the JSON editor, `Rename key…` | m of phase 3 |
| `pending` | the pending bar, the drawer `Changes`, the questions before a loss | i of phase 3 |
| `bulk_edit` | the four dialogs and the preview | k of phase 3; p for its errors, after k |
| `saving` | Save and Save as, their errors, `Refusal` of a target | s1, then d, g1, g2 of phase 3 |
| `quitting` | leaving a session with changes, Ctrl+C | q of phase 3 |
| `schema` | bar, drawer, errors of a schema | s2, then f1 of phase 4 |
| `schema_reasons` | what is wrong with a value | a2 of phase 4 |
| `reader` | what is said for screen readers when the line moves | h1, h2 of phase 5 |
| `filters`, `queries`, `files`, `sessions`, `stages`, `exporting`, `indexes`, `copies` | errors and texts of today | l3a, l3b |
| `common`, `filter_bar`, `status_bar`, `storage`, `suggestions`, `top_bar`, `dropping`, `help_dialog`, `records`, `layout`, `sidebar`, `session_dialogs`, `index_panel`, `export_dialog` | the page of today | l4a, l4b |
| `demo` | what only the demo says | l5b |

---

## Rules for every package

"Rules for every package" of the 2x plan hold as they stand (start, task list first, commits, tests that can fail, report, "You must not"), with these changes:

- The task list is `docs/superpowers/plans/2026-12-26-bigjson-language-<id>-<word>.md`; the first commit is `docs: add the task list of package <id>`. l0 and l6d have none.
- **Every guard has a test that you have seen fail** with the guard taken out.
- **One push at the end**, after all checks passed on the last commit. Corrections after a review go to the same branch.
- **What a user reads is data.** Names and texts of a file reach the page through text nodes and the terminal through `printable`. `Text::data` and `data()` change nothing in that: who calls them cleans first, as today (`shown_path`, `shownText`).
- If a seam has to change, stop and report it.
- The report has: what was built, each decision, the numbers of `old-doors.txt` before and after, what could not be checked, and for a move the whole output of `moved.mjs` with a word about each line that it did not pair.

---

## Decided in the plan

1. **An id is the area and a name**, `banners.reload`. It never changes when the words change. A name is never a word that Rust or TypeScript keeps: the generator refuses `delete`, `continue`, `new` and others. So `common.toml` has `do_delete` and `go_ahead`, not `delete`.
2. **A plural is made by a unit** (`{count:record}`), or by two forms when more of the sentence changes. The first number in the message decides which form is taken.
3. **A fixed text is a `static`**, not a `const`: `help = terminal::PORT.as_str()` needs `'static`, and a `const` gives none.
4. **The generated files are in Git**, like the types of the protocol, and a test compares them. Each area is a module of its own, so that two packages rarely write the same generated file.
5. **`where` is free text** for reviewers and translators. Nothing reads it.
6. **`code` is checked** against `ErrorCode` in the generated protocol file, so the tools need no crate of the workspace.
7. **Sizes stay as they are until l6.** `format::bytes` writes today what the page writes today (`3.0 MB`). A place that shows another form today (`--sessions`, `room.rs`, the index panel) hands its own string over as data. l6 changes the format once, for all.
8. **The counting test counts by a pattern**, not by types. It can miss a door that nobody has thought of. When a review finds one, it is added to `DOORS`, and the numbers are written anew in the same commit.
9. **The message of the protocol stays a sentence.** The event `error` gets no id now. The page says it with `told(message)`. Another language would need the id; that is not in this plan.
10. **Tests name messages, not words.** A test that looks for the words of a moved text uses the message. Words are tested in one place: the catalogue itself is the list, and a reviewer reads it. In `web/e2e/` the texts are imported in the same way.
11. **`--help` is in the catalogue**, area `terminal`, so the word checker needs no program to read it. The words of clap itself ("Usage", "error: unexpected argument") are not ours.
12. **Syntax is not a text:** `contains`, `$line`, `exists(x)`, a suggested filter, the examples of the syntax list. They go through `data`. What explains them is a text.
13. **l0 corrects words before they are built.** Words that are built already change in l6, together with their reference. So a reference never says other words than the product for longer than one pull request.
14. **Log lines and the README** are read for forbidden words only. The strict list would need many more words for the README and would say little there.

---

## Seams

Everything here was compiled as it stands. `write-files.mjs … --task 1` writes the files of l1, `--task 2` those of l2.

### The form of an entry

```toml
[records_added]                 # the name; the area is the file
kind = "notification"           # one of 14 kinds
code = "read_failed"            # only for an error: a code of the protocol
where = "banner of a file that has grown"
one = "{count:record} was added."      # either `one` and `other` …
other = "{count:record} were added."
# text = "…"                           # … or `text`
```

What it becomes:

```rust
/// notification: {count:record} was added. | {count:record} were added.
pub fn records_added(count: u64) -> Text { … }
```

```ts
/** notification: {count:record} was added. | {count:record} were added. */
export const recordsAdded = (count: number): Text => …
```

### Patches in files that exist (l1)

`Cargo.lock` is made by cargo: `toml` and what it uses, and the two crates. `web/src/banner.ts` is moved by hand after its list below.

````diff
diff --git a/.cargo/config.toml b/.cargo/config.toml
index b384cc2..3908b33 100644
--- a/.cargo/config.toml
+++ b/.cargo/config.toml
@@ -2,6 +2,10 @@
 xtask = "run --package xtask --release --"
 # Writes the TypeScript protocol types from the Rust types.
 protocol-types = "test --package bigjson --test protocol_typescript -- --ignored"
+# Writes the texts of `crates/bigjson-text/texts/` as Rust and as TypeScript.
+texts = "test --package bigjson-text-tools --test texts -- --ignored"
+# Writes how often the old doors for texts are still used. The numbers only go down.
+old-doors = "test --package bigjson-text-tools --test doors -- --ignored"
 
 [env]
 # Where the generated TypeScript protocol types are. `cargo protocol-types` writes
diff --git a/Cargo.toml b/Cargo.toml
index 44b5010..fc83eea 100644
--- a/Cargo.toml
+++ b/Cargo.toml
@@ -1,6 +1,6 @@
 [workspace]
 resolver = "3"
-members = ["crates/bigjson-core", "crates/bigjson", "xtask"]
+members = ["crates/bigjson-text", "crates/bigjson-text-tools", "crates/bigjson-core", "crates/bigjson", "xtask"]
 
 [workspace.package]
 version = "0.0.0"
@@ -15,6 +15,7 @@ publish = false
 # that are built at the same time do not all edit the same manifest.
 [workspace.dependencies]
 bigjson-core = { path = "crates/bigjson-core" }
+bigjson-text = { path = "crates/bigjson-text" }
 
 anyhow = "1.0.105"
 axum = { version = "0.8.9", features = ["ws"] }
@@ -43,6 +44,8 @@ subtle = "2.6.1"
 tempfile = "3.27.0"
 thiserror = "2.0.23"
 tokio = { version = "1.55.0", features = ["fs", "io-util", "macros", "net", "rt-multi-thread", "signal", "sync", "time"] }
+# Only for `bigjson-text-tools`, which reads the texts.
+toml = { version = "1", default-features = false, features = ["parse", "serde", "std"] }
 tracing = "0.1.45"
 tracing-subscriber = "0.3.24"
 ts-rs = "12.0.1"
diff --git a/crates/bigjson-core/Cargo.toml b/crates/bigjson-core/Cargo.toml
index 91b416a..3e70d46 100644
--- a/crates/bigjson-core/Cargo.toml
+++ b/crates/bigjson-core/Cargo.toml
@@ -12,6 +12,7 @@ publish.workspace = true
 workspace = true
 
 [dependencies]
+bigjson-text.workspace = true
 memchr.workspace = true
 rayon.workspace = true
 regex.workspace = true
diff --git a/crates/bigjson/Cargo.toml b/crates/bigjson/Cargo.toml
index 09adec4..149addf 100644
--- a/crates/bigjson/Cargo.toml
+++ b/crates/bigjson/Cargo.toml
@@ -13,6 +13,7 @@ workspace = true
 
 [dependencies]
 bigjson-core.workspace = true
+bigjson-text.workspace = true
 
 anyhow.workspace = true
 axum.workspace = true
diff --git a/crates/bigjson/src/browse/access.rs b/crates/bigjson/src/browse/access.rs
index 380a052..9fda515 100644
--- a/crates/bigjson/src/browse/access.rs
+++ b/crates/bigjson/src/browse/access.rs
@@ -6,6 +6,8 @@ use std::io;
 use std::path::{Component, Path, PathBuf};
 use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
 
+use bigjson_text::paths;
+
 use super::paths::{not_a_folder, path_failure, shown_path};
 use crate::failure::Failure;
 use crate::folders::Folders;
@@ -167,9 +169,9 @@ impl Access {
     pub fn resolve_new(&self, path: &Path) -> Result<PathBuf, Failure> {
         check_length(path)?;
         let (Some(folder), Some(name)) = (path.parent(), plain_name(path)) else {
-            return Err(Failure::new(
+            return Err(Failure::said(
                 ErrorCode::NotFound,
-                "The path does not end with the name of a file",
+                paths::NO_FILE_NAME.clone(),
             ));
         };
         let real = self.real(folder).map_err(|refusal| match refusal {
@@ -295,18 +297,15 @@ impl Access {
 /// not repeated in the message: it can fill megabytes.
 fn check_length(path: &Path) -> Result<(), Failure> {
     if path.as_os_str().len() > PATH_MAX_BYTES {
-        return Err(Failure::new(ErrorCode::NotFound, "The path is too long"));
+        return Err(Failure::said(ErrorCode::NotFound, paths::TOO_LONG.clone()));
     }
     Ok(())
 }
 
 fn outside(path: &Path) -> Failure {
-    Failure::new(
+    Failure::said(
         ErrorCode::OutsideRoot,
-        format!(
-            "{} is outside the folders given with --root",
-            shown_path(path)
-        ),
+        paths::outside_root(shown_path(path)),
     )
 }
 
diff --git a/crates/bigjson/src/cli.rs b/crates/bigjson/src/cli.rs
index ed4dd23..d261b71 100644
--- a/crates/bigjson/src/cli.rs
+++ b/crates/bigjson/src/cli.rs
@@ -9,6 +9,8 @@ use clap::builder::PossibleValue;
 use clap::error::{ContextKind, ContextValue, ErrorKind};
 use clap::{ArgMatches, Args, CommandFactory, Error, FromArgMatches, Parser, ValueEnum};
 
+use bigjson_text::terminal;
+
 use crate::protocol::{ExportFormat, FileKind};
 use crate::saved_sessions::checked_name;
 
@@ -54,8 +56,7 @@ impl Command {
                   See bigjson export --help."
 )]
 pub struct Options {
-    /// Use this port
-    #[arg(short, long)]
+    #[arg(short, long, help = terminal::PORT.as_str())]
     pub port: Option<u16>,
 
     /// Bind this address instead of 127.0.0.1. Anyone on the network who has
diff --git a/crates/bigjson/src/failure.rs b/crates/bigjson/src/failure.rs
index b94c4d5..092e03e 100644
--- a/crates/bigjson/src/failure.rs
+++ b/crates/bigjson/src/failure.rs
@@ -6,6 +6,8 @@ use bigjson_core::cond::ConditionError;
 use bigjson_core::error::{Error, ErrorCode};
 use bigjson_core::query::QueryError;
 
+use bigjson_text::Text;
+
 use crate::browse::shown_path;
 use crate::protocol::{self, TextRange};
 
@@ -34,6 +36,12 @@ impl Failure {
         }
     }
 
+    /// The door for a text of the catalogue. [`Self::new`] takes any words: it is the old
+    /// door, and goes when nobody uses it any more.
+    pub fn said(code: protocol::ErrorCode, text: Text) -> Self {
+        Self::new(code, text)
+    }
+
     /// For what comes in a later phase.
     pub(crate) fn not_yet() -> Self {
         Self::new(
diff --git a/crates/bigjson/src/server.rs b/crates/bigjson/src/server.rs
index d2c12aa..e388e27 100644
--- a/crates/bigjson/src/server.rs
+++ b/crates/bigjson/src/server.rs
@@ -17,6 +17,7 @@ use bigjson_core::limits::{
     FIRST_PORT, LAST_PORT, PIPE_START_WAIT, RESERVED_HANDLES, SOURCE_FILES_MAX,
     SOURCE_FILES_UNASKED_MAX, START_FAILURES_TOLD,
 };
+use bigjson_text::terminal;
 use tokio::net::TcpListener;
 use tokio::runtime::Handle;
 use tokio::sync::{mpsc, watch};
@@ -289,7 +290,7 @@ async fn stop_files(files: &Files, hooks: &Hooks) -> Vec<Failure> {
 /// Why the server did not start.
 #[derive(Debug, thiserror::Error)]
 pub enum StartError {
-    #[error("Port {0} is in use. Choose another with --port.")]
+    #[error("{}", terminal::port_in_use(u64::from(*.0)))]
     PortInUse(u16),
     #[error("No port from {FIRST_PORT} to {LAST_PORT} is free. Choose another with --port.")]
     NoFreePort,
diff --git a/crates/bigjson/src/server/program.rs b/crates/bigjson/src/server/program.rs
index a28890b..01a46a8 100644
--- a/crates/bigjson/src/server/program.rs
+++ b/crates/bigjson/src/server/program.rs
@@ -7,6 +7,7 @@ use std::process::ExitCode;
 use std::time::Duration;
 
 use bigjson_core::cond::STACK_BYTES;
+use bigjson_text::{Text, terminal};
 use tokio::runtime::{Builder, Runtime};
 use tracing_subscriber::filter::{LevelFilter, Targets};
 use tracing_subscriber::layer::SubscriberExt;
@@ -23,9 +24,7 @@ pub(crate) const END_TIME_MAX: Duration = Duration::from_millis(200);
 pub(super) fn run(mut options: Options) -> ExitCode {
     // Before anything else is done, and never a wait for somebody who types.
     if options.sources.input().is_some() && io::stdin().is_terminal() {
-        complain(
-            "Nothing is piped into bigjson. For example: kubectl logs my-pod | bigjson --from-pipe",
-        );
+        say_problem(&terminal::NOTHING_PIPED);
         return ExitCode::from(2);
     }
     if options.verbose {
@@ -185,6 +184,11 @@ pub(crate) fn complain(text: impl Display) {
     let _ = writeln!(io::stderr(), "{}", printable(&text.to_string()));
 }
 
+/// The door for a text of the catalogue, on standard error. `complain` is the old one.
+pub(crate) fn say_problem(text: &Text) {
+    complain(text);
+}
+
 /// The text without what a terminal acts on, or what turns the direction of the text
 /// around: with that, a name can look like another one.
 pub(crate) fn printable(text: &str) -> String {
diff --git a/web/biome.json b/web/biome.json
index 86ef5b9..3872366 100644
--- a/web/biome.json
+++ b/web/biome.json
@@ -2,7 +2,7 @@
   "$schema": "./node_modules/@biomejs/biome/configuration_schema.json",
   "root": true,
   "files": {
-    "includes": ["**", "!src/protocol", "!dist"]
+    "includes": ["**", "!src/protocol", "!src/texts", "!dist"]
   },
   "formatter": {
     "indentStyle": "space",
````

`web/src/banner.ts`: `h` and `openDialog` come from `./doors.ts`; each text becomes `banners.…`; the sentence about a session made by somebody else is put in with `say(text, banners.madeByAnother(length))`; the command in `code` and the paths in the list go through `data(…)`.

### Task 1: The catalogue

**File: `crates/bigjson-text/Cargo.toml`**

````toml
[package]
name = "bigjson-text"
description = "Every text of bigjson that a user can see."
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true
repository.workspace = true
publish.workspace = true

[lints]
workspace = true

[dev-dependencies]
serde_json.workspace = true
````

**File: `crates/bigjson-text/src/lib.rs`**

````rust
//! Every text of bigjson that a user can see.
//!
//! The texts are in `texts/`, one file for each area. `cargo texts` writes `src/areas/`
//! and `web/src/texts/` from them. Only this crate can make a [`Text`] out of words.

use std::borrow::Cow;
use std::fmt::{self, Display};

// Written by `cargo texts`, one line for each message, so rustfmt leaves it alone.
#[rustfmt::skip]
mod areas;
pub mod format;

pub use areas::*;

/// A text for the user: a message of the catalogue, or something of the user's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text(Cow<'static, str>);

impl Text {
    pub(crate) const fn fixed(words: &'static str) -> Self {
        Self(Cow::Borrowed(words))
    }

    pub(crate) const fn made(words: String) -> Self {
        Self(Cow::Owned(words))
    }

    /// A name, a path or a value of the user's own, or what the system says. Never words
    /// of bigjson: a reviewer looks at each use.
    #[must_use]
    pub fn data(value: impl Display) -> Self {
        Self::made(value.to_string())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Display for Text {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<Text> for String {
    fn from(text: Text) -> Self {
        text.0.into_owned()
    }
}
````

**File: `crates/bigjson-text/src/format.rs`**

````rust
//! How numbers, sizes, shares and times are written. `web/src/format.ts` does the same:
//! the tests of both sides read `tests/values.json`.

/// 1204 -> "1,204".
#[must_use]
pub fn number(value: u64) -> String {
    let digits = value.to_string();
    let mut written = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            written.push(',');
        }
        written.push(digit);
    }
    written
}

/// "1 record", "1,204 records".
#[must_use]
pub fn counted(value: u64, one: &str, other: &str) -> String {
    format!("{} {}", number(value), if value == 1 { one } else { other })
}

/// 1 KB has 1,000 bytes.
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "sizes are below 2^53")]
pub fn bytes(value: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut size = value as f64;
    let mut unit = 0;
    while size >= 1_000.0 && unit < units.len() - 1 {
        size /= 1_000.0;
        unit += 1;
    }
    let digits = usize::from(size < 100.0 && unit > 0);
    format!("{} {}", fixed(size, digits), units[unit])
}

/// 0.0312 -> "3.1%". Never rounds a rare share down to 0 or up to 100.
#[must_use]
pub fn percent(share: f64) -> String {
    percent_with(share, 1)
}

/// The same with two decimals.
#[must_use]
pub fn percent2(share: f64) -> String {
    percent_with(share, 2)
}

/// The same without decimals.
#[must_use]
pub fn percent0(share: f64) -> String {
    percent_with(share, 0)
}

/// 1400 -> "1.4 s".
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "times are below 2^53")]
pub fn seconds(milliseconds: u64) -> String {
    format!("{} s", fixed(milliseconds as f64 / 1_000.0, 1))
}

fn percent_with(share: f64, digits: usize) -> String {
    let percent = share * 100.0;
    if percent <= 0.0 {
        return "0%".to_owned();
    }
    if percent >= 100.0 {
        return "100%".to_owned();
    }
    let smallest = [1.0, 0.1, 0.01][digits];
    if percent < smallest {
        return format!("<{smallest}%");
    }
    if percent > 100.0 - smallest {
        return format!(">{}%", fixed(100.0 - smallest, digits));
    }
    let written = fixed(percent, digits);
    let short = if digits > 0 {
        written.trim_end_matches('0').trim_end_matches('.')
    } else {
        &written
    };
    format!("{short}%")
}

/// `toFixed` of JavaScript: of two numbers that are equally near, the larger one. Rust
/// takes the even one: 1.25 would be 1.2 here and 1.3 in the page.
fn fixed(value: f64, digits: usize) -> String {
    let long = format!("{value:.30}");
    let point = long.find('.').unwrap_or(long.len());
    let rest = long.get(point + 1 + digits..).unwrap_or("");
    let is_tie = rest.starts_with('5') && rest[1..].bytes().all(|digit| digit == b'0');
    if is_tie {
        let step = [0.5, 0.05, 0.005][digits];
        format!("{:.digits$}", value + step / 2.0)
    } else {
        format!("{value:.digits$}")
    }
}
````

**File: `crates/bigjson-text/texts/units.toml`**

````toml
# What is counted: `{count:record}` is "1 record" or "1,204 records".
file = { one = "file", other = "files" }
record = { one = "record", other = "records" }
````

**File: `crates/bigjson-text/texts/banners.toml`**

````toml
# The banners above the records.

[reload]
kind = "action"
text = "Reload"

[changed]
kind = "warning"
text = "This file changed on disk."

[deleted]
kind = "warning"
text = "This file was deleted. bigjson still shows what it had open."

[records_added_unknown]
kind = "notification"
text = "Records were added."

[records_added]
kind = "notification"
one = "{count:record} was added."
other = "{count:record} were added."

[of_file]
kind = "notification"
where = "a file that is not on the screen"
text = "{file}: {notification:text}"

[close]
kind = "action"
text = "Close"

[since_session]
kind = "hint"
text = "This file changed since the session was used. The place can differ."

[show_them]
kind = "action"
text = "Show them"

[open_all]
kind = "action"
text = "Open them all"

[not_opened_title]
kind = "title"
text = "Files that were not opened"

[made_by_another]
kind = "warning"
one = "This session was made by somebody else. {count:file} was not opened."
other = "This session was made by somebody else. {count:file} were not opened."

[connecting]
kind = "status"
text = "Connecting again…"

[stopped]
kind = "error"
text = "bigjson stopped."

[start_with_session]
kind = "hint"
text = "Start it again with this session."

[start_again]
kind = "hint"
text = "Start it again: "

[object_empty]
kind = "empty"
text = "This object has no members."

[file_empty]
kind = "empty"
text = "This file has no records."

[list_empty]
kind = "empty"
text = "This list is empty."
````

**File: `crates/bigjson-text/texts/paths.toml`**

````toml
# Paths that a page or the command line gives.

[no_file_name]
kind = "error"
code = "not_found"
text = "The path does not end with the name of a file"

[too_long]
kind = "error"
code = "not_found"
text = "The path is too long"

[outside_root]
kind = "error"
code = "outside_root"
text = "{path} is outside the folders given with --root"
````

**File: `crates/bigjson-text/texts/terminal.toml`**

````toml
# `--help` and what the program prints.

[port]
kind = "help"
text = "Use this port"

[port_in_use]
kind = "error"
text = "Port {port:plain} is in use. Choose another with --port."

[nothing_piped]
kind = "error"
text = "Nothing is piped into bigjson. For example: kubectl logs my-pod | bigjson --from-pipe"
````

**File: `crates/bigjson-text/tests/format.rs`**

````rust
//! Numbers look the same here and in the page: `web/test/format.test.ts` reads the same
//! file.

use bigjson_text::format;
use serde_json::Value;

#[test]
fn numbers_are_written_as_in_the_page() {
    let rows: Vec<Value> = serde_json::from_str(include_str!("values.json")).expect("the values");
    assert!(rows.len() > 100);
    for row in rows {
        let whole = || row["value"].as_u64().expect("a whole number");
        let share = || row["value"].as_f64().expect("a number");
        let written = match row["format"].as_str().expect("a format") {
            "number" => format::number(whole()),
            "bytes" => format::bytes(whole()),
            "seconds" => format::seconds(whole()),
            "record" => format::counted(whole(), "record", "records"),
            "percent" => format::percent(share()),
            "percent0" => format::percent0(share()),
            "percent2" => format::percent2(share()),
            other => panic!("no format {other}"),
        };
        assert_eq!(row["text"], written, "{row}");
    }
}
````

**File: `crates/bigjson-text/tests/values.json`**

````json
[
  {"format":"number","value":0,"text":"0"},
  {"format":"bytes","value":0,"text":"0 B"},
  {"format":"seconds","value":0,"text":"0.0 s"},
  {"format":"record","value":0,"text":"0 records"},
  {"format":"number","value":1,"text":"1"},
  {"format":"bytes","value":1,"text":"1 B"},
  {"format":"seconds","value":1,"text":"0.0 s"},
  {"format":"record","value":1,"text":"1 record"},
  {"format":"number","value":2,"text":"2"},
  {"format":"bytes","value":2,"text":"2 B"},
  {"format":"seconds","value":2,"text":"0.0 s"},
  {"format":"record","value":2,"text":"2 records"},
  {"format":"number","value":999,"text":"999"},
  {"format":"bytes","value":999,"text":"999 B"},
  {"format":"seconds","value":999,"text":"1.0 s"},
  {"format":"record","value":999,"text":"999 records"},
  {"format":"number","value":1000,"text":"1,000"},
  {"format":"bytes","value":1000,"text":"1.0 KB"},
  {"format":"seconds","value":1000,"text":"1.0 s"},
  {"format":"record","value":1000,"text":"1,000 records"},
  {"format":"number","value":1204,"text":"1,204"},
  {"format":"bytes","value":1204,"text":"1.2 KB"},
  {"format":"seconds","value":1204,"text":"1.2 s"},
  {"format":"record","value":1204,"text":"1,204 records"},
  {"format":"number","value":1250,"text":"1,250"},
  {"format":"bytes","value":1250,"text":"1.3 KB"},
  {"format":"seconds","value":1250,"text":"1.3 s"},
  {"format":"record","value":1250,"text":"1,250 records"},
  {"format":"number","value":1350,"text":"1,350"},
  {"format":"bytes","value":1350,"text":"1.4 KB"},
  {"format":"seconds","value":1350,"text":"1.4 s"},
  {"format":"record","value":1350,"text":"1,350 records"},
  {"format":"number","value":1450,"text":"1,450"},
  {"format":"bytes","value":1450,"text":"1.4 KB"},
  {"format":"seconds","value":1450,"text":"1.4 s"},
  {"format":"record","value":1450,"text":"1,450 records"},
  {"format":"number","value":1750,"text":"1,750"},
  {"format":"bytes","value":1750,"text":"1.8 KB"},
  {"format":"seconds","value":1750,"text":"1.8 s"},
  {"format":"record","value":1750,"text":"1,750 records"},
  {"format":"number","value":9949,"text":"9,949"},
  {"format":"bytes","value":9949,"text":"9.9 KB"},
  {"format":"seconds","value":9949,"text":"9.9 s"},
  {"format":"record","value":9949,"text":"9,949 records"},
  {"format":"number","value":9950,"text":"9,950"},
  {"format":"bytes","value":9950,"text":"9.9 KB"},
  {"format":"seconds","value":9950,"text":"9.9 s"},
  {"format":"record","value":9950,"text":"9,950 records"},
  {"format":"number","value":99949,"text":"99,949"},
  {"format":"bytes","value":99949,"text":"99.9 KB"},
  {"format":"seconds","value":99949,"text":"99.9 s"},
  {"format":"record","value":99949,"text":"99,949 records"},
  {"format":"number","value":99950,"text":"99,950"},
  {"format":"bytes","value":99950,"text":"100.0 KB"},
  {"format":"seconds","value":99950,"text":"100.0 s"},
  {"format":"record","value":99950,"text":"99,950 records"},
  {"format":"number","value":99999,"text":"99,999"},
  {"format":"bytes","value":99999,"text":"100.0 KB"},
  {"format":"seconds","value":99999,"text":"100.0 s"},
  {"format":"record","value":99999,"text":"99,999 records"},
  {"format":"number","value":100500,"text":"100,500"},
  {"format":"bytes","value":100500,"text":"101 KB"},
  {"format":"seconds","value":100500,"text":"100.5 s"},
  {"format":"record","value":100500,"text":"100,500 records"},
  {"format":"number","value":999499,"text":"999,499"},
  {"format":"bytes","value":999499,"text":"999 KB"},
  {"format":"seconds","value":999499,"text":"999.5 s"},
  {"format":"record","value":999499,"text":"999,499 records"},
  {"format":"number","value":999999,"text":"999,999"},
  {"format":"bytes","value":999999,"text":"1000 KB"},
  {"format":"seconds","value":999999,"text":"1000.0 s"},
  {"format":"record","value":999999,"text":"999,999 records"},
  {"format":"number","value":1000000,"text":"1,000,000"},
  {"format":"bytes","value":1000000,"text":"1.0 MB"},
  {"format":"seconds","value":1000000,"text":"1000.0 s"},
  {"format":"record","value":1000000,"text":"1,000,000 records"},
  {"format":"number","value":1250000,"text":"1,250,000"},
  {"format":"bytes","value":1250000,"text":"1.3 MB"},
  {"format":"seconds","value":1250000,"text":"1250.0 s"},
  {"format":"record","value":1250000,"text":"1,250,000 records"},
  {"format":"number","value":41000000,"text":"41,000,000"},
  {"format":"bytes","value":41000000,"text":"41.0 MB"},
  {"format":"seconds","value":41000000,"text":"41000.0 s"},
  {"format":"record","value":41000000,"text":"41,000,000 records"},
  {"format":"number","value":67108864,"text":"67,108,864"},
  {"format":"bytes","value":67108864,"text":"67.1 MB"},
  {"format":"seconds","value":67108864,"text":"67108.9 s"},
  {"format":"record","value":67108864,"text":"67,108,864 records"},
  {"format":"number","value":310400000,"text":"310,400,000"},
  {"format":"bytes","value":310400000,"text":"310 MB"},
  {"format":"seconds","value":310400000,"text":"310400.0 s"},
  {"format":"record","value":310400000,"text":"310,400,000 records"},
  {"format":"number","value":1234567890,"text":"1,234,567,890"},
  {"format":"bytes","value":1234567890,"text":"1.2 GB"},
  {"format":"seconds","value":1234567890,"text":"1234567.9 s"},
  {"format":"record","value":1234567890,"text":"1,234,567,890 records"},
  {"format":"number","value":50000000000,"text":"50,000,000,000"},
  {"format":"bytes","value":50000000000,"text":"50.0 GB"},
  {"format":"seconds","value":50000000000,"text":"50000000.0 s"},
  {"format":"record","value":50000000000,"text":"50,000,000,000 records"},
  {"format":"number","value":1200000000000,"text":"1,200,000,000,000"},
  {"format":"bytes","value":1200000000000,"text":"1.2 TB"},
  {"format":"seconds","value":1200000000000,"text":"1200000000.0 s"},
  {"format":"record","value":1200000000000,"text":"1,200,000,000,000 records"},
  {"format":"number","value":5000000000000000,"text":"5,000,000,000,000,000"},
  {"format":"bytes","value":5000000000000000,"text":"5000 TB"},
  {"format":"seconds","value":5000000000000000,"text":"5000000000000.0 s"},
  {"format":"record","value":5000000000000000,"text":"5,000,000,000,000,000 records"},
  {"format":"percent","value":0,"text":"0%"},
  {"format":"percent0","value":0,"text":"0%"},
  {"format":"percent2","value":0,"text":"0%"},
  {"format":"percent","value":0.000001,"text":"<0.1%"},
  {"format":"percent0","value":0.000001,"text":"<1%"},
  {"format":"percent2","value":0.000001,"text":"<0.01%"},
  {"format":"percent","value":0.00005,"text":"<0.1%"},
  {"format":"percent0","value":0.00005,"text":"<1%"},
  {"format":"percent2","value":0.00005,"text":"<0.01%"},
  {"format":"percent","value":0.0001,"text":"<0.1%"},
  {"format":"percent0","value":0.0001,"text":"<1%"},
  {"format":"percent2","value":0.0001,"text":"0.01%"},
  {"format":"percent","value":0.00099,"text":"<0.1%"},
  {"format":"percent0","value":0.00099,"text":"<1%"},
  {"format":"percent2","value":0.00099,"text":"0.1%"},
  {"format":"percent","value":0.001,"text":"0.1%"},
  {"format":"percent0","value":0.001,"text":"<1%"},
  {"format":"percent2","value":0.001,"text":"0.1%"},
  {"format":"percent","value":0.00125,"text":"0.1%"},
  {"format":"percent0","value":0.00125,"text":"<1%"},
  {"format":"percent2","value":0.00125,"text":"0.13%"},
  {"format":"percent","value":0.0025,"text":"0.3%"},
  {"format":"percent0","value":0.0025,"text":"<1%"},
  {"format":"percent2","value":0.0025,"text":"0.25%"},
  {"format":"percent","value":0.0312,"text":"3.1%"},
  {"format":"percent0","value":0.0312,"text":"3%"},
  {"format":"percent2","value":0.0312,"text":"3.12%"},
  {"format":"percent","value":0.03125,"text":"3.1%"},
  {"format":"percent0","value":0.03125,"text":"3%"},
  {"format":"percent2","value":0.03125,"text":"3.13%"},
  {"format":"percent","value":0.05,"text":"5%"},
  {"format":"percent0","value":0.05,"text":"5%"},
  {"format":"percent2","value":0.05,"text":"5%"},
  {"format":"percent","value":0.12345,"text":"12.3%"},
  {"format":"percent0","value":0.12345,"text":"12%"},
  {"format":"percent2","value":0.12345,"text":"12.35%"},
  {"format":"percent","value":0.125,"text":"12.5%"},
  {"format":"percent0","value":0.125,"text":"13%"},
  {"format":"percent2","value":0.125,"text":"12.5%"},
  {"format":"percent","value":0.5,"text":"50%"},
  {"format":"percent0","value":0.5,"text":"50%"},
  {"format":"percent2","value":0.5,"text":"50%"},
  {"format":"percent","value":0.505,"text":"50.5%"},
  {"format":"percent0","value":0.505,"text":"51%"},
  {"format":"percent2","value":0.505,"text":"50.5%"},
  {"format":"percent","value":0.66666,"text":"66.7%"},
  {"format":"percent0","value":0.66666,"text":"67%"},
  {"format":"percent2","value":0.66666,"text":"66.67%"},
  {"format":"percent","value":0.99,"text":"99%"},
  {"format":"percent0","value":0.99,"text":"99%"},
  {"format":"percent2","value":0.99,"text":"99%"},
  {"format":"percent","value":0.995,"text":"99.5%"},
  {"format":"percent0","value":0.995,"text":">99%"},
  {"format":"percent2","value":0.995,"text":"99.5%"},
  {"format":"percent","value":0.9985,"text":"99.9%"},
  {"format":"percent0","value":0.9985,"text":">99%"},
  {"format":"percent2","value":0.9985,"text":"99.85%"},
  {"format":"percent","value":0.999,"text":"99.9%"},
  {"format":"percent0","value":0.999,"text":">99%"},
  {"format":"percent2","value":0.999,"text":"99.9%"},
  {"format":"percent","value":0.9995,"text":">99.9%"},
  {"format":"percent0","value":0.9995,"text":">99%"},
  {"format":"percent2","value":0.9995,"text":"99.95%"},
  {"format":"percent","value":0.99985,"text":">99.9%"},
  {"format":"percent0","value":0.99985,"text":">99%"},
  {"format":"percent2","value":0.99985,"text":"99.98%"},
  {"format":"percent","value":0.9999,"text":">99.9%"},
  {"format":"percent0","value":0.9999,"text":">99%"},
  {"format":"percent2","value":0.9999,"text":"99.99%"},
  {"format":"percent","value":0.999999,"text":">99.9%"},
  {"format":"percent0","value":0.999999,"text":">99%"},
  {"format":"percent2","value":0.999999,"text":">99.99%"},
  {"format":"percent","value":1,"text":"100%"},
  {"format":"percent0","value":1,"text":"100%"},
  {"format":"percent2","value":1,"text":"100%"}
]
````

**File: `crates/bigjson-text-tools/Cargo.toml`**

````toml
[package]
name = "bigjson-text-tools"
description = "Writes and checks the texts of bigjson: cargo texts, cargo old-doors."
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true
repository.workspace = true
publish.workspace = true

[lints]
workspace = true

# No crate of this workspace: this has to compile when a written file of `bigjson-text`
# does not, or nobody could write it again.
[dev-dependencies]
regex.workspace = true
toml.workspace = true
````

**File: `crates/bigjson-text-tools/src/lib.rs`**

````rust
//! The tests of this package write and check the texts of `crates/bigjson-text/texts/`.
//! `cargo texts` writes them as Rust and TypeScript; see `.cargo/config.toml`.
````

**File: `crates/bigjson-text-tools/moved.mjs`**

````js
// Shows a reviewer that a move has changed no words:
//   node crates/bigjson-text-tools/moved.mjs origin/main
// It takes the strings that are gone from the code since then, and the forms of the
// catalogue that are new, and pairs those with the same words. What is left it prints.
import { execFileSync } from 'node:child_process';

const git = (...words) => execFileSync('git', words, { encoding: 'utf8', maxBuffer: 1 << 28 });
const base = git('merge-base', process.argv[2] ?? 'origin/main', 'HEAD').trim();
const changed = git('diff', '--name-only', base, 'HEAD').split('\n').filter(Boolean);
const at = (commit, file) => {
  try {
    return execFileSync('git', ['show', `${commit}:${file}`], { encoding: 'utf8', stdio: 'pipe' });
  } catch {
    return '';
  }
};

/** Every string of a file. Places become `{}`, line ends in a Rust string go. */
function strings(code) {
  const found = [];
  const quoted = /\/\/[^\n]*|r#"([\s\S]*?)"#|"((?:[^"\\]|\\[\s\S])*)"|'((?:[^'\\\n]|\\.)*)'|`((?:[^`\\]|\\[\s\S])*)`/g;
  for (const match of code.matchAll(quoted)) {
    const text = match[1] ?? match[2] ?? match[3] ?? match[4];
    if (text !== undefined) found.push(plain(text));
  }
  return found;
}

const plain = (text) =>
  text
    .replace(/\\\n\s*/g, '')
    .replace(/\\u\{?([0-9a-fA-F]{4})\}?/g, (_, code) => String.fromCodePoint(Number.parseInt(code, 16)))
    .replace(/\\n/g, '\n')
    .replace(/\\(.)/g, '$1')
    .replace(/\{\{/g, '\u0001')
    .replace(/\}\}/g, '\u0002')
    .replace(/\$?\{[^{}]*\}/g, '{}')
    .replaceAll('\u0001', '{')
    .replaceAll('\u0002', '}');

function count(texts) {
  const counts = new Map();
  for (const text of texts) counts.set(text, (counts.get(text) ?? 0) + 1);
  return counts;
}

const isWords = (text) => /[A-Za-z]{2}/.test(text.replaceAll('{}', ''));
const gone = new Map();
for (const file of changed) {
  if (!/\.(rs|ts)$/.test(file) || /\/(test|tests|e2e|contract|texts|areas)(\/|\.)/.test(file)) continue;
  const now = count(strings(at('HEAD', file)));
  for (const [text, uses] of count(strings(at(base, file)))) {
    if (uses > (now.get(text) ?? 0) && isWords(text)) gone.set(text, file);
  }
}
const forms = (commit) =>
  changed
    .filter((file) => file.startsWith('crates/bigjson-text/texts/'))
    .flatMap((file) =>
      [...at(commit, file).matchAll(/^(?:text|one|other) = (?:"((?:[^"\\]|\\.)*)"|'([^'\n]*)')/gm)].map((match) =>
        plain(match[1] ?? match[2]),
      ),
    );
const before = new Set(forms(base));
const made = [...new Set(forms('HEAD'))].filter((text) => !before.has(text));
const same = made.filter((text) => gone.has(text));
console.log(`${same.length} texts moved with the same words.`);
const alone = made.filter((text) => !gone.has(text));
const left = [...gone].filter(([text]) => !same.includes(text));
if (alone.length > 0) console.log(`\nIn the catalogue, and no string like it is gone:\n${alone.map((text) => `  ${text}`).join('\n')}`);
if (left.length > 0) console.log(`\nGone from the code, and not in the catalogue:\n${left.map(([text, file]) => `  ${text}   (${file})`).join('\n')}`);
````

**File: `crates/bigjson-text-tools/tests/support/mod.rs`**

````rust
//! Reads the texts of `texts/`, for the tests of the texts.

#![allow(dead_code, reason = "each test uses a part of it")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const KINDS: [&str; 14] = [
    "action",
    "title",
    "label",
    "hint",
    "placeholder",
    "status",
    "empty",
    "notification",
    "question",
    "warning",
    "error",
    "reason",
    "help",
    "reader",
];

/// One message, or both forms of it.
#[derive(Clone, Debug)]
pub struct Message {
    /// The file without its ending.
    pub area: String,
    /// The table in the file.
    pub name: String,
    pub kind: String,
    /// The code of the protocol that it belongs to.
    pub code: Option<String>,
    /// One text, or `one` and `other`.
    pub forms: Vec<Vec<Part>>,
    /// The forms as they stand in the file.
    pub written: Vec<String>,
}

impl Message {
    pub fn id(&self) -> String {
        format!("{}.{}", self.area, self.name)
    }

    /// Name and type of each place, in the order of the last form.
    pub fn places(&self) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = Vec::new();
        for part in self.forms.iter().rev().flatten() {
            if let Part::Place(name, of) = part
                && !found.iter().any(|(known, _)| known == name)
            {
                found.push((name.clone(), of.clone()));
            }
        }
        found
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Words(String),
    /// Its name and its type.
    Place(String, String),
}

pub struct Unit {
    pub one: String,
    pub other: String,
}

pub struct Catalogue {
    pub units: BTreeMap<String, Unit>,
    /// Sorted by area and name.
    pub messages: Vec<Message>,
}

pub fn root() -> PathBuf {
    repository().join("crates/bigjson-text")
}

pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn read(path: &Path) -> String {
    let text = fs::read_to_string(path);
    text.unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// `{name:type}` is a place, `{name}` one for data, `{{` and `}}` are braces.
pub fn parts(text: &str) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    let mut words = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        words.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some(after) = rest.strip_prefix("{{") {
            words.push('{');
            rest = after;
        } else if let Some(after) = rest.strip_prefix("}}") {
            words.push('}');
            rest = after;
        } else if let Some((place, after)) = rest
            .strip_prefix('{')
            .and_then(|inside| inside.split_once('}'))
        {
            let (name, of) = place.split_once(':').unwrap_or((place, "data"));
            if !is_name(name) || !is_name(of) {
                return Err(format!("{{{place}}} is no place. Write {{{{ for a brace"));
            }
            if !words.is_empty() {
                parts.push(Part::Words(std::mem::take(&mut words)));
            }
            parts.push(Part::Place(name.to_owned(), of.to_owned()));
            rest = after;
        } else {
            return Err("a brace stands alone. Write it twice".to_owned());
        }
    }
    words.push_str(rest);
    if !words.is_empty() {
        parts.push(Part::Words(words));
    }
    Ok(parts)
}

/// Small letters, digits and `_`, and no word that Rust or TypeScript keeps.
pub fn is_name(name: &str) -> bool {
    const KEPT: [&str; 28] = [
        "as", "async", "await", "break", "case", "catch", "class", "const", "continue", "default",
        "delete", "do", "else", "enum", "export", "false", "for", "if", "in", "let", "loop",
        "match", "move", "new", "self", "static", "true", "type",
    ];
    name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        && !KEPT.contains(&name)
}

fn text_of(table: &toml::Table, name: &str) -> Option<String> {
    Some(table.get(name)?.as_str()?.to_owned())
}

fn message(area: &str, name: &str, table: &toml::Table) -> Message {
    let at = format!("{area}.{name}");
    assert!(is_name(name), "{at}: this name cannot be used");
    for key in table.keys() {
        let known = ["kind", "code", "where", "text", "one", "other"];
        assert!(known.contains(&key.as_str()), "{at}: `{key}` is not known");
    }
    let kind = text_of(table, "kind").unwrap_or_else(|| panic!("{at}: `kind` is missing"));
    assert!(KINDS.contains(&kind.as_str()), "{at}: no kind `{kind}`");
    let get = |name| text_of(table, name);
    let written = match (get("text"), get("one"), get("other")) {
        (Some(text), None, None) => vec![text],
        (None, Some(one), Some(other)) => vec![one, other],
        _ => panic!("{at}: give `text`, or `one` and `other`"),
    };
    let forms = written.iter().map(|text| parts(text));
    let forms: Result<Vec<_>, _> = forms.collect();
    let is_seen = |c: char| {
        !c.is_control()
            && !('\u{2028}'..='\u{202e}').contains(&c)
            && !('\u{2066}'..='\u{2069}').contains(&c)
    };
    let is_clean = written.iter().all(|text| text.chars().all(is_seen));
    assert!(
        is_clean,
        "{at}: a character that nobody sees. For a name of the user: {{name:apart}}"
    );
    Message {
        area: area.to_owned(),
        name: name.to_owned(),
        kind,
        code: get("code"),
        forms: forms.unwrap_or_else(|problem| panic!("{at}: {problem}")),
        written,
    }
}

pub fn catalogue() -> Catalogue {
    let mut units = BTreeMap::new();
    let mut messages = Vec::new();
    let folder = root().join("texts");
    let mut files: Vec<PathBuf> = fs::read_dir(&folder)
        .expect("the folder of the texts")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    files.sort();
    for path in files {
        let area = path.file_stem().expect("a name").to_string_lossy();
        let table: toml::Table = read(&path)
            .parse()
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        for (name, value) in &table {
            let value = value.as_table().unwrap_or_else(|| panic!("{area}.{name}"));
            if area == "units" {
                let form = |form| text_of(value, form).unwrap_or_else(|| panic!("{name}: {form}"));
                let (one, other) = (form("one"), form("other"));
                units.insert(name.clone(), Unit { one, other });
            } else {
                messages.push(message(&area, name, value));
            }
        }
    }
    messages.sort_by_key(Message::id);
    Catalogue { units, messages }
}
````

**File: `crates/bigjson-text-tools/tests/texts.rs`**

````rust
//! `src/areas/` and `web/src/texts/` are written from `texts/` by `cargo texts`. The tests
//! here fail when they are out of date.

mod support;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use support::{Catalogue, Message, Part, Unit, catalogue, read, repository, root};

const NOTE: &str = "// Written from crates/bigjson-text/texts/. Do not edit.\n\
                    // To write it again: cargo texts\n";

/// What the types of places are in both languages, and how they are written.
fn place(units: &BTreeMap<String, Unit>, name: &str, of: &str) -> [(String, String); 2] {
    let ts = camel(name);
    let pair = |rust: &str, value: String, page: &str, shown: String| {
        [(rust.to_owned(), value), (page.to_owned(), shown)]
    };
    let number = |rust: &str, page: &str| {
        let value = format!("format::{of}({name})");
        pair(rust, value, "number", format!("{page}({ts})"))
    };
    match of {
        "data" | "system" => pair("impl Display", name.to_owned(), "string", ts),
        "apart" => {
            let value = format!("format!(\"\\u{{2068}}{{{name}}}\\u{{2069}}\")");
            let shown = format!("`\\u2068${{{ts}}}\\u2069`");
            pair("impl Display", value, "string", shown)
        }
        "text" => pair("&Text", name.to_owned(), "Text", ts),
        "plain" => pair("u64", name.to_owned(), "number", ts),
        "number" => number("u64", "formatCount"),
        "bytes" => number("u64", "formatBytes"),
        "seconds" => number("u64", "formatSeconds"),
        "percent" => number("f64", "formatPercent"),
        "percent0" | "percent2" => {
            let digits = &of["percent".len()..];
            let shown = format!("formatPercent({ts}, {digits})");
            pair("f64", format!("format::{of}({name})"), "number", shown)
        }
        unit => {
            let Unit { one, other } = units
                .get(unit)
                .unwrap_or_else(|| panic!("{name}: no unit and no type `{unit}`"));
            let value = format!("format::counted({name}, {one:?}, {other:?})");
            pair(
                "u64",
                value,
                "number",
                format!("plural({ts}, '{one}', '{other}')"),
            )
        }
    }
}

/// The place that decides between `one` and `other`: the first that is a number.
fn chooser(message: &Message, places: &[(String, String)]) -> String {
    let words = ["data", "system", "apart", "text"];
    let found = places.iter().find(|(_, of)| !words.contains(&of.as_str()));
    let found = found.unwrap_or_else(|| panic!("{}: two forms and no number", message.id()));
    found.0.clone()
}

fn camel(name: &str) -> String {
    let mut parts = name.split('_');
    let mut whole = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        whole.extend(part.chars().take(1).map(|first| first.to_ascii_uppercase()));
        whole.push_str(part.get(1..).unwrap_or_default());
    }
    whole
}

/// The words of a message in a comment, which `*/` would end.
fn comment(message: &Message) -> String {
    message.written.join(" | ").replace("*/", "* /")
}

fn rust_form(form: &[Part]) -> String {
    let mut pattern = String::new();
    for part in form {
        match part {
            Part::Words(words) => pattern.push_str(&words.replace('{', "{{").replace('}', "}}")),
            Part::Place(name, _) => {
                let _ = write!(pattern, "{{{name}}}");
            }
        }
    }
    format!("Text::made(format!({pattern:?}))")
}

fn typescript_form(form: &[Part], shown: &BTreeMap<String, String>) -> String {
    let mut pattern = String::new();
    for part in form {
        match part {
            Part::Words(words) => {
                let words = words.replace('\\', "\\\\").replace('`', "\\`");
                pattern.push_str(&words.replace("${", "\\${"));
            }
            Part::Place(name, _) => {
                let _ = write!(pattern, "${{{}}}", shown[name]);
            }
        }
    }
    format!("made(`{pattern}`)")
}

fn rust(catalogue: &Catalogue, messages: &[&Message]) -> String {
    let mut out =
        format!("{NOTE}\n#![allow(unused_imports, reason = \"an area can do without\")]\n");
    out.push_str("#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = \"generated\")]\n\n");
    out.push_str("use std::fmt::Display;\n\nuse crate::{Text, format};\n");
    for message in messages {
        let places = message.places();
        let _ = write!(out, "\n/// {}: {}\n", message.kind, comment(message));
        if places.is_empty() {
            let Part::Words(words) = &message.forms[0][0] else {
                panic!("{}: no words", message.id());
            };
            let name = message.name.to_uppercase();
            let _ = writeln!(out, "pub static {name}: Text = Text::fixed({words:?});");
            continue;
        }
        let mut arguments = Vec::new();
        let mut lets = String::new();
        for (name, of) in &places {
            let [(rust, value), _] = place(&catalogue.units, name, of);
            arguments.push(format!("{name}: {rust}"));
            if value != *name {
                let _ = write!(lets, "let {name} = {value}; ");
            }
        }
        let body = match &message.forms[..] {
            [one, other] => {
                let by = chooser(message, &places);
                let (one, other) = (rust_form(one), rust_form(other));
                lets.insert_str(0, &format!("let is_one = {by} == 1; "));
                format!("{lets}if is_one {{ {one} }} else {{ {other} }}")
            }
            forms => format!("{lets}{}", rust_form(&forms[0])),
        };
        let (name, arguments) = (&message.name, arguments.join(", "));
        let _ = writeln!(out, "pub fn {name}({arguments}) -> Text {{ {body} }}");
    }
    out
}

fn typescript(catalogue: &Catalogue, messages: &[&Message]) -> String {
    let mut body = String::new();
    for message in messages {
        let places = message.places();
        let name = camel(&message.name);
        let _ = write!(body, "\n/** {}: {} */\n", message.kind, comment(message));
        let mut shown = BTreeMap::new();
        let mut arguments = Vec::new();
        for (name, of) in &places {
            let [_, (page, value)] = place(&catalogue.units, name, of);
            arguments.push(format!("{}: {page}", camel(name)));
            shown.insert(name.clone(), value);
        }
        let forms: Vec<String> = message
            .forms
            .iter()
            .map(|form| typescript_form(form, &shown))
            .collect();
        let made = match &forms[..] {
            [one, other] => {
                let by = camel(&chooser(message, &places));
                format!("{by} === 1 ? {one} : {other}")
            }
            forms => forms[0].clone(),
        };
        let _ = if places.is_empty() {
            writeln!(body, "export const {name}: Text = /* @__PURE__ */ {made};")
        } else {
            let arguments = arguments.join(", ");
            writeln!(body, "export const {name} = ({arguments}): Text => {made};")
        };
    }
    let formats = [
        "formatBytes",
        "formatCount",
        "formatPercent",
        "formatSeconds",
        "plural",
    ];
    let used: Vec<&str> = formats
        .into_iter()
        .filter(|format| body.contains(&format!("{format}(")))
        .collect();
    let mut out = format!("{NOTE}\n");
    if !used.is_empty() {
        let _ = writeln!(out, "import {{ {} }} from '../format.ts';", used.join(", "));
    }
    out.push_str("import { made, type Text } from '../text.ts';\n");
    out + &body
}

/// Each file that is written: where it is, and what is in it.
fn wanted() -> BTreeMap<PathBuf, String> {
    let catalogue = catalogue();
    let mut areas: BTreeMap<&str, Vec<&Message>> = BTreeMap::new();
    for message in &catalogue.messages {
        areas.entry(&message.area).or_default().push(message);
    }
    let mut files = BTreeMap::new();
    let mut list = format!("{NOTE}\n");
    for (area, messages) in &areas {
        let _ = writeln!(list, "pub mod {area};");
        files.insert(
            folders()[0].join(format!("{area}.rs")),
            rust(&catalogue, messages),
        );
        files.insert(
            folders()[1].join(format!("{area}.ts")),
            typescript(&catalogue, messages),
        );
    }
    files.insert(root().join("src/areas.rs"), list);
    files
}

fn folders() -> [PathBuf; 2] {
    [root().join("src/areas"), repository().join("web/src/texts")]
}

fn present(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .map(|entries| {
            entries
                .map(|entry| entry.expect("an entry").path())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn the_written_texts_are_up_to_date() {
    let wanted = wanted();
    let mut stale: Vec<&PathBuf> = wanted
        .iter()
        .filter(|(path, text)| fs::read_to_string(path).ok().as_ref() != Some(*text))
        .map(|(path, _)| path)
        .collect();
    let there: Vec<PathBuf> = folders()
        .iter()
        .flat_map(|folder| present(folder))
        .collect();
    stale.extend(there.iter().filter(|path| !wanted.contains_key(*path)));
    assert!(
        stale.is_empty(),
        "out of date: {stale:?}. Run `cargo texts` and commit the result"
    );
}

#[test]
#[ignore = "writes files: run it with `cargo texts`"]
fn write_the_texts() {
    let wanted = wanted();
    for folder in folders() {
        fs::create_dir_all(&folder).expect("the folder can be made");
        for path in present(&folder) {
            if !wanted.contains_key(&path) {
                fs::remove_file(path).expect("an old file can be removed");
            }
        }
    }
    for (path, text) in &wanted {
        fs::write(path, text).expect("a file can be written");
    }
}

/// `code` names a code of the protocol, as the page knows it.
#[test]
fn every_code_is_one_of_the_protocol() {
    let protocol = read(&repository().join("web/src/protocol/index.ts"));
    let line = protocol
        .lines()
        .find(|line| line.starts_with("export type ErrorCode"));
    let line = line.expect("the codes of the protocol");
    for message in catalogue().messages {
        if let Some(code) = &message.code {
            assert_eq!(
                message.kind,
                "error",
                "{}: only an error has a code",
                message.id()
            );
            assert!(
                line.contains(&format!("\"{code}\"")),
                "{}: no code `{code}`",
                message.id()
            );
        }
    }
}
````

**File: `crates/bigjson-text-tools/tests/doors.rs`**

````rust
//! The old doors take any words. `old-doors.txt` says how often each file uses them. The
//! numbers only go down, and a file that is not in the list has none.

mod support;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use regex::Regex;
use support::{read, repository, root};

/// Where to look, and what an old door looks like there.
const DOORS: [(&str, &str); 4] = [
    (
        "crates/bigjson/src",
        r#"\bFailure::new\(|\bcomplain\(|#\[error\("[^{"]|\bio::stderr\(|\bwriteln!\(out\b|\be?print(?:ln)?!\("#,
    ),
    (
        "crates/bigjson-core/src",
        r#"#\[error\("[^{"]|#\[error\("\{\w|\b(?:fail|fail_at|mistake|misfit|push_error|push_bad|push_bad_part|push_open)\("#,
    ),
    (
        "web/src/demo",
        r"\bnew Refusal\(|\bnew RequestError\(|\bnew QueryError\(|#(?:fail|failInside|bad|neverClosed)\(",
    ),
    (
        "web/src",
        r"import \{[^}]*\bh\b[^}]*\} from '\./dom\.ts'|import \{[^}]*\b(?:toast|openMenu|openDialog|openPopover)\b[^}]*\} from '\./layers\.ts'|\.textContent = |\.title = |\.placeholder = |setAttribute\('aria-label'|\bnew RequestError\(|\.innerHTML = |\.(?:append|prepend|replaceChildren|before|after)\((?:[^()]*, )?['`]|\bas Text\b|\bmade\(",
    ),
];

/// These make the doors, so they hold the old ones too.
const MAKERS: [&str; 7] = [
    "web/src/doors.ts",
    "web/src/text.ts",
    "web/src/dom.ts",
    "web/src/layers.ts",
    "crates/bigjson/src/failure.rs",
    "crates/bigjson/src/server/program.rs",
    "crates/bigjson-text",
];

fn count(folder: &Path, find: &Regex, found: &mut BTreeMap<String, usize>) {
    for entry in fs::read_dir(folder).expect("a folder") {
        let path = entry.expect("an entry").path();
        let name = path
            .strip_prefix(repository())
            .expect("inside")
            .to_string_lossy();
        let name = name.replace('\\', "/");
        if path.is_dir() {
            if !["/tests", "/texts", "/protocol"]
                .iter()
                .any(|end| name.ends_with(end))
            {
                count(&path, find, found);
            }
        } else if name.ends_with(".rs") || name.ends_with(".ts") {
            let is_test = name.ends_with("tests.rs") || name.ends_with("testing.rs");
            if is_test
                || MAKERS.iter().any(|maker| name.starts_with(maker))
                || found.contains_key(&name)
            {
                continue;
            }
            let code = read(&path);
            // The tests of a module stand at its end.
            let code = code
                .split("\n#[cfg(test)]\nmod ")
                .next()
                .unwrap_or_default();
            found.insert(name, find.find_iter(code).count());
        }
    }
}

fn now() -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    for (folder, find) in DOORS {
        let find = Regex::new(find).expect("a pattern");
        count(&repository().join(folder), &find, &mut found);
    }
    found.retain(|_, uses| *uses > 0);
    found
}

fn listed() -> BTreeMap<String, usize> {
    let text = read(&root().join("old-doors.txt"));
    let lines = text.lines().map(|line| {
        let (uses, name) = line.split_once(' ').expect("a number and a file");
        (name.to_owned(), uses.parse().expect("a number"))
    });
    lines.collect()
}

#[test]
fn the_old_doors_are_used_no_more_often() {
    let (now, listed) = (now(), listed());
    let mut wrong = String::new();
    for (name, uses) in &now {
        let known = listed.get(name).copied().unwrap_or(0);
        if *uses > known {
            let _ = writeln!(
                wrong,
                "{name}: {uses} uses of an old door, {known} are allowed"
            );
        }
    }
    assert!(
        wrong.is_empty(),
        "{wrong}Put the text into crates/bigjson-text/texts/ and use the strict door"
    );
    let fewer = listed
        .iter()
        .any(|(name, known)| now.get(name).copied().unwrap_or(0) < *known);
    assert!(
        !fewer,
        "fewer uses than listed: run `cargo old-doors` and commit old-doors.txt"
    );
}

/// Writes the numbers of now, and never a higher one.
#[test]
#[ignore = "writes a file: run it with `cargo old-doors`"]
fn write_the_old_doors() {
    let path = root().join("old-doors.txt");
    let listed = if path.exists() { listed() } else { now() };
    let now = now();
    let mut out = String::new();
    for (name, known) in listed {
        let uses = now.get(&name).copied().unwrap_or(0).min(known);
        if uses > 0 {
            let _ = writeln!(out, "{uses} {name}");
        }
    }
    fs::write(path, out).expect("a file can be written");
}
````

**File: `web/src/text.ts`**

````ts
// The texts of the page. They come from the catalogue: `texts/`, written by `cargo texts`.
declare const isText: unique symbol;

/** A text for the user. Only `texts/` makes one out of words. */
export type Text = string & { readonly [isText]: true };

/** For the files in `texts/` alone. */
export const made = (words: string): Text => words as Text;

/** A name, a path or a value of the user's own. Never words of bigjson. */
export const data = (value: string): Text => value as Text;

/** A sentence that the server has sent: it comes from the same catalogue. */
export const told = (message: string): Text => message as Text;
````

**File: `web/src/doors.ts`**

````ts
// The doors to the user: they take a `Text` and nothing else, so a text that is not in the
// catalogue does not compile. The same functions in `dom.ts` and `layers.ts` take any
// string. They are the old doors, and go when nobody uses them any more.
import { h as anyH } from './dom.ts';
import {
  openDialog as anyDialog,
  openMenu as anyMenu,
  openPopover as anyPopover,
  toast as anyToast,
  type Dialog,
  type DialogAction,
  type DialogOptions,
  type MenuItem,
  type Popover,
  type PopoverOptions,
} from './layers.ts';
import type { Text } from './text.ts';

/** The attributes that a user can read or hear. */
type Seen = 'title' | 'aria-label' | 'aria-valuetext' | 'aria-roledescription' | 'placeholder' | 'alt';
type Props = { [name in Seen]?: Text | null | undefined } & { textContent?: never; innerHTML?: never } & {
  [name: string]: unknown;
};
type Child = Node | Text | null | undefined;
type Tag = keyof HTMLElementTagNameMap;

/** `h` of `dom.ts`, for texts of the catalogue. */
export const h: <T extends Tag>(
  spec: T | `${T}.${string}`,
  props?: Props,
  ...children: Child[]
) => HTMLElementTagNameMap[T] = anyH;

/** Puts a text in the place of what an element holds. */
export function say(element: Element, text: Text | ''): void {
  element.textContent = text;
}

/** The same for an attribute. */
export function sayAs(element: Element, name: Seen, text: Text): void {
  element.setAttribute(name, text);
}

export type { Dialog, Popover };
export type StrictAction = Omit<DialogAction, 'label'> & { label: Text };
export type StrictItem = Omit<MenuItem, 'label' | 'hint'> & { label: Text; hint?: Text };
export type StrictPopover = Omit<PopoverOptions, 'label'> & { label?: Text };
export type StrictDialog = Omit<DialogOptions, 'title' | 'actions'> & {
  title: Text;
  actions: StrictAction[];
};

export const toast: (text: Text) => void = anyToast;
export const openDialog: (options: StrictDialog) => Dialog = anyDialog;
export const openMenu: (anchor: Element, items: (StrictItem | '-')[], options?: StrictPopover) => Popover =
  anyMenu;
export const openPopover: (anchor: Element, content: Node, options?: StrictPopover) => Popover = anyPopover;
````

**File: `web/test/doors.test.ts`**

````ts
// @vitest-environment happy-dom
import { expect, it } from 'vitest';
import { h, openDialog, say, sayAs, toast } from '../src/doors.ts';
import { data, told } from '../src/text.ts';
import * as banners from '../src/texts/banners.ts';

it('a text of the catalogue goes through the doors', () => {
  const name = 'a.json';
  const line = h('p.note', { title: banners.reload }, banners.recordsAdded(1), data(name));
  expect(line.textContent).toBe('1 record was added.a.json');
  expect(line.title).toBe('Reload');
  say(line, told('The server says so'));
  sayAs(line, 'aria-label', banners.recordsAdded(1_204));
  expect(line.getAttribute('aria-label')).toBe('1,204 records were added.');
});

it('other words do not compile', () => {
  const never = () => {
    // @ts-expect-error a literal
    h('p', {}, 'Hello');
    // @ts-expect-error a template
    h('p', {}, `${banners.reload}.`);
    // @ts-expect-error a tooltip
    h('p', { title: 'Hello' });
    // @ts-expect-error a label
    h('p', { 'aria-label': 'Hello' });
    // @ts-expect-error a text as a property
    h('p', { textContent: 'Hello' });
    // @ts-expect-error a text with something behind it
    toast(`${banners.reload}!`);
    // @ts-expect-error a title
    openDialog({ title: 'Hello', body: h('p'), actions: [] });
    // @ts-expect-error a button
    openDialog({ title: banners.reload, body: h('p'), actions: [{ label: 'OK' }] });
    // @ts-expect-error a number as a text
    banners.recordsAdded('3');
    // @ts-expect-error no value
    banners.recordsAdded();
  };
  expect(never).toBeTypeOf('function');
});
````

**File: `web/test/texts-values.test.ts`**

````ts
import { expect, it } from 'vitest';
import values from '../../crates/bigjson-text/tests/values.json' with { type: 'json' };
import { formatBytes, formatCount, formatPercent, formatSeconds, plural } from '../src/format.ts';

const FORMATS: Record<string, (value: number) => string> = {
  number: formatCount,
  bytes: formatBytes,
  seconds: formatSeconds,
  record: (value) => plural(value, 'record'),
  percent: (value) => formatPercent(value),
  percent0: (value) => formatPercent(value, 0),
  percent2: (value) => formatPercent(value, 2),
};

it('numbers are written as in the program', () => {
  for (const { format, value, text } of values) expect(FORMATS[format]?.(value), format).toBe(text);
});
````

### Task 2: The dictionary

**File: `crates/bigjson-text/words.toml`**

````toml
# The dictionary of bigjson and the words that it forbids. `cargo test -p bigjson-text-tools`
# reads it. Why, and how to write a text: docs/superpowers/specs/2026-12-26-bigjson-style-guide.md

[terms]
"file" = { kind = "thing", meaning = "What the user opens, on the disk", not = "source, dataset" }
"folder" = { kind = "thing", meaning = "A place for files", not = "directory" }
"path" = { kind = "thing", meaning = "The full way to a file, or the way to a value in a record", not = "address, location" }
"JSON document" = { kind = "thing", meaning = "A file that holds one JSON value", not = "single document" }
"record" = { kind = "thing", meaning = "One item of the list on the screen: a line of a JSONL file, an item of an array, or a key of an object", not = "row, line, entry, element" }
"line" = { kind = "thing", meaning = "One line of text in a file, a filter or a query", not = "" }
"new record" = { kind = "thing", meaning = "A record that was inserted or duplicated and is not saved yet", not = "inserted record, member" }
"list" = { kind = "thing", meaning = "Records that belong together: a file, or an array inside it", not = "container, view, array" }
"item" = { kind = "thing", meaning = "One value in an array inside a record", not = "element, entry" }
"object" = { kind = "thing", meaning = "A JSON value with keys", not = "" }
"key" = { kind = "thing", meaning = "The name of a value in an object", not = "member, property, attribute" }
"field" = { kind = "thing", meaning = "A value that many records have, named by its path, such as `user.email`", not = "column, attribute, property" }
"column" = { kind = "thing", meaning = "One column of a CSV or TSV table. Also the place of an error in a line", not = "" }
"value" = { kind = "thing", meaning = "What a key, a field or an item holds", not = "content" }
"text" = { kind = "thing", meaning = "A value in quotes", not = "string" }
"type" = { kind = "thing", meaning = "What a value is: string, number, integer, boolean, array, object, null", not = "kind" }
"format" = { kind = "thing", meaning = "JSON, JSONL, CSV or TSV. For a text value: email, uuid, date-time", not = "kind" }
"broken record" = { kind = "state", meaning = "A record that is not valid JSON", not = "broken line, bad, invalid, corrupt" }
"sample" = { kind = "thing", meaning = "The records that bigjson looked at to know the fields", not = "profile" }
"disk" = { kind = "thing", meaning = "Where files are kept", not = "drive, storage" }
"copy" = { kind = "thing", meaning = "A file that bigjson made for itself, from a dropped file or from piped data", not = "upload" }
"piped data" = { kind = "thing", meaning = "What another program sends to bigjson", not = "the pipe, stdin, what was piped in" }
"filter" = { kind = "thing", meaning = "The text that chooses records", not = "condition, search, query" }
"suggested filter" = { kind = "thing", meaning = "A filter that bigjson offers", not = "condition, suggestion alone" }
"match" = { kind = "thing", meaning = "A record that the filter lets through", not = "hit, result" }
"regular expression" = { kind = "thing", meaning = "A search text between slashes", not = "pattern, regex" }
"stage" = { kind = "thing", meaning = "A filter on the records that the stage above it left", not = "step, level" }
"the rest" = { kind = "thing", meaning = "The records of the stage above that a stage did not match", not = "remainder, others" }
"stages" = { kind = "thing", meaning = "All stages of a list, also the way from the top to one of them", not = "chain, tree" }
"query" = { kind = "thing", meaning = "The text that says what an export makes of each record", not = "script, expression" }
"step" = { kind = "thing", meaning = "One `.map(…)`, `.filter(…)` or `.flatMap(…)` of a query", not = "stage" }
"output" = { kind = "thing", meaning = "One value that a query gives", not = "result, row" }
"export" = { kind = "thing", meaning = "To write records to a new file. Your file stays as it is", not = "save, dump" }
"download" = { kind = "thing", meaning = "An export that the browser saves", not = "" }
"preview" = { kind = "thing", meaning = "The first outputs, before the export", not = "" }
"left out" = { kind = "state", meaning = "Not in the export, because the record is broken", not = "skipped, ignored, dropped" }
"not finished" = { kind = "state", meaning = "The query took too much work on this record", not = "failed, aborted" }
"session" = { kind = "thing", meaning = "A named piece of work: files, filters, stages, places and indexes", not = "project, workspace" }
"place" = { kind = "thing", meaning = "Where you were in a list", not = "position, location, anchor" }
"index" = { kind = "thing", meaning = "What bigjson keeps so that it need not read a file again", not = "cache" }
"index on a field" = { kind = "thing", meaning = "An index that makes filters on one field fast", not = "field index" }
"index cache" = { kind = "thing", meaning = "The indexes of files without a session", not = "cache folder, cache alone" }
"storage" = { kind = "thing", meaning = "What sessions, indexes and copies take on the disk", not = "" }
"star" = { kind = "thing", meaning = "The mark that keeps a filter or a query in the history", not = "pin, favorite" }
"history" = { kind = "thing", meaning = "The filters or queries that you used", not = "recent (as a noun)" }
"tab" = { kind = "thing", meaning = "A tab of the browser", not = "window" }
"page" = { kind = "thing", meaning = "The page of bigjson in the browser", not = "UI, app, site" }
"link" = { kind = "thing", meaning = "The address that bigjson prints", not = "URL, address" }
"symbolic link" = { kind = "thing", meaning = "A link in the file system", not = "link, symlink, shortcut" }
"setting" = { kind = "thing", meaning = "A choice that bigjson remembers", not = "preference, option" }
"option" = { kind = "thing", meaning = "A word of the command line such as `--port`", not = "flag, switch, parameter" }
"limit" = { kind = "thing", meaning = "The most that bigjson allows", not = "maximum, quota" }
"change" = { kind = "thing", meaning = "One thing that you changed and have not saved", not = "edit (noun), modification" }
"pending change" = { kind = "thing", meaning = "The same. \"pending\" says that it is not saved", not = "unsaved change, draft" }
"bulk change" = { kind = "thing", meaning = "One change on all records of a filter", not = "bulk edit (as a thing), mass change" }
"edit" = { kind = "action", meaning = "To change a value or a record by hand", not = "modify, update" }
"insert, duplicate" = { kind = "action", meaning = "To add a new record; to add a copy of one", not = "create, clone" }
"delete" = { kind = "action", meaning = "To take a record away. It goes with the next save", not = "remove, drop" }
"restore" = { kind = "action", meaning = "To take back the deletion of a record", not = "undelete, recover" }
"revert" = { kind = "action", meaning = "To take back one change from the list", not = "reset, undo" }
"undo, redo" = { kind = "action", meaning = "To take back the last step; to do it again", not = "" }
"discard" = { kind = "action", meaning = "To take back all pending changes", not = "drop, throw away, lose" }
"save" = { kind = "action", meaning = "To write the pending changes into the file", not = "store, write, commit" }
"save as" = { kind = "action", meaning = "To write the file with its changes under another name", not = "export" }
"no longer matches" = { kind = "state", meaning = "The record was changed and stays listed until the filter is applied again", not = "stray, kept" }
"late change" = { kind = "thing", meaning = "What another program wrote into the old file after a save", not = "late writer" }
"schema" = { kind = "thing", meaning = "A JSON Schema: rules that records should follow", not = "definition, model" }
"schema check" = { kind = "thing", meaning = "The mode that tests each record against the schema", not = "validation" }
"inferred schema" = { kind = "thing", meaning = "A schema that bigjson made from a sample", not = "generated, guessed" }
"fits" = { kind = "state", meaning = "The record follows all rules", not = "valid, matches, passes" }
"does not fit" = { kind = "state", meaning = "The record breaks at least one rule", not = "violates, fails, invalid" }
"reason" = { kind = "thing", meaning = "What is wrong at one place of a record", not = "message, violation, error" }
"kind" = { kind = "thing", meaning = "Records that do not fit for the same rule at the same field", not = "violation kind, category" }
"untested" = { kind = "state", meaning = "The record is too large or takes too much work", not = "skipped, unknown" }
"open" = { kind = "action", meaning = "To show a file, a session or a list", not = "load, launch" }
"close" = { kind = "action", meaning = "To take a file, a dialog or a panel off the screen. Nothing on the disk is lost", not = "exit, dismiss" }
"leave" = { kind = "action", meaning = "To close a session. It stays on the disk", not = "exit, close" }
"remove" = { kind = "action", meaning = "To take a thing out of a group: a file from a session, a star, a field from records", not = "take out" }
"delete (action)" = { kind = "action", meaning = "To destroy something: a session, a copy, an index, a record", not = "remove, erase" }
"clear" = { kind = "action", meaning = "To empty an input, a history or a cache", not = "reset, empty" }
"stop" = { kind = "action", meaning = "To end work that runs", not = "cancel, abort, quit" }
"cancel" = { kind = "action", meaning = "To close a dialog and do nothing", not = "" }
"continue" = { kind = "action", meaning = "To go on with work that was stopped", not = "go on, search on, resume" }
"try again" = { kind = "action", meaning = "To do the same thing again after an error", not = "retry" }
"reload" = { kind = "action", meaning = "To read the file again after it changed", not = "refresh, re-read" }
"rebuild" = { kind = "action", meaning = "To make an index anew", not = "" }
"apply" = { kind = "action", meaning = "To make the text in the bar the filter", not = "run, submit" }
"copy (action)" = { kind = "action", meaning = "To put something on the clipboard", not = "" }
"fold, unfold" = { kind = "action", meaning = "To close a record to one line, and to open it", not = "collapse, expand, open, close" }
"zoom in" = { kind = "action", meaning = "To show a list inside a record on its own", not = "drill down, open on its own" }
"drop" = { kind = "action", meaning = "To let go of a file over the page", not = "" }
"show" = { kind = "action", meaning = "To put something on the screen", not = "display, view" }
"replace" = { kind = "action", meaning = "To write over a file that exists", not = "overwrite" }

# `find` is a regular expression without case; the places of a text are taken out before.

[[rule]]
id = "row-for-record"
find = '''\b(rows?|entr(y|ies))\b'''
say = "record"
not_in = ["terminal"]

[[rule]]
id = "line-for-record"
find = '''\bbroken lines?\b|\breadable lines?\b'''
say = "broken record"

[[rule]]
id = "element"
find = '''\belements?\b'''
say = "item"

[[rule]]
id = "member"
find = '''\bmembers?\b'''
say = "key"

[[rule]]
id = "condition"
find = '''\bconditions?\b'''
say = "filter"

[[rule]]
id = "pattern"
find = '''\bpatterns?\b'''
say = "regular expression"
not_in = ["schema"]

[[rule]]
id = "chain"
find = '''\b(chains?|trees?)\b'''
say = "stages"

[[rule]]
id = "container"
find = '''\b(containers?|views?)\b'''
say = "list"
not_in = ["terminal"]

[[rule]]
id = "collapse"
find = '''\b(collapse|expand)\w*\b'''
say = "fold, unfold"

[[rule]]
id = "cancel-work"
find = '''\bcancel\w*\b'''
say = "stop"
not_kinds = ["action"]

[[rule]]
id = "skip"
find = '''\b(skip|abort)\w*\b'''
say = "leave out, stop"

[[rule]]
id = "drop-changes"
find = '''\bdrop(?:ped)? (?:them and|its|(?:the )?changes)\b|\bthis drops\b'''
say = "discard"

[[rule]]
id = "take-out"
find = '''\btakes?\b.*\bout\b'''
say = "remove"

[[rule]]
id = "go-on"
find = '''\b(go|goes|search) on\b'''
say = "continue"

[[rule]]
id = "could-not"
find = '''\bcould not\b|\bunable to\b|\bfailed to\b|\bcan't\b'''
say = "cannot"

[[rule]]
id = "may-not"
find = '''\byou may not\b|\bmay not be\b'''
say = "is not allowed to"

[[rule]]
id = "store"
find = '''\bstor(e|ed|es|ing)\b'''
say = "save"

[[rule]]
id = "pipe"
find = '''\bthe pipe\b|\ba pipe\b|\bpiped in\b|\bstandard input\b|\bstdin\b'''
say = "piped data"
not_in = ["terminal", "log"]

[[rule]]
id = "drive"
find = '''\bdrives?\b'''
say = "disk"

[[rule]]
id = "upload"
find = '''\bupload\w*\b'''
say = "copy"

[[rule]]
id = "violation"
find = '''\bviolat\w+\b'''
say = "does not fit"

[[rule]]
id = "too-big"
find = '''\btoo big\b'''
say = "too large"

[[rule]]
id = "british"
find = '''\b(colours?|cancelled|licence|behaviour|labelled|grey|analyse[sd]?)\b'''
say = "American spelling"

[[rule]]
id = "polite"
find = '''\b(please|sorry)\b|!(\s|$)'''
say = "nothing"

[[rule]]
id = "dots"
find = '''\.\.\.'''
say = "…"
````

**File: `crates/bigjson-text-tools/tests/support/words.rs`**

````rust
//! The checker of words: the dictionary, the forbidden words and the plain ones.

use std::collections::BTreeSet;

use regex::{Regex, RegexBuilder};

use crate::support::{Message, Part, read, root};

struct Rule {
    id: String,
    find: Regex,
    say: String,
    not_in: Vec<String>,
    not_kinds: Vec<String>,
}

pub struct Words {
    rules: Vec<Rule>,
    /// Those of the dictionary and the plain ones, in small letters.
    known: BTreeSet<String>,
    word: Regex,
    /// What is no word of bigjson: quoted, an option, a name of a language, a key.
    code: Regex,
}

fn list(table: &toml::Table, name: &str) -> Vec<String> {
    let values = table.get(name).and_then(toml::Value::as_array);
    let texts = values.into_iter().flatten().filter_map(toml::Value::as_str);
    texts.map(str::to_owned).collect()
}

impl Words {
    pub fn load() -> Self {
        let file: toml::Table = read(&root().join("words.toml"))
            .parse()
            .expect("words.toml");
        let tables = |name: &str| -> Vec<toml::Table> {
            let all = file[name].as_array().expect("a list");
            all.iter()
                .map(|one| one.as_table().expect("a table").clone())
                .collect()
        };
        let text = |table: &toml::Table, name: &str| -> String {
            table[name].as_str().expect("a text").to_owned()
        };
        let word = Regex::new(r"[A-Za-z]+(?:['’-][A-Za-z]+)*").expect("a pattern");
        let mut known = BTreeSet::new();
        for terms in file["terms"].as_table().expect("a table").keys() {
            known.extend(
                word.find_iter(terms)
                    .map(|found| found.as_str().to_lowercase()),
            );
        }
        let plain = read(&root().join("plain.txt"));
        known.extend(
            plain
                .lines()
                .filter(|line| !line.starts_with('#'))
                .map(str::to_owned),
        );
        let rules = tables("rule");
        let rules = rules.iter().map(|rule| Rule {
            id: text(rule, "id"),
            find: RegexBuilder::new(&text(rule, "find"))
                .case_insensitive(true)
                .build()
                .expect("a pattern"),
            say: text(rule, "say"),
            not_in: list(rule, "not_in"),
            not_kinds: list(rule, "not_kinds"),
        });
        let code = r#""[^"]*"|`[^`]*`|--?[a-z][\w-]*|\$\w*|\S*[\w)][./=_(\[]\w\S*|\S*\d\S*"#;
        Self {
            rules: rules.collect(),
            known,
            word,
            code: Regex::new(code).expect("a pattern"),
        }
    }

    /// The forbidden words of a text, each with what to say in its place.
    pub fn forbidden(&self, area: &str, kind: &str, text: &str) -> Vec<String> {
        let allowed = |rule: &&Rule| {
            !rule.not_in.iter().any(|one| one == area)
                && !rule.not_kinds.iter().any(|one| one == kind)
        };
        let found = self.rules.iter().filter(allowed).filter_map(|rule| {
            let found = rule.find.find(text)?;
            Some(format!(
                "`{}`: say {} ({})",
                found.as_str().trim(),
                rule.say,
                rule.id
            ))
        });
        found.collect()
    }

    /// The words that are neither in the dictionary nor plain.
    pub fn unknown(&self, text: &str) -> Vec<String> {
        let text = self.code.replace_all(text, " ");
        let words = self
            .word
            .find_iter(&text)
            .map(|found| found.as_str().to_lowercase());
        words.filter(|word| !self.known.contains(word)).collect()
    }
}

/// The words of each form of a message, with a sign in place of its places.
pub fn bare(message: &Message) -> Vec<String> {
    let words = |part: &Part| match part {
        Part::Words(words) => words.clone(),
        Part::Place(..) => "…".to_owned(),
    };
    message
        .forms
        .iter()
        .map(|form| form.iter().map(words).collect())
        .collect()
}

/// What the style guide says about the outside of a text.
pub fn style(message: &Message) -> Vec<&'static str> {
    let mut wrong = Vec::new();
    let border = Regex::new(r"[.?] [A-Z…]").expect("a pattern");
    for form in bare(message) {
        let text = form.trim();
        let ends = |sign| text.ends_with(sign);
        let sentences = border.find_iter(text).count() + 1;
        let is_small = text.starts_with(char::is_lowercase) && !text.starts_with("bigjson");
        if message.kind == "reason" {
            if text.starts_with(char::is_uppercase) || ends('.') {
                wrong.push("a reason stands behind a colon: a small letter, no full stop");
            }
        } else if is_small && message.kind != "help" {
            wrong.push("begin with a capital letter");
        }
        if message.kind == "question" && !ends('?') {
            wrong.push("a question ends with ?");
        }
        if ["action", "title", "label", "placeholder"].contains(&message.kind.as_str()) && ends('.')
        {
            wrong.push("no full stop here");
        }
        if [
            "error",
            "warning",
            "notification",
            "hint",
            "empty",
            "status",
        ]
        .contains(&message.kind.as_str())
        {
            if sentences == 1 && ends('.') {
                wrong.push("one sentence alone has no full stop");
            }
            if sentences > 1 && !ends('.') && !ends('?') && !ends('…') {
                wrong.push("the last of several sentences has a full stop");
            }
        }
    }
    wrong
}
````

**File: `crates/bigjson-text-tools/tests/words.rs`**

````rust
//! Every text uses the words of the dictionary (`words.toml`) and plain ones (`plain.txt`).

mod support;
#[path = "support/words.rs"]
mod words;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use regex::Regex;
use support::{catalogue, read, repository, root};
use words::{Words, bare, style};

/// The ids of texts that were moved as they were. The last package of the words empties it.
fn old() -> BTreeSet<String> {
    read(&root().join("old.txt"))
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn every_text_keeps_to_the_dictionary() {
    let words = Words::load();
    let old = old();
    let mut wrong = Vec::new();
    for message in catalogue().messages {
        let id = message.id();
        if old.contains(&id) {
            continue;
        }
        for form in bare(&message) {
            let forbidden = words.forbidden(&message.area, &message.kind, &form);
            wrong.extend(forbidden.iter().map(|what| format!("{id}: {what}")));
            let unknown = words.unknown(&form);
            wrong.extend(
                unknown
                    .iter()
                    .map(|word| format!("{id}: `{word}` is not known")),
            );
        }
        wrong.extend(style(&message).iter().map(|what| format!("{id}: {what}")));
    }
    assert!(
        wrong.is_empty(),
        "{}\nWords: crates/bigjson-text/words.toml, plain.txt",
        wrong.join("\n")
    );
}

#[test]
fn an_old_text_is_a_text() {
    let ids: BTreeSet<String> = catalogue()
        .messages
        .iter()
        .map(support::Message::id)
        .collect();
    let gone: Vec<String> = old().into_iter().filter(|id| !ids.contains(id)).collect();
    assert!(gone.is_empty(), "take these out of old.txt: {gone:?}");
}

#[test]
fn the_plain_words_are_sorted_and_not_forbidden() {
    let plain = read(&root().join("plain.txt"));
    let lines: Vec<&str> = plain
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    assert!(
        lines.is_sorted_by(|a, b| a < b),
        "sort plain.txt, each word once"
    );
    let words = Words::load();
    for word in lines {
        assert_eq!(
            words.forbidden("", "", word),
            Vec::<String>::new(),
            "{word}"
        );
    }
}

/// Neither the README nor a log line is in the catalogue. They keep to its words.
#[test]
fn the_readme_and_the_log_have_no_forbidden_word() {
    let words = Words::load();
    let mut wrong = Vec::new();
    let fences = Regex::new(r"(?s)```.*?```|`[^`\n]*`|\]\([^)]*\)").expect("a pattern");
    let readme = read(&repository().join("README.md"));
    let readme = fences.replace_all(&readme, "…");
    for line in readme.lines() {
        for what in words.forbidden("readme", "", line) {
            wrong.push(format!("README.md: {what}"));
        }
    }
    let log = r#"(?s)\b(?:warn|info|debug|error|trace)!\((?:[^";]*?)"((?:[^"\\]|\\.)*)""#;
    let log = Regex::new(log).expect("a pattern");
    let mut lines = 0;
    for (path, code) in sources(&repository().join("crates/bigjson/src")) {
        for found in log.captures_iter(&code) {
            lines += 1;
            for what in words.forbidden("log", "", &found[1]) {
                wrong.push(format!("{path}: {what}"));
            }
        }
    }
    assert!(lines > 30, "only {lines} log lines were found");
    let known = read(&root().join("old-elsewhere.txt"));
    let known: BTreeSet<&str> = known.lines().collect();
    wrong.retain(|line| !known.contains(line.as_str()));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn sources(folder: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).expect("a folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            found.extend(sources(&path));
        } else if path.extension().is_some_and(|ending| ending == "rs") {
            let name = path
                .file_name()
                .expect("a name")
                .to_string_lossy()
                .into_owned();
            found.push((name, read(&path)));
        }
    }
    found.sort();
    found
}
````

`TEXT/plain.txt` has 602 words, each on a line of its own, below one line that begins with `#`, sorted. They are the words that the texts of today use and that are neither in the dictionary nor forbidden:

```text
about above absent accept access actions add added adding addr address after ago all allow allowed allows
alone already also alt an and another answer answered any anyone anyway anywhere appear applied applying are
around arr array arrays arrives asks at away b back backquotes backspace bar be because been before begin
begins behind below between bigjson billion bind bool both browser browsers build building built but by byte
bytes c calculate came can cannot card case cells changed changes character characters checked choose clearing
clears click closing columns combine come coming command commas compare comparisons complete completion
completions connecting connection contains content context control copied copies copying could count counted
counting counts create csv ctrl current damaged date dates day days deep deeply defaults deleted deletes demo
dialog did differ dir disconnected do done double down downloaded downloads dropped during each editing either
else elsewhere email emptied empties empty encrypted end ending ends endswith enough enter equals error esc
escape every everything example excel existence exists exit expected exported exporting exports expressions
failed false far fast fault few fewer fields files filtered filtering filters find first fixed flag flatmap fn
focus folders follows for formats formulas found free freed from full fully function further g gb general give
given gives go goes gone greater group had half handler has have here hidden hide higher holds home hour hours
how http hyphen i icontains if ignores indexed indexes indexing info input inside install instead int into is
it items its itself joined jsonl just kb keep keeps kept keyboard keys known knows kubectl language large
larger last leads least leaves length less lets level like lines links linux listed lists lives locating lock
locked locks log logs long look looking looks lose lost lower m macos made make makes manifest many map mark
marked matching maximum may mb mean meanwhile median memory menu message method mib minimum minus minute
minutes missing mix moment more most move msg much must my n name names ndjson need needs neither nested
network never newer next none nor nothing now npx null nulls num number numbers o obj of offered offset old
omit once one ones only op opened opening opens operator opposite optional or orders other others otherwise
outliers outputs outside own parent part pass passes paste paths per percentage pgdn pgup pipe places plain
port position possible preference present press previous price printed problem problems program project put
qty queries quote quotes r random raw reach read readable reading reads ready real recent records reduce
refused relative remember remembers removed rename renamed reopen replaced report request requests required
restored result reveal room run running s same saved saving say screen search searching secret see seen server
service sessions set sets settings several shift shortcuts shown shows sidebar simpler since size slower small
so some somebody something soon space spaces spreadsheet spreadsheets stand standard stands starred start
started starts startswith state statements status stay stays steps still stopped stopping stops str string
strings subfolders subtract such suggestions supplied supported sure switch syntax system t table tabs tags
take taken takes tb tells terminal test texts than that their them theme then there these they this those
three through time to today together toggle too took top treat ts tsv twice two typeof types unexpected
unknown unless until up upper url use used uuid val valid values version very waiting want wanted warning was
way web week weeks went were what when where whether which while who whole with without work works would wrap
write writes written wrong wrote x yesterday yet you your yours zero
```

`TEXT/old.txt` has the ids of moved texts that break a rule, sorted, one on a line. After l1 these are:

```text
banners.changed
banners.deleted
banners.file_empty
banners.list_empty
banners.object_empty
banners.records_added
banners.records_added_unknown
banners.start_with_session
banners.stopped
terminal.nothing_piped
```

`TEXT/old-elsewhere.txt` has the hits in the README and in log lines, as the test prints them:

```text
README.md: `Licence`: say American spelling (british)
README.md: `broken line`: say broken record (line-for-record)
README.md: `condition`: say filter (condition)
README.md: `conditions`: say filter (condition)
README.md: `go on`: say continue (go-on)
README.md: `skips`: say leave out, stop (skip)
README.md: `stored`: say save (store)
README.md: `takes it out`: say remove (take-out)
README.md: `tree`: say stages (chain)
content.rs: `Dropped its`: say discard (drop-changes)
download.rs: `could not`: say cannot (could-not)
```

---

## Package l0: Words of phases 3 to 5

**Goal:** the plans of phases 3, 4 and 5 and the parts of the UI reference that they build have the words of the dictionary, before a package copies them. **A docs pull request of its own, now.**

**Read first:** "The texts from now on", rules 5 and 6; the research, sections 4 and 5.

**The lines** (at `81fe4fa`; look for the words, not for the number):

| File | Line | Today | New |
|---|---|---|---|
| plan of phase 3 | 266, 1129 | `There is a member with this name already` | `This object has this key already` |
| | 1128, comment | "has a member with this name" | "has this key" |
| | 1138 | `A new member needs a name. Edit the record around it.` | `A new value in an object needs a key. Edit the record around it.` |
| | 2690 to 2692 | `… Drop them and switch?` | `… Discard them and switch?` |
| | 5426 | `Drop changes and reload` | `Discard changes and reload` |
| plan of phase 4 | 355 | `fewer than N members`, `more than N members` | `fewer than N keys`, `more than N keys` |
| | 1938 | the buttons `Violations`, `Matches` | `Does not fit`, `Fits`. The ids `show-violations`, `show-matches` stay |
| | 1461, 2789, comments and tests | `Violations`, `Matches` as names of the buttons | the same new names |
| | 2772 | `N with violations · P%`, `N match · P%` | `1 record does not fit · P%` / `N records do not fit · P%`, `1 record fits · P%` / `N records fit · P%` |
| | 2773 | `N with violations · P% · counted in S s`, `N too large to test` | `N records do not fit · P% · counted in S s`, `N untested` |
| | 39, 214 | "too large to test" as what the status bar says | "untested" |
| | 3019, 3062, 3083 | quotes from the spec and proposals for it | stay; l0 proposes the new words in "Points about the spec" below |
| plan of phase 5 | 298, 1020 | `Record 41, closed, 14 keys`, `Record 41, open, 14 keys` | `Record 41, folded, 14 keys`, `Record 41, unfolded, 14 keys` |
| UI reference, 6 | 314 | `No record breaks the schema` | `Every record fits the schema` |
| | 470 | `Violations` / `Matches` | `Does not fit` / `Fits` |
| | 472, 707, 800 | `with violations` | as in the plan of phase 4 |
| | 504, 507 | the tab `Violations` of the drawer | `Reasons` |
| UI reference, 7 | 567, 598, 640 | `This drops N pending change(s) to FILE.`; "member" | `This discards N pending changes to FILE.`, with both forms; "key" |

The words of the protocol (`"violations"`, `"matches"`, `violations`) and the names in the code (`Violations`, `Wanted::Matches`) stay: codes keep their names.

**Also:** the pages "Before l1" and "After l1" of this plan are named in "Rules for every package" of the three plans, with one line and a link.

**Must not:** change a rule, a test, a seam or a number of a plan. If a new word makes a test name wrong, the test keeps its name.

**Done when** `git diff --word-diff` shows words of the table and nothing else, and `git grep -nE "with violations|Drop them|member with this name" -- docs/superpowers/plans docs/superpowers/specs/2026-12-23-bigjson-ui-reference.md` finds only this plan and the research.

**Model:** Opus. **Needs:** nothing. **Branch:** `claude/lang-l0-words`. Commit: `docs: use the words of the dictionary in phases 3 to 5`.

---

## Package l1: The catalogue

**Goal:** the catalogue, its generator, the type `Text`, the strict doors and the counting test are on `main`, with the texts of `banner.ts`, `browse/access.rs` and three of the terminal in it. No user sees a difference.

**Read first:** "What was tried"; "Seams"; `crates/bigjson/tests/protocol_typescript.rs`; `web/src/{dom,layers,format}.ts`; `crates/bigjson/src/failure.rs`.

**Files:** those of the map.

**Interfaces.** Consumes: nothing. Produces, for everybody: `bigjson_text::{Text, format, <area>}`; `Failure::said`, `say_problem`; `web/src/text.ts` (`Text`, `data`, `told`), `web/src/doors.ts`, `web/src/texts/<area>.ts`; `cargo texts`, `cargo old-doors`; `moved.mjs`.

**Steps**

- [ ] The task list.

*Task 1: the crates and the generator.* Write the files of task 1 with the tool, apply the patch, run `cargo texts`.

| Test | Input | Result |
|---|---|---|
| `the_written_texts_are_up_to_date` (there) | the catalogue; a word changed in a TOML file; a file in `src/areas/` that no area has | passes; fails and names the file, twice |
| `every_code_is_one_of_the_protocol` (there) | a `code` that does not exist; a `code` on a `hint` | fails with the id |
| `parts_are_read` (new, in `texts.rs`) | `a {x} b`, `{x:bytes}`, `{{x}}`, `{`, `{A}`, `{x:}`, the empty text | words and places; a brace; an error that says what to write |
| `kept_words_are_no_names` (new) | `delete`, `new`, `continue`, `a_b`, `A`, `1a` | only `a_b` is a name |
| `an_unseen_character_is_refused` (new) | U+202E, U+2068, a line break in a text | refused; the message names `apart` |
| `a_comment_does_not_end_early` (new) | a text with `*/` | the TypeScript that is written has it as `* /` in the comment and right in the text |
| `two_forms_need_a_number` (new) | `one`, `other` with `{name}` alone | refused |
| `numbers_are_written_as_in_the_page` (there), `numbers are written as in the program` (there) | `tests/values.json`, 183 values | equal on both sides |

For the new tests, the functions of `support/mod.rs` that `panic!` get an inner one that gives a `Result`.

- [ ] Commits `feat: hold the texts of bigjson in one place`, `feat: write numbers in Rust as in the page`

*Task 2: the doors.*

| Test | Input | Result |
|---|---|---|
| `a text of the catalogue goes through the doors` (there) | element, tooltip, `say`, `sayAs` | the words |
| `other words do not compile` (there) | ten wrong uses | ten errors that `@ts-expect-error` expects |
| `the_old_doors_are_used_no_more_often` (there) | the list; one more `Failure::new(` in a file; a new file with `complain(`; one fewer | passes; fails; fails; fails and names `cargo old-doors` |
| `the_old_doors_never_grow` (new) | `write_the_old_doors` with more uses than listed | the old number stays |

- [ ] Commit `feat: give texts doors that take nothing else`

*Task 3: the first move.* `banner.ts`, `browse/access.rs`, `--port`, the port in use, "Nothing is piped". The tests of these files pass **as they are**.

- [ ] Commit `refactor: take the first texts from the catalogue`

*Task 4: `moved.mjs`* with a test beside it (`node --test`), in a small repository that the test makes: a text that moved; one whose last letter changed; a plural; a file that moved.

- [ ] Commit `chore: show that a move changes no word`

**Decisions left to the package:** whether `old-doors.txt` is written the first time by the test or by hand; the names of the messages in `banners.toml`.

**Pitfalls**

- `#[rustfmt::skip]` stands at `mod areas;`, or `cargo fmt --check` fails on the generated files. It does not reach the crate from another place.
- The page's `h` sets a property when the element has it. `textContent` and `innerHTML` are therefore forbidden in the strict `h`.
- `cargo texts` runs only the ignored test. A generated file is stale in the same run and right in the next.
- `Cargo.lock`: take that of the newest `main` and let cargo add the rest.

**Done when** all checks pass, a full `npm run contract` and the end-to-end tests with Chromium pass, and the report has the output of `moved.mjs` and the numbers of `old-doors.txt`.

**Model:** Opus. **Needs:** `sa` and `a` of phase 5. **Branch:** `claude/lang-l1-catalogue`.

---

## Package l2: The dictionary

**Goal:** the dictionary, the forbidden words, the plain words and the style guide are in the repository, and a test holds every new text to them.

**Read first:** the research, sections 4, 5 and 10; "Seams", task 2.

**Files:** those of the map.

**Interfaces.** Consumes: `support/mod.rs` of l1. Produces: `words.toml`, `plain.txt`, `old.txt`, and the test that all packages meet.

**Steps**

- [ ] The task list.

*Task 1: the files and the checker.* Write the files of task 2. Then the lists as "Seams" gives them, brought up to the `main` of the day.

| Test | Input | Result |
|---|---|---|
| `every_text_keeps_to_the_dictionary` (there) | the catalogue; a message with "Cancelled"; one with a word that nobody knows | passes; fails with the id, the word and what to say; fails with `is not known` |
| `the_plain_words_are_sorted_and_not_forbidden` (there) | a word twice; "colour" in the list | fails |
| `an_old_text_is_a_text` (there) | an id that is gone | fails and names it |
| `the_readme_and_the_log_have_no_forbidden_word` (there) | a new "condition" in the README; `could not` in a `warn!` | fails |
| `each_rule_finds_its_word` (new) | one sentence for each of the 25 rules, and one that must pass: `Cancel` as an `action`, "standard input" in `terminal`, "drop a file", "a list of patterns" in `schema` | the rule named; nothing |
| `the_outside_of_a_text` (new) | one sentence with and without a full stop, two sentences, a question without `?`, a `reason` with a capital, `bigjson has stopped`, `{name} exists. Replace it?` | the rule named, or nothing |
| `quoted_words_are_not_ours` (new) | `Use $line, $bytes`, `--from-pipe`, `"matches"`, `a.jsonl` | no unknown word |
| `a_rule_is_not_against_itself` (new) | what `say` of each rule proposes | passes all rules |

- [ ] Commit `feat: hold texts to one dictionary`

*Task 2: the style guide.* `docs/superpowers/specs/2026-12-26-bigjson-style-guide.md`: section 4 of the research with the owner's answers, at most two pages; how a text is born (page "After l1"); where the dictionary is. It names `words.toml` and does not copy it. For each of its rules it says which test holds it, or "a reviewer".

- [ ] Commit `docs: say how a text of bigjson is written`

**Decisions left to the package:** the meaning of a term, where the research has two; which of the plain words are no plain words (look at `sidebar`, `toggle`, `outliers`, `p`, `could`: "could" and "may" are in the list because texts use them today).

**Pitfalls**

- A place is replaced by `…` before a text is read, so that `{kind}` is not the word "kind".
- A table of TOML cannot have a key twice. "copy" and "delete" are each two terms, so the second has its kind behind it: `"copy (action)"`.
- `not_in` names areas. `terminal` is one; `log` and `readme` are used for what is no area.

**Done when** all checks pass, each rule has been seen to fail, and the report has the number of messages in `old.txt`.

**Model:** Opus. **Needs:** l1. **Branch:** `claude/lang-l2-dictionary`.

---

## Packages l3a, l3b, l4a, l4b, l5a, l5b: Moving

**Goal:** each text of its files comes from the catalogue, with the same words. No user sees a difference.

**Read first:** "The texts from now on", the page "After l1"; "Areas"; what l1 did with `web/src/banner.ts` and `browse/access.rs`; Appendix E of the research for your files.

| Package | Texts (of 2026-12-26) | Areas |
|---|---|---|
| **l3a** | core 162, program 174 | `filters`, `queries`, `indexes`, `paths`, `terminal`, `sessions`, `stages`, `copies`, `exporting` |
| **l4a** | 205 | `common`, `dropping`, `filter_bar`, `status_bar`, `storage`, `suggestions`, `top_bar` |
| **l5a** | 85 | none new: it uses `queries` |
| **l3b** | program 113, core 21 | `files`, `exporting`, `sessions`, `indexes`, `terminal` |
| **l4b** | 508, less those of `banner.ts` | `records`, `layout`, `sidebar`, `session_dialogs`, `index_panel`, `export_dialog`, `help_dialog` |
| **l5b** | 129 | `demo`; else those of the program |

**How a file is moved**

- [ ] 1. Write its texts into the area, **with every letter as it is**, also a wrong one. The kind is that of Appendix E.
- [ ] 2. `cargo texts`. Change the code. Let the compiler find the places: change the import to the strict doors first (`./doors.ts`), or the type of the `message` to `Text`.
- [ ] 3. The tests of the file pass **unchanged**. Commit `refactor: take the texts of <file> from the catalogue`.
- [ ] 4. Then change the tests: a test that has the words uses the message. Commit `test: name the texts of <file> by their message`.
- [ ] 5. `cargo old-doors`; the ids that break a rule go into `old.txt`.

**How a reviewer sees that no word changed.** `node crates/bigjson-text-tools/moved.mjs origin/main` compares all strings that are gone from the code with all forms that are new in the catalogue. It prints how many are the same, and both lists of the others. The report explains each line of these two lists. In step 3 no file below `test`, `tests`, `e2e` or `contract` changes: `git diff --stat <commit>^ <commit>` shows it. The two together are the proof.

**Tests** (each package, for its files)

| Test | Input | Result |
|---|---|---|
| all that exist, in step 3 | unchanged | pass |
| `the_old_doors_are_used_no_more_often` | after `cargo old-doors` | the files of the package are not in the list any more |

**Special points**

- **l3a, the two languages.** The `message` of `ConditionError` and `QueryError` becomes a `Text`, so all of their makers (`fail`, `fail_at`, `mistake`, `push_error`, `push_bad`, …) take one, at one time. ` Did you mean "{name}"?` is a message of its own today and is put behind others: a message with the hint and one without it, in place of joining two.
- **l3a, `cli.rs`.** The comments of the fields become `help = terminal::….as_str()`, those of values `#[value(help = …)]`. `help_lists_every_option` and `the_help_tells_of_the_command` pass unchanged: the whole of `--help` and `export --help` is the same byte for byte. Save it before and after, and put the comparison into the report. The rules on breaking lines of clap are not those of a comment: a comment joins its lines.
- **l3a, reasons.** `The session {name} cannot be read: {reason}` is one message with `{reason:text}`, and each reason is a message of the kind `reason`.
- **l4a, `common.toml`:** `cancel`, `close`, `create`, `do_delete`, `download`, `duplicate`, `more`, `name`, `rename`, `save`, `try_again`. Only words that mean the same everywhere.
- **l4a, `format.ts`:** the units and the forms are not messages. The file stays as it is but for its place among the makers in `doors.rs`.
- **l4a, the syntax list:** the example is `data`, its explanation a message of the kind `help`.
- **l4b, `layout.ts`:** the markup has 53 texts in one string that goes into `innerHTML`. It is built with a function `text(message)` that escapes for HTML, in the markup itself: `` `<button title="${text(layout.openFiles)}">` ``. Test: `a text in the markup is escaped`, with `<`, `&` and `"`. `no style stands in an attribute` and `web/test/page-safety.test.ts` still hold. The elements of phase 3 in it are moved, too.
- **l4b, `client.ts`:** the `message` of `RequestError` becomes a `Text`; the sentence of an event goes through `told` in this one place.
- **l5a** uses the messages of `queries`. Where a sentence of the demo and that of the reference differ in a letter, stop: `cases.json` holds both to the same words today.
- **l5b.** Of the 25 pairs in Appendix B of the research, the demo takes the message of the program. Where the program's sentence is the worse one, the demo takes it all the same, and l6 mends it once: pairs 1, 2, 8 to 11, 14, 17, 22. Pair 20: the demo gives a reason that the program has. Pair 23: the message is the same, `{known}` differs, because the demo knows no `$key`. Pairs 24 and 25: the envelope says `The message cannot be read: {reason}` with a reason that the test does not compare, because it is that of a library.
- **l5b, the contract test.** `Refused` in `web/contract/servers.ts` has the sentence already. `web/contract/contract.test.ts` compares it wherever it compares the code (three places today).

| Test (l5b) | Input | Result |
|---|---|---|
| `every refusal has the same words` | one request for each code that both servers can give: a path that is not there, a folder as a file, a closed file and a closed view, a record that is gone, a list that is gone, a filter and a query that do not parse, a target that exists, the source as target, a session that is open, busy, taken, with a bad name, a stage that is there, too many stages, an index inside a line | equal code and equal sentence |
| `only the demo says it` | the messages of `demo.toml` | no file outside of `web/src/demo/` uses them |

**Pitfalls**

- A text with a line break inside a Rust string (`\` at the end of the line) is one text.
- `"…"` cut from data is data. `Reading a sample…` is a text.
- `plural(count, 'record')` alone, as a text of its own, is a message `{count:record}`.
- An `aria-label` that has the words of the visible text uses the same message.
- If a file has an open pull request, it is not yours: look at `gh api repos/nullseal/bigjson/pulls` or ask.
- A package of phases 3 to 5 that comes later finds the file moved, and writes its texts straight into the TOML file of its area.

**Done when** the list has none of the package's files, all checks pass with the contract tests and the end-to-end tests in Chromium, and the report explains the output of `moved.mjs`.

**Models, needs, branches:** the map.

---

## Package l6 and l6d: New words

**Goal:** every text follows the dictionary and the style guide. `old.txt` and `old-elsewhere.txt` are empty.

**Two branches, one after the other.** **l6** changes the words. When its review is done, **l6d** brings the spec, the references and the README to the same words, as a docs pull request. The coordinator merges both on the same day, l6d first or second.

**Read first:** the research, sections 3, 4, 5 and the 40 examples of section 6; `old.txt`; the style guide.

*Task 1: the words* (only `TEXT/texts/`, the generated files, and tests that hold words).

- [ ] Area by area, one commit each: `feat: say <area> in the words of the dictionary`.
- A reviewer reads the TOML file alone: before, after, kind. So **no code changes in these commits.** A message that needs another place (`{path}` in `file.changed`) goes into task 3.
- The 40 messages of the research are taken as they stand there, with the owner's answers.
- Every id of `old.txt` is mended or, when the rule is wrong for it, the rule gets better. No exception for one message.

*Task 2: sizes.* `format::bytes` and `formatBytes` write, in both languages, from the same `values.json`:

| Size | Written |
|---|---|
| 999 | `999 B` |
| 1,250 | `1.3 KB` |
| 3,000,000 | `3 MB` |
| 41,300,000 | `41 MB` |
| 1,200,000,000 | `1.2 GB` |
| 67,108,864 (64 MiB) | `67 MB` |

Below 10 one decimal, and none when it is 0; from 10 on a whole number; steps of 1,000. `size` in `PROG/src/server.rs`, `in_short` in `CORE/src/fields/room.rs` and `size` in `web/src/indexpanel.ts` go: they hand the bytes over. A limit that a user meets is shown in the same way; the constants stay powers of 1,024.

| Test | Input | Result |
|---|---|---|
| `numbers_are_written_as_in_the_page` and its twin | `values.json` with the rows above, and 9,949, 9,950, 9,999, 999,499, 999,500 | equal; never `1000 KB` |
| `a_session_has_one_size` (`tests/sessions.rs`) | a session; `--sessions`; the answer of `sessions.list`, written with `format::bytes` | the same words |

- [ ] Commit `feat: write every size in the same way`

*Task 3: code that reads a sentence.* Four places, one test each that fails when the words change:

| Place | Today | Then |
|---|---|---|
| `isUnsaved` in `web/src/sessionspanel.ts` | looks for ` cannot be saved: ` | the code `unsaved`, which phase 3 brings (its s1 and q). If q has done this, only the test is left |
| `with_unsaved` in `PROG/src/files/switch.rs` | cuts the first sentence off at `. ` | a message for each reason with `{unsaved:text}` in it: what runs, and that the session cannot be saved |
| `unsaved` in the same file | puts another beginning before `The session` | the name and the reason as two values, and two messages |
| `web/src/demo/query.ts` | compares with `BAD_PATTERN` to choose the code | the reader of the pattern gives the code with the message |

| Test | Input | Result |
|---|---|---|
| `no_code_reads_a_sentence` (`TOOLS/tests/doors.rs`) | the source | no `.message.includes(`, `.message.split`, `message.replacen(`, `message ===` with a text |
| `a_name_with_a_full_stop` (from phase 3) | a file `a. b.jsonl` | the whole name is in the question |

- [ ] Commit `fix: decide by codes and not by words`

*l6d: the references and the README.* Lines of today (at `81fe4fa`), for what is built already:

| File | What |
|---|---|
| UI reference | `Colours` (25, 136, 213, 230, 253, 296, 788) to `Colors`; `Collapse all`, `Expand all` (210, 211, 252, 788) to `Fold all`, `Unfold all`; `Cancel` of a count (section 9, 455) to `Stop`; `Take out …` (1026, 1048, 1162) to `Remove …`; `Go on` (1097, 1162), `Go on with` (1037, 1043); "member" where it is a text (317, 695, 700, 804); section 11, 18, 19 and 20: all lists of words |
| Conditions reference | the messages of section 14.5 and row 555 ("needs a pattern"), "nested too deeply" (822), "name of the member" (774, 855) |
| Queries reference | the messages of section 11, only where l6 has changed one. `cases.json` and its copy in the core change with it, in l6, because `cargo test` compares them |
| design spec | section 17, column "What the user sees"; "colours", "cancelled" as words of the text; "Words used here" gets a line that leads to `words.toml` |
| README | the 9 lines of the README that `old-elsewhere.txt` names; `Licence` to `License` |

The prose of the references may keep "member" where it explains JSON or JavaScript. American spelling is changed everywhere in one commit of its own, so that a reviewer can skip it.

**Decisions left to the package:** the words of messages that neither the research nor the UI reference gives; each stands in the report, before and after.

**Pitfalls**

- `cases.json` of the queries holds 135 different sentences. None of them has a forbidden word today. Do not change one without need.
- `docs/superpowers/specs/*cases.json` start a run on GitHub when they change (`ci.yml`); that is the coordinator's matter.
- A changed word can make a button wider: the tests at 380 px and at 900 px in `web/e2e/` have to pass.

**Done when** `old.txt` and `old-elsewhere.txt` are empty and gone, all checks pass with contract and end-to-end tests, and the report has a table of all changed messages, before and after, by area. **The owner reads this table.**

**Model:** Opus. **Needs:** l2, l3b, l4b, l5b. **Branches:** `claude/lang-l6-new-words`, `claude/lang-l6d-references`.

---

## Package l7: Closing

**Goal:** there is no old door any more.

**Read first:** `old-doors.txt`; "Decided in the plan", 8.

*Task 1: take the old doors away.* `h` in `dom.ts` and the functions of `layers.ts` take a `Text` themselves; `doors.ts` goes and its users import them again. `Failure::new` takes a `Text`, `Failure::said` goes; the same for `complain` and `say_problem`. `Refusal`, `QueryError` and `RequestError` take a `Text`.

*Task 2: the counting test becomes a plain one.*

| Test | Input | Result |
|---|---|---|
| `no_text_stands_outside_of_the_catalogue` | the source of the program, the core and the page | none of the patterns of `DOORS`; no `as Text`, no `made(` outside of `text.ts` and `texts/`; the list `old-doors.txt` and `cargo old-doors` are gone |
| `every_message_is_used` | the catalogue | each message is named in Rust or in the page; else it is deleted |
| `no_two_messages_say_the_same` | the catalogue | the same words with the same kind stand once, or both ids are in a short list with a reason |
| `data_is_no_text` | each `data('…')` and `Text::data("…")` with words in it | none |

- [ ] Commits `refactor: let every door take a text and nothing else`, `test: keep every text in the catalogue`

**Pitfalls**

- `Text::data` and `data()` stay: names and paths need them. They are the one way around, and `data_is_no_text` and the reviewer watch it.
- `every_message_is_used` has to see `use bigjson_text::files as texts;` and `import * as x`: read the import first.

**Done when** the three sentences of "Acceptance" hold.

**Model:** Opus. **Needs:** l6; phase 4; part two of phase 5 but its q, r and z. **Branch:** `claude/lang-l7-close`.

---

## Acceptance

| The owner's wish | How it is seen | Not possible, and who looks |
|---|---|---|
| **Every text is already defined:** one that is not in the catalogue does not compile | Write `toast('Hello')`, `h('p', {}, 'Hello')`, `Failure::new(code, "Hello")`: `npm run typecheck` and `cargo build` fail. `other words do not compile`, `no_text_stands_outside_of_the_catalogue` (l7) | `element.textContent = x` and `Text::data(x)` with words in a variable: a test finds the usual forms, a reviewer the others |
| **Only the words of the dictionary:** a word that is in neither list fails the check | `every_text_keeps_to_the_dictionary` with an empty `old.txt` (l6) | Whether a sentence is clear: the owner, from the table of l6 |
| **The same sentence everywhere:** demo and program | `every refusal has the same words` (l5b), and both use the same message | A sentence that no request of the test asks for |
| **Consistency:** capital letters, full stops, plurals, sizes, quotes | `the_outside_of_a_text` (l2), `numbers_are_written_as_in_the_page`, `a_session_has_one_size` (l6) | |

---

## Points about the spec

Exact sentences for the coordinator to bring into the spec by a docs pull request. The packages are built as if they stood there.

1. **Section 4, table of the crates**, new rows: "`bigjson-text` | Every text that a user can see, as Rust and TypeScript written from TOML files" and "`bigjson-text-tools` | Writes and checks them. Tests only".
2. **Section 17**, first paragraph, behind "Each says what happened and what the user can do.": "Every sentence stands in the catalogue of texts, `crates/bigjson-text/texts/`, in the words of its dictionary. A text that is not there does not compile. The sentences of this table are those of the catalogue."
3. **Section 15, "Other rules":** "Sizes are written with steps of 1,000: 1 KB has 1,000 bytes. Limits are powers of 1,024 and are shown in the same way, so 64 MiB is `67 MB`."
4. **Section 18:** "The contract tests compare the sentence of a refusal, not only its code."
5. **Section 20, row on records above 64 MiB**, and the points 3062 and 3083 in the plan of phase 4: "untested" in place of "too large to test".
6. **"Words used here":** "`member` is a word of this document. The user reads `key`."

---

## Questions for the owner

Only what the thirteen answers do not cover. Each package is built with the default.

| # | Question | Default |
|---|---|---|
| 1 | The button `Review` in the bar of pending changes opens a panel called `Changes`. One of the two should change. Which? | The button becomes `Changes`. l0 does it when you say yes; until then the approved word stays |
| 2 | A limit such as 64 MiB is shown as `67 MB`, because 1 KB has 1,000 bytes. A user who reads "64 MiB" in the README finds another number in the message. Right? | Yes; the README then says "about 67 MB" once |
| 3 | The new words (l6) change about 290 texts at one time, also ones that you approved in the preview. Do you want to read the table before it is merged? | Yes: the coordinator sends it to you, and waits |
