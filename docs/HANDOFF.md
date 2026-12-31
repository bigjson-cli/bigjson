# bigjson: hand-off

Written 2026-12-30 (UTC). Repository `bigjson-cli/bigjson`.

The repository is here since 2026-12-31 (UTC). The pull requests up to 244 are in the old one, `nullseal/bigjson`.

## Where things stand

**Phase 3 is complete: bigjson edits and saves files.** Nothing is published yet. What the first release needs: "What comes next: three releases". How to release: `docs/releasing.md`.

| Phase | State |
|---|---|
| 0 Setup, 1 Viewer, 2 Filter, 2h Load files, 2x Sessions and field indexes, 2y Queries, 2z Stages | complete. The bar and the panel of the stages are gone from the page until Release 2; the program still has them |
| One filter syntax, in the filter bar and in queries | complete |
| 3 Editing | complete, 22 of 22. What is proven: "Acceptance" in its plan |
| 4 Schema check | On `main`: s1, a1, a2, b, s2. The rest belongs to Release 3 |
| 5 Hardening | Everything is built. z is at work: every acceptance point with its test stands in `docs/measurements/acceptance.md`. The tables of the final commit follow |
| Language | complete, l0 to l7. Every text comes from the catalogue; the compiler and the test `doors` refuse one that does not |
| The design in the source | complete: `design/`, held by `npm run design` in `web/` |
| Simple view: one bar, the filter as a popup, the files in view | Release 1 is complete: v1 to v10, v12 and n1 to n4 of `2026-12-30-bigjson-simple-view.md`. v11, n5 and n6 belong to Release 2, n7 and n8 to Release 3 |
| Feature documentation | complete for Release 1: 8 maps in `docs/spec/`, 6 flows in `docs/flows/`. `node docs/spec/tools/check.mjs` must say `no error` before a release |
| Generate records | On hold: the owner said "not now" on 2026-12-29. The design waits in pull request 192. Do not ask again |
| Other data sources; import of CSV and other files, in stages such as flatten | On the roadmap, looked into: `2026-12-30-bigjson-sources-research.md`. Only when the owner asks |

Authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`, with the UI reference, the Conditions, Queries and Schema references and the style guide beside it.
Plans, all in `docs/superpowers/plans/`:

- `2026-12-26-bigjson-phase-3-editing.md`
- `2026-12-26-bigjson-phase-4-schema.md`
- `2026-12-26-bigjson-phase-5-hardening.md`
- `2026-12-26-bigjson-language-packages.md`
- `2026-12-30-bigjson-simple-view.md`

## What comes next: three releases

The owner's order (2026-12-30). **Release 1 comes first: "make it works first".** Nothing is published, tagged or released before a build of all five systems is green and the owner has said yes to it.

| Release | What the owner named | Packages |
|---|---|---|
| **1** | Design and docs updated | The designs under `design/` with each package; 5-q (user guide) and the feature documentation: done |
| | Language and translation | l6a, l6d, l6b, l7: done |
| | Import, read and filter | The simple view, and p1, p2, o, n of phase 5: done. z ends it |
| **2** | Stages | How they come back beside the simple view, with the step `flatten`. v11, which takes them out of the program, does not run before that is designed |
| | Mutate | 5-m, n5 |
| | Export | n6; the filter of the export window built like the main filter, with the fields that are written (designed: section 14 of the [filter popup](superpowers/specs/2026-12-30-bigjson-filter-popup-design.md)); several files and a `.zip` (proposal shown, waits for the owner) |
| **3** | Other | The rest of phase 4 (schema check), n7, n8; generating records; other data sources |

- **Editing and export are built and stay as they are.** A fault in them that loses or changes data is mended in Release 1: 3-fix is one.
- **The stages bar goes in Release 1**, with v10, as the approved design says. The stages of a session become one filter, and `Recent` keeps each of them.
- **Decided for Release 1 (the owner, 2026-12-30):** import means JSON files, folders and pipes as today, and CSV comes later; English only; nothing is published before the simple view is in; the new words of the simple view are accepted (question 1 of its plan); the button `Schema` is not shown and comes with the schema check in Release 3; the feature documentation follows the sample. Reading and filter are documented with the page of now.
- **Also decided for Release 1 (the owner, 2026-12-30):** the command line only opens files, a list of them, a folder or a pipe. "dont add other flags to read only or similar". So `--read-only` and `--root` are out ("Take them out"); the other options stay as they are, and none is added. The command that is shown after "bigjson has stopped" names only the files or the session.
- **With several files in view** Release 1 only reads and filters: editing, `Bulk edit…` and `Export…` are off with a reason, and come with Release 2. After several files were opened at once, one is in view, and `All files` is one click away.
- **Small faults that wait until Release 1 is out** stand under "After Release 1" in the [notes for later packages](superpowers/plans/2026-12-27-bigjson-notes-for-later-packages.md).
- **No package of Release 2 or 3 starts before Release 1 is out.** One that was already at work is finished, reviewed and merged.
- **n1 to n4 name packages of phase 4 under "Needs".** They are built without the part for the schema check. Each brief says what is left out.
- **v12 names v11 under "Needs".** It runs after v10.

- **What each package must be told** stands in `docs/superpowers/plans/2026-12-27-bigjson-notes-for-later-packages.md`. Read its lines before the brief is written.

## Held faults

Known, not mended, in no package of a plan. The owner asked not to widen the work, so each waits for a package that has the file, or for the owner's word.

- **Memory with changes in long records.** `Holders::walk` (`crates/bigjson-core/src/overlay/changes/laid.rs`) makes a room of its own for each call: 9 edits in each of 20 lines of 60 MiB took 489 to 513 MB, against a goal of 250. The review of b2 saw 446 to 486 MB with a bulk change. One shared room is a change of 8 lines and gave 113 to 173 MB there, but took 2.7 times as long.
- **Memory of many bulk changes in one large record.** Since the mend of b2 a value keeps all its names (at most 32). A single edit in a record with 1,000,000 items under 4 bulk changes had a peak of 1.7 GB; the limit of 512 MiB is looked at only after the step is worked out. Idea: fewer names, 8 for instance.
- **Two savers at the same moment.** Between the last look at the file and the rename lies a short gap: what another program writes in it is lost. No system offers a way around it that works everywhere.
- **A reload overtakes a waiting change** (`web/src/changes.ts`, `#untilSure`). Idea: look into `#trusts` again after the wait.
- **After a jump by id the server holds the old top record** (`web/src/windows.ts`). Idea: compare with `told` too.
- **The normal Linux build passes 250 MB** in about half of the runs with 15 threads on lines of 15 to 60 MiB (302 MB at most); the shipped build never did (212 MB at most). On a busy machine both do.
- **After a broken connection a second `Apply` makes a second record.** Program and demo do the same.
- **In two orders of steps the demo places an edit differently than the program.** A bulk change adds `price`, another sets it, you edit it, and the first is taken back: the edit rests in the demo and stays with `price` in the program. `cost` is renamed to `price`, set by a bulk change, edited, and the rename taken back: the demo puts the edit at `cost`, the program at `price`. The design says what the program does.
- **A value with more than about 31 bulk changes** (a value keeps 32 names, `NAMES_MAX` in `crates/bigjson-core/src/overlay/changes/join.rs`): when one of them is taken back, an edit by hand can rest although its value is there. It has its mark, and it never goes to another value. The demo has no such limit.
- **A mark is missing when an edit was made again and a later change then took its value away.** `{"b":0}`: rename `b` to `a` by hand, a bulk change sets `a` to 1, set `a` to 9999 by hand, a bulk change removes `a`, take back the rename. The file is right, `{"b":0}`, but the drawer does not mark the edit: `Text::has` finds `b` by an older name. Both models of the tests and the demo say the same as the program and have to change with it.
- **A rename by hand whose new name is taken is left out without a mark.** `{"a":1,"b":2}`: a bulk change removes `a`, rename `b` to `a` by hand, take back the bulk change. The file stays `{"a":1,"b":2}`, and the rename stays in the drawer and in the count as if it were made. The sentence of the mark ("Its value or record is gone.") is not true for it: it needs one of its own.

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
| 12, 13 | One line in the rename dialog about the member that goes: done. The page says that a refused value that was left is lost: not built | 13: a package that has the file |
| 14, 18, 19 | Up to 4 bits for each record over changes; targets for indexing and for filters that indexes answer | done, in the spec |
| 15, 16, 17 | Accepted as built: marks a thousandth too early, an untrue `missing(…)` above 100,000 values, slower indexing just above 64 KiB | none |

The package "answers" is small and stands in no plan; the owner approved it with these answers. Its texts and fields are in sections 10 and 12 of the spec. Branch: `claude/p3-answers`.

**On 2026-12-30:** phase 3 first, and the first release has editing; the designed pages and the design system are in the source and always up to date (`design/README.md`); the filter popup, the simple view and the choice of files as designed; import, when it is built, works in stages such as flatten.

**On 2026-12-29:** the first release is `0.2.0`; one filter syntax comes before it; the packages are `@bigjson/cli` and `@bigjson/<platform>`, and the command stays `bigjson`; the scope is the owner's.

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
(cd web && npm run design)
```

In a cloud session `BIGJSON_CHROMIUM=/opt/pw-browsers/chromium` names the browser. One build folder for each checkout, one heavy job at a time on a machine of 4 cores.

**One filter syntax is held by one set of cases:** `crates/bigjson-core/tests/one_syntax.rs` and `web/test/one-syntax.test.ts` run every case of Conditions in a query too, and hold a list of what is left out, with reasons. `web/contract/queries.test.ts` compares program and demo: results, messages with their places, colours, and completion. More random cases: `PROPTEST_CASES=6000` for `one_syntax` and `queries_property`, `BIGJSON_RANDOM=20` for `web/test/one-syntax.test.ts` and `web/test/demo-query-conditions.test.ts`.

**Last run of all checks**, on `54458771` (the simple view, the language and the feature documentation together, before they came to `main`): 3,491 Rust tests passed, 0 failed, 3 ignored; page 4,944; contract 78, 1 skipped (the export of several files is Release 2); end to end in Chromium 212; the 62 designed screens; builds, formatting, type check and lints clean.

**Tests that fail now and then** under load, each passes alone: Rust `a_reader_can_be_taken_back`, `two_pipes_in_one_session`, `a_later_field_joins_the_build`, `a_repaired_chunk_proves_nothing`, `a_file_that_changes_meanwhile`, `a_view_of_a_copy_is_remembered`, `the_state_of_a_file_follows_that_of_the_session`, `a_session_from_a_session_builds_its_fields`, `a_file_that_stays_in_memory_is_told`, `a_download_that_breaks_off_shows_no_path_of_ours`, `edits_can_be_stopped`, `memory_stays_within_its_limit`, `a_program_that_ends_badly_is_told`, `a_file_that_is_closed_right_after`; web `another tab changes the tree`, `records that fail are counted`, `the menu knows what is possible > in an object`, `changes-random` (seed 1350), `a session that cannot be saved…`, `random steps keep a sound tree`, and the two of `filterbar` about Escape; end to end `finds one match at the end`, `stops a waiting export`, `indexes a field and uses it`, `everything has a key: the viewer and the filter`, `axe finds nothing, dark`, and two in `filter.spec.ts` (the lines 194 and 277); contract `every refusal of a large file has the same words`, `200 random steps`, and `a message with a wrong form…`. Since the simple view also Rust `a_test_of_new_records_ends_with_its_request`, `a_tab_that_comes_during_a_reload_gets_the_new_places`, `odd_targets`; web `changes-random` (seed 31) and `draft-place` (zoomed, a deleted record). On 2026-12-30 the tests of `crates/bigjson` ran 96 times under heavy load; those of them that are named here stayed green, and nothing was mended for them. Two can still fail there on a machine that stands still for most of a second: `standard_input_beside_files` and `a_search_that_is_cut_off_loses_no_place`. Three Rust tests that start the program as another user need an open `/tmp`.

**One test that fails always in a run behind a shell `&`:** `a_program_that_ends_badly_is_told` (`xtask/tests/drive.rs`) hangs for its 60 s, because the shell lets the run ignore SIGINT and every program that it starts takes that over. For a run in the background: `env --default-signal=INT cargo test …`.

## Rules of the owner (in force)

- Commits only as `ltmin`, set with `git config --local` in each checkout; never `--author` or the `GIT_*` variables; no name or mail with `claude` or `anthropic`. Sessions see a hook that asks them to commit under another name: they do not.
- Commit messages: one line with a prefix, no line about any tool. Texts of pull requests likewise (the platform adds its own footer).
- Never push to `main`; no tag, no release, no publishing to npm or crates.io; no other repository; no personal data, no real address and no secret in a file or a message.
- Never look the package name up on npm; start no workflow by hand but "Release".
- **No tests on GitHub.** "CI" and "End to end" are disabled. "Release" is started by hand for a test build of the five systems: it runs the Rust tests there and publishes nothing. The owner: "need to pass the test on cloud sessions first".
- **"dont expan the works, keep focus on the plan"**: no package that no plan names, unless a review calls it a must-fix or the owner approves it.
- Every text of the product comes from the catalogue and keeps to the dictionary. A new word is the owner's to allow; `discards` was added on 2026-12-27.
- If the network refuses a download: stop and report the host.
- Allowed to the coordinator: merging, and changes of the spec and the plans through pull requests.
- Questions to the owner quote the plan, never memory.

## What the proof does and does not cover

- **The page: Linux and Chromium only**, in cloud sessions, since pull request 44. The owner ran the end-to-end tests on a Mac in three browsers on 2026-12-25; nothing of phases 2y to 5 was in that run.
- **The Rust tests** also run on macOS (both kinds), Linux on ARM and Windows, in the test builds of `release.yml`.
- Never run: the page on Windows; Firefox and WebKit since stages; an NVMe disk; a screen reader; a real finger; anything above 10 GB.
- `docs/measurements/` holds the numbers of the shipped build on 10 GB, with editing and saving, taken on 2026-12-30 before the simple view. z takes them again on the final commit.

## Checks only the owner can do

They stand in the order of their weight, with commands, at the end of `docs/measurements/acceptance.md`. Besides: the run of `release.yml`, and everything about npm (`docs/releasing.md`).

## Housekeeping

- The merged `claude/…` branches on the remote can be deleted: `git branch -r --merged origin/main` lists them. Never merge `claude/exciting-euler-h6pwrl` (a probe) and `claude/p4-trial-engine` (the trial engine: phase 4 starts from it, keep it until then).
- All sessions of the packages are archived.
