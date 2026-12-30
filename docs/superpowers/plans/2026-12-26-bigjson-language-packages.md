# bigjson: the language packages — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every text that a user can see is defined once, in one catalogue, in words of one dictionary. Words of the code that go into a strict door do not compile; a test finds the other ones; a reviewer looks at each use of `data` and `told`. A word that is not in the dictionary or in the list of plain words fails a test. The demo server and the program say the same sentence.

**Architecture:** A crate `bigjson-text` holds the texts as TOML files, one for each area, and a type `Text` that only it can make. `cargo texts` writes them as Rust and as TypeScript. The functions that show something get a strict door that takes a `Text`; the old doors stay beside them until all texts have moved, and a test lets the words outside of the catalogue only become fewer. A second crate, `bigjson-text-tools`, has the generator and the checks.

**Tech Stack:** as before. One new crate from outside, `toml` 1, for tests only. No new npm package.

Date: 2026-12-26. Tried on `main` at `81fe4fa`; the files and patches of l1 and l2 were then put on `main` at `399b4e9`, which has pull requests 120, 125 and 128, and pass Clippy and the type checks there. Corrected after its review (pull request 127). The research behind it: [the language of the product](../specs/2026-12-26-bigjson-language-research.md), called "the research" here.

---

## What was tried before this plan was written

All of it in a scratch copy of `main` at `81fe4fa`. Nothing of it is on a branch: the files stand in this plan.

| What | Result |
|---|---|
| The two crates, `cargo texts`, both generated sides | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `npm run typecheck` and `npm run check` pass |
| **919 real messages** (all of today's texts but 59 with alternatives inside), put into the catalogue by a script | Both sides compile. `cargo texts` takes 0.1 s when it is built and 1 s after a change. The page's bundle stays at 217 kB: what the page does not use is not in it |
| Numbers: 200,000 random values in five formats, Rust against the page | No difference, after one mend: JavaScript rounds 1.25 up, Rust rounds it to the even digit |
| The strict doors of the page | Ten kinds of wrong use do not compile. `web/test/doors.test.ts` holds each with `@ts-expect-error` |
| **A real move:** all texts of `web/src/banner.ts`, `browse/access.rs` and of the two enums `JsonFault` and `Error` in the core, one option of `--help`, one error of `thiserror`, one line of the terminal | Before the review: 2,350 of 2,351 page tests, and the tests of `cli`, `start` and `browse` passed; the one failure was the new test itself, and is mended. After the changes of the review: all 2,351 page tests pass, and those of `cli`, `start`, `failure` and of the errors and the scanner of the core |
| `moved.mjs`, which shows a reviewer each text before and after | On these moves: 42 forms paired, 6 and 4 left on the two sides for a person. When two messages were exchanged on purpose, all tests of the pairing passed and only the table showed it: `empty line` was used in the line of `NotUtf8` |
| The word checker on the 919 messages | 291 of them break a rule: 78 forbidden words, 65 full stops after one sentence, 12 missing ones, 159 small first letters. Many of the small letters are right (reasons behind a colon, explanations in the completion list), so these got rules of their own afterwards |
| The word checker on the README and the log lines | 16 hits. They are listed with their number |
| The test for words outside of the catalogue, on `main` with the texts of l1 moved | 1,618 uses in 120 files: page 746, demo 275, program 443, core 154. A "use" is an old door or a string that reads like words, so this is no number of texts. Every file of the inventory that has a text is in the list, but `format.ts` and `layers.ts` (units, `Close`), `addresses.rs` (a link) and `index.html` (the name) |
| **Attacks** as in the review: 21 wrong uses in a new page file, 7 in a new Rust file | The test names all that hold words or a known door. **It does not see:** words in a variable (`const words = 'Hello'; el.append(words)`), a single word in the place of a message (`ofFile('Hello', …)`, `tell(on ? 'Saved' : 'Failed')`), an object of unknown type given to `h` |
| The approved wordings of the research (39 texts of the forty rows) and the 236 exact texts of phases 3 to 5, through the word checker | The 39 pass. Of the 236, 84 hits are left: 43 small first letters, which the new kind `part` allows; the others are the words that l0 changes, and code in examples |

**What the trial and the review changed**

1. **The generator cannot live in the crate that it writes.** After a merge with a conflict in a generated file, `bigjson-text` does not compile, and then its own tests cannot run and write the file again. `xtask` has the same fault, because it uses the core. So there is `bigjson-text-tools`, which uses no crate of the workspace.
2. **No rule in Clippy.** `clippy.toml` holds for the whole workspace. It named about 40 places in tests, benchmarks and `xtask`, where printing is right. The test for words outside of the catalogue looks at the source of the program alone.
3. **No plugin in Biome.** Neither Biome nor the compiler sees most ways round a door: of 28 attacks in a page file, tried by the review, Biome found one and the compiler one. A test that reads the strings of a file sees what holds words, whichever way they take.
4. **Signs that turn the direction of a text** do not compile in a Rust comment. A name of the user that needs them gets the type `apart`, and the generator writes them as escapes.

5. **A type cannot do it alone.** `data('Hello')` compiles, and has to: names and paths need this way. So there are three guards, and "Acceptance" says what each one holds.
6. **An error enum gives its text itself** (`fn text`), because `Display` alone leads only to a `String`.

**Not tried:** the contract test that compares sentences (it needs both servers running; the 25 differences were found by reading); the end-to-end tests; Windows and macOS; moving a whole area; the test over the options of clap; the launcher with its generated file in a package (the file itself was made and read by Node).

---

## Global Constraints

- The design spec is the authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`. `docs/HANDOFF.md`, "Rules of the owner", binds every session.
- **The owner's answers** to the four further questions: the panel and the button of pending changes are both called `Changes`; 1 KB is 1,000 bytes and one decimal is kept below 100, so 64 MiB is `67.1 MB`; the owner reads the table of the new words of l6a before it is merged; the tab `Violations` is called `Does not fit`. Those to section 10 of the research, all as recommended: American spelling; "record"; "key" and not "member"; 1 KB is 1,000 bytes; "Fits" and "Does not fit"; codes of the protocol keep their names; the demo differs only where it cannot do the same; log lines and README are checked for words and are not in the catalogue; `xtask` is outside; the crate `toml` for tests only; the strict list of words; l1 and l2 start now.
- **Packages never change the spec, a reference, a case file or another plan.** Such a change is a docs pull request of its own: l0 and l6d here.
- New: `toml` 1 without its default features. No other crate and no npm package. Nobody but l1 changes a `Cargo.toml` for this plan.
- **A move changes no word.** l3, l4 and l5 change where a text stands. l6a changes words.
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
| **l0** Words of phases 3 to 5 (docs) | the lines named in its section, in the plans of phases 3, 4, 5 and in the UI reference, sections 4, 6, 7, 9 and 11 | nothing | Opus: the packages of three phases copy these words | `claude/lang-l0-words` |
| **l1** Catalogue | `TEXT/`, `TOOLS/` but the files of l2; `.cargo/config.toml`; root `Cargo.toml`, `Cargo.lock`, `CORE/Cargo.toml`, `PROG/Cargo.toml`; `web/biome.json`, `web/src/{text,doors,banner}.ts`, `web/src/texts/`, `web/test/{doors,texts-values}.test.ts`; `CORE/src/{error,scan}.rs`; `PROG/src/failure.rs`, `PROG/src/server/program.rs`, `PROG/src/{server,cli}.rs`, `PROG/src/browse/access.rs` (the lines of the patch) | `sa` and `a` of phase 5 | Opus: everybody builds on it | `claude/lang-l1-catalogue` |
| **l2** Dictionary | `TEXT/{words.toml,plain.txt,old.txt,old-elsewhere.txt}`, `TOOLS/tests/words.rs`, `TOOLS/tests/support/words.rs`, new `docs/superpowers/specs/2026-12-26-bigjson-style-guide.md` | l1 | Opus: judgement about words | `claude/lang-l2-dictionary` |
| **l3a** The two languages | `CORE/src/{record,query}.rs`, `CORE/src/cond/{chain,columns,lexer,parser}.rs`, `CORE/src/cond/chain/`, `CORE/src/query/{columns,hint,lexer,parser}.rs`, `CORE/src/query/analysis/first.rs` | l1 | Sonnet, reviewed on Opus | `claude/lang-l3a-languages` |
| **l3b** Program, first half | `PROG/src/{browse/,cli.rs,folders.rs,pipe.rs,saved_sessions.rs,saved_sessions/,sources.rs,stages.rs}`, `PROG/src/server/{http,upload,download,addresses}.rs` | l1 | Sonnet, reviewed on Opus | `claude/lang-l3b-program` |
| **l4a** Page, first half | `web/src/{backend,boot,conditions,drop,filterbar,marks,queryfield,stagebar,statusbar,storagepanel,suggestbar,topbar,viewbar}.ts` and their tests | l1 | Sonnet, reviewed on Opus | `claude/lang-l4a-page` |
| **l5a** The query language in the demo | `web/src/demo/queries/` and its tests | l3a; pull request 124, which changes three files there. Merged before v of phase 3 starts, or after v is merged | Sonnet, reviewed on Opus | `claude/lang-l5a-demo-queries` |
| **l3c** Program and core, the rest; the launcher | `CORE/src/cond/{complete,number,pattern,value}.rs`, `CORE/src/query/analysis/complete.rs`, `CORE/src/{source,saved}.rs`, `CORE/src/{fields.rs,fields/}` but `fields/test_support.rs`, `CORE/src/error.rs` (`IndexRefused`), `CORE/src/profile/suggest.rs`, `CORE/src/save/{sink,target}.rs`; `PROG/src/{export,failure,files,prefs,server}.rs`, `PROG/src/export/command.rs`, `PROG/src/files/{conditions,hub,indexes,restore,switch}.rs`, `PROG/src/server/{program,work}.rs`, `PROG/src/session/{chain,export,message,requests,saved,stages,switch,tab}.rs`; `npm/launcher/`, `npm/test/{launcher,smoke}.test.mjs`, `xtask/src/npm/assemble.rs`, `xtask/tests/npm.rs` | l3a, l3b; each file when its owner in phases 3 and 5 is merged (d1 of phase 5 for both `complete.rs` and `cond/{pattern,number,value}.rs`; s1 of phase 3 for `CORE/src/error.rs`) | Sonnet, reviewed on Opus | `claude/lang-l3c-program` |
| **l4b** Page, the rest, in three rounds | round 1: `web/src/{client,files,format,paths,session,stages}.ts`; round 2: `web/index.html`, `web/src/{completion,dataview,dom,help,layers,layout,lines,panels,render,rowactions,scrollbar,scroller,stagespanel}.ts`; round 3: `web/src/{bulk,indexpanel,openfiles,sessionspanel,sidebar}.ts` | l4a; round 1: w of phase 3; round 2: h, m of phase 3 and h1, h2 of phase 5; round 3: i, k of phase 3 | Sonnet, reviewed on Opus | `claude/lang-l4b-page-1`, `-2`, `-3` |
| **l5b** Demo, the rest; the contract | the rest of `web/src/demo/`; `web/contract/{contract.test,servers}.ts` | l3c, l5a; v of phase 3 | Opus: it decides which of two sentences is right | `claude/lang-l5b-demo` |
| **l6a** New words | `TEXT/texts/` and what is written from it, `TEXT/{old.txt,old-elsewhere.txt}`, tests that hold old words | l2, l3c, l4b, l5b | Opus: it changes what every user reads | `claude/lang-l6a-words` |
| **l6d** References (docs) | the design spec, the three references, `README.md` | the review of l6a | Opus | `claude/lang-l6d-references` |
| **l6b** Sizes, and code that reads a sentence | `TEXT/src/format.rs`, `TEXT/tests/values.json`, `web/src/format.ts`; `PROG/src/server.rs`, `PROG/src/files/switch.rs`, `CORE/src/fields/room.rs`, `web/src/{indexpanel,sessionspanel}.ts`, `web/src/demo/query.ts` | l6a | Opus | `claude/lang-l6b-sizes` |
| **l7** Closing | `web/src/{dom,layers,doors}.ts`, `PROG/src/failure.rs`, `PROG/src/server/program.rs`, `TOOLS/tests/doors.rs`, `TEXT/{old.txt,old-elsewhere.txt,not-moved.txt}` | l6b; phase 4; part two of phase 5 but its `q`, `r`, `z` | Opus | `claude/lang-l7-close` |

**Every file with a text has an owner** (by script, over Appendix E of the research without its log lines): l1 46 texts, l3a 89, l3b 169, l3c 190, l4a 193, l4b 36, 194 and 268, l5a 85, l5b 129: together 1,399. Eleven more rows of Appendix E in `files/{watch,passes,profiles,track}.rs`, `session.rs` and `session/storage.rs` are log lines. They stay where they are (question 8 of the research). `CORE/src/scan.rs` belongs to l1; after it no package of this plan changes the file. `CORE/src/fields/test_support.rs` belongs to c1 of phase 5; it has no text, and no package of this plan changes it.

```text
NOW            l0  words of phases 3 to 5 (docs)
a of p5     -> l1  catalogue  -> l2  dictionary (after pull request 124)
                |
                +--> s1 of phase 3 --> s2 --> all of phase 3
                +--> i2 of phase 5
                |
                +--> l3a  languages  --> l5a  demo, queries (after pull request 124, before v of phase 3)
                +--> l3b  program
                +--> l4a  page
   when the owners are merged:
                     l3c     l4b in three rounds     l5b (after v)
   then              l6a  words, with l6d  references  -->  l6b  sizes and code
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
| `PROG/src/failure.rs` | `Failure::said`; `From<Error>` uses `error.text()` | two diffs of its plan are made by hand on the new text |
| `CORE/src/error.rs` | `Error::text`; no `#[error("…")]` at the entries any more | adds its three entries to the enum, to `code` and to `text` |
| `CORE/src/scan.rs` | `JsonFault::text` | is no file of s1 |

- s2 finds `web/src/{text,doors}.ts`, `web/src/texts/` and `!src/texts` in `web/biome.json`. No file of s2 is touched by l1, but `web/src/banner.ts`, where s2 writes one seam line: it stands in the import lines, which are other ones now.
- **What changes for s1 and s2.** Their seams bring sentences. These places of the plan of phase 3 are written in another way than they stand there; the rest of its seams stays:

| Place | There | With l1 |
|---|---|---|
| `Refused` in `overlay/changes.rs` | `#[error("…")]` at nine entries, and `#[error(transparent)] File(Error)` | the messages in `texts/editing.toml`; `fn text(&self) -> Text`; one `#[error("{}", self.text())]` at the enum. For `File` it gives `error.text()` of the core |
| the three new entries of `CORE/src/error.rs`: `TooLittleSpace`, `CannotReplace`, `Locked` | `#[error("…")]`; `CannotReplace` has `reason: String` | a line in `Error::text` with a message of `saving`; `CannotReplace` has `reason: Text` |
| `refused` in `PROG/src/files/pending.rs` | `Failure::new(code, refused.to_string())` | `Failure::said(code, refused.text())` |
| `reason_in` in `PROG/src/files/switch.rs` | `return busy(&names)` | `return Some(Failure::said(ErrorCode::Busy, question))`, because `question_for` gives a `Text` now |
| `may_be_dropped`, `saving` in `PROG/src/files/pending.rs` | `Failure::new(code, "…")` | `Failure::said(code, editing::…)` |
| `question_for` in the same file | a `String` from three `format!` | a `Text` from two messages: `{file} has pending changes. Discard them and switch?`, and one with `one` and `other` for the other files |
| the stubs of s2 | labels of the new buttons and the group "Edit" of the keys | `texts/pending.toml`, `texts/bulk_edit.toml`, `texts/help_dialog.toml`, through `./doors.ts` |

- **i2 of phase 5 and l1** both change `PROG/src/server/program.rs`: l1 first, then i2, then q of phase 3. The second keeps `say_problem`.
- **For the coordinator, just before l1 is merged:** let l1 merge `main`, delete `not-moved.txt`, run `cargo not-moved` and commit. Nothing else is merged between this and l1.
- **If l1 is late.** s1 waits for one day after `sa`, `a` and pull request 120 are merged, or until l1 has had a second "no" from its review. Then s1 starts under the page "Before l1". In that case l1 has one more task: merge `main`, move the text files of s1 into `editing.toml` and `saving.toml`, and let cargo make the lock file again.
- **Packages that are at work when l1 is merged** (d1, f, i1, i2 of phase 5, open pull requests): merge `main`, run `cargo texts`, and move your **new** texts into your area. You do not move old ones.

**l2 follows l1 at once** and does not stop s1. Its checks look at each message that is not in `old.txt`, so what phase 3 has written by then is checked when l2 is merged. l2 mends such a message or asks its package.

**l3, l4, l5: a file moves when nobody else has it.** The first half is the files that no open package of phases 3 and 5 owns, by the maps of both plans on 2026-12-26. For l3c and l4b the coordinator starts a round when the owners that the map names are merged. A file whose owner is late is left out of the round and named in the report. No file waits for phase 4: what phase 4 finds is moved already.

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
> 5. **These words:** record (not row, line, entry) · item (not element) · key (not member) · filter (not condition) · regular expression (not pattern) · list (not container, view) · stages (not chain, tree) · new record (not inserted record) · pending change · discard changes (not drop); what happens to them is "lost" · remove from a group, delete for good, clear an input or a cache · stop work, `Cancel` a dialog · continue (not go on) · collapse, expand (not fold, unfold, close, open) · save (not store) · cannot (not could not) · is not allowed to (not may not) · piped data (not the pipe; "standard input" only in the terminal) · copy (not upload) · fits, does not fit (schema) · untested · left out · too large (a size), too long (a text) · American spelling, such as "color".
> 6. **Style:** the first letter is a capital, the rest as in a sentence. What stands behind a colon (a reason) or behind `·` (a part) begins small. One sentence alone has no full stop; two or more all have one. A question ends with `?`. A button is a verb, with `…` when a dialog follows. An error says what happened, why, and what to do. A question before a loss has a title that asks and names the thing; its text says what is lost and what stays, and is a warning, not a question; its button repeats the verb. No "please", "sorry", "we" or "!". `Ctrl Enter`, `Shift click`.
> 7. **Your report has a table "Texts":** a proposed id (`saving.no_space`), the kind, the words, where they appear, and the sentence of the demo beside that of the program.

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
>    Kinds: `action`, `title`, `label`, `hint`, `placeholder`, `status`, `empty`, `notification`, `question`, `warning`, `error`, `reason` (behind a colon), `part` (behind `·`, a badge, a unit), `help`, `reader`. Places: `{name}` for data, `{name:apart}` for a name of the user inside a sentence of the page, when it can turn the direction of the text, `{count:record}` for a number with its unit, `{x:number}`, `{x:bytes}`, `{x:percent}`, `{x:seconds}`, `{x:plain}`, `{x:text}` for another message, `{x:system}` for the words of the system. A brace is written twice.
> 2. **Show it through a strict door.** Rust: `Failure::said(code, saving::no_space(…))`, `say_problem(&…)`, `#[error("{}", …)]`. An error enum has `fn text(&self) -> Text`, as `Error` in `CORE/src/error.rs`, and `Failure::said(code, error.text())` takes it. Help: `help = terminal::PORT.as_str()`. Page: `h`, `say`, `sayAs`, `toast`, `openDialog`, `openMenu`, `openPopover` from `./doors.ts`. Data of the user goes through `data(…)`, a sentence of the server through `told(…)`. Never `as Text`.
> 3. **No words outside of the catalogue.** `not-moved.txt` names the files whose old texts have not moved yet, with a number that may not grow. Every other file has none. You never change this list. For words that no user reads, write `// not a text: <reason>` on the line or above it; the reviewer reads each of these.
> 4. **Never read a sentence in code.** Use the code of the error. If there is none, report it.
> 5. **These words:** record (not row, line, entry) · item (not element) · key (not member) · filter (not condition) · regular expression (not pattern) · list (not container, view) · stages (not chain, tree) · new record (not inserted record) · pending change · discard changes (not drop); what happens to them is "lost" · remove from a group, delete for good, clear an input or a cache · stop work, `Cancel` a dialog · continue (not go on) · collapse, expand (not fold, unfold, close, open) · save (not store) · cannot (not could not) · is not allowed to (not may not) · piped data (not the pipe; "standard input" only in the terminal) · copy (not upload) · fits, does not fit (schema) · untested · left out · too large (a size), too long (a text) · American spelling, such as "color".
> 6. **Style:** the first letter is a capital, the rest as in a sentence. What stands behind a colon (a reason) or behind `·` (a part) begins small. One sentence alone has no full stop; two or more all have one. A question ends with `?`. A button is a verb, with `…` when a dialog follows. An error says what happened, why, and what to do. A question before a loss has a title that asks and names the thing; its text says what is lost and what stays, and is a warning, not a question; its button repeats the verb. No "please", "sorry", "we" or "!". `Ctrl Enter`, `Shift click`.
> 7. **A new word** that the test does not know: is there one in `words.toml` that says the same? If not, and it is a plain word, put it into `plain.txt` at its place. A word that `words.toml` names under `not` is never added. If it names a thing of the product, stop and report it. **Your report lists each word that you added, with its sentence;** the reviewer says yes or no to each.
> 8. **The demo says the same sentence.** It uses the same message.
> 9. **When you merge:** take either side of a generated file and run `cargo texts`; in `plain.txt` keep both sides, sorted. Never mend a generated file by hand.
> 10. **Exact words of a plan** that break rule 5 or 6: use the words of these rules, and list them in your report under "Texts". (l0 has corrected those of phases 3 to 5 that are known.)

### Areas

One file, one owner at a time. A package that needs a message of another area uses it and does not change it. What is said in many places (`Cancel`, `Close`, `Delete`, `Rename`, `More`, `Try again`, …) comes into `common.toml` with l4a; until then each area has its own.

| Area | What | Written by |
|---|---|---|
| `units` | what is counted | l1; then whoever needs a unit adds a line |
| `banners`, `paths`, `terminal`, `json`, `files` | as in l1 | l1; then `paths`, `terminal` l3b, `files` l3c |
| `launcher` | the npm launcher. It becomes `npm/launcher/bin/texts.js` and nothing else | l3c |
| `editing` | why a change cannot be made (`Refused`), the texts in the rows | s1, then b1, f1, h of phase 3 |
| `record_editor` | the JSON editor, `Rename key…` | m of phase 3 |
| `pending` | the pending bar, the drawer `Changes`, the questions before a loss | i of phase 3 |
| `bulk_edit` | the four dialogs and the preview | k of phase 3; p for its errors, after k |
| `saving` | Save and Save as, their errors, `Refusal` of a target | s1, then d, g1, g2 of phase 3 |
| `quitting` | leaving a session with changes, Ctrl+C | q of phase 3 |
| `schema` | bar, drawer, errors of a schema | s2, then f1 of phase 4 |
| `schema_reasons` | what is wrong with a value | a2 of phase 4 |
| `reader` | what is said for screen readers when the line moves | h1, h2 of phase 5 |
| `filters`, `queries`, `sessions`, `stages`, `exporting`, `indexes`, `copies` | errors and texts of today | l3a (`filters`, `queries`), l3b, then l3c (`indexes` is l3c's alone) |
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
- The report has: what was built, each decision, each word added to `plain.txt` with its sentence, each `not a text`, what could not be checked, and for a move the whole output of `moved.mjs`.

---

## Decided in the plan

1. **An id is the area and a name**, `banners.reload`. It never changes when the words change. A name is never a word that Rust or TypeScript keeps: the generator refuses `delete`, `continue`, `new` and others. So `common.toml` has `do_delete` and `go_ahead`, not `delete`.
2. **A plural is made by a unit** (`{count:record}`), or by two forms when more of the sentence changes. The first number in the message decides which form is taken.
3. **A fixed text is a `static`**, not a `const`: `help = terminal::PORT.as_str()` needs `'static`, and a `const` gives none.
4. **The generated files are in Git**, like the types of the protocol, and a test compares them. Each area is a module of its own, so that two packages rarely write the same generated file.
5. **`where` is free text** for reviewers and translators. Nothing reads it.
6. **`code` is checked** against `ErrorCode` in the generated protocol file, so the tools need no crate of the workspace.
7. **Sizes stay as they are until l6b.** `format::bytes` writes today what the page writes today (`3.0 MB`). A place that shows another form today (`--sessions`, `room.rs`, the index panel) hands its own string over as data. l6 changes the format once, for all.
8. **The list `not-moved.txt` is changed by l3, l4, l5 and l7 alone,** and only by taking out the lines of files that they have finished. A number that is lower than the list passes with a note. If it had to be equal, two branches that both lower it would merge without a conflict and turn `main` red.
9. **The message of the protocol stays a sentence.** The event `error` gets no id now. The page says it with `told(message)`. Another language would need the id; that is not in this plan.
10. **Tests name messages, not words.** A test that looks for the words of a moved text uses the message. Words are tested in one place: the catalogue itself is the list, and a reviewer reads it. In `web/e2e/` the texts are imported in the same way.
11. **`--help` is in the catalogue**, area `terminal`, so the word checker needs no program to read it. The words of clap itself ("Usage", "error: unexpected argument") are not ours.
12. **Syntax is not a text:** `contains`, `$line`, `exists(x)`, a suggested filter, the examples of the syntax list. They go through `data`. What explains them is a text.
13. **l0 corrects words before they are built.** Words that are built already change in l6a, together with their reference. So a reference never says other words than the product for longer than one pull request.
14. **What makes a door has no exception.** `failure.rs`, `dom.ts` and `layers.ts` hold the old doors, so the patterns for doors skip them; their strings are read like all others.
15. **The launcher is in the catalogue.** The generator writes its area as a file for Node, so it needs no build step and no dependency. The file goes into the package beside `bigjson.js`.
16. **The dictionary has a column `not`,** and each word in it is held by a rule, is not known, is a term for another thing, or stands in the list `[reviewer]` with the reason why no rule can hold it (40 words). `each_word_not_to_use_is_held` sees to it, so nobody can bring such a word back through `plain.txt`.
17. **"Lost" is allowed.** The user discards; the changes are lost. So "They will be lost" stays.
18. **Log lines and the README** are read for forbidden words only. The strict list would need many more words for the README and would say little there.

---

## Seams

Everything here was compiled as it stands. `write-files.mjs … --task 1` writes the files of l1, `--task 2` those of l2.

### The form of an entry

```toml
[records_added]                 # the name; the area is the file
kind = "notification"           # one of 15 kinds
code = "read_failed"            # only for an error: a code of the protocol
where = "banner of a file that has grown"
one = "{count:record} was added."      # either `one` and `other` …
other = "{count:record} were added."
# text = "…"                           # … or `text`
```

A name has one type in a message. The form is chosen by the first whole number. A name of a message or a place is none that Rust or TypeScript keeps; a type may be one, so there can be a unit `match`.

What it becomes:

```rust
/// notification: {count:record} was added. | {count:record} were added.
pub fn records_added(count: u64) -> Text { … }
```

```ts
/** notification: {count:record} was added. | {count:record} were added. */
export const recordsAdded = (count: number): Text => …
```

### The way from an error enum to a failure

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
#[error("{}", self.text())]
pub enum JsonFault { … }

impl JsonFault {
    /// The reason, from the catalogue.
    #[must_use]
    pub fn text(self) -> Text {
        match self {
            Self::Empty => json::EMPTY.clone(),
            …
        }
    }
}
```

`Failure::said(code, error.text())` takes it. This was compiled for the two whole enums `JsonFault` and `Error`, with `From<Error> for Failure` through `said`. The tests of both pass. An entry with words that are not ours gives them to a message (`cannot_be_read(error)`). `Error::IndexRefused` still has a `String` from makers that l3c moves; until then its text goes through `Text::data`, with a comment that says so.

### Patches in files that exist (l1)

`Cargo.lock` is made by cargo: `toml` and what it uses, and the two crates. `web/src/banner.ts` is moved by hand after its list below.

````diff
diff --git a/.cargo/config.toml b/.cargo/config.toml
index b384cc2..cd24580 100644
--- a/.cargo/config.toml
+++ b/.cargo/config.toml
@@ -2,6 +2,10 @@
 xtask = "run --package xtask --release --"
 # Writes the TypeScript protocol types from the Rust types.
 protocol-types = "test --package bigjson --test protocol_typescript -- --ignored"
+# Writes the texts of `crates/bigjson-text/texts/` as Rust and as TypeScript.
+texts = "test --package bigjson-text-tools --test texts -- --ignored"
+# Writes in which files words still stand outside of them. The numbers only go down.
+not-moved = "test --package bigjson-text-tools --test doors -- --ignored"
 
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
diff --git a/crates/bigjson-core/src/error.rs b/crates/bigjson-core/src/error.rs
index 2f3a756..e46566c 100644
--- a/crates/bigjson-core/src/error.rs
+++ b/crates/bigjson-core/src/error.rs
@@ -3,6 +3,8 @@
 use std::io;
 use std::path::PathBuf;
 
+use bigjson_text::{Text, files};
+
 /// The code of an error in the protocol (design spec, sections 12 and 17).
 ///
 /// These are the codes that the core gives. The program has more, for example
@@ -103,44 +105,38 @@ impl ErrorCode {
 /// the user. The errors of a condition are in `cond` and those of a query in `query`,
 /// because they carry a place in the text.
 #[derive(Debug, thiserror::Error)]
+#[error("{}", self.text())]
 pub enum Error {
     /// There is no file at the path.
-    #[error("No file at {path}")]
     NotFound {
         /// The path as it was given.
         path: PathBuf,
     },
     /// The system refuses to open the file.
-    #[error("You may not read {path}")]
     NoPermission {
         /// The path as it was given.
         path: PathBuf,
     },
     /// The path leads to a folder.
-    #[error("{path} is a folder")]
     IsFolder {
         /// The path as it was given.
         path: PathBuf,
     },
     /// The first bytes show that the file is not UTF-8.
-    #[error("This file is {found}. bigjson reads UTF-8 only.")]
     Encoding {
         /// `UTF-16`, `UTF-32` or `not text`.
         found: &'static str,
     },
     /// No record, or no value inside the record, is at the place that was
     /// named.
-    #[error("There is no record or value at {place}")]
     BadId {
         /// The record id, or the id and the steps inside the record.
         place: String,
     },
     /// The steps of a container path lead to nothing, or to a value that is
     /// neither an array nor an object.
-    #[error("This list is no longer there")]
     ContainerGone,
     /// The record or value is larger than what was asked allows.
-    #[error("This has {bytes} bytes. The limit is {limit} bytes.")]
     TooLarge {
         /// Its size.
         bytes: u64,
@@ -148,28 +144,22 @@ pub enum Error {
         limit: u64,
     },
     /// The file is shorter than it was when it was opened.
-    #[error("The file changed since it was opened")]
     Changed,
     /// The cancel signal was set.
-    #[error("This was cancelled")]
     Cancelled,
     /// The system reports an error while reading.
-    #[error("The file cannot be read: {0}")]
     Read(#[from] io::Error),
     /// There is something at the path, and it is not to be replaced.
-    #[error("{path} exists")]
     Exists {
         /// Only the last part of the path: the user is asked about this name.
         path: PathBuf,
     },
     /// The disk is full, or the user may not use more of it.
-    #[error("There is not enough space for {path}")]
     NoSpace {
         /// The path of the file that was to be written.
         path: PathBuf,
     },
     /// The system reports another error while writing.
-    #[error("{path} cannot be written: {reason}")]
     Write {
         /// The path of the file that was to be written.
         path: PathBuf,
@@ -178,17 +168,38 @@ pub enum Error {
     },
     /// An index that cannot be made or kept: too large for what it saves, or no room
     /// for it.
-    #[error("{reason}")]
     IndexRefused {
         /// A whole sentence.
         reason: String,
     },
     /// A fault in the program ended a pass, or an export.
-    #[error("Something went wrong while filtering")]
     Fault,
 }
 
 impl Error {
+    /// The sentence for the user, from the catalogue.
+    #[must_use]
+    pub fn text(&self) -> Text {
+        match self {
+            Self::NotFound { path } => files::not_found(path.display()),
+            Self::NoPermission { path } => files::no_permission(path.display()),
+            Self::IsFolder { path } => files::is_folder(path.display()),
+            Self::Encoding { found } => files::encoding(found),
+            Self::BadId { place } => files::bad_id(place),
+            Self::ContainerGone => files::LIST_GONE.clone(),
+            Self::TooLarge { bytes, limit } => files::too_large(*bytes, *limit),
+            Self::Changed => files::CHANGED.clone(),
+            Self::Cancelled => files::STOPPED.clone(),
+            Self::Read(error) => files::cannot_be_read(error),
+            Self::Exists { path } => files::exists(path.display()),
+            Self::NoSpace { path } => files::no_space(path.display()),
+            Self::Write { path, reason } => files::cannot_be_written(path.display(), reason),
+            // Its makers give a sentence as a `String` until l3c has moved them.
+            Self::IndexRefused { reason } => Text::data(reason),
+            Self::Fault => files::FAULT.clone(),
+        }
+    }
+
     /// The code for the protocol.
     #[must_use]
     pub fn code(&self) -> ErrorCode {
diff --git a/crates/bigjson-core/src/scan.rs b/crates/bigjson-core/src/scan.rs
index 1aa7ff6..d38e410 100644
--- a/crates/bigjson-core/src/scan.rs
+++ b/crates/bigjson-core/src/scan.rs
@@ -23,38 +23,49 @@ mod names;
 mod pick;
 pub(crate) mod text;
 
+use bigjson_text::{Text, json};
 use machine::{Machine, Step};
 use pick::{Reached, Tree, Walk, next_end};
 
 /// Why a text is not one valid JSON value. The text of each is the reason that
 /// the user sees beside a broken record.
 #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
+#[error("{}", self.text())]
 pub enum JsonFault {
     /// Nothing but white space.
-    #[error("empty line")]
     Empty,
     /// Bytes that are not UTF-8, anywhere in the text.
-    #[error("not valid UTF-8")]
     NotUtf8,
     /// The text ends inside the value. That includes the inside of a character
     /// of several bytes: more text could still make the value valid.
-    #[error("the value is not complete")]
     Incomplete,
     /// A character that cannot stand here. Also a number or a word that is not
     /// written as JSON asks: `01`, `+1`, `True`.
-    #[error("unexpected character")]
     Unexpected,
     /// A backslash in a string that starts no escape of JSON.
-    #[error("escape that JSON does not allow")]
     Escape,
     /// A control character inside a string, such as a line break.
-    #[error("control character in a string")]
     Control,
     /// More text after the end of the value.
-    #[error("text after the end of the value")]
     Trailing,
 }
 
+impl JsonFault {
+    /// The reason, from the catalogue.
+    #[must_use]
+    pub fn text(self) -> Text {
+        match self {
+            Self::Empty => json::EMPTY.clone(),
+            Self::NotUtf8 => json::NOT_UTF8.clone(),
+            Self::Incomplete => json::INCOMPLETE.clone(),
+            Self::Unexpected => json::UNEXPECTED.clone(),
+            Self::Escape => json::ESCAPE.clone(),
+            Self::Control => json::CONTROL.clone(),
+            Self::Trailing => json::TRAILING.clone(),
+        }
+    }
+}
+
 /// The first fault in a text, and where it is.
 #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
 #[error("{fault}")]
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
index b94c4d5..9c61447 100644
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
@@ -81,7 +89,7 @@ impl From<Error> for Failure {
             },
             error => error,
         };
-        Self::new(from_core(error.code()), error.to_string())
+        Self::said(from_core(error.code()), error.text())
     }
 }
 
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
index a28890b..f5f3cfa 100644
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
@@ -185,6 +184,12 @@ pub(crate) fn complain(text: impl Display) {
     let _ = writeln!(io::stderr(), "{}", printable(&text.to_string()));
 }
 
+/// The door for a text of the catalogue, on standard error. `complain` is the old one.
+/// The signs that hold a name apart are for the page: `printable` would show them.
+pub(crate) fn say_problem(text: &Text) {
+    complain(text.as_str().replace(['\u{2068}', '\u{2069}'], ""));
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
match = { one = "match", other = "matches" }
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

**File: `crates/bigjson-text/texts/json.toml`**

````toml
# Why a text is not one valid JSON value.

[empty]
kind = "reason"
text = "empty line"

[not_utf8]
kind = "reason"
text = "not valid UTF-8"

[incomplete]
kind = "reason"
text = "the value is not complete"

[unexpected]
kind = "reason"
text = "unexpected character"

[escape]
kind = "reason"
text = "escape that JSON does not allow"

[control]
kind = "reason"
text = "control character in a string"

[trailing]
kind = "reason"
text = "text after the end of the value"
````

**File: `crates/bigjson-text/texts/files.toml`**

````toml
# Opening, reading and writing files: the errors of the core.

[not_found]
kind = "error"
code = "not_found"
text = "No file at {path}"

[no_permission]
kind = "error"
code = "no_permission"
text = "You may not read {path}"

[is_folder]
kind = "error"
code = "is_folder"
text = "{path} is a folder"

[encoding]
kind = "error"
code = "encoding"
text = "This file is {found}. bigjson reads UTF-8 only."

[bad_id]
kind = "error"
code = "bad_id"
text = "There is no record or value at {place}"

[list_gone]
kind = "error"
code = "container_gone"
text = "This list is no longer there"

[too_large]
kind = "error"
code = "too_large"
text = "This has {bytes:plain} bytes. The limit is {limit:plain} bytes."

[changed]
kind = "error"
code = "changed"
text = "The file changed since it was opened"

[stopped]
kind = "error"
code = "cancelled"
text = "This was cancelled"

[cannot_be_read]
kind = "error"
code = "read_failed"
text = "The file cannot be read: {reason:system}"

[exists]
kind = "error"
code = "exists"
text = "{path} exists"

[no_space]
kind = "error"
code = "no_space"
text = "There is not enough space for {path}"

[cannot_be_written]
kind = "error"
code = "write_failed"
text = "{path} cannot be written: {reason:system}"

[fault]
kind = "error"
code = "internal"
text = "Something went wrong while filtering"
````

**File: `crates/bigjson-text/tests/format.rs`**

````rust
//! Numbers look the same here and in the page: `web/test/texts-values.test.ts` reads the same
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
// Shows a reviewer what a move has done with each text:
//   node crates/bigjson-text-tools/moved.mjs origin/main
// It takes the strings that are gone from the code since then, and the forms of the
// catalogue that are new, and pairs those with the same words. It prints a row for each
// pair: where the words stood, the message, and where that is used now. Two messages that
// were exchanged show only there, so a person reads the rows. Then comes what has no pair.
// Texts in `///` comments never have one: for those, compare the output of --help.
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
    if (text !== undefined) found.push({ text: plain(text), line: code.slice(0, match.index).split('\n').length });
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

const isWords = (text) => /[A-Za-z]{2}/.test(text.replaceAll('{}', ''));
const isCode = (file) => /\.(rs|ts)$/.test(file) && !/\/(test|tests|e2e|contract|texts|areas)(\/|\.)/.test(file);

/** The words that are gone, each with the places where they stood. */
const gone = new Map();
for (const file of changed.filter(isCode)) {
  const now = new Map();
  for (const { text } of strings(at('HEAD', file))) now.set(text, (now.get(text) ?? 0) + 1);
  for (const { text, line } of strings(at(base, file))) {
    const left = now.get(text) ?? 0;
    if (left > 0) now.set(text, left - 1);
    else if (isWords(text)) gone.set(text, [...(gone.get(text) ?? []), `${file}:${line}`]);
  }
}

/** The forms of the catalogue at a commit: id and words. */
const forms = (commit) =>
  changed
    .filter((file) => file.startsWith('crates/bigjson-text/texts/'))
    .flatMap((file) => {
      const area = file.replace(/^.*\/|\.toml$/g, '');
      let name = '';
      return at(commit, file)
        .split('\n')
        .flatMap((line) => {
          name = /^\[(\w+)\]/.exec(line)?.[1] ?? name;
          const form = /^(?:text|one|other) = (?:"((?:[^"\\]|\\.)*)"|'([^'\n]*)')/.exec(line);
          return form ? [{ id: `${area}.${name}`, text: plain(form[1] ?? form[2]) }] : [];
        });
    });
const before = new Set(forms(base).map(({ id, text }) => `${id} ${text}`));
const made = forms('HEAD').filter(({ id, text }) => !before.has(`${id} ${text}`));

/** Where the code uses a message now. */
const code = changed.filter(isCode).map((file) => [file, at('HEAD', file).split('\n')]);
function uses(id) {
  const [area, name] = id.split('.');
  const camel = name.replace(/_(\w)/g, (_, first) => first.toUpperCase());
  return code.flatMap(([file, lines]) => {
    const whole = lines.join('\n');
    const isPage = file.endsWith('.ts');
    // The area can have another name in this file.
    const known = isPage
      ? [...whole.matchAll(new RegExp(`import \\* as (\\w+) from '[^']*/texts/${area}\\.ts'`, 'g'))]
      : [...whole.matchAll(new RegExp(`\\b${area} as (\\w+)`, 'g')), [area, area]];
    if (known.length === 0) return [];
    const names = known.map((match) => match[1]).join('|');
    const use = isPage
      ? new RegExp(`\\b(?:${names})\\.${camel}\\b`)
      : new RegExp(`\\b(?:${names})::(?:${name}|${name.toUpperCase()})\\b`);
    return lines.flatMap((line, at) => (use.test(line) ? [`${file}:${at + 1}`] : []));
  });
}

const pairs = made.filter(({ text }) => gone.has(text));
console.log(`${pairs.length} forms have the same words as before.\n`);
console.log('| Stood in | Words | Message | Used in |\n|---|---|---|---|');
const unused = [];
for (const { id, text } of pairs) {
  const words = text.replaceAll('|', '\\|');
  const places = uses(id).join(' ');
  if (places === '') unused.push(id);
  console.log(`| ${gone.get(text).join(' ')} | ${words} | ${id} | ${places || 'nowhere'} |`);
}
const paired = new Set(pairs.map(({ text }) => text));
const alone = made.filter(({ text }) => !gone.has(text)).map(({ id, text }) => `  ${id}: ${text}`);
const left = [...gone].filter(([text]) => !paired.has(text)).map(([text, places]) => `  ${text}   (${places.join(' ')})`);
if (alone.length > 0) console.log(`\nIn the catalogue, and no string like it is gone:\n${alone.join('\n')}`);
if (left.length > 0) console.log(`\nGone from the code, and not in the catalogue:\n${left.join('\n')}`);
if (unused.length > 0) {
  console.error(`\nNo use was found of: ${unused.join(', ')}. Without it an exchange cannot be seen.`);
  process.exitCode = 1;
}
````

**File: `crates/bigjson-text-tools/tests/support/mod.rs`**

````rust
//! Reads the texts of `texts/`, for the tests of the texts.

#![allow(dead_code, reason = "each test uses a part of it")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const KINDS: [&str; 15] = [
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
    "part",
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

    /// Name and type of each place, in the order of the last form. A name has one type:
    /// `message` has looked.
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
            if !is_name(name) || !is_plain(of) {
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

/// Words that Rust keeps.
const RUST_KEEPS: [&str; 51] = [
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// Words that TypeScript keeps.
const TYPESCRIPT_KEEPS: [&str; 49] = [
    "arguments",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "eval",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "undefined",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

/// Names that the written files use themselves.
const FILES_USE: [&str; 13] = [
    "data",
    "display",
    "format",
    "format_bytes",
    "format_count",
    "format_percent",
    "format_seconds",
    "is_one",
    "made",
    "plural",
    "said",
    "text",
    "told",
];

/// Small letters, digits and `_`.
pub fn is_plain(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

/// A name for a message or a place: none that a language keeps or a written file uses.
pub fn is_name(name: &str) -> bool {
    let is_kept = [&RUST_KEEPS[..], &TYPESCRIPT_KEEPS, &FILES_USE]
        .iter()
        .any(|words| words.contains(&name));
    is_plain(name) && !is_kept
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
    if let Ok(forms) = &forms {
        let mut types = BTreeMap::new();
        for part in forms.iter().flatten() {
            if let Part::Place(name, of) = part {
                let first = *types.entry(name).or_insert(of);
                assert!(first == of, "{at}: `{name}` is a `{first}` and a `{of}`");
            }
        }
    }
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

**File: `crates/bigjson-text-tools/tests/support/source.rs`**

````rust
//! Reads Rust and TypeScript far enough to find the strings in it.

/// The strings of a file outside of comments, each with its line from 1. A place in it is
/// `{}`. Left out: what follows one of `skipped` up to its closing bracket, the tests at
/// the end of a Rust file, imports, and a line with the comment `not a text: <reason>`.
pub fn strings(code: &str, is_rust: bool, skipped: &[&str]) -> Vec<(usize, String)> {
    let code = without_tests(code, is_rust);
    let mut reader = Reader {
        code,
        at: 0,
        is_rust,
        skipped,
        found: Vec::new(),
        before: ' ',
    };
    reader.read(None, false);
    let lines: Vec<&str> = code.lines().collect();
    let starts: Vec<usize> = code.match_indices('\n').map(|(at, _)| at).collect();
    let line_of = |at: usize| starts.partition_point(|start| *start < at);
    let is_free = |line: usize| {
        let here = lines.get(line).copied().unwrap_or_default();
        let above = line.checked_sub(1).and_then(|above| lines.get(above));
        let is_noted = |text: &str| {
            text.split_once("// not a text: ")
                .is_some_and(|(_, why)| !why.trim().is_empty())
        };
        let is_import = !is_rust && (here.starts_with("import ") || here.starts_with("} from "));
        is_import
            || is_noted(here)
            || above.is_some_and(|above| above.trim_start().starts_with("//") && is_noted(above))
    };
    let found = reader.found.into_iter();
    let found = found.map(|(at, text)| (line_of(at), text));
    found
        .filter(|(line, _)| !is_free(*line))
        .map(|(line, text)| (line + 1, text))
        .collect()
}

/// The tests of a module stand at its end: `mod tests {`. A `mod tests;` ends nothing.
pub fn without_tests(code: &str, is_rust: bool) -> &str {
    let mut from = 0;
    while let Some(at) = code[from..].find("\n#[cfg(test)]\n").filter(|_| is_rust) {
        let at = from + at;
        let next = code[at + 1..].lines().nth(1).unwrap_or_default();
        if next.contains("mod ") && next.ends_with('{') {
            return &code[..at];
        }
        from = at + 1;
    }
    code
}

/// A string right behind one of these holds names, and no words.
const NAMES: [&str; 5] = [".on(", "class: ", "cls: ", "className = ", "h("];

struct Reader<'a> {
    code: &'a str,
    at: usize,
    is_rust: bool,
    skipped: &'a [&'a str],
    found: Vec<(usize, String)>,
    /// The last sign that is no white space: before a `/`, it tells a pattern from a
    /// division.
    before: char,
}

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.code[self.at..]
    }

    /// Reads up to the closing bracket `until`, or to the end.
    fn read(&mut self, until: Option<char>, is_skipped: bool) {
        let mut depth = 0_usize;
        while let Some(sign) = self.rest().chars().next() {
            if self.rest().starts_with("//") {
                self.at += self.rest().find('\n').unwrap_or(self.rest().len());
                continue;
            }
            if self.rest().starts_with("/*") {
                self.at += self
                    .rest()
                    .find("*/")
                    .map_or(self.rest().len(), |end| end + 2);
                continue;
            }
            let may_skip = matches!(sign, '#' | '.' | 'a'..='z');
            if may_skip && let Some(word) = self.skipped.iter().find(|word| self.starts_word(word))
            {
                self.at += word.len();
                let close = if word.ends_with('[') { ']' } else { ')' };
                self.read(Some(close), true);
                self.before = ')';
                continue;
            }
            if !self.is_rust
                && let Some(word) = NAMES.iter().find(|word| self.starts_word(word))
            {
                // The topics of `.on(`, or the names of classes, but not what follows.
                self.at += word.len();
                if word.ends_with('(') && until == Some(')') {
                    depth += 1;
                }
                let first = self.rest().chars().next().unwrap_or(' ');
                self.string(first, true);
                self.before = '"';
                continue;
            }
            if self.string(sign, is_skipped) {
                self.before = '"';
                continue;
            }
            self.at += sign.len_utf8();
            if let Some(close) = until {
                let open = match close {
                    ')' => '(',
                    ']' => '[',
                    _ => '{',
                };
                if sign == open {
                    depth += 1;
                } else if sign == close {
                    if depth == 0 {
                        return;
                    }
                    depth -= 1;
                }
            }
            if !sign.is_whitespace() {
                self.before = sign;
            }
        }
    }

    fn starts_word(&self, word: &str) -> bool {
        let is_part = |c: char| c.is_alphanumeric() || c == '_';
        self.rest().starts_with(word)
            && (!word.starts_with(is_part) || !self.code[..self.at].ends_with(is_part))
    }

    /// Reads a string, a character or a pattern, if one begins here.
    fn string(&mut self, sign: char, is_skipped: bool) -> bool {
        let start = self.at;
        let text = match sign {
            '"' => self.quoted('"'),
            '\'' if self.is_rust => {
                let inside = &self.rest()[1..];
                let length = if inside.starts_with('\\') {
                    inside[2..].find('\'').map(|end| end + 2)
                } else {
                    let first = inside.chars().next().map_or(0, char::len_utf8);
                    inside[first..].starts_with('\'').then_some(first)
                };
                // Without the second quote it is a lifetime.
                self.at += length.map_or(1, |length| length + 2);
                return true;
            }
            '\'' => self.quoted('\''),
            '`' if !self.is_rust => self.template(is_skipped),
            'r' if self.is_rust && (self.starts_word("r\"") || self.starts_word("r#")) => {
                let hashes = self.rest()[1..]
                    .bytes()
                    .take_while(|byte| *byte == b'#')
                    .count();
                if self.rest().as_bytes().get(1 + hashes) != Some(&b'"') {
                    return false;
                }
                let end = format!("\"{}", "#".repeat(hashes));
                let inside = &self.rest()[2 + hashes..];
                let length = inside.find(&end).unwrap_or(inside.len());
                let text = inside[..length].to_owned();
                self.at += 2 + hashes + length + end.len().min(inside.len() - length);
                text
            }
            '/' if !self.is_rust && "(,=:[!&|?{};>+".contains(self.before) => {
                let mut is_class = false;
                let mut is_escaped = false;
                self.at += 1;
                while let Some(sign) = self.rest().chars().next().filter(|sign| *sign != '\n') {
                    self.at += sign.len_utf8();
                    match sign {
                        _ if is_escaped => is_escaped = false,
                        '\\' => is_escaped = true,
                        '[' => is_class = true,
                        ']' => is_class = false,
                        '/' if !is_class => break,
                        _ => {}
                    }
                }
                return true;
            }
            _ => return false,
        };
        if !is_skipped {
            let text = if self.is_rust { places(&text) } else { text };
            self.found.push((start, text));
        }
        true
    }

    fn quoted(&mut self, quote: char) -> String {
        let mut text = String::new();
        self.at += 1;
        while let Some(sign) = self.rest().chars().next() {
            self.at += sign.len_utf8();
            if sign == quote {
                break;
            }
            if sign == '\\' {
                let next = self.rest().chars().next().unwrap_or(' ');
                self.at += next.len_utf8();
                text.push(if next.is_alphanumeric() || next == '\n' {
                    ' '
                } else {
                    next
                });
            } else {
                text.push(sign);
            }
        }
        text
    }

    fn template(&mut self, is_skipped: bool) -> String {
        let mut text = String::new();
        self.at += 1;
        while let Some(sign) = self.rest().chars().next() {
            if self.rest().starts_with("${") {
                self.at += 2;
                self.read(Some('}'), is_skipped);
                text.push_str("{}");
                continue;
            }
            self.at += sign.len_utf8();
            match sign {
                '`' => break,
                '\\' => {
                    let next = self.rest().chars().next().unwrap_or(' ');
                    self.at += next.len_utf8();
                    text.push(' ');
                }
                _ => text.push(sign),
            }
        }
        text
    }
}

/// The places of a format string as `{}`.
fn places(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((words, inside)) = rest.split_once('{') {
        out.push_str(words);
        out.push_str("{}");
        rest = inside.split_once('}').map_or("", |(_, after)| after);
    }
    out + rest
}

/// Whether it reads like words for a person: two words with a blank between them, or a
/// word beside a place, or a word with a blank at its border: a piece of a sentence.
pub fn is_prose(text: &str) -> bool {
    let words: Vec<&str> = text.split(' ').collect();
    let is_word = |word: &str| {
        let word = word.trim_matches(|c: char| "\"'`“”().,:;?!…·".contains(c));
        word.len() > 1
            && word
                .chars()
                .all(|c| c.is_alphabetic() || c == '\'' || c == '-')
    };
    let is_piece = text != text.trim() && words.iter().any(|word| is_word(word));
    is_piece
        || words.windows(2).any(|pair| {
            let is_place = |word: &str| word.contains("{}");
            (is_word(pair[0]) && (is_word(pair[1]) || is_place(pair[1])))
                || (is_place(pair[0]) && is_word(pair[1]))
        })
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

/// The place that decides between `one` and `other`: the first that is a whole number.
fn chooser(message: &Message, places: &[(String, String)]) -> String {
    let others = [
        "data", "system", "apart", "text", "percent", "percent0", "percent2",
    ];
    let found = places.iter().find(|(_, of)| !others.contains(&of.as_str()));
    let found = found.unwrap_or_else(|| panic!("{}: two forms and no whole number", message.id()));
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

/// The area `launcher` is for the npm launcher alone, which has no build step and no
/// dependency: a file beside it that Node reads as it is.
fn javascript(messages: &[&Message]) -> String {
    let mut out = format!("{NOTE}\n\"use strict\";\n");
    for message in messages {
        let mut shown = BTreeMap::new();
        let mut arguments = Vec::new();
        for (name, of) in message.places() {
            let is_words = ["data", "system"].contains(&of.as_str());
            assert!(is_words, "{}: only words can stand here", message.id());
            arguments.push(camel(&name));
            shown.insert(name.clone(), camel(&name));
        }
        let form = typescript_form(&message.forms[0], &shown);
        let form = form.trim_start_matches("made(").trim_end_matches(')');
        let (name, arguments) = (camel(&message.name), arguments.join(", "));
        let _ = write!(out, "\n// {}: {}\n", message.kind, comment(message));
        let _ = writeln!(out, "exports.{name} = ({arguments}) => {form};");
    }
    out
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
        if *area == "launcher" {
            let path = repository().join("npm/launcher/bin/texts.js");
            files.insert(path, javascript(messages));
            continue;
        }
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
//! Where words for a user stand outside of the catalogue.
//!
//! `not-moved.txt` names the files whose texts have not moved yet, each with a number: the
//! uses of an old door and the strings that read like words. The number only goes down.
//! Any other file has none of them.

#[path = "support/source.rs"]
mod source;
mod support;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;
use source::{is_prose, strings, without_tests};
use support::{read, repository, root};

/// Where to look, and what an old door, or a way round the strict ones, looks like there.
const DOORS: [(&str, &str); 3] = [
    (
        "crates/bigjson/src",
        r#"\bFailure::new\(|\bFailure \{ |\bcomplain\(|\bio::std(?:err|out)\(|\be?print(?:ln)?!\(|\banyhow::(?:bail|anyhow|ensure)!|\bText::data\(\s*(?:&?"|&?format!)|\bhelp = "|#\[error\(\s*"[^"]*[A-Za-z]{2}[^"{}]*""#,
    ),
    (
        "crates/bigjson-core/src",
        r#"#\[error\(\s*"[^"]*[A-Za-z]{2}[^"{}]*"|\bText::data\(\s*(?:&?"|&?format!)"#,
    ),
    (
        "web/src",
        r"(?x)
        import\ \{[^}]*\b(?:h|toast|openMenu|openDialog|openPopover)\b[^}]*\}\ from\ '\.\.?/(?:dom|layers)\.ts'
        | \.(?:textContent|innerText|innerHTML|outerHTML|title|placeholder|alt|aria[A-Z]\w+)\ \+?=\x20
        | \bsetAttribute\(\s*'(?:title|placeholder|alt|aria-(?:label|description|valuetext|roledescription))'
        | \b(?:insertAdjacent(?:Text|HTML)|createTextNode|setCustomValidity|alert|confirm|prompt)\(
        | \.(?:append|prepend|replaceChildren|before|after)\((?:[^()]*,\s)?['`]
        | \b(?:data|told|tell|say)\(\s*['`]
        | \b(?:title|label|hint|placeholder|'aria-label')\s*:\s*['`]
        | \bas\ (?:Text|never|any)\b | \bmade\(
        | \bnew\ (?:Refusal|QueryError|RequestError)\(\s*(?:'\w+',\s*)?['`]",
    ),
];

/// They make the doors, so the patterns of `DOORS` fit them. Their words are counted.
const MAKERS: [&str; 5] = [
    "web/src/doors.ts",
    "web/src/text.ts",
    "web/src/dom.ts",
    "web/src/layers.ts",
    "crates/bigjson/src/failure.rs",
];

/// Made records and names, which the demo shows as the files of the user.
const SAMPLES: &str = "web/src/demo/data.ts";

/// What a developer reads, and no user: log lines have a check of their own.
const DEVELOPER: [&str; 22] = [
    "#[expect(",
    "#[allow(",
    "#![allow(",
    "#[cfg(",
    "#[serde(",
    "#[ts(",
    "warn!(",
    "info!(",
    "debug!(",
    "error!(",
    "trace!(",
    "panic!(",
    "unreachable!(",
    "assert!(",
    "assert_eq!(",
    "debug_assert!(",
    "debug_assert_eq!(",
    ".expect(",
    ".expect_err(",
    "console.error(",
    "new Error(",
    "matches!(",
];

fn is_code(name: &str) -> bool {
    let is_ours = name.ends_with(".rs") || name.ends_with(".ts");
    let is_test = [
        "tests.rs",
        "testing.rs",
        "test_support.rs",
        "test_sources.rs",
    ];
    is_ours && !is_test.iter().any(|end| name.ends_with(end))
}

/// Each use of an old door and each string of words, with its place.
fn outside(find: &Regex, name: &str, code: &str) -> Vec<String> {
    let is_rust = name.ends_with(".rs");
    let code = without_tests(code, is_rust);
    let mut found = Vec::new();
    let line = |at: usize| code[..at].matches('\n').count() + 1;
    if !MAKERS.contains(&name) {
        for one in find.find_iter(code) {
            let words = one
                .as_str()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            found.push(format!("{name}:{}: the door {words}", line(one.start())));
        }
    }
    let words = strings(code, is_rust, &DEVELOPER).into_iter();
    let words = words.filter(|(_, text)| is_prose(text));
    found.extend(words.map(|(line, text)| format!("{name}:{line}: the words {text:?}")));
    if is_rust && code.contains("clap::") {
        // Clap shows the comments of its fields and values.
        let help = Regex::new(r"(?m)^ +/// .*$").expect("a pattern");
        found.extend(
            help.find_iter(code)
                .map(|one| format!("{name}:{}: help in a comment", line(one.start()))),
        );
    }
    found
}

/// Files that only tests use: `#[cfg(test)] mod name;`.
fn only_tests(folder: &Path, code: &str, stem: &str) -> Vec<PathBuf> {
    let declared =
        Regex::new(r"#\[cfg\(test\)\]\s*(?:pub(?:\(\w+\))? )?mod (\w+);").expect("a pattern");
    let names = declared
        .captures_iter(code)
        .map(|one| format!("{}.rs", &one[1]));
    names
        .flat_map(|name| [folder.join(&name), folder.join(stem).join(name)])
        .collect()
}

fn walk(
    find: &Regex,
    folder: &Path,
    tests: &mut Vec<PathBuf>,
    found: &mut BTreeMap<String, Vec<String>>,
) {
    let mut paths: Vec<PathBuf> = fs::read_dir(folder)
        .expect("a folder")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    // The files before the folders: a file says which of the modules below it are tests.
    paths.sort_by_key(|path| path.is_dir());
    let codes: Vec<(PathBuf, String)> = paths
        .iter()
        .filter(|path| path.is_file())
        .map(|path| (path.clone(), read(path)))
        .collect();
    for (path, code) in &codes {
        let stem = path.file_stem().expect("a name").to_string_lossy();
        tests.extend(only_tests(folder, code, &stem));
    }
    for (path, code) in codes {
        let name = name_of(&path);
        if is_code(&name) && name != SAMPLES && !tests.contains(&path) {
            let outside = outside(find, &name, &code);
            if !outside.is_empty() {
                found.insert(name, outside);
            }
        }
    }
    for path in paths.iter().filter(|path| path.is_dir()) {
        let name = name_of(path);
        if !["/tests", "/texts", "/protocol"]
            .iter()
            .any(|end| name.ends_with(end))
        {
            walk(find, path, tests, found);
        }
    }
}

fn name_of(path: &Path) -> String {
    let name = path
        .strip_prefix(repository())
        .expect("inside")
        .to_string_lossy();
    name.replace('\\', "/")
}

fn now() -> BTreeMap<String, Vec<String>> {
    let mut found = BTreeMap::new();
    for (folder, find) in DOORS {
        let find = Regex::new(find).expect("a pattern");
        walk(
            &find,
            &repository().join(folder),
            &mut Vec::new(),
            &mut found,
        );
    }
    found
}

fn listed() -> BTreeMap<String, usize> {
    let text = read(&root().join("not-moved.txt"));
    let lines = text.lines().map(|line| {
        let (uses, name) = line.split_once(' ').expect("a number and a file");
        (name.to_owned(), uses.parse().expect("a number"))
    });
    lines.collect()
}

#[test]
fn no_words_stand_outside_of_the_catalogue() {
    let (now, listed) = (now(), listed());
    let mut wrong = String::new();
    for (name, uses) in &now {
        match listed.get(name) {
            None => {
                let _ = writeln!(wrong, "{}", uses.join("\n"));
            }
            Some(known) if uses.len() > *known => {
                let _ = writeln!(wrong, "{name}: {} uses, {known} are allowed", uses.len());
            }
            Some(_) => {}
        }
    }
    assert!(
        wrong.is_empty(),
        "{wrong}Put the text into crates/bigjson-text/texts/ and use a strict door. For words \
         that no user reads, write `// not a text: <reason>` on the line or above it."
    );
    for (name, known) in &listed {
        let uses = now.get(name).map_or(0, Vec::len);
        if uses < *known {
            println!("{name}: {uses} uses, {known} are listed. Its mover will correct the list.");
        }
    }
}

#[test]
fn words_are_told_from_code() {
    let rust = r##"
        // "a comment here"
        fn a<'a>(x: &'a str) { let q = '"'; b("two words"); warn!("a log {} line", 1); }
        #[expect(dead_code, reason = "not for users")]
        const C: &str = r#"{"a": "raw words"}"#; f("{0} is wrong"); f("code_only"); f("{a}/{b}");
        f("free of it"); // not a text: a test
        // not a text:
        f("no reason given");
        #[cfg(test)]"##;
    let words = |text, is_rust| -> Vec<String> {
        let all = strings(text, is_rust, &DEVELOPER).into_iter();
        all.map(|(_, text)| text)
            .filter(|text| is_prose(text))
            .collect()
    };
    let found = words(rust, true);
    assert_eq!(
        found,
        ["two words", "{}", "{} is wrong", "no reason given"]
            .map(str::to_owned)
            .into_iter()
            .filter(|text| text != "{}")
            .collect::<Vec<_>>()
    );
    let page = "import { a } from './two words.ts';\nconst r = x / 2 + /[\"'] a b/.exec('one two');\n\
                f(`${n === 1 ? 'was it' : g} records`, 'btn primary', \"a-b\"); throw new Error('no user here');";
    let found = words(page, false);
    assert_eq!(found, ["one two", "was it", "{} records", "btn primary"]);
    let page = "s.on('changes files', () => tell(name + ' saved')); f({ class: 'btn primary', label: 'Two words' });";
    assert_eq!(words(page, false), [" saved", "Two words"]);
}

/// Writes the numbers of now, and never a higher one or a new file.
#[test]
#[ignore = "writes a file: run it with `cargo not-moved`"]
fn write_the_files_that_have_not_moved() {
    let path = root().join("not-moved.txt");
    let now = now();
    let known = |name: &String| now.get(name).map_or(0, Vec::len);
    let listed = if path.exists() {
        listed()
    } else {
        now.keys().map(|name| (name.clone(), known(name))).collect()
    };
    let mut out = String::new();
    for (name, uses) in listed {
        let uses = uses.min(known(&name));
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
type Seen =
  | 'title'
  | 'placeholder'
  | 'alt'
  | 'aria-label'
  | 'aria-description'
  | 'aria-valuetext'
  | 'aria-roledescription'
  | 'value'
  | 'ariaDescription';
/** What would put words into an element past its children, or HTML. */
type Never = 'textContent' | 'innerText' | 'innerHTML' | 'outerHTML' | 'ariaLabel';
type Props = { [name in Seen]?: Text | null | undefined } & { [name in Never]?: never } & {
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
    // @ts-expect-error the same by another name
    h('p', { innerText: 'Hello' });
    // @ts-expect-error a label as a property
    h('p', { ariaLabel: 'Hello' });
    // @ts-expect-error a description
    h('p', { 'aria-description': 'Hello' });
    // @ts-expect-error what stands in a field
    h('input', { value: 'Hello' });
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
"discard" = { kind = "action", meaning = "To take back all pending changes. What happens to them is \"lost\"", not = "drop, throw away" }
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

# Words of the column `not` that no rule can hold, because they are right in other places.
# A reviewer looks for them. A word that is itself a term needs no line here.
[reviewer]
"single document" = "nobody writes it; both words are plain"
"bulk edit" = "right for the button, which is an action"
"reset" = "right in `Reset to inferred`"
"array" = "the name of a type"
"draft" = "right in `Draft 2020-12`"
"address" = "right for the network address of --host"
"content" = "right for what is in a file"
"string" = "the name of a type in both languages, and of a value that a schema expects"
"others" = "a plain word"
"expression" = "right in `regular expression`"
"result" = "right for what a filter gives as a whole"
"level" = "right for how deep a value stands"
"dropped" = "right for a file that was dropped on the page"
"failed" = "right for work that did not end well"
"position" = "right for the number of an item in an array"
"cache" = "right in `index cache`"
"cache alone" = "the same"
"recent" = "right in the title `Recent filters`"
"URL" = "right for a reference in a schema, and as the name of a format"
"preference" = "right in the demo alone"
"flag" = "right for a flag of a regular expression"
"switch" = "right for the change to another session"
"maximum" = "right for the largest value of a field"
"create" = "right for the button of a new session"
"write" = "right for a new file, and for what an export writes"
"kept" = "right for what bigjson keeps"
"valid" = "right for JSON"
"matches" = "the unit of a filter"
"passes" = "right in the explanation of `any` and `all`"
"message" = "right for what the page sends to the program"
"error" = "the name of a value in the examples"
"unknown" = "right for a name that a language does not know"
"exit" = "right for the end of a command in --help"
"empty" = "right for what has nothing in it"
"run" = "right for a program and for work that goes on"
"open" = "right for a file, a session and a list"
"open on its own" = "one text of today has it, and it will change"
"search" = "right for looking for the next match"
"storage" = "the title of the dialog"
"project" = "right for the folder around a folder of sessions"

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

[[rule]]
id = "cache-folder"
find = '''\bcache folder\b'''
say = "index cache"

[[rule]]
id = "empty-it"
find = '''\bempt(?:y|ied|ies) (?:the|your|its|all)\b|\bcannot be emptied\b'''
say = "clear"

[[rule]]
id = "field-index"
find = '''\bfield index(?:es)?\b'''
say = "index on a field"

[[rule]]
id = "quit"
find = '''\bquit\b'''
say = "stop work, end bigjson"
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
    /// Each term with the words not to use for it.
    pub not: Vec<(String, String)>,
    /// Every term, one by one.
    pub terms: BTreeSet<String>,
    /// Those that only a reviewer can hold.
    pub reviewer: BTreeSet<String>,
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
        let terms = file["terms"].as_table().expect("a table").iter();
        let not = terms.flat_map(|(term, of)| {
            let words = of["not"].as_str().expect("a text").split(',');
            let words = words.map(|one| one.split('(').next().unwrap_or_default().trim());
            let words = words.filter(|one| !one.is_empty());
            words.map(move |one| (term.clone(), one.to_owned()))
        });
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
        let code = r#"#/\S*|"[^"]*"|`[^`]*`|--?[a-z][\w-]*|\$\w*|\S*[\w)][./=_(\[]\w\S*|\S*\d\S*"#;
        Self {
            not: not.collect(),
            terms: file["terms"]
                .as_table()
                .expect("a table")
                .keys()
                .flat_map(|terms| terms.split(", "))
                .map(|term| term.split(" (").next().unwrap_or_default().to_owned())
                .collect(),
            reviewer: file["reviewer"]
                .as_table()
                .expect("a table")
                .keys()
                .cloned()
                .collect(),
            rules: rules.collect(),
            known,
            word,
            code: Regex::new(code).expect("a pattern"),
        }
    }

    /// The forbidden words of a text, each with what to say in its place.
    pub fn forbidden(&self, area: &str, kind: &str, text: &str) -> Vec<String> {
        let text = &self.code.replace_all(text, " ¤ ");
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
    let border = Regex::new(r"[.?] (?:[A-Z…]|bigjson)").expect("a pattern");
    for form in bare(message) {
        let text = form.trim();
        let ends = |sign| text.ends_with(sign);
        let sentences = border.find_iter(text).count() + 1;
        let is_small = text.starts_with(char::is_lowercase) && !text.starts_with("bigjson");
        if message.kind == "reason" || message.kind == "part" {
            if text.starts_with(char::is_uppercase) || ends('.') {
                wrong.push("a reason or a part begins small and has no full stop");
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

use std::collections::{BTreeMap, BTreeSet};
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

/// The list only holds what it has to: an id of the catalogue that breaks a rule.
#[test]
fn an_old_text_is_a_text() {
    let words = Words::load();
    let messages = catalogue().messages;
    let breaks_a_rule = |id: &String| {
        let message = messages.iter().find(|message| message.id() == *id);
        message.is_some_and(|message| {
            !style(message).is_empty()
                || bare(message).iter().any(|form| {
                    !words
                        .forbidden(&message.area, &message.kind, form)
                        .is_empty()
                        || !words.unknown(form).is_empty()
                })
        })
    };
    let wrong: Vec<String> = old().into_iter().filter(|id| !breaks_a_rule(id)).collect();
    assert!(wrong.is_empty(), "take these out of old.txt: {wrong:?}");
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
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for line in wrong {
        *counts.entry(line).or_default() += 1;
    }
    let known = read(&root().join("old-elsewhere.txt"));
    let known: BTreeMap<&str, usize> = known
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(count, what)| (what, count.parse().expect("a number")))
        .collect();
    let more: Vec<String> = counts
        .iter()
        .filter(|(what, count)| **count > known.get(what.as_str()).copied().unwrap_or(0))
        .map(|(what, count)| format!("{count} {what}"))
        .collect();
    assert!(more.is_empty(), "{}", more.join("\n"));
}

/// Each word that the dictionary does not want is refused by a rule, is not known, is a
/// term for something else, or stands in the list for reviewers.
#[test]
fn each_word_not_to_use_is_held() {
    let words = Words::load();
    let is_held = |one: &str| {
        !words.forbidden("", "", one).is_empty()
            || !words.unknown(one).is_empty()
            || words.terms.contains(one)
            || words.reviewer.contains(one)
    };
    let free: Vec<&(String, String)> = words.not.iter().filter(|(_, one)| !is_held(one)).collect();
    assert!(free.is_empty(), "nothing holds these: {free:?}");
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

`TEXT/plain.txt` has 637 words, sorted, each on a line of its own, below one line that begins with `#`. Here they stand in rows to save space, so split them at the blanks. They are the words that the texts of today, the approved wordings and the exact texts of phases 3 to 5 use and that are neither in the dictionary nor forbidden:

```text
about above absent accept access actions actual add added adding addr address affected after ago all allow
allowed allows alone already also alt an and another answer answered any anyone anyway anywhere appear applied
applying are around arr array arrays arrives arriving asks at away b back backquotes backspace bar be because
been before begin begins behind being below between bigjson billion bind bool both brackets browser browsers
build building built but by byte bytes c calculate came can cannot card case cells changed changes character
characters checked choose clearing clears click closing colors columns combine come coming command commas
compare comparisons complete completion completions connected connecting connection contains content context
control copied copies copying could count counted counting counts create csv ctrl current damaged date dates
day days deep deeply defaults deleted deletes demo dialog did differ dir disconnected do done dots double down
downloaded downloads draft drafts dropped duplicated during each edited editing either else elsewhere email
emptied empties empty encrypted end ending ends endswith enough enter equals error esc escape every everything
example excel existence exists exit expected exported exporting exports expressions failed false far fast
fault few fewer fields files filtered filtering filters find first fixed flag flatmap fn focus folders
followed follows for formats formulas found free freed from full fully function further g gb general give
given gives go goes gone got greater group had half handler has have here hidden hide higher holds home hour
hours how http hyphen i icontains if ignores indexed indexes indexing info input inside install instead int
into is it items its itself joined jsonl just kb keep keeps kept keyboard keys kinds known knows kubectl
language large larger last leads least leaves length less lets level levels like lines links linux listed
lists lives locating lock locked locks log logs long look looking looks lose lost lower m macos made make
makes manifest many map mark marked matching maximum may mb mean meanwhile median memory menu message method
mib minimum minus minute minutes missing mix mode moment more most move msg much multiple must my n name names
ndjson need needs neither nested network never newer next none nor nothing now npx null nulls num number
numbers o obj of offered offset old older omit once one ones only op opened opening opens operator opposite
optional or orders other others otherwise outliers outputs outside own parent part partly pass passes paste
paths per percentage pgdn pgup pipe places plain port position possible preference present press previous
price printed problem problems program project put qty queries quote quotes r random raw reach read readable
reading reads ready real reasons recent records reduce references refused relative remember remembers removed
rename renamed reopen replaced report request requests required reset restored result reveal review room run
running s same saved saving say schemas screen search searching secret see seen server service sessions set
sets settings several shift shortcuts shorter shown shows sidebar simpler since single size slower small so
some somebody something soon space spaces spreadsheet spreadsheets stand standard stands starred start started
starts startswith state statements status stay stays steps still stopped stopping stops str string strings
subfolders subtract such suggestions supplied supported sure switch syntax system t table tabs tags take taken
takes tb tells terminal test texts than that their them theme then there these they this those three through
time to today together toggle too took top treat tried ts tsv twice two typeof types unchanged unexpected
unknown unless until up upper url urls use used uuid val valid values version very wait waiting want wanted
warning was way web week weeks went were what when where whether which while who whole will windows with
without word work works would wrap write writes writing written wrong wrote x yesterday yet you your yours
zero
```

`TEXT/old.txt` has the ids of moved texts that break a rule, sorted, one on a line. After l1 these are:

```text
banners.changed
banners.file_empty
banners.list_empty
banners.object_empty
banners.records_added
banners.records_added_unknown
banners.start_with_session
banners.stopped
files.no_permission
files.stopped
terminal.nothing_piped
```

`TEXT/old-elsewhere.txt` has the hits in the README and in log lines, as the test prints them, each with its number, so that one more is seen:

```text
1 README.md: `Licence`: say American spelling (british)
1 README.md: `broken line`: say broken record (line-for-record)
2 README.md: `condition`: say filter (condition)
3 README.md: `conditions`: say filter (condition)
1 README.md: `field indexes`: say index on a field (field-index)
1 README.md: `go on`: say continue (go-on)
1 README.md: `skips`: say leave out, stop (skip)
1 README.md: `stored`: say save (store)
1 README.md: `takes it out`: say remove (take-out)
2 README.md: `tree`: say stages (chain)
1 content.rs: `Dropped its`: say discard (drop-changes)
1 download.rs: `could not`: say cannot (could-not)
```

---

## Package l0: Words of phases 3 to 5

**Goal:** the plans of phases 3, 4 and 5 and the parts of the UI reference that they build have the words of the dictionary, before a package copies them. **A docs pull request of its own, now.**

**Read first:** "The texts from now on", rules 5 and 6; the research, sections 4 and 5.

**The lines** (at `81fe4fa`; look for the words, not for the number):

| File | Line | Today | New |
|---|---|---|---|
| plan of phase 3 | 266, 1129, 5628 | `There is a member with this name already` | `This object has this key already` |
| | 1128, comment | "has a member with this name" | "has this key" |
| | 1138 | `A new member needs a name. Edit the record around it.` | `A new value in an object needs a key. Edit the record around it.` |
| | 316 | `Press Ctrl+C again to quit without saving them` | `Press Ctrl+C again to end bigjson without saving them` |
| | 2690 to 2692 | `… Drop them and switch?` | `… Discard them and switch?` |
| | 5426 | `Drop changes and reload` | `Discard changes and reload` |
| | 4236 | the button `Review` | `Changes`. The id `pending-review` stays |
| | 5222 | `A bulk change deletes this record. Revert it in Review` | `A bulk change deletes this record. Revert it in Changes` |
| plan of phase 4 | 355 | `fewer than N members`, `more than N members` | `fewer than N keys`, `more than N keys` |
| | 1938 | the buttons `Violations`, `Matches` | `Does not fit`, `Fits`. The ids `show-violations`, `show-matches` stay |
| | 1461, 2789, comments and tests | `Violations`, `Matches` as names of the buttons | the same new names |
| | 2772 | `N with violations · P%`, `N match · P%` | `1 record does not fit · P%` / `N records do not fit · P%`, `1 record fits · P%` / `N records fit · P%` |
| | 2773 | `N with violations · P% · counted in S s`, `N too large to test` | `N records do not fit · P% · counted in S s`, `N untested` |
| | 39, 214 | "too large to test" as what the status bar says | "untested" |
| | 214 | "is under neither Violations nor Matches" | "is under neither `Does not fit` nor `Fits`" |
| | 2854 | `No record breaks the schema` | `Every record fits the schema` |
| | 2859 | `Records that break the schema` | `Records that do not fit the schema` |
| | 3019, 3062, 3083 | quotes from the spec and proposals for it | stay; the new words stand in "Points about the spec" below |
| plan of phase 5 | 298, 1020 | `Record 41, closed, 14 keys`, `Record 41, open, 14 keys` | `Record 41, folded, 14 keys`, `Record 41, unfolded, 14 keys` |
| UI reference, 4, 6, 9, 11 | 314, 790 | `No record breaks the schema` | `Every record fits the schema` |
| | 470, 800 | `Violations` / `Matches`, the buttons | `Does not fit` / `Fits` |
| | 472, 707, 800 | `with violations` | as in the plan of phase 4 |
| | 504, 507, 800 | the tab `Violations` of the drawer; in 800 the word stands once, for the button and the tab | `Does not fit` |
| UI reference, 7, 11 | 590, 796 | the button `Review` | `Changes` |
| | 567, 806 | `… Revert it in Review` | `… Revert it in Changes` |
| | 598, 796 | `This drops N pending change(s) to FILE.` | `This discards N pending changes to FILE.`, with both forms |

**Stays:** `Its N pending change(s) will be lost` (UI reference 660, 802; plan of phase 3): "lost" is allowed. "Member" in the prose of the UI reference, which tells about JSON.

The words of the protocol (`"violations"`, `"matches"`, `violations`) and the names in the code (`Violations`, `Wanted::Matches`) stay: codes keep their names.

**Also:** the pages "Before l1" and "After l1" of this plan are named in "Rules for every package" of the three plans, with one line and a link.

**Must not:** change a rule, a test, a seam or a number of a plan. If a new word makes a test name wrong, the test keeps its name.

**Done when** `git diff --word-diff` shows words of the table and nothing else, and these find nothing, in the three plans of phases 3, 4 and 5 and in the UI reference alone:

- `git grep -nE "Drop them|Drop changes|member with this name|new member needs|again to quit|This drops|No record breaks|Records that break|Revert it in Review" -- <the four files>`
- `git grep -nE '`Review`|in Review|>Review<|`Violations`|\*\*Violations tab' -- <the plan of phase 3> <the UI reference>`
- `git grep -n "with violations" -- <the plan of phase 4> <the UI reference>`, but for the lines that quote the spec.

**Model:** Opus. **Needs:** nothing. **Branch:** `claude/lang-l0-words`. Commit: `docs: use the words of the dictionary in phases 3 to 5`.

---

## Package l1: The catalogue

**Goal:** the catalogue, its generator, the type `Text`, the strict doors and the test for words outside of the catalogue are on `main`, with the texts of `banner.ts`, `browse/access.rs`, `JsonFault`, `Error` and three of the terminal in it. No user sees a difference.

**Read first:** "What was tried"; "Seams"; `crates/bigjson/tests/protocol_typescript.rs`; `web/src/{dom,layers,format}.ts`; `crates/bigjson/src/failure.rs`.

**Files:** those of the map.

**Interfaces.** Consumes: nothing. Produces, for everybody: `bigjson_text::{Text, format, <area>}`; `Failure::said`, `say_problem`; `web/src/text.ts` (`Text`, `data`, `told`), `web/src/doors.ts`, `web/src/texts/<area>.ts`; `cargo texts`, `cargo not-moved`; `moved.mjs`; the models `JsonFault::text` and `Error::text`.

**Steps**

- [ ] The task list.

*Task 1: the crates and the generator.* Write the files of task 1 with the tool, apply the patch, run `cargo texts`.

| Test | Input | Result |
|---|---|---|
| `the_written_texts_are_up_to_date` (there) | the catalogue; a word changed in a TOML file; a file in `src/areas/` that no area has | passes; fails and names the file, twice |
| `every_code_is_one_of_the_protocol` (there) | a `code` that does not exist; a `code` on a `hint` | fails with the id |
| `parts_are_read` (new, in `texts.rs`) | `a {x} b`, `{x:bytes}`, `{{x}}`, `{`, `{A}`, `{x:}`, the empty text | words and places; a brace; an error that says what to write |
| `kept_words_are_no_names` (new) | `delete`, `use`, `switch`, `function`, `made`, `plural`, `a_b`, `A`, `1a` | only `a_b` is a name |
| `a_unit_can_have_a_kept_name` (new) | `{n:match}` with 1 and 62 | `1 match`, `62 matches` on both sides |
| `a_name_has_one_type` (new) | `{n:record} of {n:plain}` | refused, with both types |
| `the_launcher_gets_a_file_of_its_own` (new) | an area `launcher` with `{system}`; one with `{n:record}` | `npm/launcher/bin/texts.js` alone; refused |
| `an_unseen_character_is_refused` (new) | U+202E, U+2068, a line break in a text | refused; the message names `apart` |
| `a_comment_does_not_end_early` (new) | a text with `*/` | the TypeScript that is written has it as `* /` in the comment and right in the text |
| `two_forms_need_a_whole_number` (new) | `one`, `other` with `{name}` alone; with `{share:percent}` alone; with `{share:percent}` before `{n:record}` | refused; refused; `n` chooses, and Rust compiles |
| `numbers_are_written_as_in_the_page` (there), `numbers are written as in the program` (there) | `tests/values.json`, 183 values | equal on both sides |

For the new tests, the functions of `support/mod.rs` that `panic!` get an inner one that gives a `Result`.

- [ ] Commits `feat: hold the texts of bigjson in one place`, `feat: write numbers in Rust as in the page`

*Task 2: the doors.*

| Test | Input | Result |
|---|---|---|
| `a text of the catalogue goes through the doors` (there) | element, tooltip, `say`, `sayAs` | the words |
| `other words do not compile` (there) | fourteen wrong uses, also `innerText`, `ariaLabel`, `aria-description`, `value` | fourteen errors that `@ts-expect-error` expects |
| `words_are_told_from_code` (there) | Rust and TypeScript with comments, lifetimes, characters, raw strings, patterns, templates inside of templates, log macros, attributes, a note with and without a reason; a word with a blank at its border (`tell(name + ' saved')`); the name of an event and of a class (`.on('two words', …)`, `class: 'two words'`) | the strings that read like words, and no other. Only the first argument of `.on(` and the value of `class:` are left out: words in what follows are found |
| `no_words_stand_outside_of_the_catalogue` (there) | the list; a string of words more in a listed file; a new file with each attack below; one use fewer | passes; fails with the numbers; fails and names file, line and what it found; passes with a note |
| `each_known_way_round_is_seen` (new) | page: `data('Hello')`, `told('Hello')`, `as never`, `textContent =` and `+=`, `append('…')`, `setAttribute('title', …)`, `ariaLabel =`, `insertAdjacentText`, `insertAdjacentHTML`, `Object.assign(el, { title: 'Hello' })`, `createTextNode`, `setCustomValidity`, `alert`, `session.tell('Hello')`, `tell(name + ' saved')`, `x.on('drop', () => tell('The file is gone'))`. Rust: `Text::data("Hello")`, `Text::data(format!(…))`, `Failure { … }`, `#[error("{0} is wrong")]`, `writeln!(any, "Hello there")`, `println!`, `help = "Hello"`, `bail!`, a `///` comment of a clap field | each is named |
| `the_list_never_grows` (new) | `write_the_files_that_have_not_moved` with more uses than listed, and with a new file | the old number stays; the file does not come in |
| `a_name_held_apart_is_clean_in_the_terminal` (new, in `program.rs`) | a message with `{name:apart}` through `say_problem` | the name without U+2068, U+2069 and `�` |

- [ ] Commit `feat: give texts doors that take nothing else`

*Task 3: the first move.* `banner.ts`, `browse/access.rs`, `JsonFault`, `Error`, `--port`, the port in use, "Nothing is piped". The tests of these files pass **as they are**.

- [ ] Commit `refactor: take the first texts from the catalogue`

*Task 4: `moved.mjs`* with a test beside it (`node --test`), in a small repository that the test makes: a text that moved; one whose last letter changed; a plural; two messages that were exchanged (the table shows it); a file that moved; an area that is imported under another name (`use bigjson_text::{json as reasons}`, `import * as words from './texts/banners.ts'`): the row has the place; a message that no code uses: the row says `nowhere`, the message is named, and the exit code is 1.

- [ ] Commit `chore: show that a move changes no word`

**Decisions left to the package:** the names of the messages in `banners.toml`.

**Pitfalls**

- `#[rustfmt::skip]` stands at `mod areas;`, or `cargo fmt --check` fails on the generated files. It does not reach the crate from another place.
- `not-moved.txt` is made by `cargo not-moved` when it is not there. Make it after the move of task 3. **It can be out of date on the day of the merge,** because other packages change the same files. So the last step just before l1 is merged: merge `main`, delete `crates/bigjson-text/not-moved.txt`, run `cargo not-moved`, look at `git diff` of the list, commit `chore: count the texts that have not moved`, and run the checks again.
- The page's `h` sets a property when the element has it. `textContent` and `innerHTML` are therefore forbidden in the strict `h`.
- `cargo texts` runs only the ignored test. A generated file is stale in the same run and right in the next.
- `Cargo.lock`: take that of the newest `main` and let cargo add the rest.

**Done when** all checks pass, a full `npm run contract` and the end-to-end tests with Chromium pass, and the report has the output of `moved.mjs` and `not-moved.txt`.

**Model:** Opus. **Needs:** `sa` and `a` of phase 5. **Branch:** `claude/lang-l1-catalogue`.

---

## Package l2: The dictionary

**Goal:** the dictionary, the forbidden words, the plain words and the style guide are in the repository, and a test holds every new text to them.

**Read first:** the research, sections 4, 5 and 10; "Seams", task 2.

**Files:** those of the map.

**After pull request 124:** it changes the README, and the list of hits there is made after it. A change of the README alone starts no run on GitHub, so this list is right only as long as the coordinator runs the test after such a merge.

**Interfaces.** Consumes: `support/mod.rs` of l1. Produces: `words.toml`, `plain.txt`, `old.txt`, and the test that all packages meet.

**Steps**

- [ ] The task list.

*Task 1: the files and the checker.* Write the files of task 2. Then the lists as "Seams" gives them, brought up to the `main` of the day.

| Test | Input | Result |
|---|---|---|
| `every_text_keeps_to_the_dictionary` (there) | the catalogue; a message with "Cancelled"; one with a word that nobody knows | passes; fails with the id, the word and what to say; fails with `is not known` |
| `the_plain_words_are_sorted_and_not_forbidden` (there) | a word twice; "colour" in the list | fails |
| `an_old_text_is_a_text` (there) | an id that is gone; an id of a text that breaks no rule | fails and names it, both times |
| `the_readme_and_the_log_have_no_forbidden_word` (there) | one more "condition" in the README; one more `could not` in a `warn!` | fails with the new number |
| `each_word_not_to_use_is_held` (there) | the column `not`; a word of it put into `plain.txt` with no rule and no reason | passes; fails and names term and word |
| `each_rule_finds_its_word` (new) | one sentence for each of the 29 rules, and one that must pass: `Cancel` as an `action`, "standard input" in `terminal`, "drop a file", "a list of patterns" in `schema` | the rule named; nothing |
| `the_outside_of_a_text` (new) | one sentence with and without a full stop, two sentences, a question without `?`, a `reason` with a capital, `{name} was deleted. bigjson still shows what it had open.`, `{name} exists. Replace it?`, a `part` with a capital | the rule named, or nothing |
| `quoted_words_are_not_ours` (new) | `Use $line, $bytes`, `--from-pipe`, `"matches"`, `a.jsonl`, `#/minLength`, `Use Object.entries(r)` | no unknown and no forbidden word |
| `a_rule_is_not_against_itself` (new) | what `say` of each rule proposes | passes all rules |

- [ ] Commit `feat: hold texts to one dictionary`

*Task 2: the style guide.* `docs/superpowers/specs/2026-12-26-bigjson-style-guide.md`: section 4 of the research with the owner's answers, at most two pages; how a text is born (page "After l1"); where the dictionary is. It names `words.toml` and does not copy it. For each of its rules it says which test holds it, or "a reviewer".

- [ ] Commit `docs: say how a text of bigjson is written`

**Decisions left to the package:** the meaning of a term, where the research has two. **Not left to it:** which words are plain. l2 proposes removals (look at `sidebar`, `toggle`, `outliers`, `p`, `could`) with the texts that use them; the coordinator decides.

**Pitfalls**

- A place is replaced by `…` before a text is read, so that `{kind}` is not the word "kind".
- `[reviewer]` is a list of what nobody but a person sees. It has a reason for each word. A new line there needs the reviewer's yes.
- A table of TOML cannot have a key twice. "copy" and "delete" are each two terms, so the second has its kind behind it: `"copy (action)"`.
- `not_in` names areas. `terminal` is one; `log` and `readme` are used for what is no area.

**Done when** all checks pass, each rule has been seen to fail, and the report has the number of messages in `old.txt`.

**Model:** Opus. **Needs:** l1. **Branch:** `claude/lang-l2-dictionary`.

---

## Packages l3a, l3b, l3c, l4a, l4b, l5a, l5b: Moving

**Goal:** each text of its files comes from the catalogue, with the same words. No user sees a difference.

**Read first:** "The texts from now on", the page "After l1"; "Areas"; what l1 did with `web/src/banner.ts`, `browse/access.rs` and `JsonFault`; Appendix E of the research for your files.

| Package | Texts (of 2026-12-26) | Areas |
|---|---|---|
| **l3a** | 89 | `filters`, `queries` |
| **l3b** | 169, of them 60 in `cli.rs` | `paths`, `terminal`, `sessions`, `stages`, `copies`, `exporting` |
| **l4a** | 193 | `common`, `dropping`, `filter_bar`, `status_bar`, `storage`, `suggestions`, `top_bar` |
| **l5a** | 85 | none new: it uses `queries` |
| **l3c** | 190, of them 57 in the two `complete.rs` and 2 in the launcher | `files`, `filters`, `queries`, `exporting`, `sessions`, `indexes`, `terminal`, `launcher` |
| **l4b** | 36, then 194, then 268 | `records`, `layout`, `sidebar`, `session_dialogs`, `index_panel`, `export_dialog`, `help_dialog` |
| **l5b** | 129 | `demo`; else those of the program |

These are more than mechanical moves, because the tests do not hold every text: by the count of the review, 458 texts stand in no test. So Sonnet builds them and **Opus reviews them**.

**How a file is moved**

- [ ] 1. Write its texts into the area, **with every letter as it is**, also a wrong one. The kind is that of Appendix E.
- [ ] 2. `cargo texts`. Change the code. Let the compiler find the places: change the import to the strict doors first (`./doors.ts`), or the type of the `message` to `Text`.
- [ ] 3. The tests of the file pass **unchanged**. Commit `refactor: take the texts of <file> from the catalogue`.
- [ ] 4. Then change the tests: a test that has the words uses the message. Commit `test: name the texts of <file> by their message`.
- [ ] 5. Take the line of the file out of `not-moved.txt`, and mark what is no text with its reason. The ids that break a rule go into `old.txt`.

**How a reviewer sees that no word changed.** Three things, and none of them alone:

- **The table of `moved.mjs`.** `node crates/bigjson-text-tools/moved.mjs origin/main` prints a row for each text: file and line where it stood, the words, the id, file and line where the message is used now. The reviewer **reads** the rows of all texts that no test holds (column "Test" in Appendix E). Two messages that were exchanged show only there. A row that says `nowhere` hides an exchange, so then the script ends with an error: the message is not used, or it is used in a way that the script does not know.
- **The two lists below the table:** forms without an old string, and old strings without a form. The report explains each line.
- **The tests in step 3.** No file below `test`, `tests`, `e2e` or `contract` changes in that commit: `git diff --stat <commit>^ <commit>` shows it.

Help texts in `///` comments never have a pair in the table. For them the comparison of the whole output of `--help` and `export --help` is the proof.

**Tests** (each package, for its files)

| Test | Input | Result |
|---|---|---|
| all that exist, in step 3 | unchanged | pass |
| `no_words_stand_outside_of_the_catalogue` | without the lines of its files in `not-moved.txt` | passes |

**Special points**

- **l3a, the two languages.** The `message` of `ConditionError` and `QueryError` becomes a `Text`, so all of their makers (`fail`, `fail_at`, `mistake`, `push_error`, `push_bad`, …) take one, at one time. ` Did you mean "{name}"?` is a message of its own today and is put behind others: a message with the hint and one without it, in place of joining two.
- **l3b, the options.** New test `every_help_text_is_in_the_catalogue` (`PROG/tests/cli.rs`): it walks the `clap::Command` of `bigjson` and of `bigjson export` with all options and their values, and compares each help text with the messages of `terminal`. The words that clap adds itself (`Print help`, `Print version`) are named in the test.
- **l3b, `cli.rs`.** The comments of the fields become `help = terminal::….as_str()`, those of values `#[value(help = …)]`. `help_lists_every_option` and `the_help_tells_of_the_command` pass unchanged: the whole of `--help` and `export --help` is the same byte for byte. Save it before and after, and put the comparison into the report. The rules on breaking lines of clap are not those of a comment: a comment joins its lines.
- **l3b, reasons.** `The session {name} cannot be read: {reason}` is one message with `{reason:text}`, and each reason is a message of the kind `reason`.
- **l4a, `common.toml`:** `cancel`, `close`, `create`, `do_delete`, `download`, `duplicate`, `more`, `name`, `rename`, `save`, `try_again`. Only words that mean the same everywhere.
- **l3c, `Error::IndexRefused`:** its `reason` becomes a `Text`, with its makers in `fields.rs` and `fields/`. The way through `Text::data` in `Error::text` goes. This is done after s1 of phase 3, which changes the same file, so l3a can start right after l1. `fields/test_support.rs` stays as it is: it is c1's of phase 5.
- **l3c, the two `complete.rs`:** what explains an offer (`begins with`) is a message of the kind `part`; the offer itself is syntax.
- **l3c, the launcher:** its two texts go into `launcher.toml`; `bigjson.js` reads `require("./texts.js")`; `assemble.rs` copies the file into the package beside it; the two tests that build a package in a temporary folder copy it too. Test: `the package has the texts of its launcher` (`xtask/tests/npm.rs`). It is merged before r of phase 5 starts.
- **l4b, `format.ts`:** the units and the forms are not messages. The file stays as it is.
- **l4a, the syntax list:** the example is `data`, its explanation a message of the kind `help`.
- **l4b, `layout.ts`:** the markup has 53 texts in one string that goes into `innerHTML`. It is built with a function `text(message)` that escapes for HTML, in the markup itself: `` `<button title="${text(layout.openFiles)}">` ``. Test: `a text in the markup is escaped`, with `<`, `&` and `"`. `no style stands in an attribute` and `web/test/page-safety.test.ts` still hold. The elements of phase 3 in it are moved, too.
- **l4b, `index.html`:** the title is the name `bigjson`. It is no message; the report says so.
- **l4b, `client.ts`:** the `message` of `RequestError` becomes a `Text`; the sentence of an event goes through `told` in this one place.
- **l5a** uses the messages of `queries`. Where a sentence of the demo and that of the reference differ in a letter, stop: `cases.json` holds both to the same words today.
- **l5b.** Of the 25 pairs in Appendix B of the research, the demo takes the message of the program. Where the program's sentence is the worse one, the demo takes it all the same, and l6a mends it once: pairs 1, 2, 8 to 11, 14, 17, 22. Pair 20: the demo gives a reason that the program has. Pair 23: the message is the same, `{known}` differs, because the demo knows no `$key`. Pairs 24 and 25: the envelope says `The message cannot be read: {reason}` with a reason that the test does not compare, because it is that of a library.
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
- **A conflict in `not-moved.txt`: both deletions stand.** The lines of two packages can be neighbours there (l3b and l4a). Never take one side, and never make the list again.
- If a file has an open pull request, it is not yours: look at `gh api repos/nullseal/bigjson/pulls` or ask.
- A package of phases 3 to 5 that comes later finds the file moved, and writes its texts straight into the TOML file of its area.

**Done when** each row of Appendix E for the package's files is an id of the catalogue, or is named in the report with a reason; `not-moved.txt` has none of its files; all checks pass with the contract tests and the end-to-end tests in Chromium; and the report has the output of `moved.mjs` with a word on each line below the table.

**Models, needs, branches:** the map.

---

## Packages l6a, l6d and l6b: New words, sizes and code

**Goal:** every text follows the dictionary and the style guide. `old.txt` and `old-elsewhere.txt` are empty.

**Three branches, one after the other.** **l6a** changes words and no code. When its review is done, **l6d** brings the spec, the references and the README to the same words, as a docs pull request; the coordinator merges both on the same day. **l6b** changes sizes and the places where code reads a sentence.

**Read first:** the research, sections 3, 4, 5 and the 40 examples of section 6; `old.txt`; the style guide.

*l6a: the words* (only `TEXT/texts/`, the generated files, and tests that hold words).

- [ ] Area by area, one commit each: `feat: say <area> in the words of the dictionary`.
- A reviewer reads the TOML file alone: before, after, kind. So **no code changes in these commits.** A message that needs another place (`{path}` in `file.changed`) goes into l6b.
- The 40 messages of the research are taken as they stand there, with the owner's answers.
- Every id of `old.txt` is mended or, when the rule is wrong for it, the rule gets better. No exception for one message.

*l6b, task 1: sizes.* `format::bytes` and `formatBytes` write, in both languages, from the same `values.json`:

| Size | Written |
|---|---|
| 999 | `999 B` |
| 1,250 | `1.3 KB` |
| 3,000,000 | `3 MB` |
| 41,300,000 | `41.3 MB` |
| 310,400,000 | `310 MB` |
| 1,200,000,000 | `1.2 GB` |
| 67,108,864 (64 MiB) | `67.1 MB` |

Steps of 1,000. Below 100 one decimal, as today, and none when it is 0; from 100 on a whole number. So the only change in the page is `3 MB` for `3.0 MB`. `size` in `PROG/src/server.rs`, `in_short` in `CORE/src/fields/room.rs` and `size` in `web/src/indexpanel.ts` go: they hand the bytes over. A limit that a user meets is shown in the same way; the constants stay powers of 1,024.

| Test | Input | Result |
|---|---|---|
| `numbers_are_written_as_in_the_page` and its twin | `values.json` with the rows above, and 9,949, 9,950, 99,949, 99,950, 999,499, 999,500 | equal; never `1000 KB` |
| `a_session_has_one_size` (`tests/sessions.rs`) | a session; `--sessions`; the answer of `sessions.list`, written with `format::bytes` | the same words |

- [ ] Commit `feat: write every size in the same way`

*l6b, task 2: code that reads a sentence.* Four places, one test each that fails when the words change:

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
| Queries reference | the messages of section 11, only where l6a has changed one. `cases.json` and its copy in the core change with it, in l6a, because `cargo test` compares them |
| design spec | section 17, column "What the user sees"; "colours", "cancelled" as words of the text; "Words used here" gets a line that leads to `words.toml` |
| README | what `old-elsewhere.txt` names (10 kinds); `Licence` to `License` |

The prose of the references may keep "member" where it explains JSON or JavaScript. American spelling is changed everywhere in one commit of its own, so that a reviewer can skip it.

**Decisions left to the package:** the words of messages that neither the research nor the UI reference gives; each stands in the report, before and after.

**Pitfalls**

- `cases.json` of the queries holds 135 different sentences. None of them has a forbidden word today. Do not change one without need.
- `docs/superpowers/specs/*cases.json` start a run on GitHub when they change (`ci.yml`); that is the coordinator's matter.
- A changed word can make a button wider: the tests at 380 px and at 900 px in `web/e2e/` have to pass.

**Done when** `old.txt` is empty after l6a and `old-elsewhere.txt` after l6d (the two log lines are changed by l6b), all checks pass with contract and end-to-end tests, and the report of l6a has a table of all changed messages, before and after, by area. **The owner reads this table.**

**Model:** Opus. **Needs, branches:** the map.

---

## Package l7: Closing

**Goal:** there is no old door any more.

**Read first:** `not-moved.txt`; "Decided in the plan", 8 and 14.

*Task 1: take the old doors away.* `h` in `dom.ts` and the functions of `layers.ts` take a `Text` themselves; `doors.ts` goes and its users import them again. `Failure::new` takes a `Text`, `Failure::said` goes; the same for `complain` and `say_problem`. `Refusal`, `QueryError` and `RequestError` take a `Text`. The fields of `Failure` become private, with functions that read them; who builds one uses `said`, `with_span` or `with_link`.

*Task 2: the list goes.*

| Test | Input | Result |
|---|---|---|
| `no_words_stand_outside_of_the_catalogue` | the source of the program, the core and the page | nothing at all; `not-moved.txt`, `cargo not-moved` and `MAKERS` are gone |
| `every_message_is_used` | the catalogue | each message is named in Rust, in the page or in the launcher; else it is deleted |
| `no_two_messages_say_the_same` | the catalogue | the same words with the same kind stand once, or both ids are in a short list with a reason |
| `data_is_no_text` | each `data(…)`, `told(…)`, `Text::data(…)` with a literal, a template or a `format!` in it | none; and the number of uses of each is in the report, for the reviewer |

- [ ] Commits `refactor: let every door take a text and nothing else`, `test: keep every text in the catalogue`

**Pitfalls**

- `Text::data` and `data()` stay: names and paths need them. They are the one way around, and `data_is_no_text` and the reviewer watch it.
- `every_message_is_used` has to see `use bigjson_text::files as texts;` and `import * as x`: read the import first.

**Done when** the rows of "Acceptance" hold.

**Model:** Opus. **Needs:** l6b; phase 4; part two of phase 5 but its q, r and z. **Branch:** `claude/lang-l7-close`.

---

## Acceptance

| The owner's wish | How it is seen | Not possible, and who looks |
|---|---|---|
| **Every text is already defined** | **The compiler:** words that go into a strict door do not compile (`toast('Hello')`, `h('p', {}, 'Hello')`, `Failure::said(code, "Hello")`). **A test:** `no_words_stand_outside_of_the_catalogue` finds the other strings that read like words, and the known ways round a door. **A reviewer:** each use of `data`, `told` and `Text::data`, and each `not a text` | A reviewer alone sees: words in a variable; a single word, as in `tell(on ? 'Saved' : 'Failed')` and `append(on ? 'Saved' : 'Failed')`; the words of an `Error` for developers that is shown later, as in `throw new Error('The file is gone for ever')` |
| **Only the words of the dictionary** | `every_text_keeps_to_the_dictionary` with an empty `old.txt` (l6a); `each_word_not_to_use_is_held` | The 40 words under `[reviewer]`, which are right in other places: a reviewer. Whether a sentence is clear: the owner, from the table of l6a |
| **The same sentence everywhere:** demo and program | `every refusal has the same words` (l5b), and both use the same message | A sentence that no request of the test asks for |
| **Consistency:** capital letters, full stops, plurals, sizes, quotes | `the_outside_of_a_text` (l2), `numbers_are_written_as_in_the_page`, `a_session_has_one_size` (l6b) | |

**What stays outside of the catalogue for ever:** the words of the operating system; clap's own words; names, paths and values of the user; the syntax of the two languages and its examples; log lines (checked for forbidden words); the README (the same); the developer commands of `xtask`; the name `bigjson` as the title of the page; the units in `format.rs` and `format.ts`.

---

## Points about the spec

Exact sentences for the coordinator to bring into the spec by a docs pull request. The packages are built as if they stood there.

1. **Section 4, table of the crates**, new rows: "`bigjson-text` | Every text that a user can see, as Rust and TypeScript written from TOML files" and "`bigjson-text-tools` | Writes and checks them. Tests only".
2. **Section 17**, first paragraph, behind "Each says what happened and what the user can do.": "Every sentence stands in the catalogue of texts, `crates/bigjson-text/texts/`, in the words of its dictionary. Other words do not go through the functions that show something. The sentences of this table are those of the catalogue."
3. **Section 15, "Other rules":** "Sizes are written with steps of 1,000: 1 KB has 1,000 bytes. Limits are powers of 1,024 and are shown in the same way, so 64 MiB is `67.1 MB`."
4. **Section 18:** "The contract tests compare the sentence of a refusal, not only its code."
5. **Section 20, row on records above 64 MiB**, and the points 3062 and 3083 in the plan of phase 4: "untested" in place of "too large to test".
6. **"Words used here":** "`member` is a word of this document. The user reads `key`."

---

## Answered by the owner

Four questions that the thirteen answers did not cover. The coordinator passed on the answer on 2026-12-26: yes to all defaults.

| # | Question | Decided |
|---|---|---|
| 1 | The button `Review` in the bar of pending changes opens a panel called `Changes`. Which name should both have? | `Changes`. l0 does it |
| 2 | How are sizes written? | 1 KB is 1,000 bytes, and one decimal is kept: 64 MiB is `67.1 MB`, and `41.3 MB` stays. Only a decimal that is 0 goes: `3 MB`. Nothing is rounded to a whole number below 100. The README writes a limit as the product shows it |
| 3 | Does the owner read the table of the new words (l6a) before it is merged? | Yes. The coordinator sends it and waits |
| 4 | What is the tab `Violations` in the drawer of the schema check called? | `Does not fit`, like its button. l0 does it |
