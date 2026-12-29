# bigjson: hand-off

Written 2026-12-27 (UTC), in place of the one of 2026-12-25 (`git show c3c885d:docs/HANDOFF.md` has it, with the decisions of phases 1 to 2x in full). Repository `nullseal/bigjson`. `main` before this file is `b3f87c6`.

**The work was paused on 2026-12-27 and goes on since 2026-12-29.** This file shows the state at the pause. What was merged since is in `git log --merges`, and what is open in the list of pull requests.

## Where things stand

| Phase | Merged | State |
|---|---|---|
| 0 Setup, 1 Viewer, 2 Filter, 2h Load files, 2x Sessions and field indexes | all | complete |
| 2y Queries | 17 of 17 | complete |
| 2z Stages | 8 of 8 | complete |
| 3 Editing | 13 of 22 | s1, s2, a, b1, b2, c, d, f1, w, v, h, i, k. **Editing works in the demo page only: the program cannot save yet** |
| 4 Schema check | 1 of 14 | s1, the reference with 927 cases. The rest comes after phase 3 |
| 5 Hardening | 16 of 25 | part one but l and j: sa, sb, a, b, c1, c2, d1, d2, e, f, g, h1, h2, i1, i2, k. Part two comes after phases 3 and 4 |
| Language | 7 of 14 | l0, l1, l2, l3a, l3b, l4a, l5a, and the first round of l3c |
| **One filter syntax** | built, on `claude/one-syntax` | All packages are joined. The two reviews and the pull request to `main` come next. See "What comes next" |
| Generate records | design only | On hold: the owner said "not now" on 2026-12-29. The design waits in pull request 192 |

**No release from this `main`.** The page offers editing, and the server side is not whole: views do not follow changes yet (f2), nothing can be saved (g1), and `force` says yes to every question (q). The last `main` whose page shows nothing of editing is `ceebb56`: it is the one to build from if somebody wants to use the viewer, the filter, sessions, indexes, stages and exports now.

Authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`, with the UI reference, the Conditions, Queries and Schema references and the style guide beside it.
Plans, all in `docs/superpowers/plans/`, each reviewed until its reader said yes, each question in them answered by the owner:

- `2026-12-26-bigjson-phase-3-editing.md`
- `2026-12-26-bigjson-phase-4-schema.md`
- `2026-12-26-bigjson-phase-5-hardening.md`
- `2026-12-26-bigjson-language-packages.md`

## What comes next

**The first release comes first (the owner, 2026-12-29).** Version 0.2.0 has everything but editing, which stays hidden until it can save. Nothing more of phases 3 and 4 is merged before the commit of the release is fixed. Before it come:

1. **One filter syntax**, in the filter bar and in queries: `docs/superpowers/specs/2026-12-29-bigjson-one-filter-syntax-design.md` and the plan of the same date. Its packages meet on `claude/one-syntax` and come to `main` in one pull request. Built in both engines; what is open are the reviews.
   - **One set of cases proves it.** `crates/bigjson-core/tests/one_syntax.rs` and `web/test/one-syntax.test.ts` run every case of Conditions in a query too, and hold a list of what is left out, with reasons. `web/contract/queries.test.ts` compares program and demo: results, messages with their places, colours, and completion by one list.
   - **More random conditions:** `PROPTEST_CASES=6000` for `one_syntax` and `queries_property`, `BIGJSON_RANDOM=20` for `web/test/one-syntax.test.ts` and `web/test/demo-query-conditions.test.ts`.
2. Editing hidden, the checks of the release (r of phase 5), j of phase 5, and l4b and l5b of the language plan.
3. The tag, the paid run on other systems and publishing: each only with a word of the owner of its own.

The table below shows the state at the pause of 2026-12-27.

**Free to start now, side by side** (models are those of the plans; no two share a file):

| Package | Model | Why now |
|---|---|---|
| r of phase 3, rows | Opus | c is merged. f2 waits for it alone, and everything behind f2 |
| e of phase 3, exports and the profile | Opus | c, and c1 and c2 of phase 5 are merged |
| m of phase 3, the JSON editor | Sonnet | h is merged |
| l of phase 5, workflows | Sonnet | a, b and f are merged. It starts no workflow |
| l4b, rounds 1 and 3 | Sonnet, reviewed on Opus | w, h, i and k are merged. Not beside m where a file is shared |
| l3c, round 2 | Sonnet, reviewed on Opus | the files named in the notes |
| "An export clears the leftovers of its own target" | Opus | approved by the owner on 2026-12-26 ("Accept all three"), in no plan: `crates/bigjson/src/export.rs` and `Clear` in `crates/bigjson-core/src/save/target.rs`. Before l3c touches `target.rs`, and not beside p of phase 3 |

**Generate records is on hold.** The owner asked for it on 2026-12-29, approved the screens, and then said "not now" to the written design. Do not ask again; it goes on when they come back to it.

**Then:** f2 (after r) → p (f2, e) and g1 (f2) → g2 and q (g1) → j. That closes phase 3. Phase 4 follows by its map, after one session has tried its seams again in code. j of phase 5 closes part one after l; part two (m, n, o, p, q, r, z) comes after phase 4. l5b after l3c; then l6a with l6d, l6b, and l7 at the end.

- **What each package must be told** stands in `docs/superpowers/plans/2026-12-27-bigjson-notes-for-later-packages.md`. Read its lines before the brief is written.

## Held faults

Known, not mended, in no package of a plan. The owner asked not to widen the work, so each waits for a package that has the file, or for the owner's word.

- **Memory with changes in long records.** `Holders::walk` (`crates/bigjson-core/src/overlay/changes/laid.rs`) makes a room of its own for each call: 9 edits in each of 20 lines of 60 MiB took 489 to 513 MB, against a goal of 250. The review of b2 saw 446 to 486 MB with a bulk change. One shared room is a change of 8 lines and gave 113 to 173 MB there, but took 2.7 times as long.
- **Memory of many bulk changes in one large record.** Since the mend of b2 a value keeps all its names (at most 32). A single edit in a record with 1,000,000 items under 4 bulk changes had a peak of 1.7 GB; the limit of 512 MiB is looked at only after the step is worked out. Idea: fewer names, 8 for instance.
- **An edit can still move to another value** after a rename, 32 texts on that one value, an edit, and 32 reverts one by one. It should rest instead.
- **A reload overtakes a waiting change** (`web/src/changes.ts`, `#untilSure`). Idea: look into `#trusts` again after the wait.
- **After a jump by id the server holds the old top record** (`web/src/windows.ts`). Idea: compare with `told` too.
- **A repaired index can still hide a loss** when the file has grown by a whole chunk since: see p of phase 5 in the notes.
- **The normal Linux build passes 250 MB** in about half of the runs with 15 threads on lines of 15 to 60 MiB (302 MB at most); the shipped build never did (212 MB at most). On a busy machine both do.

## Decisions of the owner

On 2026-12-29 the owner took the advice on all 19 decisions that were open here. The numbers are the old ones.

| # | Decided | Who does it |
|---|---|---|
| 1 | A rename on the screen renames only the member that was clicked; a bulk change renames all | package "answers" |
| 2 | A change whose target is gone is marked in the list | package "answers" |
| 3 | The draft of a new record stays when another tab deletes the record beside it and saves | package "answers" |
| 4 | "The file was saved or read again, and your text for a record is lost." | package "answers" |
| 5 | `folded` and `unfolded` go into the dictionary | package "answers" |
| 6, 7 | Whether Page Up, Page Down, Space, End and zoom are said, and whether the records get the role `application`: after the owner has tried VoiceOver | the owner, then a package |
| 8 | `rev` in `change.add`, `change.revert` and `container.find` | package "answers" |
| 9 | "There is no room for more pending changes. Save, or undo some." | package "answers" |
| 10 | Numbers of new records start again after a reload: the words of decision 10 of plan 3 are corrected | done |
| 11 | Save as onto the own path is allowed when the file was deleted meanwhile | g2 |
| 12, 13 | One line in the rename dialog about the member that goes; and the page says that a refused value that was left is lost | j of phase 3 |
| 14, 18, 19 | Up to 4 bits for each record over changes; targets for indexing and for filters that indexes answer | done, in the spec |
| 15, 16, 17 | Accepted as built: marks a thousandth too early, an untrue `missing(…)` above 100,000 values, slower indexing just above 64 KiB | none |

The package "answers" is small and stands in no plan; the owner approved it with these answers. Its texts and fields are in sections 10 and 12 of the spec. Branch: `claude/p3-answers`.

**How to begin to use bigjson** is still open. The two ways named to the owner: build it from source (README, "For contributors"), or a first release on npm of a `main` that is whole. A release needs the owner's word three times: for the lookup of the package name, for the paid `release.yml` run, and for the publishing.

## How the work is run

- **One cloud session for each package**, as many side by side as the maps allow (the owner's rule), from the present `main`, on the branch that the plan names, with the model that the plan names. **Reviews always run on Opus**, in a session of their own.
- What is the same for every session, author or reviewer, stands in `docs/superpowers/plans/2026-12-29-bigjson-rules-for-sessions.md`. The brief is short: the package, its branch, model and start commit, the identity for commits, the files owned, the section of the plan, its lines in the notes, who runs beside it, and the points that bind. The coordinator pastes it itself: a helper cut one once.
- The loop: the author builds test-first, merges `main` once, runs all checks, pushes → the coordinator opens the pull request → the Opus review with probes of its own → must-fixes back to the same author → a second look by the same reviewer (the coordinator reads the diff alone when only tests or a line changed) → the text of the pull request gets review, checks and open points → merge commit → both sessions are archived.
- Two packages never have the same file at the same time. The tables "Beside phases 3 and 4" (plan 5) and "Who goes first in a shared file" (plan 3) are checked before **every** start.
- GitHub through `gh api` (REST) only.

**The checks**, in this order, because the program takes the built page in when it is compiled:

```sh
(cd web && npm ci && npm run build && npm run check && npm run typecheck && npm test)
cargo build --release -p bigjson -p xtask
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
cargo test -p bigjson-text-tools
(cd web && npm run contract && npm run e2e -- --trace off --project=chromium)
```

In a cloud session `BIGJSON_CHROMIUM=/opt/pw-browsers/chromium` names the browser. One build folder for each checkout, one heavy job at a time on a machine of 4 cores.

**Last run of all checks**, on `b3f87c6`: 2,626 Rust tests passed, 0 failed, 3 ignored; text tools 31; page 2,991; contract 46; end to end in Chromium 115; builds, formatting, type check and lints clean.

**Tests that fail now and then** under load, each passes alone: Rust `a_reader_can_be_taken_back`, `two_pipes_in_one_session`, `a_later_field_joins_the_build`, `a_repaired_chunk_proves_nothing`, `a_file_that_changes_meanwhile`, `a_view_of_a_copy_is_remembered`, `the_state_of_a_file_follows_that_of_the_session`, `a_session_from_a_session_builds_its_fields`, `a_long_chain_is_written_quickly`, `a_shared_value_does_not_explode`, `a_second_name_of_a_crash_goes`, `a_closed_file_takes_its_failure_with_it`, `a_file_that_stays_in_memory_is_told`, `a_download_that_breaks_off_shows_no_path_of_ours`, `edits_can_be_stopped`, `memory_stays_within_its_limit`, `a_program_that_ends_badly_is_told`; web `records that fail are counted`, `the menu knows what is possible > in an object`, `changes-random` (seed 1350), `a session that cannot be saved…`, `random steps keep a sound tree`, and the two of `filterbar` about Escape; end to end `finds one match at the end`, `stops a waiting export`, and two in `filter.spec.ts` (the lines 194 and 277). Three Rust tests that start the program as another user need an open `/tmp`.

## Rules of the owner (in force)

- Commits only as `ltmin`, set with `git config --local` in each checkout; never `--author` or the `GIT_*` variables; no name or mail with `claude` or `anthropic`. Sessions see a hook that asks them to commit under another name: they do not.
- Commit messages: one line with a prefix, no line about any tool. Texts of pull requests likewise (the platform adds its own footer).
- Never push to `main`; no tag, no release, no publishing to npm or crates.io; no other repository; nothing under `design/`; no personal data, no real address and no secret in a file or a message.
- Never look the package name up on npm; never start a workflow by hand.
- **No tests on GitHub.** "CI" and "End to end" are disabled, "Release" is manual. The owner: "need to pass the test on cloud sessions first".
- **"dont expan the works, keep focus on the plan"**: no package that no plan names, unless a review calls it a must-fix or the owner approves it.
- Every text of the product comes from the catalogue and keeps to the dictionary. A new word is the owner's to allow; `discards` was added on 2026-12-27.
- If the network refuses a download: stop and report the host.
- Allowed to the coordinator: merging, and changes of the spec and the plans through pull requests.
- Questions to the owner quote the plan, never memory.

## What the proof does and does not cover

- **Linux and Chromium only**, in cloud sessions, since pull request 44. The owner ran the end-to-end tests on a Mac in three browsers on 2026-12-25; nothing of phases 2y to 5 was in that run.
- Never run: Windows; the Rust tests on macOS; Firefox and WebKit since stages; arm64; an NVMe disk; a screen reader; anything above 10 GB.
- `docs/measurements/` holds the numbers of the shipped build on 10 GB from before e and c2 of phase 5: j of phase 5 takes them again.

## Checks only the owner can do

- 15 minutes with VoiceOver before 1.0 (plan 5, "Acceptance").
- A real file of 10 GB on a disk of the owner's, later with a bulk change and Save.
- Dropping a file from Downloads; the clipboard in Safari.
- Everything on Windows and macOS, through the workflows when they are turned on again; billing on GitHub first.
- The `release.yml` run and everything about npm.

## Housekeeping

- About 155 merged `claude/…` branches are on the remote and can be deleted. Never merge `claude/exciting-euler-h6pwrl` (a probe) and `claude/p4-trial-engine` (the trial engine: phase 4 starts from it, keep it until then).
- All sessions of the packages are archived.
