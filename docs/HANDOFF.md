# bigjson: hand-off

Written 2026-12-24 (UTC), last brought up to date 2026-12-25 18:10 UTC. Repository `nullseal/bigjson`. `main` after wave 6, the last of phase 2x, is `df2c5a1b58576c19c6d08395326f0831c02fed55` (plus this file and five lines of the spec).

## Where things stand

| Phase | State |
|---|---|
| 0 Setup | merged |
| 1 Viewer | merged |
| 2 Filter | merged (last follow-up: pull request 50). No acceptance report yet. |
| 2h Load files (`--from-file`, `--from-dir`, `--from-pipe`, close and find files in the page) | merged (pull requests 48, 52) |
| 2x Sessions and field indexes | design and plan merged (pull request 51); waves 1 to 3 merged (`s`: pull requests 54, 55; `c`, `w`, `a`, `b`: 57 to 60; `f`, `g`, `e1`, `d`: 62 to 65; `e2`: 67; repair 1: 69; `h`: 70; `j`: 72). Phase 2x is built; what is left waits for the owner. |
| 2y Queries, 2z Stages | being built: 7 of 25 packages merged, 4 in open pull requests, the coordinator paused on 2026-12-25 (see "In flight") |
| 3 Editing, 4 Schema check, 5 Hardening | not planned, not started |

Authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md` (with the Conditions reference and the UI reference beside it).
Plans: `docs/superpowers/plans/` (phase 2: `2026-12-23-bigjson-phase-2-filter.md`; phase 2x: `2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`).

## In flight

**Phases 2y and 2z are being built, side by side** (started on 2026-12-25).

- **2y, queries** (spec section 11a): exports through a query in a language of bigjson's own that looks like JavaScript, as JSONL, JSON, CSV or TSV, also from the command line. Plan: `docs/superpowers/plans/2026-12-25-bigjson-phase-2y-queries.md`, 17 packages in 6 waves.
- **2z, stages** (spec section 8b): filters on filters as a tree, with "the rest". Plan: `docs/superpowers/plans/2026-12-25-bigjson-phase-2z-stages.md`, 8 packages in 6 waves.
- The owner approved both sections and took every default of both plans on 2026-12-25; the answers stand in the plans as "Decided by the owner on 2026-12-25". Both plans were reviewed by independent readers until they approved (pull requests 80 and 81).
- **Order:** s1, s2, s3 of 2y; then s1 and s2 of 2z from a `main` with s2 of 2y, while a1, c, d1, e1, f1a of 2y run; then everything else of both. Both j packages change the README: one after the other. Package q of 2z comes last, after both j.
- **The Queries reference wins over the plan's "The language"** (`docs/superpowers/specs/2026-12-25-bigjson-queries-reference.md`, 951 cases beside it and an equal copy in `crates/bigjson-core/tests/queries/cases.json`). Two repairs settled double readings (pull requests 92, 95); section 16.1 says where patterns differ in the demo.

### State on 2026-12-25, 18:10 UTC: the coordinator paused here at the owner's word

**Merged** (7 of 25 packages): of 2y s3, s1, s2 (pull requests 85, 86, 87), e1 words of `bigjson export` (89), c forms of an output (91), f1a the language in the demo server (90), two repairs of the reference (92, 95); of 2z s1 seams in Rust (93). `main` is `1e34819` plus this file. Last full checks on a merged tree (2z s1 merged with `main`, Linux, Chromium only): fmt and clippy clean, 1,611 Rust tests, 1,767 web tests, 18 contract tests, 73 end-to-end tests. Nothing new works for a user yet, except the button "Next stage", off, once s2 of 2z is in.

**Open pull requests. Each is built, reviewed on Opus and mended; what is left is named.** Merge with a merge commit when the named check is green.

| Pull request | Package, branch, head | Left to do |
|---|---|---|
| 94 | 2y d1 ordered outputs, `claude/p2y-d1-ordered`, `8ff1312` | Review points all mended (a standstill with a line of 64 MiB + 1, memory counted by length). On the head merged with `main`: fmt, clippy clean, 1,647 Rust tests, 18 contract tests. **Owed: the end-to-end run** (the coordinator's run built the program before the page, so it proves nothing). |
| 96 | 2y a1 parser, `claude/p2y-a1-parser`, `5aee404` | Review points all mended by the session's report (1,649 Rust tests there). **Owed: the coordinator's own run** of fmt, clippy and `cargo test --workspace --no-fail-fast` on the head merged with `main`, and `web/test/limits.test.ts`. |
| 97 | 2z s2 seams in the page, `claude/p2z-s2-page-seams`, `b7c5c3a` | Review points all mended by the session's report (1,810 web tests, 73 end-to-end there). **Owed: the coordinator's own run** of the page checks and the end-to-end tests. |
| 98 | 2z a chain as one text, `claude/p2z-a-chain`, `af3817a` | **Owed: the review** (it was running when this was written; its result is not in this file) **and the coordinator's run** of the Rust checks. |

The sessions of these four are alive and take must-fixes by `send_message`: a1 `session_01QSYr17U43xZepd7ZTYZRVe`, d1 `session_01QSYr15soF6xS9FncMoMTey`, 2z s2 `session_01QSYr17dWaX2xjbyxd5gZ9a`, 2z a `session_01QSYr16xZH3ev6eDrt5v31i`. They report to the old coordinator session; a new coordinator names itself in its first message to them, or archives them and sends mends through a repair session.

**Then start, each from the `main` that has what it needs** (models and branches in the plans' maps):
- after a1: a2 (analysis). After a1 and d1 (c is in): b (running queries).
- after s2 of 2z: d2 (history), f2 (query field), f1b (demo requests) of 2y, and w (tab state) of 2z.
- after a of 2z: b of 2z (server and session).
- later, by the maps: f3 and d3, then e2, the two j one after the other, then q of 2z.
- **The briefs** follow the pattern of the first messages of the sessions above. What each later package must be told stands in `docs/superpowers/plans/2026-12-25-bigjson-phases-2y-2z-notes-for-later-packages.md`: read the lines of a package before its brief is written.

**Decided by the coordinator in this stretch** (in the reference unless said):
- `$.map typeof` is `Use is(x, "string") in place of typeof` (6, 12); `$.map(r => r.= 1)` is `Expected a name after "."` (12, 13); `$.map(r => is.a)` is `Unknown function "is.a".` (11, 15) without a hint. Both sides do so.
- Three new limits: a table has at most 10,000 columns; the joined names of its columns at most 4 MiB; one pattern of a query at most 8 KiB as written. Without them a query of 256 KiB took up to 3.9 GB for its columns and 1.7 GB for one pattern. The Rust side has all three (pull request 96). The demo has only the first: f1b adds the other two.
- The CSV guard marks exactly `= + - @`. Whether tab and carriage return join them is the owner's to say.

**Owed, not started:**
- Cases in the reference for the three readings and the three limits. The number of cases is pinned in `crates/bigjson-core/tests/queries_files.rs`, in tests of a1 and in `web/test/`, and the demo fails five classes that a reviewer found (in the notes, under f1b), so the cases come with or after f1b.
- **A fault in what users have today:** a very long pattern in a FILTER (such as `\W1` 87,000 times) takes about a second and up to 1.7 GB before it is refused, because the limit of the `regex` crate does not bound its first step. `cond/pattern.rs`, `Pattern::new`; a limit on the length of a pattern as in queries would end it, with a line in the Conditions reference. Nobody writes such a text by hand.
- Valid but heavy patterns: 16 of `/\pL…/i` with 200 repeats each compile in 1.8 s and 183 MiB. a2 analyses at each key, so it must keep compiled patterns between two analyses, and d3 must run the analysis on a work thread where a newer one replaces an older one.
- Three tests that fail now and then, each a fault of the test: `files::indexes::tests::a_reader_can_be_taken_back` (`crates/bigjson/src/files/indexes.rs:2345` asserts right after a close while a thread may still hold the index), `two_pipes_in_one_session` (`crates/bigjson/tests/start.rs:700` waits for one file and expects two gone), `a_later_field_joins_the_build` (`crates/bigjson/tests/indexes.rs`, in optimized builds). One repair for the three.
- `is(x, "url")` in the demo is quadratic (`web/src/demo/evaluate.ts`: 100 KB take 7 s).

**How the checks are run, and what went wrong here:**
- The program takes the built page in when it is compiled (`crates/bigjson/build.rs` reads `web/dist`). So: `npm run build` in `web/` FIRST, then `cargo build --release -p bigjson -p xtask`, then `npm run contract` and `npm run e2e -- --trace off --project=chromium`. In the other order every end-to-end test times out after 20 s.
- One build folder for one checkout. Cargo gave two checkouts of this workspace the same artifact names, and a reviewer saw the binary of a scratch copy run for another worktree. Either a `CARGO_TARGET_DIR` for each, or `cargo clean -p bigjson -p bigjson-core -p xtask` before a run.
- `cargo test --workspace --no-fail-fast`, or one of the three flaky tests hides every test group behind it. Read exit codes, not the last line of output.
- One heavy job at a time on the coordinator's machine (4 cores, 15 GiB): three reviews and a check run together, with one probe that took gigabytes, restarted it. Web tests (`scroller`, `marks`, session tests) time out under load; repeat a failing one alone before it is called a fault.
- Reviewers get limits in their brief: memory and time on every probe, their own build folders, no full suites.

- For the briefs of later packages, kept from before: marks of unused items are `expect(dead_code)` only where the owner of a file is the first user, else `allow`; b warms the patterns up once with an unlimited `Watch` (the first use of a pattern costs 4,096 units) and asks `is_spent` before it trusts a result; d2 replaces the refusal in `Step::of`; f1b takes away the demo's refusals in `handlers/export.ts` and `handlers/prefs.ts` but keeps the guard for the key `queries`.
- A branch `claude/query-export-spec` on the remote is a leftover of the coordinator and can be deleted; it holds nothing that `main` lacks.

**Phase 2x is built and merged.** All eleven packages and one repair are in `main`, every session is archived. Checks on the last head, which is `main` (Linux, Chromium only): fmt and clippy clean, 1,498 Rust tests, in `web/` check, typecheck, build, 1,514 tests, 18 contract tests, 73 end-to-end tests. Each row of the plan's "Acceptance" has a result in the task list of `j` (`docs/superpowers/plans/2026-12-24-bigjson-phase-2x-j-joining.md`).

**Waits for the owner:**
- Done on 2026-12-25: the owner ran the end-to-end tests on a Mac (Apple silicon) and reports that all passed, after one test was mended for WebKit, which cuts the text of a field at 524,288 characters (pull request 74). His cargo builds for an explicit target, so the program lies in `target/aarch64-apple-darwin/release/` and the tests need `BIGJSON_BIN` set to it. The steps: in `web/` `npm ci`, `npx playwright install chromium firefox webkit`, `npm run build`; in the root `cargo build --release -p bigjson -p xtask`; in `web/` `ulimit -n 2048`, then `npm run e2e -- --trace off --project=firefox`, the same with `webkit` and `chromium`. In that WebKit run the page also said once "Refused to apply a stylesheet" in the test with the very long filter; it was not seen again.
- Nothing ran on Windows, the Rust tests did not run on macOS, and nothing ran with a screen reader.
- After Rebuild the filter on the screen is counted while the indexes are still being built, and not again when they are ready (2.4 s against 0.1 s on 2 GiB); a filter counted before its index existed shows no `· index`. Forgetting a kept result when an index becomes ready would cure both; it is a decision on the server's order of work.
- A code of its own (such as `unsaved`) in place of the words " cannot be saved: " in a `busy` message; `session.updated` when a file is read again, so that every tab drops the note about a changed file.
- The points under "Decided by the coordinator" below.

**The repair between the waves.** A test of the library sometimes never ended (`fields::tests::a_file_that_grows_during_the_walk`). The fault was in the test only; the program cannot reach it (pull request 69).

Left open by the last reviews (not blocking, not started):
- Memory guess of filters: long paths of positions (`a[0][0]…`) are guessed about 5 times too low; five rules have no test; a client that never closes its old views can hold up to three times the 1 GiB limit.
- Memory guess of filters, from the fourth review: it is a tenth to a twentieth of the real memory for a class or an optional character behind a separator in a repeated group, such as `/-1(-\d){30}x/`. A hundred of these took 831 MB where 101 MB were guessed. Needs a follow-up.
- Two older tests of the page fail by time under heavy load: `many texts to mark are spread over turns` (`marks.test.ts`), `row elements are kept for a while` (`scroller.test.ts`). The end-to-end test `keeps the record on top` (`filter.spec.ts`) can read an estimated number; package j mends it.
- From wave 3: `user.id startswith "da28"` is slower with a field index than the pass (109 against 80 ms); two goals of package d were missed in one of two runs (building a field in 1.5 passes: up to 1.69; `level != "info"` under 20 ms: 21.0). The drawer of the indexes closes on a session switch.
- Nothing of wave 3 ran on Windows or macOS (clippy alone ran for those targets), in Firefox or WebKit, or with a screen reader.

## What comes next (not started)

Phase 2x by its plan: 11 packages in 6 waves. All waves are merged. What the waves leave for the later packages: `docs/superpowers/plans/2026-12-24-bigjson-phase-2x-notes-from-wave-2.md` and `…-notes-from-wave-3.md` `…-notes-from-wave-4.md` and `…-notes-from-wave-5.md` beside it.

| Wave | Packages |
|---|---|
| 1 | `s` seams (merged) |
| 2 | `a` columns and conditions, `b` saved record indexes and pass, `c` sessions on disk, `w` tab state and demo server (merged) |
| 3 | `d` field indexes on disk, `e1` sessions from the command line, `f` session pages, `g` index pages (merged) |
| 4 | `e2` switching, sessions from open files, storage (merged) |
| 5 | `h` field indexes in the server (merged) |
| 6 | `j` joining (merged) |

Then: the phase 2 acceptance report, and phases 3, 4, 5, each planned (plan into `docs/` through a pull request) and then built.

## How the work is run

- One cloud session per package, started from `main`, on its own branch `claude/<phase>-<id>-<name>`. It gets the full brief, works test-first from the plan, pushes **once** at its end, and reports to the coordinator.
- The coordinator checks the commits, opens the pull request (`gh api`, REST only), has it reviewed by an Opus subagent on a detached worktree, sends must-fixes back to the same session, and merges with a merge commit.
- Models: as the plan says per package; reviews always on Opus.
- Finished sessions are archived.

## Rules of the owner (in force)

- Commits only as `ltmin` (set with `git config --local` in each checkout; never `--author` or the `GIT_*` variables). No name or mail with `claude` or `anthropic`. Cloud sessions see a hook asking to re-author commits because GitHub shows them as "Unverified": they do not.
- Commit messages: one line with a prefix, no line about any tool. Pull request texts likewise (the platform appends its own footer; it cannot be removed).
- Never push to `main`; no tag, no release, no publish to npm or crates.io; no other repository; nothing under `design/`; no personal data or secrets in files.
- Never look up the package name on the npm registry; never start a workflow by hand; the paid release run waits for the owner.
- **No test runs on GitHub.** The workflows "CI" (id 465661512) and "End to end" (id 466014273) are disabled; "Release" is manual. Re-enable only at the owner's word. GitHub Actions also refused jobs for an account billing reason.
- If the network refuses a download: stop and report the host name.
- Spec changes are allowed through pull requests. Merging by the coordinator is allowed.

## What the proof does and does not cover

- Everything since the pass-locks package (pull request 44) was proven on **Linux only**, in cloud sessions and reviews, with **Chromium only**.
- Never run since then: Windows, macOS, Firefox, WebKit. File locks and file times on Windows, and the handle limit on macOS, were judged by reading.
- Nothing above 10 GB was measured.

## Open decisions for the owner

Each stands at the default named until he says otherwise.

**Phase 1 and 2**
- Default port 4190 is refused by Firefox and Safari. Recommended: 4191 to 4290. Not changed.
- Marks on JSON text; three spec places (sections 15 and 20 shares without `≈`; section 4 "blocking threads"; the first page's status line).
- The 1 GiB limit for open filters, and 1 GiB for all small filters together (chosen by the coordinator).
- Pass order "fewest chunks first" departs from the phase 2 plan.
- Patterns such as `(?-u:\B)` now follow `find`, not `is_match`.
- Percentages are written `0.1%` (UI reference), where the approved preview writes `0.10%`.
- The phase 2 plan's own 10 questions.

**Load files (2h)**
- The copy of piped data is deleted when bigjson ends. Default: yes.
- More than 100 files need `--yes`; 500 is a hard limit. Default: keep.
- `Find a file`, `Close N files`, `Close the others`. Default: keep.
- In phase 3, Save on piped data leads to "Save as". Default: yes.

**Sessions and field indexes (2x)**: the plan's "Questions for the owner" has 15. The main ones:
- Build this phase before editing (phase 3). Default: yes.
- No field index offered below 256 MiB. Default: yes.
- All field indexes in one sessions folder limited to 50 GB; building stops there, nothing is deleted.
- Sessions are unencrypted; indexed values from the files lie in the session folder. With `--session-dir` in a project, bigjson writes a `.gitignore` there.
- A second bigjson on the same session is refused.
- Keys `Shift S` (sessions) and `I` (indexes).

**Decided by the coordinator in wave 2** (each stands until he says otherwise):
- `session.save` gets an optional field `session`, so that a tab that has not heard of a switch cannot write into the new session. Package e2 does it. The other way would be a guard in the server alone.
- What a session leaves out when it is saved is asked with `Locked::refused()`; package e1 must call it. A return value that cannot be forgotten would change a seam.
- Stricter than the spec: no project where the folder around contains the home folder, or contains or lies inside bigjson's data folder. The spec should say so.
- An existing `.gitignore` is never touched, also when it is empty. A session state above 500,000 values, or with a field twice in one object, counts as damaged.
- The summary of a column answers "true for all" also for ranges of numbers; the spec names only dates. The review judged it sound. The spec should get the line.
- Up to 64 open records of a chunk are read one by one (the plan's first number was 16, left to a measurement).
- A field index is refused for `inside` first, then `small`, then `session`.

**Decided by the coordinator in wave 3** (each stands until he says otherwise):
- The seam `Room` got one more function, `Room::freed`, for index files that nobody has open. Package h needs it.
- The banner "This file changed since the session was used" gets its source as an optional field `changed` in the answer that opens a session. Package e2 adds the field, package j builds the banner.
- With the focus in the field input of the indexes drawer, a second `I` is typed there and does not close the drawer; `Esc` closes it. UI reference 18 says that `I` closes the panel.
- A chunk that a document tells of is kept while its index still runs; the plan says "of a complete index".
- A field index is not skipped for `startswith`, although it is slower there when the file is in memory: on a file that is not in memory it reads a tenth of the bytes.
- A file of the command line that does not open becomes a missing file of the session (spec 13), so a mistyped name stays until it is taken out.
- A list that is not found within 10 seconds when a session is restored loses its place; the terminal says so.
- Where the protocol gives only sizes, the page says "Delete the copies (SIZE)?" and "Its indexes (SIZE)" without a number.

## Checks only the owner can do

- A real 10 GB file (open, scroll, filter, cancel a search).
- Dropping a file from Downloads; the clipboard in Safari.
- The paid `release.yml` run and everything about npm.
**Decided by the coordinator in wave 4** (each stands until he says otherwise):
- When the state of the open session cannot be written, bigjson refuses to switch, to leave and to create, and the page asks "Switch and lose what changed?". Spec 14a is silent about a failed write. The page knows the case by the words of the message; a code of its own would change the protocol.
- `Files::keep_in` is private inside `Files::make_from_open`; the plan's signature could not name the copies.
- A copy in the cache that is opened while a session is open is copied into the session.
- Left as they are, and his to decide: leaving without a session does nothing (spec 12 can be read more strictly); a history entry sent during a switch can land in the other history (a field `session` in `prefs.set` would cure it); a crash during a long copy leaves an empty named session; clearing the copies also deletes those that another running bigjson has open.

**Decided by the coordinator in wave 5** (each stands until he says otherwise):
- Filters without an index that test every record are 2 to 3 % slower than before the indexes (314 against 323 ms on 400 MiB). Accepted.
- If a file changes and has its old bytes and time back within one build, the index keeps what was read in between. Accepted as a limit; closing it needs a change in the library.
- A log that stops growing is answered from its index only after the next save of its state, which today comes only with a later growth or on leaving. Given to package `j` to mend.
- Measured by `h` on 10 GB (29.5 million records, 4 virtual cores): `level != "info"` 9.0 s without and 152 ms with an index; building two indexes 10.8 s, 35 MB.

- GitHub billing, if runs on GitHub are wanted again.

## Housekeeping

- Remote branch `claude/exciting-euler-h6pwrl` holds only a probe commit. It must never be merged and can be deleted.
- About 45 merged `claude/…` branches remain on the remote.
- Known, not fixed: a panic inside a container's own answers is still unguarded in the pass.
