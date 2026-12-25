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

## Task 3: the page during a build and after Rebuild

| Test (`test/indexpanel.test.ts`) | Input | Result |
|---|---|---|
| **+** `the amount follows a build` | `index.updated` with more bytes, the state unchanged | the footer rises by them; no further `storage.get` until a state changes |
| **+** `a rebuild counts the filter again` | `Rebuild`; the count ends without the index; then `ready` | the view is opened once more, at its place |
| **+** `a rebuild counts nothing for nothing` | the filter reads no indexed field; no filter; the count had the index | no request |

Two commits: `fix: let the amount in the drawer follow a build`, `fix: count the filter again when a rebuild is done`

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

## Decisions left to the package

The plan leaves none to j. Decisions made on the way are added here.
