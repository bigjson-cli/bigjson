# bigjson phase 4: Schema check — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The user checks the records of a list against an inferred or pasted JSON Schema, sees beside each record what is wrong with it, sees how many records have each kind of violation, and narrows the list to one kind. At the end of the phase a bulk change works on the records of one kind.

**Architecture:** A schema check is another question that a pass asks about each record, so windows, counts, marks on the scrollbar, growth of the file, exports, queries and cancelling work as for a filter. The new module `schema` in the core reads a schema once into a flat tree and cuts each record into its values without building them; all its work has a limit. A pass can now note numbers beside its verdict: the kinds of violations, which it adds up chunk by chunk. The reasons beside the rows are worked out again for each window and are not kept. The schema belongs to the tab, like the filter: it goes into each `view.open`, and `session.save` remembers it. The page is built against the demo server, which has the same check in TypeScript.

**Tech Stack:** as in phase 2y. No new crate in the program and no new npm package. One new crate for tests only: `jsonschema` 0.67.0 (MIT), without its default features, as a `dev-dependency` of `bigjson-core`. Rust 1.96.0 (edition 2024).

**Where it stands:** phase 4 is built **after** phase 3 (editing) and not beside it. The seams below were written and compiled on `main` at `5222624` with the pull requests 119 (`1cfe2f3`) and 120 (`e8f2637`) merged into it, because phase 3 is planned and not built. Its plan (`docs/superpowers/plans/2026-12-26-bigjson-phase-3-editing.md`, on `claude/plan-phase-3` at `d52f2b4`) was read, and the packages are written for a `main` that has it. Since then phase 3 was built, and "After phase 3" says what a second trial found there.

## What was tried before this plan was written

The seams were built in a scratch copy of `main`, which is thrown away. They compiled on `5222624` in their last form.

**The crate `jsonschema`, which the spec names as the engine** (0.67.0, default features off). The rows marked "review" were seen by the reviewer of this plan:

| What | Result |
|---|---|
| Packages | 31 new ones in the lock file of bigjson |
| Size of the stripped program | 11.47 MB grows to 17.00 MB; packed with gzip 4.60 to 6.68 MB, **+45 %** |
| Speed on 1,000,000 events, 339 MB, one thread | 134 to 149 MB/s, reading the record included; 107 MB/s with the kinds made from its errors (review) |
| Outside references with the option `offline` | refused, nothing is opened |
| A schema of 1.8 KB, 28 levels of `anyOf` with two `$ref` each, on one short text: only the verdict (`is_valid`) | 21 µs, 8 MiB |
| **The same, listing the errors** (`iter_errors`, `validate`) | **the memory grows above 4 GB and the system ends the program** |
| Listing the errors with a schema of 192 bytes, on a record nested 20 deep (review) | reaches 4 GiB: a limit on the schema alone does not guard it |
| 20 levels of `allOf` | 1,048,576 errors for one record |
| Stopping it from outside (review): a keyword of ours in every subschema, which counts and leaves with `resume_unwind` | works: the 28 levels stopped after 100,000 steps, 93 ms, 51 MiB |

**What this says:** the crate lists errors without a limit and has no cancelling. Its plain verdict is safe on this schema. It can be stopped only by a trick: a keyword of ours in every subschema that unwinds. That does not reach into one long keyword, leaves kinds, order and wording to be made by us, keeps the 45 % and does not help the demo server.

**An engine of bigjson's own** (about 2,000 lines of Rust as a trial, on the scanner that exists):

| What | Result |
|---|---|
| Size of the stripped program | 11.47 MB grows to 11.78 MB; packed 4.60 to 4.73 MB, **+3 %**, with inference and the server part |
| Speed on the same file | 147 to 173 MB/s with an inferred schema, one thread |
| The schema of 28 levels | the record is "untested" after 10 ms |
| A schema nested 5,000 deep; a record nested 200,000 deep, under a schema that goes into it; 4,000,001 values; `(a+)+$` on 30 MB of text | read in 4 ms; untested after 7 ms; untested after 72 ms; 92 ms |
| 100 patterns of 167 bytes with large classes (16 KiB together) | 1.6 s and 429 MiB: this is why the patterns of a schema have a limit together |
| **Random schemas over all keywords, against the crate `jsonschema`** | about 171,000 schemas, 1,026,726 checks, **no difference** in fits or breaks; the reviewer had none in 1,140,948 checks either, and there was none in 684,312 more after the last three changes of the table below. **`format` was never drawn, so the formats were not compared with the crate.** The first run of all found one fault of the trial, which was mended. Schemas that lead back to themselves are left out: we refuse them, the crate does not |
| Long lists in a schema, each with 80,000 to 150,000 entries, on records of 2,000,000 to 3,900,000 values: `enum`, `required`, `dependentRequired`, `dependentSchemas`, 100 `patternProperties` | all untested after 0.08 to 0.9 s; a signal in the middle ends them within 33 ms. Before each entry counted as a step, some were not counted at all |
| `uniqueItems` on 3,900,000 different numbers | at first it **fitted**, after 2.7 s and with 870 MiB (review): its table of hashes counted nothing. With 20 steps for each item: untested after 0.1 s; 900,000 numbers still fit, after 0.44 s |
| `multipleOf` with 1,000,000 digits | at first 13 s on 20,000 numbers, and 2.9 s until it heard a signal (review). With the number of the schema worked out once: 0.35 s on 3,900,000 numbers |
| A schema of 1 MB with 35,000 names in `$defs` and 20,000 `$ref` to the last one | at first 9.8 s to read (review). With the names of an object looked up in a map: 34 ms |
| A schema of 1 MiB with as many small schemas as fit | read in at most 130 ms; at most 58 MiB, 170 to 230 bytes for each value of its text |
| The same engine in TypeScript, without a package | 8,000 schemas, 30,556 checks compared with Rust in kinds, paths, messages and order: **no difference** |

**The rest:**

| What | Result |
|---|---|
| A schema inferred from the generated events, then checked | three kinds with 3,022, 4,037 and 473 records: exactly the numbers that `xtask gen` printed for `latency-as-text`, `bad-email` and broken lines. The other two oddities are not flagged |
| The way through the server, in its test process | infer, open, count, windows with reasons, one kind, matches, a check within two stages, a file that grows, an outside reference while a socket listens: works |
| `cargo clippy --workspace --all-targets` with warnings as errors, all Rust seams, on `main` with the pull requests 119 and 120 | clean |
| `cargo test --workspace` with the Rust seams, on `5222624` | only the two tests fail that say "phase 4 is not there" |
| `tsc` with all seams of the page and of the demo server | no error |
| All 2,368 tests of the page with the seams, on `main` with 119 and 120 | six fail: three of `layout.test.ts` and one of `rowactions.test.ts` list what the page has, one of `views.test.ts` says "phase 4 is refused", and one ran out of its 5 seconds with all others beside it and passes with more time |
| The hooks of the page against the trial of the demo server (`check-hooks`, three tests) | a check leaves the count of its stage alone (without the guard the count of 600 became 150); refused schemas come back to the caller, nothing is told and the view stays; the check is opened again after a lost connection; a refused schema without a view lists all records and keeps its text |
| **Not tried** | anything on a `main` that has phase 3: see "After phase 3"; the page in a browser; the speed of a whole pass on several threads; a kept result without its schema; anything of package q |

## Global Constraints

- Product and command: `bigjson`. Crates: `bigjson-core` (a library with no network and no async code) and `bigjson` (the program). Nothing under `design/` is changed.
- The design spec is the authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`, above all its section 9. This plan departs from it in the points of "Points about the spec", which the owner decides before the first package starts. Elsewhere: where plan and spec disagree, stop and report it. No package changes the design spec. Only package s1 adds the Schema reference, and only j adds a section to the UI reference.
- `docs/HANDOFF.md`, "Rules of the owner", binds every session.
- Rust: edition 2024, toolchain 1.96.0 as pinned. `unsafe` code is forbidden by the workspace lints.
- **No new crate in the program and no new npm package.** Only package a2 changes `Cargo.lock`, for `jsonschema` as a dev-dependency. `web/package-lock.json` does not change. After package a2, `cargo tree -p bigjson -e normal` prints the same packages as before.
- No code of this phase opens a connection or a file because of what a schema says.
- Every number of a limit is a constant in `crates/bigjson-core/src/limits.rs`. Package s2 puts all of this phase there; no other package changes that file.
- Before every commit that touches Rust, these pass: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast`.
- Before every commit that touches `web/`, these pass, run in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.
- **The page is built before the program is compiled**, because the program takes the built page in: `npm run build` in `web/`, then `cargo build --release -p bigjson -p xtask`, then `npm run contract` and `npm run e2e -- --trace off --project=chromium`. In another order these tests prove nothing.
- The files under `web/src/protocol/` are generated with `cargo protocol-types` and are never edited by hand.
- Text files have LF line ends. English only, plain words. No personal data in code, tests or documents.
- Commits: only with the identity that the brief gives; one line in the imperative with a prefix (`feat:`, `fix:`, `test:`, `chore:`, `docs:`); no trailer of any tool, no session link.

---

## How to read this plan

- **You are one session with one package.** Read "Global Constraints", "Rules for every package", "Decided in the plan", "Seams" and your own section. The other sections are for your neighbours.
- **First you write your own task list**, then you work through it test-first.
- **Your work ends with a pushed branch and a report.** You open no pull request. The coordinator opens it, has it reviewed on Opus, sends findings back, and merges it with a merge commit.
- "Spec" is the design spec, "UI reference" the document beside it, "2x plan" is `docs/superpowers/plans/2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`, "2z plan" is `docs/superpowers/plans/2026-12-25-bigjson-phase-2z-stages.md`. "Schema reference" is what package s1 writes.

**Words of this plan**

| Word | Meaning |
|---|---|
| check | A view with a schema: which records break it, or fit it. Also its state in the page (`Check`) |
| kind | A violation kind: the place in the schema and the keyword, `user.email · format` |
| other kinds | All kinds beyond the first 1,000, and those with a name above 256 bytes, counted as one |
| own schema | One that the user has pasted or changed; the other one is the inferred schema |
| untested record | One that cannot be checked: above 64 MiB, above 4,000,000 values, nested too deep, or too much work |
| step | One unit of work on a record. Decision 8 lists them |
| oracle | The crate `jsonschema` in the tests: another program's opinion on the same schema and value |
| reason | The text at the right of a row: what is wrong there |

## Map

A file marked "stub" is made by the seams package with the contents given under "Seams", and belongs to the package of this table from then on. A file marked "after s2" or "after s3" gets the lines given under "Seams" from that package first; nobody else is at work on it then.

| Package | Files it owns | Needs on `main` | Model | Branch |
|---|---|---|---|---|
| **s1** Reference and cases | new `docs/superpowers/specs/2026-12-26-bigjson-schema-reference.md`, `docs/superpowers/specs/2026-12-26-bigjson-schema-cases.json`; core: new `tests/schema/cases.json` (an equal copy), `tests/schema_files.rs` | phase 3, the owner's answer to question 1 (given) | Opus: both engines are built from it | `claude/p4-s1-reference` |
| **s2** Seams in Rust | core: `src/limits.rs`, `src/pass.rs`, `src/pass/`, `tests/{limits,usage_pass,pass_property,pass_changes}.rs`; `crates/bigjson/`: `src/protocol/{views,fields,sessions}.rs`, `tests/protocol/`, `tests/typescript/usage.ts`, `src/saved_sessions/content.rs`, `src/saved_sessions/tests.rs`, `src/saved_sessions/tests/state.rs`, `src/session/saved.rs`, `src/session/saved/tests.rs`, `src/session/stages.rs`, `src/files/restore.rs`, `src/stages.rs`, `src/stages/tests.rs`; the generated `web/src/protocol/` | phase 3, the owner's answer to question 1 (given), the seams tried again | Opus: the pass counts what everything else shows, and a state file is the user's work | `claude/p4-s2-seams` |
| **s3** Seams in the page | `web/`: `src/{files,savestate,session,stages,layout,panels,help,limits}.ts`, `index.html`, `demo.html`, `src/demo/{passes,server,limits}.ts`, `src/demo/handlers/export.ts`, `test/{files,savestate,session,saved-session,stages,stages-random,layout,help,limits}.test.ts`, new `test/check-hooks.test.ts`; stubs `src/{schemacheck,schemapanel,reasons}.ts`, `src/styles/schema.css`, `src/demo/{schema,infer}.ts`, `src/demo/handlers/schema.ts` | s2 | Opus: it touches the core of the page | `claude/p4-s3-page-seams` |
| **a1** Reading a schema | core: `src/schema.rs`, new `src/schema/{tape,read}.rs`, new `src/schema/formats.rs`, new `tests/{schema_read,schema_outside}.rs` | s1, s2 | Opus: a schema can come from anybody | `claude/p4-a1-reading` |
| **a2** Checking a record | core: new `src/schema/{check,kinds}.rs` (stubs by a1), `src/cond.rs`, `src/cond/watch.rs`, new `tests/{schema,schema_property,schema_limits}.rs`, new `benches/schema.rs`, `Cargo.toml`; the root `Cargo.toml` and `Cargo.lock` | a1 | Opus: a wrong verdict hides a broken record | `claude/p4-a2-checking` |
| **b** Inference | core: `src/profile.rs`, `src/profile/fields.rs`, new `src/profile/shape.rs`, new `tests/usage_inference.rs`; `crates/bigjson/src/files/convert.rs` (one line of a test) | s1, s2 | Sonnet: a bounded piece with its rules written down | `claude/p4-b-inference` |
| **c1** A view is a check | `crates/bigjson/`: new `src/session/check.rs`, `src/session.rs`, `src/session/{filter,requests}.rs`, `src/files.rs`, `src/files/{conditions,guess}.rs`, new `tests/check.rs`, `tests/{filter,requests}.rs` | a2 | Opus: memory, passes, tabs and growth meet here | `claude/p4-c1-views` |
| **c2** Reasons, a hostile page, `schema.infer` | `crates/bigjson/`: new `src/session/check/{reasons,infer}.rs` (stubs by c1), `src/session/windows.rs`, `src/files/profiles.rs`, new `tests/{check_reasons,check_hostile,check_infer}.rs` | c1, b | Opus: it reads records again for every window | `claude/p4-c2-reasons` |
| **d** The check in the demo server | `web/`: `src/demo/{schema,infer,sessions}.ts` (the first two stubs), `src/demo/handlers/schema.ts` (stub), `src/demo/handlers/view.ts` (after s3), new `test/{demo-schema,demo-infer,demo-check}.test.ts`, `test/{views,transport}.test.ts` | s1, s3 | Opus: the page is built on it, and it has to say what the program says | `claude/p4-d-demo` |
| **w** Tab state | `web/`: `src/schemacheck.ts` (stub), new `test/{schemacheck,schemacheck-session}.test.ts` | d | Opus: answers, typing, files and tabs cross in every order | `claude/p4-w-tab-state` |
| **f1** Bar and drawer | `web/`: `src/schemapanel.ts` (stub), `src/styles/schema.css` (stub), `src/{statusbar,suggestbar,sidebar,stagebar}.ts`, new `test/schemapanel.test.ts`, `test/{statusbar,suggestbar,sidebar,stagebar}.test.ts` | w | Sonnet: plain page work against the demo server | `claude/p4-f1-bar` |
| **f2** Reasons in rows | `web/`: `src/reasons.ts` (stub), `src/{render,dataview,rowactions,bulk}.ts`, `src/styles/data.css`, new `test/reasons.test.ts`, `test/{render,states,rowactions,bulk}.test.ts` | w | Sonnet: the same | `claude/p4-f2-rows` |
| **j** Joining | new `web/contract/schema.test.ts`, new `web/e2e/schema.spec.ts`, `README.md`, the UI reference (a new section 22) | c2, f1, f2 | Opus: its faults lie between threads, tabs and two programs | `claude/p4-j-joining` |
| **q** A bulk change on a kind | new `crates/bigjson/tests/check_bulk.rs`, new `web/e2e/schema-bulk.spec.ts`; `crates/bigjson/src/session/filter.rs` (after c1) | j | Opus: a wrong set changes records that the user did not choose | `claude/p4-q-bulk` |

"Core" is `crates/bigjson-core/`.

```text
phase 3 on main, the owner's answer to question 1 (given), the seams tried again
      |  WAVE 1
      +--> s1  reference and cases
      +--> s2  seams in Rust
      |  WAVE 2
      +--> s3  seams in the page       (s2)
      +--> a1  reading a schema        (s1, s2)
      +--> b   inference               (s1, s2)
      |  WAVE 3
      +--> a2  checking a record       (a1)
      +--> d   the demo server         (s1, s3)
      |  WAVE 4
      +--> c1  a view is a check       (a2)
      +--> w   tab state               (d)
      |  WAVE 5
      +--> c2  reasons, infer          (c1, b)
      +--> f1  bar and drawer          (w)
      +--> f2  reasons in rows         (w)
      |  WAVE 6
      +--> j   joining, acceptance 1 to 3   (c2, f1, f2)
      |  WAVE 7
      +--> q   acceptance 4            (j)
```

The packages 4a to 4d of the spec are: 4a = s1, a1, a2; 4b = b; 4c = s2, c1, c2; 4d = s3, d, w, f1, f2.

**Between two waves** the coordinator merges the pull requests, each after its review, and has all checks of "Global Constraints" run once on `main`. If one fails, a repair session gets the branch `claude/p4-repair-<n>`. No release is made from `main` while a package before j is missing: after s3 the mode switch is on the page and is off.

## After phase 3

**Tried again** by s2, in a scratch copy of the `main` with phase 3 and with a1, a2 and b. The texts under "Seams" are what compiled there. A check in the server was opened within a stage, counted, listed with its reasons, and followed through an edit, a new record, a deleted one and an undo, each time equal to a check opened anew; all tests of the page pass with the hooks of s3, and a check in the page left the count of its stage alone, came back refused, followed a change and ended with a filter. What was different:

| Seam | What phase 3 changes there |
|---|---|
| `Notes`, `test_noting`, `Count::kinds` in `pass.rs` and `pass/` | On `main` since s2. `Notes` is about one record, not about a chunk: see "Core: kinds in a pass" |
| `Profile::shape` | On `main` since b |
| `Filter`, `open_check`, `Held` in `session/filter.rs` | A view is opened at a `Moment` by `open_at`, and each filter has a `scope` for the list of changes. The diff is new. Following a step needed no line: `Filter::go_to` derives any pass |
| `Reasons::put_into`, called in `drawn` of `session/windows.rs` | It takes the row and the changes. `Reasons` owns its `Shared`: the parts of a window are drawn one after the other on other threads, and all of them share one budget |
| `check: None` where a place is written out; `session/saved.rs` | On `main` since s2 |
| The hooks in `session.ts`, `files.ts`, `savestate.ts`, `stages.ts` | 14 hunks were moved. New are the check in the call that opens a view after its stage was deleted, and in `setFilter`, which applies a filter again when records were changed since |
| `RecordTest` of the demo server | It takes a `DemoRow`, without a position. The count of the demo follows a change, so it has to know the kinds of each record; `Kept` takes the test, too |
| The files of f1 and f2 in the page | Phase 3 changes `render.ts`, `dataview.ts`, `rowactions.ts`, `bulk.ts` and `sidebar.ts` |

**What is there already.** `web/src/drawers.ts` comes whole from phase 3 (its package s2), with the names of this plan; `Indexes` and `Changes` use it, and `Schema` is its third panel. The lines "Where …" of a view are made by one function in `bulk.ts` (its package k). The frozen set comes from the `Filtered` of any view. Section 21 of the UI reference is phase 3's, so ours is section 22.

**Pull requests 119 and 120** are both on `main`, and the diffs below are against the form that was merged.

**The trial.** The code of the trial engine, in Rust and TypeScript, is on the branch `claude/p4-trial-engine` at `2ac43a2`, which is **never merged**. a1, a2, b and d start from it, and reviewers can run it: see `trial/README.md` there. It is a trial: it has `allow(clippy)` at its head, hardly any tests, and faults that the packages name. The last three changes of "What was tried" (references, long numbers, `uniqueItems`) are not on that branch: a1 and a2 make them.

## Rules for every package

"Rules for every package" of the 2x plan hold as they stand (start, task list first, commits, one push at the end, tests that decide by state and can fail, threads, locks, report, "You must not"), with these changes:

- The task list is `docs/superpowers/plans/2026-12-26-bigjson-phase-4-<id>-<short name>.md`; the first commit is `docs: add the task list of package <id>`.
- **A test named here exists under that name.** In TypeScript the name is written with blanks.
- **Every limit has a test that fails without it**: the test names the limit's constant, checks the value at the limit and one above, and you have seen it fail with the limit taken out. The same for **every guard**: reviewers take each guarded line out by hand and expect a red test.
- **Assume a hostile page.** The server gets requests that the page never sends: a `kind` that no schema has, a schema of 1 MiB in each of 250 requests from a tab that reads nothing, `within` without `text`. It answers or refuses, and its memory stays bounded.
- **Nothing is decided by time where state can decide it.** A test waits for the event or the state it needs, with a long limit, and fails with a sentence. It never hangs and never sleeps to judge. A speed is a benchmark in the report.
- **What a check says is compared with another opinion**: the oracle, the other engine, or the records tested one by one; never only with a list written by hand.
- **Names and texts are text.** A name in a schema or a record can hold markup, direction marks and control characters. It reaches the page as a text node inside `bdi`, and the terminal through `printable`. No schema and no record text goes into the log.
- **The demo server says what the program says**, in the package named here. Where it cannot, the difference stands in the Schema reference, section "The demo server".
- A package that finds that it must change a file of another package stops and reports it.
- **Texts for the user** follow "The texts from now on" in the [plan of the language packages](2026-12-26-bigjson-language-packages.md#the-texts-from-now-on): the page "Before l1" until l1 is on `main`, the page "After l1" from then on.
- You push **once**, after all checks have passed on your last commit.

Every package has the same first and last steps:

- [ ] Write the task list, with an answer to each point under "Decisions left to the package", and commit it.
- [ ] For each task: the tests, see them fail, the code, see them pass, the commit.
- [ ] Run all checks, push once, report.

## Decided in the plan

**The engine**

1. **bigjson has an engine of its own**, in the core and once more in TypeScript for the demo server. The crate `jsonschema` is the oracle in the tests and is not in the program. The crate lists errors without a limit and has no cancelling. Its plain verdict is safe on the schema that was tried. It can be stopped only by a trick: a keyword of ours in every subschema that unwinds. That does not reach into one long keyword, leaves kinds, order and wording to be made by us, keeps the 45 % and does not help the demo server. The price of an own engine is about 2,000 lines that have to be right: that is why the property test against the crate is a duty of package a2, with 100,000 schemas once and 2,000 in each run.
2. **All of draft 2020-12 that asks something of a value**: `type`, `enum`, `const`, the keywords for numbers, texts, arrays and objects, `prefixItems`, `items`, `contains` with its two counts, `properties`, `patternProperties`, `additionalProperties`, `propertyNames`, `dependentRequired`, `dependentSchemas`, `allOf`, `anyOf`, `oneOf`, `not`, `if`/`then`/`else`, `unevaluatedItems`, `unevaluatedProperties`, `$ref`, `$dynamicRef`, `$id`, `$anchor`, `$dynamicAnchor`, `$defs`, and `format`. Every other keyword is ignored, `content…` and the words for people included.
3. **`$schema` is not followed and not refused.** Any draft is accepted and read as 2020-12; the note in the drawer says so. Most schemas that people have say "draft-07" and use only what is the same in both. `definitions` works as a place that `$ref` leads to. **A list in `items`**, which older drafts allow, is refused with `#/items must be a schema`, as the crate does: read as nothing it would let every list pass.
4. **References.** `$ref` and `$dynamicRef` work inside the schema: `#`, `#/way/to`, `#name`, and the `$id` of a schema inside it. Everything else is refused with `schema_ref` before any record is looked at, also when no record would ever need it. One that leads to nothing inside the schema is refused with `schema`. So is a schema that leads back to itself without going into the value (`{"$ref": "#"}`): it says nothing about anything.
5. **Patterns** are the regular expressions of the filter, with the same crate and the same limits. They search the text, they are not anchored. A schema has at most 100, each at most 8 KiB, all together at most 16 KiB. One that uses what this crate has not, such as `(?=a)`, is refused with `schema` and its place.
6. **Numbers** compare as in the filter: whole numbers of 64 bits exactly, others as doubles; `1.0` is an `integer`. `multipleOf` counts in decimals, so 0.3 is a multiple of 0.1. That holds up to a border, behind which it divides doubles; the Schema reference fixes the border, and both engines have the same. The trial counts in decimals when both numbers have at most 30 digits and the value does not go more than 8 decimal places further than the step. A name that is twice in an object counts once, with its last value.
7. **Formats that are checked:** `email`, `uuid`, `date-time`, `date` and `ipv4` by the module `formats`, as in the filter; `time`, `duration`, `hostname`, `ipv6`, `uri`, `uri-reference`, `iri`, `iri-reference`, `uri-template`, `json-pointer`, `relative-json-pointer` and `regex` by tests of the module `schema`, whose rules the Schema reference writes down. `idn-email` and `idn-hostname` are not checked: they need tables of Unicode that bigjson does not have. An unknown format is ignored, as the standard says.
8. **Limits of the work for one record:** 10,000,000 steps and 10 more for each value. A step is a schema that looks at a value, 1 KiB of text gone through, **each entry of an `enum`, each name of `required`, each name on either side of `dependentRequired` and of `dependentSchemas`, each pattern tried on a name, each KiB of a number each time that it is read; and each item of a list with `uniqueItems` is 20 steps**, because it is kept in a table while the list is looked at. A schema of 1 MiB has room for 170,000 numbers in one `enum`. A number of the schema is worked out once, when the schema is read. So a list of more than about 1,000,000 items is untested under `uniqueItems`, and the table of one record stays near 220 MiB. Also: 4,000,000 values (24 bytes each while it is checked); 1,000 schemas inside one another. A record above one of them is untested.

**Violations and kinds**

9. **The order of the checks is fixed**, because the first violation is what the row shows, and both engines must give the same: for one value `type` first, and when it fails nothing else is asked about that value; then `enum`, `const`, `format`, the keywords for its type, its members in the order of the record, and last the keywords that join schemas. The exact list is in "The language of a check" under "Seams".
10. **A kind is written** as the names on the way to the value, as the filter writes a path, without array positions, then ` · ` and the keyword: `user.email · format`, `tags · minItems`. For a missing member the name of the member is part of it: `user.id · required`. A name that the schema does not write, found by `patternProperties` or `additionalProperties`, is `*`: `labels.* · type`. Otherwise a map with a million keys would have a million kinds. The record itself is `.`: `. · type`. A schema `false` has the word `not allowed`. A broken record has only the kind `not valid JSON`.
11. **1,000 kinds of a schema are counted apart**: the first that any thread finds. The others, and those whose name is above 256 bytes, are "other kinds" together. A record counts once for each kind and once for "other kinds". Which 1,000 are apart can differ from one run to the next when there are more; the sum of records cannot. "Other kinds" cannot be pressed.
12. **`anyOf`, `oneOf` and `not` give one violation**, at the value: `fits none of the schemas in "anyOf"`. What each branch would have said is not told: it would be a list of things of which only one has to be mended. `allOf`, `$ref`, `if` and the dependent schemas hand on the violations that they find.
13. **An untested record** is under neither `Does not fit` nor `Fits`, as the spec says for records above 64 MiB, and counts as "untested" in the status bar.

**Views**

14. **A check runs within the stage on the screen.** `spec` of `mode: "schema"` gets `within?`, as the filter has. So the user filters to `service == "api"`, makes it a stage, and checks only those records. A filter that is in the bar and is no stage does not narrow a check: the switch "Filter" goes back to it.
15. **A check is no stage.** "Next stage" is off while a check is on. A chain of filters is texts of one language; a schema in it would change the session, "Copy as one filter" and the field indexes. See "Not in this phase".
16. **Field indexes do not answer a check**, because a schema looks at whole records. `unindexed` and `fromIndex` are left out, and the status bar offers no index.
17. **All views of one schema share one table of kinds**, so the counts of a kept result can be read later. A check has the same count of kinds whatever it shows: the list of kinds stays while one kind is chosen.
18. **Closed checks keep numbers, not schemas.** A kept result has the matches and the numbers of kinds. The schema with its patterns is dropped with the last view, window or export that uses it. **Open schemas share the 1 GiB that the open filters have** (`files/conditions.rs`), so a page cannot take it twice; the stages above a check take their room there as today. The guess before a schema is read is that of its patterns, as for a filter, and `SCHEMA_VALUE_BYTES` (384) for each value of its text: `Schema::outline` gives both.
19. **The reasons** in a window are worked out when the window is drawn: for at most 32 MiB of records and 100,000,000 steps in one window. A row beyond that says "too much to look at here to say what is wrong". They are about the record as the row shows it, with its pending changes; a record that is not in the file has them too. `kinds` of a row has at most 20.
20. **Exports and queries** of a check have its records and nothing of its reasons, because they name a view. The file name is made as for a filter, `<name>.filtered.<ending>`. The dialog says both.
21. **An object container** can be checked too: the value of each member is a record. The preview had the switch off there, and the filter bar of the product already works there. Inference then describes the values.

**Inference**

22. **From the sample, by the four rules of the spec.** What the spec leaves open:

    | Case | What is written |
    |---|---|
    | Whole and other numbers in one field | `number`, and their shares count together |
    | A field that is text or `null` | both types; the texts can still be an `enum`, then with `null` at its end |
    | An `enum` with a text above 200 characters | no `enum`: 12 long texts say nothing and fill the drawer |
    | A field that only some of the objects have | in `properties`, not in `required` |
    | Lists | `items` for the items of all lists there together |
    | An empty list everywhere | `"type": "array"` alone |
    | A name that occurs twice in an object | once |
    | Broken records and those too large to read | not in the sample's rules |

    `additionalProperties` is never inferred: a field that the sample missed would become a violation.
23. **The profile that is there is used**, as for the field list, and it is not made anew. The words `≈` and "sample" stand beside it only in the note of the drawer. `Reset to inferred` asks again and gets the newer one after the file has grown.
24. **At most 1 MiB**, the size of a schema. A wider list gets the fields of the upper levels first, `partly` is said, and the bar shows `Inferred schema · N fields, partly`.

**The page**

25. **What a tab keeps for each list:** whether the check is on, the schema, whether it is the user's own, what is listed, the kind, and the filter to go back to. Each tab has its own, as with the filter. The filter to go back to belongs to its stage: when the user goes to another stage it is cleared, as the bar's filter is.
26. **The first time** the page asks `schema.infer`, shows all records and "Reading a sample…" until the answer is there, and opens the view then. Later the schema of the place is used at once. **An inferred schema can come back differently** after a restart, and a saved kind may not be in it: when the count of a check is done and does not name the chosen kind, and the user has not chosen it since, the kind is cleared and all violations are listed.
27. **Typing in the drawer** opens the view with the new text 300 ms after the last key. Refused: the view of before stays, the rows are dimmed to 60 %, and the reason stands under the text. A text that parses to the same JSON as before opens no view. A new schema clears the kind.
28. **`Filter by this`, a suggestion and a filter from the history** go back to the filter and apply it there. **A click on a field** in the sidebar does nothing while a check is on (spec 15), and says nothing. **"Show in context"** goes back to the filter with none applied.
29. **The export button stays**, against the UI reference, which hides `Bulk edit` in schema mode: spec 15 has it offered.
30. **Kinds are pressed with the pointer or with `Enter`.** No new key is taken. The switch and the bar are in the tab order between the chain and the export button. `/` does nothing during a check, as in the preview: the field of the filter is not there.

**Sessions**

31. **The place in a session gets one field, `check`**: whether it is on, the user's own schema, what is listed and the kind. An inferred schema is not saved; it is inferred again. `filter` is then the filter to go back to. `format` of the state stays 1. An older bigjson keeps the field and shows the filter.
32. **An own schema is the user's work.** When places have to go from the *state* because a file has too many or the state is too large, those with stages or an own schema go last.
    In a *message* without room (spec 14a, "A state that is larger than a message") the order is that of pull request 120: first the filters and names of stages, for which the page can ask, then whole places from the end, the file on the screen last. **A schema is never left out alone:** a page that got a place without its schema would save it without it. A place that is not in the message stays in the session as it is.
    What the *page* sends of the file on the screen, when it is more than a message takes: the list that it shows, then those with an own schema, then the others without stages, then those with stages, because the session keeps trees of lists that are not named, and nothing else of them.
33. **What is not trusted.** A state can come from anybody. A `check` whose schema is above 1 MiB, or whose kind is above 512 bytes, is left out, the place stays. A schema from a state is read only when its list is shown, as any other.
34. **Without a session** a check lives as long as its tab. The stages live in the server because two tabs share them; a check is one tab's question, like the filter in the bar.

## Seams

Everything here is on `main` after s2 and s3, except the engine (a) and the inference (b), whose signatures are given for their neighbours. The code is from the scratch copy that compiled. The blocks marked `diff` show edits in files that exist; line numbers are left out.

### Limits (`limits.rs`, written by s2)

All of them are on `main`. Beside these stand `VIOLATION_KINDS_MAX` (1,000), `VIOLATIONS_PER_RECORD_MAX` (20), `INFERRED_TYPE_MIN_SHARE`, `INFERRED_ENUM_MAX_VALUES` (12), `INFERRED_FORMAT_MIN_SHARE`, and two that a2 added: `SCHEMA_SEARCH_MAX_UNITS` and `SCHEMA_REGEX_FORMAT_STEPS`.

```rust
/// Longest text of a schema, as of a filter (spec section 20).
pub const SCHEMA_MAX_BYTES: u64 = MIB;

/// Most regular expressions in a schema, as in a filter (spec section 20).
pub const SCHEMA_PATTERNS_MAX: usize = 100;

/// Longest regular expression in a schema. The limit for the compiled one does not bound
/// what is built before it (Schema reference, "Limits").
pub const SCHEMA_PATTERN_MAX_BYTES: u64 = 8 * KIB;

/// Most bytes of all regular expressions of a schema together: they stay in memory, compiled.
pub const SCHEMA_PATTERNS_MAX_BYTES: u64 = 16 * KIB;

/// What a value in the text of a schema takes at most in memory, as a guess for the room that
/// a schema needs before it is read.
pub const SCHEMA_VALUE_BYTES: u64 = 384;

/// Most steps of work on one record, beside [`SCHEMA_STEPS_PER_VALUE`] (spec section 20).
pub const SCHEMA_MAX_STEPS: u64 = 10_000_000;

/// So many more steps for each value of the record.
pub const SCHEMA_STEPS_PER_VALUE: u64 = 10;

/// Most values in a record that is checked: texts, numbers, lists and so on (spec section
/// 20). Each takes 24 bytes while it is checked.
pub const SCHEMA_VALUES_MAX: usize = 4_000_000;

/// Deepest that schemas are applied inside each other (Schema reference, "Limits").
pub const SCHEMA_CHECK_MAX_DEPTH: usize = 1_000;

/// Longest name of a kind that is counted separately, in bytes (Schema reference, "Kinds").
pub const VIOLATION_KIND_MAX_BYTES: usize = 256;

/// Most kinds that are noted for one record. The others count as "other kinds".
pub const KINDS_PER_RECORD_MAX: usize = VIOLATION_KINDS_MAX;

/// Longest message of a violation, in characters (Schema reference, "Messages").
pub const VIOLATION_MESSAGE_MAX_CHARS: usize = 400;

/// Longest path of a violation that is sent, as the bytes of its names. A longer one ends
/// earlier (spec section 12).
pub const VIOLATION_PATH_MAX_BYTES: usize = 4 * 1_024;

/// Most bytes of records that a window reads again to say why they break the schema
/// (spec section 12, "Rules for windows").
pub const EXPLAINED_MAX_BYTES: u64 = 32 * MIB;

/// Most steps of that work for all rows of a window together.
pub const EXPLAINED_MAX_STEPS: u64 = 100_000_000;

/// Longest text in an inferred `enum`, in characters (Schema reference, section 12).
pub const INFERRED_TEXT_MAX_CHARS: usize = 200;
```


And one that the trial wrote as a sum:

```rust
/// Longest kind that a request or a state may name: the longest name of a kind, and its
/// keyword behind it.
pub const VIOLATION_KIND_ASKED_MAX_BYTES: usize = 512;
```

`SCHEMA_VALUES_MAX` and the 16 KiB for patterns are the two that a user could meet. A record of 64 MiB has 4,000,000 values when each takes 16 bytes.

### The language of a check (the Schema reference by s1, both engines by a2 and d)

The order for one value. "Kind" is what stands behind the ` · `; it is the keyword unless said.

| # | Keyword | Message | Path of the violation |
|---|---|---|---|
| 1 | `false` as a schema | `nothing is allowed here`; kind `not allowed`; nothing more is asked | the value |
| 2 | `type` | `expected T, got ACTUAL`, `expected T or U, got ACTUAL`, the types in the order string, number, integer, boolean, null, array, object; ACTUAL is never `integer`; nothing more is asked | the value |
| 3 | `enum` | `not one of A, B, C, D, E`, with `, …` when there are more than 5 | the value |
| 4 | `const` | `expected V` | the value |
| 5 | `format` | `not a valid FORMAT` | the value |
| 6 | `minLength`, `maxLength` | `shorter than N characters`, `longer than N characters` (counted as Unicode characters, not as UTF-16 units) | the value |
| 7 | `pattern` | `does not match the regular expression PATTERN` | the value |
| 8 | `minimum`, `exclusiveMinimum`, `maximum`, `exclusiveMaximum`, `multipleOf` | `less than N`, `not more than N`, `more than N`, `not less than N`, `not a multiple of N`; N as the schema writes it | the value |
| 9 | `minItems`, `maxItems`, `uniqueItems` | `fewer than N items`, `more than N items`, `two items are the same` | the list |
| 10 | `prefixItems`, `items` | those of the items, in their order | the item |
| 11 | `contains` (`minContains` when it is given), `maxContains` | `fewer than N items fit "contains"`, `more than N items fit "contains"` | the list |
| 12 | `minProperties`, `maxProperties` | `fewer than N keys`, `more than N keys` | the object |
| 13 | `required`, in the order of the schema | `missing "name"` | the object |
| 14 | `dependentRequired`, in the order of the schema | `missing "name", because there is "other"` | the object |
| 15 | each member in the order of the record: `properties`, then `patternProperties` in the order of the schema, then `additionalProperties` when neither knew it | those of the member; for `additionalProperties: false`: `unexpected "name"` | the member |
| 16 | `propertyNames`, in the order of the record | `the name "x" is not allowed` | the member |
| 17 | `dependentSchemas` | those that they find | |
| 18 | `$ref`, `$dynamicRef`, `allOf` | those that they find | |
| 19 | `anyOf` | `fits none of the schemas in "anyOf"` | the value |
| 20 | `oneOf` | `fits none of the schemas in "oneOf"`, `fits more than one of the schemas in "oneOf"` | the value |
| 21 | `not` | `fits the schema in "not"` | the value |
| 22 | `if` with `then` or `else` | those that they find; `if` itself says nothing | |
| 23 | `unevaluatedItems`, `unevaluatedProperties` | those of the item or member; with `false`: `unexpected item`, `unexpected "name"` | the item or member |

A value from the schema or a name in a message is cut after 60 characters with `…`, a whole message after 400. **Kinds** are those of decision 10; for rows 14 and 13 the name of the missing member is part of it, for `additionalProperties: false`, `propertyNames` and `unevaluatedProperties: false` the kind is that of the object: `labels · additionalProperties`.

**Refused schemas.** The message begins with one of three texts, then the reason:

| Code | Message | When |
|---|---|---|
| `schema` | `Not valid JSON: REASON (line L, column C)` | the text is not one JSON value |
| `schema` | `Not a valid schema: PLACE REASON`, PLACE as `#/properties/a/type`, cut after 200 bytes | a keyword has a value of the wrong form; a reference leads to nothing or back to itself; a pattern does not compile; a limit |
| `schema_ref` | ``References to other files or URLs are not followed: `REFERENCE` `` | a `$ref` or `$dynamicRef` leads outside |

A text that is JSON and neither an object nor `true` or `false`: `Not a valid schema: a schema is a JSON object`.

### Core: the engine (`schema.rs`; reading by a1, checking by a2)

```rust
/// The kind of a record that is not one valid JSON value.
pub const BROKEN_KIND: &str = "not valid JSON";

/// Why a text is no schema that can be used. Its text is the sentence for the user.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SchemaError {
    /// The text is not JSON.
    #[error("Not valid JSON: {reason} (line {line}, column {column})")]
    NotJson {
        /// What is wrong.
        reason: crate::scan::JsonFault,
        /// Counted from 1.
        line: u64,
        /// Counted from 1, in UTF-16 units.
        column: u64,
    },
    /// It is JSON and no schema.
    #[error("Not a valid schema: {reason}")]
    NotASchema {
        /// The place in the schema and what is wrong there.
        reason: String,
    },
    /// It needs something outside of itself.
    #[error("References to other files or URLs are not followed: `{reference}`")]
    Outside {
        /// The reference, cut after 200 characters.
        reference: String,
    },
}

/// A schema that is ready to check records, by several threads at once.
pub struct Schema {
    tree: read::Tree,
}

/// See [`Schema::outline`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outline {
    /// The regular expressions in it.
    pub patterns: Vec<String>,
    /// How many values its text has. Each takes at most [`SCHEMA_VALUE_BYTES`] once it is read.
    pub values: u64,
}

/// What a schema says about a record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checked {
    /// It fits.
    Fits,
    /// It is not one valid JSON value.
    Broken,
    /// It breaks the schema.
    Breaks(Violations),
    /// It has too many values, or it takes too much work: nobody knows.
    Untested,
}

/// What breaks the schema in a record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Violations {
    /// Each kind once, in the order in which it was found.
    pub kinds: Vec<String>,
    /// There are kinds that are not in `kinds`: their name is too long, or there are
    /// too many of them.
    pub has_others: bool,
    /// The first ones.
    pub first: Vec<Violation>,
}

/// One way in which a record breaks the schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// The value at fault; for a missing member, the object around it.
    pub path: Vec<PathStep>,
    /// What is wrong, for the user.
    pub message: String,
}

impl Schema {
    /// Reads a schema of draft 2020-12. It needs no more stack than any other function: the
    /// text can be nested in any way.
    ///
    /// # Errors
    ///
    /// The first thing that is wrong with it.
    pub fn read(text: &str) -> Result<Self, SchemaError>;

    /// What a schema would take, found without reading it as one and without compiling a
    /// regular expression: the caller makes room first.
    ///
    /// Neither this nor [`read`](Self::read) asks how long the text is. Who takes it from outside
    /// asks for [`SCHEMA_MAX_BYTES`](crate::limits::SCHEMA_MAX_BYTES) first: the server, before
    /// it hands the text on.
    ///
    /// # Errors
    ///
    /// [`SchemaError::NotJson`], and [`SchemaError::NotASchema`] when it is above a limit.
    pub fn outline(text: &str) -> Result<Outline, SchemaError>;

    /// Checks one record; no violation is described. Needs the stack of
    /// [`STACK_BYTES`](crate::cond::STACK_BYTES).
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] soon after `cancel` is set.
    pub fn check(&self, text: &[u8], cancel: &Cancel) -> Result<Checked, Error>;

    /// The same, with the first `most` violations. `steps` is what may still be done for
    /// several records together; it goes down by the work on this one. When it is not enough,
    /// the answer is [`Checked::Untested`].
    ///
    /// # Errors
    ///
    /// As [`check`](Self::check).
    pub fn explain(
        &self,
        text: &[u8],
        most: usize,
        steps: &mut u64,
        cancel: &Cancel,
    ) -> Result<Checked, Error>;
}


/// The number of "other kinds": of all that came when the table was full.
pub const OTHER_KINDS: u32 = 0;

/// Gives each kind a number, up to [`VIOLATION_KINDS_MAX`] of them. All passes that use one
/// schema share one table, so a number means the same in each of their results.
#[derive(Debug, Default)]
pub struct KindTable {
    known: RwLock<HashMap<Box<str>, u32>>,
}

impl KindTable {
    /// The number of a kind, from 1. [`OTHER_KINDS`] when the table is full.
    pub fn number(&self, kind: &str) -> u32 {
        let known = self.known.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(&number) = known.get(kind) {
            return number;
        }
        let is_full = known.len() == VIOLATION_KINDS_MAX;
        drop(known);
        if is_full {
            return OTHER_KINDS;
        }
        let mut known = self.known.write().unwrap_or_else(PoisonError::into_inner);
        let next = u32::try_from(known.len() + 1).unwrap_or(OTHER_KINDS);
        match known.get(kind) {
            Some(&number) => number,
            None if known.len() == VIOLATION_KINDS_MAX => OTHER_KINDS,
            None => {
                known.insert(kind.into(), next);
                next
            }
        }
    }

    /// The names of these numbers; `None` for [`OTHER_KINDS`].
    #[must_use]
    pub fn names(&self) -> HashMap<u32, String> {
        let known = self.known.read().unwrap_or_else(PoisonError::into_inner);
        let names = known.iter();
        names
            .map(|(kind, &number)| (number, kind.to_string()))
            .collect()
    }
}
```


a1 writes this interface whole; `check` and `explain` say `Untested` until a2. What the trial showed to be needed stands in their sections.

### Core: kinds in a pass (written by s2)

On `main` since s2. For c1:

```rust
/// What a test notes about one record beside its verdict. The pass empties it before it asks
/// about the next record, and counts what is in it only for a record that counts itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notes { /* … */ }

impl Notes {
    /// The record is of this kind. The test says it once for each record and kind, and it has
    /// at most a few thousand different kinds: each chunk keeps those of its records.
    pub fn add_kind(&mut self, kind: u32);

    /// The record was read and could not be tested to its end. It counts as too large to
    /// test, it is no match, and it has no kind, whatever else the test says.
    pub fn is_not_tested(&mut self);
}

pub trait RecordTest: Send + Sync {
    /// The same as `test`, for a pass: the test can note more about the record than its
    /// verdict. The same record always gets the same notes, too.
    fn test_noting(
        &self,
        record: &Candidate<'_>,
        cancel: &Cancel,
        _notes: &mut Notes,
    ) -> Result<Verdict, Error> {
        self.test(record, cancel)
    }
    // …
}

pub struct Count {
    // …
    /// How many of the records have each kind that the test has noted, going up by the number
    /// of the kind. None has 0. Empty for a test that notes none.
    pub kinds: Vec<(u32, u64)>,
}
```

What a test has to keep to:

- **The same text always gets the same notes.** After a change the old text of a record is tested once more, and its kinds are taken off. When they are not those that were counted, the pass ends with `Error::Changed`. A `KindTable` keeps to this: a kind that was one of the others stays one.
- A record for which `cannot_match` is true, and one that `whole_chunk` answers, has no kinds. One with kinds belongs to `Answered::open`.
- A record that is marked deleted is in the list when it matches, and its kinds do not count.
- A test that wraps another one hands on `test_noting`, too.

### Core: inference (written by b)

`Profile` gets `pub shape: Shape`, "What a schema is made from. Of an object container, the shape of the values of its members."

```rust
/// What the sampled records look like, as far as a schema can say it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    /// The first one is the record itself.
    pub(super) nodes: Vec<Node>,
}

/// A schema that was made from a sample.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inferred {
    /// Indented by two blanks, as `JSON.stringify` writes it.
    pub text: String,
    /// Fields were left out, so that the text is not too long.
    pub is_partly: bool,
}

impl Shape {
    /// The schema, at most `most` bytes long. What has no room is left out, the deepest
    /// fields first: the schema then says nothing about them.
    #[must_use]
    pub fn to_schema(&self, most: usize) -> Inferred;
}
```


### Protocol (written by s2)

On `main` since s2:

```diff
--- crates/bigjson/src/protocol/fields.rs
@@
     /// The text of the schema, indented.
     pub schema: String,
+    /// Fields were left out, because the text would be too long. Absent means no.
+    #[serde(default, skip_serializing_if = "is_false")]
+    #[ts(as = "Option<bool>", optional)]
+    pub partly: bool,
 }
--- crates/bigjson/src/protocol/sessions.rs
@@
 use super::events::ErrorCode;
 use super::stages::{Stage, StageId};
+use super::views::SchemaShow;
 
 /// The name of a session's folder. It stays when the session is renamed. Taken from
@@
     #[ts(optional)]
     pub stage: Option<StageId>,
+    /// Its schema check. Absent: it was never used, or it is as it is at first.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub check: Option<SessionCheck>,
+}
+
+/// The schema check of a container. `filter` is then the filter to which the user goes back.
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
+pub struct SessionCheck {
+    /// The check is on the screen, and not the filter.
+    #[serde(default, skip_serializing_if = "is_false")]
+    #[ts(as = "Option<bool>", optional)]
+    pub on: bool,
+    /// The text that the user has written. Absent: the inferred schema.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub schema: Option<String>,
+    pub show: SchemaShow,
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    #[ts(optional)]
+    pub kind: Option<String>,
 }
 
--- crates/bigjson/src/protocol/views.rs
@@
         #[ts(optional)]
         kind: Option<String>,
+        /// The chain of stages, as for a filter: only their records are checked. Absent:
+        /// all records are.
+        #[serde(default, skip_serializing_if = "Vec::is_empty")]
+        #[ts(as = "Option<Vec<StageFilter>>", optional)]
+        within: Vec<StageFilter>,
     },
 }
```


`ViewCount.kinds`, `ViewRecord.{reason, violations, kinds}`, `BulkWhere::Schema` and the codes `schema` and `schema_ref` are there since phase 0. `kinds` of a count is there in every `view.count` of a check, also when it is empty; it never names a kind without records. `kind` in a spec wins over `show`.

`BulkWhere::Schema` has `within?` from phase 3.

**The state of a session** (written by s2, on `main`; a check that is too long goes in `view_of` and in `session.save`):

```diff
--- crates/bigjson/src/saved_sessions/content.rs
@@
 use crate::failure::Failure;
 use crate::protocol::{
-    ContainerPath, ErrorCode, FileKind, HistoryEntry, SessionAnchor, SessionPlace, SessionStage,
-    SessionView, StageId,
+    ContainerPath, ErrorCode, FileKind, HistoryEntry, SessionAnchor, SessionCheck, SessionPlace,
+    SessionStage, SessionView, StageId,
 };
 
@@
     #[serde(skip_serializing_if = "Option::is_none")]
     stage: Option<StageId>,
+    #[serde(skip_serializing_if = "Option::is_none")]
+    check: Option<SessionCheck>,
     #[serde(flatten)]
     unknown: Others,
@@
             stages: place.take("stages")?.unwrap_or_default(),
             stage: place.take("stage")?,
+            check: place.take("check")?,
             container,
         });
@@
         stages: place.stages.clone(),
         stage: place.stage,
+        check: place.check.clone(),
     }
 }
```


### Server (`session/check.rs`; views by c1, reasons by c2)

For c1, c2 and q: `CompiledCheck { shared, wanted, within }` is to a check what `CompiledFilter` is to a filter. `Filter::open_check(files, track, check, moment)` gives a `Filter` like any other view with a test, so `count`, `windows`, `again` and everything that hangs on a `Filter` is one path. `BySchema` is the `RecordTest`; its `test` is the plain verdict, its `test_noting` notes the kinds as numbers of the `KindTable` in `Shared`. The name of its pass is `schema:[number, wanted, within]`, where the number is that of the `Shared`.

As the trial had it. `Filter` changes so that its test can be of either kind. The diff is from the trial of s2. `check.scope()` gives the `BulkWhere::Schema` of the check, with its stages:

```diff
--- crates/bigjson/src/session/filter.rs
@@
 use self::follow::{At, OnRoute, Reached, Seen, news_to};
 use super::chain::Chain;
+use super::check::{BySchema, CompiledCheck, Shared, kinds_of};
 use super::message::bad_request;
 use super::tab::{Event, Tab};
@@
 
 impl CompiledFilter {
+    pub(super) fn name(&self) -> &str {
+        &self.name
+    }
+
     /// `list` is what the view will show.
     ///
@@
     /// These two name its pass, with the `rev`: see [`again_at`](Self::again_at).
     name: String,
-    test: Arc<ByCondition>,
+    test: Arc<dyn RecordTest>,
+    /// The schema, when the view is a schema check.
+    check: Option<Arc<Shared>>,
     scope: BulkWhere,
     highlights: Vec<Highlight>,
@@
 }
 
+/// What a view asks its pass, a filter as well as a schema check.
+struct Asked {
+    name: String,
+    test: Arc<dyn RecordTest>,
+    check: Option<Arc<Shared>>,
+    scope: BulkWhere,
+    highlights: Vec<Highlight>,
+    unindexed: Vec<String>,
+    /// The condition with its room. A check has one only within stages.
+    keeps: Option<(Placed, Room)>,
+}
+
 /// A part of a pass that keeps it going, and is counted.
 ///
@@
 pub(crate) struct Held<T> {
     pub pass: T,
-    condition: Placed,
+    condition: Option<Placed>,
     in_use: InUse,
 }
@@
             .map(highlight)
             .collect();
+        let asked = Asked {
+            name,
+            test: Arc::new(ByCondition::new(&condition, files.reader_for(track))),
+            check: None,
+            scope,
+            highlights,
+            unindexed: files.unindexed(track, condition.condition().reads()),
+            keeps: Some((condition, room)),
+        };
+        Self::open_asked(files, track, asked, moment)
+    }
+
+    /// The same for a schema check. No text is marked in it, and no index answers it.
+    ///
+    /// # Errors
+    ///
+    /// Those of [`open`](Self::open).
+    pub(super) fn open_check(
+        files: &Files,
+        track: &Arc<Track>,
+        check: CompiledCheck,
+        moment: Moment,
+    ) -> Result<Self, Failure> {
+        let (name, scope) = (check.name(), check.scope());
+        let CompiledCheck {
+            shared,
+            wanted,
+            within,
+        } = check;
+        let mut inner: Option<Arc<dyn RecordTest>> = None;
+        let mut keeps = None;
+        if let Some(filter) = within {
+            inner = Some(Arc::new(ByCondition::new(&filter.condition, None)));
+            keeps = Some((filter.condition, filter.room));
+        }
+        let asked = Asked {
+            name,
+            test: Arc::new(BySchema {
+                shared: Arc::clone(&shared),
+                wanted,
+                within: inner,
+            }),
+            check: Some(shared),
+            scope,
+            highlights: Vec::new(),
+            unindexed: Vec::new(),
+            keeps,
+        };
+        Self::open_asked(files, track, asked, moment)
+    }
+
+    fn open_asked(
+        files: &Files,
+        track: &Arc<Track>,
+        asked: Asked,
+        moment: Moment,
+    ) -> Result<Self, Failure> {
+        let Asked {
+            name,
+            test,
+            check,
+            scope,
+            highlights,
+            unindexed,
+            keeps,
+        } = asked;
+        let (condition, room) = keeps.unzip();
         let (sender, news) = watch::channel(());
         let sender = Arc::new(sender);
         let (tell, has_news) = news_to(&sender);
         let passes = files.passes();
-        let test = Arc::new(ByCondition::new(&condition, files.reader_for(track)));
-        let asked = Arc::<ByCondition>::clone(&test);
-        let unindexed = files.unindexed(track, condition.condition().reads());
+        let asked = Arc::clone(&test);
         let failures_before = track.index_failures();
         let held = Held {
@@
             name,
             test,
+            check,
             scope,
             highlights,
@@
             turn: Mutex::default(),
             is_stopped: AtomicBool::new(false),
-            room: Mutex::new(Some(room)),
+            room: Mutex::new(room),
             news,
             told: Mutex::new(Told::Nothing),
@@
     }
 
+    /// The schema, when the view is a schema check.
+    pub(super) fn check(&self) -> Option<&Arc<Shared>> {
+        self.check.as_ref()
+    }
+
     pub(super) fn highlights(&self) -> Vec<Highlight> {
         self.highlights.clone()
@@
         }
         let (held, moment) = self.now()?;
-        let test: Arc<dyn RecordTest> = Arc::<ByCondition>::clone(&self.test);
+        let test = Arc::clone(&self.test);
         let asked = Arc::clone(&test);
         // Without a lock: opening a pass can end others.
@@
 }
 
-fn view_count(view: ViewId, count: Count) -> ViewCount {
+fn view_count(view: ViewId, count: Count, check: Option<&Shared>) -> ViewCount {
+    let kinds = check.map(|shared| kinds_of(shared, &count.kinds));
     ViewCount {
         view,
@@
         elapsed: u64::try_from(count.elapsed.as_millis()).unwrap_or(u64::MAX),
         ticks: count.density,
-        kinds: None,
+        kinds,
         from_index: (count.from_index > 0.0).then_some(count.from_index),
     }
--- crates/bigjson/src/session/filter/follow.rs
@@
         Ok(Seen {
             is_quiet: is_quiet && !count.done && failure.is_none(),
-            count: view_count(view, count),
+            count: view_count(view, count, self.check.as_deref()),
             failure,
             rev,
--- crates/bigjson/src/session/windows.rs
@@
 use tokio::time::{Instant, sleep_until};
 
+use super::check::Reasons;
 use super::filter::{Filter, Held, Looks, Pace, Rows};
 use super::requests::Context;
@@
     let (mut looks, mut pace) = (Looks::new(), Pace::new());
     let mut told = 0;
+    let mut reasons = filter.check().map(Reasons::new);
     loop {
         looks.next().await;
@@
             let asked = ask(context, view, move |track| {
                 let found = matches.pass.search.next(search.left, &cancel)?;
-                let part = drawn((track, &*laid), search, found, &cancel)?;
-                Ok((part, matches))
+                let part = drawn((track, &*laid), search, found, reasons.as_mut(), &cancel)?;
+                Ok((part, matches, reasons))
             });
             let part: Part;
-            (part, matches) = asked.await?;
+            (part, matches, reasons) = asked.await?;
             search = part.rest;
             let checked = matches.pass.search.checked();
@@
             ..search
         })),
-        (None, End::End) => Ok(Start::Nowhere(drawn(over, search, found, cancel)?)),
+        (None, End::End) => Ok(Start::Nowhere(drawn(over, search, found, None, cancel)?)),
         (None, _) => Ok(Start::Ahead),
     }
@@
     };
     match found {
-        Some(found) => drawn(over, search, found, cancel),
+        Some(found) => drawn(over, search, found, None, cancel),
         None => Ok(Part::empty(Some(WindowEnd::Pending), search)),
     }
@@
     search: Search,
     found: FoundRows,
+    mut reasons: Option<&mut Reasons>,
     cancel: &Cancel,
 ) -> Result<Part, Error> {
@@
         let row = &found.rows[if is_forward { at } else { count - 1 - at }];
         let drawn = draw_row(container, laid, row, search.whole, cancel)?;
-        let record = view_record(row, drawn);
+        let mut record = view_record(row, drawn);
+        if let Some(reasons) = &mut reasons {
+            bytes += reasons.put_into(&mut record, row, (container, laid), cancel)?;
+        }
         bytes += record.text.len() as u64;
         // The ways to what was changed can be as long as names are.
```


What a pass asks, and the reasons (`session/check.rs`). `shared.schema` was in the kept test there; see "Decisions left to the package" of c1 for what has to be different:

```rust
/// Which records a check shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Wanted {
    Violations,
    Matches,
    Kind(String),
}

/// A schema check that is ready to be opened.
pub(crate) struct CompiledCheck {
    pub shared: Arc<Shared>,
    pub wanted: Wanted,
    /// The stages above it.
    pub within: Option<CompiledFilter>,
}

impl CompiledCheck {
    /// Two checks with one name have the same records and the same numbers of kinds.
    pub fn name(&self) -> String {
        let wanted = match &self.wanted {
            Wanted::Violations => "violations".to_owned(),
            Wanted::Matches => "matches".to_owned(),
            Wanted::Kind(kind) => format!("kind:{kind}"),
        };
        let within = self.within.as_ref().map(CompiledFilter::name);
        let number = self.shared.number;
        format!("schema:{}", serde_json::json!([number, wanted, within]))
    }
}

/// A schema asks a pass about each record.
pub(crate) struct BySchema {
    pub shared: Arc<Shared>,
    pub wanted: Wanted,
    /// Only the records that it lets through are checked.
    pub within: Option<Arc<dyn RecordTest>>,
}

impl BySchema {
    fn is_wanted(&self, checked: &Checked, notes: &mut Notes) -> bool {
        let table = &self.shared.kinds;
        match checked {
            Checked::Fits => self.wanted == Wanted::Matches,
            Checked::Untested => {
                notes.is_not_tested();
                false
            }
            Checked::Broken => {
                notes.add_kind(table.number(BROKEN_KIND));
                match &self.wanted {
                    Wanted::Violations => true,
                    Wanted::Matches => false,
                    Wanted::Kind(kind) => kind == BROKEN_KIND,
                }
            }
            Checked::Breaks(found) => {
                let mut has_others = found.has_others;
                for kind in &found.kinds {
                    match table.number(kind) {
                        OTHER_KINDS => has_others = true,
                        number => notes.add_kind(number),
                    }
                }
                if has_others {
                    notes.add_kind(OTHER_KINDS);
                }
                match &self.wanted {
                    Wanted::Violations => true,
                    Wanted::Matches => false,
                    Wanted::Kind(kind) => found.kinds.contains(kind),
                }
            }
        }
    }
}

impl RecordTest for BySchema {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.test_noting(record, cancel, &mut Notes::default())
    }

    fn test_noting(
        &self,
        record: &Candidate<'_>,
        cancel: &Cancel,
        notes: &mut Notes,
    ) -> Result<Verdict, Error> {
        if let Some(within) = &self.within {
            let verdict = within.test(record, cancel)?;
            if verdict.truth != Truth::True {
                return Ok(verdict);
            }
        }
        let Some(text) = record.text else {
            return Ok(Verdict {
                truth: Truth::Unknown,
                valid: None,
            });
        };
        let checked = self.shared.schema.check(text, cancel)?;
        Ok(Verdict {
            valid: Some(checked != Checked::Broken),
            truth: self.is_wanted(&checked, notes).into(),
        })
    }

    fn cannot_match(&self, text: &[u8]) -> bool {
        let within = self.within.as_ref();
        within.is_some_and(|within| within.cannot_match(text))
    }

    fn needs_number(&self) -> bool {
        let within = self.within.as_ref();
        within.is_some_and(|within| within.needs_number())
    }
}

/// Says beside the rows of one window why their records break the schema. It goes with the
/// window from one part to the next, each of which is made on another thread.
pub(super) struct Reasons {
    shared: Arc<Shared>,
    /// Bytes of records that may still be read again for it.
    left: u64,
    /// Steps of work that may still be done for it.
    steps: u64,
}

const TOO_MUCH_TO_SAY: &str = "too much to look at here to say what is wrong";

impl Reasons {
    pub fn new(shared: &Arc<Shared>) -> Self {
        Self {
            shared: Arc::clone(shared),
            left: EXPLAINED_MAX_BYTES,
            steps: EXPLAINED_MAX_STEPS,
        }
    }

    /// Puts the violations of a record into its row: of the text that the row shows, with its
    /// pending changes, and it is read only here. Gives the bytes of what it has put there.
    /// Blocks.
    ///
    /// # Errors
    ///
    /// Those of reading, and [`Error::Cancelled`].
    pub fn put_into(
        &mut self,
        shown: &mut ViewRecord,
        row: &Row,
        (container, laid): (&dyn Container, &dyn Laid),
        cancel: &Cancel,
    ) -> Result<u64, Error> {
        let now = match &row.of {
            RowOf::File(record) => match laid.now(record, Look::Whole, cancel) {
                Err(Error::TooLarge { .. }) => return Ok(Self::says_nothing(shown)),
                now => now?,
            },
            RowOf::New(_) => None,
        };
        let size = match (&row.of, &now) {
            (RowOf::New(new), _) => new.text.len() as u64,
            (RowOf::File(_), Some(now)) => now.text.size(),
            // The end of one that is still being indexed is not known.
            (RowOf::File(record), None) => match record.text() {
                Some(span) => span.len(),
                None => return Ok(0),
            },
        };
        let Some(left) = self.left.checked_sub(size) else {
            return Ok(Self::says_nothing(shown));
        };
        self.left = left;
        let text = match (&row.of, &now) {
            (RowOf::New(new), _) => Cow::Borrowed(&*new.text),
            (RowOf::File(_), Some(now)) => Cow::Owned(now.text.read_span(Span::new(0, size))?),
            (RowOf::File(record), None) => {
                let span = record.text().ok_or(Error::Changed)?;
                Cow::Owned(container.bytes().read_span(span)?)
            }
        };
        let schema = &self.shared.schema;
        match schema.explain(&text, VIOLATIONS_PER_RECORD_MAX, &mut self.steps, cancel)? {
            Checked::Fits => shown.valid = Some(true),
            Checked::Untested => return Ok(Self::says_nothing(shown)),
            Checked::Broken => shown.kinds = vec![BROKEN_KIND.to_owned()],
            Checked::Breaks(found) => {
                shown.valid = Some(true);
                shown.kinds = found.kinds;
                shown.kinds.truncate(VIOLATIONS_PER_RECORD_MAX);
                let violations = found.first.into_iter().map(|one| Violation {
                    path: ValuePath(one.path.into_iter().map(step).collect()),
                    message: one.message,
                });
                shown.violations = violations.collect();
                shown.reason = shown.violations.first().map(|one| one.message.clone());
            }
        }
        Ok(length_of(&shown.violations) as u64)
    }

    /// A broken record keeps the reason that it has.
    fn says_nothing(shown: &mut ViewRecord) -> u64 {
        if shown.valid != Some(false) {
            shown.reason = Some(TOO_MUCH_TO_SAY.to_owned());
        }
        0
    }
}
```


`reasons.put_into` is called in `drawn`, behind `view_record`: see the diff above and package c2. `Shared`:

```rust
/// A schema that views use, with the numbers of its kinds.
pub(crate) struct Shared {
    schema: Schema,
    kinds: KindTable,
    /// Stands in the names of its passes, so that a kept result is never read with the
    /// numbers of another table.
    number: u64,
}
```


and the kinds of a count for the page:

```rust
/// The kinds of a count for the page: the most frequent first, "other kinds" last.
pub(super) fn kinds_of(shared: &Shared, counted: &[(u32, u64)]) -> Vec<KindCount> {
    let names = shared.kinds.names();
    let mut kinds: Vec<KindCount> = counted
        .iter()
        .map(|&(number, count)| KindCount {
            kind: names.get(&number).cloned(),
            count,
        })
        .collect();
    kinds.sort_by(|one, other| {
        let key = |it: &KindCount| (it.kind.is_none(), std::cmp::Reverse(it.count));
        key(one)
            .cmp(&key(other))
            .then_with(|| one.kind.cmp(&other.kind))
    });
    kinds
}
```


### TypeScript: the check of a place (`schemacheck.ts`; the types and the four functions by s3, the class by w)

```ts
// The schema check of a container: the schema, which records are listed, and what the user
// can do with it (UI reference, section 6). The tab keeps it; the server only sees views.
import type { Client, RequestError } from './client.ts';
import type { Place, TabPlace } from './files.ts';
import type { SchemaShow, SessionCheck, StageFilter, ViewSpec } from './protocol/index.ts';

const nothing = () => {};

/** The schema check of a place, from its first use on. It stays while the filter is on the screen. */
export interface Check {
  /** The check is on the screen, and not the filter. */
  readonly isOn: boolean;
  /** The text that the records are checked with. `null`: it is still being inferred. */
  readonly schema: string | null;
  /** The user has written it. Otherwise it was inferred. */
  readonly isEdited: boolean;
  /** Fields were left out of the inferred schema. */
  readonly isPartly: boolean;
  readonly show: SchemaShow;
  /** Only records with this kind of violation are listed. */
  readonly kind: string | null;
  /** The filter to which the user goes back. */
  readonly filter: string;
}

/** What stands in the drawer. It is not part of the view. */
export interface CheckDraft {
  readonly text: string;
  /** Why it is not used. `null`: it is, or nobody has looked yet. */
  readonly refused: string | null;
}

/** What the actions need of the session. `Session` makes one; nobody else does. */
export interface CheckHost {
  readonly client: Client;
  /** The place on the screen. */
  readonly place: TabPlace | null;
  /**
   * Opens the view of a place with this check, in the stage on the screen. The view of
   * before stays until then. `'open'`: it is on the screen. `'replaced'`: a newer request has
   * come. Otherwise why it was refused; the view of before stays. `schema` and `schema_ref`
   * were told to nobody, every other reason was.
   */
  open(place: TabPlace, check: Check): Promise<'open' | 'replaced' | RequestError>;
  /** Tells `check`, and what else hangs on it. */
  changed(place: TabPlace): void;
  /** The user did something here: only then the tab saves what it shows. */
  moved(): void;
  tell(message: string): void;
}

/** As a check is when it is used for the first time. */
export const newCheck = (filter: string): Check => ({
  ...{ isOn: true, schema: null, isEdited: false, isPartly: false },
  ...{ show: 'violations', kind: null, filter },
});

/** The filter is on the screen again; the schema stays. */
export const offCheck = (check: Check | null): Check | null => check && { ...check, isOn: false };

/** The records of a check. `null` while the schema is not known: then all records are listed. */
export function specOf(check: Check, within: readonly StageFilter[]): ViewSpec | null {
  const { schema, show, kind } = check;
  if (schema === null) return null;
  return {
    ...{ mode: 'schema', schema, show },
    ...(kind !== null && { kind }),
    ...(within.length > 0 && { within: [...within] }),
  };
}

/** What a session remembers of it. `undefined`: nothing that is worth it. */
export function savedCheck({ check, schemaDraft }: Place): SessionCheck | undefined {
  if (!check || (!check.isOn && !check.isEdited)) return undefined;
  const { isOn, isEdited, show, kind } = check;
  // One that was refused, so that no view has it, is still the text of the user.
  const schema = check.schema ?? schemaDraft?.text;
  return {
    ...(isOn && { on: true }),
    ...(isEdited && schema !== undefined && { schema }),
    show,
    ...(kind !== null && { kind }),
  };
}

/** The other way round. Anybody can have written the state. */
export function restoredCheck(saved: SessionCheck | undefined, filter: string): Check | null {
  if (!saved) return null;
  const { on = false, schema, show, kind } = saved;
  return {
    ...{ isOn: on, schema: schema ?? null, isEdited: schema !== undefined, isPartly: false },
    ...{ show, kind: kind ?? null, filter },
  };
}

export class SchemaChecks {
  readonly #host: CheckHost;

  constructor(host: CheckHost) {
    this.#host = host;
  }

  /** The mode switch. `false` goes back to the filter of before. */
  async setOn(_isOn: boolean): Promise<void> {
    nothing();
  }

  /** `Does not fit`, `Fits` (both clear the kind), a kind, or every kind (`null`). */
  async showOnly(_what: { show: SchemaShow } | { kind: string | null }): Promise<void> {
    nothing();
  }

  /** What was typed in the drawer. It is used when it is a schema. */
  async edit(_text: string): Promise<void> {
    nothing();
  }

  /** `Reset to inferred`: asks for the schema again. */
  async reset(): Promise<void> {
    nothing();
  }

  /**
   * Asks for the inferred schema when a place needs it and has none, unless one of the user was
   * refused. The session calls it each time that a place comes on the screen, also when the
   * connection is back.
   */
  async load(place: TabPlace): Promise<void> {
    if (place.check?.isOn && !place.check.isEdited && place.check.schema === null) this.#host.changed(place);
  }
}
```


### TypeScript: hooks (written by s3, tried on phase 3)

```diff
--- web/src/files.ts
@@
   ViewCount,
 } from './protocol/index.ts';
+import { type Check, type CheckDraft, restoredCheck } from './schemacheck.ts';
 import type { Left, Shown } from './stages.ts';
 import * as records from './texts/records.ts';
@@
   /** The indexes of the container. `null` until they are known. */
   readonly indexes: ContainerIndexes | null;
-  /** `null`: all records of the container are shown. */
+  /**
+   * `null`: all records of the container are shown. While a schema check is on, its text is
+   * empty: the filter to which the user goes back is in `check`.
+   */
   readonly filter: AppliedFilter | null;
+  /** The schema check. `null`: it was never used here. */
+  readonly check: Check | null;
+  /** What stands in the drawer; `null`: the schema that is used. */
+  readonly schemaDraft: CheckDraft | null;
   /** The tree of the container. Empty: there is none, or it is not known yet. */
   readonly stages: readonly Stage[];
@@
   found = 0;
   filter: AppliedFilter | null = null;
+  check: Check | null = null;
+  schemaDraft: CheckDraft | null = null;
   stages: readonly Stage[] = [];
   stage: Shown = null;
@@
   untold: string | null = null;
   /** The view that is wanted, when the index of the file had not come to this list. */
-  waiting: { readonly text: string; readonly stage: Shown } | null = null;
+  waiting: { readonly text: string; readonly stage: Shown; readonly check: Check | null } | null = null;
   /** It was asked for again when the index had come to it. Only the end can bring news then. */
   wasReached = false;
@@
   stopCount: () => void = () => {};
   /**
-   * The view that is being opened, the text of its filter, and its stage. An answer to an
+   * The view that is being opened, the text of its filter, its stage and its check. An answer to an
    * older request is dropped.
    */
-  opening: { readonly text: string; readonly stage: Shown } | null = null;
+  opening: { readonly text: string; readonly stage: Shown; readonly check: Check | null } | null = null;
   /** The last view that was let go: the server can still speak of it after a save. */
   #before: Told | null = null;
@@
     this.#startAgain(depth);
     // The newest one comes last, and the file shows it.
-    for (const { container, filter, query, anchor, fraction, stages = [], stage } of places.toReversed()) {
+    for (const saved of places.toReversed()) {
+      const { container, filter, query, anchor, fraction, stages = [], stage, check } = saved;
       const place = this.placeAt(container, depth);
       this.place = place;
@@
         place.left.set(one.id, { anchor: one.anchor ?? null, fraction: one.fraction });
       }
-      const isFiltered = Boolean(filter) || place.stage !== null;
-      place.filter = isFiltered ? { text: filter ?? '', highlights: [], unindexed: [] } : null;
-      place.draft = filter ?? '';
+      place.check = restoredCheck(check, filter ?? '');
+      const text = place.check?.isOn ? '' : (filter ?? '');
+      const isFiltered = text !== '' || place.stage !== null || Boolean(place.check?.isOn);
+      place.filter = isFiltered ? { text, highlights: [], unindexed: [] } : null;
+      place.draft = text;
       place.query = query ?? null;
       place.anchor = anchor ? { ...anchor } : null;
--- web/src/help.ts
@@
     if (event.key.toLowerCase() === 's' && event.shiftKey) return actions.openSessions;
     if (event.key === 'i' || event.key === 'I') return session.active ? actions.openIndexes : null;
-    if (event.key === '/') return session.active ? focusFilter : null;
+    // During a schema check the field of the filter is not there.
+    if (event.key === '/') return session.active && !session.place?.check?.isOn ? focusFilter : null;
     if (event.key === 'g' || event.key === 'G') return session.active ? actions.goTo : null;
     if (event.key === 'n' || event.key === 'N') return session.active ? actions.nextStage : null;
--- web/src/panels.ts
@@
 import { mountRowActions } from './rowactions.ts';
 import { mountSaveAs } from './saveas.ts';
+import { mountSchemaPanel } from './schemapanel.ts';
 import type { Session } from './session.ts';
 import { mountSessions } from './sessionspanel.ts';
@@
   mountBulkEdit(session, () => exports.open());
   const drawers = makeDrawers();
+  mountSchemaPanel(session, drawers, signal);
   const saveAs = mountSaveAs(session, (file) => editor.hasDraft(file));
   const openSaveAs = (reason?: string, file?: FileTab) => saveAs.open(file, reason);
--- web/src/savestate.ts
@@
 import { SESSION_PLACES_MAX } from './limits.ts';
 import type { SessionPlace, SessionStage, SessionView, Stage } from './protocol/index.ts';
+import { savedCheck } from './schemacheck.ts';
 
 /**
@@
 const isMoved = (place: Place) => {
   const { anchor, filter, query, fraction } = place;
-  return anchor !== null || filter !== null || query !== null || fraction !== 0 || hasStages(place);
+  const isLookedAt = anchor !== null || filter !== null || query !== null || fraction !== 0;
+  return isLookedAt || hasStages(place) || savedCheck(place) !== undefined;
 };
 
@@
 const hasStages = (place: Place) => place.stages.length > 0 || (place as TabPlace).outline !== null;
 
+/** A tree and a schema of his own are work of the user, and come back from nowhere else. */
+const hasWork = (place: Place) => hasStages(place) || Boolean(place.check?.isEdited);
+
 const savedAnchor = (anchor: Anchor | null) => anchor && { id: anchor.id, line: anchor.line, px: anchor.px };
 
@@
   const stages = (place as TabPlace).outline ?? place.stages;
   const at = savedAnchor(anchor);
+  const text = place.check?.isOn ? place.check.filter : filter?.text;
+  const check = savedCheck(place);
   return {
     ...{ file, container: path },
-    ...(filter?.text && { filter: filter.text }),
+    ...(text && { filter: text }),
     ...(query !== null && { query }),
     ...(at && { anchor: at }),
@@
     ...(stages.length > 0 && { stages: stages.map((one) => savedStage(one, place)) }),
     ...(stage !== null && { stage }),
+    ...(check && { check }),
   };
 }
@@
   // A file that was never looked at would come back just the same.
   if (others.length === 0 && shown.path.length === 0 && !isMoved(shown)) return [];
-  // With too many, those go first that have no tree: a tree is work of the user.
+  // With too many, those go first that have no work of the user.
   const all = [shown, ...others];
-  const drops = all.filter((place) => place !== shown && !hasStages(place)).toReversed();
+  const drops = all.filter((place) => place !== shown && !hasWork(place)).toReversed();
   const dropped = new Set(drops.slice(0, Math.max(0, all.length - SESSION_PLACES_MAX)));
   const stay = all.filter((place) => !dropped.has(place)).slice(0, SESSION_PLACES_MAX);
@@
  * message takes, the file on the screen comes first, and others are not named at all: of them the
  * session keeps what it has. Of the file on the screen the list that it shows comes first, then
- * those without stages, because the session keeps the trees of lists that are not named.
+ * those with a schema of the user, then the others without stages: the session keeps the trees of
+ * lists that are not named, and nothing else of them.
  */
 export function viewOf(files: readonly FileTab[], active: FileTab | null): SessionView {
@@
   const [shown] = ofActive;
   const byWorth = ofActive.toSorted((one, other) => {
-    const worth = (place: SessionPlace) => (place === shown ? 0 : place.stages ? 2 : 1);
+    const worth = (place: SessionPlace) => {
+      if (place === shown) return 0;
+      if (place.check?.schema !== undefined) return 1;
+      return place.stages ? 3 : 2;
+    };
     return worth(one) - worth(other);
   });
--- web/src/session.ts
@@
 } from './protocol/index.ts';
 import { placesFor, viewOf } from './savestate.ts';
+import { type Check, type CheckHost, offCheck, SchemaChecks, specOf } from './schemacheck.ts';
 import { chainOf, type Shown, type StageHost, Stages } from './stages.ts';
 import { data, type Text } from './text.ts';
@@
   /** The tree of the container on the screen, the stage that is shown, what is edited, a count. */
   | 'stages'
+  /** The schema check: whether it is on, its schema, what is listed, what is typed. */
+  | 'check'
   /** Pending changes, the JSON editor, a save. */
   | 'changes'
@@
   /** Goes to this stage. */
   stage?: Shown;
+  /** With this check in place of the one that is there. */
+  check?: Check | null;
 }
 
@@
 
 /** What tells that something else may be on the screen. */
-const SCREEN_TOPICS: readonly Topic[] = ['frame', 'files', 'place', 'filter', 'stages'];
+const SCREEN_TOPICS: readonly Topic[] = ['frame', 'files', 'place', 'filter', 'stages', 'check'];
 
 /** Without the white space and the comments at its start. */
@@
   readonly stages: Stages;
   readonly changes: Changes;
+  readonly checks: SchemaChecks;
   readonly look = { wrap: false, colours: true };
   #files: TabFile[] = [];
@@
   /** The newest filter that the user asked for in each place, also when there is no answer yet. */
   readonly #wishes = new WeakMap<TabPlace, symbol>();
+  /** Why the newest view of a place was refused. */
+  readonly #whyRefused = new WeakMap<TabPlace, RequestError>();
   /** What was told about views whose `view.open` is not answered yet, as far as is known here. */
   readonly #early = new Map<ViewId, { count?: ViewCount; isBroken?: boolean }>();
@@
     this.stages = new Stages(this.#stageHost());
     this.changes = new Changes(this.#changeHost());
+    this.checks = new SchemaChecks(this.#checkHost());
     this.#theme = document.documentElement.dataset.theme === 'light' ? 'light' : 'dark';
     client.on('files.updated', ({ files }) => {
@@
   }
 
+  #checkHost(): CheckHost {
+    const session = this;
+    return {
+      client: this.client,
+      get place() {
+        return session.#place;
+      },
+      open: async (place, check) => {
+        this.#wishes.delete(place);
+        const text = check.isOn ? '' : check.filter;
+        const isOpen = await this.#open(place, text, { check });
+        if (isOpen) return 'open';
+        return this.#whyRefused.get(place) ?? 'replaced';
+      },
+      changed: (place) => {
+        if (place === this.#place) this.emit('check');
+      },
+      moved: () => this.#moved(),
+      tell: (message) => this.tell(message),
+    };
+  }
+
   get files(): readonly FileTab[] {
     return this.#files;
@@
           place.stage,
           place.stageChanges,
+          place.check,
         ])
       : '';
@@
     const isReached = !place.wasReached && Number(place.path[0]) < bytes;
     if (indexed < 1 && !isReached) return;
-    const { text, stage } = place.waiting;
+    const { text, stage, check } = place.waiting;
     place.waiting = null;
     place.wasReached = true;
-    void this.#open(place, text, { stage });
+    void this.#open(place, text, { stage, check });
     void this.#loadProfile(place);
     void this.#loadIndexes(place);
@@
     // With an outline, the tree comes before the view.
     if (!place.outline) void this.stages.load(place);
+    void this.checks.load(place);
     if (place.windows) {
       this.#tellGone();
@@
    */
   async #open(place: TabPlace, text = place.filter?.text ?? '', to: Opening = {}): Promise<boolean> {
-    const { held, stage = place.stage } = to;
+    const { held, stage = place.stage, check = place.check } = to;
     const { client } = this;
     const { limits } = client.hello ?? {};
     if (client.state !== 'open' || !limits) return false; // done when the connection is back
-    const request = { text, stage };
+    const request = { text, stage, check };
+    this.#whyRefused.delete(place);
     place.opening = request;
     place.failed = null;
@@
       clearTimeout(slow);
       this.#wishes.delete(place);
-      await this.#open(place, '', { stage: place.stage });
+      await this.#open(place, '', { stage: place.stage, check });
       return false;
     }
     const within = chainOf(place.stages, stage);
-    const isFiltered = text !== '' || within.length > 0;
-    const spec = isFiltered ? { mode: 'filter' as const, text, ...(within.length > 0 && { within }) } : null;
+    const checked = check?.isOn ? specOf(check, within) : null;
+    const isFiltered = text !== '' || within.length > 0 || checked !== null;
+    const filtered = { mode: 'filter' as const, text, ...(within.length > 0 && { within }) };
+    const spec = checked ?? (isFiltered ? filtered : null);
     place.waiting = null; // or it would take the place of this one
     const wasIndexed = place.file.indexed === 1;
@@
       const failure = asError(error);
       const isEarly = failure.code === 'container_gone' && place.path.length > 0 && !wasIndexed;
-      if (isEarly && !place.windows) this.#waitForIndex(place, text, stage);
+      if (isEarly && !place.windows) this.#waitForIndex(place, request);
       else this.#openFailed(place, text, failure);
       return null;
@@
     if (place.editor) windows.hintNow();
     const isTyped = held !== undefined && this.stages.writesTo(place) !== writes;
+    // The filter to go back to was one of the stage that is left.
+    place.check = check && stage !== place.stage ? { ...check, filter: '' } : check;
     if (stage !== place.stage) {
       const typed = place.draft;
@@
    * gone. The place stays as it is, with its stage and its filter, until that is known.
    */
-  #waitForIndex(place: TabPlace, text: string, stage: Shown): void {
+  #waitForIndex(place: TabPlace, wanted: NonNullable<TabPlace['waiting']>): void {
     place.opening = null;
-    place.waiting = { text, stage };
+    place.waiting = wanted;
     if (place === this.#place) {
       this.emit('filter');
@@
 
   #openFailed(place: TabPlace, text: string, error: RequestError): void {
+    const check = place.opening?.check ?? null;
     place.opening = null;
+    this.#whyRefused.set(place, error);
     const { code, message, span, link } = error;
     if (code === 'container_gone' && place.path.length > 0) {
@@
     }
     this.#wishes.delete(place); // it is answered, and what is wrong is told here
+    if (check?.isOn && (code === 'schema' || code === 'schema_ref')) {
+      this.#schemaRefused(place, check, message);
+      return;
+    }
     this.#act(() => {
       const isOnScreen = place === this.#place;
@@
   }
 
+  /**
+   * The drawer says why, and nothing else does. With a view on the screen that one stays. Without
+   * one, a schema from a session was refused: all records are listed, and its text stays for
+   * the user to mend.
+   */
+  #schemaRefused(place: TabPlace, check: Check, message: string): void {
+    this.#act(() => {
+      if (!place.windows) {
+        place.schemaDraft = { text: check.schema ?? '', refused: message };
+        place.check = { ...check, schema: null };
+        void this.#open(place);
+      }
+      if (place !== this.#place) return;
+      this.emit('filter');
+      this.emit('check');
+    });
+  }
+
   /** A window or a search of a place has failed. */
   #windowFailed(place: TabPlace, windows: Windows, error: RequestError): void {
@@
     // When another stage is on its way, the text is for that one.
     const { stage } = place.opening ?? place;
-    const isWhole = place.windows !== null && !place.isBroken && !place.count?.cancelled;
+    const check = place.opening ? place.opening.check : place.check;
+    const isWhole =
+      place.windows !== null && !place.isBroken && !place.count?.cancelled && !place.check?.isOn;
     const isSame = isWhole && stage === place.stage && wanted === (place.filter?.text ?? '');
     // Records that were changed since stay listed until the filter is applied again: now.
@@
     if (isSame && !hasKept) {
       place.opening = null; // a view that is on its way is not wanted any more
-    } else if (!(await this.#open(place, wanted, { stage }))) {
+    } else if (!(await this.#open(place, wanted, { stage, check: offCheck(check) }))) {
       if (this.#wishes.get(place) === wish) this.#tellLost(place, wanted);
       return false;
@@
     // Without a filter in the bar it is the stage that hides the neighbours.
     const above = place.stages.find(({ id }) => id === place.stage)?.parent ?? null;
-    await this.#open(place, '', { held: line, ...(place.filter.text === '' && { stage: above }) });
+    const isStage = place.filter.text === '' && !place.check?.isOn;
+    const check = offCheck(place.check);
+    await this.#open(place, '', { held: line, check, ...(isStage && { stage: above }) });
   }
 
--- web/src/stages.ts
@@
   #countOnScreen(place: Place): number | null {
     const { filter, count, path, found } = place;
-    if (filter?.text !== '' || !count?.done || !this.#hasRecords(place)) return null;
+    // A schema check has no text in the bar either, and counts something else.
+    if (place.check?.isOn || filter?.text !== '' || !count?.done || !this.#hasRecords(place)) return null;
     // A file that has grown has more records than were counted. A list inside does not grow.
     return path.length > 0 || count.total === found ? count.matched : null;
```


The drawer is that of phase 3 (`drawers.ts`, `makeDrawers` in `panels.ts`): `mountPanels` gives it to `mountSchemaPanel`.

What s3 settles in these hooks, each with a test:

- **A refused schema** is told by nobody but the drawer: `CheckHost.open` gives the reason back, and the view of before stays. Every other refusal is told as for a filter, and is given back too, so that `'replaced'` means only that a newer request has come.
- **A refused schema without a view**, as from a session: its text goes into `schemaDraft` with the reason, `check.schema` is `null`, and all records are listed. `savedCheck` still saves the text of the user, and `load` infers nothing over it.
- **`checks.load(place)`** is called where `stages.load(place)` is: each time that a place comes on the screen, also when the connection is back.
- **`place.waiting`** (the lists that the index has not reached) carries the check too.
- **The count of a check is not that of its stage**: `#countOnScreen` in `stages.ts`.
- **The demo server checks the form of the two new fields**: `web/src/demo/shapes.ts` does not know `within` in a schema spec, nor `check` in a place, and accepts a wrong value that the program refuses.

Stubs, for f1 and f2:

```ts
// The schema bar, and the drawer with the schema and the kinds of violations (UI
// reference, section 6).
import type { Drawers } from './drawers.ts';
import type { Session } from './session.ts';

export function mountSchemaPanel(_session: Session, _drawers: Drawers, _signal: AbortSignal): void {}
```


```ts
// Where the violations of a record stand among its lines (UI reference, section 6,
// "Reasons beside records"). No DOM.
import type { Line } from './lines.ts';
import { pathText } from './paths.ts';
import type { ValuePath, ViewRecord } from './protocol/index.ts';

/** The reason beside a line; `null`: none. */
export function reasonAt(line: Line, record: ViewRecord): string | null {
  const [first] = record.violations ?? [];
  if (!first || line.kind !== 'compact') return null;
  return saidWith(first.path, first.message);
}

/** `path: message`; only the message for the record itself. */
export function saidWith(path: ValuePath, message: string): string {
  return path.length > 0 ? `${pathText(path)}: ${message}` : message;
}
```


**Elements** (`layout.ts`, by s3), with the ids and classes of the preview. The mode switch stays `disabled` until f1. The words come from the catalogue, as `${text(…)}` like all others there: the diff shows what is read, and not how it is written. The places are the start of `.filter-row` and behind `#query-box`:

```diff
--- web/src/layout.ts
@@
       <nav class="stage-chain" id="stage-chain" aria-label="Stages" hidden></nav>
       <div class="filter-row">
+        <div class="seg" id="modes" role="group" aria-label="Mode">
+          <button id="mode-filter" type="button" aria-pressed="true">Filter</button><button id="mode-schema" type="button" aria-pressed="false">Schema check</button>
+        </div>
         <div class="query" id="query-box">
           <div class="query-field">
@@
           <button class="icon-btn" id="filter-help" aria-label="Filter syntax" title="Filter syntax"><svg class="i"><use href="#i-help"/></svg></button>
         </div>
+        <div class="schema-bar" id="schema-bar" hidden>
+          <span class="name" id="schema-name"></span>
+          <div class="seg" role="group" aria-label="Which records">
+            <button id="show-violations" type="button" aria-pressed="true">Does not fit</button><button id="show-matches" type="button" aria-pressed="false">Fits</button>
+          </div>
+          <span class="kind-tag" id="schema-kind" hidden><span id="schema-kind-name"></span><button class="icon-btn" id="schema-kind-clear" type="button" aria-label="Show every kind" title="Show every kind"><svg class="i"><use href="#i-close"/></svg></button></span>
+          <span class="grow"></span>
+          <span class="summary" id="schema-summary" role="status"></span>
+          <button class="btn" id="edit-schema" type="button">Edit schema</button>
+        </div>
         <button class="btn" id="next-stage" type="button" disabled>Next stage</button>
         <button class="btn" id="bulk-edit" disabled>Export…</button>
         <button class="btn" id="bulk-menu" …>
```


New style sheet `styles/schema.css`, with `.schema-bar`, `.kind-tag`, `.schema-tab`, `.schema-text`, `.schema-kinds`; `.seg` is in `layout.css` already.

### The demo server (hooks by s3, bodies by d)

`DemoView.filter` becomes `test: RecordTest | null`. `handlers/view.ts` and `handlers/export.ts` ask `test.test(row, noNote)` where they called `matches`; `view.ts` makes it with `byCondition(filter)`, and puts what `explain` says into the row.

```diff
--- web/src/demo/handlers/export.ts
@@
 import { PREVIEW_OUTPUTS, PREVIEW_RECORDS, PREVIEW_TEXT_BYTES } from '../limits.ts';
 import type { DemoRow, DemoRows } from '../overlay.ts';
-import { matches } from '../passes.ts';
+import { noNote } from '../passes.ts';
 import { queryFromFields } from '../queries/analysis.ts';
 import { QueryError } from '../queries/lexer.ts';
@@
   rev: number;
   index: Index;
-  filter: DemoView['filter'];
+  test: DemoView['test'];
 }
 
-const sourceOf = (server: DemoServer, { file, path, container, filter }: DemoView): Source => {
+const sourceOf = (server: DemoServer, { file, path, container, test }: DemoView): Source => {
   // One that is gone is refused.
   server.pending.rowsThere(file, path);
   const rows = server.pending.copyOf(file, path);
-  return { rows, rev: file.rev, index: server.index(file, path, container), filter };
+  return { rows, rev: file.rev, index: server.index(file, path, container), test };
 };
 
@@
  */
 async function walk(
-  { rows, index, filter }: Source,
+  { rows, index, test }: Source,
   { server, signal }: Call,
   see: (row: DemoRow, isMatch: true | null) => boolean,
@@
   const show = (row: DemoRow | null): boolean => {
     if (!row || row.state === 'deleted') return true;
-    const isMatch = filter ? matches(filter, row) : true;
+    const isMatch = test ? test.test(row, noNote) : true;
     return isMatch === false || see(row, isMatch);
   };
--- web/src/demo/handlers/view.ts
@@
 import { DRAW_CHECK_BYTES, LIMITS, WINDOW_TEXT_BYTES } from '../limits.ts';
 import type { Cursor, DemoRow, DemoRows } from '../overlay.ts';
-import { Count, Kept, matches, type Pace } from '../passes.ts';
+import { byCondition, Count, Kept, noNote, type Pace } from '../passes.ts';
 import type { DemoServer, DemoView } from '../server.ts';
 import { conditionOf } from '../stages.ts';
@@
   'view.open': ({ file: fileId, container: path, spec }, { id: openedBy, server, tab, afterAnswer }) => {
     const filter = filterOf(spec);
+    const test = filter && byCondition(filter);
     const file = server.file(fileId);
     const { container } = server.pending.rowsThere(file, path);
     const index = server.index(file, path, container);
     const view: DemoView = {
-      ...{ id: server.nextViewId(), file, path, container, openedBy, filter, spec, count: null },
-      kept: filter && new Kept(filter),
+      ...{ id: server.nextViewId(), file, path, container, openedBy, test, spec, count: null },
+      kept: test && new Kept(test),
       hint: { anchor: null, keep: [] },
     };
@@
         : { unindexed: [], fromIndex: 0 };
     tab.views.set(id, view);
-    if (filter) {
+    if (test) {
       const isOpen = () => tab.views.has(id) && server.tabs.has(tab);
       const tell = (count: Omit<ViewCount, 'view'>) =>
@@
       const count = new Count(
         () => server.pending.rowsOf(file, path),
-        filter,
+        test,
         index,
         server.pace,
@@
           part = search.next();
           // Without a filter there is no progress to tell.
-          const isProgress = view.filter !== null && server.pace.mayTell(toldAt);
+          const isProgress = view.test !== null && server.pace.mayTell(toldAt);
           if (part.records.length > 0 || part.end !== 'pending' || isProgress) {
             toldAt = performance.now();
@@
   /** The records that can be sent now. */
   next(): ViewWindowAnswer {
-    const { container, file, filter, kept, path } = this.#view;
+    const { container, file, test, kept, path } = this.#view;
     // As they look at this moment: an answer never has records of two states.
     const rows = this.#server.pending.rowsThere(file, path);
@@
         break;
       }
-      if (filter) {
+      if (test) {
         if (budget === 0) {
           end = 'pending';
@@
         this.#checked += 1;
       }
-      const isMatch = !filter || matches(filter, row);
+      const isMatch = !test || test.test(row, noNote);
       // One that was marked deleted is never kept: it is listed when it matches.
       if (!isMatch && (row.state === 'deleted' || !kept?.has(row.key))) continue;
-      const sent = this.#toSend(row, whole);
+      const sent = { ...this.#toSend(row, whole), ...test?.explain?.(row) };
       if (!isMatch) sent.kept = true;
       textBytes += utf8Length(sent.text);
--- web/src/demo/passes.ts
@@
 // view, and the pace at which the demo server tests. What the product does with
 // chunks and threads is one loop over the records here.
-import type { ViewCount } from '../protocol/index.ts';
+import type { KindCount, ViewCount, ViewRecord } from '../protocol/index.ts';
 import { wholeText } from './containers.ts';
 import type { Condition, Tested } from './evaluate.ts';
@@
 }
 
+/** Gets each kind of violation of a record once. `null` stands for "other kinds". */
+export type Note = (kind: string | null) => void;
+
+/** What a view asks about each record as it looks now: a filter, or a schema check. */
+export interface RecordTest {
+  /** `null`: the record is too large to say. A filter notes nothing. */
+  test(row: DemoRow, note: Note): boolean | null;
+  /** Only a schema check: what stands beside a record in a window. */
+  explain?(row: DemoRow): Partial<Pick<ViewRecord, 'valid' | 'reason' | 'violations' | 'kinds'>>;
+}
+
+export const byCondition = (condition: Condition): RecordTest => ({
+  test: (row) => matches(condition, row),
+});
+
+/** For who asks only whether a record matches. */
+export const noNote: Note = () => {};
+
 /** What was found out about a record. */
 const UNTESTED = 0;
@@
 /** What a view lists although it does not match: it was listed when a change came. */
 export class Kept {
-  readonly #condition: Condition;
+  readonly #test: RecordTest;
   readonly #keys = new Set<Key>();
   /** Large changes. Whether a record was listed before one is found out when somebody asks. */
   #before: { touched: KeySet; rows: DemoRows }[] = [];
 
-  constructor(condition: Condition) {
-    this.#condition = condition;
+  constructor(test: RecordTest) {
+    this.#test = test;
   }
 
@@
   #noteOne(key: Key, rows: DemoRows): void {
     const row = this.#keys.has(key) ? null : rows.row(key);
-    if (row && matches(this.#condition, row)) this.#keys.add(key);
+    if (row && this.#test.test(row, noNote)) this.#keys.add(key);
   }
 
@@
   /** The records as they look at this moment. */
   readonly #rows: () => DemoRows;
-  readonly #condition: Condition;
+  readonly #asked: RecordTest;
   readonly #index: Index;
   readonly #pace: Pace;
@@
   /** So many records have each result. */
   readonly #sums = new Array<number>(LARGE_MATCH + 1).fill(0);
+  /** The kinds of the records that have some, and how many records have each. */
+  readonly #noted = new Map<Key, readonly (string | null)[]>();
+  readonly #kinds = new Map<string | null, number>();
   readonly #ticks = new Array<number>(DENSITY_PARTS).fill(0);
   #startedAt = 0;
@@
   constructor(
     rows: () => DemoRows,
-    condition: Condition,
+    asked: RecordTest,
     index: Index,
     pace: Pace,
@@
   ) {
     this.#rows = rows;
-    this.#condition = condition;
+    this.#asked = asked;
     this.#index = index;
     this.#pace = pace;
@@
       if (index >= this.#at || this.#results.get(index) === UNTESTED) continue;
       // Nobody goes on with a count that was stopped.
-      if (isLarge) this.#put(index, UNTESTED);
-      else this.#test(index, rows);
+      if (isLarge) {
+        this.#put(index, UNTESTED);
+        this.#note(index, []);
+      } else this.#test(index, rows);
     }
     return () => this.#report();
@@
 
   #resultOf(row: DemoRow): number {
+    this.#note(row.key, []);
     if (row.state === 'deleted') return DELETED;
-    const isMatch = matches(this.#condition, row);
+    const kinds: (string | null)[] = [];
+    const isMatch = this.#asked.test(row, (kind) => kinds.push(kind));
     if (isMatch === null) return TOO_LARGE;
+    this.#note(row.key, kinds);
     if (!isMatch) return NO_MATCH;
     if (row.record.bytes > TESTED_BYTES) return LARGE_MATCH;
@@
   }
 
+  /** These are the kinds of a record from now on, in place of those that it had. */
+  #note(key: Key, kinds: readonly (string | null)[]): void {
+    for (const kind of this.#noted.get(key) ?? []) {
+      const left = (this.#kinds.get(kind) ?? 0) - 1;
+      if (left > 0) this.#kinds.set(kind, left);
+      else this.#kinds.delete(kind);
+    }
+    for (const kind of kinds) this.#kinds.set(kind, (this.#kinds.get(kind) ?? 0) + 1);
+    if (kinds.length > 0) this.#noted.set(key, kinds);
+    else this.#noted.delete(key);
+  }
+
   #test(index: number, rows: DemoRows): void {
     this.#put(index, this.#resultOf(rows.at(index)));
@@
     if (known) this.#sum(known.result, known.part, -1);
     this.#news.delete(id);
+    this.#note(id, []);
   }
 
@@
       elapsed: this.#elapsed ?? Math.round(this.#toldAt - this.#startedAt),
       ticks: rows.isGone ? this.#ticks.map(() => 0) : this.#ticks,
+      ...(this.#asked.explain && { kinds: rows.isGone ? [] : kindsOf(this.#kinds) }),
     });
   }
 }
+
+/** The most frequent first, those with one count by name, "other kinds" last: as the program. */
+function kindsOf(counted: ReadonlyMap<string | null, number>): KindCount[] {
+  const kinds = [...counted].map(([kind, count]) => ({ kind, count }));
+  return kinds.sort((one, other) => {
+    if (one.kind === null || other.kind === null)
+      return Number(one.kind === null) - Number(other.kind === null);
+    return other.count - one.count || (one.kind < other.kind ? -1 : 1);
+  });
+}
--- web/src/demo/server.ts
@@
 import { type Container, layOut } from './containers.ts';
 import { SAMPLE_FILES, type SampleFile } from './data.ts';
-import type { Condition } from './evaluate.ts';
 import { FieldIndexes } from './fieldindexes.ts';
 import { type Call, type Handler, type Handlers, Refusal, TAB_CLOSED } from './handler.ts';
@@
 import { DRAW_CHECK_BYTES, FIELD_INDEX_BYTES, PENDING_BYTES } from './limits.ts';
 import { gone } from './overlay.ts';
-import { type Count, type Filtering, type Kept, Pace } from './passes.ts';
+import { type Count, type Filtering, type Kept, Pace, type RecordTest } from './passes.ts';
 import { DemoPending } from './pending.ts';
 import type { SaveStep, SavingOptions } from './saving.ts';
@@
   openedBy: number;
   /** `null`: all records are shown. */
-  filter: Condition | null;
+  test: RecordTest | null;
   spec: ViewSpec | null;
   count: Count | null;
```


`test/stages-random.test.ts` reads `DemoView.filter`, which is gone. It asks the test of the view instead:

```diff
--- web/test/stages-random.test.ts
@@
 import type { SampleFile } from '../src/demo/data.ts';
 import type { Condition } from '../src/demo/evaluate.ts';
-import { DemoServer, Stepper } from '../src/demo/server.ts';
+import { noNote } from '../src/demo/passes.ts';
+import { DemoServer, type DemoView, Stepper } from '../src/demo/server.ts';
 import { conditionOf } from '../src/demo/stages.ts';
 import type { Place, TabPlace } from '../src/files.ts';
@@
   }).join();
 
+/** The same, of what a view of the demo server asks. */
+const foundBy = (view: DemoView | undefined): string =>
+  RECORDS.flatMap((_, at) =>
+    view?.test?.test({ id: '', key: at, record: view.container.record(at), changed: [] }, noNote) === false
+      ? []
+      : [at],
+  ).join();
+
 /** All links of a view. A filter that has become a stage keeps its view, so the bar is the last link. */
 const chainKey = (spec: ViewSpec | null): string =>
@@
     if (!all.has(windows.view.id)) return;
     const wanted = found(conditionOf(text, within));
-    expect(found(all.get(windows.view.id)?.filter ?? null), 'the records').toBe(wanted);
+    expect(foundBy(all.get(windows.view.id)), 'the records').toBe(wanted);
     if (filter) {
       expect(place.count?.matched, 'the count').toBeLessThanOrEqual(sizeOf(wanted));
```


```ts
// demo/schema.ts: a stub that throws `new SchemaError('This version of bigjson cannot do this yet.')`
export class SchemaError extends Error {
  readonly code: 'schema' | 'schema_ref';
}
export type Checked =
  | { is: 'fits' | 'broken' | 'untested' }
  | { is: 'breaks'; kinds: string[]; hasOthers: boolean; first: Violation[] };
/** As `Schema` in the core. Throws a `SchemaError`. */
export class Schema {
  constructor(text: string);
  check(record: string, most: number): Checked;
}
// demo/infer.ts
/** As `Shape::to_schema`, of the records that the profile of the demo reads. */
export function inferSchema(container: Container): { schema: string; partly: boolean };
// demo/handlers/schema.ts: `schema.infer`
```

---

## Package s1: The Schema reference and its cases

**Goal:** what a check says about any schema and any record is written down once, with cases that both engines run.

**Read first:** spec 9 and 20; "The language of a check"; "Decided in the plan" 1 to 13, 22 to 24; `docs/superpowers/specs/2026-12-25-bigjson-queries-reference.md` and its cases, for the form; `crates/bigjson-core/tests/queries_files.rs`; `formats.rs`; `design/mockup/js/schema.js`; JSON Schema draft 2020-12, "Core" and "Validation", if the network allows it, otherwise from memory and with the oracle.

**Files:** those of the map. Must not touch: any other document, any product code.

**Interfaces.** Consumes: nothing. Produces: the reference, and the cases in this form, for a1, a2, b, d and j:

```json
{ "group": "required", "note": "a missing member names itself",
  "schema": "{\"required\":[\"id\"]}", "record": "{}",
  "says": "breaks", "kinds": ["id · required"], "others": false,
  "violations": [{ "path": [], "message": "missing \"id\"" }] }
{ "group": "references", "note": "a file", "schema": "{\"$ref\":\"other.json\"}",
  "refused": { "code": "schema_ref", "message": "References to other files or URLs are not followed: `other.json`" } }
```

`says` is `fits`, `breaks`, `broken` or `untested`. `schema` and `record` are texts, so that digits and doubled names stay. `"demo": false` marks a case that the demo server cannot give, with the reason in `note`.

**Sections of the reference:** 1 What a check is; 2 Reading a schema (JSON, doubled names, unknown keywords, `$schema`); 3 References, with how an `$id` resolves; 4 Each keyword, in the order of the check; 5 Formats, with the exact rule of each; 6 Numbers, with the border up to which `multipleOf` counts in decimals and a case on each side of it; 7 Regular expressions; 8 Messages; 9 Kinds; 10 Limits; 11 Refused schemas, with every sentence; 12 Inference; 13 The demo server; 14 The cases.

**Steps**

- [ ] The task list: `2026-12-26-bigjson-phase-4-s1-reference.md`

*Task 1: the reference.* The sentences for refused schemas are written here once, for example: `#/type names a type that is not there`, `#/minimum must be a number`, `#/minLength must be a whole number from 0`, `#/anyOf must be a list of schemas`, `#/pattern is a regular expression that is too large`, `#/allOf/3/pattern is one regular expression too many: a schema has at most 100`, `#/$ref leads to nothing`, `#/properties/a leads back to itself`.

*Task 2: the cases*, at least 400: for each keyword the value that just fits and the one that just does not, on every type that it does not ask about, next to `type`; each format with 10 texts; each sentence of section 11; the order of two and three violations; kinds with names that need quotes, `*`, `.`, and with 256 and 257 bytes; names with `<b>`, U+202E and `\n`; numbers beyond 2^53 and of 200 digits; a list in `items`; doubled names; each `unevaluated…` with `$ref`, `if` and `anyOf` around it; `$dynamicRef` with the example of the standard; inference: 30 lists of records with the text of their schema.

`says` for schemas without formats of our own is checked with the oracle, in a program outside of the repository that is thrown away. Kinds and messages are written by hand.

*Task 3: the file is sound* (`tests/schema_files.rs`).

| Test | Input | Result |
|---|---|---|
| `the_copy_is_equal` | both `cases.json` | the same bytes |
| `the_cases_have_their_form` | each case | only known fields; `kinds` and `violations` only with `breaks`; no case twice; the number of cases, written into the test |
| `every_keyword_has_cases` | the list of decision 2 | each fits once and breaks once |

- [ ] Commits `docs: write the Schema reference`, `docs: add the cases of the Schema reference`

**Decisions left to the package:** the exact rule of the twelve formats that are not shared. Rules: a test that can be written as a regular expression with at most a few lines beside it; where the oracle is stricter or laxer the case says so.

**Pitfalls**

- `minLength` counts Unicode characters: `"😀"` has length 1.
- `1.0` is an integer, `1e400` is a number above every double, `-0` equals `0`.
- `required` with a member whose value is `null`: it is there.
- `then` without `if` is ignored.
- `unevaluatedItems` beside `unevaluatedProperties` in one schema: the trial had its one fault there.
- A reference that leads to nothing is refused by us also in a `$defs` that nobody uses; the oracle accepts it.

**Done when** every sentence of "The language of a check" stands in the reference and the three tests pass.

**Model:** Opus. **Needs:** phase 3, the owner's answer to question 1 (given). **Branch:** `claude/p4-s1-reference`.

## Package s2: Seams in Rust

**Goal:** the messages, the limits and the state of a session have what the phase needs, and a pass counts kinds.

**Read first:** "Seams"; spec 6, 9, 12, 14a; `pass.rs`, `pass/{chunk,state}.rs`, `saved_sessions/content.rs`, `session/saved.rs`.

**Files:** those of the map. In `src/session/stages.rs`, `src/files/restore.rs`, `src/stages.rs` and the tests beside them only `check: None` where a place is written out. Must not touch: `src/schema.rs`, `src/profile*`, `src/session/requests.rs`, `src/session/filter.rs`.

**Interfaces.** Consumes: nothing. Produces: the limits, `Notes`, `test_noting`, `Count::kinds`, the messages, for a1, a2, b, c1, c2 and s3.

**Steps**

- [ ] The task list: `2026-12-26-bigjson-phase-4-s2-seams.md`

*Task 1: the messages and the limits* (`tests/protocol/`, `tests/typescript/usage.ts`).

| Test | Input | Result |
|---|---|---|
| `a_check_without_stages_is_as_before` | `{"mode":"schema","schema":"{}","show":"violations"}` | read; written without `kind` and `within` |
| `a_check_can_be_within_stages` | `within` with a stage and a rest | the same list in both directions |
| `an_inferred_schema_can_be_partly` | with and without | `"partly":true`; no field |
| `a_place_has_its_check` | `SessionCheck` with all fields; only `show` | as given; `on`, `schema` and `kind` left out |
| `an_old_place_has_no_check` | a place of phase 2z as text | read; written as it was |

- [ ] Commit `feat: add the messages of the schema check`

*Task 2: a pass counts kinds* (`tests/usage_pass.rs`, `tests/pass_property.rs`, with a `RecordTest` of the test's own that notes `record mod n`).

| Test | Input | Result |
|---|---|---|
| `kinds_are_counted_over_chunks` | three kinds over 50 chunks | the sums, sorted by number; no kind with 0 |
| `kinds_of_every_kind_of_record_are_counted` | an untouched record, a changed one, one that is not in the file and one that is marked deleted, over a `Laid` of the test (phase 3 has one in `tests/pass_support/`) | the kinds of the texts as they are now; the deleted one has none |
| `kinds_follow_a_change` | a derived pass (`after_change`): an edit, its undo, a delete, an inserted record, a bulk change | after each the kinds of a pass that is opened anew; a kind that nobody has any more is gone |
| `an_old_text_is_asked_once` | a test that writes down what it gets, then an edit | the changed record once as it was and once as it is, and no other record |
| `a_test_without_notes_has_no_kinds` | a filter | empty |
| `kinds_go_with_a_chunk_that_is_read_again` | a file grows in its last chunk, so that a record changes its kind; the last record of a kind goes | the sums of a new pass; that kind is gone from the list |
| `a_record_that_is_not_tested_is_no_match` | `is_not_tested` with a verdict `True`; then a record that is tested | counts as too large, is no match; the next one is tested |
| `kinds_of_open_records_are_counted` | `whole_chunk` answers a chunk and leaves records open that note | their kinds are counted, those of answered records are not |
| `kinds_take_part_in_the_limit_of_memory` | 1,000 kinds in each of many chunks | the bytes of the pass grow by 8 for each; the oldest result goes earlier |
| `a_thousand_kinds_in_each_record` | 20,000 records that note 1,000 kinds each, in random order | the right sums. The report has the time: it must grow with the number of notes, not with its square |
| `kinds_equal_those_of_a_plain_loop` (proptest) | random records, chunks, growth, cancelling and steps of phase 3 (edit, delete, insert, bulk, undo, redo, revert, discard), 1 and 4 threads | after each step those of a pass from the start, over the chunks that are done |

- [ ] Commit `feat: let a test note kinds that a pass counts`

*Task 3: the session keeps a check* (`saved_sessions/tests/state.rs`, tests of `session/saved.rs`).

| Test | Input | Result |
|---|---|---|
| `the_state_keeps_a_check` | a place with an own schema, a kind, `on`; one with an inferred one | equal after writing and reading; without `check` the bytes are those of phase 2z |
| `a_check_that_is_too_long_is_left_out` | a schema of 1 MiB and one byte more; a kind of 512 and 513 bytes (`VIOLATION_KIND_ASKED_MAX_BYTES`); by `session.save` and in a state from the disk | kept; the place without its check, all four times |
| `an_own_schema_is_dropped_last` | 25 places, 2 with a tree, 2 with an own schema, 2 with an inferred check | the first place, the 4, and the newest others |
| `a_message_never_leaves_out_a_schema_alone` | a view that is too large for a message: stages with long filters, places with an own schema | first the texts of stages, then whole places from the end, the file on the screen last; each place that is told has its whole `check`; what is not told is on the disk and stays there after the page has saved |
| `an_older_bigjson_keeps_the_check` | a place with a field `check2` that nobody knows | it is there after writing |
| `a_check_goes_with_its_list` | a reload moves the list; the list is gone; the other kind | at the new path; gone; gone |
| `a_query_that_is_too_long_is_not_saved` | the `query` of a place at `QUERY_MAX_BYTES` and one byte more | kept; the place without its query (left over from phase 2y) |
| `a_check_survives_a_kill` | saved, waited for on the disk, ended without closing | there |

- [ ] Commit `feat: keep the schema check of a list in the session`

**Decisions left to the package:** none.

**Pitfalls**

- The change from `test` to `test_noting` belongs into `Job::ask` in `pass/chunk.rs`, the **one** place in which phase 3 asks every record, and nowhere else.
- `after_change` carries the kinds over. For each record that `Differs` names, the old text is tested once more with notes of its own, and these are taken off; then those of the new text are added. An untested record had none. An old text that cannot be read any more, or whose test is cancelled, must not leave half of it done: work the difference out first, then put it into the sums.
- `is_untested` is one mark for the record at hand: it has to be taken back after each record, or the next one counts as too large.
- `revise` in `state.rs` takes a chunk out of the sums. What `keep` adds and `revise` takes has to be the same list: both read `checked.kinds`.
- `save/ordered/work.rs` calls `test`, not `test_noting`. That is right: an export counts no kinds.

**Done when** all checks pass, `cargo protocol-types` changes nothing more, and the checks of `web/` pass.

**Model:** Opus. **Needs:** phase 3, the owner's answer to question 1 (given), the seams tried again. **Branch:** `claude/p4-s2-seams`.

## Package s3: Seams in the page

**Goal:** a place of the page has a check, every hook is there, and the demo server can ask something else than a filter. Nothing of it can be used yet.

**Read first:** "Seams", the TypeScript parts; "After phase 3"; "Decided in the plan" 25 to 34; `web/src/{session,files,savestate,stages}.ts` with their tests.

**Files:** those of the map, and the lines under "Seams" in `src/demo/handlers/view.ts`. Must not touch: `crates/`, `web/src/protocol/`, `drawers.ts`, `indexpanel.ts`.

**Interfaces.** Consumes: the generated types of s2, `Drawers` of phase 3. Produces: `Check`, `CheckDraft`, `CheckHost`, `newCheck`, `offCheck`, `specOf`, `savedCheck`, `restoredCheck`, the elements, the topic `check`, `RecordTest` of the demo server, for d, w, f1 and f2.

**Steps**

- [ ] The task list: `2026-12-26-bigjson-phase-4-s3-page-seams.md`

*Task 1: the check in a place, and in the session* (`test/files.test.ts`, `test/savestate.test.ts`).

| Test | Input | Result |
|---|---|---|
| `a spec says what is checked` | schema `null`; violations; a kind; within two stages | `null`; the three specs, without fields that say nothing |
| `a check is saved` | never used; inferred and off; inferred and on; own and off | `undefined` twice; `on` without `schema`; `schema` without `on` |
| `a check comes back` | each of the four | the same `Check`; an inferred one with `schema: null` |
| `the filter behind a check is saved` | a filter, then a check on | `filter` is that text, and after restoring it is `check.filter`, the bar is empty |
| `places with a schema are dropped last` | 25 places | as `an_own_schema_is_dropped_last` in Rust |
| `a schema has room before trees` | the file on the screen takes more than `SESSION_VIEW_MAX_BYTES` | the shown list, those with an own schema, the others without stages, those with stages |
| `a refused schema is still saved` | `schema: null` with a draft of the user | the text of the draft |

*Task 2: the session opens a check* (`test/check-hooks.test.ts`, with a `TestBackend` that answers by hand).

| Test | Input | Result |
|---|---|---|
| `a check opens its view` | `CheckHost.open` in a stage | one `view.open` with the spec; `'open'`; the topic `check` |
| `a refused check leaves the view` | `schema`, `schema_ref` | the error is given back, no notice, no red filter bar; rows and count stay |
| `every refusal is given back` | `filter` with a `link`, `internal`, `io`, a lost connection | that error, never `'replaced'` |
| `a refused schema without a view lists all records` | a place from a session with a wrong own schema | one more `view.open` without a spec; the text and the reason in `schemaDraft`; `place.failed` is `null` |
| `a check does not count for its stage` | a stage of 600 records, on it a check with 150 violations | `countOf` of the stage is 600, during the check and after it |
| `a check is asked for its schema` | a place comes on the screen; the connection is lost and comes back | `load` with that place, each time |
| `a check waits for the index` | a list that the index has not reached, with a check | when it is reached: `view.open` with the check |
| `another stage has no old filter` | a filter, a check, another stage, off | that stage with an empty bar |
| `the slash does nothing during a check` (`test/help.test.ts`) | `/` with the check on and off | nothing, and the key is left to the browser; the field has the focus |
| `an older check is replaced` | two at once, answered in the other order | `'replaced'` for the first; the second is on the screen |
| `a check survives a lost connection` | the connection is lost and comes back; `not_open` after a reload | the view is opened again with the same check |
| `a filter ends a check` | `setFilter`, `useCondition`, a filter of the history while a check is on | the spec of the filter; `check.isOn` is false, its schema stays |

`setFilter` and what comes to it goes through one place that turns the check off: write it once.

*Task 3: elements, the style sheet, limits, the demo's hook.* `test/layout.test.ts`: `LATER` loses `modes`, `schema-bar` and `edit-schema`; one more style sheet. `demo/limits.ts` gets the limits of the check that the demo needs, each compared with the Rust file by `limits.test.ts`. All tests of the demo server pass unchanged but for `stages-random.test.ts`, whose lines stand under "Seams": that is the test of the hook. `npm run typecheck` runs over the tests too.

- [ ] Commits `feat: give a list of the page a schema check`, `feat: let the demo server ask more than a filter`

**Decisions left to the package:** which of the limits stand in `src/limits.ts` too (those that the page itself asks: none is known).

**Pitfalls**

- `#show` calls `load` before it opens the view: with an inferred schema that is not there yet the first `view.open` has no spec, and w opens the second one.
- `#noteScreen` compares what was on the screen: without `place.check` in it a change of the kind is not saved.
- While a check is on, `place.filter` is there with an empty text: code that asks `filter !== null` sees a view with a count, and code that asks for the text sees no filter. Both are right. Look at every place that reads `filter.text === ''` and means "a stage": `rowactions.ts`, `dataview.ts` and `bulk.ts` belong to f2, `statusbar.ts` to f1; list what else you find in the report.
- `Session` is one object for years of events: `#whyRefused` is asked right after its own request and is cleared at the next one.

**Done when** all checks of `web/` pass, and the end-to-end tests that exist pass on a program that was built after the page.

**Model:** Opus. **Needs:** s2. **Branch:** `claude/p4-s3-page-seams`.

## Package a1: Reading a schema

**Goal:** `Schema::read` takes every schema of the reference and refuses every other text with its sentence, in bounded time and memory, and opens nothing.

**Read first:** the Schema reference, sections 2, 3, 5, 7, 10, 11; "Decided in the plan" 1 to 8; `scan/machine.rs`, `cond/pattern.rs`, `formats.rs`; the branch of the trial, if it is there.

**Files:** those of the map. Must not touch: `formats.rs`, `limits.rs`, `scan/`, `cond.rs`.

**Interfaces.** Consumes: the limits, the reference and its cases. Produces: the whole interface under "Core: the engine", with `check` and `explain` that say `Untested`; `tape::Tape` and `read::Tree` for a2.

**How the trial did it:** the text is cut into a list of values by one run of `scan::machine::Machine`: start, end, the index behind all that is inside, its key, its kind; 24 bytes each. The schema is a list of nodes, read from that list breadth first, without recursion. A place in the text is one node, however many references lead to it. A second walk finds schemas that lead back to themselves.

**Steps**

- [ ] The task list: `2026-12-26-bigjson-phase-4-a1-reading.md`

*Task 1: what is read and what is refused* (`tests/schema_read.rs`).

| Test | Input | Result |
|---|---|---|
| `every_refusal_of_the_reference` | the cases with `refused` | code and sentence |
| `every_other_case_is_read` | all others | read |
| `a_place_is_named` | a fault 10 levels deep, below names with `/`, `~`, quotes and U+202E, and 1,000 levels deep | the pointer; cut after 200 bytes, never inside a character |
| `a_reference_finds_its_way` | `#`, pointers with `~0 ~1 %25`, anchors, `$id` inside `$id`, relative ones, `..`, a list by its position | the same node, by what it says of a record in a2's cases; here: read |
| `a_schema_that_leads_back_to_itself` | through `$ref`, `allOf`, `if`, `dependentSchemas`; through `properties` | refused; read |
| `the_formats_have_their_rules` (unit tests of `schema/formats.rs`) | the 10 texts of each format in the reference | as there |

*Task 2: nothing is opened* (`tests/schema_outside.rs`).

| Test | Input | Result |
|---|---|---|
| `a_schema_opens_nothing` | outside references of every form: `http:`, `https:`, `file:`, `//host/a`, a relative path, `$dynamicRef`, an `$id` with a host and a relative `$ref`, a `$schema` of an unknown host; while a socket listens | refused, but for `$schema`; no connection. The test runs `cargo tree --locked --offline -p bigjson -e normal --prefix none` itself and compares the names with the list that it holds: `jsonschema`, `reqwest`, `ureq` and `hyper-util` with a client are not among them |

*Task 3: the limits.* Each test names the constant and works at the limit and one above.

| Test | Input | Result |
|---|---|---|
| `patterns_are_bounded` | 100 and 101 of them; 8 KiB and one byte more; 16 KiB together and one byte more; names of `patternProperties` count too | read, refused with their place |
| `a_pattern_is_not_built_before_its_length_is_known` | `\W1` 87,000 times | refused; the memory grows by less than 16 MiB |
| `a_schema_is_read_without_recursion` | nested 5,000 deep and 170,000 deep, on a thread with 256 KiB of stack | read |
| `many_references_are_read_in_bounded_time` | 35,000 names in `$defs` and 20,000 `$ref` to the last of them; the same through a list of 100,000 schemas | the lookups are counted, not the time: at most 10 for each value of the text |
| `an_outline_is_above_the_memory` | 1 MiB of `{}`; of small objects with one keyword each; of long names | the memory of the process grows by less than `values × SCHEMA_VALUE_BYTES` |
| `an_outline_compiles_nothing` | 100 patterns that take 1.6 s to compile | the patterns; the memory grows by less than 16 MiB |

- [ ] Commits `feat: read a JSON Schema`, `test: open nothing for a JSON Schema`

**Decisions left to the package:** how a pattern that the crate `regex` refuses is worded behind its place.

**Pitfalls**

- `$id`, `$anchor` and references inside `enum` and `const` are data.
- An error of a regular expression quotes the pattern: cut it.
- **Each place in the text is looked up once:** names of an object that references go through are kept in a map, and items of a list in a table. The trial walked through all siblings for each reference: 9.8 s for a schema of 1 MB, without hearing a signal, and a page can send many.
- `Schema::read` does not ask for the length of the text; `SCHEMA_MAX_BYTES` is asked by the server before it calls anything here (c1).
- The place of a fault is found by walking from the top: once, for the error, and not for each node.
- A reference that leads to nothing is an error also where nothing uses it.

**Done when** all checks pass, and each limit was taken out once and its test failed.

**Model:** Opus. **Needs:** s1, s2. **Branch:** `claude/p4-a1-reading`.

## Package a2: Checking a record

**Goal:** `Schema::check` and `Schema::explain` say what the Schema reference says, for any schema and any record, in bounded time and memory.

**Read first:** the Schema reference; "The language of a check"; "Decided in the plan" 6 to 13; `cond/{watch,value}.rs`, `cond.rs` (`equal`, `read`, `Val`, `Number`, `quoted`), `path.rs`; the branch of the trial, if it is there.

**Files:** those of the map. In `cond.rs` and `cond/watch.rs` only two functions are handed out: `is_unique(array, watch)`, and `Watch::units_left()`, which is 0 when the units are spent. Must not touch: `schema/read.rs`; when it is wrong, stop and report it.

**Interfaces.** Consumes: `Tape`, `Tree`. Produces: `Checked`, `Violations`, `KindTable`, for c1 and c2.

**How the trial did it:**

- *The record as a tape*, the same list as for the schema. Nothing else is built. It is kept by the thread for the next record, but not when it has grown large.
- *Kinds and messages are made only when something breaks*, and a branch of `anyOf` that is only asked makes none. A record that fits costs no memory.
- *Every step of decision 8 is noted* in a limited `Watch`.
- *Texts in an `enum`* are compared as bytes when neither side has an escape: most of the time went there.

**Steps**

- [ ] The task list: `2026-12-26-bigjson-phase-4-a2-checking.md`

*Task 1: the cases* (`tests/schema.rs`).

| Test | Input | Result |
|---|---|---|
| `every_case_of_the_reference` | `cases.json`, but for the group of inference | what each says; all that differ are listed, not only the first |
| `a_schema_is_used_by_many_threads` | 8 threads, one schema, all cases | the same answers |
| `no_more_violations_than_asked_for` | a record with 50 violations, `most` 0, 1, 20 | as many; the kinds are the same three times |

*Task 2: against another opinion* (`tests/schema_property.rs`, with `jsonschema` 0.67.0, `default-features = false`, `.offline()`, formats on, its `regex` engine).

| Test | Input | Result |
|---|---|---|
| `random_schemas_agree_with_the_oracle` (proptest) | random schemas over all keywords, with references, anchors and nested `unevaluated…`, and values made to fit nearly; formats only those with equal rules | fits or breaks as the oracle; 2,000 schemas in each run, 100,000 once by hand with the environment variable that proptest has for it |
| `random_schemas_refuse_alike` | the same, with one keyword spoiled | both refuse, but for the differences that the reference names |
| `kinds_do_not_depend_on_most` (proptest) | the same cases | the kinds of `most` 0 and 20 are equal; `Breaks` has at least one kind or `has_others` |
| `a_check_is_the_same_on_any_spacing` (proptest) | the record with other white space and escapes | equal |

**The generator of random schemas.** A schema has 1 to 4 keywords, each drawn with the same chance from: `type` (one or two), `enum`, `const`, the lengths, `pattern` (of `^a`, `b$`, `^$`, `a{2}`), the four bounds, `multipleOf` (1, 0.5, 0.25, 2, 0.1), the counts of items and members, `uniqueItems`, `required`; and while it is less than 3 deep: `properties`, `patternProperties`, `additionalProperties`, `propertyNames`, `dependentRequired`, `dependentSchemas`, `items`, `prefixItems`, `contains` with its counts, `allOf`, `anyOf`, `oneOf`, `not`, `if` with `then` and `else`, both `unevaluated…`, `$ref`. One in twelve is `true` or `false`. The root has an `$id`, and `$defs` with an ordinary schema, one with an `$anchor`, one with an `$id` of its own, an anchor of the same name, a `$dynamicRef`, and one whose name needs `~0` and `~1`; `$ref` leads to each of them. Names come from `a`, `b`, `ab`, `x~/`; values are at most 3 deep, with small whole and quarter numbers and texts such as `é😀`. `format` is drawn only from `date`, `ipv4`, `ipv6`, `json-pointer` and `uuid`, with texts for which the reference says that both rules are equal. Six values for each schema. The generator of the trial has no `format` yet.

**Where the oracle differs**, so the generator leaves it out and the reference has a case for it:

| The oracle | bigjson |
|---|---|
| `\d` and `\w` in a pattern are ASCII; `.` does not match `\r` | as in the filter: Unicode; `.` matches `\r` |
| cannot read `1e400` | a number above every double |
| refuses `required` with a name twice | takes it |
| takes a reference to nothing that is not used, and a schema that leads back to itself | refuses both |
| follows `$schema` | reads 2020-12 |

*Task 3: the limits* (`tests/schema_limits.rs`). Each test names the constant, works at the limit and one above, and gives up with a message after 20 seconds.

| Test | Input | Result |
|---|---|---|
| `a_schema_that_multiplies_is_stopped` | 28 levels of `anyOf` with two `$ref` each; `allOf`; `oneOf`; `if`; `dependentSchemas`; `unevaluatedProperties` around them | `Untested`; the memory of the process grows by less than 64 MiB |
| `steps_are_counted_for_each_record` | a cheap record after an untested one | is tested |
| `large_records_get_more_steps` | 3,900,000 numbers with `items: {type, minimum}` | tested |
| `a_record_has_a_most_of_values` | 4,000,000 and 4,000,001 values | tested, `Untested` |
| `the_room_of_a_large_record_is_given_back` | a record of 4,000,000 values, then a small one | the thread holds less than 1 MiB |
| `nesting_is_bounded` | a recursive schema on records nested 999 and 1,001 deep; a record nested 200,000 deep under `{}`, and under a schema that goes into it; a schema nested 5,000 deep | tested, `Untested`; fits, `Untested`; read; no stack overflow, on a thread of `STACK_BYTES` |
| `long_texts_are_counted` | a text of 30 MB with `[a-z]{1,200}x$` | `Untested` or an answer; cancelled in between: `Cancelled` |
| `kinds_are_bounded` | an object with 20,000 missing members; one name of 300 bytes | 1,000 kinds and `has_others`; `has_others` |
| `messages_and_paths_are_cut` | names and values of 1 MiB, with quotes and U+202E; a path of 1,000 names | at most 400 characters, never in the middle of an escape; at most 4 KiB of names |
| `cancelling_ends_a_check_soon` | the signal is set by the 1,000th step, through a `Cancel` that the test turns | `Cancelled`, before the next 100,000 steps |
| `the_table_of_kinds_is_bounded` | 8 threads ask for 5,000 names | numbers 1 to 1,000, each once; the others get `OTHER_KINDS`; a name keeps its number |
| `long_lists_in_a_schema_are_counted` | schemas of 1 MiB: `enum` with 150,000 numbers and with texts, `required`, `dependentRequired` with many names on either side, `dependentSchemas`; 100 `patternProperties` on an object with 400,000 names; `uniqueItems` on 3,900,000 different numbers and on 900,000; `multipleOf` with 1,000,000 digits on 2,000,000 numbers; the others on 2,000,000 to 3,900,000 values | `Untested`, by the count of steps; for the 900,000 and for `multipleOf` an answer, and the number of the schema was worked out once; a signal that the test sets after its first 1,000,000 steps: `Cancelled` before the next 100,000 |
| `long_numbers_in_a_record_are_counted` | a list of 60 numbers of 1 MiB each, with `type`, `minimum`, `multipleOf` and 1,000 numbers in an `enum` | the steps go up by 1,024 for each time that one is read; `Untested` or an answer, never more steps than the limit |
| `unique_items_have_a_most_of_memory` | 900,000 different numbers; a list of lists | the memory of the process grows by less than 256 MiB, and is given back |

*Task 4: the speed* (`benches/schema.rs`): an inferred schema on 60,000 generated events, with and without violations; `{}`; a wide `enum`; a schema of 200 properties. The table goes into the report. No goal is fixed in the spec; the trial had 147 to 173 MB/s on one thread of the machine of the session. Below half of that, look for the reason.

- [ ] Commits `feat: check a record against a schema`, `test: compare the schema check with another program`, `test: bound the work of a schema check`

**Decisions left to the package:** whether a node that a record has asked about already is remembered. If it is, the limit of steps stays.

**Pitfalls**

- **Do not build violations inside `anyOf`, `oneOf`, `not`, `if` and `contains`.** The crate does, and that is where its memory goes.
- A kind is looked up in a set, not in a list: 20,000 missing members took 189 ms for one record in the first trial.
- `unevaluated…` has to look into every joined schema that fits, `$ref`, `if` and `dependentSchemas` included, and only into those. The path through `not` says nothing.
- `$dynamicRef` goes to the outermost schema in which the anchor is dynamic. It needs the resources on the way, not the nodes.
- The last member of a doubled name counts; the order is that of the last one.
- A value of another type than an entry of the `enum` ends that comparison at once. The entry is a step all the same: the trial counted it only afterwards.
- A check runs on the threads of passes and of windows. Both have the stack of `STACK_BYTES`; a test thread has not.
- A dev-dependency in the workspace turns on features of shared crates in a build of all targets. Build the program alone (`-p bigjson`) before you compare its size.

**Done when** all checks pass, the property test has run once with 100,000 schemas, each limit was taken out once and its test failed, and `cargo tree -p bigjson -e normal` is as before.

**Model:** Opus. **Needs:** a1. **Branch:** `claude/p4-a2-checking`.

## Package b: Inference

**Goal:** a profile gives a schema that its sample fits, by the four rules of the spec.

**Read first:** spec 8 (the field profile) and 9; "Decided in the plan" 22 to 24; section 12 of the Schema reference; `profile.rs` (`profile_over`, from phase 3), `profile/fields.rs`.

**Files:** those of the map. Must not touch: `profile/{sample,suggest,number,members}.rs`, `formats.rs`.

**Interfaces.** Consumes: `INFERRED_*`, `SCHEMA_MAX_BYTES`. Produces: `Profile::shape`, `Shape::to_schema`, `Inferred`, for c2.

Why a new part of the profile: `Profile::fields` does not say whether a field is in *every object directly around it*, how many different texts it has, and it splits lists inside lists. `Tree`, from which it is made, knows all three.

**Steps**

- [ ] The task list: `2026-12-26-bigjson-phase-4-b-inference.md`

*Task 1: the rules* (`tests/usage_inference.rs`; each test compares the whole text of the schema).

| Test | Input | Result |
|---|---|---|
| `one_type_or_all` | 99 of 100 texts and 1 number; 98 and 2 | `"string"`; both, the more frequent first |
| `whole_and_other_numbers` | only whole; one of 100 is `1.5` | `integer`; `number` |
| `required_means_in_all_of_them` | in 100 of 100; in 99; inside an object that only half of the records have, in each of those | required; not; required inside, and the object itself not |
| `few_texts_are_an_enum` | 12 and 13 different ones; 12 with one of 201 characters; numbers; booleans | `enum` in the order of the sample's values; none, four times |
| `texts_and_null` | 60 texts of 3 kinds and 40 `null` | both types, `enum` with `null` at the end |
| `a_format_from_99_percent_on` | 99 e-mail addresses of 100; 98; dates without time; 5 different e-mail addresses | `email`; none; none, because only three formats are inferred; `enum` and no `format` |
| `lists_and_lists_of_lists` | items that are objects, numbers and lists; only empty lists | `items` with `items`; `"type": "array"` alone |
| `names_are_quoted` | names with quotes, U+202E, `</script>` and `\u0000`; one that occurs twice in an object | JSON that parses to those names; once |
| `an_object_container_describes_its_values` | a document of members | the shape of a value, no member names |
| `the_changes_are_in_it` | a record whose text field was changed to a number, an inserted record with a new field, a deleted one, over a `Laid` of the test | the shape of the records as they are now |
| `nothing_was_read` | an empty file; only broken records | `{ "$schema": … }` alone |

*Task 2: the whole text.*

| Test | Input | Result |
|---|---|---|
| `the_text_is_as_json_writes_it` (proptest) | random shapes | it parses; written again by `serde_json` with two blanks it is the same bytes |
| `a_wide_list_is_partly_described` | 5,000 fields with long names; `most` of 1 MiB, of 1,000 and of 0 bytes | at most as long; the upper levels first; `is_partly`; `required` names only what is in `properties` |
| `the_cases_of_the_reference` | the group of inference | equal |

- [ ] Commits `feat: keep the shape of the sample in a profile`, `feat: infer a schema from a profile`

**Decisions left to the package:** none.

**Pitfalls**

- A node of the tree can have counted nothing, because its only record was left out later: it gives `"type": []`, which is no schema. Leave it out. A test for it.
- A name that occurs twice in one object is counted twice, so the field is in "101 of 100 objects": it is required all the same.
- `to_schema` must not recurse on the way of the names without a limit; the tree is at most as deep as the profile reads.
- `Profile` is written out in a test of `files/convert.rs`: add `shape: Shape::default()` there.

**Done when** all checks pass, and the profile of the largest sample takes no more than 5 % longer than before (`cargo bench`, in the report).

**Model:** Sonnet. **Needs:** s1, s2. **Branch:** `claude/p4-b-inference`.

## Package c1: A view is a check

**Goal:** a view can be a check, with all that a view with a filter can do, and its schemas share the memory of the filters.

**Read first:** "Seams"; "Decided in the plan" 14 to 18, 20, 21; spec 6 ("Records above 64 MiB"), 12 ("Rules for windows"); `session/{filter,requests,chain,export}.rs`, `files/{conditions,guess,passes}.rs`; phase 3's `Files::change` and how a view is derived.

**Files:** those of the map. Must not touch: `pass`, `protocol/`, `saved_sessions/`, `session/{windows,export}.rs`, `export.rs`: when an export of a check needs a change there, stop and report it.

**Interfaces.** Consumes: a2, `Notes`, the messages. Produces: `CheckAsked`, `CompiledCheck`, `Shared`, `BySchema`, `kinds_of`, `Filter::open_check`, `Filter::check`; the stubs `check/reasons.rs` (gives no reasons) and `check/infer.rs` (refuses), for c2.

**Steps**

- [ ] The task list: `2026-12-26-bigjson-phase-4-c1-views.md`

*Task 1: a view is a check* (`tests/check.rs`, a server in the test process; the expected records and kinds come from `Schema::check`, record by record, on the texts that the test has written).

| Test | Input | Result |
|---|---|---|
| `a_check_has_the_records_of_its_schema` | valid, broken, blank and violating lines; `violations`, `matches`, each kind | windows in both directions, count, kinds; violations and matches are all records but the untested ones |
| `kinds_do_not_depend_on_what_is_shown` | the five views of one schema | the same `kinds` in the last count |
| `kinds_come_in_their_order` | equal counts; "other kinds" with the highest count | by count, then by name; `null` last |
| `a_kind_that_nobody_has` | `kind: "nothing · here"`; one of 513 bytes; one with U+202E | no records; `bad_request`; no records |
| `a_check_within_stages` | a stage and a rest, then a check | the records of the chain that break; a wrong link gives `filter` with `link` |
| `an_object_can_be_checked` | the members of a document | as a list |
| `a_schema_that_is_refused` | not JSON; no schema; an outside reference while a socket listens; 1 MiB and one byte more | `schema` with line and column, `schema`, `schema_ref`, `schema`; no view; the views of before stay; no connection |
| `large_records_are_not_tested` | a record above 64 MiB, one with 4,000,001 values | in no view; `skipped` counts them |
| `an_export_has_the_records_of_a_check` | an export to a path, to a download, and with a query `$` | those records, twice byte for byte |
| `the_other_tab_has_its_own_check` | two tabs, two kinds of one schema | each its own windows and counts |

`a_schema_view_is_refused` in `tests/filter.rs` and the row of `schema.infer` in `tests/requests.rs` go.

- [ ] Commit `feat: open a view on a JSON Schema`

*Task 2: the life of a check.*

| Test | Input | Result |
|---|---|---|
| `a_check_goes_on_after_growth` | lines are appended, the last one completed to a violation | a new `view.count` with the kinds of a new check |
| `a_file_that_changes_under_a_check` | cut, replaced, deleted, closed while the pass is held at a gate | as the same test for a filter in `tests/filter.rs`; no kind of the old file stays |
| `a_check_can_be_stopped` | `cancel` of the `view.open`; windows after it | `cancelled: true` with the kinds so far; the windows still find records |
| `a_kept_check_is_not_counted_again` | violations, a kind, violations again | the third is `done` in its first count; no record is tested |
| `a_check_follows_the_changes_of_the_page` | a check in two tabs; in one a value is edited so that its record fits, undone, a record inserted that breaks | in both tabs the count, the kinds and the windows of a check that is opened anew; the record that fits now is `kept` |
| `the_same_schema_is_read_once` | two tabs at the same time, held at a gate while reading | one `Shared`; both answers |
| `a_kept_result_holds_no_schema` | open, count, close; ask the registry | the schema is dropped, the numbers of the kinds stay; opened again: the kept count with the right names |
| `a_schema_without_patterns_takes_room_too` | schemas of 1 MiB with 340,000 small schemas in each, opened until one is refused | the guess is above what the process has grown by, and below ten times that |
| `schemas_and_filters_have_one_limit` | schemas with 16 KiB of patterns with large classes and filters with 100 patterns, opened in turns until one is refused; one is closed | `schema`, "The open filters and schemas need too much memory. Close one of them first."; then it opens |
| `a_second_schema_has_its_own_kinds` | the text changes by one keyword | no kind of the first one |

- [ ] Commit `feat: keep what a schema check has counted`

**Decisions left to the package:** how a kept result lets go of the schema while a pass on many threads asks for it cheaply (`files/conditions.rs` has the pattern: a slot that is empty when nobody uses it, and a thread that keeps what it has until the end of its walk). The trial kept the whole `Shared` in the test: that is the one part of it that must not be taken over.

**Pitfalls**

- A check is opened as phase 3 opens a filter: through `open_over` with a `Question` that has the `Laid` and the `rev` of the file, and it is derived by `after_change`. The diff under "Seams" does so.
- `Held` dropped its condition after the pass on purpose. With two kinds of tests the order of the fields still counts.
- A test that says `Unknown` with a text counts as "too large" only for records without text. For a record that was read and could not be checked it has to say `is_not_tested`.
- `Verdict.valid` is what the pass counts as broken: `Some(false)` only for `Checked::Broken`.
- The registry has a race: two requests read the same schema. The second one takes the first one's, or the kinds of one text would have two tables.
- `cannot_match` of a check may only ask the stages. A check itself has no shortcut.
- The number of a pass has to be in its name. Otherwise a kept result of a schema that was dropped is read with the numbers of a new table.
- The name of a check holds the kind, which the page sends: it goes through JSON, so no text can look like another name.
- The room for a schema is taken before it is read, from `Schema::outline`.

**Done when** all checks pass, and each limit was taken out once and its test failed.

**Model:** Opus. **Needs:** a2. **Branch:** `claude/p4-c1-views`.

## Package c2: Reasons, a hostile page, `schema.infer`

**Goal:** each row of a check says what is wrong with the record that it shows; `schema.infer` answers; and no page gets more memory or threads with a check than with filters.

**Read first:** "Seams"; "Decided in the plan" 18, 19, 22 to 24; `session/windows.rs` and `CORE/src/rows.rs` as phase 3 has left them (`Row`, `draw_row`, `Laid::now`, `Inserted`); `files/profiles.rs`; `tests/memory.rs`.

**Files:** those of the map. Must not touch: `session/{filter,requests}.rs`, `rows.rs`.

**Interfaces.** Consumes: c1, b. Produces: `Reasons`, the answer to `schema.infer`, for j.

**The text of a row.** `Reasons::put_into(&mut self, shown: &mut ViewRecord, row: &Row, (container, laid): (&dyn Container, &dyn Laid), cancel)` takes the row and the changes, not a `Record` and the bytes of the file. The text is `Now::text` of `Laid::now(record, Look::Whole, cancel)` for a record that is touched, `Inserted::text` for one that is not in the file, and the file otherwise. Its size is known before anything is read, so the limit of bytes is asked first. A row that is only kept and fits now has no reason.

**Steps**

- [ ] The task list: `2026-12-26-bigjson-phase-4-c2-reasons.md`

*Task 1: the reasons and their price* (`tests/check_reasons.rs`).

| Test | Input | Result |
|---|---|---|
| `reasons_have_a_limit_of_bytes` | rows of 10 MiB that all break the schema | the first three have violations, the others `too much to look at here to say what is wrong`; the window answers whole |
| `reasons_have_a_limit_of_steps` | rows that each take 9,000,000 steps and break | the first 11 have violations, the others the sentence |
| `reasons_count_in_the_size_of_a_window` | 200 rows, the most of a window, each with 20 violations whose messages have 400 characters of three bytes, below paths of 4 KiB | at most 4 MiB; the row that would go over it is left out, and `end` is `null`. Without the count the answer would have about 20 MiB |
| `a_row_says_what_is_wrong` | 25 violations in a record; a broken one; one that fits, under `matches` | 20 `violations`, `reason` is the first message; `not valid JSON` in `kinds`, and `reason` with why it is broken, as without a check; neither field |
| `reasons_are_about_the_row_as_it_is_shown` | a record with a pending change that mends one of two violations and one that makes a new one; an inserted record; a duplicated one; one that is marked deleted; one that is kept | the violations of the text now; those of the new texts; of the deleted one those of its text when it was deleted; `reason` and `kinds` fit them each time |
| `reasons_never_read_the_old_text` | a changed record whose bytes in the file are 40 MiB and whose text now is 10 bytes, and the other way round | the limit counts the text of now |
| `a_window_of_a_check_can_be_cancelled` | `cancel` while the reasons are made, at a gate | `cancelled`, and the thread is free |

- [ ] Commit `feat: say beside each row what breaks the schema`

*Task 2: a hostile page* (`tests/check_hostile.rs`).

| Test | Input | Result |
|---|---|---|
| `requests_from_a_tab_that_reads_nothing` | 250 `view.open` with different schemas of 1 MiB from a tab that reads no answer; another tab filters | the other tab is answered; the memory of the process grows by no more than with 250 filters of 1 MiB, measured as `tests/memory.rs` does it |
| `a_schema_is_read_on_a_work_thread` | a schema of 1.6 s, at a gate; a window of another tab | the window is answered meanwhile |
| `a_schema_is_never_logged` | refused and accepted ones with a word that stands nowhere else, all levels of the log | the word is not in the log and not on the terminal |

- [ ] Commit `feat: bound what open schemas take`

*Task 3: `schema.infer`* (`tests/check_infer.rs`).

| Test | Input | Result |
|---|---|---|
| `a_schema_is_inferred` | a list, a list inside, an object | the text of `Shape::to_schema`; each sampled record fits it, but for those that broke the 99 % |
| `inferring_waits_for_the_first_profile` | asked before the index has a record, at a gate; two tabs | one profile is taken; both answers |
| `inferring_from_nothing` | an empty file; a file that is closed meanwhile; a list that is gone | the empty schema; `not_open`; `container_gone` |
| `inferred_after_growth` | the file grows, `profile.ready` comes, asked again | from the newer sample |
| `the_oddities_of_the_generator` | 20,000 records that the test writes with known numbers of latencies as text, wrong e-mail addresses, broken lines and missing user ids | the first three as kinds with their numbers, and no other kind |

- [ ] Commit `feat: infer a schema from the sample`

**Decisions left to the package:** none.

**Pitfalls**

- A row above 1 MiB is drawn without having been read (`valid` is `null`). Its reasons read it: up to the limit, and not twice.
- `Laid::now` gives `TooLarge` for a record with too many changes: the row says that there is too much to look at.
- A window is made on a thread that others wait for: the signal is asked between two rows, and `explain` asks it inside of one.
- A record that is kept can fit the schema by now: it has no reasons, and its `reason` is absent.

**Done when** all checks pass, and each limit was taken out once and its test failed.

**Model:** Opus. **Needs:** c1, b. **Branch:** `claude/p4-c2-reasons`.

## Package d: The check in the demo server

**Goal:** the demo server answers `view.open` with a schema, its windows and counts, and `schema.infer`, with the words of the program.

**Read first:** the Schema reference with section 13; "The language of a check"; `demo/queries/{values,number,pattern}.ts` (`readJson`, `Members`, `List`, `WrittenNumber`, `WrittenText`, `Budget`, `isEqual`, `orderOfNumbers`, `readPattern`), `demo/evaluate.ts` (`FORMATS`), `demo/profile.ts`, `demo/handlers/view.ts`.

**Files:** those of the map. Must not touch: `demo/queries/`, `demo/passes.ts`, `demo/server.ts`: when a hook is missing, stop and report it.

**Interfaces.** Consumes: `RecordTest`, the cases, the limits. Produces: a demo server for w, f1 and f2.

**Steps**

- [ ] The task list: `2026-12-26-bigjson-phase-4-d-demo.md`

*Task 1: the engine* (`test/demo-schema.test.ts`). It is written from the reference on the values of `demo/queries/values.ts`, which keep digits, doubled names and the order of members. In the trial it had about 250 dense lines.

| Test | Input | Result |
|---|---|---|
| `every case of the reference` | the cases without `"demo": false` | equal in what it says, kinds, violations, order, code and message |
| `the cases that the demo leaves out are few` | the cases with it | only the groups that section 13 names |
| `a schema that multiplies is stopped` | 28 levels | `untested`, by its budget |
| `a schema is never fetched` | outside references, with `fetch` replaced by one that throws | `schema_ref`, not called |

*Task 2: inference* (`test/demo-infer.test.ts`): the group of inference; the sample files of the demo.

*Task 3: the requests* (`test/demo-check.test.ts`).

| Test | Input | Result |
|---|---|---|
| `a check answers like the program` | the table of `a_check_has_the_records_of_its_schema` in `tests/check.rs` and `a_row_says_what_is_wrong` in `tests/check_reasons.rs` | the same fields |
| `the kinds climb with the count` | a `Stepper` | each `view.count` has the kinds so far |
| `a check within stages` | a stage and a rest | only their records |
| `a check can be stopped and exported` | `cancel`; `export` and its preview | as for a filter |
| `a session keeps a check` | save, open again | the same place |
| `kinds are ordered as in the program` | names that differ beyond U+FFFF | by code points, not by UTF-16 units |

The rows of `views.test.ts` and `transport.test.ts` that say "phase 4 is refused" go.

- [ ] Commits `feat: check records in the demo server`, `feat: infer a schema in the demo server`

**Decisions left to the package:** how line and column of a fault are found: `JSON.parse` words it differently in each browser, so the demo needs a loop of its own. The reason may be one word for all faults.

**Differences that stay**, in section 13 of the reference: the regular expressions of the browser (as for queries); the reason inside `Not valid JSON: …`; the sample of the profile, which is smaller, so an inferred schema can differ on long files.

**Pitfalls**

- `demo/handlers/view.ts` must send `kinds` and `violations` only in a check, or existing tests of windows fail.
- `"length"` of a text in JavaScript counts UTF-16 units: `[...text].length`.
- A name `__proto__` in a schema or a record: use `Map`, never a plain object.

**Done when** all checks of `web/` pass.

**Model:** Opus. **Needs:** s1, s3. **Branch:** `claude/p4-d-demo`.

## Package w: Tab state

**Goal:** everything that a user does with a check goes through `session.checks`, in every order of answers, typing, files and tabs.

**Read first:** "Seams", `schemacheck.ts` and the hooks; "Decided in the plan" 25 to 34; `web/src/stages.ts` for the pattern; `web/test/{check-hooks,stages-session}.test.ts`.

**Files:** those of the map. Must not touch: `session.ts`, `files.ts`, `savestate.ts`. When a hook is wrong or missing, stop and report it.

**Interfaces.** Consumes: `CheckHost`, the demo server. Produces: `SchemaChecks`, for f1 and f2.

**Steps**

- [ ] The task list: `2026-12-26-bigjson-phase-4-w-tab-state.md`

*Task 1: on and off* (`test/schemacheck-session.test.ts`, on the demo server with `delay`).

| Test | Input | Result |
|---|---|---|
| `the first time it infers` | `setOn(true)` with a filter | one `schema.infer`; all records of the stage until the answer; then one `view.open` with it, violations, no kind |
| `the schema stays` | off, on; another list and back | no second `schema.infer`; what was listed and the kind are as before |
| `off goes back to the filter` | a filter, a draft that was not applied, on, off | that filter is applied; the draft stands in the bar again |
| `leaving while it infers` | another list, another file, off, the file is closed, before the answer | nothing is opened for it; the answer is kept for the place when it still is there |
| `inferring fails` | `io`, a lost connection, `container_gone` | the reason is told; the switch stays on and `load` asks again when the place is shown or the connection is back |
| `the record on the top stays` | on, off, a kind, matches | as for a filter: the same record, or the next visible one |

*Task 2: what is listed.*

| Test | Input | Result |
|---|---|---|
| `violations matches and kinds` | `showOnly` with each | the spec; both `show` clear the kind; the same again opens nothing |
| `a kind is taken and given back` | a kind, then `null` | the view of before, with what it had counted |
| `two quick presses` | two kinds, the answers in the other order | the last one is on the screen |

*Task 3: the drawer's text* (`test/schemacheck.test.ts` for what needs no server).

| Test | Input | Result |
|---|---|---|
| `a schema is used when it is one` | text by text to a good schema, with a clock that the test turns | one `view.open`, 300 ms after the last key; `isEdited`, the kind is cleared |
| `a wrong schema changes nothing` | not JSON; `schema_ref`; the view of before counts on | `refused` has the sentence; the rows and the count stay; mended: the reason goes |
| `the same schema is not opened again` | other spacing; typed and taken back | no request; the draft keeps its spacing |
| `an old refusal does not hide a new schema` | a wrong text, then a good one, answered in the other order | the good one is used, nothing is refused |
| `typing ends with the place` | typing, then another list before the 300 ms are over | the draft stays with its list; it is used when that list is shown again |
| `reset asks again` | own schema, `reset`; the file has grown | the newer inferred one; `isEdited` is off, draft and kind are gone |
| `a schema that is too long is refused here` | 1 MiB and one byte more, counted in UTF-8 | the sentence, no request |

*Task 4: sessions and tabs.*

| Test | Input | Result |
|---|---|---|
| `a check comes back with the session` | own schema, a kind, on; inferred and on; own and off | the first is opened at once at its place; the second is inferred; the third shows the filter and keeps the schema |
| `a kind that is gone is cleared` | the session has an inferred check with a kind; the schema that is inferred now does not find it; the same while the count still runs, and with a kind that the user has pressed since | when the count is done: no kind, all violations, one `view.open`; not before; that kind stays |
| `the count of a kind has only others` | an own schema whose kind has 0 records now | the kind is cleared, too: nobody can press it in the drawer |
| `a check from somebody else` | a state with a wrong own schema | the drawer has the text and the reason; all records are listed |
| `each tab has its own check` | two tabs on one server | a kind in one changes nothing in the other |
| `a stage under a check` | another stage is shown; the stage is deleted in another tab; its filter is edited | the check goes on in the stage that is shown then |
| `the file changes under a check` | reload, growth, closing, Rebuild | the same check on the new records; an inferred schema stays until `reset` |
| `only the user's doing is saved` | an answer of `schema.infer`; a kind | no `session.save`; one |

- [ ] Commits `feat: switch between filter and schema check`, `feat: use a schema while it is typed`

**Decisions left to the package:** how `edit` waits, so that a test turns the clock (an interval from the caller).

**Pitfalls**

- `Check` is replaced and never changed: `place.check === check` tells whether an answer still fits.
- A refusal of the *restored* schema leaves no good schema to go back to: the place has none, not the wrong one.
- `load` is called by the session, more than once for the same place: a second call while the first is on its way asks nothing.
- A refusal of `schema` or `schema_ref` was told to nobody; every other one was told already.
- `setOn(false)` must not go through `setFilter` when it would write the filter into the history again.

**Done when** all checks of `web/` pass, and a test with 500 random steps (switch, press, type, other list, reload, growth, lost connection) ends each time with the view that a fresh page would open for the same `Check`.

**Model:** Opus. **Needs:** d. **Branch:** `claude/p4-w-tab-state`.

## Package f1: Bar and drawer

**Goal:** the user switches to the check, sees its state, edits the schema and presses kinds, with pointer or keyboard.

**Read first:** UI reference, section 6 and 3; `design/mockup/js/schemapanel.js` and its CSS; "Decided in the plan" 23 to 30; `web/src/{stagebar,indexpanel,pending,statusbar}.ts` for the style.

**Files:** those of the map. Must not touch: `schemacheck.ts`, `layout.ts`, `drawers.ts`, `filterbar.ts`.

**Interfaces.** Consumes: `session.checks`, `place.check`, `place.schemaDraft`, `place.count`, the topics `check`, `count`, `place`, `profile`, `Drawers`. Produces: `mountSchemaPanel`.

**The bar** is as in section 6 of the UI reference. What is new:

| Part | Text |
|---|---|
| Name | `Reading a sample…`; `Inferred schema · N fields`, `Edited schema · N fields`, with `, partly` behind an inferred one that left fields out. N is the number of fields that the schema names |
| Summary | `1 record does not fit · P%` / `N records do not fit · P%`, `1 record fits · P%` / `N records fit · P%`, `N so far`; `N with <kind> · P%` for a kind; empty when stopped |
| Status bar | `1 record does not fit · P% · counted in S s` / `N records do not fit · P% · counted in S s`, `1 record fits · P% · counted in S s` / `N records fit · P% · counted in S s`, and `N untested` in place of today's `N records too large to test` |
| Drawer, footnote | `Draft 2020-12, with "format" checked. Other drafts are read as 2020-12. Unknown formats, idn-email and idn-hostname are not checked. References to other files or URLs are not followed.` For an inferred schema before it: `Made from a sample of N records.` |
| Drawer, status | `Valid schema`, or the sentence of the refusal, whole, in the danger colour, `role="status"` |
| Kinds, last row | `other kinds` with its count, no button, with the tooltip `Only the first 1,000 kinds are counted one by one` |

**Steps**

- [ ] The task list: `2026-12-26-bigjson-phase-4-f1-bar.md`

*Task 1: the switch and the bar* (`test/schemapanel.test.ts`).

| Test | Result |
|---|---|
| `the switch changes the bar` | the query box, the suggestion strip and the error line go, the schema bar comes; `aria-pressed`; the focus stays on the switch |
| `the switch is off without a list` | no file, an unread file: disabled; an object container: enabled |
| `the bar says what is checked` | the texts of the table, each |
| `a kind is shown and cleared` | the tag, its `×` with the focus afterwards on `Does not fit`; neither of the two is pressed meanwhile |
| `next stage waits` | off while a check is on; `N` and `Ctrl Enter` do nothing |
| `a field does nothing during a check` | click and `Enter` on a field of the sidebar: no request, the draft of the filter as before |

*Task 2: the drawer.*

| Test | Result |
|---|---|
| `the text can be edited` | typing calls `edit`; `Tab` leaves the field; the text is not replaced while it has the focus and the user types |
| `a refusal stands under the text` | each of the three sentences whole; gone when mended |
| `reset puts the inferred text there` | the text, the name in the bar |
| `the kinds are a list` | most first; the pressed one; press again shows all; `Counting…`; `Every record counted so far fits the schema` |
| `the list keeps its focus while it counts` | the order changes: the focus stays on the kind, not on the place |
| `a thousand kinds are drawn` | 1,000 and the row for the others |
| `the drawer is left` | switch off, another list without a check, another panel, `Esc`, a narrow window |
| `names are text` | kinds with `<img>`, U+202E, a line break and 256 bytes: text nodes in `bdi`, one line each |
| `another list is another schema` | the drawer is open and the user goes to another list with a check: its text and its kinds |

- [ ] Commits `feat: switch to the schema check in the filter bar`, `feat: edit the schema and press kinds in a drawer`

**Decisions left to the package:** how the 1,000 rows stay fast while the count climbs.

**Pitfalls**

- The summary is a live region: tell it when the count is done, not ten times a second.
- `value` of a `textarea` turns `\r\n` into `\n`: compare with what the field gives back, not with what was put in.
- WebKit cuts the text of a one-line field at 524,288 characters (pull request 74). Nobody has tried it with a `textarea`: compare the length of what was put in with what is there, and say "too long to edit here" when it is less, or an edit would cut the schema.

**Done when** all checks of `web/` pass, and the report has three pictures of the demo page: the bar, the drawer with a refusal, the kinds.

**Model:** Sonnet. **Needs:** w. **Branch:** `claude/p4-f1-bar`.

## Package f2: Reasons in rows

**Goal:** each record that breaks the schema says where and why, and everything else on a row works in a check.

**Read first:** UI reference, section 6 "Reasons beside records", 4 "States", 7; "Decided in the plan" 10, 19, 28, 29; `web/src/{render,lines,dataview,rowactions,bulk}.ts`.

**Files:** those of the map. Must not touch: `lines.ts`, `windows.ts`, `schemapanel.ts`.

**Interfaces.** Consumes: `ViewRecord.{violations, kinds, reason}`, `place.check`, `place.schemaDraft.refused`. Produces: `reasonAt`, `saidWith`.

**Steps**

- [ ] The task list: `2026-12-26-bigjson-phase-4-f2-rows.md`

*Task 1: where a reason stands* (`test/reasons.test.ts`, `test/render.test.ts`).

| Test | Input | Result |
|---|---|---|
| `a closed record says its first violation` | `user.email: not a valid email`; at the record itself | with the path; only the message |
| `an open record says each at its line` | two at one line, one inside a folded object, one inside a folded list | `a; b`; the first inside it, with its path from there |
| `a missing member is said by its object` | `required` two levels down | at the line that opens the object; at the record's first line for the record |
| `a line that is not there` | a violation behind "Show more", and in a cut text | at the line that holds the place: the nearest one above that is shown |
| `closing lines say nothing` | an object with a violation, open | nothing at its closing bracket |
| `a broken line is as before` | with and without a check | `reason` at the right |
| `a record that was not looked at` | `reason` without `violations` | the sentence, without the red dot |
| `the dot marks the first line` | an open record that breaks; one that fits | only there; none |
| `reasons are text` | markup, direction marks, a message of 400 characters | text nodes in `bdi`; at most 45 % of the width; the whole text as a tooltip and for a screen reader |
| `reasons are not copied` | select and copy, `Copy` in the menu | the text of the record alone |

*Task 2: the view* (`test/states.test.ts`, `test/rowactions.test.ts`, `test/bulk.test.ts`).

| Test | Input | Result |
|---|---|---|
| `nothing breaks and nothing fits` | an empty check of each | `Every record fits the schema`, `No record fits the schema`, a kind: `No record is of this kind`; the button `Back to the filter` |
| `a refused schema dims the rows` | refused, mended | 60 %; not |
| `no text is marked in a check` | a filter with a mark, then a check | no mark |
| `show in context leaves the check` | from a violation | the filter, none applied, the record at its place and flashed; the hint `leaves the schema check` |
| `filter by this leaves the check` | a value of a violation | that filter is applied, and the check is off |
| `an export says what it has` | violations, matches, a kind, within a stage | the title `Export matching records`; `In <chain>`; `Records that do not fit the schema`, `Records that fit the schema`, `Records of the kind <kind>`; below it `The records are written without the reasons.`; the name `<name>.filtered.jsonl` |
| `the dialogs of a bulk change say it too` | the same four | the same lines, from the same function of `bulk.ts` |

- [ ] Commits `feat: say beside a record what breaks the schema`, `feat: let exports and row actions know a schema check`

**Pitfalls**

- Rows are drawn while scrolling: work out the lines of the violations of a record once for its folds, not for each line.
- `path` names a member by name; of a doubled name the last one is meant. It can also lead to what the text on the screen does not have, because the file has changed.
- `place.filter.text === ''` means "a stage" today: ask `place.check?.isOn` first.

**Done when** all checks of `web/` pass, `the frame time of the scroller` in the report is as before, and the report has a picture of open and closed records with reasons.

**Model:** Sonnet. **Needs:** w. **Branch:** `claude/p4-f2-rows`.

## Package j: Joining

**Goal:** the program, the demo server and the page do the same, and acceptance points 1 to 3 have a result.

**Read first:** `web/contract/`, `web/e2e/{program,page,faults}.ts`; HANDOFF, how the checks are run; the reports of all packages.

**Files:** those of the map. A fault that is found goes back to the session of its package or to a repair session, never into this branch in silence.

**Steps**

- [ ] The task list: `2026-12-26-bigjson-phase-4-j-joining.md`

*Task 1: the contract* (`web/contract/schema.test.ts`), the built program against the demo server.

| Test | Input | Result |
|---|---|---|
| `both say the same about each case` | the cases of the reference that both have: each schema on a file with the records of its group | the same `violations`, `kinds`, `reason`, count and order, or the same refusal |
| `both infer the same` | 20 small files, whose sample holds every record in both | the same text |
| `both check within stages` | a chain with a rest | the same windows and counts |
| `both refuse the same requests` | no `schema`, a wrong `show`, a kind that is too long, a schema of 1 MiB and one byte more | the same code |

How violations are compared: as whole lists in their order, paths as JSON and messages as text. Left out are only the words inside `Not valid JSON: …` and what section 13 of the reference names.

*Task 2: in the real page* (`web/e2e/schema.spec.ts`).

| Test | What is done | Expected |
|---|---|---|
| `finds the oddities of the generator` | `cargo xtask gen` with 100,000 events; infer; read the kinds in the drawer | for `latency-as-text`, `bad-email` and the broken lines exactly the numbers that the generator printed, and no other kind (**acceptance 1**) |
| `long notes break nothing` | the data set `orders`, its list `orders`; infer | no kind, although the generator printed `long-notes` (**acceptance 1**) |
| `words the kinds as the preview` | the same | `latency_ms · type`, `user.email · format`, `not valid JSON` (**acceptance 2**) |
| `narrows to one kind and back` | a kind, scroll to the end, `×` | the number of rows is its count; each row has its reason |
| `opens nothing outside` | paste a schema with `$ref` to a server of the test, by `http:` and by a relative path | the sentence; the server got no connection; the log of the page has no request (**acceptance 3**) |
| `keeps the last good schema` | break the text, look at the rows, mend it | dimmed, then as before |
| `checks a stage` | filter, `N`, check | the count is that of the filter written with the check by a loop in the test |
| `finds everything again` | own schema, a kind, a place in the middle; the program is killed with `SIGKILL` and started with the same session | the check, its kind, its place |
| `follows a file that grows` | append violating lines | the counts climb |
| `two tabs check on their own` | two tabs, two schemas, a kind in one | each keeps its own rows and counts |
| `exports a kind` | to a download, and through a query | the records |
| `does all of it by keyboard` | switch, drawer, type, kinds, back | the focus is never lost |
| `says what is wrong with a changed record` | a violation, its value edited in the row, undone, a record inserted | the reason of the text on the screen, each time |
| `is safe with names from a file` | keys and values with `<img onerror>`, direction marks | text; no dialog, no request |

*Task 3: numbers, once by hand:* 1,000,000 events (339 MB): infer, count, press a kind; memory of the process with 20 checks open; the size of the program before and after the phase.

*Task 4: documents.* `README.md`: a part on the schema check with its limits. UI reference, new section 22 "Schema check": what differs from section 6 (the texts of f1 and f2, the kinds, the drawer, the session). HANDOFF belongs to the coordinator.

- [ ] Commits `test: compare the schema check of program and demo server`, `test: check records against a schema in the real page`, `docs: tell of the schema check`

**Pitfalls**

- The page is built before the program is compiled. After each change of the page: both.
- The generator says "latency as text" and the kind is a type error. The numbers are equal only when no record has two oddities at one field and a broken line is only broken: read `xtask/src/generate.rs` before you compare, and say it in the test.
- Chromium alone is here. The report names what runs only when the owner turns the other browsers and systems on.

**Done when** all checks pass, in the order of "Global Constraints", and the report has a line for each acceptance point.

**Model:** Opus. **Needs:** c2, f1, f2. **Branch:** `claude/p4-j-joining`.

## Package q: A bulk change on a kind

**Goal:** the records of one kind, or all that break the schema, are changed in one step, undone and saved.

**Read first:** spec 10 and 11; the plan of phase 3, "Beside phases 4 and 5", its decisions 15 to 24 and its packages c, f, p and k, and what of them is on `main`; "After phase 3".

**What phase 3 has, and what is left for q:**

| Seam | State |
|---|---|
| `Filtered::freeze` gives the set of any view, whatever its test is | there: test `a_set_of_any_test` of phase 3 |
| `change.add` names a `view`; `bulk.preview` takes any view, also while it counts | there |
| The lines "Where …" of all dialogs come from one function in `bulk.ts` | there; f2 has put the words of a check into it |
| Each record is asked in one place, `Job::ask` in `pass/chunk.rs`, and a pass that is derived by `after_change` can reach the old `Laid` as well as the new one | there. s2 has put `test_noting` into it |
| The kinds follow every change, a bulk change included | there: s2, `kinds_follow_a_change` |
| `BulkWhere::Schema` is made from the spec of the view, with `show`, `kind?` and `within?` | **q:** phase 3 makes it in `filter::bulk_step`, in `session/filter.rs`, for `Filter`, and refuses the other. The values, and the refusal goes |

**Files:** those of the map; in `session/filter.rs` only `bulk_step`. When the dialog needs more than the words that f2 has put into `bulk.ts`, stop and report it.

**Steps**

- [ ] The task list: `2026-12-26-bigjson-phase-4-q-bulk.md`

*Task 1: the bulk change* (`tests/check_bulk.rs`).

| Test | Input | Result |
|---|---|---|
| `a_bulk_change_on_a_kind` | the kind `latency_ms · type` with 300 of 20,000 records; `{"kind": "set", "path": "latency_ms", "text": "0"}` | exactly those records have a change; the others are byte for byte as before; the kind is gone from the count |
| `the_set_is_frozen` | the change makes the records fit; a second change on the same view | the first still has its 300 records; undo gives them back |
| `the_count_must_be_done` | asked while the pass is held at a gate | the refusal of phase 3, nothing is changed |
| `kinds_follow_a_bulk_change` | after the bulk change; after undo; after a change that makes a new kind | the kinds of a new check on the changed texts, each time |
| `the_drawer_knows_the_check` | `change.list` after a change on a kind within two stages; on violations; on matches | `where` with `show`, `kind` and `within`; without what says nothing |
| `untested_records_are_never_changed` | a record of 4,000,001 values | not in the set |
| `matches_can_be_changed_too` | `show: "matches"` | the records that fit |
| `a_file_that_changed_under_a_kind` | cut, replaced before `change.add` | the refusal of phase 3 |
| `random_bulk_changes_on_checks` (proptest) | random schemas, kinds and the four actions, undo, save | the file is that of a naive loop |

*Task 2: in the page* (`web/e2e/schema-bulk.spec.ts`): infer, press `latency_ms · type`, `Bulk edit`, set `latency_ms` to `0`, save; the check of the new file has no such kind, and the other two have their numbers (**acceptance 4**). The dialog and the drawer `Changes` say the kind.

- [ ] Commits `feat: change the records of one kind of violation`, `test: change a kind in the real page`

**Decisions left to the package:** none.

**Pitfalls**

- A record that has two kinds is in the set of each. The second change starts from what the first one left.
- A changed record that fits now stays on the screen until the check is opened again (`no longer matches`): spec 10.
- The set comes from the pass, not from the rows: records on no screen are in it.
- The kinds that a table has no room for are "other kinds" when they are added and when they are taken off: the number of a name never changes, so both fall together.

**Done when** all checks pass, and the report has the line for acceptance point 4.

**Model:** Opus. **Needs:** j. **Branch:** `claude/p4-q-bulk`.

## Acceptance

| Point (spec, section 19, phase 4) | In a cloud session | Not possible there, and who checks it |
|---|---|---|
| **1.** On generated files the numbers of violations equal those that the generator printed: `latency-as-text`, `bad-email`, broken lines; `missing-user-id` and `long-notes` are not flagged | `the_oddities_of_the_generator` (c2), `finds the oddities of the generator`, `long notes break nothing` (j) | Windows, macOS, Firefox, WebKit: only when the owner turns the workflows on |
| **2.** Kinds are worded as in the preview | `every_case_of_the_reference` (a2), `every case of the reference` (d), `words the kinds as the preview` (j) | nothing |
| **3.** A schema with an outside reference is refused, and no connection is opened | `a_schema_opens_nothing` (a1), `a_schema_that_is_refused` (c1), `a schema is never fetched` (d), `opens nothing outside` (j); and no package that can open one is in the program | nothing |
| **4.** A bulk change on the records of one kind works | `a_bulk_change_on_a_kind`, `kinds_follow_a_bulk_change`, the test in the real page (q) | nothing |

Unproven until the owner turns the workflows on or tries it: everything on macOS and Windows, in Firefox and WebKit, and with a screen reader. Files above 1 GB are for phase 5 (package 5c).

## Spec coverage

| Sentence of the spec | Package and task |
|---|---|
| **9.** "A second mode of the same view." | s3 1, 2; w 1; f1 1; c1 1 |
| "It shows the records that break, or fit, a JSON Schema." | c1 1; w 2 |
| "The reason is beside each record." | c2 1; f2 1 |
| "It counts the records per kind of violation, and can narrow to one kind." | s2 2; c1 1; w 2; f1 2 |
| "The schema is pasted by the user or inferred." | w 1, 3; b; c2 3; f1 2 |
| "Draft 2020-12." | s1; a1 1; a2 1, 2; decisions 2, 3 |
| "References to other files or to URLs are not followed, and the error says so." | a1 1, 2; c1 1; d 1; f1 2; j 2 |
| "`$defs` inside the schema work." | s1 2; a1 1; a2 1 |
| "`format` is checked … and says so in the UI." | a1 1; a2 1; f1 (footnote) |
| "**Engine:** the `jsonschema` crate on fully parsed records, so it is slower than a filter." | **changed:** decision 1, points about the spec 1. The crate checks the engine: a2 2 |
| "It uses the same pass machinery: chunks, matches, counts, cancel." | s2 2; c1 1, 2 |
| "`pattern` uses the same regular expressions as the filter." | a1 1, 3; decision 5 |
| "**Formats.** … Both use one implementation, the module `formats`" | a1 1 (`formats::Format` for the five) |
| "Other formats use the `jsonschema` crate's own tests." | **changed:** decision 7, points about the spec 2 |
| "A violation kind is the place in the schema plus the keyword that failed, worded as in the preview" | s1; a2 1; decision 10 |
| "A broken record has one violation, of the kind `not valid JSON`." | c1 1; d 3 |
| "at most 1,000 kinds are counted separately. The others … as 'other kinds'" | a2 3; c1 1; f1 2; decision 11 |
| Inference: `type`, `required`, `enum`, `format` | b 1, each rule; d 2 |
| **6.** "A schema check lists it [a record above 64 MiB] under neither Violations nor Matches. The status bar says how many …" | c1 1; f1 (status bar); s2 2 |
| "Records above 16 MiB are tested one at a time" | c1 1: the walk of the pass does it, unchanged |
| **8.** `profile`: "schema inference" | b |
| **10.** "the records that matched the applied filter or schema check when the change was added" | q |
| **11.** "Export writes only the records that match the current filter or schema check" | c1 1; d 3; f2 2; j 2 |
| **12.** `schema.infer` with `file`, `container`, answer `schema` | s2 1; c2 3; d 3 |
| `spec` with `mode: "schema"`, `schema`, `show`, `kind?`; "Until phase 4 … refused" | s2 1; c1 1 (the refusal and its tests go) |
| Record fields `reason`, `violations` (at most 20), `kinds` | c2 1; f2 1 |
| `view.count` with `kinds?` | s2 2; c1 1; d 3 |
| `change.list`: "`where` (the filter text, or the schema check)" | q |
| **14.** The module map of the page: `schemapanel` carried over, `schema` replaced by the server | f1; c1 |
| **15.** "Bulk edit in Schema check: offered, on the records the check shows" | f2 2 (the button stays); q |
| "Inferred `enum` … 12 distinct texts", "Inferred `required` … all of the sample" | b 1 |
| "Schema keywords: all of draft 2020-12, without outside references" | a1 1; a2 1, 2; decision 2 |
| "Click on a field in Schema check: no effect on the filter" | f1 1 |
| **17.** `schema`: "Not valid JSON: …" or "Not a valid schema: …" in the drawer; keeps the last good schema | a1 1; w 3; f1 2 |
| `schema_ref` with its sentence | a1 1; f1 2 |
| **18.** Property tests | a2 2; s2 2; q |
| **19, phase 4.** "check records against an inferred or pasted schema, see each reason, and narrow to one kind" | j 2 |
| **20.** The limits: 64 MiB, outside references, 1,000 kinds, sample | c1 1; a1 2, 3; a2 3; f1 (`Made from a sample of N records`) |
| **22.** "Phase 4 must turn off its default features", "with the linear-time `regex` engine", "a custom test replace a built-in format" | Answered by "What was tried"; the crate is only in the tests |
| UI reference 4: rows dimmed, empty messages, no marks in schema mode | f2 2 |
| UI reference 6: bar, reasons, drawer | f1; f2 |

## Not in this phase

| What | Where it comes, or why not |
|---|---|
| A check as a stage, and filters on what breaks a schema | Not asked for. A stage is a text of the filter language in the session, in "Copy as one filter" and in the field indexes. An export of a check is a file that can be filtered |
| Pressing a kind reads only the records that break the schema | Would make a second look at a large file fast. The pass can do it (`whole_chunk` from the matches of the first pass), but it was not tried. Phase 5a, if its numbers ask for it |
| Schemas from a file, or several schemas in one session | Paste is there; not asked for |
| Schemas of other drafts with their own meaning | `dependencies` and the like are ignored as unknown keywords; a list in `items` is refused, because reading it as nothing would let every list pass. Spec: draft 2020-12 |
| Following references, also to files beside the opened one | Spec: never |
| `bigjson export --schema` and `bigjson check` on the command line | Not asked for; the parts for them are there after c2 |
| The reasons in an export | An export has the records of a view. A query can not ask for the violations |
| Folding all records of one kind, jumping from a kind to its place | Not asked for |
| Field indexes for a check | Decision 16 |
| Speed goals for a check | Phase 5a |

## Points about the spec

Nothing here stops the packages s1 and s2: question 1 is answered. The coordinator settles them with a pull request on the spec before wave 1. The new sentences:

1. **Section 9, "Engine".** In place of the first sentence: "**Engine:** bigjson's own, in the module `schema`. It cuts a record into its values once and looks at those that the schema names, so it is slower than a filter. Its work for one record has a limit; a record above it counts as too large to test. The tests compare it with the crate `jsonschema`, which is not in the program: it lists errors without a limit and has no cancelling, so a small schema can take all memory of the computer; it can be stopped only by a trick that leaves kinds, order and wording to be made by bigjson; and it would make the download 45 % larger." The rest of the point stays.
2. **Section 9, "Formats".** In place of "Other formats use the `jsonschema` crate's own tests.": "The other formats of draft 2020-12 have tests of their own, which the Schema reference defines. `idn-email` and `idn-hostname` are not checked."
3. **Section 9, a new point:** "**The Schema reference** (`2026-12-26-bigjson-schema-reference.md`) says in which order the keywords are asked, how violations are worded and which sentences refuse a schema. Its cases are run by the program and by the demo server."
4. **Section 9, "A violation kind".** Add: "Array positions are left out. A name that the schema does not write is `*`: `labels.* · type`. The record itself is `.`. A name above 256 bytes counts under 'other kinds'."
5. **Section 9, a new point:** "**With stages.** A check looks at the records of the stage on the screen. It is no stage itself. A schema that is not used any more leaves memory; what was counted with it is kept as for a filter."
6. **Section 9, the table of inference.** `type`: add "Whole and other numbers together are `number`." `enum`: "Text fields with at most 12 distinct sampled values of at most 200 characters; `null` is one more value where it occurs". Below the table: "An inferred schema has at most 1 MiB; a wider one leaves out the deepest fields and says so."
7. **Section 12, the row `schema.infer`:** the answer is "`schema` (text), `partly?`". **`spec`:** `{mode: "schema", schema, show: "violations" | "matches", kind?, within?}`; the last sentence, "Until phase 4 …", goes. Add: "`kind` wins over `show`." **`session.save`:** a place gets "`check?` (`on?`, `schema?`, `show`, `kind?`)".
8. **Section 12, the table of record fields.** `reason`: "Why it is broken, or the message of the first violation, or that there was too much to look at to say it". `kinds`: "Kinds of violation, at most 20".
9. **Section 14a, the table of what a session holds:** a new row "The schema check | For each place: whether it is on, the schema if the user has changed it, what is listed". In "Too large a state", "those without stages before those with stages" becomes "those without stages and without a schema of the user before the others". In "A state that is larger than a message", as pull request 120 has it, add: "The schema of a place is never left out alone: a page cannot ask for it, and would save the place without it."
10. **Section 4.** The row of `schema` in the table of modules: "| `schema` | Schema check | "read this schema", "violations of this record" | `cancel`, `cond`, `error`, `formats`, `kind`, `limits`, `path`, `scan` |". In the list of crates `jsonschema` goes, and behind it: "For the tests alone: jsonschema, without its default features."
11. **Section 19, the table of phase 4** becomes:

    | Package | Files | Needs |
    |---|---|---|
    | 4a Schema reference and engine, violation kinds | the reference, core `schema` | |
    | 4b Inference | core `profile` | |
    | 4c Schema specs in views, counts per kind, reasons | core `pass`, `session` in `crates/bigjson` | 4a, 4b |
    | 4d Schema bar and drawer, reasons in rows, the demo server | `web/` | 4c for the messages |
    | 4e A bulk change on the records of one kind | core `pass`, `session` in `crates/bigjson` | 4c, 4d, phase 3 |

    **Section 22.** "`jsonschema` fetches outside references by default. Phase 4 must turn off its default features `resolve-http`, `resolve-file` and TLS." becomes "`jsonschema` is only in the tests, without its default features, and with outside references turned off." Under "Still open" the points "That `jsonschema` can run with the linear-time `regex` engine." and "That the `jsonschema` crate lets a custom test replace a built-in format. …" go: the crate can do the first, and the second is not needed.
12. **Section 20**, new rows: "A schema has at most 1 MiB, 100 regular expressions, 8 KiB in each and 16 KiB in all", "A record with more than 4,000,000 values, or that takes more than 10,000,000 steps, is not checked | It counts as too large to test".
13. **UI reference, section 3**, says that `Bulk edit` is hidden in schema mode, and that the switch is off in an object container. The spec says otherwise for the first, and this plan for the second. Section 22, by j, says what holds.

## Questions for the owner

**Answered by the owner on 2026-12-26.** These are decided:

| # | Question | Answer |
|---|---|---|
| 1 | The spec names the crate `jsonschema` as the engine. The crate lists errors without a limit and has no cancelling: a pasted schema of 2 KB made it use all memory until the system ended the program. Its plain verdict is safe on this schema. It can be stopped only by a trick: a keyword of ours in every subschema that unwinds. That does not reach into one long keyword, leaves kinds, order and wording to be made by us, keeps the 45 % by which the download grows (4.6 to 6.7 MB) and does not help the demo server. May bigjson have an engine of its own (3 % larger), with that crate only in the tests to check it? | **Yes.** The trial agreed with the crate on 171,000 random schemas. The price: about 2,000 lines of our own to keep right |
| 2 | May `jsonschema` with its 31 packages come into the lock file for the tests? Nothing of it is in the program. | **Yes**: without another opinion the engine would only be checked by itself |
| 3 | A check looks at the records of the stage on the screen, not at those of a filter that only stands in the bar. Right? | **Yes**: the switch back to "Filter" brings that filter again. To check only filtered records, make the filter a stage |
| 4 | A check cannot be a stage, so nobody can filter what breaks a schema, short of exporting it. Enough for 0.4? | **Yes** |
| 5 | Is the schema that the user wrote kept in the session? It can hold names of fields and values. | **Yes**, as filters are. An inferred one is not kept but made again |
| 6 | For `anyOf` and `oneOf` the row says only that no branch fits, not why each of them does not. Right? | **Yes**: the list would name things of which only one has to be mended |
| 7 | A schema that says "draft-07" is read by the rules of 2020-12, and the drawer says so. Only a list in `items`, which means something else there, is refused with `#/items must be a schema`. Or should every other draft be refused? | **Read it**: most are the same in both |
| 8 | Texts above 200 characters are not inferred as an `enum`. Right? | **Yes** |
| 9 | Pressing a kind reads the file again, at the speed of a check. May the faster way wait for phase 5? | **Yes** |
| 10 | `idn-email` and `idn-hostname` are not checked. Right? | **Yes**: they need large tables, and hardly anybody uses them |
| 11 | Schemas share the 1 GiB that all open filters may take, so many large filters can keep a schema from opening. Right? | **Yes**: the message says what to close |

No question is open.
