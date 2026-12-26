# bigjson phase 5: Hardening (release 1.0) — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The user can rely on bigjson for very large files. Each target of the design spec is measured and written down, met or not; the readers of untrusted text are fuzzed; a job on a 10 GB file checks speed and memory; every action has a key and every text enough contrast; a user finds a guide; and the owner has a list to go through before the release of 1.0.

**Architecture:** Two parts. **Part one** needs nothing of phases 3 and 4 and starts from the present `main`: tools that measure (`cargo xtask measure`, `large`, `fuzz`), the speed and memory faults that the first measurements showed, fuzzing, accessibility, and the points that the pull requests of phases 2x to 2z left open. **Part two** starts when phases 3 and 4 are merged: the same for editing and the schema check, the user documentation, the release checks.

**Tech Stack:** as before. One new crate in the program, only in its static Linux builds: `mimalloc` 3.7.3. The spec names it in section 4 and asks for a benchmark; the benchmark is below. One new npm package for tests only: `axe-core` 4.14.1. The fuzzer is `cargo-fuzz` 0.13.2 with a dated nightly toolchain, in a folder of its own outside of the workspace.

## What was tried before this plan was written

In a scratch copy of `main` (`fa660d9`), which is thrown away. The command `bigjson export` (pull request 118, `5222624`) came after it: it was read and its points are in the list below, but it was not measured. Pull requests 119 and 120 were read and are not merged. After the review of this plan its new claims were tried again on `5222624`. Machine for every number here: a cloud session, Linux, 4 virtual cores of an Intel Xeon at 2.1 GHz, 15 GiB of memory, a virtual disk that gave 2.7 GB/s to `dd` for 2 GB. **"Cold"** means that the page cache was emptied before; the host may still have had the file in its own memory. One heavy job at a time.

### Where the program stands against section 18 of the spec

`e10` is `cargo xtask gen --size 10GB` (29,533,087 records, written in 32 s). `e100` is a real file of 100 GB with 295 million records: ten clones of `e10` on an XFS image that shares their blocks, so it took 10 GB of disk. Times are those of the protocol, taken by a client on the same machine.

| Target | Goal | Measured | Met |
|---|---|---|---|
| `file.open` to the first window, JSONL | under 100 ms | `e10` cold: half within 8.0 ms, longest 10.5 (10 runs). `e100` cold: 10.8 and 16.4; longest of all runs 19.1 | yes |
| A jump with the scrollbar | under 200 ms | `e10`, 200 jumps: 1.5 ms, longest 5.9; cold 1.8 and 5.5; while the index runs 2.1 and 7.8; while a count runs 1.9 and 3.4. `e100` while the index runs: 4.0 and 17.4 | yes |
| A window while scrolling (200 records) | within 30 ms | `e10`, 200 windows: 2.3 ms, longest 5.7; cold 2.3 and 4.8; while a count runs 2.2 and 6.1 | yes |
| Indexing | at least 1 GB/s | JSONL: `e10` cold 1.72 GB/s, in memory 10.4; `e100` 2.33. **A document (`orders`, 3 GB): 0.43 GB/s** | JSONL yes, **documents no** |
| A filter pass, two fields, each core | at least 300 MB/s | `e10`, 3 threads, normal Linux build: 412 to 425 MB/s a thread. **The static build that npm would ship: 395 to 450 on two fields, but 143 to 155 with a pattern and `lower()`**, where the normal build has 360 | two fields yes; **patterns in the shipped build no** |
| Memory while filtering 100 GB | under 300 MB | `e100`: 67 MB of its own at most, 69 MB resident at most, 18 million matches | yes for usual records; **with long ones at the edge on 4 cores, and above it with more**: fault 3 |
| Memory while field indexes are built | under 300 MB, 5 MB for each thread and field | `e10`, one field after the other: 15, 16, 20 MB in all | yes |
| Building one field index | at least half as fast as a filter on that field | `level` 6.0 s, `latency_ms` 6.1 s, `ts` 7.7 s; a filter on two fields 7.8 to 8.1 s | yes |
| A filter that indexes answer, for each GB | under 100 ms | 16, 32 and 32 ms | yes |
| Opening a session with a 10 GB file, to the first window | under 200 ms | from the start of the program: 39 ms, longest 45; cold 54 and 76 (10 runs) | yes |

In Chromium, with `e10`: from the link to the first rows 233 ms, longest 244 (6 runs); from a press on the scrollbar to new rows 27 ms, 95 in 100 within 36 (30 presses; for one the script saw no other row within its second, which was not looked into); 300 frames at 600 pixels a frame: 18 ms, longest 43, never "searching…".

### Five faults that this showed

1. **The static Linux program is slow where a condition allocates.** 3 GB of `events`, 3 threads, two runs each, seconds:

   | Filter | normal build | static (musl) | static with `mimalloc` |
   |---|---|---|---|
   | `level == "info" and latency_ms > 500` | 2.2, 2.1 | 2.5, 2.2 | 2.2, 2.9 |
   | `any(items, qty > 1 and "a")` | 2.0, 2.2 | 3.4, 3.4 | 2.3, 2.4 |
   | `msg matches /t[a-z]+ out/ or lower(service) == "pay"` | 2.7, 2.8 | **7.0, 6.4** | 3.4, 3.1 |

   With `mimalloc` the program is still static, about 0.11 MB larger when compressed (5,566,489 bytes against 5,455,194 on `5222624`), and holds 20 to 35 MB more memory. All numbers of the earlier phases were taken with the normal build, which nobody will get from npm.
2. **The field profile of long records takes half a minute.** 1.4 GB with 70 records of 15 to 60 MiB: `profile.get` answered after 35.6 and 36.2 s of one core. A filter over the same file takes 0.9 to 6.7 s. Until then there is no field list and no completion. `mimalloc` does not help here: the reviewer saw 23.6 s in the normal build and 33.1 s with it for 40 such records.
3. **Memory grows with the cores when records are long.** The limit "one at a time" begins at 16 MiB. A pass over records of 15.5 MiB took 60 MB with 1 thread, 125 with 3, 245 with 7 and **475 MB with 15** (peak resident, core only). With records of 4 MiB and 15 threads 149 MB; of 0.3 MiB 21 MB. **The whole program on this machine, with 3 pass threads,** needs more than the core alone: up to the end of a filter over lines of 15.5 MiB 167 to 181 MB in the normal build and 196 to 219 in the shipped one; over lines of 15 to 60 MiB 227 to 230 and 221 to 247. The reviewer measured on until the profile beside it had ended: 209 to 212 and 231 to 283; 249 to 276 and **245 to 319**. So 300 MB is at the edge on 4 cores already.
4. **A long pattern in a filter** (`\W1`, 87,000 times) still takes 1.7 GB for a second before it is refused; 20,000 times 412 MB; at 8 KiB of pattern 80 MB in all. Known since the hand-off. Honest long patterns are cheap: 1,000 texts of 36 letters joined by `|` (37 KB) 31 ms and 26 MB for the whole program, 20,000 words (180 KB) 80 ms and 43 MB, 50,000 words (550 KB) 0.4 s and 102 MB. Harmful is what repeats classes: `\PL` with the flag `i`, 8,190 bytes, 0.5 s and 118 MB.
5. **The static program moves a long line onto itself again and again.** Found by the review of this plan and measured again. `jsonl/walk.rs` calls `buffer.copy_within(from..end, 0)` after each piece, also when `from` is 0. glibc sees that both places are the same and does nothing; the static build moves the whole buffer, so the work grows with the square of the length. `mimalloc` changes nothing about it. A filter `level == "error"`, seconds:

   | Lines | normal | static | static with `mimalloc` | that, and `if from > 0` around the call |
   |---|---|---|---|---|
   | 0.9 GB, 64 of 15.5 MiB | 0.33, 0.28 | 4.2, 4.4 | 3.9, 4.6 | 0.22, 0.27 |
   | 1.1 GB, 30 of 15 to 60 MiB | 0.65, 0.62 | **27.6** | **27.3** | 0.49, 0.50 |

### Tools

| What | Result |
|---|---|
| Nightly toolchain and `cargo-fuzz` | Both can be had here: `rustup toolchain install nightly-2026-12-26 --profile minimal` 9 s, `cargo install cargo-fuzz --locked` 35 s. No fallback on the stable toolchain is needed |
| Five fuzz targets, seeds from the two case files, 45 s each, one process | No crash. Runs in a second: `scan` 45,000, `document` 42,000, `query_run` 10,400, `conditions` 5,900, `queries` 4,800. A build takes 50 to 95 s, 850 MB of disk |
| With and without the address sanitizer | Without (`-s none`) three times as fast. With it, `query_run` ran out of its 2 GB on a query with an output of 64 MiB; the program itself needs 70 MB for that one. Our crates forbid `unsafe`, so the sanitizer looks at nothing of ours |
| Can the fuzzer find anything? | A fault put into the scanner by hand (`-02` taken as a number) was found from an empty corpus within the 50 s given |
| `cargo test` in `fuzz/` with the pinned toolchain 1.96.0 | Works, with a test that calls a function of the fuzz crate: so finds can be kept as normal tests |
| `axe-core` on the real program in Chromium, 19 states of the page in each theme | Runs through `page.evaluate`, past the page's security policy, which stays on. Findings under "Decided in the plan", 17 to 22. The row menu and the export dialog were not reached by the script |
| A contrast table of all colours on all backgrounds, from `tokens.css` | 60 lines of JavaScript, no package. New colours that pass are under "Seams" |
| `Shift Enter` and `Shift Space` on a focused button | Chromium gives the click `shiftKey: true`, so "add with `and`" works by keyboard already |
| Peak memory of a running program | `VmHWM` in `/proc/<pid>/status`; writing `5` to `/proc/<pid>/clear_refs` sets it back. Linux only |
| `cargo xtask npm --only linux-x64`, then `npm/smoke.mjs`, levels `version` and `start` | Both pass here with the static program; the packages come from a registry on 127.0.0.1, no name leaves the machine |
| Building the benchmarks for musl | Fails without `musl-gcc`: a crate below `criterion` has C code. With Ubuntu's `musl-tools` there is one. `release.yml` tests on that target and installs none, so its two Linux jobs would most likely fail |
| `lto = "fat"`, one codegen unit | No faster (2.6 to 3.1 s against 2.7 to 3.0 s), 13 in 100 smaller, 3 minutes instead of 1. **Not taken** |
| The seams of sa and sb | `drive.rs` and `table.rs` have no user until b, so clippy refuses them without an `allow`; `xtask` has no library, so a test reaches the driver by `#[path]`. Both as written under "Seams" now: clippy clean, the test runs |
| Licences of the 144 crates in the program, its own two included | Two are neither MIT nor Apache nor BSD: `notify` (CC0-1.0) and `xxhash-rust` (BSL-1.0). `option-ext` is MPL-2.0 |

**Not tried:** an hour of fuzzing; any existing test suite; Firefox, WebKit, Windows, macOS, arm64; a screen reader; the memory of long records in documents and in exports; anything of phases 3 and 4, which are not built. The colours were computed, not looked at.

## Global Constraints

- Product and command: `bigjson`. Crates: `bigjson-core` (a library with no network and no async code) and `bigjson` (the program). Nothing under `design/` is changed.
- The design spec is the authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`. Where this plan and the spec disagree, stop and report it. No package changes the spec, the references or their case files; what they should say stands under "Points about the spec", and the coordinator brings it to the owner. One exception: package z writes what was built into section 13 of the UI reference.
- `docs/HANDOFF.md`, "Rules of the owner", binds every session. Above all: **no release, no tag, no publish, no run on GitHub.** This plan describes the release checks. The release waits for the owner's word.
- Rust: edition 2024, toolchain 1.96.0 as pinned. `unsafe` code is forbidden by the workspace lints. The nightly toolchain is used for the fuzzer alone, always by its date.
- New: `mimalloc` 3.7.3 (package a), `rustix` as a direct dependency (package a, for decision 7 alone; it is in the lock file already) and `axe-core` 4.14.1 (package sb). No other crate and no other npm package.
- Every number that the spec fixes is a constant in `crates/bigjson-core/src/limits.rs`. Package sa puts those of part one there.
- Before every commit that touches Rust: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast`.
- Before every commit that touches `web/`, in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.
- The page is built before the program is compiled: `npm run build`, then `cargo build --release -p bigjson -p xtask`, then `npm run contract` and `npm run e2e -- --trace off --project=chromium`. In the other order the program holds an old page.
- Files under `web/src/protocol/` are generated with `cargo protocol-types`. **No package of part one changes the protocol.**
- LF line ends, English, plain words, no personal data in code, tests, corpora or documents.
- Commits: only with the identity that the brief gives; one line in the imperative with a prefix (`feat:`, `fix:`, `perf:`, `test:`, `chore:`, `docs:`); no trailer of any tool, no session link.

---

## How to read this plan

- **You are one session with one package.** Read "Global Constraints", "Beside phases 3 and 4", "Rules for every package", "Decided in the plan", "Seams" and your own section. The other sections are for your neighbours.
- **First you write your own task list**, then you work through it test-first.
- **Your work ends with a pushed branch and a report.** You open no pull request. The coordinator opens it, has it reviewed on Opus, sends findings back, and merges it with a merge commit.
- "Spec" is the design spec, "2x plan" is `docs/superpowers/plans/2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`.

**Words of this plan**

| Word | Meaning |
|---|---|
| target | A row of the table "Targets" in spec 18. The program that a fuzzer runs is a **fuzz target** |
| shipped program | The static Linux build, `x86_64-unknown-linux-musl`, which goes into the npm package |
| normal build | `target/release/bigjson` as cargo makes it here, linked against glibc |
| long record | One above 4 MiB. "Large" stays the word of the spec for one above 64 MiB |
| own memory | `RssAnon`: what the program asked for, without files that the system holds for it |
| point | Something that a merged pull request left open |
| oracle | What a fuzz target compares with, so that it finds wrong answers and not only crashes |

## Map

"Core" is `crates/bigjson-core/`, "server" is `crates/bigjson/`. Every file has one owner. A stub that s makes belongs to the package that names it.

### Part one: from the present `main`

| Package | Files it owns | Needs on `main` | Model | Branch |
|---|---|---|---|---|
| **sa** Limits and stubs | core `src/limits.rs`, `tests/limits.rs`, `Cargo.toml`; `xtask/src/main.rs`, new `xtask/src/table.rs`; `.gitignore`; `web/e2e/open.spec.ts`; stubs named below | nothing | Opus: small, and everybody waits for it | `claude/p5-sa-limits` |
| **sb** Driver and axe | new `xtask/src/drive.rs`, new `xtask/tests/drive.rs`; new `docs/measurements/README.md`; `web/package.json`, `web/package-lock.json`, new `web/e2e/axe.ts`, `web/test/shipped.test.ts` | sa | Opus: everybody measures with it | `claude/p5-sb-tools` |
| **a** The shipped program | `Cargo.toml`, `Cargo.lock`, server `Cargo.toml`, `src/main.rs`, new `tests/allocator.rs` | nothing | Opus: it changes the program of every user | `claude/p5-a-allocator` |
| **b** Measuring | `xtask/src/measure.rs`, `xtask/src/large.rs`, new `xtask/tests/measure.rs`, `xtask/src/generate.rs`, `xtask/src/generate/`, new `docs/measurements/{targets,large-file}.md` | sb, a, c1 | Opus: a wrong measurement is believed | `claude/p5-b-measure` |
| **c1** Long records in a pass | core `src/container.rs`, `src/pass.rs`, `src/pass/{chunk,state,tests}.rs`, `src/jsonl/{walk,walk_tests}.rs`, `src/doc/{chunks,saved}.rs`, `src/fields/test_support.rs`, `src/save/ordered.rs`, `src/save/ordered/work.rs`, `tests/doc_property.rs`, new `tests/long_records.rs`; server `src/files/track.rs`, `src/session/filter.rs` (one line in the tests of each) | sa, a; s1 of phase 3 | Opus: locks between threads | `claude/p5-c1-long-records` |
| **c2** The profile of long records | core `src/profile.rs`, `src/profile/{sample,fields}.rs`, `benches/profile.rs`; server `src/files/profiles.rs` | c1 | Opus: the profile must stay the same for every usual file | `claude/p5-c2-profile` |
| **d1** Bounds in the program | core `src/cond/{pattern,number,value}.rs`, `src/query/analysis/complete.rs`, `tests/queries_analysis.rs`; server `src/files/{guess,conditions}.rs`, `tests/memory.rs` | sa | Opus: a wrong bound refuses good filters | `claude/p5-d1-bounds` |
| **d2** The same bound in the demo server | `web/src/demo/{limits,query}.ts`, `web/test/{limits,demo-filter}.test.ts` | d1; j of 2y; s2 of phase 3 | Sonnet: one rule, with its cases given | `claude/p5-d2-demo` |
| **e** Documents | core `src/scan/machine.rs`, `src/doc/{stream,value,marks}.rs`, `benches/document.rs` | sa, f | Opus: every reader stands on the scanner | `claude/p5-e-documents` |
| **f** Fuzzing | new `fuzz/`, `xtask/src/fuzz.rs`, new `docs/measurements/fuzzing.md` | sa | Sonnet: the targets are written below and were run | `claude/p5-f-fuzz` |
| **g** Colours and sizes | `web/src/styles/*.css`, new `web/test/contrast.test.ts` | j of 2y | Sonnet: values and rules are given | `claude/p5-g-colours` |
| **h1** Keys | `web/src/{dataview,render,rowactions,help}.ts`, `web/test/{states,render,rowactions,help}.test.ts`, `web/e2e/keys.spec.ts` | j of 2y; s2 of phase 3 | Opus: focus crosses every panel | `claude/p5-h1-keys` |
| **h2** Screen readers | `web/src/{scroller,scrollbar,layout,completion,sessionspanel,stagespanel}.ts`, `web/{index,demo}.html`, `web/test/{scroller,scrollbar,layout,completion,sessionspanel,stagespanel}.test.ts` | g, h1 | Opus: nobody here can hear it, so the rules have to be right | `claude/p5-h2-readers` |
| **i1** Points of settings and tabs | server `src/prefs.rs`, `src/session/saved.rs`, `src/session/saved/tests.rs`, `src/server/work.rs`, `tests/{prefs,queries}.rs`; core `tests/source.rs` | pull requests 119, 120; q of 2z | Opus: ends and threads | `claude/p5-i1-server` |
| **i2** Points of the command | server `src/server/program.rs`, `src/export/command.rs`, `tests/export_command.rs` | pull request 125; q of 2z | Opus: signals | `claude/p5-i2-command` |
| **k** Points of the page | `web/src/{session,bulk,stages}.ts`, `web/src/demo/evaluate.ts`, `web/test/{session,bulk,stages-session,marks,demo-query}.test.ts` | pull request 120; j of 2y; s2 of phase 3 | Sonnet: small, each with its test | `claude/p5-k-page` |
| **l** Workflows | `.github/workflows/{ci,e2e,release}.yml`, new `.github/workflows/hardening.yml` | a, b, f | Sonnet: text that nobody may start | `claude/p5-l-workflows` |
| **j** Joining part one | new `web/e2e/accessibility.spec.ts`, new `docs/measurements/part-one.md` | all others of part one | Opus | `claude/p5-j-joining` |

Stubs that sa makes: `xtask/src/{measure,large,fuzz}.rs` (each command says "Not built yet" and ends with code 1), core `benches/{profile,document}.rs` (an empty `main`), and their two `[[bench]]` entries.

"s" in this plan means sa and sb, "c" means c1 and c2, and so on.

### Part two: when phases 3 and 4 are on `main`

Files here that part one owned have changed hands: part one is merged by then. **Phase 4 is built after phase 3**, so part two waits for the end of phase 4.

| Package | Files it owns | Needs on `main` | Model | Branch |
|---|---|---|---|---|
| **m** Speed and memory of editing, saving, checking | `xtask/src/{measure,large}.rs`, core `benches/{save,overlay}.rs` (from phase 3) and `benches/schema.rs` (from phase 4), `docs/measurements/{targets,large-file}.md`; the files of core `overlay`, `save`, `schema` that its measurements name, after asking | part one; phases 3, 4 | Opus | `claude/p5-m-edits` |
| **n** Fuzzing, second half | `fuzz/`, `xtask/src/fuzz.rs`, `docs/measurements/fuzzing.md` | part one; phases 3, 4 | Opus: a wrong oracle for an edit hides lost data | `claude/p5-n-fuzz` |
| **o** Accessibility of editing and checking | `web/src/{editing,pending,schemapanel,help}.ts` and their tests, `web/src/styles/*.css`, `web/test/contrast.test.ts`, `web/e2e/{accessibility,keys}.spec.ts` | part one; phases 3, 4 | Opus | `claude/p5-o-access` |
| **p** Points of phases 3 and 4 | what the coordinator's list names; never a file of m, n or o | part one; phases 3, 4 | Opus | `claude/p5-p-points` |
| **q** User documentation | `README.md`, new `docs/guide/`, `npm/launcher/README.md`, new `xtask/src/guide.rs`, `xtask/src/main.rs`, new `xtask/tests/guide.rs` | o, p | Sonnet: bounded, and a test runs its examples | `claude/p5-q-guide` |
| **r** Release checks | new `docs/releasing.md`, new `npm/check.mjs`, new `npm/test/check.test.mjs`, `xtask/src/npm.rs`, `xtask/src/npm/`, `xtask/tests/npm.rs`, `.github/workflows/release.yml` | m, n | Opus: it stands before what cannot be undone | `claude/p5-r-release` |
| **z** Joining | new `docs/measurements/acceptance.md`, UI reference section 13 | all others | Opus | `claude/p5-z-joining` |

```text
present main (5222624)
  |  AT ONCE
  +--> sa  limits, stubs       +--> a   shipped program
  |  WHEN sa IS THERE
  +--> sb  driver, axe (sa)    +--> d1  bounds (sa)              +--> f   fuzzing (sa)
  +--> c1  long records (sa, a, s1 of phase 3)
  +--> c2  the profile (c1)    +--> b   measuring (sb, a, c1)    +--> e   documents (f)
  |  WHEN THE CLOSING PACKAGE OF 2y IS THERE
  +--> g   colours
  +--> after s2 of phase 3:    k  page points (and 120)   d2  demo (d1)   h1  keys --> h2  readers (g, h1)
  |  WHEN 119, 120 AND q OF 2z ARE THERE
  +--> i1  settings, tabs      +--> i2  the command (125)
  |  THEN
  +--> l   workflows (a, b, f)
  +--> j   joining part one
  ·
  ·  phases 3 and 4 are merged
  |  side by side:  m   n   o   p
  |  side by side:  q (o, p)   r (m, n)
  |  last:          z
```

The browser tests of g, h, k and d2 are heavy: at most two of them on one machine, and none beside a measurement.

**Between two waves** the coordinator merges the pull requests, each after its review, and has all checks of "Global Constraints" run once on `main`. If one fails, a repair session gets the branch `claude/p5-repair-<n>`. What the fuzzer finds goes the same way: f and n report, a repair mends.

## Beside phases 3 and 4

Made from the maps of both plans as they are on `claude/plan-phase-3` (`d52f2b4`), and that of phase 4 on `main` (`edfb102`). The plan of phase 3 gets one more small round: the coordinator compares the maps once more before each start. **Part one runs beside phase 3. Phase 4 comes after phase 3**, so it finds all of part one on `main`.

**The order, decided by the coordinator:** `sa` and `a` → s1 of phase 3 → c1 → c of phase 3 and c2 → e of phase 3. In the page: s2 of phase 3 → k, d2, h1 → the packages of phase 3 that own the files. s1 and s2 of phase 3 write "seam lines" also into files of others, so they come before everybody but `sa` and `a`.

**One rule:** two packages never have the same file at the same time. The first of the row is merged, then the second starts from the `main` that has it, and keeps what the last column says. If the first is late, only the second waits. A test file goes with its module, also where the row does not name it.

| File | First | Then | What the second keeps |
|---|---|---|---|
| core `src/limits.rs`, `tests/limits.rs`, `Cargo.toml` | sa | s1 of phase 3, s2 and a of phase 4 | the constants and `[[bench]]` entries of sa |
| root `Cargo.toml`, `Cargo.lock` | a | s1 of phase 3 (`fs4`), a of phase 4 | `mimalloc`, `rustix`; the lock file is made by `cargo`, never merged by hand |
| core `src/pass.rs`, `src/pass/` | s1 of phase 3 (seam lines) | c1, then c of phase 3, s2 of phase 4 | c1 keeps the seam lines; the others the room for long records: every new walk has all three fields of `Walk` |
| core `src/save/ordered.rs`, `src/save/ordered/work.rs` | s1 of phase 3 (seam lines) | c1, then e of phase 3 | the same |
| core `src/profile.rs`, `src/profile/` | s1 of phase 3 (seam lines) | c2, then e of phase 3, b of phase 4 | c2 keeps the seam lines; the others `profile_within`, the limit of values, `whole` and `partly` when it was reached |
| server `src/files/track.rs` | s1 of phase 3, which owns it | c1 | c1 adds one field in one test |
| server `src/session/filter.rs` | s1 of phase 3 (seam lines) | c1, then f2 of phase 3, c of phase 4 | the field in one test |
| server `src/files/profiles.rs` | s1 of phase 3 (seam lines) | c2, then p of phase 3, c of phase 4 | the call of `profile_within` |
| core `src/save/target.rs`, server `src/folders.rs` | pull request 125 | d of phase 3 | i2 does not touch them any more: 125 has closed that point |
| server `src/files/{guess,conditions}.rs` | d1 | c of phase 4 | the bounds, and that old filters of a tab count |
| server `src/session/saved.rs`, `src/session/saved/` | i1 | q of phase 3, s2 of phase 4 | the length check. Phase 3 names it too: who comes second finds the test there |
| server `src/server/work.rs` | i1 | g1 of phase 3 | the place that the analysis has for itself |
| server `src/server/program.rs` | i2 | q of phase 3 | an ignored `SIGHUP` stays ignored for the command |
| server `src/export/command.rs`, `tests/{export_command,queries}.rs` | pull request 125 | i2 and i1, then p of phase 3 | the tests |
| `web/src/{help,layout}.ts`, `web/index.html`, `web/demo.html`, their tests | **s2 of phase 3** | h1, h2; then s3 of phase 4 | s2 of phase 3 writes its elements and keys first; h1 and h2 build on them |
| `web/src/{dataview,render,rowactions}.ts`, their tests | s2 of phase 3 (seam lines in `render.ts` and `rowactions.test.ts`) | h1, then h of phase 3, f2 of phase 4 | the keys; editing gets the announcements for nothing |
| `web/src/scroller.ts` | h2 | h of phase 3 | what is said about the current line |
| `web/src/sessionspanel.ts` | h2 | i of phase 3 | the roles |
| `web/e2e/keys.spec.ts` | s2 of phase 3 (seam lines) | h1, then j of phase 3 | the list of keys |
| `web/src/{session,stages}.ts`, `web/test/session.test.ts` | s2 of phase 3 (seam lines) | k, then w of phase 3, s3 of phase 4 | the count of writes to the bar |
| `web/src/bulk.ts`, `web/test/bulk.test.ts` | k | k of phase 3, f2 of phase 4 | the tests |
| `web/src/demo/{limits,query}.ts` | s2 of phase 3 (seam lines in `limits.ts`) | d2, then v of phase 3, s3 of phase 4 | the bound |
| `web/src/demo/evaluate.ts` | k | v of phase 3 | |
| `web/test/limits.test.ts` | s2 of phase 3, which owns it | d2, then s3 of phase 4 | the line for the bound |
| `web/src/styles/data.css` | g | f2 of phase 4 | the tokens; `contrast.test.ts` holds its new rules too. The new style sheets of phase 3 meet that test when they are merged |
| `xtask/`, `fuzz/`, `.github/`, `web/package.json`, core `src/{scan,cond,query,fields}`, `src/jsonl/walk.rs`, `src/doc/{chunks,stream,value,marks,saved}.rs` | part one | nobody | |

So phase 3 waits for `sa` and `a` alone at its start; then c of phase 3 for c1, e of phase 3 for c2, w for k, v for d2, h and i of phase 3 for h1 and h2. These six are small on purpose, and start as soon as s1 or s2 of phase 3 is merged. i1, i2, g, h1, k and d2 wait themselves for what is still open in 2y and 2z; if the owner in phase 3 has come to a file before one of them could start, the row turns round, and the package here starts from the `main` that has the change of phase 3.

**What phase 3 should take from here**, because it changes the same places anyway: a code of its own for "the session cannot be saved" (today the page knows it by the words " cannot be saved: " in a `busy`), since phase 3 adds a further reason to that answer; and the guard for dropped copies (point 14 below), since a save into a copy that another bigjson deletes loses work.

## Rules for every package

"Rules for every package" of the 2x plan hold as they stand (start, task list first, commits, tests that decide by state and can fail, threads, locks, report, "You must not"), with these changes and additions. The additions are what the reviews of phases 2x to 2z taught.

- The task list is `docs/superpowers/plans/2026-12-26-bigjson-phase-5-<letter>-<word>.md`; the first commit is `docs: add the task list of package <letter>`.
- **Every limit of memory, size or time has a test that fails without it.** Take the limit out by hand, see the test fail, put it back, say so in the report. A limit of memory is tested by what is counted or held at a gate, not by the resident memory of a test process; the resident memory is what `cargo xtask large` looks at.
- **Every guard has a test.** At the end take each `if` that you added out, one after the other, and name in the report those that no test notices.
- **Nothing is decided by time where state can decide.** A test never sleeps and then judges. It fails, and never hangs: every wait has a limit and says what it waited for.
- **A speed change never changes an output.** The cases of conditions and queries, `tests/queries/generated.json`, the fixtures and the TypeScript types stay byte for byte. If one of these files changes in your branch, stop.
- **Measurements** name the machine, the build (shipped or normal), the commit, the size of the file and whether it was in memory. At least three runs, all of them in the report, not only the middle one. **One heavy job at a time**: no test suite, no build and no fuzzer beside a measurement. Before and after are measured on the same machine in turns (old, new, old, new).
- A speed is never a test in `cargo test` or `npm test`.
- **Reviewers and checks have build folders of their own** (`CARGO_TARGET_DIR`); two checkouts of this workspace otherwise share artifact names.
- **End-to-end tests need `BIGJSON_CHROMIUM=/opt/pw-browsers/chromium`** in the cloud sessions, where Playwright's own browser is not installed.
- **A session pushes once**, after the full local checks on Linux with Chromium. No package may count on a run on GitHub.
- A package that finds a fault in a file that it does not own reports it, with a test that shows it when that is cheap. It does not mend it.
- **Texts for the user** follow "The texts from now on" in the [plan of the language packages](2026-12-26-bigjson-language-packages.md#the-texts-from-now-on): the page "Before l1" until l1 is on `main`, the page "After l1" from then on.
- Large files go below `target/` or into the scratch folder of the session, and are deleted at the end. 10 GB need 25 GB of free disk with everything that is made of them; look before you begin.

Every package has the same first and last steps:

- [ ] Write the task list, with an answer to each point under "Decisions left to the package", and commit it.
- [ ] For each task: the tests, see them fail, the code, see them pass, the commit.
- [ ] Run all checks, push once, report.

## Decided in the plan

**Measuring**

1. **What is measured is the shipped program.** On Linux every number that goes into `docs/measurements/` is taken with the musl build; the normal build is measured beside it in one row. Reason: fault 1 stayed hidden because all phases measured the other one.
2. **`cargo xtask measure` measures the targets through the protocol**, as a page would. The benchmarks in `benches/` stay: they say why a number moved; `measure` says what a user gets.
3. **`cargo xtask large` is the large-file job.** It makes a file of 10 GB, does what a user does with it, and fails when an answer is wrong or a memory limit is passed. It fails on times only beyond ten times the target: a shared machine must not make it red. About 5 minutes and 25 GB of disk.
4. **Memory is judged by its peak.** `VmHWM`, set back before each step. It has about 10 MB of the program file in it, which do not matter below 300. Own memory is written beside it. On macOS and Windows the job runs without this check and says so.
5. **Results are files in the repository**, `docs/measurements/`: one table for each run that counts, with date, commit, machine. So "written down" of acceptance point 1 is met by a file and not by a report that is lost.
6. **100 GB are measured by hand**, with the recipe in `docs/measurements/README.md` (an XFS image with cloned blocks needs root and 14 GB). It was done for this plan. m does it again at the end.

**Speed and memory**

7. **`mimalloc` in static Linux builds only.** It mends fault 1 and not fault 5, which is one line of ours (c1). On macOS, Windows and glibc the system's allocator stays: nothing there was shown to be slow. It is C code of about 2 MB that is compiled in; the workspace's ban on `unsafe` is about our own code and stays. Building for musl then needs `musl-gcc` (`musl-tools`), which `release.yml` needs anyway. The other way, a condition that allocates nothing, is a rebuild of the evaluator for one platform; it may come later and would speed up all of them. **Answered by the owner on 2026-12-26:** the feature `no_thp` of `mimalloc` turns huge pages off for the whole process, and a browser that bigjson starts would inherit that. So the flag is taken away around the start of the browser, with `rustix::thread::disable_transparent_huge_pages`. `rustix` may be a direct dependency for that. Package a builds it.
8. **No link-time optimisation.** It was tried and gains nothing but size, and the package is at half of its limit.
9. **At most 4 long records in memory at one time** for all filters **and the profile** together, and 4 for each export, whatever the number of cores. Long means above 4 MiB, the size of a chunk: a thread that has a shorter one holds no more than it holds anyway. The rule for one above 16 MiB (one at a time) stays, inside of it, and holds for the profile too: today a filter and a profile can each have one of 64 MiB. With 3 threads the number 4 alone changes nothing; the shared rule does. Worst case then: one record of 64 MiB, three buffers of 32, and what the program holds anyway, about 230 MB. The price: a filter waits while the profile has a large record in its hands. The profile gives its place back after each record, and with decision 10 it needs one for a moment.
10. **A profile looks at the first 100,000 values of a record.** The rest of that record is checked for validity and nothing more. If that happened, the profile is not `whole`, and it is `partly`, because a field can be missing. With at most 200 places this bounds a profile to about 5 s of one core. A usual record has 10 to 100 values, so nearly no file is touched.
11. **A pattern in a condition has at most 8 KiB, unless it is made of plain characters and `|` alone.** Plain is every character but `\ [ ( ) . * + ? { ^ $`, and a `\` in front of a punctuation character but `<` and `>` with that character: `a\.b` is plain, `\d` is not, and `\<` is not, because it is the beginning of a word. **A plain pattern has at most 256 KiB:** 20,000 words of 8 letters fit (180 KB, 0.07 s), and the memory for reading one stays about 100 MB in the worst case; one of 1 MiB took 157 MB in a trial with words of 8 letters and up to 382 MB in the reviewer's. The number stands in `cond/pattern.rs` beside `COMPILED_MAX_BYTES`, since `limits.rs` has another owner then. The others are refused with the message that is there already, "This regular expression is too large". So a list of thousands of words goes on working, and what takes a gigabyte does not. Question 2, answered.
12. **Documents are to be indexed at 0.6 GB/s** on the machine above, from 0.43. 1 GB/s on one core would need instructions that safe, stable Rust does not have. Section 18 does not tell the two kinds of file apart: see "Points about the spec", 2.
13. Where a target is met by far (windows, jumps, sessions, field indexes), **nothing is made faster.**

**Fuzzing**

14. **`cargo-fuzz` with `nightly-2026-12-26`**, without sanitizer. The toolchain is named by its date, so that two sessions run the same. Without sanitizer it is three times as fast, and there is no `unsafe` code of ours to look at. `regex`, `memchr` and `mimalloc` have their own fuzzing.
15. **Five fuzz targets in part one:** `scan`, `document`, `conditions` (with chains of stages), `queries`, `query_run`. The spec names the scanner and the conditions parser; the owner's later languages are read from the same input field, so they belong here too. Each has an oracle.
16. **"1 hour per target without a crash"** is `cargo xtask fuzz --minutes 60`: one process for each target, three at a time on 4 cores, so 5 targets take 2 hours and the build, and 9 take 3 hours. A background command of a session ends after 2 hours at most, so the run is started apart from the session: `setsid nohup cargo xtask fuzz --minutes 60 > target/fuzz.log 2>&1 &`, and the log is looked at now and then. If the session cannot live that long, runs with `--only` on **one** commit are put together: `--write` replaces the row of a target and keeps the others when the commit is the same, and begins a new table when it is not. It counts when it is one run without a break on the commit that the table names, with no crash, no input above 10 s and no memory above 2 GB. An input above 10 s is run again in the normal build: if that takes under 10 s, the limit is raised for that target with a sentence why; if the record reaches the limit of steps and `cancel` ends it within 1 s, it is point 21, which is accepted: it goes into `fuzz/slow/` with its time, and the run goes on; everything else is a find. A find ends the run; after the mend the hour starts again. The inputs that found something are kept in `fuzz/regressions/<target>/` and run by `cargo test` forever. The corpus is not kept in the repository: 90 MB after a minute, and it grows again from the seeds.

**Accessibility**

17. **The preview's colours change** where they fail; hue and order of brightness stay. Three text colours change in the dark theme and eleven in the light one, and the thumb in both (table under "Seams"). The approved preview in `design/` is not touched.
18. **Text needs 4.5 on every plain background and on the row that was found.** On the background of a chosen row in a dialog (`--accent-soft` on a raised or floating surface) faint text would have to be as bright as muted text: there it *is* muted, by rule and not by a new colour. Marked text takes the colour `--text`: on the dark theme's marks, punctuation has 1.8 today.
19. **Rows that wait are not made transparent.** Today a refused filter dims the old rows to 60 in 100; string values then have 2.6 in the light theme. They become one colour, `--text-muted`, without syntax colours: plainly different, and readable. The old preview in the export dialog, dimmed to 55 in 100 today, gets the same. The rule for the rows stands twice, in `data.css` and `filter.css`: one of them goes. Rows for less than a moment (`waiting`, 35 in 100) stay as they are: they are placeholders that the next frame replaces.
20. **Edges of fields and the thumb of the scrollbar get 3 : 1** (WCAG 1.4.11, also AA). Buttons do not: their label tells them.
21. **Small targets.** The buttons `1 2 3 All` for the depth are too small (WCAG 2.5.8 asks for 24 pixels, or room around them). They get 24 pixels; so do the parts of the folder path in the Open dialog. WCAG 2.2 is not named by the spec, but the change costs nothing.
22. **Structure:** a heading of level 1 (hidden, `bigjson`), a `main` on the empty page too, `role="listbox"` in the `Sessions` dialog without the buttons that it may not hold.
23. **The gaps of UI reference section 13**, one by one:

    | Not reachable by keyboard | Closed by |
    |---|---|
    | Picking a value in a closed record | `.` and `,` go to the next and the previous value of the current closed record; the actions of the row then are about it, as after a click |
    | `Unfold a record fully` | `Shift →`, and `Unfold fully` in the row's menu |
    | `Show more` on a long text | `→` on that line, as on every other line that has more |
    | `Reopen as JSONL` in the error row | in the file's menu since phase 1; `→` on the row does it too |
    | Fold arrows, `[…]`, `{…}` | `→ ←`, since the preview |
    | The scrollbar | `PgUp PgDn Home End` and `G` with a percentage reach every place. It gets `aria-hidden`, so that no reader stops at a thing without a name |
    | Dropping a file | `Open…` with the path |
    | Shift-click to add with `and` | `Shift Enter`, which works; it is written into the shortcuts dialog, and a test holds it |
    | A star that loses the focus | the focus stays on the same row of the history |
    | The current line is not told to a reader | 24 |

24. **The current line is said, not marked as a selection.** A hidden element with `role="status"` gets one short sentence when a key has moved the line: `Record 41, level: "error"`, `Record 41, folded, 14 keys`. Held keys say only the last one. The row gets `aria-current`. The other way, a `tree` of rows that are drawn and taken away while one scrolls, promises a reader positions and sizes that are not known; nobody here can test it with one.
25. **No screen reader runs in the sessions.** The tests show that the names, roles and sentences are there. Whether they are good to hear is a check of the owner, before 1.0: "Acceptance" has the steps. Question 10, answered.

**Release and documents**

26. **CI stays off.** `hardening.yml` has only `workflow_dispatch`: a workflow with a schedule or a push trigger would start by itself as soon as it is on `main`, whatever is switched off beside it.
27. **The guide is Markdown in `docs/guide/`**, linked from the README, no site. A test takes every `sh` example out of it and runs it against the program, and compares the options with `--help`, so it cannot grow old unseen.
28. **The default port becomes 4191, up to 4290.** 4190 is on the list of ports that the Fetch standard tells browsers to refuse; Firefox and Safari do. 4191 to 4290 are not on it. The owner said yes on 2026-12-26 (question 2a). sa builds it: two constants, and `the default link opens` in `web/e2e/open.spec.ts` loses its `test.skip`.
29. **Version 1.0.0 is not set by any package.** `docs/releasing.md` says where it stands and in which order things happen; the owner says when.

### The points left open by phases 2x to 2z

Read from all pull requests from 51 to 120 and checked against `main` where that was cheap. "Closed" ones are not listed. **Each package first looks whether its points still stand**: 119, 120, package j of 2y and package q of 2z were not merged when this was written.

| # | Point | From | Goes to |
|---|---|---|---|
| 1 | Memory guess of filters: long paths of positions 5 times too low, `/-1(-\d){30}x/` 10 to 20 times; five rules without a test | hand-off | d1 |
| 2 | A tab that never closes old views can hold three times the 1 GiB for filters | hand-off | d1 |
| 3 | A long pattern takes 1.7 GB before it is refused | hand-off, 100 | d1 |
| 4 | Writing a calculated fraction allocates several texts: up to 1 s for a million rows | notes of 2y | d1 |
| 5 | The program offers completions behind a value (`r.a !`) and behind `r.[`, where nothing fits | 104 | d1 |
| 6 | A panic inside a container's own answers is not caught in the pass | hand-off | c1 |
| 7 | No length check for the `query` of a place in `session.save`: `keep_view` does not call `check_query_length` | 102, 116, 124 | i1 |
| 8 | No test for a refused use in a full session history, and none that a change of a session's history is written before the program ends | 102 | i1 |
| 9 | An entry of 45 MiB, starred by hand in the settings file, blocks the settings | 102 | i1 |
| 10 | While the largest queries are compiled, the analysis of another tab waits up to 4.8 s | 119 | i1 |
| 11 | `bigjson export`: `$line` before the index is there has no test; `nohup` does not keep it alive | 118 | i2. The sentence after a signal, the link to a deleted file and the copy of a killed export are closed by 125 |
| 12 | A killed `bigjson export -` leaves its copy until the next start | 118 | closed by 125 |
| 13 | A crash during a long copy leaves an empty named session | 67 | dropped: nothing is lost, the user can delete it, and Windows does not rename a folder with an open lock |
| 14 | "Clear the copies" also deletes dropped copies that another running bigjson has open | notes of wave 4 | phase 3, else p: it matters once a copy can be edited and saved |
| 15 | A code of its own for "the session cannot be saved" | hand-off | phase 3, else p |
| 16 | A history entry sent during a switch can land in the other history | 67 | dropped: it needs a field in the protocol for one filter text in the wrong list |
| 17 | After Rebuild, the filter on the screen is not counted again when its index is ready | 72 | dropped, question 6, answered: the count is right, and the next one is fast |
| 18 | A file that changes and has its old bytes and time back within one build of an index | 70 | dropped: accepted by the coordinator; the limit stands in spec 20 |
| 19 | `startswith` is slower with an index than without, when the file is in memory | 65 | dropped: with the file on the disk it reads a tenth |
| 20 | Filters without an index are 2 to 3 in 100 slower than before phase 2x | 70 | dropped: accepted; 420 MB/s against a goal of 300 |
| 21 | One hostile record can take a query up to 93 s below its limit of steps | 107 | dropped, question 7, answered: `Cancel` works within 0.9 s; a change moves the numbers of the reference |
| 22 | Reading `[i]`, `.name`, `length` costs one step for each eight children, which reference 14.1 does not say | 107 | "Points about the spec" |
| 23 | The demo server counts the steps of a query otherwise than the program | 107 | dropped: it is not shipped, and only queries at the limit show it |
| 24 | `is(x, "url")` in the demo is quadratic | hand-off, 104 | k |
| 25 | "Show in context" tells typed from untouched text by comparing texts | 110, 124 | k |
| 26 | Guards without a test: `#leaveGone`, the setter's `bar.filled.text === draft`; three parts of the refusal code of the export dialog | 110, 111 | k |
| 27 | The note "This query needs whole records and is slower" goes away after a preview that follows a refusal | 111 | k |
| 28 | The note about a changed file can come once more in a second tab | 72 | k |
| 29 | Tests that fail by time under load: `row elements are kept for a while`, `many texts to mark are spread over turns` | 67, 110 | h2 (`scroller.test.ts`), k (`marks.test.ts`) |
| 30 | A tab that has not heard of an edit can make "the rest" of the old filter | 114 | dropped: the stage shows its filter, and both are what somebody asked for |
| 31 | Setting 262,100 characters into the query field blocks Chromium for 7 s | 101 | dropped: the largest query that the program writes has 1,000 fields; nobody types more |
| 32 | The drawer of the indexes closes on a session switch, and the focus falls to the page | notes of wave 3 | h1 |
| 33 | The comments on `failed` in the protocol are no longer exact | 119 | p: phase 3 generates the file anew anyway |
| 34 | 50 stages on 10 GB, killed and opened again, was never run | 115 | b, as a step of `large` |
| 35 | Counts of copies and indexes in the questions before deleting | 62 | dropped: the sizes are there, and the protocol would grow for a number |
| 36 | Goals missed in one of two runs: a field index in 1.5 passes, `level != "info"` in 20 ms for 1 GiB | 65 | closed by the measurement above: 0.8 to 1.0 passes, 16 ms for each GB |
| 37 | Never run: Windows, macOS (Rust tests), Firefox and WebKit since stages, a screen reader | all | "Acceptance": the owner |
| 38 | Kept results hold their compiled condition, which the 256 MB for them do not count | 45 | d1: see first whether `files/conditions.rs` counts them among the 1 GiB by now |
| 39 | A `cancel` that comes after the file of an export has its name is answered `cancelled`, but the file stays | 45 | p: phase 3 rewrites the writer and the server's side of exports. The answer should then be that of an export that is done |
| 40 | `files_that_are_closed_together_are_told_together` does not guard its claim | 48 | p |
| 41 | Leaving without a session does nothing | 67 | closed: spec 12 says so since pull request 73 |
| 42 | The first look at a heavy pattern of a query cannot be cancelled | 100 | dropped: at most 8 KiB, 0.5 s; it runs on a thread of its own, and a newer text replaces it |
| 43 | Five guards of `session/stages.rs` without a test; a change to a list that the index has not reached is refused | 106 | closed by 115: five tests, and the page keeps the place and opens it later |
| 44 | Three lines without a test, a narrow case after "Start from the fields" | 108 | closed by 111 |
| 45 | The demo takes a bar with only U+0085 as blank | 112 | closed by 115 |
| 46 | 17 of 43 guards taken out by hand are noticed by no test | 115 | 120 adds tests; j takes the 43 out once more and gives what is left to a repair |
| 47 | The demo refuses a table without a query for a document whose top is a small object or a long list | 116 | the closing package of 2y (124) |
| 48 | After Ctrl+C during the last write, `bigjson export` stays for about 1.1 s for 2 GiB | 118 | dropped: the system finishes its write; the sentence is there in time and the file is gone |
| 49 | With `--overwrite`, a link that is swapped in between the look and the write is itself replaced | 118 | dropped: what it leads to is not touched, and no system call that Rust offers here closes the gap |
| 50 | `failed` was not told without a query | 118 | closed by 119 |
| 51 | Two questions on `bigjson export`, one on the guard of CSV | 118, hand-off | answered: "Questions for the owner", 11 to 13. 11 and 13 still need a package |
| 52 | `unique` in a filter or a query takes 787 to 870 MB for 3,900,000 different numbers, on several threads at once | review of phase 4 | d1 |
| 53 | A text of 16 KiB looked for in itself again and again (`v.t.includes(v.t)`, `replaceAll`) costs few steps, and one record did not end within 10 s | 124 | answered: "Questions for the owner", 7. The charges of reference 14.1 stay, and a charge for this is not built |
| 54 | 8 of 20 guards of pull request 119 without a test: the answer of a preview when its time is up against its limit; the first and the last part in `has_grown` with a file shorter than 64 KiB; lines only in `is_as_it_was_read`; the end of a chunk and the second page in `untested_items`; `record.start < end` | 119 | i1, through the requests and `tests/source.rs`. What cannot be reached from outside goes to p, because phase 3 owns those files |
| 55 | In lines, a large record is still read to the end of its line to find it: 1.4 s at 10 MB/s for 70 MiB | 119 | dropped: only an index knows the end without reading, and a preview keeps its 2 seconds |
| 56 | The limit of 256 KiB for `missing` is not in spec 20 | 124 | "Points about the spec", 14 |

## Seams

### Limits (`limits.rs`, by sa)

```rust
/// Longest regular expression in a condition, between its slashes, unless it is made of
/// plain characters and `|` alone. As in a query. The limit for the compiled one does not
/// bound what is built before it (Conditions reference, section 14.6).
pub const CONDITION_PATTERN_MAX_BYTES: u64 = QUERY_PATTERN_MAX_BYTES;

/// A record above this size is long: the filters hold only [`LONG_RECORDS_AT_ONCE`] of them
/// at one time, and so does an export, whatever the number of threads (spec section 8, "Testing one record").
pub const LONG_RECORD_ABOVE_BYTES: u64 = CHUNK_BYTES;

/// See [`LONG_RECORD_ABOVE_BYTES`]. All large ones ([`TESTED_ALONE_ABOVE_BYTES`]) are
/// long too, so there is one of those and up to three others.
pub const LONG_RECORDS_AT_ONCE: usize = 4;

/// Values of one record that a profile looks at (spec section 8, "Field profile and
/// suggestions").
pub const SAMPLE_RECORD_MAX_VALUES: u64 = 100_000;

// changed, with their comments
pub const FIRST_PORT: u16 = 4191;
pub const LAST_PORT: u16 = 4290;
```

`web/src/demo/limits.ts` gets `CONDITION_PATTERN_MAX_BYTES` from d2.

### Commands of `xtask` (registered by sa, bodies by b and f)

```rust
/// Measure the targets of the design spec, section 18.
Measure(measure::Args),
/// Work through a file of 10 GB and check answers and memory.
Large(large::Args),
/// Run the fuzz targets, each for some minutes.
Fuzz(fuzz::Args),
```

```text
cargo xtask measure [--program <PATH>] [--size <SIZE>] [--only <WORD>] [--runs <N>] [--write <FILE.md>]
cargo xtask large   [--program <PATH>] [--size <SIZE>] [--folder <DIR>] [--keep] [--write <FILE.md>]
cargo xtask fuzz    [--minutes <N>] [--only <TARGET>] [--jobs <N>] [--write <FILE.md>]
```

Without `--program` it is the shipped program, `target/x86_64-unknown-linux-musl/release/bigjson`; if that is not there, the command says how it is built and ends with code 1. It never takes the normal build in silence. `--size` is 10GB. Exit code 0: all checks passed; 1: one did not, or the command could not run. A target that is missed does not make `measure` fail: it is written down.

### Driving the program (`xtask/src/drive.rs`, by sb; used by b and m)

The model is `crates/bigjson/tests/support/{http,tab}.rs`: a WebSocket client of the standard library alone. It is written anew and not taken in from there, because a test helper that panics is no tool.

```rust
//! Starts the program with folders of its own and speaks the protocol with it.
#![allow(dead_code, reason = "used by measure and large")] // b takes it out

/// A running program and one connection. Dropped, it is killed.
pub struct Driven { /* … */ }

/// What went wrong, in a sentence.
#[derive(Debug)]
pub struct Failed(pub String);

impl Driven {
    /// `args` stand behind `--no-open --port 0`. `data` becomes `BIGJSON_DATA_DIR`.
    /// Opens the link, takes the cookie, connects and says `hello`: the server sends
    /// no event before that.
    pub fn start(program: &Path, args: &[&OsStr], data: &Path) -> Result<Self, Failed>;
    /// The answer to a request. An `error` with this `re` is `Err`.
    pub fn ask(&mut self, op: &str, fields: Value) -> Result<Value, Failed>;
    /// Sends and does not wait: for `cancel`, and for windows while a count runs.
    pub fn send(&mut self, op: &str, fields: Value) -> Result<u64, Failed>;
    /// The first message after `mark` that fits, one that has come or one to come.
    /// `Err` names `what` when `patience` is over.
    pub fn after(&mut self, mark: usize, what: &str, patience: Duration,
        fits: impl Fn(&Value) -> bool) -> Result<Value, Failed>;
    /// How many messages have come so far, for `after`.
    pub fn mark(&self) -> usize;
    /// When this message came, from the start of the program.
    pub fn came(&self, message: &Value) -> Duration;
    /// `None` on systems that do not tell.
    pub fn memory(&self) -> Option<Memory>;
    /// The peak begins anew. Does nothing where it cannot.
    pub fn forget_peak(&self);
    /// Asks it to end, and waits for that.
    pub fn stop(self) -> Result<ExitStatus, Failed>;
    /// Ends it at once, as a crash does.
    pub fn kill(self);
}

/// In bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Memory {
    /// `VmHWM`: the highest resident memory since the last `forget_peak`.
    pub peak: u64,
    /// `RssAnon`: what it holds now, without files.
    pub own: u64,
}

/// Takes a file out of the memory of the system. `false` where that cannot be asked.
pub fn drop_from_memory(path: &Path) -> bool;   // `dd … oflag=nocache`, as in `web/e2e/program.ts`
```

### Tables (`xtask/src/table.rs`, by sa; used by b, f, m, n)

```rust
#![allow(dead_code, reason = "used by measure, large and fuzz")] // f takes it out

/// A line of a table of `docs/measurements/`.
pub struct Row {
    pub what: String,
    /// As the spec writes it, such as `under 100 ms`. Empty for a line without one.
    pub goal: String,
    /// Every run, in the order in which it was made.
    pub runs: Vec<f64>,
    pub unit: &'static str,
    /// `None`: there is no goal.
    pub met: Option<bool>,
}

/// The machine, the commit, the build and the day, then the rows. The commit has `+` behind
/// it when files are changed. It names no user, no host and no path.
pub fn table(title: &str, program: &Path, rows: &[Row]) -> String;

/// The lines above every table: the title, the machine, the commit, the build and the day.
/// `None`: the numbers are not those of a built program. f writes its own columns below.
pub fn head(title: &str, program: Option<&Path>) -> String;
```

A line shows the middle run, the best, the worst and their number. The machine is `lscpu`'s model name, the number of cores, the memory, the system.

### Long records (`container.rs` and `pass.rs`, by c1; the profile by c2)

```rust
/// Room for long records (spec section 8, "Testing one record"). The passes have one, which
/// the profile shares, and each export has one. It counts records and not bytes, because the length of a line is
/// not known while it is read.
#[derive(Debug, Default)]
pub struct LongRecords { /* a counter and a Condvar */ }

pub struct Walk<'a> {
    pub cancel: &'a Cancel,
    pub alone: &'a Mutex<()>,
    /// Held while a record above
    /// [`LONG_RECORD_ABOVE_BYTES`](crate::limits::LONG_RECORD_ABOVE_BYTES) is in memory.
    pub long: &'a LongRecords,
}

/// A place among the long records. Dropped, it is given back.
pub(crate) struct LongHeld<'a> { /* a borrow of the room */ }

impl<'a> Walk<'a> {
    /// Waits for a place among the long records. The signal is asked meanwhile.
    pub(crate) fn hold_long(&self) -> Result<LongHeld<'a>, Error>;
    pub(crate) fn hold_alone(&self) -> Result<MutexGuard<'a, ()>, Error>; // as it is
}

// pass.rs
impl Passes {
    /// What a walk outside of a pass has to hold, so that it shares the room of the filters:
    /// for the profile.
    pub fn walk<'a>(&'a self, cancel: &'a Cancel) -> Walk<'a>;
}

// profile.rs, by c2, beside `profile`, which stays for callers without passes
/// As [`profile`]. Holds what a walk holds while it has the text of a long record.
pub fn profile_within(container: &dyn Container, how: Walk<'_>) -> Result<Profile, Error>;
```

**The order is fixed: first `hold_long`, then `hold_alone`, and whoever has `alone` waits for nothing more.** So the one with `alone` always ends, and no two wait for each other. A thread has at most one place. Both are given back after the text is dropped. The profile takes its place before it reads a record whose size it knows, and gives it back before it asks for the next one. **An export has a room of its own**, as it has an `alone` of its own today (`save/ordered.rs`): a thread of an export can wait for a download that has stopped, and it must not keep a filter from going on. So filters, a profile and one export together hold at most 8. The four callers: `jsonl/walk.rs`, `doc/chunks.rs`, `pass/chunk.rs`, `save/ordered/work.rs`.

### Fuzz targets (`fuzz/`, by f)

**`query_run` writes with `Outputs::make`**, which ends at the 64 MiB of a record. A target that takes the outputs from `Query::run` and writes them itself never ends on `reduce((a, x) => [a, a], 0)` of the case file.

`fuzz/Cargo.toml` has a `[workspace]` of its own, so neither the lints nor the lock file of the repository change: the macro of `libfuzzer-sys` writes `unsafe` code, which the workspace forbids. `Cargo.lock` of `fuzz/` is checked in. `.gitignore` (sa): `/fuzz/target/`, `/fuzz/corpus/`, `/fuzz/artifacts/`.

```toml
[dependencies]
bigjson-core = { path = "../crates/bigjson-core" }
libfuzzer-sys = "0.4.13"
serde_json = { version = "1.0.157", features = ["arbitrary_precision"] }
```

Each target calls one function of `fuzz/src/lib.rs`, `pub fn <target>(data: &[u8])`, which panics when the oracle does not hold. A normal test, `fuzz/tests/regressions.rs`, calls the same functions on `fuzz/regressions/`. What they check:

| Target | Input | Oracle |
|---|---|---|
| `scan` | bytes | `validate` and `serde_json` agree, but for its four stricter messages: `number out of range`, `lone leading surrogate`, `unexpected end of hex escape`, `recursion limit`. `Picker::pick` has the same error as `validate`. Every child of a valid value is valid, and its key decodes. `one_line` of a valid text without its cut is valid JSON |
| `document` | bytes | a container over them is indexed; all its records, asked 7 at a time, are as many as `progress().records`, forwards and backwards; each can be drawn; a valid list has as many as `serde_json` finds and no `syntax_error` |
| `conditions` | text; links of a chain are split at byte 0, a leading `!` is a rest | the error of `analyze` is that of `compile`; `cannot_match` never holds for a match; a chain equals its links one by one, and equals `joined_text`, on eight fixed records: valid, broken, empty, not UTF-8, too large |
| `queries` | text | `analyze` has an error exactly when `compile` has one. **Not for a text that `is_all`**: an empty text and `$` have no error in the analysis and are refused by `compile` |
| `query_run` | query, byte 0, record | nothing panics; each output is valid JSON; twice the same bytes; a query that ends in `.map(r => r)` more has the same outputs |

`scan`, `document`, `queries` and the first two sentences of `conditions` and `query_run` were run for this plan as written here; chains, "backwards" and the last two sentences of `query_run` were not. Whoever finds that an oracle is wrong changes the oracle with a sentence that says why, and names it in the report.

The options are the same for all: `-max_total_time=<s> -max_len=4096 -timeout=10 -rss_limit_mb=2048 -print_final_stats=1`. Every thread that runs a target has the 8 MiB stack of the main thread, which is more than `cond::STACK_BYTES`.

### Colours (`tokens.css`, by g)

Only these change. The number is the lowest contrast on `--bg`, `--bg-raised`, `--bg-float`, `--bg-hover`, `--bg-active`, `--bg-input` and on `--accent-soft` over `--bg`.

| Token | Dark, before → after | Light, before → after |
|---|---|---|
| `--text-faint` | `#76808f` 3.6 → `#8791a0` 4.5 | `#68707e` 3.9 → `#5e6674` 4.6 |
| `--syn-null` | stays, 4.7 | `#68707e` 3.9 → `#5e6674` 4.6 |
| `--syn-punct` | `#6f7887` 3.2 → `#8891a0` 4.5 | `#737c89` 3.3 → `#5e6774` 4.5 |
| `--syn-bool` | stays | `#c2410c` 4.1 → `#b93803` 4.6 |
| `--accent`, `--focus` | stay | `#087a4e` 4.3 → `#037549` 4.6 |
| `--danger`, `--deleted` | `--deleted` `#f85149` 4.3 → `#fd564e` 4.6; `--danger` stays | `#cf222e` 4.2 → `#c81b27` 4.6 |
| `--warn`, `--modified` | stay | `#9a6700` 3.9 → `#8e5b00` 4.6 |
| `--added` | stays | `#1a7f37` 4.0 → `#11762e` 4.5 |
| `--scroll-thumb` | alpha 0.32 → 0.57 | alpha 0.3 → 0.71 |
| `--scroll-thumb-hover` | alpha 0.5 → 0.75 | alpha 0.5 → 0.85 |
| `--border-field` **new** | `#626a78`, 3.1 on `--bg`, `--bg-raised`, `--bg-float` | `#888e97`, 3.1 |

The thumb is measured on `--bg` (the records), `--bg-raised` (it is also the `scrollbar-color` of the lists in the sidebar and of the tree) and `--bg-float` (dialogs): dark at least 3.06, light at least 3.04.

In the light theme faint text comes very near to muted text (luminance 0.131 against 0.125): between `--text-muted` as it is and 4.5 on the darkest background there is no more room. Question 3, answered.

`--border-field` is the edge of every `input` and `textarea`: the filter, the query, the searches in the sidebar and the dialogs, Go to, the paths. Two rules without a token: `mark { color: var(--text); }`, and in a chosen row of a dialog what is faint takes `--text-muted`.

```css
/* For screen readers only. */
.said { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
```

`.said` is in `layout.css` (g) and is used by h. Until both are merged a page shows the sentence for a moment; the coordinator merges g first.

### Accessibility in the browser (`web/e2e/axe.ts`, by sb; used by j and o)

```ts
import type { Page } from '@playwright/test';

export interface Finding { rule: string; where: string; what: string }

/**
 * What axe-core finds on the page as it is: WCAG 2.0 and 2.1 A and AA, 2.2 AA, and its
 * best practices. It is put in with `page.evaluate`, which the security policy of the
 * page does not see, so the policy stays on.
 *
 * With a modal dialog open, axe cannot tell the colours behind it: contrast is then the
 * business of `test/contrast.test.ts`.
 */
export async function findings(page: Page): Promise<Finding[]>;
```

`axe-core` is read from `node_modules` and is in `devDependencies` only; `test/shipped.test.ts` gets a line that its name is not in `dist/`.

## Packages sa and sb: Seams

**Goal:** the numbers and tools that others build on are there and tested. **sa** has tasks 1 and 2 and is pushed first, within hours: b, c, d, e and f wait for it. **sb** has tasks 3 to 5.

**Read first:** `xtask/src/main.rs`, `xtask/tests/command.rs`; `crates/bigjson/tests/support/{http,tab,program}.rs`; `web/e2e/{page,program}.ts`; "Seams".

**Files:** those of the map.

**Interfaces.** Consumes: the protocol as it is. Produces: everything under "Seams" that names s.

*Task 1 (sa): tables* (unit tests in `table.rs`): `a_table_names_no_user`, `a_row_shows_best_middle_and_worst`, `a_changed_tree_is_marked` (`table` asks git itself, so the test goes through an inner function that is given the answer), `a_head_stands_alone`. Commit `feat: write measurements as tables`.

*Task 2 (sa): limits, stubs, folders, the port.* `tests/limits.rs` gets the four constants. The port is two constants: `the default link opens` in `web/e2e/open.spec.ts` loses its `test.skip` and its comment on 4190 (it can run in Chromium only here); the tests of `tests/start.rs` use the constants. Commits `chore: add the limits and commands of phase 5`, `fix: begin with a port that every browser opens`.

*Task 3 (sb): the driver* (`xtask/tests/drive.rs`; it starts `target/release/bigjson`, and is skipped with a line that says so when that is not built, unless `BIGJSON_REQUIRE_PROGRAM` is set). `xtask` is a program without a library, so the test file begins, from the first day, with `#[allow(dead_code, reason = "a part is enough here")] #[path = "../src/drive.rs"] mod drive;`: when b takes the `allow` out of `drive.rs`, the test still uses only a part of it.

| Test | Input | Result |
|---|---|---|
| `a_file_is_opened_and_read` | a file of 1,000 lines | `hello`, `file.open`, `view.open`, `view.window`: 200 records |
| `events_come_after_hello` | the same | `index.progress` with `done`, found with `after`, also when it has come before |
| `a_refusal_is_told_with_its_words` | `file.open` of a path that is not there | `Err` with the sentence of the server |
| `a_wait_ends` | an event that never comes, 100 ms | `Err` that names it; it does not hang |
| `a_program_that_ends_ends_the_wait` | `kill` from outside during `after` | `Err` at once |
| `the_peak_can_be_forgotten` (Linux) | a filter, `forget_peak`, nothing | the second peak is not above the first |
| `nothing_stays_behind` | drop without `stop` | the process is gone |

- [ ] Commit `feat: drive the program from a developer command`

*Task 4 (sb): axe.* `web/e2e/axe.ts`, and one test in `web/e2e/open.spec.ts`'s style that is thrown away before the commit: a button without a name is found. The real test file belongs to j. Commit `test: look for accessibility faults with axe-core`.

*Task 5 (sb): `docs/measurements/README.md`:* what is measured with which command, how the shipped program is built (`rustup target add x86_64-unknown-linux-musl`, `musl-tools`, the page first), the rules for measurements from above, and the recipe for 100 GB: an XFS image with `reflink=1`, the file padded with blanks before its last line end to a multiple of 4,096 bytes, `FICLONERANGE` ten times (a script of ten lines in the text).

**Decisions left to the package:** how the driver reads (a thread, or polling with a time limit); whether `table.rs` reads `/proc/cpuinfo` or calls `lscpu`.

**Pitfalls**

- The cookie is named after the port in the `Host` header.
- A client must mask its frames, and answer a ping.
- `view.records` carries the `re` of a request and is no answer.
- `npm install axe-core@4.14.1 --save-dev --save-exact` must change nothing else in the lock file.

**Done when** all checks pass, and `cargo xtask measure`, `large`, `fuzz` say that they are not built.

**Model:** Opus. **Needs:** sa nothing, sb sa. **Branches:** `claude/p5-sa-limits`, `claude/p5-sb-tools`.

## Package a: The shipped program

**Goal:** the static Linux program is as fast as the normal one, but for long lines, which c1 mends.

**Read first:** faults 1 and 5 above; spec 4, "Intended crates", and 16; `crates/bigjson/src/main.rs`; `npm/smoke.mjs`.

**Files:** those of the map, and the lines that start the browser (decision 7). `Cargo.lock` changes by `mimalloc`, `libmimalloc-sys`, and what they build with, by `rustix` as a direct dependency, and by nothing else.

```toml
# Cargo.toml, [workspace.dependencies]
mimalloc = "3.7.3"

# crates/bigjson/Cargo.toml
[target.'cfg(target_env = "musl")'.dependencies]
mimalloc.workspace = true
```

```rust
// crates/bigjson/src/main.rs
/// The allocator of musl has one lock for all threads. A pass with patterns takes twice
/// as long with it (docs/measurements/).
#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;
```

This was compiled for both targets: the normal build does not have the crate in its tree at all.

| Test (`tests/allocator.rs`, only for musl) | Input | Result |
|---|---|---|
| `the_static_program_has_an_allocator_of_its_own` | `MIMALLOC_VERBOSE=1 bigjson --version` | the error output has a line that starts with `mimalloc:` (tried: it does; the plain one has none) |

*Task 2: measure*, with a script of your own outside of the repository that speaks the protocol (`docs/measurements/` and its driver come later) and also writes the lines of 15 to 60 MiB; shipped against normal, in turns, three runs each: the three filters of fault 1; an export with `$.map(r => ({...r, x: 1}))`; `profile.get`; a filter over lines of 15 to 60 MiB; memory with 1, 10 and 200 open files. Goal: no row more than 15 in 100 slower than the normal build; no more than 40 MB above it. **The row of long lines misses this by far (27 s against 0.6) until c1 is merged:** it is written down here and judged there. The profile of long records was 40 in 100 slower with `mimalloc` for the reviewer: measure it, and say it if it is so; c2 changes that code.

*Task 3: the package.* `cargo xtask npm --only linux-x64` and `npm/smoke.mjs`, both levels; the program is static (`readelf`, as in `release.yml`); its compressed size.

- [ ] Commits: `perf: give the static program an allocator that threads can share`, `test: see that the static program has its allocator`

**Decisions left to the package:** if a row misses its goal, whether an option of `mimalloc` mends it. Nothing else of the program is touched for it, but for the start of the browser (decision 7).

**Pitfalls**

- The first build for musl needs `x86_64-linux-musl-gcc`: Ubuntu's `musl-tools`. If it cannot be installed, stop and report.
- The tests for musl: `cargo test --workspace --release --target x86_64-unknown-linux-musl`, as `release.yml` does, started in the background: about 12 minutes. The debug build takes far longer.
- It runs the tests with the allocator of the test program, which is that of musl. Only the test above starts the real one.

**Done when** all checks pass for both targets and the table is in the report. The head of the report says: **from now on both Linux jobs of `release.yml` need `musl-tools`; l adds them.** **Model:** Opus. **Needs:** nothing. **Branch:** `claude/p5-a-allocator`.

## Package b: Measuring

**Goal:** two commands say where the program stands and whether it can be relied on with 10 GB.

**Read first:** spec 18, "Large files" and "Targets"; "What was tried", whose numbers are the first to compare with; decisions 1 to 6.

**Interfaces.** Consumes: `Driven`, `Row`, `table`. Produces: the commands for l, m; `docs/measurements/targets.md` for j.

*Task 1: `measure`.* One function for each row, so that `--only` can pick it. File by `generate`, below `target/gen/`, reused when it is there with the right size.

| Row | How |
|---|---|
| open to first window | 10 new programs, `--no-cache`; from `file.open` to the answer of `view.window`; the file taken out of memory before each; then the same with it in memory |
| jump | 200 windows at fractions from a fixed seed: with the index done, while it runs, while a count runs |
| window while scrolling | 200 windows of 200 records one behind the other: alone, and while a count runs |
| indexing | JSONL of `--size`, out of memory and in memory; a document of 3 GB, `orders` opened |
| filter pass | the two-field filter, one that reads all fields it can, the pattern filter of fault 1; MB/s for each pass thread |
| memory while filtering | the peak during each of these |
| field indexes | `level`, `latency_ms`, `ts`: time against a filter on that field; peak; the filters that they answer, for each GB |
| session | made with the file, ended, 10 starts: from the start of the program to the first window |

*Task 2: `large`.* Steps, each of which can fail the command. "Peak" is set back before each and has to stay under 300 MB. `cargo xtask gen` is a program of its own today: `Dataset`, `Amount`, `write_file` and the counts are private. You own `generate.rs` and `generate/`: make a function `pub(crate) fn write(dataset, amount, seed, path) -> io::Result<Tally>` of what `run` does, with fields of `Tally` that can be read; what `gen` prints and writes stays byte for byte (`tests/recipe.rs`). Long records are no data set of the recipe: `large.rs` writes that file itself.

Every size is a part of `--size`:

| Step | Its file | Left out |
|---|---|---|
| all but the last three | `events`, `--size` | never |
| a session with field indexes | the same | below 256 MiB, the least that can be indexed: said in the output |
| 50 stages, killed | the same | never |
| the document | `orders`, a fifth of `--size` | never |
| long records | an eighth of `--size`; records of 15 and 60 MiB in turns, below 1 GB of a sixty-fourth and a sixteenth of that file | never; the limit of 60 s holds from 1 GB on |

| Step | Fails when |
|---|---|
| make `--size` of `events`; the generator prints records and broken lines | |
| open, jump to 50 % and to the end while the index runs | no records, or an answer after more than 2 s |
| wait for the index | the number of records is not the generator's |
| count `$valid == false`, `latency_ms is string`, `missing(user.id)` | a count is not the generator's (on 10 GB 14,823, 88,829 and 355,554) |
| count two fields; scroll meanwhile | a window after more than 300 ms |
| cancel a count | it goes on |
| one match in the last line, searched from the start | it is not found |
| export the matches of `level == "error"`; the same with a query of three fields | the lines are not as many as the count |
| a session: index two fields, filters with and without them | counts differ |
| 50 stages, one with a rest; a place in the middle; `kill`; start | a stage, the shown one or its place is missing |
| the document: open `orders`, filter, zoom back | counts differ from the generator's |
| long records: a filter at once after opening, with the profile beside it, until both have ended | the profile takes more than 60 s, or the peak is above 300 MB. **Before c2 this step is known to be at the edge** (245 to 319 MB): then it is reported, and run again in j |

`large --size 300MB` runs every step in about a minute: that is how the command itself is tried.

The tests start `target/release/bigjson` with `--program` and are skipped with a line that says so when it is not built, as in sb: in `cargo test` there is no shipped program.

| Test (`xtask/tests/measure.rs`) | Input | Result |
|---|---|---|
| `the_large_job_passes_on_a_small_file` | `--size 60MB` | code 0; every step named |
| `a_wrong_count_fails_the_job` | the generator's number changed by a hidden option | code 1, the step named |
| `a_passed_limit_of_memory_fails_the_job` | the same option with a limit of 1 MB | code 1 |
| `gen_writes_what_it_wrote` | the fixtures of `tests/recipe.rs` | equal bytes and counts |
| `the_normal_build_is_not_taken_in_silence` | no `--program`, an empty `target` folder | code 1 and the command that builds it |

*Task 3: run both* with the shipped program and check in `targets.md` and `large-file.md`. A step that fails is not softened: it is reported, and the coordinator gives it to a repair.

- [ ] Commits: `feat: measure the targets of the spec`, `feat: work through a file of 10 GB`, `docs: write down where the targets stand`

**Decisions left to the package:** the seeds; the order of the rows; how the generator's numbers are passed on (as above, never by reading its output).

**Pitfalls**

- Without `hello` no event comes: the first script for this plan waited for ever.
- A word after `is` stands without quotes: `latency_ms is string`. In quotes it is refused.
- Field indexes need 256 MiB: `--size 60MB` leaves that step out and says so.
- An export of 10 GB with all records needs 10 GB of disk: the job exports the 3 in 100 of `error`.

**Done when** both tables are checked in and `large` ends with code 0 on 10 GB, or the report says which step failed. **Model:** Opus. **Needs:** sb, a, c1. **Branch:** `claude/p5-b-measure`.

## Packages c1 and c2: Long records

**Goal:** a long line is read once and not a hundred times; memory does not grow with the cores; a file of long records has its field list in seconds. **c1** has tasks 1 and 2, **c2** task 3 and the profile's part of the room; both measure, task 4. One after the other.

**Read first:** faults 2, 3 and 5; spec 8, "Testing one record" and "Field profile"; `container.rs`, `jsonl/walk.rs`, `doc/chunks.rs`, `profile/fields.rs` (it walks each record three times).

**Interfaces.** Consumes: the constants. Produces: `LongRecords`, `Walk::long` and `Passes::walk` (c1, for c2); `profile_within` (c2).

*Task 1 (c1): do not move a long line onto itself.* In `jsonl/walk.rs`, around `buffer.copy_within(from..end, 0)`: `if from > 0`. Look at the call in `Window::fill` of `doc/chunks.rs`: `from` can be 0 there too while a long record is read. No slowness was seen with a document; the same guard costs nothing.

| Test (`jsonl/walk_tests.rs`) | Input | Result |
|---|---|---|
| `a_long_line_is_not_moved` | a line of 5 MiB in pieces of 64 KiB, with a counter of moved bytes that exists in test builds only | 0 while the line is read; at most the length of the rest when the next one begins. It fails without the guard on every system, which a measured time would not |

- [ ] Commit `perf: do not move a long line onto itself`, the first of the branch

*Task 2 (c1): at most four* (`src/container.rs`, `tests/long_records.rs`).

| Test | Input | Result |
|---|---|---|
| `four_long_records_and_no_fifth` | 8 threads, a test that stops at a gate with a record of 5 MiB in its hands | exactly 4 are at the gate; the other four threads go on with short records of other chunks |
| `one_large_one_among_them` | 3 records of 5 MiB at the gate, 2 of 20 MiB | one of the 20 MiB comes in, the other after it |
| `nobody_waits_for_ever` | 200 random orders of short, long, large, and above 64 MiB, on 8 threads, lines and documents | each pass ends; the result is that of one thread |
| `a_cancelled_wait_ends` | cancel while a fifth waits | `Cancelled`; the place is free again |
| `a_panic_gives_its_place_back` | the record test panics with a long record | the next pass over the same file ends |
| `an_export_has_room_of_its_own` | an export with a query on 8 threads whose reader has stopped, a filter beside it | the export holds at most 4; the filter ends all the same |
| `a_panic_in_a_container_ends_one_pass` (`pass/tests.rs`) | a container that panics in `walk`, in `chunk`, in `pick` | the views of that pass get the error of spec 17; the next pass runs on the same threads |

- [ ] Commits `perf: hold at most four long records in memory`, `fix: end one pass when a container panics` (point 6)

*Task 3 (c2): the profile.* `profile_within` takes a place, and `alone` above 16 MiB, for each long record; the server calls it with `Passes::walk`.

| Test (`profile/fields.rs`, `profile/sample.rs`) | Input | Result |
|---|---|---|
| `values_behind_the_limit_are_not_counted` | a record of exactly 100,000 values; one more | `whole` and not `partly`; the other way round |
| `a_record_behind_the_limit_is_still_checked` | a record that breaks after 200,000 values | `broken` is 1, and no field is made of it |
| `the_last_of_equal_names_counts_within_the_limit` | a name twice, the second behind the limit | the first one counts: the second was not seen |
| `the_profile_counts_among_the_long_ones` (`tests/long_records.rs` style, in `profile.rs`) | a profile at a gate with a record of 20 MiB, a pass with 3 threads over records of 5 and 20 MiB | at the gates 4 in all, one above 16 MiB; opened, both end |
| `a_profile_can_be_stopped_while_it_waits` | `cancel` while all places are taken | `Cancelled`, and no place is lost |
| `usual_files_have_the_same_profile` | the three fixtures and 2,000 generated records | equal to the profile of `main`, byte for byte as JSON |

Then see whether the first two of the three walks can be one: a record without a repeated name needs no list of them. Only if the profile stays the same.

- [ ] Commits `fix: look at 100,000 values of a record in a profile`, `perf: …` if there is one

*Task 4 (both): measure the shipped program,* and the normal build beside it. Lines of 15.5 MiB and of 15 to 60 MiB, about 1 GB each: a filter with the profile beside it, until both have ended, peak and time, before and after; the core alone with 3, 7 and 15 threads. `benches/profile.rs`: `events`, records of 1 MiB, of 15 MiB. `benches/pass.rs`: nothing slower by more than 3 in 100.

| Goal | Whose |
|---|---|
| a filter over lines of 15 to 60 MiB in the shipped program at most 15 in 100 slower than in the normal build | c1 |
| the core with 15 threads under 250 MB | c1 |
| **under 250 MB for the shipped program, a filter and the profile together, with 3 and with 15 threads** | c2. A test program of the core with 15 threads and the profile stands for the second: this machine has 4 cores |
| the profile of fault 2 under 6 s | c2 |

If the 250 MB are missed, look first at the buffer of a line, which doubles: above 16 MiB it can grow by 16 MiB at a time.

**Decisions left to the package:** how a waiting thread is woken (a `Condvar` with a time limit so that the signal is asked, or the polling that `hold_alone` has); whether a thread that finds no place takes another chunk first.

**Pitfalls**

- A line's length is not known while it is read. Take the place when the buffer passes 4 MiB, before it grows.
- The buffer of a line doubles: a record of 16 MiB can hold 32.
- `Walk` is made in tests too: `jsonl/walk_tests.rs`, `pass/tests.rs`, `fields/test_support.rs`, `doc/{chunks,saved}.rs`, `tests/doc_property.rs`, and in the server `files/track.rs` and `session/filter.rs`. They are yours for that line. If you find one more, name it in the report.
- `Passes` owns the room of the filters, as it owns `alone` today (`pass.rs`).
- A walk that waits for a place must not hold a lock of the passes.

**Done when** all checks pass, the property tests of the pass and of field indexes ran once with 100,000 cases, and the numbers are in the report. **Model:** Opus. **Needs:** c1: sa, a, s1 of phase 3. c2: c1. **Branches:** `claude/p5-c1-long-records`, `claude/p5-c2-profile`.

## Packages d1 and d2: Bounds of conditions and queries

**Goal:** no filter that a user can type takes more than about 120 MB for reading one pattern, no function a gigabyte for one record, and the guess that guards the memory of filters is near the truth.

**Read first:** points 1 to 5; `cond/pattern.rs`; `files/guess.rs`, `files/conditions.rs`; `tests/memory.rs`; Conditions reference 14.5, 14.6.

| Test | Input | Result |
|---|---|---|
| `a_long_pattern_is_refused_before_it_is_read` (`cond/pattern.rs`) | `\W1` for 8,190 bytes; for 8,193; the same with `é` across the border; a wrong flag and a pattern that is too long | read as before; "This regular expression is too large", and the counter `COMPILED` does not move; the length is told first |
| `a_long_list_of_words_is_taken` (`cond/pattern.rs`) | 20,000 words of 8 letters with a bar between them; the same with `\.` in each; with one `\d`; with one `(`; 256 KiB; one byte more | compiled; compiled; refused; refused; compiled; refused before it is read |
| `what_is_plain` (`cond/pattern.rs`) | each of `\ [ ( ) . * + ? { ^ $`, alone and behind a `\`; `\n`, `\b`, `\x41`, `\/`, `\<`, `\>`; a blank with the flag `x` | by decision 11; a letter, a digit, `<` or `>` behind a `\` is not plain |
| `the_place_of_a_long_pattern` (`cond/pattern.rs`, through `compile`) | such a pattern as the second test of a text | the span of the literal |
| `the_guess_is_near_the_real_memory` (`tests/memory.rs`) | the 35 patterns that are there, and the classes of point 1 | within the bounds of the test, which stay |
| `each_rule_of_the_guess_is_held` (`files/guess.rs`) | each rule taken out | the five that had no test have one |
| `a_kept_result_counts` (`files/conditions.rs`) | filters whose views are closed and whose results are kept | their conditions count, or the task list says by which line they do already (point 38) |
| `a_tab_cannot_hold_old_filters` (`files/conditions.rs`) | a tab that opens large filters and closes none | the third is refused with the sentence that is there; closing one makes room |
| `a_fraction_is_written_as_before` (`cond/number.rs`) | 1,000,000 numbers, against the writer of `main` kept in the test (a counting allocator is not possible without `unsafe`) | equal bytes; the time goes into the report |
| `unique_holds_little` (`cond/value.rs`) | an array of 200,000 different numbers, with a counter of the entries and lists that are made (test builds only); equal items with one hash; the numbers near 2^53 | no list for each item; the same answers as `main` for 10,000 random arrays |
| `unique_counts_each_item` (`cond/value.rs`) | the units of `Watch` for n and 2n items | twice as many, so that a query reaches its limit and `cancel` is asked |
| `nothing_is_offered_where_nothing_fits` (`tests/queries_analysis.rs`) | `r.a !`, `r.[`, `r.a ` before the cursor | no completions; `r.a !=` as before |

- [ ] Commits, one for each point, `fix:` or `perf:`

**d2** builds the same rule for the demo server, `web/src/demo/{limits,query}.ts`: the four tests of the pattern run in `web/test/demo-filter.test.ts` with the same inputs, and `web/test/limits.test.ts` gets the line for the constant. The contract test on filters stays as it is.

**`unique`** (point 52): counting bounds the time, not the memory. Today every item has a list of its own in a table of hashes: 3,900,000 numbers took 786 MB here, the record of 33 MB included. A sorted list of hash and place, 16 bytes for each item, needs about a sixth. Goal: under 200 MB for that record, and no slower.

**Decisions left to the package:** whether two views of one list in one tab count once; the new form of `Number::to_json`.

**Pitfalls**

- A pattern in a chain of stages, in `highlights` and in the page's own marks is the same literal: test one of each.
- A saved session or history can hold a filter that is refused now. It must open, and say why, as any filter that no longer parses.
- `/x/` counts what stands between the slashes in bytes, with `\/` as two.

**Done when** all checks pass and the contract tests agree. **Model:** Opus. **Needs:** d1: sa. d2: d1, j of 2y, s2 of phase 3 (Sonnet). **Branches:** `claude/p5-d1-bounds`, `claude/p5-d2-demo`.

## Package e: Documents

**Goal:** a single JSON document is indexed at 0.6 GB/s, with the same answers.

**Read first:** spec 6, "Single JSON document" and "Broken records"; `scan/machine.rs` from `next` to `plain_run`; `doc/value.rs`; the targets `scan` and `document` of f.

**This package starts only when f is merged:** the fuzzer is its net.

*Task 1: find where the time goes.* `benches/document.rs`: `orders`, wide records, deep ones, long texts, numbers; index and walk, one thread. If `perf` is not on the machine, count by leaving parts out. Write the shares into the task list before anything is changed.

*Task 2: change one thing at a time*, each a commit with its numbers. Ideas, in the order of what they promise:

1. The index needs a step for each record and not for each value in it: a loop inside the machine that goes on until the depth is back, and hands out nothing between.
2. A table of 256 classes in place of the `match` on the next byte.
3. Short texts and short whole numbers without the call of `plain_run` and `number`.
4. Names of a record are checked and not kept, when nobody asked for them.

What is left out never leaves out the check: a fault inside of a record ends the container (spec 6), so the text must be read to be judged.

*Task 3: proof.* The property tests of `scan` and `doc` once with 1,000,000 cases; `cargo xtask fuzz --only scan` and `--only document` for 60 minutes each on the last commit; `git diff` shows no change in a case, a fixture or a test's expectation.

- [ ] Commits `perf: …`, `test: measure how documents are indexed`

**Decisions left to the package:** when to stop. If 0.6 cannot be had without giving up a check, or with more than about 300 new lines, stop with what there is and say so: the target is a goal and not a promise.

**Pitfalls**

- The machine stops and goes on at any byte. Every new loop is tested with pieces of 16 bytes (`pieces_change_nothing`).
- The scanner of conditions uses the same machine: `benches/cond.rs` must not get slower by more than 2 in 100.
- `lenient` notes a byte that is not UTF-8 and goes on.

**Done when** the numbers before and after stand in the report, met or not. **Model:** Opus. **Needs:** sa, f. **Branch:** `claude/p5-e-documents`.

## Package f: Fuzzing

**Goal:** five fuzz targets, each run for an hour, and a command that does it again.

**Read first:** "Fuzz targets" under "Seams", decisions 14 to 16; `tests/{usage_scan,usage_doc,scan_property,queries_property,stages_property}.rs` for how the functions are called.

*Task 1: the crate.* `fuzz/{Cargo.toml,Cargo.lock,src/lib.rs,fuzz_targets/*.rs,seeds.mjs,tests/regressions.rs}`. `seeds.mjs` writes the first corpus from the two case files (319 conditions, 951 queries with their records), `.gitignore`d.

| Test (`fuzz/tests/regressions.rs`, normal toolchain) | Input | Result |
|---|---|---|
| `every_seed_holds` | all seeds through their functions | no panic |
| `every_find_holds` | `fuzz/regressions/<target>/*` | no panic. The folder has one input for each target from the first day: the query of 24 doublings from this plan for `query_run` |
| `the_oracles_can_fail` | each function with an answer changed by a hidden argument | a panic, once for each sentence of the table |

*Task 2: the command.* It looks for the toolchain and for `cargo-fuzz`, and says the two lines that install them when they are not there; it installs nothing itself. It builds once, runs `--jobs` targets at a time (3), copies a find into `fuzz/artifacts/`, prints the line that runs it again, and ends with code 1. The table begins with `head` of `table.rs`, whose `allow` you take out (that one line is yours), and has columns of its own: target, minutes, runs, runs in a second, coverage at the start and the end, slowest input, peak memory, result.

*Task 3: see it find.* For each target break the code by hand in one place that its oracle covers (the number `-02`; a record left out at the edge of a piece; `cannot_match` that says yes too often; an error that `analyze` swallows; a member twice in an output), run it, and write how long it took. Put it back.

*Task 4: the hour.* `cargo xtask fuzz --minutes 60 --write docs/measurements/fuzzing.md`, started apart from the session as decision 16 says, nothing beside it. Tried: a command started with `setsid nohup … &` outlives the call that started it.

- [ ] Commits: `test: fuzz the scanner, documents and both languages`, `feat: run the fuzz targets and write down the result`, `docs: record an hour of fuzzing`

**When it finds something:** make the input small (`cargo fuzz tmin`), write what is wrong, and report. If the fault is in the oracle, mend it. If it is in the program, the input goes into `fuzz/regressions/` with the repair, not before: `main` stays green.

**Decisions left to the package:** a dictionary for each language; whether `query_run` splits its input at byte 0 or takes the record from a list.

**Pitfalls**

- `rust-toolchain.toml` pins 1.96.0: every call needs `cargo +nightly-2026-12-26`.
- `cargo fmt --all` and `clippy --workspace` do not see `fuzz/`: run both there too.
- A command of a session ends after 10 minutes in the foreground and after 2 hours in the background: decision 16.
- `-max_len` keeps inputs short. Long ones are the business of `large`.

**Done when** the table shows an hour for each target without a find, or the finds are with the coordinator. **Model:** Sonnet. **Needs:** sa. **Branch:** `claude/p5-f-fuzz`.

## Package g: Colours and sizes

**Goal:** every text has the contrast of WCAG AA in both themes, and a test keeps it so.

**Read first:** "Colours" under "Seams", decisions 17 to 21; UI reference 2; `web/src/styles/`.

| Test (`web/test/contrast.test.ts`; it reads the CSS files, no browser) | Input | Result |
|---|---|---|
| `text reaches 4.5 on every background` | every text and syntax token on the six backgrounds and on a found row, in both themes | at least 4.5 |
| `a chosen row in a dialog has no faint text` | `--text-muted` on `--accent-soft` over raised and floating | at least 4.5, and the rule is there |
| `marked text is readable` | `--text` on `--mark-bg` over `--bg` and `--bg-hover` | at least 4.5 |
| `edges of fields and the thumb reach 3` | `--border-field`, `--scroll-thumb`, `--scroll-thumb-hover`, each on `--bg`, `--bg-raised` and `--bg-float`, both themes | at least 3 |
| `no text is made transparent` | every `opacity` below 1 in the CSS | is in a list in the test, each with its reason (disabled, hidden until hovered, the placeholder of a waiting row) |
| `every colour is a token` | `color:` and `background:` in the other files | `var(--…)`, or in a list |
| `the order of brightness stays` | text, muted, faint | falls in both themes |

- [ ] Commits: `fix: raise the contrast of faint and coloured text`, `fix: show rows of a refused filter in one colour`, `fix: give fields an edge that can be seen`, `fix: make small buttons 24 pixels large`, `test: hold the contrast of both themes`

Take eight screenshots (records, a refused filter, the completion list, the Sessions dialog; both themes), before and after, for the report: the owner has approved the old look.

**Decisions left to the package:** which rule makes the one colour of the stale rows; whether the depth buttons grow or get room around them.

**Pitfalls**

- `.viewport.stale .flow` has an `opacity` with a transition of 150 ms. Do not leave a flash behind. The same rule stands in `filter.css`, and `.preview.stale` in `export.css` (0.55) is of the same kind.
- The marks on the scrollbar are drawn in a canvas from `--accent`: look at them on the brighter thumb.
- `rgba()` over a background has to be mixed before it is measured, in sRGB, as browsers do.
- The view bar is 32 pixels high: 24 fit.

**Done when** all checks of `web/` and the end-to-end tests pass. **Model:** Sonnet. **Needs:** j of 2y. **Branch:** `claude/p5-g-colours`.

## Packages h1 and h2: Keyboard and screen readers

**Goal:** every action of what is built has a key, and a reader is told what a key has done.

**h1** has tasks 1 and 2, **h2** tasks 3 and 4, one after the other.

**Read first:** UI reference 10, 13, 18, 20; decisions 22 to 25; `dataview.ts` from "what a line can do"; `rowactions.ts`; points 29 and 32.

*Task 1 (h1): the gaps.*

| Test | Input | Result |
|---|---|---|
| `Shift → unfolds a record fully` (`states`) | a closed record; one with a stub; a line inside | as `Alt click`; the current line stays |
| `the menu unfolds a record fully` (`rowactions`) | `More` on a record | `Unfold fully`, not there for a plain value |
| `. and , go through the values of a closed record` (`rowactions`) | `{"a": 1, "b": {"c": 2}, "d": [3]}`, `.` four times, `,` once | `a`, `b.c`, `d[0]`, stays there; back to `b.c`; the pick is seen, and the three actions are about it |
| `the pick goes with its record` (`rowactions`) | `.`, then `↓` | nothing is picked |
| `→ shows more of a long text` (`states`) | a text that is cut, in an open record; one that cannot be read further | the rest; nothing |
| `→ on the error row reads the file as JSONL` (`states`) | a document with an error row | `file.reload` with `jsonl` |
| `a star keeps the focus` (`e2e/keys.spec.ts`) | a star in the history by `Space` | the focus is on that star |
| `Shift Enter adds with and` (`e2e/keys.spec.ts`) | in the history, the cheat sheet, the suggestions, "Filter by this" | the condition is added |
| `the drawer keeps the focus on a switch` (`e2e/keys.spec.ts`) | the drawer of the indexes, another session | the focus is on the records |

*Task 2 (h1): the shortcuts dialog and `keys.spec.ts`* have the new keys: `Shift →`, `. ,`, `Shift Enter`.

*Task 3 (h2): what is said.*

| Test | Input | Result |
|---|---|---|
| `the current line is said` (`scroller`) | `↓` onto a closed record, an open one, a member, a cut text, a broken record, a new number `≈` | `Record 41, folded, 14 keys` · `Record 41, unfolded, 14 keys` · `level: "error"` · the first 100 characters · `Record 41, not valid JSON: …` · `About record 41` |
| `held keys say the last one` (`scroller`) | 30 lines within a moment, the clock turned | one sentence |
| `the pointer says nothing` (`scroller`) | a click | no sentence |
| `values are text` (`scroller`) | a value with HTML and one with control characters | text; no line break |
| `the scrollbar is hidden from readers` (`scrollbar`) | | `aria-hidden` |
| `the page has its landmarks` (`layout`) | with a file, without | one `main`, one `h1` |
| `the list of sessions holds rows only` (`sessionspanel`) | the dialog | in the `listbox` there are only `option`s; `More` of a row is still reached by `→` |
| `names hold what is seen` (`stagespanel`, `layout`) | the rows of the tree, the session button | the accessible name has the text that is shown |

*Task 4 (h2): point 29:* `row elements are kept for a while` is told by a clock that the test turns.

- [ ] Commits, one for each row of task 1 or for a group that belongs together; `feat: say the current line to screen readers`; `fix: …`

**Decisions left to the package:** the exact sentences, within the table; how long "a moment" is; the way out of the listbox for `More` (a `grid`, or the button outside of the option).

**Pitfalls**

- `.` and `,` do nothing while the focus is in a field, and nothing with `Ctrl`, `Alt` or `⌘`.
- `→` on a line that is open and has a cut text: the text first.
- A sentence for every frame while a file grows would never end: only keys speak.
- Phase 3 will use `Enter` on the current line. Leave it free.
- The row that is said can be out of date (`isOff`): then nothing is said.

**Done when** all checks of `web/` and all end-to-end tests pass. **Model:** Opus. **Needs:** h1: j of 2y, s2 of phase 3. h2: g, h1. **Branches:** `claude/p5-h1-keys`, `claude/p5-h2-readers`.

## Packages i1 and i2: Points of the server

**Goal:** the points 7 to 11 are closed, each with a test that fails without its mend. **i1** has points 7 to 10 and 54, the rows up to `tests/queries.rs`; **i2** has point 11, the two rows of `tests/export_command.rs`: they share no file and can run side by side.

**Read first:** the points and their pull requests (`gh api repos/nullseal/bigjson/pulls/<n> --jq .body`); spec 13, 14, 17.

| Test | Input | Result |
|---|---|---|
| `a_place_with_a_long_query_is_refused` (`session/saved/tests.rs`) | 256 KiB; one byte more | taken; `bad_request`, nothing written |
| `a_full_history_refuses_and_says_so` (`tests/prefs.rs`) | a session whose stars fill the history | the use is not added, and nothing else is lost |
| `a_history_is_written_before_the_end` (`tests/prefs.rs`) | a use, then the end of the program at once, with the writer held at a gate | it is in the session after a start |
| `a_giant_entry_does_not_stop_the_settings` (`prefs.rs`) | 45 MiB, starred, by hand in the file | the settings are read; the entry is dropped with one line in the log |
| `the_analysis_of_another_tab_does_not_wait` (`tests/queries.rs`) | the threads for texts held at gates with the largest queries | the analysis of a second tab ends while they are held |
| `a_file_shorter_than_the_part_has_grown` (`tests/source.rs`) | a file of 10 KiB that grows; one whose first bytes change; one whose old end changes | grown; changed; changed |
| `a_preview_says_what_ended_it`, `a_large_view_is_counted_to_its_end` (`tests/queries.rs`) | point 54: time and limit reached together, at a gate; more large records than one page has, the last one at the end of a chunk | `limit`; every one is counted once |
| `line_numbers_wait_for_the_index` (`tests/export_command.rs`) | `$line` in a query, the index held at a gate | the numbers are right |
| `an_export_survives_its_terminal` (`tests/export_command.rs`, Unix) | started with `SIGHUP` ignored, as `nohup` does; then `SIGHUP` | it goes on to its end. A normal start ends as before |

- [ ] Commits, one for each point

**Decisions left to the package:** whether the analysis gets threads of its own or a place kept free; how the program learns that `SIGHUP` was ignored at its start without `unsafe` (`/proc/self/status`, `SigIgn`; elsewhere: leave it and write it down).

**Pitfalls**

- Tokio puts its own handler in place of an ignored signal: ask before the runtime takes signals.
- The state of the lists in `prefs.rs` has a limit for steps that wait already (`steps_that_wait_for_a_write_have_a_limit`): do not build a second one.

**Done when** all checks pass, and for i2 the command tests ran 20 times beside a build without a failure. **Model:** Opus. **Needs:** i1: pull requests 119 and 120, q of 2z. i2: 125, q of 2z. **Branches:** `claude/p5-i1-server`, `claude/p5-i2-command`.

## Package k: Points of the page

**Goal:** the points 24 to 28, and `marks` of 29, are closed.

| Test | Input | Result |
|---|---|---|
| `text that was typed back stays` (`session`) | "Show in context"; before its view is there, type a letter and take it away | the bar keeps its text. The mark is the count of writes that `stages.ts` has (pull request 110), not a comparison |
| `a place that is gone is left once` (`stages-session`) | `#leaveGone` | fails when the guard is taken out |
| `the bar is filled only with what was asked` (`stages-session`) | the setter's guard | the same |
| `a refusal ends with the settings it was for` (`bulk`) | the three parts of the refusal code, one by one | each fails when its part is taken out |
| `the note on whole records stays` (`bulk`) | a query with `{...r}`; a refusal; a preview that succeeds | the note is there |
| `a changed file is told once in each tab` (`session`) | two tabs, a reload in one, the other looks at another file | no second note |
| `is "url" takes a moment on a long text` (`demo-query`) | the work is counted, not the time: 200 KB take at most four times the looks of 50 KB | |
| `many texts to mark are spread over turns` (`marks`) | the clock turned by the test | the same result on a busy machine |

- [ ] Commits, one for each

**Pitfalls:** `session.ts` is the file that every phase changes: make each change small and leave names as they are.

**Done when** all checks of `web/`, contract and end-to-end tests pass. **Model:** Sonnet. **Needs:** pull request 120; j of 2y; s2 of phase 3. **Branch:** `claude/p5-k-page`.

## Package l: Workflows

**Goal:** when the owner turns GitHub on, the three systems and the long jobs run without another line of work. **Nothing is started, nothing is enabled.**

**Read first:** the three files under `.github/workflows/` with their comments; spec 18, "CI"; the hand-off, "No test runs on GitHub".

| File | Change |
|---|---|
| `ci.yml` | `cargo fmt`, `clippy` and `cargo test` in `fuzz/` on Linux with the normal toolchain (the regressions). A step that builds the shipped program and runs `tests/allocator.rs`. Triggers and matrix stay |
| `e2e.yml` | nothing but the name of the new spec file, if it is listed anywhere |
| `release.yml` | `musl-tools` in both Linux jobs, before "Test". The comment on the price |
| `hardening.yml`, new | **only `workflow_dispatch`**, with inputs `large` and `fuzz_minutes`. Job `large`: Linux, frees the disk first and looks for 25 GB, builds the shipped program, `cargo xtask large --write`, keeps the table as an artifact. Job `fuzz`: a matrix of the five targets, 60 minutes each. Job `large-elsewhere`: macOS and Windows, `--size 2GB`, without the memory check. At its head: what a run costs, by the prices in `ci.yml` |

**The head of the report says:** `ci.yml` and `e2e.yml` keep their triggers for pushes and pull requests; they are off only by the switch on GitHub, and begin by themselves when somebody turns that switch.

Checks that can be made here: the files are valid YAML (`node` with a parser that `node_modules` has, or `python3 -c "import yaml"`); every `run:` that Linux can run is run by hand in this session, in the order of the file, in a new clone; the names of actions and runners are those that the other files use.

- [ ] Commits: `chore: install musl-gcc for the static program`, `chore: describe the large-file and fuzz jobs`

**Pitfalls:** a `schedule:` or `push:` trigger in a new file runs as soon as it is on `main`. A runner may have less than 25 GB free: the job says so in words and does not end in the middle.

**Done when** each Linux step was run by hand once and the report lists what is unproven. **Model:** Sonnet. **Needs:** a, b, f: once `mimalloc` is in, both Linux jobs of `release.yml` cannot build without `musl-gcc`. **Branch:** `claude/p5-l-workflows`.

## Package j: Joining part one

**Goal:** what exists can be relied on, and every acceptance point has a result as far as phases 0 to 2z go.

**Read first:** the reports of all packages of part one; "Acceptance".

*Task 1: `web/e2e/accessibility.spec.ts`*, the real program, both themes.

| Test | Steps | Result |
|---|---|---|
| `axe finds nothing` | the states of the page: empty; records; a current line; expanded; the row menu; a filter that is typed, with completions; refused; applied with marks; stages with the tree; history; cheat sheet; suggestions; field card; Go to; shortcuts; Open; Sessions; Storage; Indexes; the export dialog with a query; 380 pixels | no finding. A rule that is left out stands in the test with its reason |
| `everything has a key` | a table in the test of every action in UI reference 3 to 9, 15 to 20 that is built, each with its keys, done without the pointer | each has its effect |
| `the focus is always somewhere` | after each of these steps | `document.activeElement` is not `body` |
| `the focus can be seen` | `Tab` through the whole page, both themes | each stop has the outline |

*Task 2: numbers.* `cargo xtask measure` and `cargo xtask large` on the merged tree with the shipped program; an hour of fuzzing if `scan`, `cond`, `query` or `doc` changed since f wrote its table. `docs/measurements/part-one.md` has a line for each target and each acceptance point: met, not met, or who has to look.

*Task 3: the acceptance report of phase 2*, which the hand-off says is missing: its four points, with the tests and numbers that prove them, in the same file.

- [ ] Commits: `test: do everything by keyboard and look with axe`, `docs: write down what part one has reached`

May mend a file of any package of part one when its tests show a fault that lies between two of them, each in a commit of its own.

**Done when** all checks, contract, and end-to-end tests in Chromium pass. **Model:** Opus. **Needs:** all others of part one. **Branch:** `claude/p5-j-joining`.

## Package m: Speed and memory of editing, saving, checking

**Goal:** the new parts are measured as the old ones are, and what misses is mended or written down.

Part two is planned against the spec, because phases 3 and 4 were not built when this was written. **The first task of m, n, o and p is to compare this section with the code and to write what differs into the task list.**

The spec has no targets for these. The plan sets them as goals for the first measurement, on the machine above and with the shipped program: question 4, answered.

| Row for `measure` | Goal |
|---|---|
| Save of one changed value in 10 GB, disk with room for two | at most twice as long as `cp` **with a flush** of the same file. The plan of phase 3 saw 1.0 to 1.1 times on 1 GB; without a flush the comparison is not fair, since Save must flush |
| Memory during that save | under 300 MB |
| A bulk change on 1,000,000 records: added, undone, redone | each answered within 1 s after the count is complete |
| The same, saved | at most three times that `cp` (phase 3 saw about 2.4 for a change in nearly every record) |
| Windows and jumps with that change pending | the targets of windows and jumps |
| Memory for it | under 300 MB, and the bytes for each touched record |
| Schema check with the inferred schema, each core | at least 50 MB/s (the spec: "slower than a filter") |
| Memory of a schema check on 10 GB | under 300 MB |

New steps for `large`, on a **copy** of the file:

| Step | Fails when |
|---|---|
| change one value in the middle, save | the bytes before and behind it differ from the old file (compare both files in full) |
| a bulk `set` on the matches of `level == "error"`, save, open again | the count of the new value is not that of the old one, or another record has changed |
| the same, killed at a random moment of the save, five times | the file is neither the old nor the new one; a temporary file is left after the next start |
| save on a disk without room (a small image or a quota; else the test hook) | the file has changed, or the changes are gone |
| schema check with the inferred schema | the kinds that phase 4 names do not have the generator's numbers |

`large` then needs 35 GB of disk. It looks before it begins, and `--size` makes it smaller.

100 GB once by hand, with the recipe: open, index, filter, schema check; no save.

The benchmarks `save.rs` and `overlay.rs` come from phase 3, `schema.rs` from phase 4: they say why a number moved. The plan of phase 4 leaves one thing to this package: pressing a kind of violation reads the file again. If a check of 10 GB misses its goal by far, answering from the matches of the first pass (`whole_chunk`) is the first thing to try.

- [ ] Commits: `feat: measure editing, saving and checking`, `test: save, kill and check a file of 10 GB`, `perf: …`

**Pitfalls:** a comparison of 10 GB is done by reading both in parts, not by hashes alone: a wrong place must be named. A kill during a save tests the rename, not the disk cache of the machine: say so.

**Done when** both commands end well with the new steps and the tables are checked in. **Model:** Opus. **Needs:** part one; phases 3 and 4. **Branch:** `claude/p5-m-edits`.

## Package n: Fuzzing, second half

**Goal:** what writes to a user's file is fuzzed against a simple model.

| Target | Input | Oracle |
|---|---|---|
| `changes` | a file of lines or a document, then a list of changes (all kinds of spec 10, undo, redo, revert) | the text of every record through the overlay equals a model in memory that makes each change on `serde_json` values with their order kept; bytes that no change touches are the same; after undo of everything the file is as it was |
| `save` | the same, then a save into a file in memory or a temporary folder | the new file, opened anew, has exactly the records of the model; line ends and a missing last line end stay |
| `raw_edit` | an old record and a new text | refused exactly when `validate` refuses; the same value; its spacing by the rule of spec 10 |
| `schema` | a schema text, byte 0, a record | nothing panics; no outside reference is opened; a schema that compiles gives the same answer twice; the five shared formats agree with Conditions |

`the_oracles_can_fail`, seeds and regressions as in f. Then `cargo xtask fuzz --minutes 60` on **all nine** targets: 3 hours, as decision 16 says, or in runs with `--only` on one commit. The table in `fuzzing.md` is the one of acceptance point 3.

**Pitfalls:** the model is written from the spec, not from the code. If the two disagree, ask before one is changed. `save` writes many files: put them into memory (`/dev/shm`), and see that nothing stays.

**Done when** the table shows an hour for each of nine targets. **Model:** Opus. **Needs:** part one; phases 3 and 4. **Branch:** `claude/p5-n-fuzz`.

## Package o: Accessibility of editing and checking

**Goal:** acceptance point 4 holds for the whole product.

- `contrast.test.ts` gets the colours that only now have a use: the bars and badges of edited, inserted and deleted records, a struck-through record (its text must keep 4.5), the dot of a violation, reasons in rows. A state is never told by colour alone: each has a word or a shape, and a test looks for it.
- `accessibility.spec.ts` gets the states: an inline edit, valid and not; the JSON editor; the pending bar; the Changes drawer; each bulk dialog with its preview; the question before Discard and before closing; the schema bar and drawer, both tabs; a violation in a row; Save while it runs; each banner of a changed file.
- `everything has a key` gets every action of UI reference 6 and 7.
- What is said: `Record 41, edited` · `deleted` · `new`; the result of an undo; the progress of a save at its begin and its end, not between.

| Test | Steps | Result |
|---|---|---|
| `edits a value by keyboard alone` | go to a line, `Enter`, type, `Enter`, `Ctrl Z`, `Ctrl S` | the file; the focus is on the records after each |
| `a mistake in an edit is said` | a value that is no JSON | the alert; the focus stays in the field |
| `makes a bulk change by keyboard alone` | filter, dialog, preview, add, review, revert | |
| `checks a schema by keyboard alone` | infer, edit, narrow to one kind, back | |

- [ ] Commits as in g and h

**Model:** Opus. **Needs:** part one; phases 3 and 4. **Branch:** `claude/p5-o-access`.

## Package p: Points of phases 3 and 4

**Goal:** no point of a merged pull request is without an owner or a reason.

The coordinator makes the list for the brief, from "Left open" of every pull request of phases 3, 4 and of part one, in the form of the table above: each point goes to p or is dropped with its reason. To it belong 14, 15 and 33, unless phase 3 has taken them.

Rules: a file that m, n or o has is not touched; such a point goes to that package, or waits. More than about fifteen points are two packages, p1 for the server and p2 for the page, side by side.

**Done when** each row has a commit or a sentence. **Model:** Opus. **Needs:** part one; phases 3 and 4. **Branch:** `claude/p5-p-points`.

## Package q: User documentation

**Goal:** somebody who has never seen bigjson finds out what it does, and how, without reading a design document.

**Read first:** spec, "For the owner", 13, 14, 20; the README; the output of `--help` and `export --help`; the shortcuts dialog. Not the plans.

| File | Holds |
|---|---|
| `README.md` | What it is, in five sentences; install and start; one picture; ten things to do with one example each; its limits in one table; links into the guide. At most 150 lines, from about 300 today: the rest moves |
| `docs/guide/files.md` | the ways to open files, pipes, folders, what is changed on disk, very large files, broken records |
| `docs/guide/filter.md` | Conditions for users: a table of all operators, each with an example that runs; patterns; suggestions; stages |
| `docs/guide/edit.md` | editing, bulk changes, undo, what Save does and keeps, what it needs; what happens when something goes wrong |
| `docs/guide/schema.md` | inferring, reading reasons, what is not checked |
| `docs/guide/export.md` | exports, the query language in one page, tables, `bigjson export` in scripts, exit codes |
| `docs/guide/sessions.md` | sessions, projects, indexes and when they help, storage |
| `docs/guide/keyboard.md` | every key; what screen readers are told; what was tested with which browser |
| `docs/guide/remote.md` | a file on a server, `--host`, `--root`, `--read-only`, what is sent where: nothing |
| `docs/guide/limits.md` | spec 20 in the words of a user: what the limit is and what to do |
| `docs/guide/performance.md` | the measured numbers from `docs/measurements/`, with the machine |

| Test (`xtask/tests/guide.rs`; the examples run in a temporary folder on files that the guide names and `xtask gen` makes) | Result |
|---|---|
| `every_example_runs` | each `sh` block that starts with `bigjson` ends as the text beside it says; those that start a server are started and asked for their page. A block marked `not run` has a reason |
| `every_filter_and_query_compiles` | the blocks in the two languages |
| `every_option_is_there` | the options of `--help` and of the guide are the same |
| `every_key_is_there` | the keys of `help.ts` and of `keyboard.md` are the same |
| `every_link_leads_somewhere` | files and headings in the repository. Links to the web are listed and not opened |

`cargo xtask guide` runs the same outside of the tests and names what is wrong.

- [ ] Commits: `docs: …` for each file, `test: run the examples of the guide`

**Decisions left to the package:** the picture (made with Playwright from generated data, both themes, no real name in it).

**Pitfalls:** nothing about npm that is not true yet: until the release, "Start" says how to build it, and a line marked for r has the words for afterwards. No number without its source.

**Done when** the tests pass and a reader who was given only the guide has done ten tasks with it: a subagent without the plan, whose stumbles are mended and listed. **Model:** Sonnet. **Needs:** o, p. **Branch:** `claude/p5-q-guide`.

## Package r: Release checks

**Goal:** a list that the owner can go through in an hour, and a command that does all of it that a machine can. **No version is raised, no tag is made, nothing is published, and no name is looked up on the npm registry.**

`docs/releasing.md`: what must be true before (a table with who, how, and where the proof is), the order of steps (raise the version in the three places, build, check, tag, the approval in GitHub), what can be undone and what not (a version on npm cannot be used twice), what to do when the third of six packages fails to publish, how to go back (`npm deprecate`, a patch version), and the questions a and d of the spec that only the owner can answer.

`node npm/check.mjs [--packages <DIR>]`:

| Check | Fails when |
|---|---|
| versions | `Cargo.toml`, `web/package.json`, the assembled packages differ |
| licences | a crate or a package that is shipped has none that fits. Those that fit: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unlicense, Unicode-3.0, MPL-2.0, **CC0-1.0** (`notify` has only this) and **BSL-1.0** (`xxhash-rust` has only this). With `OR` one of them has to fit, with `AND` all; the old spelling `MIT/Apache-2.0` means `OR`; parentheses occur. From `cargo metadata` and the target of each package, no new tool. A licence that is not known fails, and is never guessed. It writes `THIRD-PARTY.txt`, which `cargo xtask npm` puts into each platform package |
| contents | a package has a file that is not in its list; the program is not static (Linux); no `LICENSE` |
| size | above 10 MB |
| secrets | the packages or the program hold a home path, a user name or an address of this machine (the program is searched for the path of the build folder) |
| no network | the program, started in a network of its own (`unshare -rn`, Linux) opens a file and answers on 127.0.0.1; `strace` is not needed |
| smoke | `smoke.mjs`, both levels |
| documents | `cargo xtask guide`, and the tables of `docs/measurements/` name a commit that is an ancestor and no older than the last change in `crates/` |
| tree | something is not committed |

Tests in `npm/test/check.test.mjs`: each check fails on a folder that was made wrong for it.

`release.yml`: a step that runs `check.mjs` before `smoke`; nothing else.

**Pitfalls:** a build holds paths of the build machine in its panic messages. If the check finds them, `--remap-path-prefix` in `release.yml` takes them out: try it. `npm pack` obeys `files` in `package.json`; look at the packed file, not at the folder. `unshare -rn` can be forbidden on a machine: then the check says "not run" and does not pass in silence.

**Done when** the command ends with code 0 here for `linux-x64`, but for the rows that say who else must look. **Model:** Opus. **Needs:** m, n. **Branch:** `claude/p5-r-release`.

## Package z: Joining

**Goal:** each acceptance point of phase 5 has its result, and the owner has what is needed for a decision.

- [ ] On the merged tree: all checks; contract; end to end in Chromium, three times; `cargo xtask measure`, `cargo xtask large` with the shipped program; `cargo xtask fuzz --minutes 60` if anything below `crates/bigjson-core/` changed since n; `node npm/check.mjs`.
- [ ] `docs/measurements/acceptance.md`: the table of "Acceptance" with results, commit and machine. The acceptance points of all earlier phases, one line each, with the test that proves them today: a release is all phases together.
- [ ] The UI reference, section 13, as built: roles, sentences, keys, colours; section 2 with the new colours, marked **[product]**.
- [ ] The list for the owner: the checks that only the owner can do, with the exact commands, in the order of their weight; every open question.
- [ ] May mend what lies between two packages, each in a commit of its own.

Commits: `docs: record the acceptance of phase 5`, `docs: describe accessibility as built`.

**Model:** Opus. **Needs:** all others. **Branch:** `claude/p5-z-joining`.

## Acceptance

| Point (spec 19, phase 5) | In a cloud session | Not possible there, and who checks it |
|---|---|---|
| **1.** Each target of section 18 is measured, and the result is written down, met or not | `cargo xtask measure` (b, m), `docs/measurements/targets.md` (b, j, m, z); 100 GB by hand (this plan, m) | A real NVMe disk, more than 4 cores, macOS, Windows: the owner runs `cargo xtask measure --size 10GB` on a Mac with `--program`; the memory rows are empty there |
| **2.** The large-file job passes on a 10 GB file | `cargo xtask large` (b), with editing and the schema check (m), again in z; `docs/measurements/large-file.md` | On GitHub: `hardening.yml`, when the owner says so |
| **3.** Fuzzing runs for 1 hour per target without a crash | `cargo xtask fuzz --minutes 60`: five targets (f), nine (n); `docs/measurements/fuzzing.md` | nothing |
| **4.** Every action can be done by keyboard | `everything has a key`, `the focus is always somewhere` (j, o); `every shortcut` (h) | Safari and Firefox: the owner, `npm run e2e -- --trace off --project=webkit` and `firefox`. **A screen reader:** VoiceOver on a Mac, 15 minutes: open a file, go down five records, unfold one, filter, make a stage, change a value, save. Expected: each step says where one is and what has happened |
| … and contrast meets WCAG AA in both themes | `contrast.test.ts` (g, o), `axe finds nothing` (j, o) | nothing: the owner said "colors are fine" on 2026-12-26 (question 3) |

**Unproven until the owner turns GitHub on:** that anything compiles and passes on Windows and on macOS since the filter pass; file locks, file times and the replacing of a file on Windows; the programs for macOS, Windows and Linux on arm64, with `mimalloc` on the last; the whole of `release.yml`, `ci.yml` after its change and `hardening.yml`; Firefox and WebKit but for the owner's runs; that npm takes the names. **1.0 is not released on local Linux runs alone**; but all tests must pass in the cloud sessions (Linux, Chromium) before GitHub is turned on: question 1, answered.

## Spec coverage

| Sentence of the spec | Package |
|---|---|
| 19: "At its end the user can rely on bigjson for very large files." | all; `large` is the proof |
| 19, 5a "Benchmarks and speed work", core, `benches/` | b, c1, c2, d1, e; a for the shipped program; m |
| 19, 5b "Fuzzing of scanner and conditions parser", `fuzz/` | f; n |
| 19, 5c "Large-file job with memory check", `.github/`, `xtask/` | b, l; m |
| 19, 5d "Accessibility pass", `web/` | g, h, j; o |
| 19, 5e "User documentation", `README.md`, `docs/` | q |
| 19, acceptance 1 to 4 | "Acceptance" |
| 18: "Benchmarks cover index, pass and save." | index, pass: there; documents (e), profile (c2), save (phase 3, m) |
| 18: "A manual or nightly job uses a 10 GB file and also checks the memory ceiling." | b; manual, not nightly, until CI is on: l |
| 18: "The scanner and the conditions parser are fuzzed in phase 5." | f |
| 18: the table of targets, ten rows | b: one row each |
| 18: "CI on macOS, Linux and Windows" | l describes, nobody starts |
| 18: "a failure before the rename leaves the original intact" on a large file | m |
| 4: "mimalloc (the musl allocator is slow with many threads; a benchmark must confirm this)" | confirmed above; a |
| 8: "Records above 16 MiB are tested one at a time, to keep memory low." | c1 keeps it and adds to it |
| 15: "everything reachable by keyboard …, roles as in the preview, text contrast at WCAG AA, reduced motion respected" | g, h, j, o; reduced motion is there and gets a line in `axe finds nothing` |
| 15, table: "Everything has a key or a menu entry; the UI reference, section 13, lists the gaps to close (phase 5 at the latest)" | h; decision 23 |
| 16: "Size target: under 10 MB per compressed platform package" | a, r |
| 16: "Publishing is always the owner's decision" | r describes; no package publishes |
| 22: "the accessibility pass of phase 5 (package 5d) has to change colours" | g |
| 22, "Still open": points on macOS, Windows and npm | "Acceptance", unproven; r lists them |
| UI reference 13, "Not reachable by keyboard" | h, row by row in decision 23 |
| Release 1.0 | r, z; the word is the owner's |

## Not in this phase

| What | Where it comes, or why not |
|---|---|
| The release, the tag, the npm account, the version 1.0.0 | The owner's word |
| Turning CI on | The owner's word, before 1.0, and only after all tests have passed in the cloud sessions (Linux, Chromium): question 1, answered |
| Parallel indexing of documents, saving without a full copy, a journal of pending changes | Spec 21 |
| Faster windows, jumps, sessions, field indexes | Met by far |
| An evaluator without allocations | Decision 7; it would speed up patterns on every system |
| A check with a real screen reader | Not possible in the sessions |
| WCAG AAA, a theme with high contrast, other languages | Not asked for |
| Fuzzing of the server's messages and of saved sessions | Sealed or behind the token; their readers have random tests. Could follow after 1.0 |
| A comparison with other programs | Not asked for |

## Points about the spec

Exact sentences for the coordinator to bring to the owner. The packages are built as if they stood there.

1. **Section 8, "Testing one record"**, behind "Records above 16 MiB are tested one at a time, to keep memory low.": "**Decision:** the filters and the field profile together hold at most 4 records above 4 MiB in memory at one time, and so does each export, whatever the number of cores."
2. **Section 18, "Targets"**: the row "Indexing" does not tell lines from documents, and limit 5 of the first page says that a document is read on one core. New: "Indexing a JSONL file | limited by the disk; at least 1 GB a second on an NVMe SSD" and "Indexing a single JSON document | at least 0.5 GB a second on one core". (0.6 is the goal of package e on a slow core; 0.5 is what is promised.)
3. **Section 18, "Targets"**, in place of "These are goals to measure against, not promises. Nothing has been measured yet.": "These are goals to measure against, not promises. `cargo xtask measure` measures them, and the results are in `docs/measurements/`. On Linux they are those of the static program that npm installs."
4. **Section 18, "Targets"**, the row on memory: "Memory while filtering a 100 GB JSONL file, with any number of cores, without the system's file cache | under 300 MB".
5. **Section 8, "Field profile and suggestions"**: "**Decision:** of one record at most the first 100,000 values are looked at. If a record has more, the profile does not count as whole, and it says that fields may be missing." Section 20 gets the row.
6. **Section 20**, a new row: "A regular expression in a filter has at most 8 KiB, or 256 KiB when it is made of plain characters and `|` alone | A longer one is refused as too large. Plain is every character but `\ [ ( ) . * + ? { ^ $`, and one of punctuation but `<` and `>` behind a `\`". **Conditions reference, section 14.6**, a new sentence at its end: "A regular expression of more than 8,192 bytes between its slashes is refused with "This regular expression is too large", before anything is said about its flags, unless it is made of plain characters and `|` alone; plain is every character but `\ [ ( ) . * + ? { ^ $`, and a punctuation character but `<` and `>` behind a `\`. Such a pattern may have 262,144 bytes."
7. **Section 4, "Intended crates"**: "mimalloc 3.7.3, in the static Linux programs only. Confirmed on 2026-12-26: without it a filter with a regular expression takes more than twice as long."
8. **Section 19, 5b** names the scanner and the conditions parser. New: "Fuzzing of the scanner, documents, conditions and queries; of changes, saving and schemas".
9. **Section 19, "Phase 5"** has no last package "Joining" and says nothing of release checks. New rows "5f Release checks" and "5g Joining", and the sentence "The plan is `docs/superpowers/plans/2026-12-26-bigjson-phase-5-hardening.md`."
10. **UI reference.** Section 2, a sentence below the table: "**[product]** The product has other values where the preview's do not meet a contrast of 4.5: those of `web/src/styles/tokens.css`, and a token `--border-field` for the edges of fields." Section 10, three rows: "`Shift →` | data view, current line | Unfold a record fully | yes", "`.` `,` | data view, a closed record | Next, previous value of the record; the row's actions are about it | yes", "`Shift Enter` | chips, history, cheat sheet, card, Filter by this | Add with `and` | yes". Section 13, in place of the paragraph that begins "**Not** reachable by keyboard": "Everything can be done by keyboard. Two things have another way there: the scrollbar (`PgUp PgDn Home End`, and `G` with a percentage) and dropping a file (`Open…` with its path). The current line is said through a hidden element with `role="status"` when a key has moved it, and has `aria-current`." z writes the rest of section 13 as built.
11. **Queries reference 14.1**: "Reading an item, a member or the length of a list or an object that is not built yet costs one step for each eight of its children." The program does so (pull request 107).
12. **Section 15, "Accessibility"**, in place of "text contrast at WCAG AA": "contrast at WCAG AA in both themes: 4.5 for text, 3 for the edges of fields and the thumb of the scrollbar".
13. **Section 12, "Start"**: "bigjson binds `127.0.0.1` on the first free port from 4191 up (**decision:** to 4290), or on `--port`. 4190 is left out because browsers refuse it." **Section 17**: "No free port from 4191 to 4290". The owner agreed to it on 2026-12-26.
14. **Section 20**, the row "A query": add "256 KiB for the value that stands for what is not there".
15. **Sections 9 and 10 have no targets for speed.** Package m measures against the goals in its section; the owner took them on 2026-12-26 (question 4), so they become rows of section 18.

## Questions for the owner

**Answered by the owner on 2026-12-26.** These are decided:

| # | Question | Answer |
|---|---|---|
| 1 | Will the three systems run on GitHub before 1.0? Nothing has run on Windows since the filter was built, and replacing a file while saving is where Windows differs most | **Not yet: "need to pass the test on cloud sessions first".** The workflows stay off. All tests must first pass in the cloud sessions (Linux, Chromium). Only after that, and at the owner's word, are the workflows for the three systems turned on, before 1.0. One full run costs about 0.40 US dollars by the comment in `ci.yml`, the release run about 2. |
| 2 | A regular expression of 260 KB that repeats a class such as `\W` takes 1.1 seconds and 1.7 to 1.9 GB today before it is refused; one of 60 KB takes 0.4 GB, one of 8 KB 0.08 GB. Long lists of plain words are cheap: 20,000 words take less than 0.1 seconds and 43 MB. May bigjson refuse a pattern above 8 KiB, unless it is made of plain characters and bars alone, and then above 256 KiB? | **Yes.** Lists of words go on working as far as they do today: up to 256 KiB, and with the flag `i` about 20,000 words of 8 letters are refused already as too large. What can be refused now and worked before: a pattern above 8 KiB with groups, classes or repeats in it |
| 2a | bigjson begins with port 4190, which Firefox and Safari refuse to open, though the spec names both as supported. Begin with 4191? | **Yes.** 4191 to 4290, built by sa. Who has a link or a tunnel with 4190 written down changes it, or uses `--port 4190` |
| 3 | The approved colours change: 3 text colours in the dark theme, 11 in the light one, the thumb of the scrollbar, and the edges of fields can be seen. In the light theme faint text can then hardly be told from muted text: there is no room between them that both can be read in. Will the owner look at eight screenshots? | **Yes: "colors are fine"**, after before-and-after screenshots of both themes. Built as in "Seams"; any value can still be changed, and the test says whether it passes |
| 4 | What speed is expected of Save and of the schema check? | **The goals in package m**: a save takes at most twice as long as copying the file; the check at least 50 MB/s for each core |
| 5 | New keys: `Shift →` unfolds fully, `.` and `,` go through the values of a closed record. Free to take? | **Yes** |
| 6 | After Rebuild, or when an index gets ready, the filter on the screen is not counted again (the count is right, it was only slow). Leave it? | **Yes** |
| 7 | One record made by somebody hostile can hold a query for up to 93 seconds; and a text of 16 KiB that is looked for in itself again and again costs few steps, so that one record had not ended after 10 seconds. Both can be cancelled. Leave the charges and the limit of steps as they are? | **Yes** for the limit. The search in the text itself needs a look at what it costs before a charge can be named, and a change of the reference: not built here. The limit stays: lowering it would refuse real queries on large records |
| 8 | A document is indexed on one core at about half a gigabyte a second. Enough for 1.0? | **Yes**; parallel reading is in "Later" |
| 9 | `mimalloc`, written in C by Microsoft under the MIT licence, goes into the Linux programs. Agreed? | **Yes.** Built by a |
| 10 | Who listens to the page with a screen reader before 1.0? | **The owner**, 15 minutes with VoiceOver, by the steps in "Acceptance". If nobody does, the guide says that it was not tried |
| 11 | `bigjson export` of a document that breaks off in the middle writes what was there, says so, and ends with code 0. Or code 1, so that a script notices? | **Code 1** with the same sentence, and the file stays. No package of this plan has it yet: the coordinator gives it to one |
| 12 | One single line from a pipe is taken for a document, not for JSONL (spec 14). For `bigjson export -` this means that one record that is a list gives its items. Leave it? | **Yes, it is read as a document**: `--as jsonl` says it, and the guide names it |
| 13 | In CSV, cells that begin with `=`, `+`, `-` or `@` get a `'`. Some advice also names tab and carriage return. Add them? | **Yes, both.** No package of this plan has it yet: the coordinator gives it to one |

No question is open. What an answer calls "not built" stays not built: the owner agreed to that.
