# bigjson phase 2x, package j: Joining — Task list

**Package:** "Package j: Joining" of `2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`, with the notes from waves 2 to 5. Branch `claude/p2x-j-joining`.

**Goal:** the real program and the real page work together, the demo server says the same as the program, and each acceptance point is checked or handed to the owner with exact steps.

Work is test-first. Tests of the plan exist under exactly its names; tests marked **+** are added here. Tests wait for states and never for time, and every wait has a limit.

## Files

| Files | Tasks |
|---|---|
| `crates/bigjson-core/src/jsonl.rs`, `src/jsonl/cache_tests.rs`; `crates/bigjson/src/files.rs`, `src/files/track.rs`, `src/server/testing.rs`, `tests/indexes.rs` | 1 |
| `web/e2e/filter.spec.ts` | 2 |
| `web/src/{indexpanel,session}.ts`, `test/indexpanel.test.ts` | 3 |
| `web/src/banner.ts`, `src/session.ts`, `src/styles/panels.css`, `test/banner.test.ts` | 4 |
| `web/contract/{contract.test,servers}.ts` | 5 |
| `web/e2e/{program,page}.ts`, new `web/e2e/{sessions,indexes}.spec.ts`, `web/e2e/safety.spec.ts` | 6, 7 |
| `README.md` | 8 |

## Task 1: a log that stops growing

After the growth of a file, its state is saved once more when the minute since the last save is over, also when nothing else happens. The library says when a save is due; the server runs the index of the file again then. That run finds nothing to read and saves, on the thread and under the guards that every index has, so a switch waits for it as for any other.

| Test | Input | Result |
|---|---|---|
| **+** `an_unsaved_growth_is_due` (core) | growth within the interval, by the clock of the test | the time that is left; none after the save, without a session, and before the index is done |
| **+** `a_log_that_stops_growing_uses_its_index` (`tests/indexes.rs`) | an indexed file grows twice and then stops, with a short interval | all new full chunks count; a new filter has `fromIndex` as after a new start, and the matches of the pass |

Commit: `fix: save the state of a log that stops growing`

## Task 2: a test that waits for rows

`filter.spec.ts`, `keeps the record on top`: the number on top can still be an estimate. The test waits until it is a number, and then reads it.

Commit: `test: wait for the number of the record on top`

## Task 3: the page during a build

| Test (`test/indexpanel.test.ts`) | Input | Result |
|---|---|---|
| **+** `the amount follows a build` | `index.updated` with more bytes, the state unchanged | the footer rises by them; no further `storage.get` until a state changes |

Commit: `fix: let the amount in the drawer follow a build`

The count after `Rebuild` is not mended: see "Decisions".

## Task 4: the banner of a file that changed since the session was used

| Test (`test/banner.test.ts`) | Input | Result |
|---|---|---|
| **+** `a file that changed since the session was used` | `changed` with one of two files | the sentence of UI reference 15 and `×`, on that file only, as `role="status"` |
| **+** `the note about a changed file goes` | `×`; another file and back; another session and back; `Reload` | gone for that file; there again only when the session tells it anew |

Commit: `feat: tell that a file changed since the session was used`

## Task 5: both servers say the same

`a session goes round`, `refused names have the same code`, `an index goes round`, `filters agree with an index`, `the history belongs to the session`, as in the plan. The program runs with `BIGJSON_DATA_DIR` of its own. A field index needs a file of 256 MiB in the program: where the contract needs one that is built, see "Decisions".

Commit: `test: compare sessions and indexes of both servers`

## Task 6: sessions end to end

`sessions.spec.ts`: `comes back to its place`, `switches in two tabs`, `survives a kill`, `finds a file that has moved`, `opens nothing of a stranger`, `manages sessions by keyboard`, `a second program is refused`, `clears storage`, `fits a narrow window`, **+** `a file that changed since the session was used is told`. `safety.spec.ts`: `names from a session are text`.

Commit: `test: check sessions end to end`

## Task 7: indexes end to end

`indexes.spec.ts`: `indexes a field and uses it`, `keeps an index over a new start`, `follows a growing file with an index`. One file of 300 MiB for all browsers and tests, made once in a temporary folder and deleted at the end of the run.

Commit: `test: check indexes on fields end to end`

## Task 8: README

Sessions; `--session-dir` in a project and its `.gitignore`; that a folder is not read again; what an index is good for and what not, with the numbers of h.

Commit: `docs: describe sessions and indexes in the README`

## Task 9: looking, and the acceptance

The program in a browser, by hand; every row of "Acceptance"; what ran in which browser.

## Faults found by these tests, and mended

Each is a commit of its own, with a test that failed first.

| What was wrong | File | Test |
|---|---|---|
| The dialog `Sessions` gave the focus to its list only with the answer to its first question. When the files of a switch arrived in between, it had asked twice, and the arrow keys did nothing. | `web/src/sessionspanel.ts` (f) | `the list takes the focus also when it was asked for twice` |
| `Find it…`: a path that was typed or pasted before the folder of the missing file was listed was overtaken by the list of the start folder, and selected nothing. | `web/src/openfiles.ts` (1e, f) | `a path that is typed before the first list is found` |

## Decisions

The plan leaves none to j. Made on the way:

- **A log that stops growing.** The library only says when a save is due (`Lines::save_due`). The server then runs the index of the file once more. So the save has the thread, the guards and the events of every index, and a switch waits for it. `Lines::timed_by` lets a test turn the clock; the minute stays a constant.
- **The amount in the drawer** adds what the fields on the screen have gained to the last answer of `storage.get`. The part of an index that serves all fields is in no `index.updated`, so the amount is too low while an index is built, and right when it ends.
- **The count after `Rebuild` stays as it is.** Opening the filter again when the indexes are ready would change nothing: the program keeps what a filter has found and answers with that. A mend would have to let the build go first, or forget the result. That is a decision about the order of work in the server, not a small change of the page.
- **The banner** `This file changed since the session was used` gives way to the banner about a change on the disk. `×` counts for one file in one browser tab, until another session is opened or the page is loaded again: then the note is there once more. It is a quiet note, and to remember `×` the server would have to know what a tab has closed. When the file was read again, by this tab or another one, or has changed once more, the page leaves it out of `changed` by itself, as the server does after a reload.
- **The contract test of the indexes** gives the program the 2,000 events of the other tests with spaces after each value, 300 MiB in all. So both servers have the same records, and the file is large enough for an index.
- **Names in the contract tests** are compared by the part that both have (`events`): the samples of the demo have names of their own.
- **The file of 300 MiB** lies in a temporary folder that the first test which needs it makes, and that `e2e/setup.ts` deletes after the run. A run that was killed leaves it behind; the next run deletes such folders when they are older than an hour. Making the file takes about a second.
- **A filter that is written in another way** (`level in ["error"]` for `level == "error"`) is used where a test needs a new count: the program knows the old one by its text.
- **A grown index that cannot be saved** is not tried again before the file grows once more, or is closed. Until then its new part is read by the pass.

## After the review

| What was wrong | Now | Test |
|---|---|---|
| `keeps an index over a new start` passed also when nothing was kept: the program indexes 300 MiB again before a filter is typed. | The files of the index are compared by name and time, before the end and after the new start. | the same; it fails when the indexes are deleted in between |
| The note about a changed file came back in a second tab after another tab had read the file again. | It goes there, too. | `the note about a changed file goes when another tab reads the file again`; a second tab in `a file that changed since the session was used is told` |
| A run that was killed left 300 MiB behind, and `playwright test --list` an empty folder. | See "Decisions". | `only old folders of end-to-end runs are deleted` |
| Not all dialogs were looked at in a narrow window, and none for its height. | Both banners, the list of files that were not opened, the question before a switch and the drawer with fields; each dialog also at a height of 480 px. | `what a session tells and asks fits a narrow window`; it fails when a dialog is made too high |

## Looked at by hand

In Chromium, with the release program, on a cloud machine with 4 virtual cores (Linux), one run each. A file of 10 GB from `cargo xtask gen --dataset events` (29,533,087 records), deleted afterwards. Times are those of the page, from the key to the count.

| | |
|---|---|
| The session opened again: exact numbers and the same rows in the middle, with the filter | 129 ms after the page was asked for |
| `level != "info"` without an index | 7.0 s |
| Building `level` and `ts` together | 9.9 s, 43 MB resident at most |
| The same filter, written in another way, with the index | 190 ms, `· index` |
| `ts >= 2026-12-15T10:00 and ts < 2026-12-15T10:05` | 150 ms, `· index` |

With a file of 2 GiB: the offer in the status bar, the question for a session, building, `Stop`, `Go on`, `Rebuild all…`, growth, the menu, the dialog, a stopped program, a missing file, `Find it…`, the banner of a changed file, the storage dialog and leaving. All of it did what the UI reference says. What looks odd and was left:

- A filter that was counted before its index was built keeps its old count and time, without `· index`, also when it is applied again: the program knows the result. The count after `Rebuild` is the same case.
- After `Find it…` the file is open, but the file that was on the screen stays there.
- The storage dialog writes `50.0 GB` and the drawer `50 GB`. The UI reference writes `kB`, the page `KB`.
